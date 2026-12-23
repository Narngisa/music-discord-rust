//! จำห้องเพลง คิว และการตั้งค่าเครื่องเล่นไว้ใน SQLite

use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Deserialize;
use serenity::all::{ChannelId, MessageId};

use crate::player::{LoopMode, Snapshot, Track};

pub const FILE: &str = "data/bot.db";
/// ที่เก็บห้องเพลงของรุ่นก่อน อ่านครั้งเดียวเพื่อย้ายข้อมูล
const OLD_PANEL_FILE: &str = "panel.json";

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    CREATE TABLE IF NOT EXISTS panel (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        channel_id INTEGER NOT NULL,
        message_id INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS session (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        loop_mode TEXT NOT NULL,
        volume INTEGER NOT NULL,
        paused INTEGER NOT NULL,
        voice_channel INTEGER,
        notice_channel INTEGER
    );
    CREATE TABLE IF NOT EXISTS tracks (
        place TEXT NOT NULL CHECK (place IN ('current', 'queue', 'history')),
        position INTEGER NOT NULL,
        track_id INTEGER NOT NULL,
        title TEXT NOT NULL,
        url TEXT NOT NULL,
        seconds INTEGER,
        cover TEXT NOT NULL,
        requester INTEGER NOT NULL,
        PRIMARY KEY (place, position)
    );
";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Panel {
    pub channel_id: ChannelId,
    pub message_id: MessageId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub player: Snapshot,
    pub voice_channel: Option<ChannelId>,
    pub notice_channel: Option<ChannelId>,
}

pub struct Store {
    db: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let folder = path.parent().unwrap_or(Path::new(""));
        fs::create_dir_all(folder)?;
        let db = Connection::open(path)?;
        db.execute_batch(SCHEMA)?;
        let store = Self { db: Mutex::new(db) };
        if store.panel()?.is_none()
            && let Ok(json) = fs::read(folder.join(OLD_PANEL_FILE))
        {
            match serde_json::from_slice(&json) {
                Ok(panel) => store.save_panel(&panel)?,
                Err(error) => tracing::warn!("ignore {OLD_PANEL_FILE}: {error}"),
            }
        }
        Ok(store)
    }

    /// ทุกการเขียนเป็น transaction ข้อมูลจึงไม่ค้างครึ่งทางแม้ lock เคยเสีย
    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn panel(&self) -> rusqlite::Result<Option<Panel>> {
        self.db()
            .query_row("SELECT channel_id, message_id FROM panel", [], |row| {
                Ok(Panel {
                    channel_id: ChannelId::new(id(row, 0)?),
                    message_id: MessageId::new(id(row, 1)?),
                })
            })
            .optional()
    }

    pub fn save_panel(&self, panel: &Panel) -> rusqlite::Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO panel VALUES (1, ?1, ?2)",
            params![
                panel.channel_id.get().cast_signed(),
                panel.message_id.get().cast_signed()
            ],
        )?;
        Ok(())
    }

    pub fn session(&self) -> rusqlite::Result<Option<Session>> {
        let db = self.db();
        let found = db
            .query_row(
                "SELECT loop_mode, volume, paused, voice_channel, notice_channel FROM session",
                [],
                |row| {
                    let mode: String = row.get(0)?;
                    Ok(Session {
                        player: Snapshot {
                            current: None,
                            queue: Vec::new(),
                            history: Vec::new(),
                            loop_mode: LoopMode::ALL
                                .into_iter()
                                .find(|known| known.name() == mode)
                                .unwrap_or_default(),
                            volume: row.get(1)?,
                            paused: row.get(2)?,
                        },
                        voice_channel: channel(row, 3)?,
                        notice_channel: channel(row, 4)?,
                    })
                },
            )
            .optional()?;
        let Some(mut session) = found else {
            return Ok(None);
        };
        let mut query = db.prepare(
            "SELECT track_id, title, url, seconds, cover, requester, place
             FROM tracks ORDER BY place, position",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let track = Track {
                id: id(row, 0)?,
                title: row.get(1)?,
                url: row.get(2)?,
                seconds: row.get::<_, Option<i64>>(3)?.map(i64::cast_unsigned),
                cover: row.get(4)?,
                requester: id(row, 5)?,
            };
            match row.get::<_, String>(6)?.as_str() {
                "current" => session.player.current = Some(track),
                "queue" => session.player.queue.push(track),
                _ => session.player.history.push(track),
            }
        }
        Ok(Some(session))
    }

    pub fn save_session(&self, session: &Session) -> rusqlite::Result<()> {
        let mut db = self.db();
        let change = db.transaction()?;
        let player = &session.player;
        let channel = |id: Option<ChannelId>| id.map(|id| id.get().cast_signed());
        change.execute(
            "INSERT OR REPLACE INTO session VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![
                player.loop_mode.name(),
                player.volume,
                player.paused,
                channel(session.voice_channel),
                channel(session.notice_channel),
            ],
        )?;
        change.execute("DELETE FROM tracks", [])?;
        {
            let mut insert = change
                .prepare_cached("INSERT INTO tracks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?;
            for (place, tracks) in [
                ("current", player.current.as_slice()),
                ("queue", &player.queue),
                ("history", &player.history),
            ] {
                for (position, track) in (0_i64..).zip(tracks) {
                    insert.execute(params![
                        place,
                        position,
                        track.id.cast_signed(),
                        track.title,
                        track.url,
                        track.seconds.map(u64::cast_signed),
                        track.cover,
                        track.requester.cast_signed(),
                    ])?;
                }
            }
        }
        change.commit()
    }
}

/// SQLite เก็บเลข 64 บิตแบบมีเครื่องหมายเท่านั้น
fn id(row: &Row<'_>, index: usize) -> rusqlite::Result<u64> {
    row.get(index).map(i64::cast_unsigned)
}

fn channel(row: &Row<'_>, index: usize) -> rusqlite::Result<Option<ChannelId>> {
    let id: Option<i64> = row.get(index)?;
    Ok(id.map(|id| ChannelId::new(id.cast_unsigned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("discord-bot-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn open(&self) -> Store {
            Store::open(&self.0.join("bot.db")).unwrap()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn track(id: u64) -> Track {
        Track {
            id,
            title: format!("เพลง '{id}'"),
            url: format!("https://youtu.be/{id}"),
            seconds: (id != 2).then_some(id * 60),
            cover: "https://i/cover.jpg".into(),
            requester: u64::MAX - id,
        }
    }

    #[test]
    fn session_survives_reopening_in_order() {
        let folder = Folder::new("session");
        assert_eq!(folder.open().session().unwrap(), None);

        let mut session = Session {
            player: Snapshot {
                current: Some(track(3)),
                queue: (4..20).map(track).collect(),
                history: vec![track(2), track(1)],
                loop_mode: LoopMode::Queue,
                volume: 70,
                paused: true,
            },
            voice_channel: Some(ChannelId::new(10)),
            notice_channel: None,
        };
        folder.open().save_session(&session).unwrap();
        assert_eq!(folder.open().session().unwrap(), Some(session.clone()));

        session.player.current = None;
        session.player.queue.clear();
        session.player.history.clear();
        folder.open().save_session(&session).unwrap();
        assert_eq!(folder.open().session().unwrap(), Some(session));
    }

    #[test]
    fn old_panel_file_is_imported_once_and_kept() {
        let folder = Folder::new("panel");
        let old = folder.0.join(OLD_PANEL_FILE);
        fs::write(&old, r#"{"channel_id": "10", "message_id": "11"}"#).unwrap();
        let panel = |id| Panel {
            channel_id: ChannelId::new(id),
            message_id: MessageId::new(id + 1),
        };
        let store = folder.open();
        assert_eq!(store.panel().unwrap(), Some(panel(10)));
        store.save_panel(&panel(20)).unwrap();
        assert_eq!(folder.open().panel().unwrap(), Some(panel(20)));
        assert!(old.exists());
    }

    #[test]
    fn broken_files_are_reported_or_ignored() {
        let folder = Folder::new("broken");
        fs::write(folder.0.join(OLD_PANEL_FILE), "{broken").unwrap();
        assert_eq!(folder.open().panel().unwrap(), None);
        let path = folder.0.join("other.db");
        fs::write(&path, "not a database".repeat(100)).unwrap();
        assert!(Store::open(&path).is_err());
    }
}
