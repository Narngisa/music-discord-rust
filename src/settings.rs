//! ค่าที่ผู้ใช้ปรับได้ใน `config.json` (ไม่มีความลับ ความลับอยู่ใน `.env`)

use std::{fs, io::ErrorKind, path::Path};

use serde::Deserialize;

pub const FILE: &str = "config.json";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub room_name: String,
    pub room_topic: String,
    embed_color: String,
    pub default_volume: u8,
    pub playlist_limit: usize,
    pub idle_seconds: u64,
    pub notice_seconds: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            room_name: "music-room".into(),
            room_topic: "วางลิงก์ YouTube เพื่อเพิ่มเพลง".into(),
            embed_color: "#5865F2".into(),
            default_volume: 50,
            playlist_limit: 20,
            idle_seconds: 120,
            notice_seconds: 8,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(json) => Self::parse(&json),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("อ่านไฟล์ไม่ได้: {error}")),
        }
    }

    fn parse(json: &str) -> Result<Self, String> {
        let settings: Self = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let checks = [
            (
                (1..=100).contains(&settings.room_name.trim().chars().count()),
                "room_name ต้องยาว 1-100 ตัวอักษร",
            ),
            (
                settings.room_topic.chars().count() <= 1024,
                "room_topic ต้องยาวไม่เกิน 1024 ตัวอักษร",
            ),
            (
                parse_color(&settings.embed_color).is_some(),
                "embed_color ต้องอยู่ในรูป #RRGGBB",
            ),
            (
                settings.default_volume <= 100,
                "default_volume ต้องอยู่ระหว่าง 0-100",
            ),
            (
                (1..=100).contains(&settings.playlist_limit),
                "playlist_limit ต้องอยู่ระหว่าง 1-100",
            ),
            (
                (1..=86_400).contains(&settings.idle_seconds),
                "idle_seconds ต้องอยู่ระหว่าง 1-86400",
            ),
            (
                (1..=300).contains(&settings.notice_seconds),
                "notice_seconds ต้องอยู่ระหว่าง 1-300",
            ),
        ];
        match checks.into_iter().find(|(valid, _)| !valid) {
            Some((_, problem)) => Err(problem.into()),
            None => Ok(settings),
        }
    }

    pub fn color(&self) -> u32 {
        parse_color(&self.embed_color).unwrap_or_default()
    }

    /// ชื่อห้องแบบที่ Discord เก็บจริง: ตัวเล็ก และใช้ขีดแทนช่องว่าง
    pub fn channel_name(&self) -> String {
        self.room_name
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
    }
}

fn parse_color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(hex, 16).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_matches_the_defaults() {
        assert_eq!(
            Settings::parse(include_str!("../config.json")),
            Ok(Settings::default())
        );
    }

    #[test]
    fn missing_file_and_missing_keys_use_defaults() {
        let missing = Path::new("does-not-exist/config.json");
        assert_eq!(Settings::load(missing), Ok(Settings::default()));
        let settings = Settings::parse(r#"{"room_name": "My  Songs"}"#).unwrap();
        assert_eq!(settings.channel_name(), "my-songs");
        assert_eq!(settings.default_volume, 50);
    }

    #[test]
    fn invalid_values_name_the_problem() {
        for (json, key) in [
            (r#"{"room_name": " "}"#, "room_name"),
            (r#"{"embed_color": "blue"}"#, "embed_color"),
            (r##"{"embed_color": "#+12345"}"##, "embed_color"),
            (r#"{"default_volume": 101}"#, "default_volume"),
            (r#"{"playlist_limit": 0}"#, "playlist_limit"),
            (r#"{"idle_seconds": 0}"#, "idle_seconds"),
            (r#"{"notice_seconds": 0}"#, "notice_seconds"),
            (r#"{"rom_name": "typo"}"#, "rom_name"),
        ] {
            let error = Settings::parse(json).unwrap_err();
            assert!(error.contains(key), "{json}: {error}");
        }
        assert!(Settings::parse("{").is_err());
    }

    #[test]
    fn color_is_hex() {
        assert_eq!(Settings::default().color(), 0x5865F2);
    }
}
