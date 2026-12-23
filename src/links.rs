//! แยกลิงก์ YouTube และสร้าง URL ใหม่จาก ID ที่ตรวจแล้ว
//! จึงไม่มีข้อความดิบจากผู้ใช้ถูกส่งต่อไปยัง yt-dlp

use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Video(String),
    Playlist { list: String, video: Option<String> },
}

impl Link {
    pub fn url(&self) -> String {
        match self {
            Self::Video(id) => video_url(id),
            // Mix (RD...) เปิดเป็นหน้า playlist ไม่ได้ ต้องมีเพลงตั้งต้น
            Self::Playlist {
                list,
                video: Some(id),
            } if list.starts_with("RD") => format!("{}&list={list}", video_url(id)),
            Self::Playlist { list, .. } => format!("https://www.youtube.com/playlist?list={list}"),
        }
    }
}

pub fn video_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// หาลิงก์เพลงแรกในข้อความ
pub fn find_link(text: &str) -> Option<Link> {
    text.split_whitespace()
        .find_map(|word| parse_link(word.trim_matches(['<', '>'])))
}

pub fn parse_link(text: &str) -> Option<Link> {
    let url = Url::parse(text).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let mut path = url.path_segments()?.filter(|part| !part.is_empty());
    let first = path.next();
    let query = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };

    let video = match url.host_str()? {
        "youtu.be" => first.map(str::to_owned),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => match first {
            Some("watch") => query("v"),
            Some("shorts" | "live") => path.next().map(str::to_owned),
            Some("playlist") => None,
            _ => return None,
        },
        _ => return None,
    }
    .filter(|id| id.len() == 11 && is_id(id));

    match query("list").filter(|id| is_id(id)) {
        Some(list) => Some(Link::Playlist { list, video }),
        None => video.map(Link::Video),
    }
}

pub fn is_id(id: &str) -> bool {
    (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    #[test]
    fn accepts_every_supported_video_form() {
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10",
            "http://youtube.com/watch?v=dQw4w9WgXcQ",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
        ] {
            assert_eq!(parse_link(url), Some(Link::Video(ID.into())), "{url}");
        }
    }

    #[test]
    fn video_with_list_is_the_whole_playlist() {
        let link = parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123").unwrap();
        assert_eq!(link.url(), "https://www.youtube.com/playlist?list=PL123");
        let short = parse_link("https://youtu.be/dQw4w9WgXcQ?list=PL123").unwrap();
        assert_eq!(short, link);
    }

    #[test]
    fn mix_keeps_its_seed_video() {
        let link = parse_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDabc").unwrap();
        assert_eq!(
            link.url(),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=RDabc"
        );
    }

    #[test]
    fn rejects_everything_else() {
        for text in [
            "hello",
            "--exec=ls",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com.evil.test/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXc%26",
            "https://www.youtube.com/playlist?list=a%20b",
            "https://www.youtube.com/@channel",
            "https://www.youtube.com/",
            "file:///watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(parse_link(text), None, "{text}");
        }
    }

    #[test]
    fn finds_link_inside_a_message() {
        assert_eq!(
            find_link("ฟังนี่ <https://youtu.be/dQw4w9WgXcQ> ดีมาก"),
            Some(Link::Video(ID.into()))
        );
        assert_eq!(find_link("ไม่มีลิงก์"), None);
    }
}
