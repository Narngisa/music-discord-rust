//! สถานะเครื่องเล่น: คิว, loop, skip, pause และ volume โดยไม่ผูกกับ Discord

use std::collections::VecDeque;

pub const MAX_VOLUME: u8 = 100;
const HISTORY_LIMIT: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    #[default]
    Off,
    Track,
    Queue,
}

impl LoopMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Track, Self::Queue];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Track => "track",
            Self::Queue => "queue",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// `Player` กำหนดให้ตอนต่อคิว ใช้ชี้เพลงแม้ลำดับคิวเปลี่ยนไปแล้ว
    pub id: u64,
    pub title: String,
    pub url: String,
    pub seconds: Option<u64>,
    /// URL ภาพปก
    pub cover: String,
    pub requester: u64,
}

/// ส่วนที่เก็บไว้ใช้ต่อหลังรีสตาร์ต
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub current: Option<Track>,
    pub queue: Vec<Track>,
    pub history: Vec<Track>,
    pub loop_mode: LoopMode,
    pub volume: u8,
    pub paused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseError {
    NothingPlaying,
    Unchanged,
}

#[derive(Debug)]
pub struct Player {
    current: Option<Track>,
    queue: VecDeque<Track>,
    /// เพลงที่เล่นไปแล้ว ล่าสุดอยู่ท้าย
    history: VecDeque<Track>,
    loop_mode: LoopMode,
    volume: u8,
    paused: bool,
    /// เริ่มเพลงแล้วแต่ยังไม่มีเสียง
    loading: bool,
    play_id: u64,
    last_track_id: u64,
}

impl Player {
    pub fn new(volume: u8) -> Self {
        Self {
            current: None,
            queue: VecDeque::new(),
            history: VecDeque::new(),
            loop_mode: LoopMode::Off,
            volume: volume.min(MAX_VOLUME),
            paused: false,
            loading: false,
            play_id: 0,
            last_track_id: 0,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            current: self.current.clone(),
            queue: self.queue.iter().cloned().collect(),
            history: self.history.iter().cloned().collect(),
            loop_mode: self.loop_mode,
            volume: self.volume,
            paused: self.paused,
        }
    }

    /// เพลงที่ค้างอยู่จะพักไว้จนกว่าจะเรียก `restart`
    pub fn restore(saved: Snapshot) -> Self {
        let tracks = saved
            .current
            .iter()
            .chain(&saved.queue)
            .chain(&saved.history);
        let last_track_id = tracks.map(|track| track.id).max().unwrap_or(0);
        Self {
            paused: saved.current.is_some(),
            current: saved.current,
            queue: saved.queue.into(),
            history: saved.history.into(),
            loop_mode: saved.loop_mode,
            last_track_id,
            ..Self::new(saved.volume)
        }
    }

    /// เริ่มเพลงปัจจุบันใหม่ตั้งแต่ต้น
    pub fn restart(&mut self) {
        self.start();
    }

    pub fn current(&self) -> Option<&Track> {
        self.current.as_ref()
    }

    pub fn queue(&self) -> &VecDeque<Track> {
        &self.queue
    }

    pub fn loop_mode(&self) -> LoopMode {
        self.loop_mode
    }

    pub fn volume(&self) -> u8 {
        self.volume
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// เสียงของเพลงปัจจุบันพร้อมแล้ว
    pub fn set_ready(&mut self) {
        self.loading = false;
    }

    /// เปลี่ยนทุกครั้งที่เริ่มเล่นหรือหยุด ใช้แยก event ของเพลงเก่าที่มาช้า
    pub fn play_id(&self) -> u64 {
        self.play_id
    }

    /// ต่อคิว คืน `true` ถ้าไม่มีเพลงเล่นอยู่และต้องเริ่มเล่นเพลงใหม่
    pub fn enqueue(&mut self, tracks: impl IntoIterator<Item = Track>) -> bool {
        for mut track in tracks {
            self.last_track_id += 1;
            track.id = self.last_track_id;
            self.queue.push_back(track);
        }
        if self.current.is_some() || self.queue.is_empty() {
            return false;
        }
        self.play_next();
        true
    }

    /// เพลงเล่นจบตามปกติ
    pub fn finish(&mut self) {
        match self.loop_mode {
            LoopMode::Off => {
                self.remember();
                self.play_next();
            }
            LoopMode::Track => {
                self.start();
            }
            LoopMode::Queue => {
                self.remember();
                self.queue.extend(self.current.take());
                self.play_next();
            }
        }
    }

    /// ข้ามเพลง คืนเพลงที่ถูกข้าม ถ้าไม่มีเพลงถัดไปจะหยุดเล่นไม่ว่า loop โหมดใด
    pub fn skip(&mut self) -> Option<Track> {
        self.remember();
        let skipped = self.current.take()?;
        if self.loop_mode == LoopMode::Queue && !self.queue.is_empty() {
            self.queue.push_back(skipped.clone());
        }
        self.play_next();
        Some(skipped)
    }

    /// ข้ามไปเพลงที่เลือกในคิว เพลงที่ถูกข้ามจะไปท้ายคิวถ้าเปิด loop ไม่อย่างนั้นถูกตัดออก
    /// คืน `false` ถ้าเพลงนั้นไม่อยู่ในคิวแล้ว
    pub fn jump(&mut self, id: u64) -> bool {
        let Some(index) = self.queue.iter().position(|track| track.id == id) else {
            return false;
        };
        self.remember();
        let mut skipped: Vec<_> = self.current.take().into_iter().collect();
        skipped.extend(self.queue.drain(..index));
        if self.loop_mode != LoopMode::Off {
            self.queue.extend(skipped);
        }
        self.play_next();
        true
    }

    /// เพลงที่จะเล่นถ้ากดย้อนกลับ
    pub fn previous(&self) -> Option<&Track> {
        let current = self.current.as_ref().map(|track| track.id);
        self.history
            .iter()
            .rev()
            .find(|track| Some(track.id) != current)
    }

    /// กลับไปเพลงก่อนหน้า เพลงที่เล่นอยู่จะรอเป็นเพลงถัดไป คืน `false` ถ้าไม่มี
    pub fn go_back(&mut self) -> bool {
        let Some(previous) = self.previous().cloned() else {
            return false;
        };
        while self
            .history
            .pop_back()
            .is_some_and(|track| track.id != previous.id)
        {}
        // ตอน loop queue เพลงนี้รออยู่ท้ายคิวแล้ว ต้องเอาออกเพื่อไม่ให้ซ้ำ
        self.queue.retain(|track| track.id != previous.id);
        if let Some(current) = self.current.take() {
            self.queue.push_front(current);
        }
        self.queue.push_front(previous);
        self.play_next();
        true
    }

    fn remember(&mut self) {
        if let Some(track) = &self.current {
            self.history.push_back(track.clone());
            if self.history.len() > HISTORY_LIMIT {
                self.history.pop_front();
            }
        }
    }

    /// เพลงเล่นไม่ได้: ตัดออกเสมอ แม้เปิด loop
    pub fn fail(&mut self) -> Option<Track> {
        let failed = self.current.take();
        self.play_next();
        failed
    }

    pub fn stop(&mut self) {
        self.queue.clear();
        self.history.clear();
        self.play_next();
    }

    pub fn set_paused(&mut self, paused: bool) -> Result<(), PauseError> {
        if self.current.is_none() {
            return Err(PauseError::NothingPlaying);
        }
        if self.paused == paused {
            return Err(PauseError::Unchanged);
        }
        self.paused = paused;
        Ok(())
    }

    pub fn set_loop(&mut self, mode: LoopMode) {
        self.loop_mode = mode;
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(MAX_VOLUME);
    }

    fn play_next(&mut self) {
        self.current = self.queue.pop_front();
        self.start();
    }

    fn start(&mut self) {
        self.paused = false;
        self.loading = self.current.is_some();
        self.play_id += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str) -> Track {
        Track {
            id: 0,
            title: name.into(),
            url: String::new(),
            seconds: None,
            cover: String::new(),
            requester: 1,
        }
    }

    fn player(names: &[&str], mode: LoopMode) -> Player {
        let mut player = Player::new(50);
        assert!(player.enqueue(names.iter().map(|name| track(name))));
        player.set_loop(mode);
        player
    }

    fn state(player: &Player) -> (Option<&str>, Vec<&str>) {
        (
            player.current().map(|t| t.title.as_str()),
            player.queue().iter().map(|t| t.title.as_str()).collect(),
        )
    }

    #[test]
    fn restored_player_waits_then_continues() {
        let mut before = player(&["a", "b", "c"], LoopMode::Queue);
        before.set_volume(70);
        before.finish();

        let mut p = Player::restore(before.snapshot());
        assert_eq!(state(&p), (Some("b"), vec!["c", "a"]));
        assert_eq!((p.loop_mode(), p.volume()), (LoopMode::Queue, 70));
        assert!(p.paused() && !p.loading());
        assert_eq!(p.previous().unwrap().title, "a");

        // id ใหม่ต้องไม่ซ้ำกับเพลงเดิม
        p.enqueue([track("d")]);
        assert_eq!(p.queue().back().unwrap().id, 4);

        let play_id = p.play_id();
        p.restart();
        assert!(!p.paused() && p.loading() && p.play_id() != play_id);
        assert!(!Player::restore(Player::new(50).snapshot()).paused());
    }

    #[test]
    fn enqueue_starts_only_when_idle() {
        let mut p = Player::new(50);
        assert!(!p.enqueue([]));
        assert!(p.enqueue([track("a"), track("b")]));
        assert!(!p.enqueue([track("c")]));
        assert_eq!(state(&p), (Some("a"), vec!["b", "c"]));
    }

    #[test]
    fn finish_follows_loop_mode() {
        let mut p = player(&["a", "b"], LoopMode::Off);
        p.finish();
        assert_eq!(state(&p), (Some("b"), vec![]));
        p.finish();
        assert_eq!(state(&p), (None, vec![]));

        let mut p = player(&["a", "b"], LoopMode::Track);
        p.finish();
        assert_eq!(state(&p), (Some("a"), vec!["b"]));

        let mut p = player(&["a", "b"], LoopMode::Queue);
        p.finish();
        assert_eq!(state(&p), (Some("b"), vec!["a"]));

        let mut p = player(&["a"], LoopMode::Queue);
        p.finish();
        assert_eq!(state(&p), (Some("a"), vec![]));
    }

    #[test]
    fn skip_in_track_mode_loops_the_new_track() {
        let mut p = player(&["a", "b", "c"], LoopMode::Track);
        assert_eq!(p.skip().unwrap().title, "a");
        assert_eq!(p.loop_mode(), LoopMode::Track);
        p.finish();
        assert_eq!(state(&p), (Some("b"), vec!["c"]));
    }

    #[test]
    fn skip_in_queue_mode_moves_track_to_the_back() {
        let mut p = player(&["a", "b"], LoopMode::Queue);
        p.skip();
        assert_eq!(state(&p), (Some("b"), vec!["a"]));
    }

    #[test]
    fn skip_without_a_next_track_stops_in_every_mode() {
        for mode in [LoopMode::Off, LoopMode::Track, LoopMode::Queue] {
            let mut p = player(&["a"], mode);
            assert!(p.skip().is_some());
            assert_eq!(state(&p), (None, vec![]));
            assert!(p.skip().is_none());
        }
    }

    #[test]
    fn failed_track_is_dropped_in_every_mode() {
        for mode in [LoopMode::Off, LoopMode::Track, LoopMode::Queue] {
            let mut p = player(&["a", "b"], mode);
            assert_eq!(p.fail().unwrap().title, "a");
            assert_eq!(state(&p), (Some("b"), vec![]));
        }
    }

    #[test]
    fn stop_clears_everything_but_settings() {
        let mut p = player(&["a", "b"], LoopMode::Queue);
        p.set_volume(70);
        p.stop();
        assert_eq!(state(&p), (None, vec![]));
        assert_eq!((p.loop_mode(), p.volume()), (LoopMode::Queue, 70));
    }

    #[test]
    fn every_transition_invalidates_old_events() {
        let mut p = player(&["a", "b", "c", "d"], LoopMode::Track);
        let mut last = p.play_id();
        for step in [
            Player::finish as fn(&mut Player),
            |p| drop(p.skip()),
            |p| drop(p.fail()),
            Player::stop,
        ] {
            step(&mut p);
            assert_ne!(p.play_id(), last);
            last = p.play_id();
        }
    }

    #[test]
    fn every_start_is_loading_until_ready() {
        let mut p = player(&["a", "b"], LoopMode::Track);
        assert!(p.loading());
        p.set_ready();
        assert!(!p.loading());
        p.finish();
        assert!(p.loading());
        p.stop();
        assert!(!p.loading());
    }

    #[test]
    fn go_back_replays_history_in_order() {
        let mut p = player(&["a", "b", "c", "d"], LoopMode::Off);
        assert!(!p.go_back());
        p.finish();
        p.skip();
        assert_eq!(state(&p), (Some("c"), vec!["d"]));
        assert!(p.go_back());
        assert_eq!(state(&p), (Some("b"), vec!["c", "d"]));
        assert!(p.go_back());
        assert_eq!(state(&p), (Some("a"), vec!["b", "c", "d"]));
        assert!(!p.go_back());
        p.finish();
        assert_eq!(state(&p), (Some("b"), vec!["c", "d"]));
        assert_eq!(p.previous().unwrap().title, "a");
    }

    #[test]
    fn go_back_does_not_duplicate_in_loop_queue() {
        let mut p = player(&["a", "b", "c"], LoopMode::Queue);
        p.finish();
        assert!(p.go_back());
        assert_eq!(state(&p), (Some("a"), vec!["b", "c"]));

        let mut single = player(&["a"], LoopMode::Queue);
        single.finish();
        assert!(!single.go_back());
        assert_eq!(state(&single), (Some("a"), vec![]));
    }

    #[test]
    fn go_back_works_after_the_last_track_but_not_after_stop() {
        let mut p = player(&["a"], LoopMode::Off);
        p.finish();
        assert!(p.go_back());
        assert_eq!(state(&p), (Some("a"), vec![]));
        p.skip();
        p.stop();
        assert!(!p.go_back());
    }

    #[test]
    fn failed_tracks_are_not_remembered_and_history_is_bounded() {
        let mut p = player(&["a", "b"], LoopMode::Off);
        p.fail();
        assert!(p.previous().is_none());

        let mut p = Player::new(50);
        p.enqueue((0..100).map(|n| track(&n.to_string())));
        for _ in 0..90 {
            p.finish();
        }
        let steps = (0..100).take_while(|_| p.go_back()).count();
        assert_eq!(steps, HISTORY_LIMIT);
    }

    #[test]
    fn pause_and_resume() {
        let mut p = Player::new(50);
        assert_eq!(p.set_paused(true), Err(PauseError::NothingPlaying));
        p.enqueue([track("a"), track("b")]);
        assert_eq!(p.set_paused(false), Err(PauseError::Unchanged));
        assert_eq!(p.set_paused(true), Ok(()));
        assert_eq!(p.set_paused(true), Err(PauseError::Unchanged));
        p.skip();
        assert!(!p.paused());
    }

    #[test]
    fn volume_stays_in_range() {
        let mut p = Player::new(50);
        assert_eq!(p.volume(), 50);
        p.set_volume(0);
        assert_eq!(p.volume(), 0);
        p.set_volume(200);
        assert_eq!(p.volume(), 100);
    }

    #[test]
    fn jump_drops_or_requeues_the_skipped_tracks() {
        for (mode, rest) in [
            (LoopMode::Off, vec!["d"]),
            (LoopMode::Track, vec!["d", "a", "b"]),
            (LoopMode::Queue, vec!["d", "a", "b"]),
        ] {
            let mut p = player(&["a", "b", "c", "d"], mode);
            let (id, before) = (p.queue()[1].id, p.play_id());
            assert!(p.jump(id));
            assert_eq!(state(&p), (Some("c"), rest));
            assert_ne!(p.play_id(), before);
        }
    }

    #[test]
    fn jump_follows_the_track_not_its_position() {
        let mut p = player(&["a", "b", "c", "d"], LoopMode::Off);
        let (b, d) = (p.queue()[0].id, p.queue()[2].id);
        p.skip();
        assert!(!p.jump(b));
        assert_eq!(state(&p), (Some("b"), vec!["c", "d"]));
        assert!(p.jump(d));
        assert_eq!(state(&p), (Some("d"), vec![]));
    }
}
