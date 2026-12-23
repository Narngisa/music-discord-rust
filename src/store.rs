use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Deserialize;
use serenity::all::{ChannelId, GuildId, MessageId};

use crate::player::{LoopMode, Snapshot, Track};

pub const FOLDER: &str = "data";
const OLD_FILE: &str = "bot.db";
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

type Error = Box<dyn std::error::Error + Send + Sync>;

pub fn open_all(folder: &Path, guilds: &[GuildId]) -> Result<Vec<(GuildId, Store)>, Error> {
    fs::create_dir_all(folder)?;
    if let Some(&first) = guilds.first() {
        adopt_old_file(folder, first)
            .map_err(|error| format!("{}: {error}", folder.join(OLD_FILE).display()))?;
    }
    let mut stores = Vec::new();
    for &guild in guilds {
        let path = file(folder, guild);
        let store = Store::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        stores.push((guild, store));
    }
    if let Some((_, store)) = stores.first() {
        adopt_old_panel(folder, store)?;
    }
    Ok(stores)
}

fn file(folder: &Path, guild: GuildId) -> PathBuf {
    folder.join(format!("{guild}.db"))
}

fn adopt_old_file(folder: &Path, guild: GuildId) -> Result<(), Error> {
    let (old, new) = (folder.join(OLD_FILE), file(folder, guild));
    if !old.exists() || new.exists() {
        return Ok(());
    }
    Connection::open(&old)?.execute_batch("PRAGMA journal_mode = DELETE;")?;
    fs::rename(&old, &new)?;
    tracing::info!("moved {} to {}", old.display(), new.display());
    Ok(())
}

fn adopt_old_panel(folder: &Path, store: &Store) -> Result<(), Error> {
    let old = folder.join(OLD_PANEL_FILE);
    let Ok(json) = fs::read(&old) else {
        return Ok(());
    };
    if store.panel()?.is_none() {
        match serde_json::from_slice(&json) {
            Ok(panel) => store.save_panel(&panel)?,
            Err(error) => tracing::warn!("ignore {OLD_PANEL_FILE}: {error}"),
        }
    }
    fs::rename(&old, old.with_extension("json.old"))?;
    Ok(())
}

impl Store {
    fn open(path: &Path) -> Result<Self, Error> {
        let db = Connection::open(path)?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db: Mutex::new(db) })
    }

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
            self.open_all(&[1]).remove(0)
        }

        fn open_all(&self, guilds: &[u64]) -> Vec<Store> {
            let guilds: Vec<_> = guilds.iter().copied().map(GuildId::new).collect();
            let stores = open_all(&self.0, &guilds).unwrap();
            stores.into_iter().map(|(_, store)| store).collect()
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

    fn panel(id: u64) -> Panel {
        Panel {
            channel_id: ChannelId::new(id),
            message_id: MessageId::new(id + 1),
        }
    }

    #[test]
    fn servers_do_not_share_data() {
        let folder = Folder::new("servers");
        let stores = folder.open_all(&[1, 2]);
        stores[0].save_panel(&panel(10)).unwrap();
        stores[1].save_panel(&panel(20)).unwrap();
        drop(stores);
        let stores = folder.open_all(&[2, 1, 3]);
        let panels: Vec<_> = stores.iter().map(|store| store.panel().unwrap()).collect();
        assert_eq!(panels, [Some(panel(20)), Some(panel(10)), None]);
    }

    #[test]
    fn old_database_moves_to_the_first_server_only() {
        let folder = Folder::new("old-db");
        let old = folder.0.join(OLD_FILE);
        Store::open(&old).unwrap().save_panel(&panel(10)).unwrap();

        let stores = folder.open_all(&[1, 2]);
        assert_eq!(stores[0].panel().unwrap(), Some(panel(10)));
        assert_eq!(stores[1].panel().unwrap(), None);
        assert!(!old.exists());
        drop(stores);
        assert_eq!(folder.open_all(&[3, 1])[0].panel().unwrap(), None);
    }

    #[test]
    fn old_panel_file_is_imported_once() {
        let folder = Folder::new("panel");
        let old = folder.0.join(OLD_PANEL_FILE);
        fs::write(&old, r#"{"channel_id": "10", "message_id": "11"}"#).unwrap();
        let stores = folder.open_all(&[1, 2]);
        assert_eq!(stores[0].panel().unwrap(), Some(panel(10)));
        assert_eq!(stores[1].panel().unwrap(), None);
        assert!(!old.exists());
        drop(stores);
        assert_eq!(folder.open_all(&[3])[0].panel().unwrap(), None);
    }

    #[test]
    fn broken_files_are_reported_or_ignored() {
        let folder = Folder::new("broken");
        fs::write(folder.0.join(OLD_PANEL_FILE), "{broken").unwrap();
        assert_eq!(folder.open().panel().unwrap(), None);
        fs::write(folder.0.join("2.db"), "not a database".repeat(100)).unwrap();
        let error = open_all(&folder.0, &[GuildId::new(2)]).err().unwrap();
        assert!(error.to_string().contains("2.db"), "{error}");
    }
}
