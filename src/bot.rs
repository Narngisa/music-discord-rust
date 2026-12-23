//! เชื่อม `Player` เข้ากับ Discord, songbird และ yt-dlp

use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use serenity::{
    all::{
        Channel, ChannelId, ChannelType, Context, CreateAllowedMentions, CreateChannel,
        CreateEmbed, CreateMessage, EditChannel, EditMessage, GuildId, Message, UserId,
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
    panel::{self, Action, Reply, Tone, View},
    player::{PauseError, Player},
    settings::Settings,
    store::{self, Panel},
    voice_rules::{Denied, IdleTimer, authorize, is_idle},
    ytdlp,
};

const PANEL_FILE: &str = "data/panel.json";
/// หน้าอื่นนอกจากหน้าหลักกลับเองเมื่อไม่มีใครกดต่อ
const VIEW_TIME: Duration = Duration::from_secs(30);
/// Discord จำกัดการเปลี่ยนชื่อห้อง (ราว 2 ครั้งต่อ 10 นาที) จึงไม่รอนาน
const RENAME_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Bot {
    ctx: Context,
    pub guild: GuildId,
    settings: Settings,
    voice: Arc<Songbird>,
    http: reqwest::Client,
    state: Mutex<State>,
    panel: Mutex<Option<Panel>>,
    panel_changed: Notify,
}

struct State {
    player: Player,
    handle: Option<TrackHandle>,
    /// ห้องที่ใช้แจ้งเมื่อเพลงเล่นไม่ได้
    notice_channel: Option<ChannelId>,
    idle: IdleTimer,
    view: View,
    /// เวลาที่กลับหน้าหลัก
    view_ends: Option<Instant>,
}

impl Bot {
    pub fn start(
        ctx: Context,
        guild: GuildId,
        voice: Arc<Songbird>,
        settings: Settings,
    ) -> Arc<Self> {
        let panel = store::load(Path::new(PANEL_FILE)).unwrap_or_else(|error| {
            tracing::error!("read {PANEL_FILE}: {error}; run /setmusicroom again");
            None
        });
        let bot = Arc::new(Self {
            ctx,
            guild,
            voice,
            http: reqwest::Client::new(),
            state: Mutex::new(State {
                player: Player::new(settings.default_volume),
                handle: None,
                notice_channel: None,
                idle: IdleTimer::default(),
                view: View::Main,
                view_ends: None,
            }),
            settings,
            panel: Mutex::new(panel),
            panel_changed: Notify::new(),
        });
        bot.panel_changed.notify_one();
        tokio::spawn(bot.clone().update_panel_forever());
        tokio::spawn(bot.clone().watch_clock_forever());
        bot
    }

    pub fn embed(&self, reply: Reply) -> CreateEmbed {
        reply.embed(self.settings.color())
    }

    // ---- คำสั่งและปุ่ม ----

    pub async fn perform(self: &Arc<Self>, action: Action, user: UserId) -> Reply {
        let mut state = self.state.lock().await;
        if !action.is_read_only()
            && let Err(denied) = self.authorize(user)
        {
            return Reply::warning(denied.message());
        }

        let reply = match action {
            Action::Queue => return panel::queue_reply(&state.player),
            Action::NowPlaying => return panel::now_playing(&state.player),
            Action::Help => return panel::help(self.settings.playlist_limit),
            Action::Pause => match state.player.set_paused(true) {
                Ok(()) => {
                    control(&state, TrackHandle::pause);
                    Reply::normal("หยุดเพลงชั่วคราวแล้ว")
                }
                Err(PauseError::Unchanged) => Reply::warning("เพลงหยุดชั่วคราวอยู่แล้ว"),
                Err(PauseError::NothingPlaying) => Reply::warning("ไม่มีเพลงเล่นอยู่"),
            },
            Action::Resume => match state.player.set_paused(false) {
                Ok(()) => {
                    control(&state, TrackHandle::play);
                    Reply::normal("เล่นเพลงต่อแล้ว")
                }
                Err(PauseError::Unchanged) => Reply::warning("เพลงกำลังเล่นอยู่แล้ว"),
                Err(PauseError::NothingPlaying) => Reply::warning("ไม่มีเพลงเล่นอยู่"),
            },
            Action::Skip => match state.player.skip() {
                Some(track) => {
                    self.play_current(&mut state).await;
                    let next = match state.player.current() {
                        Some(next) => format!("เพลงต่อไป: {}", panel::line(next)),
                        None => "ไม่มีเพลงถัดไป".into(),
                    };
                    Reply::normal(format!("ข้าม {} แล้ว\n{next}", panel::title(&track)))
                }
                None => Reply::warning("ไม่มีเพลงให้ข้าม"),
            },
            Action::Stop => {
                self.leave(&mut state).await;
                Reply::normal("หยุดเพลง ล้างคิว และออกจากห้องเสียงแล้ว")
            }
            Action::Jump(id) => {
                if state.player.jump(id) {
                    self.play_current(&mut state).await;
                    let track = state.player.current().map(panel::line);
                    Reply::normal(format!("ข้ามไปเล่น {}", track.unwrap_or_default()))
                } else {
                    Reply::warning("เพลงนี้ไม่อยู่ในคิวแล้ว")
                }
            }
            Action::Loop(mode) => {
                state.player.set_loop(mode);
                Reply::normal(format!("Loop: {}", mode.name()))
            }
            Action::SetVolume(volume) => {
                state.player.set_volume(volume);
                apply_volume(&state)
            }
        };
        self.panel_changed.notify_one();
        reply
    }

    /// ทำตามปุ่มหรือเมนู แล้วพา Embed กลับหน้าหลัก คืนเฉพาะเรื่องที่ต้องบอกคนกด
    pub async fn press(self: &Arc<Self>, action: Action, user: UserId) -> Option<Reply> {
        let reply = self.perform(action, user).await;
        if reply.tone != Tone::Normal {
            return Some(reply);
        }
        self.show(View::Main).await;
        None
    }

    /// เปลี่ยนหน้าของ Embed ห้องเพลง
    pub async fn open(&self, view: View, user: UserId) -> Option<Reply> {
        if view == View::Loop
            && let Err(denied) = self.check_control(user)
        {
            return Some(denied);
        }
        self.show(view).await;
        None
    }

    async fn show(&self, view: View) {
        let mut state = self.state.lock().await;
        state.view = view;
        state.view_ends = (view != View::Main).then(|| Instant::now() + VIEW_TIME);
        self.panel_changed.notify_one();
    }

    pub fn check_control(&self, user: UserId) -> Result<(), Reply> {
        self.authorize(user)
            .map(drop)
            .map_err(|denied| Reply::warning(denied.message()))
    }

    /// ไม่รอ lock เพราะ Discord ให้เปิด popup ภายใน 3 วินาที
    pub fn volume_now(&self) -> Option<u8> {
        Some(self.state.try_lock().ok()?.player.volume())
    }

    pub async fn play(self: &Arc<Self>, link: &Link, user: UserId, channel: ChannelId) -> Reply {
        self.try_play(link, user, channel)
            .await
            .unwrap_or_else(|problem| problem)
    }

    async fn try_play(
        self: &Arc<Self>,
        link: &Link,
        user: UserId,
        channel: ChannelId,
    ) -> Result<Reply, Reply> {
        let limit = self.settings.playlist_limit;
        let denied = |denied: Denied| Reply::warning(denied.message());
        self.authorize(user).map_err(denied)?;
        let found = ytdlp::resolve(link, user.get(), limit)
            .await
            .map_err(Reply::error)?;

        let mut state = self.state.lock().await;
        // ตรวจซ้ำ เพราะคนหรือบอทอาจย้ายห้องระหว่างรอ yt-dlp
        let voice_channel = self.authorize(user).map_err(denied)?;
        self.join(voice_channel).await.map_err(Reply::error)?;

        let mut lines = vec![match found.tracks.as_slice() {
            [track] => format!("เพิ่ม {} แล้ว", panel::line(track)),
            tracks => format!("เพิ่ม {} เพลงแล้ว", tracks.len()),
        }];
        if found.truncated {
            lines.push(format!("playlist ยาวเกินกำหนด ใช้เฉพาะ {limit} เพลงแรก"));
        }
        if found.unplayable > 0 {
            lines.push(format!(
                "ข้าม {} รายการที่เล่นไม่ได้หรือเป็นไลฟ์สด",
                found.unplayable
            ));
        }

        state.notice_channel = Some(channel);
        if state.player.enqueue(found.tracks) {
            self.play_current(&mut state).await;
        }
        self.panel_changed.notify_one();
        let text = lines.join("\n");
        Ok(if lines.len() > 1 {
            Reply::warning(text)
        } else {
            Reply::normal(text)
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
        let mut reply = match links::find_link(&message.content) {
            None => Reply::warning("ห้องนี้รับเฉพาะลิงก์ YouTube"),
            Some(link) => {
                self.play(&link, message.author.id, message.channel_id)
                    .await
            }
        };
        // เพิ่มเพลงสำเร็จไม่ต้องแจ้ง เพราะ Embed ของห้องอัปเดตให้เห็นอยู่แล้ว
        if reply.tone != Tone::Normal {
            reply.text = format!("<@{}> {}", message.author.id, reply.text);
            self.notify(message.channel_id, reply);
        }
    }

    pub async fn set_music_room(&self) -> Result<Reply, serenity::Error> {
        let mut panel = self.panel.lock().await;
        let mut room = None;
        if let Some(saved) = *panel
            && let Some(channel) = exists(self.ctx.http.get_channel(saved.channel_id).await)?
        {
            let renamed = self.apply_room_settings(channel).await;
            let message = self
                .ctx
                .http
                .get_message(saved.channel_id, saved.message_id)
                .await;
            if exists(message)?.is_some() {
                self.panel_changed.notify_one();
                let text = format!("ใช้ห้องเดิม <#{}>", saved.channel_id);
                return Ok(match renamed {
                    Ok(()) => Reply::normal(text),
                    Err(problem) => Reply::warning(format!("{text}\n{problem}")),
                });
            }
            room = Some(saved.channel_id);
        }

        let channel_id = match room {
            Some(id) => id,
            None => {
                let channel = CreateChannel::new(self.settings.channel_name())
                    .kind(ChannelType::Text)
                    .topic(&self.settings.room_topic);
                self.guild.create_channel(&self.ctx, channel).await?.id
            }
        };
        let content = {
            let state = self.state.lock().await;
            CreateMessage::new()
                .embed(self.panel_embed(&state))
                .components(panel::components(&state.player, state.view))
        };
        let message = channel_id.send_message(&self.ctx, content).await?;
        let saved = Panel {
            channel_id,
            message_id: message.id,
        };
        *panel = Some(saved);
        Ok(match store::save(Path::new(PANEL_FILE), &saved) {
            Ok(()) => Reply::normal(format!("ห้องเพลงพร้อมใช้ที่ <#{channel_id}>")),
            Err(error) => {
                tracing::error!("write {PANEL_FILE}: {error}");
                Reply::warning(format!(
                    "ห้องเพลงพร้อมใช้ที่ <#{channel_id}> แต่บันทึกไฟล์ไม่ได้ บอทจะลืมห้องนี้หลังรีสตาร์ต"
                ))
            }
        })
    }

    fn panel_embed(&self, state: &State) -> CreateEmbed {
        panel::embed(
            &state.player,
            state.view,
            self.settings.playlist_limit,
            self.settings.color(),
        )
    }

    /// ปรับชื่อและคำอธิบายของห้องเดิมให้ตรงกับ `config.json`
    async fn apply_room_settings(&self, channel: Channel) -> Result<(), &'static str> {
        let Channel::Guild(mut channel) = channel else {
            return Ok(());
        };
        let name = self.settings.channel_name();
        let topic = self.settings.room_topic.trim();
        if channel.name == name && channel.topic.as_deref().unwrap_or_default() == topic {
            return Ok(());
        }
        let edit = channel.edit(&self.ctx, EditChannel::new().name(name).topic(topic));
        match tokio::time::timeout(RENAME_TIMEOUT, edit).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                tracing::warn!("rename music room: {error}");
                Err("แต่เปลี่ยนชื่อห้องไม่ได้ ตรวจสิทธิ์ Manage Channels")
            }
            Err(_) => Err("แต่ Discord จำกัดการเปลี่ยนชื่อห้อง ลองใหม่ใน 10 นาที"),
        }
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
                        .embed(self.panel_embed(&state))
                        .components(panel::components(&state.player, state.view))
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
    fn notify(&self, channel: ChannelId, reply: Reply) {
        let embed = self.embed(reply);
        let lifetime = Duration::from_secs(self.settings.notice_seconds);
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let message = CreateMessage::new()
                .embed(embed)
                .allowed_mentions(CreateAllowedMentions::new());
            match channel.send_message(&ctx, message).await {
                Ok(message) => {
                    tokio::time::sleep(lifetime).await;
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
                    Reply::error(format!("เล่น {} ไม่ได้ ตัดออกจากคิวแล้ว", panel::title(&track))),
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

    async fn watch_clock_forever(self: Arc<Self>) {
        let limit = Duration::from_secs(self.settings.idle_seconds);
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            let mut state = self.state.lock().await;
            if state.view_ends.is_some_and(|end| Instant::now() >= end) {
                state.view = View::Main;
                state.view_ends = None;
                self.panel_changed.notify_one();
            }
            let idle = self
                .listeners()
                .is_some_and(|listeners| is_idle(listeners, state.player.current().is_some()));
            if state.idle.update(idle, Instant::now(), limit) {
                tracing::info!("idle; leaving voice");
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

fn apply_volume(state: &State) -> Reply {
    let volume = state.player.volume();
    control(state, |handle| handle.set_volume(gain(volume)));
    Reply::normal(format!("Volume: {volume}%"))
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
