//! ข้อความ, Embed และปุ่ม ทั้งหมดสร้างจากสถานะของ `Player`

use serenity::all::{ButtonStyle, Colour, CreateActionRow, CreateButton, CreateEmbed};

use crate::player::{LoopMode, Player, Track};

pub const VOLUME_STEP: i8 = 10;
const PANEL_QUEUE: usize = 5;
const REPLY_QUEUE: usize = 10;

/// สิ่งที่สั่งได้ทั้งจากคำสั่งและปุ่ม
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Skip,
    Stop,
    Queue,
    NowPlaying,
    /// `None` คือวนไปโหมดถัดไป
    Loop(Option<LoopMode>),
    SetVolume(u8),
    ChangeVolume(i8),
    Help,
}

impl Action {
    /// คำสั่งดูข้อมูลใช้ได้โดยไม่ต้องอยู่ห้องเสียง
    pub fn is_read_only(self) -> bool {
        matches!(self, Self::Queue | Self::NowPlaying | Self::Help)
    }

    pub fn from_button(id: &str) -> Option<Self> {
        BUTTONS
            .iter()
            .flatten()
            .find(|button| button.0 == id)
            .map(|button| button.2)
    }
}

type Button = (&'static str, &'static str, Action);

const BUTTONS: [[Button; 5]; 2] = [
    [
        ("music:pause", "Pause", Action::Pause),
        ("music:resume", "Resume", Action::Resume),
        ("music:skip", "Skip", Action::Skip),
        ("music:stop", "Stop", Action::Stop),
        ("music:loop", "Loop", Action::Loop(None)),
    ],
    [
        (
            "music:volume-down",
            "Volume -10",
            Action::ChangeVolume(-VOLUME_STEP),
        ),
        (
            "music:volume-up",
            "Volume +10",
            Action::ChangeVolume(VOLUME_STEP),
        ),
        ("music:queue", "Queue", Action::Queue),
        ("music:nowplaying", "Now playing", Action::NowPlaying),
        ("music:help", "Help", Action::Help),
    ],
];

pub fn buttons() -> Vec<CreateActionRow> {
    BUTTONS
        .iter()
        .map(|row| {
            CreateActionRow::Buttons(
                row.iter()
                    .map(|&(id, label, action)| {
                        CreateButton::new(id).label(label).style(match action {
                            Action::Stop => ButtonStyle::Danger,
                            _ => ButtonStyle::Secondary,
                        })
                    })
                    .collect(),
            )
        })
        .collect()
}

pub fn embed(player: &Player) -> CreateEmbed {
    CreateEmbed::new()
        .title("ห้องเพลง")
        .colour(Colour::BLURPLE)
        .description(format!(
            "{}\n\n{}",
            now_playing(player),
            queue(player, PANEL_QUEUE)
        ))
        .field("Loop", player.loop_mode().name(), true)
        .field("Volume", format!("{}%", player.volume()), true)
}

pub fn now_playing(player: &Player) -> String {
    match player.current() {
        Some(track) => format!(
            "**{}**\n{}\n<{}>\nขอโดย <@{}>",
            if player.paused() {
                "หยุดชั่วคราว"
            } else {
                "กำลังเล่น"
            },
            line(track),
            track.url,
            track.requester
        ),
        None => "**ไม่มีเพลงเล่นอยู่**\nวางลิงก์ YouTube ในห้องเพลง หรือใช้ `/play`".into(),
    }
}

pub fn queue_reply(player: &Player) -> String {
    queue(player, REPLY_QUEUE)
}

fn queue(player: &Player, limit: usize) -> String {
    let tracks = player.queue();
    if tracks.is_empty() {
        return "**คิวว่าง**".into();
    }
    let mut text = format!("**คิวถัดไป {} เพลง**", tracks.len());
    for (index, track) in tracks.iter().take(limit).enumerate() {
        text += &format!("\n{}. {}", index + 1, line(track));
    }
    if tracks.len() > limit {
        text += &format!("\nและอีก {} เพลง", tracks.len() - limit);
    }
    text
}

pub fn line(track: &Track) -> String {
    match track.seconds {
        Some(seconds) => format!("{} ({})", title(track), duration(seconds)),
        None => title(track),
    }
}

/// ตัดชื่อยาว และกันอักขระในชื่อเพลงไปเปลี่ยนรูปแบบข้อความ
pub fn title(track: &Track) -> String {
    let mut text = String::new();
    for (index, c) in track.title.chars().enumerate() {
        if index == 80 {
            text.push('…');
            break;
        }
        if c.is_ascii_punctuation() {
            text.push('\\');
        }
        text.push(if c.is_control() { ' ' } else { c });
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

pub const HELP: &str = "\
**วิธีใช้**
เข้าห้องเสียง แล้ววางลิงก์ YouTube ในห้องเพลงหรือใช้ `/play`
`/play` เล่นหรือต่อคิวจากลิงก์ (playlist สูงสุด 20 เพลง)
`/pause` หยุดชั่วคราว
`/resume` เล่นต่อ
`/skip` ข้ามเพลง
`/stop` หยุด ล้างคิว และออกจากห้องเสียง
`/queue` ดูคิว
`/nowplaying` ดูเพลงที่เล่นอยู่
`/loop` เลือก off, track หรือ queue
`/volume` ปรับเสียง 0-100
`/setmusicroom` สร้างห้องเพลง (เฉพาะแอดมิน)

ปุ่มใต้ Embed ให้ผลเหมือนคำสั่ง ปุ่ม Loop จะวน off → track → queue";

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track {
            title: title.into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            seconds: Some(3661),
            requester: u64::MAX,
        }
    }

    #[test]
    fn every_button_maps_to_its_action() {
        for (id, action) in [
            ("music:pause", Action::Pause),
            ("music:resume", Action::Resume),
            ("music:skip", Action::Skip),
            ("music:stop", Action::Stop),
            ("music:queue", Action::Queue),
            ("music:nowplaying", Action::NowPlaying),
            ("music:loop", Action::Loop(None)),
            ("music:volume-down", Action::ChangeVolume(-10)),
            ("music:volume-up", Action::ChangeVolume(10)),
            ("music:help", Action::Help),
        ] {
            assert_eq!(Action::from_button(id), Some(action), "{id}");
        }
        assert_eq!(Action::from_button("other"), None);
    }

    #[test]
    fn only_information_actions_skip_the_voice_check() {
        for action in BUTTONS.iter().flatten().map(|button| button.2) {
            let expected = matches!(action, Action::Queue | Action::NowPlaying | Action::Help);
            assert_eq!(action.is_read_only(), expected, "{action:?}");
        }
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
    fn longest_replies_fit_in_a_discord_message() {
        let mut player = Player::default();
        player.enqueue((0..500).map(|_| track(&"*".repeat(200))));
        assert!(queue_reply(&player).chars().count() <= 2000);
        assert!(queue_reply(&player).ends_with("และอีก 489 เพลง"));
        assert!(now_playing(&player).chars().count() <= 2000);
        assert!(HELP.chars().count() <= 2000);
    }
}
