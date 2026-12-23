//! เชื่อม `Player` เข้ากับ Discord, songbird และ yt-dlp

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use serenity::{
    all::{
        ChannelId, ChannelType, Context, CreateAllowedMentions, CreateChannel, CreateMessage,
        EditMessage, GuildId, Message, UserId,
    },
    async_trait,
};
use songbird::{
    Event, EventContext, EventHandler, Songbird, TrackEvent,
    input::YoutubeDl,
    tracks::{PlayMode, TrackHandle},
};
use tokio::sync::{Mutex, Notify};

use crate::{
    links::{self, Link},
    panel::{self, Action},
    player::{LoopMode, PauseError, Player},
    store::{self, Panel},
    voice_rules::{Denied, IdleTimer, authorize, is_idle},
    ytdlp::{self, PLAYLIST_LIMIT},
};

const PANEL_FILE: &str = "data/panel.json";
const NOTICE_TIME: Duration = Duration::from_secs(8);

pub struct Bot {
    ctx: Context,
    pub guild: GuildId,
    voice: Arc<Songbird>,
    http: reqwest::Client,
    state: Mutex<State>,
    panel: Mutex<Option<Panel>>,
    panel_changed: Notify,
}

#[derive(Default)]
struct State {
    player: Player,
    handle: Option<TrackHandle>,
    /// ห้องที่ใช้แจ้งเมื่อเพลงเล่นไม่ได้
    notice_channel: Option<ChannelId>,
    idle: IdleTimer,
}

pub struct Played {
    pub message: String,
    /// มีเรื่องที่ผู้ใช้ควรรู้ เช่น playlist ถูกตัด
    pub warning: Option<String>,
}

impl Bot {
    pub fn start(ctx: Context, guild: GuildId, voice: Arc<Songbird>) -> Arc<Self> {
        let panel = store::load(Path::new(PANEL_FILE)).unwrap_or_else(|error| {
            tracing::error!("read {PANEL_FILE}: {error}; run /setmusicroom again");
            None
        });
        let bot = Arc::new(Self {
            ctx,
            guild,
            voice,
            http: reqwest::Client::new(),
            state: Mutex::default(),
            panel: Mutex::new(panel),
            panel_changed: Notify::new(),
        });
        bot.panel_changed.notify_one();
        tokio::spawn(bot.clone().update_panel_forever());
        tokio::spawn(bot.clone().watch_idle_forever());
        bot
    }

    // ---- คำสั่งและปุ่ม ----

    pub async fn perform(self: &Arc<Self>, action: Action, user: UserId) -> String {
        let mut state = self.state.lock().await;
        if !action.is_read_only()
            && let Err(denied) = self.authorize(user)
        {
            return denied.message().into();
        }

        let reply = match action {
            Action::Queue => return panel::queue_reply(&state.player),
            Action::NowPlaying => return panel::now_playing(&state.player),
            Action::Help => return panel::HELP.into(),
            Action::Pause => match state.player.set_paused(true) {
                Ok(()) => {
                    control(&state, TrackHandle::pause);
                    "หยุดเพลงชั่วคราวแล้ว".into()
                }
                Err(PauseError::Unchanged) => "เพลงหยุดชั่วคราวอยู่แล้ว".into(),
                Err(PauseError::NothingPlaying) => "ไม่มีเพลงเล่นอยู่".into(),
            },
            Action::Resume => match state.player.set_paused(false) {
                Ok(()) => {
                    control(&state, TrackHandle::play);
                    "เล่นเพลงต่อแล้ว".into()
                }
                Err(PauseError::Unchanged) => "เพลงกำลังเล่นอยู่แล้ว".into(),
                Err(PauseError::NothingPlaying) => "ไม่มีเพลงเล่นอยู่".into(),
            },
            Action::Skip => match state.player.skip() {
                Some(track) => {
                    self.play_current(&mut state).await;
                    let next = match state.player.current() {
                        Some(next) => format!("เพลงต่อไป: {}", panel::line(next)),
                        None => "ไม่มีเพลงถัดไป".into(),
                    };
                    format!("ข้าม {} แล้ว\n{next}", panel::title(&track))
                }
                None => "ไม่มีเพลงให้ข้าม".into(),
            },
            Action::Stop => {
                self.leave(&mut state).await;
                "หยุดเพลง ล้างคิว และออกจากห้องเสียงแล้ว".into()
            }
            Action::Loop(mode) => {
                let mode: LoopMode = mode.unwrap_or_else(|| state.player.loop_mode().next());
                state.player.set_loop(mode);
                format!("Loop: {}", mode.name())
            }
            Action::SetVolume(volume) => {
                state.player.set_volume(volume);
                apply_volume(&state)
            }
            Action::ChangeVolume(delta) => {
                state.player.change_volume(delta);
                apply_volume(&state)
            }
        };
        self.panel_changed.notify_one();
        reply
    }

    pub async fn play(
        self: &Arc<Self>,
        link: &Link,
        user: UserId,
        channel: ChannelId,
    ) -> Result<Played, String> {
        self.authorize(user).map_err(|denied| denied.message())?;
        let found = ytdlp::resolve(link, user.get()).await?;

        let mut state = self.state.lock().await;
        // ตรวจซ้ำ เพราะคนหรือบอทอาจย้ายห้องระหว่างรอ yt-dlp
        let voice_channel = self.authorize(user).map_err(|denied| denied.message())?;
        self.join(voice_channel).await?;

        let message = match found.tracks.as_slice() {
            [track] => format!("เพิ่ม {} แล้ว", panel::line(track)),
            tracks => format!("เพิ่ม {} เพลงแล้ว", tracks.len()),
        };
        let mut warnings = Vec::new();
        if found.truncated {
            warnings.push(format!(
                "playlist ยาวเกินกำหนด ใช้เฉพาะ {PLAYLIST_LIMIT} เพลงแรก"
            ));
        }
        if found.unplayable > 0 {
            warnings.push(format!(
                "ข้าม {} รายการที่เล่นไม่ได้หรือเป็นไลฟ์สด",
                found.unplayable
            ));
        }

        state.notice_channel = Some(channel);
        if state.player.enqueue(found.tracks) {
            self.play_current(&mut state).await;
        }
        self.panel_changed.notify_one();
        Ok(Played {
            message,
            warning: (!warnings.is_empty()).then(|| warnings.join("\n")),
        })
    }

    // ---- ห้องเพลง ----

    /// รับข้อความในห้องเพลง ห้องอื่นไม่ยุ่ง
    pub async fn room_message(self: &Arc<Self>, message: &Message) {
        if message.guild_id != Some(self.guild) || message.author.bot {
            return;
        }
        let in_room =
            (*self.panel.lock().await).is_some_and(|panel| panel.channel_id == message.channel_id);
        if !in_room {
            return;
        }
        if let Err(error) = message.delete(&self.ctx).await {
            tracing::warn!("delete message in music room: {error}");
        }
        let notice = match links::find_link(&message.content) {
            None => Some("ห้องนี้รับเฉพาะลิงก์ YouTube".into()),
            Some(link) => match self
                .play(&link, message.author.id, message.channel_id)
                .await
            {
                Ok(played) => played.warning,
                Err(error) => Some(error),
            },
        };
        if let Some(text) = notice {
            self.notify(
                message.channel_id,
                format!("<@{}> {text}", message.author.id),
            );
        }
    }

    pub async fn set_music_room(&self) -> Result<String, serenity::Error> {
        let mut panel = self.panel.lock().await;
        let mut room = None;
        if let Some(saved) = *panel
            && exists(self.ctx.http.get_channel(saved.channel_id).await)?.is_some()
        {
            let message = self
                .ctx
                .http
                .get_message(saved.channel_id, saved.message_id)
                .await;
            if exists(message)?.is_some() {
                self.panel_changed.notify_one();
                return Ok(format!("ใช้ห้องเดิม <#{}>", saved.channel_id));
            }
            room = Some(saved.channel_id);
        }

        let channel_id = match room {
            Some(id) => id,
            None => {
                let channel = CreateChannel::new("music-room")
                    .kind(ChannelType::Text)
                    .topic("วางลิงก์ YouTube เพื่อเพิ่มเพลง");
                self.guild.create_channel(&self.ctx, channel).await?.id
            }
        };
        let content = {
            let state = self.state.lock().await;
            CreateMessage::new()
                .embed(panel::embed(&state.player))
                .components(panel::buttons())
        };
        let message = channel_id.send_message(&self.ctx, content).await?;
        let saved = Panel {
            channel_id,
            message_id: message.id,
        };
        *panel = Some(saved);
        Ok(match store::save(Path::new(PANEL_FILE), &saved) {
            Ok(()) => format!("ห้องเพลงพร้อมใช้ที่ <#{channel_id}>"),
            Err(error) => {
                tracing::error!("write {PANEL_FILE}: {error}");
                format!("ห้องเพลงพร้อมใช้ที่ <#{channel_id}> แต่บันทึกไฟล์ไม่ได้ บอทจะลืมห้องนี้หลังรีสตาร์ต")
            }
        })
    }

    /// รวมการเปลี่ยนที่เกิดติดกันเป็นการแก้ Embed ครั้งเดียว ลดโอกาสชน rate limit
    async fn update_panel_forever(self: Arc<Self>) {
        loop {
            self.panel_changed.notified().await;
            let saved = *self.panel.lock().await;
            if let Some(saved) = saved {
                let content = {
                    let state = self.state.lock().await;
                    EditMessage::new()
                        .embed(panel::embed(&state.player))
                        .components(panel::buttons())
                };
                if let Err(error) = saved
                    .channel_id
                    .edit_message(&self.ctx, saved.message_id, content)
                    .await
                {
                    tracing::warn!("update music panel: {error}");
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    /// ส่งข้อความสั้นที่ลบตัวเอง
    fn notify(&self, channel: ChannelId, text: String) {
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let message = CreateMessage::new()
                .content(text)
                .allowed_mentions(CreateAllowedMentions::new());
            match channel.send_message(&ctx, message).await {
                Ok(message) => {
                    tokio::time::sleep(NOTICE_TIME).await;
                    if let Err(error) = message.delete(&ctx).await {
                        tracing::warn!("delete notice: {error}");
                    }
                }
                Err(error) => tracing::warn!("send notice: {error}"),
            }
        });
    }

    // ---- เสียง ----

    async fn join(&self, channel: ChannelId) -> Result<(), String> {
        if let Some(call) = self.voice.get(self.guild)
            && call.lock().await.current_connection().is_some()
        {
            return Ok(());
        }
        match self.voice.join(self.guild, channel).await {
            Ok(call) => {
                if let Err(error) = call.lock().await.deafen(true).await {
                    tracing::warn!("deafen: {error}");
                }
                Ok(())
            }
            Err(error) => {
                tracing::error!("join voice: {error}");
                self.disconnect().await;
                Err("เข้าห้องเสียงไม่ได้ ตรวจสิทธิ์ Connect และ Speak ของบอท".into())
            }
        }
    }

    /// หยุดเสียงเดิม แล้วเริ่มเพลงปัจจุบันของ `Player` ถ้ามี
    async fn play_current(self: &Arc<Self>, state: &mut State) {
        if let Some(old) = state.handle.take() {
            let _ = old.stop();
        }
        let Some(track) = state.player.current() else {
            return;
        };
        let Some(call) = self.voice.get(self.guild) else {
            tracing::error!("no voice call; clearing the player");
            state.player.stop();
            return;
        };
        let input = YoutubeDl::new(self.http.clone(), track.url.clone())
            .user_args(vec!["--match-filter".into(), "!is_live".into()]);
        let audio = songbird::tracks::Track::from(input).volume(gain(state.player.volume()));
        let handle = call.lock().await.play(audio);
        for event in [TrackEvent::End, TrackEvent::Error] {
            let ended = TrackEnded {
                bot: self.clone(),
                play_id: state.player.play_id(),
            };
            if let Err(error) = handle.add_event(Event::Track(event), ended) {
                tracing::error!("watch track: {error}");
            }
        }
        state.handle = Some(handle);
    }

    async fn track_ended(self: Arc<Self>, play_id: u64, failed: bool) {
        let mut state = self.state.lock().await;
        if state.player.play_id() != play_id {
            return; // ถูก skip หรือ stop ไปแล้ว
        }
        if failed {
            if let Some(track) = state.player.fail()
                && let Some(channel) = state.notice_channel
            {
                self.notify(
                    channel,
                    format!("เล่น {} ไม่ได้ ตัดออกจากคิวแล้ว", panel::title(&track)),
                );
            }
        } else {
            state.player.finish();
        }
        self.play_current(&mut state).await;
        self.panel_changed.notify_one();
    }

    async fn leave(&self, state: &mut State) {
        state.player.stop();
        if let Some(handle) = state.handle.take() {
            let _ = handle.stop();
        }
        state.idle = IdleTimer::default();
        self.disconnect().await;
        self.panel_changed.notify_one();
    }

    async fn disconnect(&self) {
        if self.voice.get(self.guild).is_some()
            && let Err(error) = self.voice.remove(self.guild).await
        {
            tracing::warn!("leave voice: {error}");
        }
    }

    pub async fn shutdown(&self) {
        self.leave(&mut *self.state.lock().await).await;
    }

    /// บอทถูกตัดออกจากห้องเสียงโดยคนอื่น
    pub async fn disconnected(&self) {
        let mut state = self.state.lock().await;
        if self
            .voice_channel(self.ctx.cache.current_user().id)
            .is_none()
            && self.voice.get(self.guild).is_some()
        {
            self.leave(&mut state).await;
        }
    }

    async fn watch_idle_forever(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let mut state = self.state.lock().await;
            let idle = self
                .listeners()
                .is_some_and(|listeners| is_idle(listeners, state.player.current().is_some()));
            if state.idle.update(idle, Instant::now()) {
                tracing::info!("idle for two minutes; leaving voice");
                self.leave(&mut state).await;
            }
        }
    }

    // ---- ข้อมูลห้องเสียงจาก cache ----

    fn authorize(&self, user: UserId) -> Result<ChannelId, Denied> {
        let bot = self.ctx.cache.current_user().id;
        authorize(self.voice_channel(user), self.voice_channel(bot))
    }

    fn voice_channel(&self, user: UserId) -> Option<ChannelId> {
        let guild = self.ctx.cache.guild(self.guild)?;
        guild.voice_states.get(&user)?.channel_id
    }

    /// จำนวนคน (ไม่นับบอท) ในห้องเดียวกับบอท หรือ `None` ถ้าบอทไม่ได้อยู่ในห้อง
    fn listeners(&self) -> Option<usize> {
        let channel = self.voice_channel(self.ctx.cache.current_user().id)?;
        let guild = self.ctx.cache.guild(self.guild)?;
        let is_bot = |id: &UserId| guild.members.get(id).is_some_and(|m| m.user.bot);
        Some(
            guild
                .voice_states
                .iter()
                .filter(|(id, voice)| voice.channel_id == Some(channel) && !is_bot(id))
                .count(),
        )
    }
}

struct TrackEnded {
    bot: Arc<Bot>,
    play_id: u64,
}

#[async_trait]
impl EventHandler for TrackEnded {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<Event> {
        // เพลงที่ error ส่งทั้ง End และ Error จึงดูจากสถานะจริง ไม่ใช่ชื่อ event
        let mut failed = false;
        if let EventContext::Track([(state, _), ..]) = ctx
            && let PlayMode::Errored(error) = &state.playing
        {
            tracing::warn!("track failed: {error}");
            failed = true;
        }
        // แยก task เพื่อไม่ให้ songbird ต้องรอ lock ของเรา
        tokio::spawn(self.bot.clone().track_ended(self.play_id, failed));
        None
    }
}

fn gain(volume: u8) -> f32 {
    f32::from(volume) / 100.0
}

fn apply_volume(state: &State) -> String {
    let volume = state.player.volume();
    control(state, |handle| handle.set_volume(gain(volume)));
    format!("Volume: {volume}%")
}

/// ถ้าเพลงเพิ่งจบพอดี คำสั่งจะล้มเหลว ซึ่งไม่เป็นไรเพราะ event จบเพลงจะตามมา
fn control(state: &State, command: impl FnOnce(&TrackHandle) -> songbird::tracks::TrackResult<()>) {
    if let Some(Err(error)) = state.handle.as_ref().map(command) {
        tracing::debug!("control track: {error}");
    }
}

/// แยก "ไม่มีแล้ว" (404) ออกจากปัญหาอื่น จะได้ไม่สร้างห้องซ้ำตอนเน็ตล่ม
fn exists<T>(result: Result<T, serenity::Error>) -> Result<Option<T>, serenity::Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(serenity::Error::Http(error))
            if error.status_code().is_some_and(|code| code.as_u16() == 404) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
