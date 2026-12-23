//! จำห้องและข้อความ Embed ไว้ในไฟล์ JSON

use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};

use serde::{Deserialize, Serialize};
use serenity::all::{ChannelId, MessageId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Panel {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
}

pub fn load(path: &Path) -> io::Result<Option<Panel>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// เขียนไฟล์ชั่วคราวแล้วเปลี่ยนชื่อ ไฟล์เดิมจึงไม่เสียถ้าดับกลางคัน
pub fn save(path: &Path, panel: &Panel) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(panel)?)?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_reports_bad_json() {
        let dir = std::env::temp_dir().join(format!("discord-bot-test-{}", std::process::id()));
        let path = dir.join("nested/panel.json");
        assert_eq!(load(&path).unwrap(), None);

        for id in [10, 20] {
            let panel = Panel {
                channel_id: ChannelId::new(id),
                message_id: MessageId::new(id + 1),
            };
            save(&path, &panel).unwrap();
            assert_eq!(load(&path).unwrap(), Some(panel));
        }

        fs::write(&path, "{broken").unwrap();
        assert!(load(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
