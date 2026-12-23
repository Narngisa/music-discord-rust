//! ถามข้อมูลเพลงจาก yt-dlp (ตัวเสียงดึงทีหลังตอนจะเล่น)

use std::{process::Stdio, time::Duration};

use serde::Deserialize;
use tokio::{process::Command, time::timeout};

use crate::{
    audio::Stream,
    links::{Link, is_id, video_url},
    messages::Msg,
    player::Track,
};

/// เสียงล้วนก่อน ไม่มีจึงใช้ไฟล์ที่มีภาพ ไม่ใช้ HLS เพราะ songbird ถอดรหัสไม่ได้ทุกแบบ
const FORMAT: &str = "ba[protocol=https]/b[protocol=https]";
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub struct Found {
    pub tracks: Vec<Track>,
    /// playlist ยาวเกินกำหนดและถูกตัด
    pub truncated: bool,
    /// จำนวนรายการที่เล่นไม่ได้ เช่น ไลฟ์สดหรือวิดีโอส่วนตัว
    pub unplayable: usize,
    /// URL เสียงที่ได้มาพร้อมกัน มีเฉพาะลิงก์เพลงเดียว
    pub stream: Option<Stream>,
}

#[derive(Deserialize)]
struct Output {
    entries: Option<Vec<Option<Entry>>>,
    #[serde(flatten)]
    entry: Entry,
}

#[derive(Deserialize)]
struct Entry {
    id: Option<String>,
    title: Option<String>,
    duration: Option<f64>,
    live_status: Option<String>,
    is_live: Option<bool>,
    thumbnail: Option<String>,
    thumbnails: Option<Vec<Thumbnail>>,
}

#[derive(Deserialize)]
struct Thumbnail {
    url: String,
}

impl Entry {
    fn into_track(self, requester: u64) -> Option<Track> {
        let live = self.is_live == Some(true)
            || matches!(
                self.live_status.as_deref(),
                Some("is_live" | "is_upcoming" | "post_live")
            );
        let title = self.title?;
        if live || matches!(title.as_str(), "[Private video]" | "[Deleted video]") {
            return None;
        }
        let id = self.id.filter(|id| is_id(id))?;
        // yt-dlp เรียงภาพจากเล็กไปใหญ่
        let cover = self
            .thumbnail
            .or_else(|| Some(self.thumbnails?.pop()?.url))
            .filter(|url| url.starts_with("https://") && url.len() <= 2048)
            .unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
        Some(Track {
            id: 0,
            url: video_url(&id),
            cover,
            title,
            seconds: self.duration.map(|seconds| seconds as u64),
            requester,
        })
    }
}

fn parse(json: &[u8], requester: u64, limit: usize) -> serde_json::Result<Found> {
    let output: Output = serde_json::from_slice(json)?;
    let entries = output.entries.unwrap_or_else(|| vec![Some(output.entry)]);
    let truncated = entries.len() > limit;
    let taken = entries.len().min(limit);
    let tracks: Vec<_> = entries
        .into_iter()
        .take(limit)
        .filter_map(|entry| entry?.into_track(requester))
        .collect();
    Ok(Found {
        unplayable: taken - tracks.len(),
        stream: None,
        tracks,
        truncated,
    })
}

pub async fn resolve(link: &Link, requester: u64, limit: usize) -> Result<Found, Msg> {
    let playlist = matches!(link, Link::Playlist { .. });
    // ขอเกินมาหนึ่งรายการเพื่อรู้ว่า playlist ยาวเกินกำหนดหรือไม่
    let end = (limit + 1).to_string();
    let playlist_flag = if playlist {
        "--yes-playlist"
    } else {
        "--no-playlist"
    };
    let args = [
        "-J",
        "--flat-playlist",
        "--playlist-end",
        &end,
        playlist_flag,
    ];
    let output = run(&args, &link.url()).await?;
    let mut found = parse(&output, requester, limit).map_err(unreadable)?;
    if found.tracks.is_empty() {
        return Err(Msg::SourceEmpty);
    }
    if !playlist {
        found.stream = serde_json::from_slice(&output).ok();
    }
    Ok(found)
}

/// หา URL เสียงของวิดีโอเดียว
pub async fn stream(video: &str) -> Result<Stream, Msg> {
    let args = ["-j", "--no-playlist", "--match-filter", "!is_live"];
    let output = run(&args, video).await?;
    serde_json::from_slice(&output).map_err(unreadable)
}

fn unreadable(error: serde_json::Error) -> Msg {
    tracing::error!("parse yt-dlp output: {error}");
    Msg::SourceUnreadable
}

async fn run(args: &[&str], url: &str) -> Result<Vec<u8>, Msg> {
    let output = Command::new("yt-dlp")
        .args(["--no-warnings", "-f", FORMAT])
        .args(args)
        .args(["--", url])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = timeout(TIMEOUT, output)
        .await
        .map_err(|_| Msg::SourceTimeout)?
        .map_err(|error| {
            tracing::error!("run yt-dlp: {error}");
            Msg::SourceMissing
        })?;
    if !output.status.success() {
        tracing::warn!("yt-dlp: {}", String::from_utf8_lossy(&output.stderr).trim());
        return Err(Msg::SourceUnavailable);
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn playlist(count: usize) -> Vec<u8> {
        let entries: Vec<_> = (0..count)
            .map(|n| json!({"id": format!("video{n}"), "title": format!("{n}"), "duration": 61.5}))
            .collect();
        json!({"id": "PL", "title": "list", "entries": entries})
            .to_string()
            .into_bytes()
    }

    #[test]
    fn playlist_keeps_the_first_twenty() {
        let found = parse(&playlist(21), 7, 20).unwrap();
        assert_eq!(found.tracks.len(), 20);
        assert_eq!(found.tracks[19].title, "19");
        assert_eq!(found.tracks[0].seconds, Some(61));
        assert_eq!(found.tracks[0].requester, 7);
        assert!(found.truncated);
        assert_eq!(found.unplayable, 0);
    }

    #[test]
    fn exactly_twenty_is_not_truncated() {
        let found = parse(&playlist(20), 7, 20).unwrap();
        assert_eq!((found.tracks.len(), found.truncated), (20, false));
    }

    #[test]
    fn single_video() {
        let found = parse(
            br#"{"id":"abc","title":"song","live_status":"not_live"}"#,
            7,
            20,
        )
        .unwrap();
        assert_eq!(found.tracks[0].url, "https://www.youtube.com/watch?v=abc");
    }

    #[test]
    fn cover_uses_the_largest_image_or_a_fallback() {
        let json = json!({"entries": [
            {"id": "a", "title": "a", "thumbnail": "https://img/best.jpg"},
            {"id": "b", "title": "b", "thumbnails": [
                {"url": "https://img/small.jpg"}, {"url": "https://img/large.jpg"}]},
            {"id": "c", "title": "c", "thumbnails": []},
            {"id": "d", "title": "d", "thumbnail": "file:///etc/passwd"},
        ]});
        let found = parse(json.to_string().as_bytes(), 7, 20).unwrap();
        let covers: Vec<_> = found.tracks.iter().map(|t| t.cover.as_str()).collect();
        assert_eq!(
            covers,
            [
                "https://img/best.jpg",
                "https://img/large.jpg",
                "https://i.ytimg.com/vi/c/mqdefault.jpg",
                "https://i.ytimg.com/vi/d/mqdefault.jpg",
            ]
        );
    }

    #[test]
    fn live_and_unavailable_entries_are_dropped() {
        let json = json!({"entries": [
            {"id": "a", "title": "live", "live_status": "is_live"},
            {"id": "b", "title": "soon", "live_status": "is_upcoming"},
            {"id": "c", "title": "live", "is_live": true},
            {"id": "d", "title": "[Private video]"},
            {"id": "e", "title": null},
            null,
            {"id": "g", "title": "ended", "live_status": "was_live"},
        ]});
        let found = parse(json.to_string().as_bytes(), 7, 20).unwrap();
        assert_eq!(found.tracks.len(), 1);
        assert_eq!(found.tracks[0].title, "ended");
        assert_eq!(found.unplayable, 6);
    }

    /// ใช้อินเทอร์เน็ตจริง: `cargo test -- --ignored`
    #[tokio::test]
    #[ignore = "ต้องใช้อินเทอร์เน็ตและ yt-dlp"]
    async fn real_single_video_comes_with_its_stream() {
        let found = resolve(&Link::Video("dQw4w9WgXcQ".into()), 1, 20)
            .await
            .unwrap();
        assert_eq!(found.tracks.len(), 1);
        assert!(found.stream.is_some());
    }
}
