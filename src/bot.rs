//! เชื่อม `Player` เข้ากับ Discord, songbird และ yt-dlp

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use serenity::{
    all::{
        Channel, ChannelId, ChannelType, Context, CreateAllowedMentions, CreateAttachment,
        CreateChannel, CreateEmbed, CreateMessage, EditAttachments, EditChannel, EditMessage,
        GuildId, Message, UserId,
    },
    async_trait,
};
use songbird::{
    Event, EventContext, EventHandler, Songbird, TrackEvent,
    tracks::{PlayMode, TrackHandle},
};
use tokio::sync::{Mutex, Notify};

use crate::{
    audio::Streams,
    links::{self, Link},
    messages::Msg,
    panel::{self, Action, Reply, Tone, View},
    player::{PauseError, Player},
    settings::Settings,
    store::{Panel, Session, Store},
    voice_rules::{Denied, IdleTimer, authorize, is_idle},
    ytdlp,
};

/// เมนู loop ปิดเองเมื่อไม่มีใครกดต่อ
const VIEW_TIME: Duration = Duration::from_secs(30);
/// Discord จำกัดการเปลี่ยนชื่อห้อง (ราว 2 ครั้งต่อ 10 นาที) จึงไม่รอนาน
const RENAME_TIMEOUT: Duration = Duration::from_secs(5);
/// เวลาที่รอข้อมูล server หลังเปิดบอท ก่อนเล่นคิวที่ค้างอยู่
const GUILD_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Bot {
    ctx: Context,
    pub guild: GuildId,
    pub settings: Settings,
    store: Store,
    voice: Arc<Songbird>,
    streams: Arc<Streams>,
    /// หาเพลงทีละลิงก์ คิวจึงเรียงตามลำดับที่สั่ง และไม่เปิด yt-dlp พร้อมกันหลายตัว
    /// ต้อง lock ก่อน `state` เสมอ
    lookup: Mutex<()>,
    state: Mutex<State>,
    panel: Mutex<Option<Panel>>,
    panel_changed: Notify,
}

struct State {
    player: Player,
    handle: Option<TrackHandle>,
    /// ห้องที่ใช้แจ้งเมื่อเพลงเล่นไม่ได้
    notice_channel: Option<ChannelId>,
    voice_channel: Option<ChannelId>,
    /// ผู้ใช้พักเพลงไว้เองก่อนรีสตาร์ต ต่างจากเพลงที่พักรอคนเข้าห้อง
    was_paused: bool,
    /// กำลังปิดบอท: คิวที่บันทึกไว้ต้องไม่เปลี่ยนอีก
    closing: bool,
    idle: IdleTimer,
    view: View,
    /// เวลาที่กลับหน้าหลัก
    view_ends: Option<Instant>,
}

impl State {
    /// มีเพลงจากก่อนรีสตาร์ตที่ยังไม่ได้เริ่มเล่น
    fn waiting(&self) -> bool {
        self.player.current().is_some() && self.handle.is_none()
    }
}

impl Bot {
    pub fn start(
        ctx: Context,
        guild: GuildId,
        voice: Arc<Songbird>,
        settings: Settings,
        store: Store,
    ) -> Result<Arc<Self>, rusqlite::Error> {
        let panel = store.panel()?;
        let saved = store.session()?;
        let was_paused = saved.as_ref().is_some_and(|saved| saved.player.paused);
        let (player, voice_channel, notice_channel) = match saved {
            Some(saved) => (
                Player::restore(saved.player),
                saved.voice_channel,
                saved.notice_channel,
            ),
            None => (Player::new(settings.default_volume), None, None),
        };
        let bot = Arc::new(Self {
            ctx,
            guild,
            store,
            voice,
            streams: Arc::default(),
            lookup: Mutex::new(()),
            state: Mutex::new(State {
                player,
                handle: None,
                notice_channel,
                voice_channel,
                was_paused,
                closing: false,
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
        if !was_paused {
            tokio::spawn(bot.clone().continue_after_restart());
        }
        Ok(bot)
    }

    /// เล่นคิวที่ค้างอยู่ต่อ ถ้ายังมีคนในห้องเสียงเดิม ไม่อย่างนั้นรอให้กดเล่นต่อ
    async fn continue_after_restart(self: Arc<Self>) {
        let deadline = Instant::now() + GUILD_TIMEOUT;
        while self.ctx.cache.guild(self.guild).is_none() {
            if Instant::now() >= deadline {
                tracing::warn!("server data did not arrive; the saved queue stays paused");
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let mut state = self.state.lock().await;
        let Some(channel) = state.voice_channel else {
            return;
        };
        if !state.waiting() || self.people_in(channel) == Some(0) {
            return;
        }
        if self.join(channel).await.is_err() {
            return; // `join` บันทึก log แล้ว
        }
        tracing::info!("continuing the saved queue");
        state.player.restart();
        self.play_current(&mut state).await;
        self.changed(&state);
    }

    /// เรียกทุกครั้งที่คิวหรือการตั้งค่าเปลี่ยน
    fn changed(&self, state: &State) {
        self.save(state);
        self.panel_changed.notify_one();
    }

    fn save(&self, state: &State) {
        if state.closing {
            return;
        }
        let bot = self.ctx.cache.current_user().id;
        let mut player = state.player.snapshot();
        if state.waiting() {
            player.paused = state.was_paused;
        }
        let session = Session {
            player,
            // อาจมีคนย้ายบอทไปห้องอื่น
            voice_channel: self.voice_channel(bot).or(state.voice_channel),
            notice_channel: state.notice_channel,
        };
        if let Err(error) = self.store.save_session(&session) {
            tracing::error!("save queue: {error}");
        }
    }

    pub fn embed(&self, reply: Reply) -> (CreateEmbed, Option<CreateAttachment>) {
        reply.embed(&self.settings)
    }

    fn normal(&self, message: Msg, values: &[(&str, &str)]) -> Reply {
        Reply::normal(self.settings.text(message, values))
    }

    fn warning(&self, message: Msg) -> Reply {
        Reply::warning(self.settings.text(message, &[]))
    }

    fn error(&self, message: Msg) -> Reply {
        Reply::error(self.settings.text(message, &[]))
    }

    // ---- คำสั่งและปุ่ม ----

    pub async fn perform(self: &Arc<Self>, action: Action, user: UserId) -> Reply {
        let mut state = self.state.lock().await;
        if !action.is_read_only() {
            let channel = match self.authorize(user) {
                Ok(channel) => channel,
                Err(denied) => return self.warning(denied.message()),
            };
            let starts = matches!(
                action,
                Action::Resume | Action::Skip | Action::Previous | Action::Jump(_)
            );
            if starts && state.waiting() {
                if let Err(problem) = self.join(channel).await {
                    return self.error(problem);
                }
                state.voice_channel = Some(channel);
            }
        }

        let reply = match action {
            Action::Queue => return panel::queue_reply(&state.player, &self.settings),
            Action::NowPlaying => return panel::now_playing(&state.player, &self.settings),
            Action::Help => return panel::help(&self.settings),
            Action::Pause => match state.player.set_paused(true) {
                Ok(()) => {
                    control(&state, TrackHandle::pause);
                    self.normal(Msg::Paused, &[])
                }
                Err(PauseError::Unchanged) => self.warning(Msg::AlreadyPaused),
                Err(PauseError::NothingPlaying) => self.warning(Msg::NothingPlaying),
            },
            Action::Resume if state.waiting() => {
                state.player.restart();
                self.play_current(&mut state).await;
                self.normal(Msg::Resumed, &[])
            }
            Action::Resume => match state.player.set_paused(false) {
                Ok(()) => {
                    control(&state, TrackHandle::play);
                    self.normal(Msg::Resumed, &[])
                }
                Err(PauseError::Unchanged) => self.warning(Msg::AlreadyPlaying),
                Err(PauseError::NothingPlaying) => self.warning(Msg::NothingPlaying),
            },
            Action::Skip => match state.player.skip() {
                Some(track) => {
                    self.play_current(&mut state).await;
                    let skipped = [("title", &*panel::title(&track))];
                    let next = match state.player.current() {
                        Some(next) => {
                            let line = panel::line(next, &self.settings);
                            self.settings.text(Msg::NextTrack, &[("title", &line)])
                        }
                        None => self.settings.text(Msg::NoNext, &[]),
                    };
                    let skipped = self.settings.text(Msg::Skipped, &skipped);
                    Reply::normal(format!("{skipped}\n{next}"))
                }
                None => self.warning(Msg::NothingToSkip),
            },
            Action::Previous => {
                if state.player.go_back() {
                    self.play_current(&mut state).await;
                    self.normal(Msg::WentBack, &[("title", &self.current_line(&state))])
                } else {
                    self.warning(Msg::NoPrevious)
                }
            }
            Action::Stop => {
                self.leave(&mut state).await;
                self.normal(Msg::Stopped, &[])
            }
            Action::Jump(id) => {
                if state.player.jump(id) {
                    self.play_current(&mut state).await;
                    self.normal(Msg::Jumped, &[("title", &self.current_line(&state))])
                } else {
                    self.warning(Msg::NotInQueue)
                }
            }
            Action::Loop(mode) => {
                state.player.set_loop(mode);
                self.normal(Msg::LoopSet, &[("mode", &self.settings.loop_name(mode))])
            }
            Action::SetVolume(volume) => {
                state.player.set_volume(volume);
                let volume = state.player.volume();
                control(&state, |handle| handle.set_volume(gain(volume)));
                self.normal(Msg::VolumeSet, &[("volume", &volume.to_string())])
            }
        };
        self.changed(&state);
        reply
    }

    fn current_line(&self, state: &State) -> String {
        state
            .player
            .current()
            .map(|track| panel::line(track, &self.settings))
            .unwrap_or_default()
    }

    /// ทำตามปุ่มหรือเมนู แล้วพา Embed กลับหน้าหลัก คืนเฉพาะเรื่องที่ต้องบอกคนกด
    pub async fn press(self: &Arc<Self>, action: Action, user: UserId) -> Option<Reply> {
        let reply = self.perform(action, user).await;
        if reply.tone != Tone::Normal {
            return Some(reply);
        }
        self.show(&mut *self.state.lock().await, View::Main);
        None
    }

    /// เปิดหรือปิดเมนูในกรอบห้องเพลง
    pub async fn open(&self, view: View, user: UserId) -> Option<Reply> {
        if view == View::Loop
            && let Err(denied) = self.check_control(user)
        {
            return Some(denied);
        }
        let mut state = self.state.lock().await;
        let view = state.view.toggled(view);
        self.show(&mut state, view);
        None
    }

    fn show(&self, state: &mut State, view: View) {
        state.view = view;
        state.view_ends = (view != View::Main).then(|| Instant::now() + VIEW_TIME);
        self.panel_changed.notify_one();
    }

    pub fn check_control(&self, user: UserId) -> Result<(), Reply> {
        self.authorize(user)
            .map(drop)
            .map_err(|denied| self.warning(denied.message()))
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
        let denied = |denied: Denied| self.warning(denied.message());
        self.authorize(user).map_err(denied)?;
        let _turn = self.lookup.lock().await;
        let found = ytdlp::resolve(link, user.get(), limit)
            .await
            .map_err(|problem| self.error(problem))?;

        let mut state = self.state.lock().await;
        // ตรวจซ้ำ เพราะคนหรือบอทอาจย้ายห้องระหว่างรอ yt-dlp
        let voice_channel = self.authorize(user).map_err(denied)?;
        self.join(voice_channel)
            .await
            .map_err(|problem| self.error(problem))?;

        let mut lines = vec![match found.tracks.as_slice() {
            [track] => {
                let line = panel::line(track, &self.settings);
                self.settings.text(Msg::AddedOne, &[("title", &line)])
            }
            tracks => {
                let count = tracks.len().to_string();
                self.settings.text(Msg::AddedMany, &[("count", &count)])
            }
        }];
        if found.truncated {
            let limit = limit.to_string();
            lines.push(self.settings.text(Msg::PlaylistCut, &[("limit", &limit)]));
        }
        if found.unplayable > 0 {
            let count = found.unplayable.to_string();
            lines.push(
                self.settings
                    .text(Msg::UnplayableSkipped, &[("count", &count)]),
            );
        }

        if let (Some(stream), [track]) = (found.stream, found.tracks.as_slice()) {
            self.streams.insert(track.url.clone(), stream).await;
        }
        state.notice_channel = Some(channel);
        state.voice_channel = Some(voice_channel);
        let waiting = state.waiting();
        if waiting {
            state.player.restart();
        }
        if state.player.enqueue(found.tracks) || waiting {
            self.play_current(&mut state).await;
        } else {
            self.prepare_next(&state).await;
        }
        self.changed(&state);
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
        let (channel, user) = (message.channel_id, message.author.id);
        let Some(link) = links::find_link(&message.content) else {
            let reply = self.warning(Msg::OnlyYoutube);
            self.notify(channel, None, self.address(user, reply));
            return;
        };
        let searching = self.address(user, self.normal(Msg::Searching, &[]));
        let shown = self.send_notice(channel, searching).await;
        let reply = self.play(&link, user, channel).await;
        self.notify(channel, shown, self.address(user, reply));
    }

    /// ใส่ชื่อคนที่ข้อความนี้ตอบถึง
    fn address(&self, user: UserId, mut reply: Reply) -> Reply {
        let user = format!("<@{user}>");
        let values = [("user", &*user), ("message", &*reply.text)];
        reply.text = self.settings.text(Msg::Notice, &values);
        reply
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
                let channel = format!("<#{}>", saved.channel_id);
                let text = self
                    .settings
                    .text(Msg::RoomReused, &[("channel", &channel)]);
                return Ok(match renamed {
                    Ok(()) => Reply::normal(text),
                    Err(problem) => {
                        let problem = self.settings.text(problem, &[]);
                        Reply::warning(format!("{text}\n{problem}"))
                    }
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
        let saved = self.send_panel(channel_id).await?;
        *panel = Some(saved);
        let channel = format!("<#{channel_id}>");
        let values = [("channel", &*channel)];
        Ok(match self.store.save_panel(&saved) {
            Ok(()) => self.normal(Msg::RoomReady, &values),
            Err(error) => {
                tracing::error!("save music room: {error}");
                Reply::warning(self.settings.text(Msg::RoomNotSaved, &values))
            }
        })
    }

    async fn send_panel(&self, channel_id: ChannelId) -> Result<Panel, serenity::Error> {
        let (body, file) = {
            let state = self.state.lock().await;
            (
                panel::message(&state.player, state.view, &self.settings),
                panel::file(&state.player, &self.settings),
            )
        };
        let message = self
            .ctx
            .http
            .send_message(channel_id, file.into_iter().collect(), &body)
            .await?;
        Ok(Panel {
            channel_id,
            message_id: message.id,
        })
    }

    /// ข้อความเดิมแก้เป็นรูปแบบใหม่ไม่ได้: ส่งอันใหม่ให้สำเร็จก่อน แล้วจึงลบอันเก่า
    async fn replace_panel(&self, old: Panel) -> Result<(), serenity::Error> {
        let mut panel = self.panel.lock().await;
        if *panel != Some(old) {
            return Ok(());
        }
        let new = self.send_panel(old.channel_id).await?;
        *panel = Some(new);
        if let Err(error) = self.store.save_panel(&new) {
            tracing::error!("save music room: {error}");
        }
        old.channel_id
            .delete_message(&self.ctx, old.message_id)
            .await
    }

    /// ปรับชื่อและคำอธิบายของห้องเดิมให้ตรงกับ `config.json`
    async fn apply_room_settings(&self, channel: Channel) -> Result<(), Msg> {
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
                Err(Msg::RenameFailed)
            }
            Err(_) => Err(Msg::RenameLimited),
        }
    }

    /// รวมการเปลี่ยนที่เกิดติดกันเป็นการแก้ Embed ครั้งเดียว ลดโอกาสชน rate limit
    async fn update_panel_forever(self: Arc<Self>) {
        loop {
            self.panel_changed.notified().await;
            let saved = *self.panel.lock().await;
            if let Some(saved) = saved {
                let (body, file) = {
                    let state = self.state.lock().await;
                    (
                        panel::edit(&state.player, state.view, &self.settings),
                        panel::file(&state.player, &self.settings),
                    )
                };
                let files = file.into_iter().collect();
                let edited = self
                    .ctx
                    .http
                    .edit_message(saved.channel_id, saved.message_id, &body, files)
                    .await;
                if let Err(error) = edited {
                    tracing::warn!("update music panel: {error}");
                    if has_status(&error, 400)
                        && let Err(error) = self.replace_panel(saved).await
                    {
                        tracing::error!("replace music panel: {error}");
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn send_notice(&self, channel: ChannelId, reply: Reply) -> Option<Message> {
        send_embed(&self.ctx, channel, self.embed(reply)).await
    }

    /// แสดงข้อความสั้นที่ลบตัวเอง ถ้ามี `shown` จะแก้ข้อความนั้นแทนการส่งใหม่
    fn notify(&self, channel: ChannelId, shown: Option<Message>, reply: Reply) {
        let lifetime = self.settings.lifetime(reply.tone);
        let embed = self.embed(reply);
        let ctx = self.ctx.clone();
        tokio::spawn(async move {
            let edited = match shown {
                Some(mut message) => {
                    let files = match embed.1.clone() {
                        Some(file) => EditAttachments::new().add(file),
                        None => EditAttachments::new(),
                    };
                    let edit = EditMessage::new().embed(embed.0.clone()).attachments(files);
                    match message.edit(&ctx, edit).await {
                        Ok(()) => Some(message),
                        Err(error) => {
                            tracing::warn!("edit notice: {error}");
                            // ลบของเดิมเผื่อยังอยู่ แล้วส่งใหม่ด้านล่าง
                            let _ = message.delete(&ctx).await;
                            None
                        }
                    }
                }
                None => None,
            };
            let message = match edited {
                Some(message) => Some(message),
                None => send_embed(&ctx, channel, embed).await,
            };
            if let Some(message) = message {
                tokio::time::sleep(lifetime).await;
                if let Err(error) = message.delete(&ctx).await {
                    tracing::warn!("delete notice: {error}");
                }
            }
        });
    }

    // ---- เสียง ----

    async fn join(&self, channel: ChannelId) -> Result<(), Msg> {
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
                Err(Msg::JoinFailed)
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
        let input = self.streams.input(track.url.clone());
        let audio = songbird::tracks::Track::from(input).volume(gain(state.player.volume()));
        let handle = call.lock().await.play(audio);
        for event in [TrackEvent::Playable, TrackEvent::End, TrackEvent::Error] {
            let watcher = TrackWatcher {
                bot: self.clone(),
                play_id: state.player.play_id(),
                ready: event == TrackEvent::Playable,
            };
            if let Err(error) = handle.add_event(Event::Track(event), watcher) {
                tracing::error!("watch track: {error}");
            }
        }
        state.handle = Some(handle);
        self.prepare_next(state).await;
    }

    /// หา URL ของเพลงถัดไปไว้ก่อน และเก็บของเพลงปัจจุบันกับเพลงก่อนหน้าไว้เผื่อเล่นซ้ำ
    async fn prepare_next(&self, state: &State) {
        let next = state.player.queue().front().map(|track| track.url.clone());
        let current = state.player.current().map(|track| track.url.clone());
        let previous = state.player.previous().map(|track| track.url.clone());
        let keep: Vec<_> = current
            .into_iter()
            .chain(next.clone())
            .chain(previous)
            .collect();
        self.streams.keep_only(&keep).await;
        if let Some(next) = next {
            let streams = self.streams.clone();
            tokio::spawn(async move {
                // ถ้าพลาดจะลองใหม่ตอนถึงคิว
                if let Err(error) = streams.get(&next).await {
                    tracing::warn!("prepare next track: {error:?}");
                }
            });
        }
    }

    async fn track_ready(self: Arc<Self>, play_id: u64) {
        let mut state = self.state.lock().await;
        if state.player.play_id() == play_id {
            state.player.set_ready();
            self.panel_changed.notify_one();
        }
    }

    async fn track_ended(self: Arc<Self>, play_id: u64, failed: bool) {
        let mut state = self.state.lock().await;
        if state.closing || state.player.play_id() != play_id {
            return; // ถูก skip หรือ stop ไปแล้ว
        }
        if failed {
            if let Some(track) = state.player.fail()
                && let Some(channel) = state.notice_channel
            {
                let title = panel::title(&track);
                let text = self.settings.text(Msg::TrackFailed, &[("title", &title)]);
                self.notify(channel, None, Reply::error(text));
            }
        } else {
            state.player.finish();
        }
        self.play_current(&mut state).await;
        self.changed(&state);
    }

    async fn leave(&self, state: &mut State) {
        state.player.stop();
        if let Some(handle) = state.handle.take() {
            let _ = handle.stop();
        }
        state.idle = IdleTimer::default();
        self.disconnect().await;
        self.changed(state);
    }

    async fn disconnect(&self) {
        if self.voice.get(self.guild).is_some()
            && let Err(error) = self.voice.remove(self.guild).await
        {
            tracing::warn!("leave voice: {error}");
        }
    }

    /// ออกจากห้องเสียงโดยเก็บคิวไว้เล่นต่อเมื่อเปิดใหม่
    pub async fn shutdown(&self) {
        let mut state = self.state.lock().await;
        self.save(&state);
        state.closing = true;
        if let Some(handle) = state.handle.take() {
            let _ = handle.stop();
        }
        self.disconnect().await;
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
            let idle = !state.closing
                && self.voice.get(self.guild).is_some()
                && self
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
        self.people_in(self.voice_channel(self.ctx.cache.current_user().id)?)
    }

    fn people_in(&self, channel: ChannelId) -> Option<usize> {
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

struct TrackWatcher {
    bot: Arc<Bot>,
    play_id: u64,
    /// เฝ้าตอนเสียงพร้อม ไม่ใช่ตอนจบ
    ready: bool,
}

#[async_trait]
impl EventHandler for TrackWatcher {
    async fn act(&self, ctx: &EventContext<'_>) -> Option<Event> {
        if self.ready {
            tokio::spawn(self.bot.clone().track_ready(self.play_id));
            return None;
        }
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

async fn send_embed(
    ctx: &Context,
    channel: ChannelId,
    (embed, file): (CreateEmbed, Option<CreateAttachment>),
) -> Option<Message> {
    let message = CreateMessage::new()
        .embed(embed)
        .files(file)
        .allowed_mentions(CreateAllowedMentions::new());
    channel
        .send_message(ctx, message)
        .await
        .inspect_err(|error| tracing::warn!("send notice: {error}"))
        .ok()
}

fn gain(volume: u8) -> f32 {
    f32::from(volume) / 100.0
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
        Err(error) if has_status(&error, 404) => Ok(None),
        Err(error) => Err(error),
    }
}

fn has_status(error: &serenity::Error, code: u16) -> bool {
    matches!(error, serenity::Error::Http(error)
        if error.status_code().is_some_and(|status| status.as_u16() == code))
}
