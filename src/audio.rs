//! หา URL เสียงจาก yt-dlp แล้วเปิดเป็นเสียงให้ songbird
//!
//! `YoutubeDl` ของ songbird ขอไฟล์ทันทีและไม่ดู `available_at` YouTube จึงตอบ 403
//! ที่นี่รอถึงเวลานั้นก่อน และจำ URL ของเพลงถัดไปไว้ล่วงหน้าเพื่อลดช่วงเงียบ

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::Deserialize;
use serenity::async_trait;
use songbird::input::{
    AudioStream, AudioStreamError, Compose, HttpRequest, Input, core::io::MediaSource,
};
use tokio::sync::{Mutex, OnceCell};

use crate::{messages::Msg, ytdlp};

/// เผื่อเวลาของเครื่องกับ YouTube ไม่ตรงกันพอดี
const READY_MARGIN: f64 = 0.5;
const MAX_WAIT: f64 = 120.0;
/// ไม่ใช้ URL ที่เหลืออายุน้อยกว่านี้ (วินาที) เพราะอาจหมดอายุกลางเพลง
const MIN_LIFETIME: f64 = 3600.0;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Stream {
    url: String,
    #[serde(default)]
    http_headers: HashMap<String, String>,
    filesize: Option<u64>,
    /// เวลา (Unix) ที่ YouTube เริ่มให้โหลด
    available_at: Option<f64>,
}

impl Stream {
    fn wait(&self, now: f64) -> Duration {
        let seconds = self
            .available_at
            .map_or(0.0, |ready| ready + READY_MARGIN - now);
        Duration::from_secs_f64(seconds.clamp(0.0, MAX_WAIT))
    }

    fn is_fresh(&self, now: f64) -> bool {
        let expires = url::Url::parse(&self.url).ok().and_then(|url| {
            let (_, value) = url.query_pairs().find(|(key, _)| key == "expire")?;
            value.parse::<f64>().ok()
        });
        expires.is_none_or(|expires| expires - now >= MIN_LIFETIME)
    }

    fn request(&self, client: reqwest::Client) -> HttpRequest {
        let headers: HeaderMap = self
            .http_headers
            .iter()
            .filter_map(|(name, value)| {
                Some((
                    HeaderName::from_bytes(name.as_bytes()).ok()?,
                    HeaderValue::from_str(value).ok()?,
                ))
            })
            .collect();
        HttpRequest {
            client,
            request: self.url.clone(),
            headers,
            content_length: self.filesize,
        }
    }
}

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

/// URL เสียงที่หาไว้แล้ว โดยใช้ URL ของวิดีโอเป็น key
#[derive(Default)]
pub struct Streams {
    client: reqwest::Client,
    known: Mutex<HashMap<String, Arc<OnceCell<Stream>>>>,
}

impl Streams {
    pub async fn insert(&self, video: String, stream: Stream) {
        let cell = Arc::new(OnceCell::new_with(Some(stream)));
        self.known.lock().await.insert(video, cell);
    }

    /// ลืมทุกเพลงยกเว้นที่ระบุ
    pub async fn keep_only(&self, videos: &[String]) {
        self.known
            .lock()
            .await
            .retain(|video, _| videos.contains(video));
    }

    /// ถ้ามีคนกำลังหา URL ของเพลงเดียวกันอยู่ จะรอผลเดียวกันแทนการเรียก yt-dlp ซ้ำ
    pub async fn get(&self, video: &str) -> Result<Stream, Msg> {
        let cell = {
            let mut known = self.known.lock().await;
            let cell = known.entry(video.to_owned()).or_default();
            if cell
                .get()
                .is_some_and(|stream| !stream.is_fresh(unix_now()))
            {
                *cell = Arc::default();
            }
            cell.clone()
        };
        cell.get_or_try_init(|| ytdlp::stream(video)).await.cloned()
    }

    async fn forget(&self, video: &str) {
        self.known.lock().await.remove(video);
    }

    pub fn input(self: &Arc<Self>, video: String) -> Input {
        Input::Lazy(Box::new(YoutubeAudio {
            streams: self.clone(),
            video,
        }))
    }
}

struct YoutubeAudio {
    streams: Arc<Streams>,
    video: String,
}

impl YoutubeAudio {
    async fn open(&self) -> Result<AudioStream<Box<dyn MediaSource>>, AudioStreamError> {
        let stream = self
            .streams
            .get(&self.video)
            .await
            .map_err(|error| AudioStreamError::Fail(error.key().into()))?;
        tokio::time::sleep(stream.wait(unix_now())).await;
        stream
            .request(self.streams.client.clone())
            .create_async()
            .await
    }
}

#[async_trait]
impl Compose for YoutubeAudio {
    fn create(&mut self) -> Result<AudioStream<Box<dyn MediaSource>>, AudioStreamError> {
        Err(AudioStreamError::Unsupported)
    }

    async fn create_async(
        &mut self,
    ) -> Result<AudioStream<Box<dyn MediaSource>>, AudioStreamError> {
        match self.open().await {
            Ok(audio) => Ok(audio),
            Err(error) => {
                // URL อาจใช้ไม่ได้แล้ว ลองหาใหม่อีกครั้งเดียว
                tracing::warn!("open audio, retrying once: {error}");
                self.streams.forget(&self.video).await;
                self.open().await
            }
        }
    }

    fn should_create_async(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use songbird::input::codecs::{get_codec_registry, get_probe};

    fn stream(expire: u32, available_at: Option<f64>) -> Stream {
        Stream {
            url: format!("https://example.com/audio?expire={expire}"),
            http_headers: HashMap::from([("User-Agent".into(), "test".into())]),
            filesize: Some(10),
            available_at,
        }
    }

    #[test]
    fn waits_until_the_stream_is_available() {
        let wait = |at, now| stream(0, at).wait(now).as_secs_f64();
        assert_eq!(wait(Some(114.0), 100.0), 14.5);
        assert_eq!(wait(Some(90.0), 100.0), 0.0);
        assert_eq!(wait(None, 100.0), 0.0);
        assert_eq!(wait(Some(1e12), 100.0), MAX_WAIT);
    }

    #[test]
    fn urls_close_to_expiry_are_not_reused() {
        assert!(stream(10_000, None).is_fresh(1_000.0));
        assert!(!stream(10_000, None).is_fresh(9_000.0));
    }

    #[test]
    fn request_keeps_headers_and_size() {
        let request = stream(1, None).request(reqwest::Client::new());
        assert_eq!(request.headers["user-agent"], "test");
        assert_eq!(request.content_length, Some(10));
    }

    #[tokio::test]
    async fn prepared_streams_are_reused_until_dropped() {
        let streams = Streams::default();
        let ready = stream(u32::MAX, None);
        for video in ["a", "b"] {
            streams.insert(video.into(), ready.clone()).await;
        }
        assert_eq!(streams.get("a").await, Ok(ready));
        streams.keep_only(&["b".into()]).await;
        let known = streams.known.lock().await;
        assert_eq!(known.keys().collect::<Vec<_>>(), ["b"]);
    }

    /// ใช้เพลงที่ YouTube บังคับรอ: ขอทันทีจะได้ 403
    #[tokio::test]
    #[ignore = "ต้องใช้อินเทอร์เน็ตและ yt-dlp"]
    async fn real_songs_that_need_waiting_can_be_decoded() {
        let streams = Arc::new(Streams::default());
        let play = |id: &'static str| {
            let input = streams.input(crate::links::video_url(id));
            async move {
                let input = input
                    .make_playable_async(get_codec_registry(), get_probe())
                    .await
                    .unwrap_or_else(|error| panic!("{id}: {error}"));
                assert!(input.is_playable());
            }
        };
        tokio::join!(
            play("dQw4w9WgXcQ"),
            play("kJQP7kiw5Fk"),
            play("9bZkp7q19f0")
        );
    }
}
