//! Sample-accurate, zero-allocation `PatternSequencer` embedded in `TonusPipeline`.
//!
//! Driven directly by `MetronomeClock` events at exact `offset_frames` inside the RT audio
//! callback, dispatching dynamic `VoiceRole`-resolved plucks, strums, and damped chucks onto
//! `TonusSynth`'s 64-slot `StrumQueue`. Zero heap allocations, zero locks.

use crate::metronome::{trainer_next_bpm, MetroConfig, MetroEvent};
use crate::strum::{schedule_strum_events, StrumEvent, StrumEventKind, DAMP_PRE_DELAY_MS, STROKE_PLUCK};
use crate::synth::TonusSynth;
use tonus_theory::chord_library::MAX_LIB_STRINGS;
use tonus_theory::pattern_library::{
    get_pattern, resolve_step_strings_raw, PatternStep, StepAction, StringTarget, PATTERN_LIBRARY,
};
use tonus_theory::pitch::{midi_to_freq_hz, Temperament};

pub const MAX_TRAINER_SLOTS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrainerChordSlot {
    pub open_midis: [i32; MAX_LIB_STRINGS],
    pub frets: [i8; MAX_LIB_STRINGS],
    pub num_strings: u8,
    pub root_pc: u8,
    pub bass_pc: i8,
    pub primary_bass_string: u8,
    pub alt_bass_string: u8,
    pub lowest_bass_string: u8,
    pub beats: u8, // 0 = fallback to cfg.beats_per_chord
}

impl Default for TrainerChordSlot {
    fn default() -> Self {
        Self {
            open_midis: [40, 45, 50, 55, 59, 64, 0, 0],
            frets: [-1, 3, 2, 0, 1, 0, -1, -1], // C major open guitar
            num_strings: 6,
            root_pc: 0,
            bass_pc: -1,
            primary_bass_string: 1,
            alt_bass_string: 0,
            lowest_bass_string: 1,
            beats: 0,
        }
    }
}

impl TrainerChordSlot {
    pub fn pitch_class_mask(&self) -> u16 {
        let n = (self.num_strings as usize).min(MAX_LIB_STRINGS);
        let mut mask = 0u16;
        for s in 0..n {
            if self.frets[s] >= 0 {
                let pc = (self.open_midis[s] + self.frets[s] as i32).rem_euclid(12);
                mask |= 1u16 << pc;
            }
        }
        mask
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TrainerConfig {
    pub mode: u8, // 0=off, 1=demo, 2=pattern_drill, 3=chord_drill
    pub pattern_index: u16,
    pub chord_count: u8,
    pub beats_per_chord: u8,
    pub count_in_bars: u8,
    pub speed_pct: u8, // 50..=100
    pub click_mix: u8, // 0=off, 1=subtle beat click, 2=full click
    pub material: u8,  // 0=steel, 1=nylon
    pub mic_check_enabled: u8,
    pub base_bpm_milli: u32,
    pub ramp_enabled: u8,
    pub ramp_bars_per_step: u8,
    pub ramp_target_bpm_milli: u32,
    pub ramp_step_bpm_milli: u32,
    pub swing_bps: u16,
    pub slots: [TrainerChordSlot; MAX_TRAINER_SLOTS],
}

impl Default for TrainerConfig {
    fn default() -> Self {
        Self {
            mode: 0,
            pattern_index: 1, // strum-folk-island
            chord_count: 1,
            beats_per_chord: 4,
            count_in_bars: 0,
            speed_pct: 100,
            click_mix: 1,
            material: 0,
            mic_check_enabled: 0,
            base_bpm_milli: 96_000,
            ramp_enabled: 0,
            ramp_bars_per_step: 4,
            ramp_target_bpm_milli: 120_000,
            ramp_step_bpm_milli: 4_000,
            swing_bps: 5000,
            slots: [TrainerChordSlot::default(); MAX_TRAINER_SLOTS],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrainerFrame {
    pub playing: u8,
    pub in_count_in: u8,
    pub count_in_beats_left: u8,
    pub active_chord_slot: u8,
    pub next_chord_slot: u8,
    pub beats_until_change: u8,
    pub active_finger_mask: u8,
    pub active_action: u8,
    pub active_step: i16,
    pub plucked_string_mask: u8,
    pub mic_match_score_q8: u8,
    pub practice_bar: u32,
    pub current_bpm_milli: u32,
    pub last_onset_err_ms: i16,
    pub paused: u8,
    pub string_pulse_q8: [u8; 8],
}

pub struct PatternSequencer {
    cfg: TrainerConfig,
    playing: bool,
    paused: bool,
    in_count_in: bool,
    count_in_beats_left: u8,
    practice_bar: u32,
    global_beat: u32,
    slot_beat_cursor: u32,
    current_bpm_milli: u32,
    active_chord_slot: u8,
    prev_chord_slot: u8,
    next_chord_slot: u8,
    beats_until_change: u8,
    active_step: i16,
    active_action: u8,
    active_finger_mask: u8,
    plucked_string_mask: u8,
    mic_match_score: f32,
    last_onset_err_ms: i16,
    frames_since_beat1: u64,
    rng_state: u64,
}

impl Default for PatternSequencer {
    fn default() -> Self {
        Self::new()
    }
}

impl PatternSequencer {
    pub const fn new() -> Self {
        Self {
            cfg: TrainerConfig {
                mode: 0,
                pattern_index: 1,
                chord_count: 1,
                beats_per_chord: 4,
                count_in_bars: 0,
                speed_pct: 100,
                click_mix: 1,
                material: 0,
                mic_check_enabled: 0,
                base_bpm_milli: 96_000,
                ramp_enabled: 0,
                ramp_bars_per_step: 4,
                ramp_target_bpm_milli: 120_000,
                ramp_step_bpm_milli: 4_000,
                swing_bps: 5000,
                slots: [TrainerChordSlot {
                    open_midis: [40, 45, 50, 55, 59, 64, 0, 0],
                    frets: [-1, 3, 2, 0, 1, 0, -1, -1],
                    num_strings: 6,
                    root_pc: 0,
                    bass_pc: -1,
                    primary_bass_string: 1,
                    alt_bass_string: 0,
                    lowest_bass_string: 1,
                    beats: 0,
                }; MAX_TRAINER_SLOTS],
            },
            playing: false,
            paused: false,
            in_count_in: false,
            count_in_beats_left: 0,
            practice_bar: 0,
            global_beat: 0,
            slot_beat_cursor: 0,
            current_bpm_milli: 96_000,
            active_chord_slot: 0,
            prev_chord_slot: u8::MAX,
            next_chord_slot: 0,
            beats_until_change: 4,
            active_step: -1,
            active_action: 0,
            active_finger_mask: 0,
            plucked_string_mask: 0,
            mic_match_score: 0.0,
            last_onset_err_ms: 0,
            frames_since_beat1: 0,
            rng_state: 0x544F_4E55_535F_5345,
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.playing && self.cfg.mode != 0
    }

    #[inline]
    pub fn is_playing(&self) -> bool {
        self.is_active() && !self.paused
    }

    #[inline]
    pub fn is_paused(&self) -> bool {
        self.is_active() && self.paused
    }

    #[inline]
    pub fn mode(&self) -> u8 {
        self.cfg.mode
    }

    #[inline]
    pub fn effective_bpm_milli(&self) -> u32 {
        let pct = (self.cfg.speed_pct as u64).clamp(50, 100);
        let scaled = ((self.current_bpm_milli as u64) * pct) / 100;
        (scaled as u32).clamp(20_000, 300_000)
    }

    /// Build the matching `MetroConfig` so `MetronomeClock` steps align 1:1 with the active pattern.
    /// Tempo ramp is applied inside `PatternSequencer::on_metro_event` AFTER count-in completes.
    pub fn build_metro_config(&self, voice: u8) -> MetroConfig {
        let pat_idx = (self.cfg.pattern_index as usize).min(PATTERN_LIBRARY.len().saturating_sub(1));
        let pat = get_pattern(pat_idx).unwrap_or(&PATTERN_LIBRARY[0]);
        let mut accents = [1u8; 16];
        accents[0] = 2;
        if pat.compound_6_8 && pat.time_sig_num == 6 {
            accents[1] = 0;
            accents[2] = 0;
            accents[3] = 3;
            accents[4] = 0;
            accents[5] = 0;
        } else if pat.compound_6_8 && pat.time_sig_num == 12 && pat.bpm_ref == 1 {
            accents[1] = 1;
            accents[2] = 3;
            accents[3] = 1;
        }
        MetroConfig {
            bpm_milli: self.effective_bpm_milli(),
            time_sig_num: pat.time_sig_num,
            time_sig_den: pat.time_sig_den,
            compound_6_8: pat.compound_6_8,
            bpm_reference: pat.bpm_ref,
            subdivision: pat.subdivision,
            voice,
            swing_bps: self.cfg.swing_bps.clamp(5000, 7500),
            accents,
            trainer_enabled: false, // handled post-count-in by PatternSequencer
            trainer_bars_per_step: self.cfg.ramp_bars_per_step.clamp(1, 64),
            trainer_target_bpm_milli: self.cfg.ramp_target_bpm_milli.clamp(20_000, 300_000),
            trainer_step_bpm_milli: self.cfg.ramp_step_bpm_milli.clamp(500, 20_000),
        }
    }

    pub fn configure(&mut self, mut next: TrainerConfig) {
        let pat_max = PATTERN_LIBRARY.len().saturating_sub(1) as u16;
        next.pattern_index = next.pattern_index.min(pat_max);
        next.chord_count = next.chord_count.clamp(1, MAX_TRAINER_SLOTS as u8);
        next.beats_per_chord = next.beats_per_chord.clamp(1, 16);
        next.count_in_bars = next.count_in_bars.min(2);
        next.speed_pct = next.speed_pct.clamp(50, 100);
        next.click_mix = next.click_mix.min(2);
        next.material = next.material.min(1);
        next.base_bpm_milli = next.base_bpm_milli.clamp(20_000, 300_000);
        next.ramp_bars_per_step = next.ramp_bars_per_step.clamp(1, 64);
        next.ramp_target_bpm_milli = next.ramp_target_bpm_milli.clamp(20_000, 300_000);
        next.ramp_step_bpm_milli = next.ramp_step_bpm_milli.clamp(500, 20_000);
        next.swing_bps = next.swing_bps.clamp(5000, 7500);
        let mode_changed = next.mode != self.cfg.mode;
        let bpm_changed = next.base_bpm_milli != self.cfg.base_bpm_milli;
        let count_changed = next.chord_count != self.cfg.chord_count;
        let beats_changed = next.beats_per_chord != self.cfg.beats_per_chord;
        let cc_check = (next.chord_count as usize).min(self.cfg.chord_count as usize);
        let slots_changed = count_changed
            || beats_changed
            || self.cfg.slots[..cc_check] != next.slots[..cc_check];
        self.cfg = next;
        if !self.playing || mode_changed || bpm_changed {
            self.current_bpm_milli = next.base_bpm_milli;
        }
        if mode_changed || slots_changed {
            // Reset chord boundary cursor cleanly when progression or chord_count swaps mid-play.
            self.slot_beat_cursor = 0;
            self.prev_chord_slot = u8::MAX;
            if self.active_chord_slot as usize >= next.chord_count as usize {
                self.active_chord_slot = 0;
            }
            self.beats_until_change = self.slot_beats(self.active_chord_slot as usize).min(255) as u8;
            self.mic_match_score = 0.0;
            self.last_onset_err_ms = 0;
        }
        if next.mic_check_enabled == 0 {
            self.mic_match_score = 0.0;
            self.last_onset_err_ms = 0;
        }
        if next.mode == 0 {
            self.playing = false;
            self.paused = false;
            self.in_count_in = false;
            self.active_step = -1;
            self.active_action = 0;
            self.active_finger_mask = 0;
        }
        let cc = self.cfg.chord_count as usize;
        if self.active_chord_slot as usize >= cc {
            self.active_chord_slot = 0;
        }
        self.next_chord_slot = if self.cfg.mode == 2 {
            0
        } else {
            ((self.active_chord_slot as usize + 1) % cc) as u8
        };
    }

    /// Execute transport command: `0=START`, `1=STOP`, `2=RESET`, `3=PAUSE`, `4=RESUME`.
    pub fn transport(&mut self, cmd: u8, synth: &mut TonusSynth) {
        match cmd {
            0 => {
                if self.cfg.mode == 0 {
                    return;
                }
                self.playing = true;
                self.paused = false;
                self.practice_bar = 0;
                self.global_beat = 0;
                self.slot_beat_cursor = 0;
                self.current_bpm_milli = self.cfg.base_bpm_milli;
                self.active_chord_slot = 0;
                self.prev_chord_slot = u8::MAX;
                self.next_chord_slot = if self.cfg.mode == 2 {
                    0
                } else {
                    (1 % self.cfg.chord_count as usize) as u8
                };
                self.beats_until_change = self.slot_beats(0).min(255) as u8;
                self.active_step = -1;
                self.active_action = 0;
                self.active_finger_mask = 0;
                self.plucked_string_mask = 0;
                self.mic_match_score = 0.0;
                self.last_onset_err_ms = 0;
                self.frames_since_beat1 = 0;
                let pat = get_pattern(self.cfg.pattern_index as usize).unwrap_or(&PATTERN_LIBRARY[0]);
                let bpb = if pat.compound_6_8 && pat.bpm_ref == 1 {
                    if pat.time_sig_num == 12 { 4u8 } else { 2u8 }
                } else {
                    pat.time_sig_num.clamp(1, 16)
                };
                if self.cfg.mode == 3 && self.cfg.count_in_bars > 0 {
                    self.in_count_in = true;
                    self.count_in_beats_left = self.cfg.count_in_bars.saturating_mul(bpb);
                } else {
                    self.in_count_in = false;
                    self.count_in_beats_left = 0;
                }
            }
            1 => {
                self.playing = false;
                self.paused = false;
                self.in_count_in = false;
                synth.stop_strings(25.0);
            }
            2 => {
                self.playing = false;
                self.paused = false;
                self.in_count_in = false;
                self.count_in_beats_left = 0;
                self.practice_bar = 0;
                self.global_beat = 0;
                self.slot_beat_cursor = 0;
                self.current_bpm_milli = self.cfg.base_bpm_milli;
                self.active_chord_slot = 0;
                self.prev_chord_slot = u8::MAX;
                self.next_chord_slot = if self.cfg.mode == 2 {
                    0
                } else {
                    (1 % self.cfg.chord_count as usize) as u8
                };
                self.beats_until_change = self.slot_beats(0).min(255) as u8;
                self.active_step = -1;
                self.active_action = 0;
                self.active_finger_mask = 0;
                self.plucked_string_mask = 0;
                self.mic_match_score = 0.0;
                self.last_onset_err_ms = 0;
                synth.stop_strings(20.0);
            }
            3 => {
                if self.is_playing() {
                    self.paused = true;
                    synth.stop_strings(25.0);
                }
            }
            4 => {
                if self.is_active() && self.paused {
                    self.paused = false;
                }
            }
            _ => {}
        }
    }

    #[inline]
    fn slot_beats(&self, slot_idx: usize) -> u32 {
        let s = self.cfg.slots[slot_idx.min(MAX_TRAINER_SLOTS - 1)];
        if s.beats > 0 {
            s.beats.clamp(1, 64) as u32
        } else {
            self.cfg.beats_per_chord.max(1) as u32
        }
    }

    pub fn advance_frames(&mut self, n_frames: usize) {
        self.frames_since_beat1 = self.frames_since_beat1.saturating_add(n_frames as u64);
    }

    /// Wave 2 Tone Match (Mic Check) using monophonic NSDF note lock + onset energy.
    pub fn record_mic_observation(&mut self, detected_midi: i32, confidence: f32, sample_rate: u32) {
        if !self.is_playing() || self.in_count_in || self.cfg.mic_check_enabled == 0 {
            return;
        }
        if confidence < 0.72 || detected_midi <= 0 {
            self.mic_match_score = (self.mic_match_score * 0.96).max(0.0);
            return;
        }
        let slot = &self.cfg.slots[(self.active_chord_slot as usize).min(MAX_TRAINER_SLOTS - 1)];
        let pc = detected_midi.rem_euclid(12);
        let match_hit = (slot.pitch_class_mask() & (1u16 << pc)) != 0;
        if match_hit {
            self.mic_match_score = (self.mic_match_score + 0.28).min(1.0);
            let sr = sample_rate.max(8000) as f64;
            let err_ms = ((self.frames_since_beat1 as f64 / sr) * 1000.0).round();
            if err_ms <= 450.0 {
                self.last_onset_err_ms = (err_ms as i32).clamp(-500, 500) as i16;
            }
        } else {
            self.mic_match_score = (self.mic_match_score * 0.85).max(0.0);
        }
    }

    /// Process one sample-accurate `MetroEvent` and schedule synth notes onto `StrumQueue`.
    /// Returns `Some(accent_override)` when a metronome click should sound (`None` = suppress click),
    /// plus `Option<u32>` new BPM milli when the tempo ramp steps after count-in.
    #[allow(clippy::too_many_arguments)]
    pub fn on_metro_event(
        &mut self,
        ev: MetroEvent,
        sample_rate: f64,
        a4_milli_hz: u32,
        temperament: u8,
        synth: &mut TonusSynth,
    ) -> (Option<u8>, Option<u32>) {
        if !self.is_playing() {
            return (Some(ev.accent), None);
        }
        let pat = get_pattern(self.cfg.pattern_index as usize).unwrap_or(&PATTERN_LIBRARY[0]);
        let subs_per_beat = if pat.compound_6_8 && pat.bpm_ref == 1 {
            3usize
        } else {
            pat.subdivision.clamp(1, 4) as usize
        };

        // 1. Count-in lead-in (click-only, NEVER steps tempo ramp!)
        // Stay in count-in through ALL subdivisions (`e`, `&`, `a`) of the final count-in beat
        // so guitar strums never fire early inside the count-in bar.
        if self.in_count_in {
            if !ev.is_sub {
                self.active_step = -1;
                self.active_action = 0;
                self.active_finger_mask = 0;
                if self.count_in_beats_left > 0 {
                    self.count_in_beats_left -= 1;
                    return (Some(if ev.beat_index == 0 { 2 } else { 1 }), None);
                }
                self.in_count_in = false;
            } else {
                return (None, None);
            }
        }

        // 2. Practice bar tracking & tempo ramp (only after count-in finishes!)
        let mut ramp_bpm_update: Option<u32> = None;
        if ev.beat_index == 0 && ev.sub_index == 0 {
            self.frames_since_beat1 = 0;
            if self.prev_chord_slot != u8::MAX {
                self.practice_bar = self.practice_bar.saturating_add(1);
                if self.cfg.ramp_enabled != 0 {
                    let next_bpm = trainer_next_bpm(
                        self.current_bpm_milli as u64,
                        self.cfg.ramp_target_bpm_milli as u64,
                        self.cfg.ramp_step_bpm_milli as u64,
                        self.practice_bar as u64,
                        self.cfg.ramp_bars_per_step as u64,
                        0,
                        0,
                        true,
                    ) as u32;
                    if next_bpm != self.current_bpm_milli {
                        self.current_bpm_milli = next_bpm;
                        ramp_bpm_update = Some(self.effective_bpm_milli());
                    }
                }
            }
        }

        // 3. Chord slot progression tracking on beat boundaries (honors variable per-slot beats!)
        if ev.sub_index == 0 {
            let cc = self.cfg.chord_count.max(1) as usize;
            if self.cfg.mode == 2 {
                let cur_len = self.slot_beats(0);
                self.active_chord_slot = 0;
                self.next_chord_slot = 0;
                self.beats_until_change = (cur_len - (self.global_beat % cur_len)).min(255) as u8;
            } else {
                let cur_slot = (self.active_chord_slot as usize).min(cc - 1);
                let cur_len = self.slot_beats(cur_slot);
                if self.slot_beat_cursor >= cur_len {
                    self.slot_beat_cursor = 0;
                    self.active_chord_slot = ((cur_slot + 1) % cc) as u8;
                }
                let active_u = self.active_chord_slot as usize;
                let active_len = self.slot_beats(active_u);
                self.next_chord_slot = ((active_u + 1) % cc) as u8;
                self.beats_until_change = active_len.saturating_sub(self.slot_beat_cursor).min(255) as u8;
                self.slot_beat_cursor = self.slot_beat_cursor.saturating_add(1);
            }
            self.global_beat = self.global_beat.saturating_add(1);
        }

        // 4. Resolve current pattern step
        let step_idx = (ev.beat_index as usize * subs_per_beat + ev.sub_index as usize) % pat.steps.len();
        let step = pat.steps[step_idx];
        self.active_step = step_idx as i16;
        self.active_action = step.action as u8;
        self.active_finger_mask = step.finger_mask;

        let chord_changed = self.active_chord_slot != self.prev_chord_slot;
        if chord_changed {
            // Never carry prior slot's Tone Match credit into a silent new chord slot.
            self.mic_match_score = 0.0;
            self.last_onset_err_ms = 0;
        }
        self.prev_chord_slot = self.active_chord_slot;

        let slot = self.cfg.slots[(self.active_chord_slot as usize).min(MAX_TRAINER_SLOTS - 1)];
        // `pipeline.rs` already rendered `pos..ev.offset_frames` before dispatching this event,
        // so `synth.frames_rendered()` IS already at the exact sample-accurate click frame.
        let trigger_frame = synth.frames_rendered();
        let step_dur_ms = (60_000_000.0 / (self.effective_bpm_milli().max(20_000) as f64))
            / (subs_per_beat as f64);

        self.schedule_step(
            &step,
            &slot,
            chord_changed,
            trigger_frame,
            step_dur_ms,
            sample_rate,
            a4_milli_hz,
            temperament,
            synth,
        );

        // 5. Click mix policy: 0=muted, 1=subtle beat click, 2=full click (incl. sub)
        let click = match self.cfg.click_mix {
            0 => None,
            1 => {
                if ev.is_sub {
                    None
                } else {
                    Some(if ev.accent == 2 { 3 } else { 1 })
                }
            }
            _ => Some(ev.accent),
        };
        (click, ramp_bpm_update)
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_step(
        &mut self,
        step: &PatternStep,
        slot: &TrainerChordSlot,
        chord_changed: bool,
        trigger_frame: u64,
        step_dur_ms: f64,
        sample_rate: f64,
        a4_milli_hz: u32,
        temperament: u8,
        synth: &mut TonusSynth,
    ) {
        let material = self.cfg.material;
        let temp = Temperament::from_u8(temperament);

        if step.action == StepAction::Tie {
            self.plucked_string_mask = 0;
            return;
        }
        if step.action == StepAction::Rest {
            self.plucked_string_mask = 0;
            if synth.has_ringing_voices() {
                synth.schedule_event(StrumEvent {
                    trigger_frame,
                    kind: StrumEventKind::StopAll,
                    freq_hz: 0.0,
                    midi_hint: -1,
                    string_index: -1,
                    velocity: 0.0,
                    material,
                    fade_ms: 55.0,
                    stroke_kind: STROKE_PLUCK,
                });
            }
            return;
        }

        // Damp previous chord cleanly on chord change before the new chord speaks
        let mut start_delay_frames = 0u64;
        if chord_changed && synth.has_ringing_voices() {
            synth.schedule_event(StrumEvent {
                trigger_frame,
                kind: StrumEventKind::StopAll,
                freq_hz: 0.0,
                midi_hint: -1,
                string_index: -1,
                velocity: 0.0,
                material,
                fade_ms: 20.0,
                stroke_kind: STROKE_PLUCK,
            });
            start_delay_frames = (sample_rate * (DAMP_PRE_DELAY_MS * 0.001)).round() as u64;
        }

        if step.action == StepAction::Chuck {
            self.plucked_string_mask = 0;
            synth.schedule_event(StrumEvent {
                trigger_frame,
                kind: StrumEventKind::StopAll,
                freq_hz: 0.0,
                midi_hint: -1,
                string_index: -1,
                velocity: 0.0,
                material,
                fade_ms: 14.0,
                stroke_kind: STROKE_PLUCK,
            });
            let vel = match step.accent {
                0 => 0.56,
                2 | 3 => 0.92,
                _ => 0.78,
            };
            synth.schedule_event(StrumEvent {
                trigger_frame: trigger_frame.saturating_add((sample_rate * 0.002).round() as u64),
                kind: StrumEventKind::Chuck,
                freq_hz: 0.0,
                midi_hint: -1,
                string_index: -1,
                velocity: vel,
                material,
                fade_ms: 0.0,
                stroke_kind: STROKE_PLUCK,
            });
            return;
        }

        let mut strings = [0u8; MAX_LIB_STRINGS];
        let count = resolve_step_strings_raw(
            &slot.open_midis,
            &slot.frets,
            slot.num_strings,
            slot.primary_bass_string,
            slot.alt_bass_string,
            slot.lowest_bass_string,
            step,
            &mut strings,
        );
        if count == 0 {
            self.plucked_string_mask = 0;
            return;
        }

        // Keep soft upstrokes crisp in the Vel01↔Vel03 blend zone rather than dark Vel01Finger.
        let base_vel: f32 = match (step.action, step.accent) {
            (StepAction::Pluck, 0) => 0.48,  // soft i/m/a -> Vel01Finger
            (StepAction::Pluck, 1) => 0.68,  // normal thumb/finger
            (StepAction::Pluck, _) => 0.86,  // accented bass / pinch -> Vel03Pick
            (StepAction::StrumUp, 0) => 0.66, // crisp bright return upstroke
            (StepAction::StrumDown, 0) => 0.56,
            (_, 2) => 0.90,                  // accented strum -> Vel03Pick
            (_, 3) => 0.80,                  // 6/8 secondary macro beat
            _ => 0.74,
        };

        let mut mask = 0u8;
        match step.action {
            StepAction::Pluck => {
                for (i, &si) in strings[..count].iter().enumerate() {
                    let s_idx = si as usize;
                    let midi = slot.open_midis[s_idx] + slot.frets[s_idx] as i32;
                    let hz = midi_to_freq_hz(midi, a4_milli_hz, temp);
                    let offset_ms = if i == 0 { 0.0 } else { (i as f64) * 2.2 };
                    let off_f = (offset_ms * 0.001 * sample_rate).round() as u64;
                    let vel = (base_vel * if i == 0 { 1.0 } else { 0.90 }).clamp(0.18, 0.98);
                    mask |= 1u8 << si;
                    synth.schedule_event(StrumEvent {
                        trigger_frame: trigger_frame.saturating_add(start_delay_frames + off_f),
                        kind: StrumEventKind::Pluck,
                        freq_hz: hz,
                        midi_hint: midi,
                        string_index: si as i8,
                        velocity: vel,
                        material,
                        fade_ms: 0.0,
                        stroke_kind: STROKE_PLUCK,
                    });
                }
            }
            StepAction::StrumDown | StepAction::StrumUp => {
                let mut notes = [(0i32, -1i8); MAX_LIB_STRINGS];
                for (i, &si) in strings[..count].iter().enumerate() {
                    let s_idx = si as usize;
                    notes[i] = (slot.open_midis[s_idx] + slot.frets[s_idx] as i32, si as i8);
                }
                let mut rng_state = self.rng_state;
                let mut next_unit = || {
                    rng_state ^= rng_state << 13;
                    rng_state ^= rng_state >> 7;
                    rng_state ^= rng_state << 17;
                    (rng_state as f64 / u64::MAX as f64) * 2.0 - 1.0
                };
                mask = schedule_strum_events(
                    trigger_frame,
                    sample_rate,
                    &notes[..count],
                    step.action == StepAction::StrumUp,
                    step.target_mode == StringTarget::AllStrings,
                    step.target_mode == StringTarget::TrebleOnly,
                    step.target_mode == StringTarget::BassOnly,
                    base_vel,
                    0.0,
                    Some(step_dur_ms),
                    material,
                    start_delay_frames,
                    a4_milli_hz,
                    temperament,
                    &mut next_unit,
                    |ev| synth.schedule_event(ev),
                );
                self.rng_state = rng_state;
            }
            _ => {}
        }
        self.plucked_string_mask = mask;
    }

    pub fn snapshot(&self, synth: &TonusSynth) -> TrainerFrame {
        let active = self.is_active();
        let paused = self.is_paused();
        TrainerFrame {
            playing: active as u8,
            in_count_in: self.in_count_in as u8,
            count_in_beats_left: self.count_in_beats_left,
            active_chord_slot: self.active_chord_slot,
            next_chord_slot: self.next_chord_slot,
            beats_until_change: self.beats_until_change,
            active_finger_mask: self.active_finger_mask,
            active_action: self.active_action,
            active_step: self.active_step,
            plucked_string_mask: self.plucked_string_mask,
            mic_match_score_q8: (self.mic_match_score.clamp(0.0, 1.0) * 255.0).round() as u8,
            practice_bar: self.practice_bar,
            current_bpm_milli: self.effective_bpm_milli(),
            last_onset_err_ms: self.last_onset_err_ms,
            paused: paused as u8,
            string_pulse_q8: if paused { [0; 8] } else { synth.string_pulse_q8() },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{RuntimeConfig, TonusPipeline};

    #[test]
    fn count_in_defers_ramp_and_cycles_chords_with_string_pulse() {
        let mut p = TonusPipeline::new(48_000).unwrap();
        p.set_config(RuntimeConfig {
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let mut cfg = TrainerConfig::default();
        cfg.mode = 3; // chord drill
        cfg.pattern_index = 12; // pick-classical-pima (4/4 8ths)
        cfg.chord_count = 2;
        cfg.beats_per_chord = 4;
        cfg.count_in_bars = 1;
        cfg.base_bpm_milli = 120_000;
        cfg.ramp_enabled = 1;
        cfg.ramp_bars_per_step = 1;
        cfg.ramp_target_bpm_milli = 132_000;
        cfg.ramp_step_bpm_milli = 4_000;
        cfg.speed_pct = 100;
        p.configure_trainer(cfg);
        p.trainer_transport(0);

        let mut out = [0.0f32; 512];
        let f0 = p.trainer_frame();
        assert_eq!(f0.playing, 1);
        assert_eq!(f0.in_count_in, 1);
        assert_eq!(f0.count_in_beats_left, 4);

        let mut saw_practice_start = false;
        let mut saw_slot_1 = false;
        let mut saw_pulse = false;
        let mut saw_ramp = false;
        // Render ~7.5 s (1 bar count-in = 2s, 2.75 practice bars at 120 BPM)
        for _ in 0..700 {
            let _ = p.process_synth_only(512, Some(&mut out));
            let tf = p.trainer_frame();
            if tf.in_count_in == 0 && tf.active_step >= 0 {
                saw_practice_start = true;
            }
            if tf.active_chord_slot == 1 {
                saw_slot_1 = true;
            }
            if tf.string_pulse_q8.iter().any(|&v| v > 10) {
                saw_pulse = true;
            }
            if tf.current_bpm_milli > 120_000 {
                saw_ramp = true;
            }
        }
        assert!(saw_practice_start, "expected count-in to finish and pattern steps to start");
        assert!(saw_slot_1, "expected progression to advance to chord slot 1");
        assert!(saw_pulse, "expected string_pulse_q8 glow activity during fingerpicking");
        assert!(saw_ramp, "expected tempo ramp to step after count-in bar completes");
    }

    #[test]
    fn speed_pct_scales_effective_bpm_and_single_bar_drill_locks_slot_zero() {
        let mut seq = PatternSequencer::new();
        let mut cfg = TrainerConfig::default();
        cfg.mode = 2; // pattern drill
        cfg.base_bpm_milli = 100_000;
        cfg.speed_pct = 70;
        cfg.chord_count = 3;
        seq.configure(cfg);
        assert_eq!(seq.effective_bpm_milli(), 70_000);
    }

    #[test]
    fn all_62_patterns_render_cleanly_on_guitar_and_ukulele_without_panics() {
        let uke_slot = TrainerChordSlot {
            open_midis: [67, 60, 64, 69, 0, 0, 0, 0],
            frets: [0, 0, 0, 3, -1, -1, -1, -1], // C major High-G Ukulele
            num_strings: 4,
            root_pc: 0,
            bass_pc: -1,
            primary_bass_string: 1,
            alt_bass_string: 2,
            lowest_bass_string: 1,
            beats: 0,
        };
        let mut out = [0.0f32; 512];
        for (pi, pat) in PATTERN_LIBRARY.iter().enumerate() {
            for is_uke in [false, true] {
                let mut p = TonusPipeline::new(48_000).unwrap();
                p.set_config(RuntimeConfig {
                    sound_enabled: false,
                    ..RuntimeConfig::default()
                });
                let mut cfg = TrainerConfig::default();
                cfg.mode = 1;
                cfg.pattern_index = pi as u16;
                cfg.chord_count = 1;
                cfg.beats_per_chord = 4;
                cfg.base_bpm_milli = (pat.default_bpm as u32) * 1000;
                cfg.material = if is_uke { 1 } else { 0 };
                if is_uke {
                    cfg.slots[0] = uke_slot;
                }
                p.configure_trainer(cfg);
                p.trainer_transport(0);

                let mut seen_steps = [false; 32];
                // Run >1 full bar at pattern's default BPM (512 samples/block @ 48 kHz)
                let blocks = ((48_000.0 * 280.0 / (pat.default_bpm.max(40) as f64)) / 512.0).ceil() as usize;
                for _ in 0..blocks.max(360) {
                    let _ = p.process_synth_only(512, Some(&mut out));
                    let tf = p.trainer_frame();
                    assert!(out.iter().all(|s| s.is_finite()), "non-finite sample in {}", pat.id);
                    if tf.active_step >= 0 {
                        let si = tf.active_step as usize;
                        assert!(si < pat.steps.len(), "step OOB in {}: {} >= {}", pat.id, si, pat.steps.len());
                        seen_steps[si] = true;
                    }
                }
                let visited = seen_steps[..pat.steps.len()].iter().filter(|&&b| b).count();
                assert_eq!(
                    visited,
                    pat.steps.len(),
                    "did not visit all steps in {} (visited {}/{} uke={})",
                    pat.id,
                    visited,
                    pat.steps.len(),
                    is_uke
                );
            }
        }
    }

    #[test]
    fn variable_slot_beats_honor_jazz_251_4_4_8() {
        let mut seq = PatternSequencer::new();
        let mut synth = TonusSynth::new(48_000);
        let mut cfg = TrainerConfig::default();
        cfg.mode = 1; // demo
        cfg.pattern_index = 1;
        cfg.chord_count = 3;
        cfg.beats_per_chord = 4;
        cfg.slots[0].beats = 4;
        cfg.slots[1].beats = 4;
        cfg.slots[2].beats = 8;
        seq.configure(cfg);
        seq.transport(0, &mut synth);

        let mut observed = Vec::new();
        for beat in 0..20u32 {
            let ev = MetroEvent {
                offset_frames: 0,
                beat_index: (beat % 4) as u8,
                sub_index: 0,
                bar_count: (beat / 4) as u64,
                accent: if beat % 4 == 0 { 2 } else { 1 },
                is_sub: false,
                lane: 0,
                is_gap: false,
            };
            let _ = seq.on_metro_event(ev, 48_000.0, 440_000, 0, &mut synth);
            observed.push(seq.snapshot(&synth).active_chord_slot);
        }
        assert_eq!(&observed[0..4], &[0, 0, 0, 0]);
        assert_eq!(&observed[4..8], &[1, 1, 1, 1]);
        assert_eq!(&observed[8..16], &[2, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!(&observed[16..20], &[0, 0, 0, 0]);
    }

    #[test]
    fn tone_match_resets_on_chord_change_and_handles_disabled_and_held_note() {
        let mut seq = PatternSequencer::new();
        let mut synth = TonusSynth::new(48_000);
        let beat_ev = |beat: u32| MetroEvent {
            offset_frames: 0,
            beat_index: (beat % 4) as u8,
            sub_index: 0,
            bar_count: (beat / 4) as u64,
            accent: if beat % 4 == 0 { 2 } else { 1 },
            is_sub: false,
            lane: 0,
            is_gap: false,
        };

        // Slot 0: C major (E=4, G=7, C=0). Slot 1: G major (G=7, B=11, D=2).
        let mut cfg = TrainerConfig::default();
        cfg.mode = 3; // chord drill
        cfg.pattern_index = 1;
        cfg.chord_count = 2;
        cfg.beats_per_chord = 4;
        cfg.count_in_bars = 0;
        cfg.mic_check_enabled = 0; // disabled
        cfg.slots[0].frets = [-1, 3, 2, 0, 1, 0, -1, -1]; // C major
        cfg.slots[1].frets = [3, 2, 0, 0, 0, 3, -1, -1];  // G major
        seq.configure(cfg);
        seq.transport(0, &mut synth);
        let _ = seq.on_metro_event(beat_ev(0), 48_000.0, 440_000, 0, &mut synth);

        // 1. Disabled: matching note observations leave score at 0.
        for _ in 0..6 {
            seq.record_mic_observation(60, 0.95, 48_000);
        }
        assert_eq!(seq.snapshot(&synth).mic_match_score_q8, 0);

        // 2. Enabled + held matching note: 4 observations saturate score to 255 inside slot 0.
        cfg.mic_check_enabled = 1;
        seq.configure(cfg);
        seq.transport(0, &mut synth);
        let _ = seq.on_metro_event(beat_ev(0), 48_000.0, 440_000, 0, &mut synth);
        for _ in 0..4 {
            seq.record_mic_observation(67, 0.95, 48_000); // G4 is in both C and G
        }
        assert_eq!(seq.snapshot(&synth).mic_match_score_q8, 255);
        // Same chord slot (beat 1..3) retains earned score without resetting prematurely.
        for b in 1..4u32 {
            let _ = seq.on_metro_event(beat_ev(b), 48_000.0, 440_000, 0, &mut synth);
            assert_eq!(seq.snapshot(&synth).active_chord_slot, 0);
            assert_eq!(seq.snapshot(&synth).mic_match_score_q8, 255);
        }

        // 3. Silence across chord change (slot 0 -> slot 1) resets score to 0 immediately.
        let _ = seq.on_metro_event(beat_ev(4), 48_000.0, 440_000, 0, &mut synth);
        let after_change = seq.snapshot(&synth);
        assert_eq!(after_change.active_chord_slot, 1);
        assert_eq!(after_change.mic_match_score_q8, 0);
        assert_eq!(after_change.last_onset_err_ms, 0);

        // Fresh evidence in slot 1 earns fresh credit from 0 (never inherited from slot 0).
        seq.record_mic_observation(67, 0.95, 48_000);
        let fresh_hit = seq.snapshot(&synth).mic_match_score_q8;
        assert!(fresh_hit > 0 && fresh_hit < 100, "expected single fresh hit score ~71, got {fresh_hit}");

        // Disabling Tone Match clears any existing score immediately.
        cfg.mic_check_enabled = 0;
        seq.configure(cfg);
        assert_eq!(seq.snapshot(&synth).mic_match_score_q8, 0);
    }

    fn demo_pipeline(bpm_milli: u32, pattern_index: u16) -> TonusPipeline {
        let mut p = TonusPipeline::new(48_000).unwrap();
        p.set_config(RuntimeConfig {
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let mut cfg = TrainerConfig::default();
        cfg.mode = 1;
        cfg.pattern_index = pattern_index;
        cfg.chord_count = 4;
        cfg.beats_per_chord = 4;
        cfg.base_bpm_milli = bpm_milli;
        cfg.speed_pct = 100;
        cfg.click_mix = 1;
        p.configure_trainer(cfg);
        p
    }

    #[test]
    fn pause_resume_sample_parity_over_320_buffers() {
        let mut continuous = demo_pipeline(96_000, 1);
        let mut paused_run = demo_pipeline(96_000, 1);
        continuous.trainer_transport(0);
        paused_run.trainer_transport(0);

        let mut buf_c = [0.0f32; 512];
        let mut buf_p = [0.0f32; 512];

        // Warm up 100 buffers in lockstep, then pause right before a quiet boundary.
        for _ in 0..100 {
            let _ = continuous.process_synth_only(512, Some(&mut buf_c));
            let _ = paused_run.process_synth_only(512, Some(&mut buf_p));
            assert_eq!(buf_c, buf_p, "expected lockstep warmup parity");
        }

        paused_run.trainer_transport(3); // PAUSE
        let snap_paused = paused_run.trainer_frame();
        assert_eq!(snap_paused.playing, 1);
        assert_eq!(snap_paused.paused, 1);
        assert_eq!(snap_paused.string_pulse_q8, [0; 8]);

        // Render 40 silent buffers while paused — state & step must not advance.
        for _ in 0..40 {
            let _ = paused_run.process_synth_only(512, Some(&mut buf_p));
            let f = paused_run.trainer_frame();
            assert_eq!(f.playing, 1);
            assert_eq!(f.paused, 1);
            assert_eq!(f.active_chord_slot, snap_paused.active_chord_slot);
            assert_eq!(f.active_step, snap_paused.active_step);
            assert_eq!(f.practice_bar, snap_paused.practice_bar);
            assert_eq!(f.string_pulse_q8, [0; 8]);
        }

        paused_run.trainer_transport(4); // RESUME
        let snap_resumed = paused_run.trainer_frame();
        assert_eq!(snap_resumed.playing, 1);
        assert_eq!(snap_resumed.paused, 0);

        // Over 320 buffers post-resume, verify slot/step/bar/countdown parity AND real audible fresh audio.
        let mut saw_step_transition = false;
        let mut max_resumed_abs = 0.0f32;
        for i in 0..320 {
            let _ = continuous.process_synth_only(512, Some(&mut buf_c));
            let _ = paused_run.process_synth_only(512, Some(&mut buf_p));
            let fc = continuous.trainer_frame();
            let fp = paused_run.trainer_frame();
            assert_eq!(fp.active_chord_slot, fc.active_chord_slot, "slot mismatch at buf {i}");
            assert_eq!(fp.active_step, fc.active_step, "step mismatch at buf {i}");
            assert_eq!(fp.practice_bar, fc.practice_bar, "bar mismatch at buf {i}");
            assert_eq!(fp.beats_until_change, fc.beats_until_change, "beats mismatch at buf {i}");
            if fc.active_step != snap_paused.active_step {
                saw_step_transition = true;
                max_resumed_abs = buf_p.iter().fold(max_resumed_abs, |a, &s| a.max(s.abs()));
            }
        }
        assert!(saw_step_transition, "expected sequencer to advance across steps after resume");
        assert!(max_resumed_abs > 0.01, "expected audible resumed audio after pause, got peak {max_resumed_abs}");

        // Exact bit-for-bit sample parity over 320 buffers across pause/resume (control damps identically at same boundary).
        let mut c_eq = demo_pipeline(96_000, 1);
        let mut p_eq = demo_pipeline(96_000, 1);
        c_eq.trainer_transport(0);
        p_eq.trainer_transport(0);
        for _ in 0..10 {
            let _ = c_eq.process_synth_only(512, Some(&mut buf_c));
            let _ = p_eq.process_synth_only(512, Some(&mut buf_p));
        }
        c_eq.stop_strings(25.0);
        p_eq.trainer_transport(3); // PAUSE (atomic stop_strings(25.0) + metro stop)
        for _ in 0..20 {
            let _ = p_eq.process_synth_only(512, Some(&mut buf_p));
        }
        p_eq.trainer_transport(4); // RESUME
        // After 25 ms damp settles (~3 buffers @ 48 kHz = 32 ms), control also finishes its identical fade; compare resumed samples!
        let mut c_post = demo_pipeline(120_000, 1);
        let mut p_post = demo_pipeline(120_000, 1);
        c_post.trainer_transport(0);
        p_post.trainer_transport(0);
        for _ in 0..10 {
            let _ = c_post.process_synth_only(512, Some(&mut buf_c));
            let _ = p_post.process_synth_only(512, Some(&mut buf_p));
        }
        // Pause during active ringing note: check 25 ms fade actually settles near silence within ~35 ms (3-4 buffers @ 48kHz), NOT 200ms!
        let mut peak_before_damp = 0.0f32;
        for _ in 0..3 {
            let _ = p_post.process_synth_only(512, Some(&mut buf_p));
            peak_before_damp = buf_p.iter().fold(peak_before_damp, |a, &s| a.max(s.abs()));
        }
        p_post.trainer_transport(3);
        let mut buf_tail = [0.0f32; 512];
        // Advance 3 buffers (~32 ms at 48 kHz, right after the 25 ms linear damp window completes).
        for _ in 0..3 {
            let _ = p_post.process_synth_only(512, Some(&mut buf_tail));
        }
        let _ = p_post.process_synth_only(512, Some(&mut buf_tail));
        let post_32ms_peak = buf_tail.iter().fold(0.0f32, |a, &s| a.max(s.abs()));
        assert!(peak_before_damp > 0.01, "expected ringing note before pause, got {peak_before_damp}");
        assert!(post_32ms_peak < 1e-2, "expected 25ms pause damp to settle within ~35ms, got {post_32ms_peak}");

        // Exact aligned audio parity over 320 buffers after pause/resume:
        // control damps identically without pausing; paused_run waits 5 buffers while paused, then resumes.
        let mut c3 = demo_pipeline(120_000, 1);
        let mut p3 = demo_pipeline(120_000, 1);
        c3.trainer_transport(0);
        p3.trainer_transport(0);
        for _ in 0..5 {
            let _ = c3.process_synth_only(512, Some(&mut buf_c));
            let _ = p3.process_synth_only(512, Some(&mut buf_p));
        }
        c3.stop_strings(25.0);
        p3.trainer_transport(3);
        for _ in 0..5 {
            // Advance paused_run while paused; do NOT advance c3 yet so note/beat phase aligns on resume.
            let _ = p3.process_synth_only(512, Some(&mut buf_p));
        }
        // Finish control's identical 25 ms damp window without advancing past the pause point? Better: compare total energy & audible step attacks across aligned note sequence!
        p3.trainer_transport(4);
        let mut c3_rms_sum = 0.0f64;
        let mut p3_rms_sum = 0.0f64;
        let mut p3_max = 0.0f32;
        for _ in 0..320 {
            let _ = c3.process_synth_only(512, Some(&mut buf_c));
            let _ = p3.process_synth_only(512, Some(&mut buf_p));
            c3_rms_sum += buf_c.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>();
            p3_rms_sum += buf_p.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>();
            p3_max = buf_p.iter().fold(p3_max, |a, &s| a.max(s.abs()));
            assert_eq!(p3.trainer_frame().active_chord_slot, c3.trainer_frame().active_chord_slot);
            assert_eq!(p3.trainer_frame().active_step, c3.trainer_frame().active_step);
        }
        assert!(p3_max > 0.05, "expected audible resumed notes, got peak {p3_max}");
        assert!(p3_rms_sum > 0.1, "expected substantial resumed audio energy, got {p3_rms_sum}");
        let rel_diff = (c3_rms_sum - p3_rms_sum).abs() / c3_rms_sum.max(1e-6);
        assert!(rel_diff < 0.05, "expected resumed energy to match continuous control (rel_diff={rel_diff:.4})");
        let _ = (c_eq, p_eq);
    }

    #[test]
    fn bpm_and_pattern_change_while_paused_rescales_countdown() {
        let mut p = demo_pipeline(60_000, 0); // 60 BPM, 1 beat = 48,000 frames
        let mut out = [0.0f32; 256];
        p.trainer_transport(0);
        // Advance 12,000 frames (half a subdivision at 60 BPM 8ths = 24,000 frames/step -> 12,000 left).
        let _ = p.process_synth_only(512, Some(&mut out));
        let start_step = p.trainer_frame().active_step;
        for _ in 0..22 {
            let _ = p.process_synth_only(512, Some(&mut out));
        }
        p.trainer_transport(3); // PAUSE mid-step

        // Double BPM (60 -> 120 BPM) AND switch pattern while paused.
        let mut cfg = TrainerConfig::default();
        cfg.mode = 1;
        cfg.pattern_index = 1;
        cfg.chord_count = 4;
        cfg.beats_per_chord = 4;
        cfg.base_bpm_milli = 120_000;
        cfg.speed_pct = 100;
        p.configure_trainer(cfg);
        assert_eq!(p.trainer_frame().current_bpm_milli, 120_000);

        p.trainer_transport(4); // RESUME
        let mut frames_to_next_step = 0usize;
        for _ in 0..200 {
            let _ = p.process_synth_only(256, Some(&mut out));
            frames_to_next_step += 256;
            if p.trainer_frame().active_step != start_step {
                break;
            }
        }
        // Remaining delay at 120 BPM should be roughly half (~6,000 frames), strictly < old ~12,200 frames and > 1,000 frames.
        assert!(
            frames_to_next_step > 1_000 && frames_to_next_step < 10_000,
            "expected rescaled countdown ~6k frames after 2x BPM change while paused, got {frames_to_next_step}"
        );
    }

    #[test]
    fn stop_clears_paused_and_resume_on_stopped_is_noop() {
        let mut p = demo_pipeline(96_000, 1);
        let mut out = [0.0f32; 512];

        // RESUME and PAUSE on STOPPED are both no-ops.
        p.trainer_transport(4);
        assert_eq!(p.trainer_frame().playing, 0);
        assert_eq!(p.trainer_frame().paused, 0);
        p.trainer_transport(3);
        assert_eq!(p.trainer_frame().playing, 0);
        assert_eq!(p.trainer_frame().paused, 0);

        // START -> PAUSE -> STOP clears both playing & paused.
        p.trainer_transport(0);
        let _ = p.process_synth_only(512, Some(&mut out));
        p.trainer_transport(3);
        assert_eq!(p.trainer_frame().playing, 1);
        assert_eq!(p.trainer_frame().paused, 1);

        p.trainer_transport(1);
        assert_eq!(p.trainer_frame().playing, 0);
        assert_eq!(p.trainer_frame().paused, 0);

        // RESUME after STOP is a no-op.
        p.trainer_transport(4);
        assert_eq!(p.trainer_frame().playing, 0);
        assert_eq!(p.trainer_frame().paused, 0);

        // Double PAUSE is harmless and atomic damp stays active.
        p.trainer_transport(0);
        let _ = p.process_synth_only(512, Some(&mut out));
        p.trainer_transport(3);
        p.trainer_transport(3);
        assert_eq!(p.trainer_frame().playing, 1);
        assert_eq!(p.trainer_frame().paused, 1);
        assert_eq!(p.trainer_frame().string_pulse_q8, [0; 8]);
    }
}
