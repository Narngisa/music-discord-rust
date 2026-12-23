//! ภาพประกอบจากลิงก์ `https://` หรือไฟล์ในเครื่อง ซึ่งส่งแนบไปกับข้อความ

use std::{fs, path::Path, sync::Arc};

use serde::Deserialize;
use serenity::all::CreateAttachment;

use crate::panel::Tone;

/// ขนาดไฟล์แนบที่ Discord รับจากบอท
const MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum Image {
    #[default]
    None,
    Link(String),
    /// ไฟล์ที่ยังไม่ได้อ่าน
    Path(String),
    File {
        name: String,
        data: Arc<Vec<u8>>,
    },
}

impl From<String> for Image {
    fn from(source: String) -> Self {
        if source.is_empty() {
            Self::None
        } else if source.contains("://") {
            Self::Link(source)
        } else {
            Self::Path(source)
        }
    }
}

impl Image {
    /// URL ที่ใส่ในข้อความ ถ้าเป็นไฟล์ต้องแนบ `file()` ไปด้วย
    pub fn url(&self) -> Option<String> {
        match self {
            Self::None | Self::Path(_) => None,
            Self::Link(link) => Some(link.clone()),
            Self::File { name, .. } => Some(format!("attachment://{name}")),
        }
    }

    pub fn file(&self) -> Option<CreateAttachment> {
        match self {
            Self::File { name, data } => Some(CreateAttachment::bytes(data.to_vec(), name)),
            _ => None,
        }
    }

    fn load(&mut self, folder: &Path) -> Result<(), String> {
        match self {
            Self::Link(link) => {
                let valid = link.len() <= 2048
                    && url::Url::parse(link).is_ok_and(|url| url.scheme() == "https");
                if !valid {
                    return Err("ลิงก์ต้องขึ้นต้นด้วย https://".into());
                }
            }
            Self::Path(path) => {
                let extension = Path::new(path)
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .map(str::to_ascii_lowercase)
                    .filter(|e| ["jpg", "jpeg", "png", "gif", "webp"].contains(&e.as_str()))
                    .ok_or("ไฟล์ต้องเป็น jpg, png, gif หรือ webp")?;
                let data = fs::read(folder.join(&*path))
                    .map_err(|error| format!("อ่าน {path} ไม่ได้: {error}"))?;
                if data.len() > MAX_BYTES {
                    return Err(format!("{path} ใหญ่เกิน 10 MB"));
                }
                // ใช้ชื่อสั้นเสมอ เพราะ Discord เปลี่ยนอักขระพิเศษในชื่อไฟล์ แล้วภาพจะไม่ขึ้น
                *self = Self::File {
                    name: format!("image.{extension}"),
                    data: Arc::new(data),
                };
            }
            Self::None | Self::File { .. } => {}
        }
        Ok(())
    }
}

/// ภาพของแต่ละตำแหน่ง เว้นว่างคือไม่ใช้ภาพ
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Images {
    /// ภาพใหญ่ในห้องเพลงตอนไม่มีเพลง
    pub idle: Image,
    /// ภาพใหญ่ในหน้าวิธีใช้
    pub help: Image,
    /// ภาพเล็กของคำตอบแต่ละแบบ
    normal: Image,
    warning: Image,
    error: Image,
}

impl Images {
    pub fn thumbnail(&self, tone: Tone) -> &Image {
        match tone {
            Tone::Normal => &self.normal,
            Tone::Warning => &self.warning,
            Tone::Error => &self.error,
        }
    }

    /// ตรวจลิงก์และอ่านไฟล์ทั้งหมดไว้ในหน่วยความจำ
    pub fn load(&mut self, folder: &Path) -> Result<(), String> {
        for (key, image) in [
            ("idle", &mut self.idle),
            ("help", &mut self.help),
            ("normal", &mut self.normal),
            ("warning", &mut self.warning),
            ("error", &mut self.error),
        ] {
            image
                .load(folder)
                .map_err(|problem| format!("images.{key}: {problem}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(json: &str) -> Result<Images, String> {
        let mut images: Images = serde_json::from_str(json).map_err(|e| e.to_string())?;
        images.load(Path::new(env!("CARGO_MANIFEST_DIR")))?;
        Ok(images)
    }

    #[test]
    fn links_are_used_directly_and_files_are_attached() {
        let folder = std::env::temp_dir().join(format!("discord-bot-img-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("ภาพ 1.JPG"), b"data").unwrap();
        let mut images: Images =
            serde_json::from_str(r#"{"idle": "https://i/a.jpg", "help": "ภาพ 1.JPG"}"#).unwrap();
        images.load(&folder).unwrap();
        fs::remove_dir_all(folder).unwrap();

        assert_eq!(images.idle.url().as_deref(), Some("https://i/a.jpg"));
        assert!(images.idle.file().is_none());
        assert_eq!(images.help.url().as_deref(), Some("attachment://image.jpg"));
        let file = images.help.file().unwrap();
        assert_eq!((&*file.filename, &*file.data), ("image.jpg", &b"data"[..]));
        assert_eq!(images.normal.url(), None);
    }

    #[test]
    fn bad_images_name_the_problem() {
        for (json, problem) in [
            (r#"{"idle": "http://i/a.jpg"}"#, "images.idle"),
            (r#"{"error": "img/missing.jpg"}"#, "images.error"),
            (r#"{"help": "Cargo.toml"}"#, "images.help"),
            (r#"{"idel": ""}"#, "idel"),
        ] {
            assert!(load(json).unwrap_err().contains(problem), "{json}");
        }
    }
}
