//! ข้อความทุกอย่างที่ผู้ใช้เห็นใน Discord แก้ได้ที่ `messages` ใน `config.json`

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// ข้อความในกรอบหรือ Embed
    Text,
    /// ข้อความที่ Discord จำกัดความยาว เช่น บนปุ่มและเมนู
    Short(usize),
    Emoji,
}
use Kind::{Emoji, Short, Text};

macro_rules! messages {
    ($($name:ident, $key:literal, $kind:expr, $default:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Msg { $($name),* }

        impl Msg {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            fn info(self) -> (&'static str, Kind, &'static str) {
                match self { $(Self::$name => ($key, $kind, $default)),* }
            }
        }
    };
}

messages! {
    RoomTitle, "room_title", Text, "ห้องเพลง";
    Guidance, "guidance", Text, "เข้าห้องเสียง แล้ววางลิงก์ YouTube ในห้องเพลง หรือใช้ `/{play}`";
    StatusPlaying, "status_playing", Text, "กำลังเล่น";
    StatusPaused, "status_paused", Text, "หยุดชั่วคราว";
    StatusLoading, "status_loading", Text, "กำลังโหลด (อาจใช้เวลาราว 20 วินาที)";
    TrackInfo, "track_info", Text, "{status} · {duration} · ขอโดย {user}";
    UnknownDuration, "unknown_duration", Text, "ไม่ทราบความยาว";
    QueueMenu, "queue_menu", Short(150), "เลือกเพลงในคิวเพื่อข้ามไปเล่น ({count} เพลง)";
    QueueMenuLong, "queue_menu_long", Short(150), "เลือกเพลงในคิว ({count} เพลง แสดง {shown} เพลงแรก)";
    QueueMenuEmpty, "queue_menu_empty", Short(100), "คิวว่าง";
    LoopMenu, "loop_menu", Short(150), "เลือกโหมด loop";
    LoopOff, "loop_off", Short(80), "off";
    LoopTrack, "loop_track", Short(80), "track";
    LoopQueue, "loop_queue", Short(80), "queue";
    LoopOffAbout, "loop_off_about", Short(100), "เล่นจบแล้วไปเพลงถัดไป";
    LoopTrackAbout, "loop_track_about", Short(100), "เล่นเพลงเดิมซ้ำ";
    LoopQueueAbout, "loop_queue_about", Short(100), "เล่นวนทั้งคิว";
    ButtonLoop, "button_loop", Short(80), "{mode}";
    ButtonVolume, "button_volume", Short(80), "{volume}%";
    ButtonBack, "button_back", Short(80), "กลับ";
    EmojiPrevious, "emoji_previous", Emoji, "⏮️";
    EmojiPause, "emoji_pause", Emoji, "⏸️";
    EmojiResume, "emoji_resume", Emoji, "▶️";
    EmojiSkip, "emoji_skip", Emoji, "⏭️";
    EmojiStop, "emoji_stop", Emoji, "⏹️";
    EmojiLoop, "emoji_loop", Emoji, "🔁";
    EmojiVolume, "emoji_volume", Emoji, "🔊";
    EmojiBack, "emoji_back", Emoji, "↩️";
    PopupTitle, "popup_title", Short(45), "ปรับเสียง";
    PopupLabel, "popup_label", Short(45), "ระดับเสียง 0-100";
    PopupHint, "popup_hint", Short(100), "0-100";
    Paused, "paused", Text, "หยุดเพลงชั่วคราวแล้ว";
    AlreadyPaused, "already_paused", Text, "เพลงหยุดชั่วคราวอยู่แล้ว";
    Resumed, "resumed", Text, "เล่นเพลงต่อแล้ว";
    AlreadyPlaying, "already_playing", Text, "เพลงกำลังเล่นอยู่แล้ว";
    NothingPlaying, "nothing_playing", Text, "ไม่มีเพลงเล่นอยู่";
    Skipped, "skipped", Text, "ข้าม {title} แล้ว";
    NextTrack, "next_track", Text, "เพลงต่อไป: {title}";
    NoNext, "no_next", Text, "ไม่มีเพลงถัดไป";
    NothingToSkip, "nothing_to_skip", Text, "ไม่มีเพลงให้ข้าม";
    WentBack, "went_back", Text, "กลับไปเล่น {title}";
    NoPrevious, "no_previous", Text, "ไม่มีเพลงก่อนหน้า";
    Stopped, "stopped", Text, "หยุดเพลง ล้างคิว และออกจากห้องเสียงแล้ว";
    Jumped, "jumped", Text, "ข้ามไปเล่น {title}";
    NotInQueue, "not_in_queue", Text, "เพลงนี้ไม่อยู่ในคิวแล้ว";
    LoopSet, "loop_set", Text, "Loop: {mode}";
    VolumeSet, "volume_set", Text, "Volume: {volume}%";
    VolumeInvalid, "volume_invalid", Text, "ใส่ตัวเลข 0-100 เท่านั้น";
    AddedOne, "added_one", Text, "เพิ่ม {title} แล้ว";
    AddedMany, "added_many", Text, "เพิ่ม {count} เพลงแล้ว";
    PlaylistCut, "playlist_cut", Text, "playlist ยาวเกินกำหนด ใช้เฉพาะ {limit} เพลงแรก";
    UnplayableSkipped, "unplayable_skipped", Text, "ข้าม {count} รายการที่เล่นไม่ได้หรือเป็นไลฟ์สด";
    TrackLine, "track_line", Text, "{title} ({duration})";
    QueueEmpty, "queue_empty", Text, "**คิวว่าง**";
    QueueHeader, "queue_header", Text, "**คิวถัดไป {count} เพลง**";
    QueueMore, "queue_more", Text, "และอีก {count} เพลง";
    HelpTitle, "help_title", Text, "**วิธีใช้**";
    HelpQueue, "help_queue", Text, "เลือกเพลงจากเมนูคิวเพื่อข้ามไปเล่นเพลงนั้นได้";
    HelpLimit, "help_limit", Text, "playlist ใช้ได้สูงสุด {limit} เพลงต่อครั้ง";
    Notice, "notice", Text, "{user} {message}";
    OnlyYoutube, "only_youtube", Text, "ใช้ได้เฉพาะลิงก์ YouTube";
    NotInVoice, "not_in_voice", Text, "เข้าห้องเสียงก่อนนะ แล้วลองใหม่อีกครั้ง";
    OtherVoice, "other_voice", Text, "ต้องอยู่ห้องเสียงเดียวกับบอทจึงจะสั่งได้";
    AdminOnly, "admin_only", Text, "คำสั่งนี้ใช้ได้เฉพาะแอดมิน";
    JoinFailed, "join_failed", Text, "เข้าห้องเสียงไม่ได้ ตรวจสิทธิ์ Connect และ Speak ของบอท";
    TrackFailed, "track_failed", Text, "เล่น {title} ไม่ได้ ตัดออกจากคิวแล้ว";
    RoomReady, "room_ready", Text, "ห้องเพลงพร้อมใช้ที่ {channel}";
    RoomReused, "room_reused", Text, "ใช้ห้องเดิม {channel}";
    RoomNotSaved, "room_not_saved", Text, "ห้องเพลงพร้อมใช้ที่ {channel} แต่บันทึกไฟล์ไม่ได้ บอทจะลืมห้องนี้หลังรีสตาร์ต";
    RoomFailed, "room_failed", Text, "สร้างห้องเพลงไม่ได้ ตรวจสิทธิ์ของบอทตามคู่มือ";
    RenameFailed, "rename_failed", Text, "แต่เปลี่ยนชื่อห้องไม่ได้ ตรวจสิทธิ์ Manage Channels";
    RenameLimited, "rename_limited", Text, "แต่ Discord จำกัดการเปลี่ยนชื่อห้อง ลองใหม่ใน 10 นาที";
    SourceTimeout, "source_timeout", Text, "yt-dlp ใช้เวลานานเกินไป ลองใหม่อีกครั้ง";
    SourceMissing, "source_missing", Text, "เรียก yt-dlp ไม่ได้ ตรวจว่าติดตั้งไว้แล้ว";
    SourceUnreadable, "source_unreadable", Text, "อ่านข้อมูลเพลงจาก yt-dlp ไม่ได้";
    SourceUnavailable, "source_unavailable", Text, "เปิดลิงก์นี้ไม่ได้ อาจเป็นวิดีโอส่วนตัว ถูกลบ หรือยังไม่เริ่มฉาย";
    SourceEmpty, "source_empty", Text, "ไม่มีเพลงที่เล่นได้ในลิงก์นี้ (ไม่รองรับไลฟ์สด)";
    AboutSetmusicroom, "about_setmusicroom", Short(100), "สร้างห้องเพลงพร้อม Embed และปุ่ม (เฉพาะแอดมิน)";
    AboutPlay, "about_play", Short(100), "เล่นหรือต่อคิวจากลิงก์ YouTube หรือ playlist";
    AboutPause, "about_pause", Short(100), "หยุดเพลงชั่วคราว";
    AboutResume, "about_resume", Short(100), "เล่นต่อจากจุดที่หยุดไว้";
    AboutSkip, "about_skip", Short(100), "ข้ามไปเพลงถัดไป";
    AboutPrevious, "about_previous", Short(100), "กลับไปเพลงก่อนหน้า";
    AboutStop, "about_stop", Short(100), "หยุดเพลง ล้างคิว และออกจากห้องเสียง";
    AboutQueue, "about_queue", Short(100), "แสดงคิวเพลงถัดไป";
    AboutNowplaying, "about_nowplaying", Short(100), "แสดงเพลงที่กำลังเล่นอยู่";
    AboutLoop, "about_loop", Short(100), "เลือกโหมดเล่นซ้ำ";
    AboutVolume, "about_volume", Short(100), "ปรับระดับเสียง 0-100";
    AboutHelp, "about_help", Short(100), "แสดงคู่มือการใช้งาน";
    ParamUrl, "param_url", Short(100), "ลิงก์ YouTube หรือ playlist";
    ParamMode, "param_mode", Short(100), "โหมดเล่นซ้ำ";
    ParamLevel, "param_level", Short(100), "ระดับเสียง 0-100";
}

impl Msg {
    /// ชื่อใน `config.json`
    pub fn key(self) -> &'static str {
        self.info().0
    }

    pub fn default_text(self) -> &'static str {
        self.info().2
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|message| message.key() == key)
    }

    /// ตรวจข้อความที่ผู้ใช้แก้ เพราะข้อความที่ผิดกฎทำให้ Discord ปฏิเสธทั้งกรอบ
    pub fn check(self, text: &str) -> Result<(), String> {
        let (key, kind, default) = self.info();
        if text.trim().is_empty() {
            return Err(format!("messages.{key} ห้ามว่าง"));
        }
        let limit = match kind {
            Text => 500,
            Short(limit) => limit,
            Emoji => 64,
        };
        if text.chars().count() > limit {
            return Err(format!("messages.{key} ต้องยาวไม่เกิน {limit} ตัวอักษร"));
        }
        if kind == Emoji && !is_emoji(text) {
            return Err(format!(
                "messages.{key} ต้องเป็น emoji หนึ่งตัว หรือ emoji ของ server แบบ <:ชื่อ:ID>"
            ));
        }
        let allowed = slots(default);
        match slots(text).into_iter().find(|slot| !allowed.contains(slot)) {
            Some(slot) if allowed.is_empty() => {
                Err(format!("messages.{key} ใช้ช่อง {{{slot}}} ไม่ได้"))
            }
            Some(slot) => Err(format!(
                "messages.{key} ไม่มีช่อง {{{slot}}} ใช้ได้เฉพาะ {{{}}}",
                allowed.join("}, {")
            )),
            None => Ok(()),
        }
    }
}

/// แยก `{ชื่อ}` ออกจากข้อความ คืน (ข้อความก่อนช่อง, ชื่อช่อง, ส่วนที่เหลือ)
fn next_slot(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once('{')?;
    let (name, after) = rest.split_once('}')?;
    Some((before, name, after))
}

fn slots(mut text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    while let Some((_, name, after)) = next_slot(text) {
        found.push(name);
        text = after;
    }
    found
}

/// เติมค่าในรอบเดียว ชื่อเพลงที่มี `{...}` จึงไม่ถูกแทนซ้ำ
pub fn fill(mut template: &str, values: &[(&str, &str)]) -> String {
    let mut text = String::new();
    while let Some((before, name, after)) = next_slot(template) {
        text += before;
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            text += value;
        }
        template = after;
    }
    text + template
}

fn is_emoji(text: &str) -> bool {
    if let Some(custom) = text.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
        let parts: Vec<_> = custom.split(':').collect();
        return matches!(parts[..], ["" | "a", name, id]
            if !name.is_empty() && id.parse::<u64>().is_ok_and(|id| id != 0));
    }
    let wrong = |c: char| {
        c.is_whitespace() || c.is_ascii_alphabetic() || ('\u{0E00}'..='\u{0E7F}').contains(&c)
    };
    !text.is_ascii() && !text.contains(wrong) && text.chars().count() <= 12
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_keys_are_unique() {
        for message in Msg::ALL {
            assert_eq!(message.check(message.default_text()), Ok(()));
            assert_eq!(Msg::from_key(message.key()), Some(*message));
        }
    }

    #[test]
    fn fill_replaces_slots_once() {
        let values = [("title", "{count}"), ("count", "3")];
        assert_eq!(
            fill("ข้าม {title} แล้ว {count}", &values),
            "ข้าม {count} แล้ว 3"
        );
        assert_eq!(fill("a { b", &values), "a { b");
        assert_eq!(fill("ไม่มีช่อง", &values), "ไม่มีช่อง");
    }

    #[test]
    fn bad_messages_name_the_problem() {
        for (message, text, problem) in [
            (Msg::Skipped, "ข้าม {titel}", "{title}"),
            (Msg::Paused, "หยุด {title}", "{title}"),
            (Msg::Paused, "  ", "ห้ามว่าง"),
            (Msg::AboutPlay, &"a".repeat(101), "100"),
            (Msg::EmojiSkip, "ข้าม", "emoji"),
            (Msg::EmojiSkip, "skip", "emoji"),
            (Msg::EmojiSkip, "<:x:abc>", "emoji"),
        ] {
            let error = message.check(text).unwrap_err();
            assert!(
                error.contains(message.key()) && error.contains(problem),
                "{error}"
            );
        }
        for emoji in ["👉", "1️⃣", "<:skip:123>", "<a:skip:123>"] {
            assert_eq!(Msg::EmojiSkip.check(emoji), Ok(()), "{emoji}");
        }
    }
}
