//! ข้อความ, Embed และปุ่ม ทั้งหมดสร้างจากสถานะของ `Player`

use serde_json::{Value, json};
use serenity::all::{
    ButtonStyle, CreateActionRow, CreateAttachment, CreateButton, CreateEmbed, CreateInputText,
    CreateModal, CreateSelectMenu, CreateSelectMenuKind, CreateSelectMenuOption, InputTextStyle,
    ReactionType,
};

use crate::{
    images::Image,
    messages::Msg,
    player::{LoopMode, MAX_VOLUME, Player, Track},
    settings::{COMMANDS, Settings},
};

const REPLY_QUEUE: usize = 10;
/// Discord ให้เมนูมีได้ไม่เกิน 25 ตัวเลือก
const MENU_QUEUE: usize = 25;

const LOOP_MENU: &str = "music:loop-menu";
const QUEUE_MENU: &str = "music:queue-menu";
pub const VOLUME_POPUP: &str = "music:volume-popup";

/// สิ่งที่สั่งได้ทั้งจากคำสั่งและปุ่ม
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Skip,
    Previous,
    Stop,
    Queue,
    NowPlaying,
    Loop(LoopMode),
    /// ข้ามไปเพลงในคิวตาม `Track::id`
    Jump(u64),
    SetVolume(u8),
    Help,
}

impl Action {
    /// คำสั่งดูข้อมูลใช้ได้โดยไม่ต้องอยู่ห้องเสียง
    pub fn is_read_only(self) -> bool {
        matches!(self, Self::Queue | Self::NowPlaying | Self::Help)
    }
}

/// กรอบห้องเพลงแสดงปุ่มควบคุมหรือเมนู loop ทุกคนเห็นเหมือนกัน
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Main,
    Loop,
}

/// สิ่งที่ผู้ใช้กดหรือเลือกใต้ Embed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Do(Action),
    Open(View),
    VolumePopup,
}

impl View {
    /// กดปุ่มเดิมซ้ำคือปิดเมนู
    pub fn toggled(self, pressed: Self) -> Self {
        if self == pressed { Self::Main } else { pressed }
    }
}

impl Press {
    /// `value` คือตัวเลือกจากเมนู ปุ่มธรรมดาไม่มี
    pub fn parse(id: &str, value: Option<&str>) -> Option<Self> {
        Some(match id {
            "music:pause" => Self::Do(Action::Pause),
            "music:resume" => Self::Do(Action::Resume),
            "music:skip" => Self::Do(Action::Skip),
            "music:previous" => Self::Do(Action::Previous),
            "music:stop" => Self::Do(Action::Stop),
            "music:loop" => Self::Open(View::Loop),
            "music:volume" => Self::VolumePopup,
            LOOP_MENU => {
                let mode = LoopMode::ALL
                    .into_iter()
                    .find(|m| Some(m.name()) == value)?;
                Self::Do(Action::Loop(mode))
            }
            QUEUE_MENU => Self::Do(Action::Jump(value?.parse().ok()?)),
            _ => return None,
        })
    }
}

// serenity 0.12 ยังไม่มีชนิดของ Components V2 จึงสร้าง JSON เอง
// https://docs.discord.com/developers/components/reference
const COMPONENTS_V2: u32 = 1 << 15;

/// ข้อความห้องเพลง: ข้อความ ปกเพลง เมนู และปุ่มอยู่ในกรอบเดียวกัน
pub fn message(player: &Player, view: View, settings: &Settings) -> Value {
    json!({
        "flags": COMPONENTS_V2,
        "allowed_mentions": { "parse": [] },
        "components": [{
            "type": 17,
            "accent_color": settings.color(),
            "components": contents(player, view, settings),
        }],
    })
}

/// ไฟล์ภาพที่ต้องแนบไปกับข้อความห้องเพลง
pub fn file(player: &Player, settings: &Settings) -> Option<CreateAttachment> {
    match player.current() {
        Some(_) => None,
        None => settings.images.idle.file(),
    }
}

/// เหมือน `message` แต่ล้างเนื้อหาแบบเดิม เพื่อแปลงข้อความ Embed รุ่นก่อนได้
pub fn edit(player: &Player, view: View, settings: &Settings) -> Value {
    let mut body = message(player, view, settings);
    body["content"] = Value::Null;
    body["embeds"] = Value::Null;
    // ระบุทุกครั้ง ไม่อย่างนั้นไฟล์ภาพของหน้าก่อนจะค้างอยู่
    body["attachments"] = match file(player, settings) {
        Some(file) => json!([{ "id": 0, "filename": file.filename }]),
        None => json!([]),
    };
    body
}

fn contents(player: &Player, view: View, settings: &Settings) -> Vec<Value> {
    let text = |content: String| json!({ "type": 10, "content": content });
    let say = |message| settings.text(message, &[]);
    let button = |id: &str, emoji| button(id, &say(emoji));

    let picture = |url: &str| json!({ "type": 12, "items": [{ "media": { "url": url } }] });

    let Some(track) = player.current() else {
        let mut parts = vec![text(format!(
            "### {}\n{}",
            say(Msg::RoomTitle),
            guidance(settings)
        ))];
        parts.extend(settings.images.idle.url().map(|url| picture(&url)));
        return parts;
    };
    let mut parts = vec![
        text(now_playing_text(player, track, settings)),
        picture(&track.cover),
    ];
    let mode = settings.loop_name(player.loop_mode());
    let volume = player.volume().to_string();
    parts.push(json!(queue_menu(player, settings)));
    // เมนู loop ขึ้นแทนแถวปุ่มควบคุม ส่วนอื่นของกรอบอยู่ที่เดิม
    parts.push(match view {
        View::Loop => json!(loop_menu(player, settings)),
        View::Main => json!(CreateActionRow::Buttons(vec![
            button("music:previous", Msg::EmojiPrevious).disabled(player.previous().is_none()),
            button("music:pause", Msg::EmojiPause),
            button("music:resume", Msg::EmojiResume),
            button("music:skip", Msg::EmojiSkip),
            button("music:stop", Msg::EmojiStop).style(ButtonStyle::Danger),
        ])),
    });
    parts.push(json!(CreateActionRow::Buttons(vec![
        button("music:loop", Msg::EmojiLoop)
            .label(settings.text(Msg::ButtonLoop, &[("mode", &mode)])),
        button("music:volume", Msg::EmojiVolume)
            .label(settings.text(Msg::ButtonVolume, &[("volume", &volume)])),
    ])));
    parts
}

fn loop_menu(player: &Player, settings: &Settings) -> CreateActionRow {
    let options = LoopMode::ALL
        .into_iter()
        .map(|mode| {
            let about = match mode {
                LoopMode::Off => Msg::LoopOffAbout,
                LoopMode::Track => Msg::LoopTrackAbout,
                LoopMode::Queue => Msg::LoopQueueAbout,
            };
            CreateSelectMenuOption::new(settings.loop_name(mode), mode.name())
                .description(settings.text(about, &[]))
                .default_selection(mode == player.loop_mode())
        })
        .collect();
    let menu = menu(LOOP_MENU, options).placeholder(settings.text(Msg::LoopMenu, &[]));
    CreateActionRow::SelectMenu(menu)
}

/// ถ้าไม่มีเพลงรอ เมนูยังแสดงแต่กดไม่ได้
fn queue_menu(player: &Player, settings: &Settings) -> CreateActionRow {
    let waiting = player.queue().len();
    if waiting == 0 {
        let empty = settings.text(Msg::QueueMenuEmpty, &[]);
        // Discord บังคับให้มีอย่างน้อยหนึ่งตัวเลือก แม้เมนูจะกดไม่ได้
        let options = vec![CreateSelectMenuOption::new(&empty, "none")];
        let menu = menu(QUEUE_MENU, options).placeholder(empty).disabled(true);
        return CreateActionRow::SelectMenu(menu);
    }
    let options = player
        .queue()
        .iter()
        .take(MENU_QUEUE)
        .enumerate()
        .map(|(index, track)| {
            let label = format!("{}. {}", index + 1, short_title(track));
            CreateSelectMenuOption::new(label, track.id.to_string())
        })
        .collect();
    let message = if waiting > MENU_QUEUE {
        Msg::QueueMenuLong
    } else {
        Msg::QueueMenu
    };
    let (count, shown) = (waiting.to_string(), MENU_QUEUE.to_string());
    let hint = settings.text(message, &[("count", &count), ("shown", &shown)]);
    CreateActionRow::SelectMenu(menu(QUEUE_MENU, options).placeholder(hint))
}

fn button(id: &str, emoji: &str) -> CreateButton {
    // รองรับทั้ง emoji ปกติและ emoji ของ server ซึ่ง `Msg::check` ตรวจรูปแบบแล้ว
    let emoji = emoji
        .parse()
        .unwrap_or_else(|_| ReactionType::Unicode(emoji.into()));
    CreateButton::new(id)
        .emoji(emoji)
        .style(ButtonStyle::Secondary)
}

fn menu(id: &str, options: Vec<CreateSelectMenuOption>) -> CreateSelectMenu {
    CreateSelectMenu::new(id, CreateSelectMenuKind::String { options })
}

/// หน้าต่างกรอกระดับเสียง
pub fn volume_popup(current: Option<u8>, settings: &Settings) -> CreateModal {
    let say = |message| settings.text(message, &[]);
    let mut input = CreateInputText::new(InputTextStyle::Short, say(Msg::PopupLabel), "level")
        .placeholder(say(Msg::PopupHint))
        .min_length(1)
        .max_length(4);
    if let Some(volume) = current {
        input = input.value(volume.to_string());
    }
    CreateModal::new(VOLUME_POPUP, say(Msg::PopupTitle))
        .components(vec![CreateActionRow::InputText(input)])
}

pub fn parse_volume(text: &str) -> Option<u8> {
    let text = text.trim();
    let number = text.strip_suffix('%').unwrap_or(text).trim_end();
    number.parse().ok().filter(|&volume| volume <= MAX_VOLUME)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Warning,
    Error,
}

/// คำตอบถึงผู้ใช้ ส่งเป็น Embed เสมอ
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub tone: Tone,
    pub text: String,
    /// ภาพใหญ่ ถ้าไม่มีจะใช้ภาพเล็กตามแบบของคำตอบ
    pub image: Image,
}

impl Reply {
    fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            tone,
            text: text.into(),
            image: Image::None,
        }
    }

    pub fn normal(text: impl Into<String>) -> Self {
        Self::new(Tone::Normal, text)
    }

    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(Tone::Warning, text)
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::new(Tone::Error, text)
    }

    /// Embed และไฟล์ภาพที่ต้องแนบไปด้วย
    pub fn embed(self, settings: &Settings) -> (CreateEmbed, Option<CreateAttachment>) {
        let embed = CreateEmbed::new()
            .description(self.text)
            .colour(match self.tone {
                Tone::Normal => settings.color(),
                Tone::Warning => 0xFEE75C,
                Tone::Error => 0xED4245,
            });
        if let Some(url) = self.image.url() {
            return (embed.image(url), self.image.file());
        }
        let small = settings.images.thumbnail(self.tone);
        match small.url() {
            Some(url) => (embed.thumbnail(url), small.file()),
            None => (embed, None),
        }
    }
}

fn guidance(settings: &Settings) -> String {
    settings.text(Msg::Guidance, &[("play", settings.command("play"))])
}

pub fn now_playing(player: &Player, settings: &Settings) -> Reply {
    match player.current() {
        Some(track) => Reply {
            image: Image::Link(track.cover.clone()),
            ..Reply::normal(now_playing_text(player, track, settings))
        },
        None => {
            let nothing = settings.text(Msg::NothingPlaying, &[]);
            Reply::normal(format!("**{nothing}**\n{}", guidance(settings)))
        }
    }
}

/// ชื่อเพลงเป็นหัวข้อ ตามด้วยสถานะ ความยาว และคนขอ
fn now_playing_text(player: &Player, track: &Track, settings: &Settings) -> String {
    let status = settings.text(status(player), &[]);
    let duration = track
        .seconds
        .map_or_else(|| settings.text(Msg::UnknownDuration, &[]), duration);
    let user = format!("<@{}>", track.requester);
    let info = settings.text(
        Msg::TrackInfo,
        &[
            ("status", &status),
            ("duration", &duration),
            ("user", &user),
        ],
    );
    format!("### {}\n{info}", title(track))
}

fn status(player: &Player) -> Msg {
    if player.paused() {
        Msg::StatusPaused
    } else if player.loading() {
        Msg::StatusLoading
    } else {
        Msg::StatusPlaying
    }
}

pub fn queue_reply(player: &Player, settings: &Settings) -> Reply {
    let tracks = player.queue();
    if tracks.is_empty() {
        return Reply::normal(settings.text(Msg::QueueEmpty, &[]));
    }
    let count = |n: usize| n.to_string();
    let mut text = settings.text(Msg::QueueHeader, &[("count", &count(tracks.len()))]);
    for (index, track) in tracks.iter().take(REPLY_QUEUE).enumerate() {
        text += &format!("\n{}. {}", index + 1, line(track, settings));
    }
    if tracks.len() > REPLY_QUEUE {
        let more = count(tracks.len() - REPLY_QUEUE);
        text += &format!("\n{}", settings.text(Msg::QueueMore, &[("count", &more)]));
    }
    // ข้อความที่ตั้งเองอาจยาว จึงกันไม่ให้เกินเพดานของ Embed
    Reply::normal(text.chars().take(4096).collect::<String>())
}

/// ชื่อเพลงที่กดเปิด YouTube ได้ พร้อมความยาว
pub fn line(track: &Track, settings: &Settings) -> String {
    let link = format!("[{}]({})", title(track), track.url);
    match track.seconds {
        Some(seconds) => settings.text(
            Msg::TrackLine,
            &[("title", &link), ("duration", &duration(seconds))],
        ),
        None => link,
    }
}

fn short_title(track: &Track) -> String {
    let mut text: String = track
        .title
        .chars()
        .take(80)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if track.title.chars().count() > 80 {
        text.push('…');
    }
    text
}

/// กันอักขระในชื่อเพลงไปเปลี่ยนรูปแบบข้อความ
pub fn title(track: &Track) -> String {
    let mut text = String::new();
    for c in short_title(track).chars() {
        if c.is_ascii_punctuation() {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

fn duration(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn help(settings: &Settings) -> Reply {
    let limit = settings.playlist_limit.to_string();
    let mut text = [
        settings.text(Msg::HelpTitle, &[]),
        guidance(settings),
        settings.text(Msg::HelpQueue, &[]),
        settings.text(Msg::HelpLimit, &[("limit", &limit)]),
    ]
    .join("\n");
    for command in COMMANDS {
        if let Some(about) = Msg::from_key(&format!("about_{command}")) {
            let about = settings.text(about, &[]);
            text += &format!("\n`/{}` {about}", settings.command(command));
        }
    }
    Reply {
        image: settings.images.help.clone(),
        ..Reply::normal(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track {
            id: 0,
            title: title.into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            seconds: Some(3661),
            cover: "https://img/cover.jpg".into(),
            requester: u64::MAX,
        }
    }

    #[test]
    fn presses_map_to_actions_and_views() {
        for (id, value, press) in [
            ("music:pause", None, Press::Do(Action::Pause)),
            ("music:resume", None, Press::Do(Action::Resume)),
            ("music:skip", None, Press::Do(Action::Skip)),
            ("music:stop", None, Press::Do(Action::Stop)),
            ("music:loop", None, Press::Open(View::Loop)),
            ("music:volume", None, Press::VolumePopup),
            ("music:previous", None, Press::Do(Action::Previous)),
            (
                LOOP_MENU,
                Some("off"),
                Press::Do(Action::Loop(LoopMode::Off)),
            ),
            (
                LOOP_MENU,
                Some("track"),
                Press::Do(Action::Loop(LoopMode::Track)),
            ),
            (
                LOOP_MENU,
                Some("queue"),
                Press::Do(Action::Loop(LoopMode::Queue)),
            ),
            (QUEUE_MENU, Some("42"), Press::Do(Action::Jump(42))),
        ] {
            assert_eq!(Press::parse(id, value), Some(press), "{id}");
        }
        for (id, value) in [
            ("other", None),
            ("music:queue", None),
            ("music:help", None),
            ("music:back", None),
            (QUEUE_MENU, Some("none")),
            (LOOP_MENU, None),
            (LOOP_MENU, Some("x")),
            (QUEUE_MENU, None),
            (QUEUE_MENU, Some("x")),
        ] {
            assert_eq!(Press::parse(id, value), None, "{id}");
        }
    }

    #[test]
    fn only_information_actions_skip_the_voice_check() {
        for action in [Action::Queue, Action::NowPlaying, Action::Help] {
            assert!(action.is_read_only());
        }
        for action in [
            Action::Pause,
            Action::Resume,
            Action::Skip,
            Action::Previous,
            Action::Stop,
            Action::Loop(LoopMode::Off),
            Action::Jump(1),
            Action::SetVolume(1),
        ] {
            assert!(!action.is_read_only());
        }
    }

    #[test]
    fn pressing_loop_again_closes_the_menu() {
        assert_eq!(View::Main.toggled(View::Loop), View::Loop);
        assert_eq!(View::Loop.toggled(View::Loop), View::Main);
    }

    #[test]
    fn volume_popup_input() {
        for (text, volume) in [("0", 0), (" 55 ", 55), ("100%", 100)] {
            assert_eq!(parse_volume(text), Some(volume));
        }
        for text in ["", "101", "-1", "999", "ดัง", "5.5"] {
            assert_eq!(parse_volume(text), None, "{text}");
        }
        let popup = json(volume_popup(Some(70), &Settings::default()));
        assert_eq!(popup["custom_id"], VOLUME_POPUP);
        assert_eq!(popup["components"][0]["components"][0]["value"], "70");
    }

    #[test]
    fn titles_cannot_inject_markdown() {
        assert_eq!(title(&track("[a](b)\n*c*")), "\\[a\\]\\(b\\) \\*c\\*");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(5), "0:05");
        assert_eq!(duration(3661), "1:01:01");
    }

    #[test]
    fn longest_replies_fit() {
        let mut player = Player::new(50);
        player.enqueue((0..500).map(|_| track(&"*".repeat(200))));
        let settings = Settings::default();
        let reply = queue_reply(&player, &settings).text;
        assert!(reply.ends_with("และอีก 489 เพลง"));
        for text in [
            reply,
            now_playing(&player, &settings).text,
            help(&settings).text,
        ] {
            assert!(text.chars().count() <= 4000);
        }
    }

    fn json(value: impl serde::Serialize) -> Value {
        serde_json::to_value(value).unwrap()
    }

    fn playing(count: usize) -> Player {
        let mut player = Player::new(50);
        player.enqueue((0..count).map(|n| track(&format!("song{n}"))));
        player.set_loop(LoopMode::Track);
        player
    }

    /// ชิ้นส่วนในกรอบ
    fn frame(player: &Player, view: View) -> Vec<Value> {
        let message = message(player, view, &Settings::default());
        let top = message["components"].as_array().unwrap();
        assert_eq!((top.len(), &top[0]["type"]), (1, &json!(17)));
        top[0]["components"].as_array().unwrap().clone()
    }

    fn kinds(parts: &[Value]) -> Vec<u64> {
        parts
            .iter()
            .map(|part| part["type"].as_u64().unwrap())
            .collect()
    }

    #[test]
    fn message_uses_components_v2() {
        let (player, settings) = (playing(1), Settings::default());
        let new = message(&player, View::Main, &settings);
        assert_eq!(new["flags"], 32768);
        assert_eq!(new["components"][0]["accent_color"], 0x5865F2);
        assert!(new.get("content").is_none() && new.get("embeds").is_none());
        let edited = edit(&player, View::Main, &settings);
        assert_eq!(
            (&edited["content"], &edited["embeds"]),
            (&Value::Null, &Value::Null)
        );
        assert!(edited.get("embeds").is_some());
    }

    #[test]
    fn idle_frame_has_guidance_only() {
        for view in [View::Main, View::Loop] {
            let parts = frame(&Player::new(50), view);
            assert_eq!(kinds(&parts), [10]);
            assert!(parts[0]["content"].as_str().unwrap().contains("/play"));
        }
    }

    #[test]
    fn main_frame_holds_cover_queue_menu_and_buttons() {
        let player = playing(40);
        let parts = frame(&player, View::Main);
        assert_eq!(kinds(&parts), [10, 12, 1, 1, 1]);
        let text = parts[0]["content"].as_str().unwrap();
        assert!(
            text.starts_with("### song0\n") && !text.contains("http"),
            "{text}"
        );
        assert!(text.contains("1:01:01"));
        assert_eq!(
            parts[1]["items"][0]["media"]["url"],
            "https://img/cover.jpg"
        );

        let menu = &parts[2]["components"][0];
        let options = menu["options"].as_array().unwrap();
        assert_eq!(options.len(), 25);
        assert_eq!(options[0]["label"], "1. song1");
        assert_eq!(options[0]["value"], player.queue()[0].id.to_string());
        assert!(menu["placeholder"].as_str().unwrap().contains("39"));

        let buttons: Vec<_> = parts[3..]
            .iter()
            .flat_map(|row| row["components"].as_array().unwrap())
            .collect();
        assert_eq!(buttons.len(), 7);
        for button in &buttons {
            assert!(button["emoji"]["name"].is_string());
            assert!(Press::parse(button["custom_id"].as_str().unwrap(), None).is_some());
        }
        assert_eq!(buttons[5]["label"], "track");
        assert_eq!(buttons[6]["label"], "50%");
    }

    #[test]
    fn empty_queue_menu_is_disabled() {
        let menu = &frame(&playing(1), View::Main)[2]["components"][0];
        assert_eq!(menu["disabled"], true);
        assert_eq!(menu["placeholder"], "คิวว่าง");
        assert_eq!(menu["options"].as_array().unwrap().len(), 1);
        let menu = &frame(&playing(2), View::Main)[2]["components"][0];
        assert_ne!(menu["disabled"], true);
    }

    #[test]
    fn previous_button_needs_history() {
        let mut player = playing(2);
        let disabled = |player: &Player| {
            let button = frame(player, View::Main)[3]["components"][0].clone();
            assert_eq!(button["custom_id"], "music:previous");
            button["disabled"] == true
        };
        assert!(disabled(&player));
        player.skip();
        assert!(!disabled(&player));
    }

    #[test]
    fn server_emoji_can_be_used() {
        let button = json(button("x", "<:skip:123>"));
        assert_eq!(button["emoji"]["id"], "123");
    }

    #[test]
    fn title_shows_loading_then_playing_or_paused() {
        let mut player = playing(1);
        let title = |player: &Player| {
            let text = frame(player, View::Main)[0]["content"].to_string();
            ["กำลังโหลด", "กำลังเล่น", "หยุดชั่วคราว"].map(|status| text.contains(status))
        };
        assert_eq!(title(&player), [true, false, false]);
        player.set_ready();
        assert_eq!(title(&player), [false, true, false]);
        player.set_paused(true).unwrap();
        assert_eq!(title(&player), [false, false, true]);
    }

    #[test]
    fn loop_menu_replaces_only_the_control_row() {
        let player = playing(2);
        let (main, open) = (frame(&player, View::Main), frame(&player, View::Loop));
        assert_eq!(kinds(&open), kinds(&main));
        for part in [0, 1, 2, 4] {
            assert_eq!(open[part], main[part]);
        }

        let menu = &open[3]["components"][0];
        assert_eq!(menu["custom_id"], LOOP_MENU);
        let options = menu["options"].as_array().unwrap();
        let chosen: Vec<_> = options
            .iter()
            .filter(|option| option["default"] == true)
            .map(|option| option["value"].as_str().unwrap())
            .collect();
        assert_eq!((options.len(), chosen), (3, vec!["track"]));
    }

    #[test]
    fn texts_use_renamed_commands() {
        let settings: Settings = serde_json::from_str(r#"{"commands": {"play": "เล่น"}}"#).unwrap();
        for text in [
            help(&settings).text,
            now_playing(&Player::new(1), &settings).text,
        ] {
            assert!(text.contains("`/เล่น`") && !text.contains("/play"));
        }
    }

    #[test]
    fn local_idle_image_is_attached_only_while_idle() {
        let mut settings = Settings::default();
        settings.images.idle = Image::File {
            name: "image.jpg".into(),
            data: Default::default(),
        };
        let idle = Player::new(50);
        let body = edit(&idle, View::Main, &settings);
        let media = &body["components"][0]["components"][1]["items"][0]["media"];
        assert_eq!(media["url"], "attachment://image.jpg");
        assert_eq!(body["attachments"][0]["filename"], "image.jpg");
        assert!(file(&idle, &settings).is_some());

        let body = edit(&playing(1), View::Main, &settings);
        assert_eq!(body["attachments"], json!([]));
        assert!(file(&playing(1), &settings).is_none());
    }

    #[test]
    fn configured_images_are_shown() {
        let settings: Settings = serde_json::from_str(
            r#"{"images": {"idle": "https://i/idle", "help": "https://i/help",
                "normal": "https://i/normal", "error": "https://i/error"}}"#,
        )
        .unwrap();
        let idle = message(&Player::new(50), View::Main, &settings);
        let parts = &idle["components"][0]["components"];
        assert_eq!(parts[1]["items"][0]["media"]["url"], "https://i/idle");

        let help = json(help(&settings).embed(&settings).0);
        assert_eq!(help["image"]["url"], "https://i/help");
        assert!(help["thumbnail"].is_null());
        let normal = json(Reply::normal("a").embed(&settings).0);
        assert_eq!(normal["thumbnail"]["url"], "https://i/normal");
        let error = json(Reply::error("a").embed(&settings).0);
        assert_eq!(error["thumbnail"]["url"], "https://i/error");
        assert!(json(Reply::warning("a").embed(&settings).0)["thumbnail"].is_null());
    }

    #[test]
    fn tones_have_their_own_colors() {
        let settings: Settings = serde_json::from_str(r##"{"embed_color": "#000007"}"##).unwrap();
        let color = |reply: Reply| json(reply.embed(&settings).0)["color"].as_u64().unwrap();
        assert_eq!(color(Reply::normal("")), 7);
        assert_eq!(color(Reply::warning("")), 0xFEE75C);
        assert_eq!(color(Reply::error("")), 0xED4245);
    }
}
