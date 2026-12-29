//! Seam 4: Chords library selection, starred chords, trainer drills, active segment credit, and streak math.

use crate::types::{
    ChordDisplayMode, ChordInstrumentKind, ChordLibraryCategory, TrainerActiveSegment,
    TrainerFrameSnapshot, TrainerProgressState, TrainerStudioMode, MIN_PRACTICE_CREDIT_SECONDS,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct TrainerChordsState {
    pub chord_lib_category: ChordLibraryCategory,
    pub chord_search_query: String,
    pub starred_chords: Vec<String>,
    pub chord_instrument: ChordInstrumentKind,
    pub chord_root_pc: u8,
    pub chord_quality: u8,
    pub chord_slash_bass_pc: i8,
    pub chord_voicing_index: usize,
    pub selected_capo_voicing_id: Option<String>,
    pub chord_display_mode: ChordDisplayMode,
    pub selected_chord_id: String,
    pub trainer_mode: TrainerStudioMode,
    pub selected_pattern_index: usize,
    pub selected_progression_id: String,
    pub use_progression_loop: bool,
    pub trainer_key_pc: u8,
    pub trainer_bpm: f64,
    pub trainer_speed_pct: i32,
    pub trainer_beats_per_chord: i32,
    pub trainer_count_in_bars: i32,
    pub trainer_click_mix: i32,
    pub trainer_single_bar_loop: bool,
    pub trainer_ramp_enabled: bool,
    pub trainer_ramp_target_bpm: f64,
    pub trainer_ramp_step_bpm: f64,
    pub trainer_ramp_bars_per_step: i32,
    pub trainer_mic_check_enabled: bool,
    pub trainer_custom_slots: Vec<[u8; 2]>,
    pub trainer_playing: bool,
    pub trainer_paused: bool,
    pub inspected_chord_slot: Option<usize>,
    pub trainer_frame: TrainerFrameSnapshot,
    pub trainer_progress: TrainerProgressState,
    pub active_segment: Option<TrainerActiveSegment>,
    pub pending_time_by_pattern: BTreeMap<String, i64>,
    pub pending_best_bpm_by_pattern: BTreeMap<String, f64>,
}

impl Default for TrainerChordsState {
    fn default() -> Self {
        Self {
            chord_lib_category: ChordLibraryCategory::All,
            chord_search_query: String::new(),
            starred_chords: Vec::new(),
            chord_instrument: ChordInstrumentKind::GuitarStandard,
            chord_root_pc: 0,
            chord_quality: 0,
            chord_slash_bass_pc: -1,
            chord_voicing_index: 0,
            selected_capo_voicing_id: None,
            chord_display_mode: ChordDisplayMode::Fingers,
            selected_chord_id: "C".to_string(),
            trainer_mode: TrainerStudioMode::Demo,
            selected_pattern_index: 1,
            selected_progression_id: "pop-1564".to_string(),
            use_progression_loop: true,
            trainer_key_pc: 0,
            trainer_bpm: 96.0,
            trainer_speed_pct: 100,
            trainer_beats_per_chord: 4,
            trainer_count_in_bars: 1,
            trainer_click_mix: 1,
            trainer_single_bar_loop: false,
            trainer_ramp_enabled: false,
            trainer_ramp_target_bpm: 120.0,
            trainer_ramp_step_bpm: 4.0,
            trainer_ramp_bars_per_step: 4,
            trainer_mic_check_enabled: false,
            trainer_custom_slots: vec![[0, 0], [7, 0], [9, 1], [5, 0]],
            trainer_playing: false,
            trainer_paused: false,
            inspected_chord_slot: None,
            trainer_frame: TrainerFrameSnapshot::default(),
            trainer_progress: TrainerProgressState::default(),
            active_segment: None,
            pending_time_by_pattern: BTreeMap::new(),
            pending_best_bpm_by_pattern: BTreeMap::new(),
        }
    }
}

pub fn chord_key(root_pc: u8, quality: u8, bass_pc: i8) -> String {
    format!("{}:{}:{}", root_pc % 12, quality, bass_pc)
}

pub fn parse_chord_key(key: &str) -> Option<(u8, u8, i8)> {
    let mut parts = key.split(':');
    let r = parts.next()?.parse::<u8>().ok()?;
    let q = parts.next()?.parse::<u8>().ok()?;
    let b = parts.next()?.parse::<i8>().ok()?;
    if parts.next().is_some() || q >= 13 || !(-1..12).contains(&b) {
        return None;
    }
    Some((r % 12, q, b))
}

/// Converts a civil Gregorian date (`year, month 1..=12, day 1..=31`) to days since 1970-01-01.
/// Howard Hinnant's `days_from_civil` algorithm (pure integer math, no libc/timezone deps).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let d = d as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn parse_day(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let y = it.next()?.parse::<i32>().ok()?;
    let m = it.next()?.parse::<u32>().ok()?;
    let d = it.next()?.parse::<u32>().ok()?;
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

pub fn updated_streak(current_streak: i32, last_session_day: &str, today_day: &str) -> (i32, String) {
    if last_session_day == today_day {
        return (current_streak.max(1), today_day.to_string());
    }
    if let (Some(prev), Some(today)) = (parse_day(last_session_day), parse_day(today_day)) {
        if today - prev == 1 {
            return (current_streak.max(0) + 1, today_day.to_string());
        }
    }
    (1, today_day.to_string())
}

impl TrainerChordsState {
    pub fn pending_eligible_seconds(&self) -> i64 {
        self.pending_time_by_pattern.values().sum()
    }

    pub fn toggle_starred(&mut self, root_pc: u8, quality: u8, bass_pc: i8) {
        let key = chord_key(root_pc, quality, bass_pc);
        if let Some(pos) = self.starred_chords.iter().position(|k| k == &key) {
            self.starred_chords.remove(pos);
        } else {
            self.starred_chords.push(key);
        }
    }

    pub fn is_starred(&self, root_pc: u8, quality: u8, bass_pc: i8) -> bool {
        let key = chord_key(root_pc, quality, bass_pc);
        self.starred_chords.iter().any(|k| k == &key)
    }

    pub fn set_ramp_step_bpm(&mut self, v: f64) {
        self.trainer_ramp_step_bpm = ((v * 2.0).round() / 2.0).clamp(0.5, 20.0);
    }

    pub fn set_ramp_bars_per_step(&mut self, v: i32) {
        self.trainer_ramp_bars_per_step = v.clamp(1, 64);
    }

    pub fn set_beats_per_chord(&mut self, v: i32) {
        self.trainer_beats_per_chord = v.clamp(1, 16);
    }

    pub fn set_ramp_target_bpm(&mut self, v: f64) {
        self.trainer_ramp_target_bpm = v.clamp(40.0, 220.0);
    }

    pub fn update_custom_slot(&mut self, index: usize, root_pc: u8, quality: u8) -> bool {
        if let Some(slot) = self.trainer_custom_slots.get_mut(index) {
            *slot = [root_pc % 12, quality];
            true
        } else {
            false
        }
    }

    pub fn add_custom_slot(&mut self, root_pc: u8, quality: u8) -> bool {
        if self.trainer_custom_slots.len() >= 4 {
            return false;
        }
        self.trainer_custom_slots.push([root_pc % 12, quality]);
        true
    }

    pub fn remove_custom_slot(&mut self, index: usize) -> bool {
        if self.trainer_custom_slots.len() <= 2 || index >= self.trainer_custom_slots.len() {
            return false;
        }
        self.trainer_custom_slots.remove(index);
        true
    }

    pub fn begin_segment(&mut self, pattern_id: &str, now_s: f64, count_in_duration_s: f64) {
        let pct = if self.trainer_mode == TrainerStudioMode::PatternDrill {
            self.trainer_speed_pct
        } else {
            100
        };
        let eff_bpm = self.trainer_bpm * (pct as f64) / 100.0;
        self.active_segment = Some(TrainerActiveSegment {
            pattern_id: pattern_id.to_string(),
            started_at_s: now_s,
            earliest_practice_at_s: now_s + count_in_duration_s,
            effective_bpm: eff_bpm,
            saw_live_frame: false,
            live_practice_started_at_s: None,
        });
    }

    pub fn set_inspected_chord_slot(&mut self, slot: Option<usize>) {
        self.inspected_chord_slot = slot;
    }

    pub fn clear_inspected_chord_slot(&mut self) {
        self.inspected_chord_slot = None;
    }

    pub fn pause(&mut self, now_s: f64) -> bool {
        if !self.trainer_playing || self.trainer_paused {
            return false;
        }
        self.flush_segment(now_s);
        self.trainer_paused = true;
        self.trainer_frame.paused = true;
        self.trainer_frame.string_pulse_q8 = [0; 8];
        true
    }

    pub fn resume(&mut self, now_s: f64, pattern_id: Option<&str>) -> bool {
        if !self.trainer_playing || !self.trainer_paused {
            return false;
        }
        self.trainer_paused = false;
        self.trainer_frame.paused = false;
        self.inspected_chord_slot = None;
        if let Some(pid) = pattern_id {
            self.begin_segment(pid, now_s, 0.0);
        }
        true
    }

    pub fn observe_live_frame(&mut self, tf: TrainerFrameSnapshot, now_s: f64) {
        if self.trainer_paused || tf.paused {
            return;
        }
        self.trainer_frame = tf;
        if !self.trainer_playing || !tf.playing {
            return;
        }
        let Some(seg) = self.active_segment.as_mut() else {
            return;
        };
        seg.saw_live_frame = true;
        if !tf.in_count_in {
            if seg.live_practice_started_at_s.is_none() {
                seg.live_practice_started_at_s = Some(now_s);
            }
            if tf.current_bpm_milli >= 20_000 {
                seg.effective_bpm = seg.effective_bpm.max((tf.current_bpm_milli as f64) / 1000.0);
            }
        }
    }

    pub fn flush_segment(&mut self, now_s: f64) {
        let Some(seg) = self.active_segment.take() else {
            return;
        };
        let elapsed = if let Some(live_start) = seg.live_practice_started_at_s {
            (now_s - live_start).floor().max(0.0) as i64
        } else if seg.saw_live_frame {
            0
        } else {
            (now_s - seg.earliest_practice_at_s).floor().max(0.0) as i64
        };
        if elapsed > 0 {
            *self
                .pending_time_by_pattern
                .entry(seg.pattern_id.clone())
                .or_insert(0) += elapsed;
            let entry = self
                .pending_best_bpm_by_pattern
                .entry(seg.pattern_id)
                .or_insert(0.0);
            if seg.effective_bpm > *entry {
                *entry = seg.effective_bpm;
            }
        }
    }

    pub fn clear_pending_credit(&mut self) {
        self.active_segment = None;
        self.pending_time_by_pattern.clear();
        self.pending_best_bpm_by_pattern.clear();
    }

    /// Commits pending practice credit if earned. Returns `true` when `SaveState` is needed.
    pub fn record_session_if_earned(&mut self, today_day: &str) -> bool {
        let total_elapsed: i64 = self.pending_time_by_pattern.values().sum();
        let practiced_bars = self.trainer_frame.practice_bar;
        if total_elapsed < MIN_PRACTICE_CREDIT_SECONDS && practiced_bars < 1 {
            self.pending_time_by_pattern.clear();
            self.pending_best_bpm_by_pattern.clear();
            return false;
        }
        let n_patterns = self.pending_time_by_pattern.len();
        for (pat_id, secs) in std::mem::take(&mut self.pending_time_by_pattern) {
            let qualifies = secs >= MIN_PRACTICE_CREDIT_SECONDS
                || (practiced_bars >= 1 && n_patterns == 1 && secs > 0);
            if qualifies {
                if let Some(pat_bpm) = self.pending_best_bpm_by_pattern.get(&pat_id).copied() {
                    let cur = self
                        .trainer_progress
                        .pattern_best_bpm
                        .entry(pat_id)
                        .or_insert(0.0);
                    if pat_bpm > *cur {
                        *cur = pat_bpm;
                    }
                }
            }
        }
        self.pending_best_bpm_by_pattern.clear();
        let (streak_days, day_str) = updated_streak(
            self.trainer_progress.streak_days,
            &self.trainer_progress.last_session_day,
            today_day,
        );
        self.trainer_progress.streak_days = streak_days;
        self.trainer_progress.last_session_day = day_str;
        self.trainer_progress.total_practice_s += total_elapsed.max(0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(in_count_in: bool, practice_bar: u32, bpm_milli: u32) -> TrainerFrameSnapshot {
        TrainerFrameSnapshot {
            playing: true,
            in_count_in,
            practice_bar,
            current_bpm_milli: bpm_milli,
            ..Default::default()
        }
    }

    #[test]
    fn days_from_civil_handles_epoch_month_year_and_leap_boundaries() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 2, 29) - days_from_civil(2024, 2, 28), 1);
        assert_eq!(days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 29), 1);
        assert_eq!(days_from_civil(2025, 3, 1) - days_from_civil(2025, 2, 28), 1);
        assert_eq!(days_from_civil(2026, 1, 1) - days_from_civil(2025, 12, 31), 1);
        assert_eq!(days_from_civil(2000, 3, 1) - days_from_civil(2000, 2, 29), 1);
    }

    #[test]
    fn updated_streak_covers_rollover_gap_backwards_clock_and_invalid_day() {
        assert_eq!(updated_streak(0, "2026-12-25", "2026-12-25"), (1, "2026-12-25".into()));
        assert_eq!(updated_streak(3, "2026-12-25", "2026-12-25"), (3, "2026-12-25".into()));
        assert_eq!(updated_streak(3, "2024-02-28", "2024-02-29"), (4, "2024-02-29".into()));
        assert_eq!(updated_streak(4, "2024-02-29", "2024-03-01"), (5, "2024-03-01".into()));
        assert_eq!(updated_streak(5, "2025-12-31", "2026-01-01"), (6, "2026-01-01".into()));
        assert_eq!(updated_streak(5, "2026-12-20", "2026-12-25"), (1, "2026-12-25".into()));
        assert_eq!(updated_streak(5, "2026-12-25", "2026-12-24"), (1, "2026-12-24".into()));
        assert_eq!(updated_streak(5, "", "2026-12-25"), (1, "2026-12-25".into()));
        assert_eq!(updated_streak(5, "bad-day", "2026-12-25"), (1, "2026-12-25".into()));
    }

    #[test]
    fn credit_rules_bypass_multi_pattern_overwrite_and_abort_clear() {
        let mut s = TrainerChordsState::default();
        s.trainer_playing = true;
        s.trainer_bpm = 100.0;

        // practice_bar >= 1 bypass qualifies a short 2 s single-pattern session.
        s.begin_segment("pat-a", 10.0, 0.0);
        s.observe_live_frame(frame(false, 1, 108_000), 10.0);
        s.flush_segment(12.0);
        assert!(s.record_session_if_earned("2026-12-25"));
        assert_eq!(s.trainer_progress.total_practice_s, 2);
        assert_eq!(s.trainer_progress.pattern_best_bpm.get("pat-a").copied(), Some(108.0));

        // Multi-pattern: 3 s on pat-b (< 4 s) + 5 s on pat-c (>= 4 s) credits total time 8 s,
        // updates best BPM strictly for pat-c, and ignores pat-b (< 4 s threshold).
        s.trainer_frame = frame(false, 1, 100_000);
        s.begin_segment("pat-b", 20.0, 0.0);
        s.flush_segment(23.0);
        s.begin_segment("pat-c", 30.0, 0.0);
        s.flush_segment(35.0);
        assert!(s.record_session_if_earned("2026-12-26"));
        assert_eq!(s.trainer_progress.total_practice_s, 10);
        assert_eq!(s.trainer_progress.streak_days, 2);
        assert!(!s.trainer_progress.pattern_best_bpm.contains_key("pat-b"));
        assert_eq!(s.trainer_progress.pattern_best_bpm.get("pat-c").copied(), Some(100.0));

        // begin_segment overwrites any unflushed active segment cleanly.
        s.begin_segment("pat-d", 40.0, 0.0);
        s.begin_segment("pat-e", 50.0, 0.0);
        s.flush_segment(55.0);
        assert_eq!(s.pending_eligible_seconds(), 5);
        assert!(!s.pending_time_by_pattern.contains_key("pat-d"));

        // clear_pending_credit discards flushed pending time/best BPM (zero ghost credit).
        s.clear_pending_credit();
        assert_eq!(s.pending_eligible_seconds(), 0);
        assert!(s.pending_best_bpm_by_pattern.is_empty());
        assert!(s.active_segment.is_none());
        s.trainer_frame = frame(false, 0, 100_000);
        assert!(!s.record_session_if_earned("2026-12-27"));
        assert_eq!(s.trainer_progress.total_practice_s, 10);
    }

    #[test]
    fn pause_excludes_paused_duration_and_resumes_without_count_in() {
        let mut s = TrainerChordsState::default();
        s.trainer_playing = true;
        s.trainer_bpm = 100.0;

        // Play 3 s post-count-in, pause for 60 s (must add 0 s), resume (include_count_in=false) for 2 s -> 5 s total.
        s.begin_segment("pat-demo", 10.0, 4.0);
        s.observe_live_frame(frame(false, 0, 100_000), 14.0);
        assert!(s.pause(17.0));
        assert!(s.trainer_paused);
        assert!(s.trainer_frame.paused);
        assert_eq!(s.trainer_frame.string_pulse_q8, [0; 8]);
        assert_eq!(s.pending_eligible_seconds(), 3);
        assert!(!s.pause(30.0)); // idempotent while paused

        // Live paused frames must not advance credit.
        let mut paused_f = frame(false, 1, 100_000);
        paused_f.paused = true;
        s.observe_live_frame(paused_f, 50.0);
        assert_eq!(s.pending_eligible_seconds(), 3);

        // Previewing chord while paused preserves inspected slot until resume.
        s.set_inspected_chord_slot(Some(3));
        assert_eq!(s.inspected_chord_slot, Some(3));

        // Resume starts fresh segment with count_in = 0.0 and clears inspected slot.
        assert!(s.resume(77.0, Some("pat-demo")));
        assert!(!s.trainer_paused);
        assert!(!s.trainer_frame.paused);
        assert_eq!(s.inspected_chord_slot, None);
        assert_eq!(s.active_segment.as_ref().unwrap().earliest_practice_at_s, 77.0);
        s.flush_segment(79.0);
        assert_eq!(s.pending_eligible_seconds(), 5);
        assert!(s.record_session_if_earned("2026-12-29"));
        assert_eq!(s.trainer_progress.total_practice_s, 5);

        // Pause during count-in flushes 0 s credit.
        s.begin_segment("pat-demo", 100.0, 4.0);
        s.observe_live_frame(frame(true, 0, 100_000), 102.0);
        assert!(s.pause(106.0));
        assert_eq!(s.pending_eligible_seconds(), 0);
        assert!(!s.record_session_if_earned("2026-12-29"));
    }
}
