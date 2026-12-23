//! ข้อความ, Embed และปุ่ม ทั้งหมดสร้างจากสถานะของ `Player`

use serenity::all::{
    ButtonStyle, CreateActionRow, CreateButton, CreateEmbed, CreateInputText, CreateModal,
    CreateSelectMenu, CreateSelectMenuKind, CreateSelectMenuOption, InputTextStyle, ReactionType,
};

use crate::player::{LoopMode, MAX_VOLUME, Player, Track};

const PANEL_QUEUE: usize = 5;
const REPLY_QUEUE: usize = 10;
/// Discord ให้เมนูมีได้ไม่เกิน 25 ตัวเลือก
const MENU_QUEUE: usize = 25;
/// เผื่อจากเพดาน 4096 ตัวอักษรของ Embed
const QUEUE_TEXT_LIMIT: usize = 3500;

const LOOP_MENU: &str = "music:loop-menu";
const QUEUE_MENU: &str = "music:queue-menu";
pub const VOLUME_POPUP: &str = "music:volume-popup";

/// สิ่งที่สั่งได้ทั้งจากคำสั่งและปุ่ม
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Skip,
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

/// หน้าที่ Embed ของห้องเพลงแสดงอยู่ ทุกคนเห็นหน้าเดียวกัน
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Main,
    Loop,
    Queue,
    Help,
}

/// สิ่งที่ผู้ใช้กดหรือเลือกใต้ Embed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Do(Action),
    Open(View),
    VolumePopup,
}

impl Press {
    /// `value` คือตัวเลือกจากเมนู ปุ่มธรรมดาไม่มี
    pub fn parse(id: &str, value: Option<&str>) -> Option<Self> {
        Some(match id {
            "music:pause" => Self::Do(Action::Pause),
            "music:resume" => Self::Do(Action::Resume),
            "music:skip" => Self::Do(Action::Skip),
            "music:stop" => Self::Do(Action::Stop),
            "music:loop" => Self::Open(View::Loop),
            "music:volume" => Self::VolumePopup,
            "music:queue" => Self::Open(View::Queue),
            "music:help" => Self::Open(View::Help),
            "music:back" => Self::Open(View::Main),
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

/// ปุ่มและเมนูแสดงเฉพาะตอนมีเพลง
pub fn components(player: &Player, view: View) -> Vec<CreateActionRow> {
    if player.current().is_none() {
        return Vec::new();
    }
    let back = CreateActionRow::Buttons(vec![button("music:back", "↩️").label("กลับ")]);
    match view {
        View::Main => vec![
            CreateActionRow::Buttons(vec![
                button("music:pause", "⏸️"),
                button("music:resume", "▶️"),
                button("music:skip", "⏭️"),
                button("music:stop", "⏹️").style(ButtonStyle::Danger),
            ]),
            CreateActionRow::Buttons(vec![
                button("music:loop", "🔁").label(player.loop_mode().name()),
                button("music:volume", "🔊").label(format!("{}%", player.volume())),
                button("music:queue", "📜").label("คิว"),
                button("music:help", "❓"),
            ]),
        ],
        View::Loop => {
            let options = LoopMode::ALL
                .into_iter()
                .map(|mode| {
                    CreateSelectMenuOption::new(mode.name(), mode.name())
                        .description(match mode {
                            LoopMode::Off => "เล่นจบแล้วไปเพลงถัดไป",
                            LoopMode::Track => "เล่นเพลงเดิมซ้ำ",
                            LoopMode::Queue => "เล่นวนทั้งคิว",
                        })
                        .default_selection(mode == player.loop_mode())
                })
                .collect();
            vec![menu(LOOP_MENU, "เลือกโหมด loop", options), back]
        }
        View::Queue if !player.queue().is_empty() => {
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
            vec![menu(QUEUE_MENU, "เลือกเพลงที่จะข้ามไปเล่น", options), back]
        }
        View::Queue | View::Help => vec![back],
    }
}

fn button(id: &str, emoji: &str) -> CreateButton {
    CreateButton::new(id)
        .emoji(ReactionType::Unicode(emoji.into()))
        .style(ButtonStyle::Secondary)
}

fn menu(id: &str, placeholder: &str, options: Vec<CreateSelectMenuOption>) -> CreateActionRow {
    CreateActionRow::SelectMenu(
        CreateSelectMenu::new(id, CreateSelectMenuKind::String { options })
            .placeholder(placeholder),
    )
}

/// หน้าต่างกรอกระดับเสียง
pub fn volume_popup(current: Option<u8>) -> CreateModal {
    let mut input = CreateInputText::new(InputTextStyle::Short, "ระดับเสียง 0-100", "level")
        .placeholder("0-100")
        .min_length(1)
        .max_length(4);
    if let Some(volume) = current {
        input = input.value(volume.to_string());
    }
    CreateModal::new(VOLUME_POPUP, "ปรับเสียง").components(vec![CreateActionRow::InputText(input)])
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
    pub image: Option<String>,
}

impl Reply {
    fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            tone,
            text: text.into(),
            image: None,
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

    /// `color` คือสีปกติจาก `config.json`
    pub fn embed(self, color: u32) -> CreateEmbed {
        let embed = CreateEmbed::new()
            .description(self.text)
            .colour(match self.tone {
                Tone::Normal => color,
                Tone::Warning => 0xFEE75C,
                Tone::Error => 0xED4245,
            });
        match self.image {
            Some(url) => embed.image(url),
            None => embed,
        }
    }
}

pub fn embed(player: &Player, view: View, playlist_limit: usize, color: u32) -> CreateEmbed {
    let Some(track) = player.current() else {
        return Reply::normal(IDLE).embed(color).title("ห้องเพลง");
    };
    match view {
        View::Main | View::Loop => {}
        View::Queue => return Reply::normal(queue(player, MENU_QUEUE)).embed(color),
        View::Help => return help(playlist_limit).embed(color),
    }
    CreateEmbed::new()
        .title(status(player))
        .colour(color)
        .description(format!(
            "{}\n\n{}",
            details(track),
            queue(player, PANEL_QUEUE)
        ))
        .image(&track.cover)
        .field("Loop", player.loop_mode().name(), true)
        .field("Volume", format!("{}%", player.volume()), true)
}

const IDLE: &str = "เข้าห้องเสียง แล้ววางลิงก์ YouTube ในห้องเพลง หรือใช้ `/play`";

pub fn now_playing(player: &Player) -> Reply {
    match player.current() {
        Some(track) => Reply {
            image: Some(track.cover.clone()),
            ..Reply::normal(format!("**{}**\n{}", status(player), details(track)))
        },
        None => Reply::normal(format!("**ไม่มีเพลงเล่นอยู่**\n{IDLE}")),
    }
}

fn status(player: &Player) -> &'static str {
    if player.paused() {
        "หยุดชั่วคราว"
    } else {
        "กำลังเล่น"
    }
}

fn details(track: &Track) -> String {
    format!("{}\nขอโดย <@{}>", line(track), track.requester)
}

pub fn queue_reply(player: &Player) -> Reply {
    Reply::normal(queue(player, REPLY_QUEUE))
}

fn queue(player: &Player, limit: usize) -> String {
    let tracks = player.queue();
    if tracks.is_empty() {
        return "**คิวว่าง**".into();
    }
    let mut text = format!("**คิวถัดไป {} เพลง**", tracks.len());
    let mut length = 0;
    let mut shown = 0;
    for track in tracks.iter().take(limit) {
        let row = format!("\n{}. {}", shown + 1, line(track));
        length += row.chars().count();
        if length > QUEUE_TEXT_LIMIT {
            break;
        }
        text += &row;
        shown += 1;
    }
    if tracks.len() > shown {
        text += &format!("\nและอีก {} เพลง", tracks.len() - shown);
    }
    text
}

/// ชื่อเพลงที่กดเปิด YouTube ได้ พร้อมความยาว
pub fn line(track: &Track) -> String {
    let link = format!("[{}]({})", title(track), track.url);
    match track.seconds {
        Some(seconds) => format!("{link} ({})", duration(seconds)),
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

pub fn help(playlist_limit: usize) -> Reply {
    Reply::normal(format!(
        "\
**วิธีใช้**
เข้าห้องเสียง แล้ววางลิงก์ YouTube ในห้องเพลงหรือใช้ `/play`
`/play` เล่นหรือต่อคิวจากลิงก์ (playlist สูงสุด {playlist_limit} เพลง)
`/pause` หยุดชั่วคราว
`/resume` เล่นต่อ
`/skip` ข้ามเพลง
`/stop` หยุด ล้างคิว และออกจากห้องเสียง
`/queue` ดูคิว
`/nowplaying` ดูเพลงที่เล่นอยู่
`/loop` เลือก off, track หรือ queue
`/volume` ปรับเสียง 0-100
`/setmusicroom` สร้างห้องเพลง (เฉพาะแอดมิน)

ปุ่มใต้ Embed ให้ผลเหมือนคำสั่ง กด 📜 แล้วเลือกเพลงเพื่อข้ามไปเล่นเพลงนั้นได้"
    ))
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
            ("music:queue", None, Press::Open(View::Queue)),
            ("music:help", None, Press::Open(View::Help)),
            ("music:back", None, Press::Open(View::Main)),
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
            Action::Stop,
            Action::Loop(LoopMode::Off),
            Action::Jump(1),
            Action::SetVolume(1),
        ] {
            assert!(!action.is_read_only());
        }
    }

    #[test]
    fn volume_popup_input() {
        for (text, volume) in [("0", 0), (" 55 ", 55), ("100%", 100)] {
            assert_eq!(parse_volume(text), Some(volume));
        }
        for text in ["", "101", "-1", "999", "ดัง", "5.5"] {
            assert_eq!(parse_volume(text), None, "{text}");
        }
        let popup = json(volume_popup(Some(70)));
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
    fn longest_replies_fit_in_an_embed() {
        let mut player = Player::new(50);
        player.enqueue((0..500).map(|_| track(&"*".repeat(200))));
        let reply = queue_reply(&player).text;
        assert!(reply.chars().count() <= 4096);
        assert!(reply.ends_with("และอีก 489 เพลง"));
        assert!(queue(&player, MENU_QUEUE).chars().count() <= 4096);
        assert!(now_playing(&player).text.chars().count() <= 4096);
        assert!(help(100).text.chars().count() <= 4096);
    }

    fn json(value: impl serde::Serialize) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }

    #[test]
    fn idle_panel_has_guidance_but_no_buttons() {
        let player = Player::new(50);
        for view in [View::Main, View::Loop, View::Queue, View::Help] {
            assert!(components(&player, view).is_empty());
            let embed = json(embed(&player, view, 20, 1));
            assert!(embed["description"].as_str().unwrap().contains("/play"));
            assert!(embed["image"].is_null());
        }
    }

    fn playing(count: usize) -> Player {
        let mut player = Player::new(50);
        player.enqueue((0..count).map(|n| track(&format!("song{n}"))));
        player.set_loop(LoopMode::Track);
        player
    }

    #[test]
    fn main_view_shows_cover_and_emoji_buttons() {
        let player = playing(1);
        let embed = json(embed(&player, View::Main, 20, 0x123456));
        assert_eq!(embed["image"]["url"], "https://img/cover.jpg");
        assert_eq!(embed["color"], 0x123456);
        let text = embed["description"].as_str().unwrap();
        assert!(text.contains("[song0](https://www.youtube.com/watch?v="));

        let rows = json(components(&player, View::Main));
        let all: Vec<_> = (0..2)
            .flat_map(|row| rows[row]["components"].as_array().unwrap().clone())
            .collect();
        assert_eq!(all.len(), 8);
        for button in &all {
            assert!(button["emoji"]["name"].is_string());
            assert!(Press::parse(button["custom_id"].as_str().unwrap(), None).is_some());
        }
        assert_eq!(all[4]["label"], "track");
        assert_eq!(all[5]["label"], "50%");
    }

    #[test]
    fn loop_view_marks_the_current_mode() {
        let rows = json(components(&playing(1), View::Loop));
        let options = rows[0]["components"][0]["options"].as_array().unwrap();
        let chosen: Vec<_> = options
            .iter()
            .filter(|option| option["default"] == true)
            .map(|option| option["value"].as_str().unwrap())
            .collect();
        assert_eq!((options.len(), chosen), (3, vec!["track"]));
        assert_eq!(rows[1]["components"][0]["custom_id"], "music:back");
    }

    #[test]
    fn queue_view_offers_up_to_25_tracks_by_id() {
        let player = playing(40);
        let rows = json(components(&player, View::Queue));
        let options = rows[0]["components"][0]["options"].as_array().unwrap();
        assert_eq!(options.len(), 25);
        assert_eq!(options[0]["label"], "1. song1");
        assert_eq!(options[0]["value"], player.queue()[0].id.to_string());

        let empty = json(components(&playing(1), View::Queue));
        assert_eq!(empty.as_array().unwrap().len(), 1);
    }

    #[test]
    fn tones_have_their_own_colors() {
        let color = |reply: Reply| json(reply.embed(7))["color"].as_u64().unwrap();
        assert_eq!(color(Reply::normal("")), 7);
        assert_eq!(color(Reply::warning("")), 0xFEE75C);
        assert_eq!(color(Reply::error("")), 0xED4245);
    }
}
