//! กฎสิทธิ์ตามห้องเสียง และการนับเวลาออกจากห้องเอง

use std::time::{Duration, Instant};

pub const IDLE_LIMIT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    NotInVoice,
    OtherChannel,
}

impl Denied {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotInVoice => "เข้าห้องเสียงก่อนนะ แล้วลองใหม่อีกครั้ง",
            Self::OtherChannel => "ต้องอยู่ห้องเสียงเดียวกับบอทจึงจะสั่งได้",
        }
    }
}

/// คืนห้องเสียงที่จะใช้ ถ้าผู้สั่งมีสิทธิ์ควบคุมเพลง
pub fn authorize<C: PartialEq>(user: Option<C>, bot: Option<C>) -> Result<C, Denied> {
    match (user, bot) {
        (None, _) => Err(Denied::NotInVoice),
        (Some(user), Some(bot)) if user != bot => Err(Denied::OtherChannel),
        (Some(user), _) => Ok(user),
    }
}

/// เพลงที่ pause อยู่ยังนับว่ามีเพลง จึงไม่ว่างตราบใดที่มีคนฟัง
pub fn is_idle(listeners: usize, has_track: bool) -> bool {
    listeners == 0 || !has_track
}

#[derive(Debug, Default)]
pub struct IdleTimer(Option<Instant>);

impl IdleTimer {
    /// คืน `true` เมื่อว่างต่อเนื่องครบกำหนด
    pub fn update(&mut self, idle: bool, now: Instant) -> bool {
        if !idle {
            self.0 = None;
            return false;
        }
        now.duration_since(*self.0.get_or_insert(now)) >= IDLE_LIMIT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_needs_the_same_voice_channel() {
        assert_eq!(authorize::<u64>(None, None), Err(Denied::NotInVoice));
        assert_eq!(authorize(None, Some(1)), Err(Denied::NotInVoice));
        assert_eq!(authorize(Some(2), Some(1)), Err(Denied::OtherChannel));
        assert_eq!(authorize(Some(1), Some(1)), Ok(1));
        assert_eq!(authorize(Some(2), None), Ok(2));
    }

    #[test]
    fn idle_without_listeners_or_without_music() {
        assert!(is_idle(0, true));
        assert!(is_idle(1, false));
        assert!(!is_idle(1, true));
    }

    #[test]
    fn timer_fires_after_two_minutes_and_resets() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut timer = IdleTimer::default();
        assert!(!timer.update(true, at(0)));
        assert!(!timer.update(true, at(119)));
        assert!(timer.update(true, at(120)));
        assert!(!timer.update(false, at(121)));
        assert!(!timer.update(true, at(122)));
        assert!(!timer.update(true, at(241)));
        assert!(timer.update(true, at(242)));
    }
}
