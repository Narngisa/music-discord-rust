//! ค่าที่ผู้ใช้ปรับได้ใน `config.json` (ไม่มีความลับ ความลับอยู่ใน `.env`)

use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path, time::Duration};

use serde::Deserialize;

use crate::{
    images::Images,
    messages::{self, Msg},
    panel::Tone,
    player::LoopMode,
};

pub const FILE: &str = "config.json";

/// ชื่อเดิมของทุกคำสั่ง ใช้เป็น key ใน `commands`
pub const COMMANDS: [&str; 12] = [
    "setmusicroom",
    "play",
    "pause",
    "resume",
    "skip",
    "previous",
    "stop",
    "queue",
    "nowplaying",
    "loop",
    "volume",
    "help",
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub room_name: String,
    pub room_topic: String,
    embed_color: String,
    pub default_volume: u8,
    pub playlist_limit: usize,
    pub idle_seconds: u64,
    /// เวลาที่คำตอบปกติในห้องเพลงแสดงอยู่
    reply_seconds: u64,
    /// เวลาที่คำเตือนและข้อผิดพลาดแสดงอยู่
    notice_seconds: u64,
    pub images: Images,
    commands: BTreeMap<String, String>,
    /// เฉพาะข้อความที่ผู้ใช้ใส่ ที่เหลือใช้ค่าเริ่มต้นใน `Msg`
    messages: BTreeMap<String, String>,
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
            reply_seconds: 3,
            notice_seconds: 10,
            images: Images::default(),
            commands: BTreeMap::new(),
            messages: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(json) => {
                let mut settings = Self::parse(&json)?;
                settings
                    .images
                    .load(path.parent().unwrap_or(Path::new("")))?;
                Ok(settings)
            }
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
                (1..=300).contains(&settings.reply_seconds),
                "reply_seconds ต้องอยู่ระหว่าง 1-300",
            ),
            (
                (1..=300).contains(&settings.notice_seconds),
                "notice_seconds ต้องอยู่ระหว่าง 1-300",
            ),
        ];
        match checks.into_iter().find(|(valid, _)| !valid) {
            Some((_, problem)) => Err(problem.into()),
            None => {
                settings.check_commands()?;
                settings.check_messages()?;
                Ok(settings)
            }
        }
    }

    fn check_commands(&self) -> Result<(), String> {
        if let Some(key) = self
            .commands
            .keys()
            .find(|key| !COMMANDS.contains(&key.as_str()))
        {
            return Err(format!("commands ไม่มีคำสั่งชื่อ {key}"));
        }
        for (index, key) in COMMANDS.into_iter().enumerate() {
            let name = self.command(key);
            if !is_command_name(name) {
                return Err(format!(
                    "commands.{key} ต้องยาว 1-32 ตัว ใช้ได้เฉพาะตัวอักษร ตัวเลข - _ และห้ามมีตัวพิมพ์ใหญ่"
                ));
            }
            if COMMANDS[..index]
                .iter()
                .any(|other| self.command(other) == name)
            {
                return Err(format!("commands มีชื่อ {name} ซ้ำกัน"));
            }
        }
        Ok(())
    }

    fn check_messages(&self) -> Result<(), String> {
        self.messages.iter().try_for_each(|(key, text)| {
            Msg::from_key(key)
                .ok_or_else(|| format!("messages ไม่มีข้อความชื่อ {key}"))?
                .check(text)
        })
    }

    /// ข้อความที่ผู้ใช้เห็น โดยเติมค่าลงในช่อง `{ชื่อ}`
    pub fn text(&self, message: Msg, values: &[(&str, &str)]) -> String {
        let template = self
            .messages
            .get(message.key())
            .map_or(message.default_text(), String::as_str);
        messages::fill(template, values)
    }

    /// ข้อความในห้องเพลงแสดงนานเท่าไรก่อนลบตัวเอง
    pub fn lifetime(&self, tone: Tone) -> Duration {
        Duration::from_secs(match tone {
            Tone::Normal => self.reply_seconds,
            Tone::Warning | Tone::Error => self.notice_seconds,
        })
    }

    pub fn loop_name(&self, mode: LoopMode) -> String {
        let message = match mode {
            LoopMode::Off => Msg::LoopOff,
            LoopMode::Track => Msg::LoopTrack,
            LoopMode::Queue => Msg::LoopQueue,
        };
        self.text(message, &[])
    }

    /// ชื่อที่ใช้จริงของคำสั่ง
    pub fn command<'a>(&'a self, key: &'a str) -> &'a str {
        self.commands.get(key).map_or(key, String::as_str)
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

/// ตามกฎชื่อ slash command ของ Discord ซึ่งรับสระและวรรณยุกต์ไทยด้วย
fn is_command_name(name: &str) -> bool {
    (1..=32).contains(&name.chars().count())
        && name.to_lowercase() == name
        && name.chars().all(|c| {
            c.is_alphanumeric()
                || matches!(c, '-' | '_' | '\u{0E01}'..='\u{0E3A}' | '\u{0E40}'..='\u{0E5B}')
        })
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
    fn shipped_file_is_valid() {
        let settings = Settings::load(Path::new(FILE)).unwrap();
        assert!(settings.images.idle.url().is_some());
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
            (r#"{"reply_seconds": 0}"#, "reply_seconds"),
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

    #[test]
    fn commands_can_be_renamed() {
        let json =
            r#"{"commands": {"play": "เล่น", "skip": "ข้าม-เพลง", "stop": "pause", "pause": "p"}}"#;
        let settings = Settings::parse(json).unwrap();
        assert_eq!(settings.command("play"), "เล่น");
        assert_eq!(settings.command("stop"), "pause");
        assert_eq!(settings.command("help"), "help");
    }

    #[test]
    fn bad_command_names_are_rejected() {
        for (json, problem) in [
            (r#"{"commands": {"plya": "x"}}"#, "plya"),
            (r#"{"commands": {"play": ""}}"#, "commands.play"),
            (r#"{"commands": {"play": "Play"}}"#, "commands.play"),
            (r#"{"commands": {"play": "play song"}}"#, "commands.play"),
            (r#"{"commands": {"play": "/play"}}"#, "commands.play"),
            (r#"{"commands": {"play": "skip"}}"#, "ซ้ำกัน"),
        ] {
            let error = Settings::parse(json).unwrap_err();
            assert!(error.contains(problem), "{json}: {error}");
        }
        let long = format!(r#"{{"commands": {{"play": "{}"}}}}"#, "a".repeat(33));
        assert!(Settings::parse(&long).is_err());
    }

    #[test]
    fn shipped_file_lists_every_command_and_message() {
        let json: serde_json::Value = serde_json::from_str(include_str!("../config.json")).unwrap();
        for command in COMMANDS {
            assert!(json["commands"][command].is_string(), "{command}");
        }
        for message in Msg::ALL {
            assert!(
                json["messages"][message.key()].is_string(),
                "{}",
                message.key()
            );
        }
    }

    #[test]
    fn messages_can_be_changed() {
        let settings =
            Settings::parse(r#"{"messages": {"skipped": "ไปละ {title}", "loop_off": "ปิด"}}"#)
                .unwrap();
        assert_eq!(settings.text(Msg::Skipped, &[("title", "a")]), "ไปละ a");
        assert_eq!(settings.loop_name(LoopMode::Off), "ปิด");
        assert_eq!(settings.loop_name(LoopMode::Track), "track");
        for (json, problem) in [
            (r#"{"messages": {"skiped": "x"}}"#, "skiped"),
            (r#"{"messages": {"skipped": "{name}"}}"#, "{name}"),
        ] {
            assert!(Settings::parse(json).unwrap_err().contains(problem));
        }
    }

    #[test]
    fn problems_stay_longer_than_normal_replies() {
        let seconds = |tone| Settings::default().lifetime(tone).as_secs();
        assert_eq!(seconds(Tone::Normal), 3);
        assert_eq!(seconds(Tone::Warning), 10);
        assert_eq!(seconds(Tone::Error), 10);
    }
}
