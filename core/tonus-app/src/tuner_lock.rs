//! Seam 2: Tuner pitch lock, completion state, trail ring, target freq, and noise gate migration.

use crate::tuning_catalog::next_unison_partner_index;
use crate::types::{
    FrameSnapshot, KernelEffect, MenuBarPitchSummary, PitchTrailSample, TuningPresetDef,
    TuningStringDef, MAX_TRAIL_SAMPLES, NOISE_GATE_DEFAULT_RMS, NOISE_GATE_LEGACY_DEFAULT_RMS,
    NOISE_GATE_SCHEMA_MAX_RMS, NOISE_GATE_SCHEMA_MIN_RMS, SIGNAL_IDLE, SIGNAL_PITCH,
    SIGNAL_SILENT, SIGNAL_WRONG_STRING, TRAIL_WINDOW_S,
};
use std::collections::BTreeSet;
use tonus_theory::pitch::{midi_to_freq_hz, Temperament};
use tonus_theory::spelling::spell_note;

pub fn migrate_noise_gate_rms(raw: f64) -> f64 {
    if (raw - NOISE_GATE_LEGACY_DEFAULT_RMS).abs() < 1e-6 {
        NOISE_GATE_DEFAULT_RMS
    } else {
        raw.clamp(NOISE_GATE_SCHEMA_MIN_RMS, NOISE_GATE_SCHEMA_MAX_RMS)
    }
}

pub fn temperament_from_str(s: &str) -> Temperament {
    match s {
        "just" => Temperament::Just,
        "pythagorean" => Temperament::Pythagorean,
        "meantone" => Temperament::Meantone,
        "sweetened" => Temperament::Sweetened,
        _ => Temperament::Equal,
    }
}

pub fn accidental_pref_code(s: &str) -> u8 {
    match s {
        "sharps" => 1,
        "flats" => 2,
        _ => 0,
    }
}

pub fn target_frequency_hz(midi: i32, a4_hz: f64, temperament: &str) -> f64 {
    let clamped_a4 = a4_hz.clamp(415.0, 466.0);
    midi_to_freq_hz(
        midi,
        (clamped_a4 * 1000.0).round() as u32,
        temperament_from_str(temperament),
    )
}

#[derive(Clone, Debug)]
pub struct TunerLockState {
    pub selected_string_index: usize,
    pub auto_mode: bool,
    pub tuned_strings: BTreeSet<String>,
    pub all_tuned_chime_played: bool,
    pub last_locked_string_id: Option<String>,
    pub last_locked_midi: Option<i32>,
    pub a4_hz: f64,
    pub temperament: String,
    pub accidental_pref: String,
    pub tolerance_cents: f64,
    pub noise_gate_rms: f64,
    pub sound_enabled: bool,
    pub chime_blank_ms: u32,
    pub haptics_enabled: bool,
    pub frame: FrameSnapshot,
    pub trail: Vec<PitchTrailSample>,
    pub trail_seq: u64,
    pub prev_in_tune: bool,
    pub lock_burst_key: u64,
    pub peg_pulse_string_id: Option<String>,
    pub peg_pulse_key: u64,
    pub active_unison_target_index: Option<usize>,
    pub prev_live_pitch: bool,
    pub prev_raw_matched_idx: i32,
}

impl Default for TunerLockState {
    fn default() -> Self {
        Self {
            selected_string_index: 0,
            auto_mode: true,
            tuned_strings: BTreeSet::new(),
            all_tuned_chime_played: false,
            last_locked_string_id: None,
            last_locked_midi: None,
            a4_hz: 440.0,
            temperament: "equal".to_string(),
            accidental_pref: "auto".to_string(),
            tolerance_cents: 4.0,
            noise_gate_rms: NOISE_GATE_DEFAULT_RMS,
            sound_enabled: true,
            chime_blank_ms: 900,
            haptics_enabled: true,
            frame: FrameSnapshot::default(),
            trail: Vec::new(),
            trail_seq: 0,
            prev_in_tune: false,
            lock_burst_key: 0,
            peg_pulse_string_id: None,
            peg_pulse_key: 0,
            active_unison_target_index: None,
            prev_live_pitch: false,
            prev_raw_matched_idx: -1,
        }
    }
}

impl TunerLockState {
    pub fn clear_pitch_state(&mut self) {
        self.frame = FrameSnapshot::default();
        self.last_locked_string_id = None;
        self.last_locked_midi = None;
        self.trail.clear();
        self.prev_in_tune = false;
        self.active_unison_target_index = None;
        self.prev_live_pitch = false;
        self.prev_raw_matched_idx = -1;
    }

    pub fn clear_completion(&mut self) {
        self.tuned_strings.clear();
        self.all_tuned_chime_played = false;
        self.active_unison_target_index = None;
    }

    pub fn is_all_tuned(&self, preset: Option<&TuningPresetDef>) -> bool {
        let Some(p) = preset else {
            return false;
        };
        !p.strings.is_empty() && p.strings.iter().all(|s| self.tuned_strings.contains(&s.id))
    }

    pub fn has_live_pitch_signal(&self, mic_active: bool, is_self_testing: bool, fixture_locked: bool) -> bool {
        (mic_active || is_self_testing || fixture_locked)
            && !self.frame.mic_blank_active
            && self.frame.signal_state == SIGNAL_PITCH
            && self.frame.frequency_hz > 0.0
    }

    pub fn set_frame(&mut self, next: FrameSnapshot, preset: Option<&TuningPresetDef>, tuner_capo_fret: u8) {
        let prev_blank = self.frame.mic_blank_active;
        let prev_sig = self.frame.signal_state;
        let prev_freq = self.frame.frequency_hz;
        let prev_matched = self.frame.matched_string_index;
        let prev_midi = self.frame.detected_midi;
        self.frame = next;

        if self.frame.mic_blank_active {
            if !prev_blank && prev_sig == SIGNAL_PITCH && prev_freq > 0.0 {
                if let Some(p) = preset {
                    if prev_matched >= 0 && (prev_matched as usize) < p.strings.len() {
                        let s = &p.strings[prev_matched as usize];
                        self.last_locked_string_id = Some(s.id.clone());
                        self.last_locked_midi = Some(s.midi + tuner_capo_fret as i32);
                    } else {
                        self.last_locked_string_id = None;
                        self.last_locked_midi = (prev_midi > 0).then_some(prev_midi);
                    }
                } else {
                    self.last_locked_string_id = None;
                    self.last_locked_midi = (prev_midi > 0).then_some(prev_midi);
                }
            }
        } else if self.frame.signal_state == SIGNAL_PITCH && self.frame.in_tune && self.frame.frequency_hz > 0.0 {
            if let Some(p) = preset {
                let idx = self.frame.matched_string_index;
                if idx >= 0 && (idx as usize) < p.strings.len() {
                    let s = &p.strings[idx as usize];
                    self.last_locked_string_id = Some(s.id.clone());
                    self.last_locked_midi = Some(s.midi + tuner_capo_fret as i32);
                } else {
                    self.last_locked_string_id = None;
                    self.last_locked_midi = (self.frame.detected_midi > 0).then_some(self.frame.detected_midi);
                }
            } else {
                self.last_locked_string_id = None;
                self.last_locked_midi = (self.frame.detected_midi > 0).then_some(self.frame.detected_midi);
            }
        } else if self.frame.signal_state == SIGNAL_IDLE || self.frame.signal_state == SIGNAL_SILENT {
            self.last_locked_string_id = None;
            self.last_locked_midi = None;
        }
    }

    pub fn mark_string_tuned(
        &mut self,
        string_id: &str,
        preset: Option<&TuningPresetDef>,
        tuner_capo_fret: u8,
        string_material: &str,
        fixture_locked: bool,
        effects: &mut Vec<KernelEffect>,
    ) {
        let was_all = self.is_all_tuned(preset);
        let inserted = self.tuned_strings.insert(string_id.to_string());
        if inserted && self.haptics_enabled {
            effects.push(KernelEffect::TriggerHaptic);
        }
        if !was_all && self.is_all_tuned(preset) && !self.all_tuned_chime_played {
            self.all_tuned_chime_played = true;
            if self.sound_enabled && !fixture_locked {
                if let Some(p) = preset {
                    let mut midis: Vec<i32> = p
                        .strings
                        .iter()
                        .map(|s| s.midi + tuner_capo_fret as i32)
                        .collect();
                    midis.sort_unstable();
                    midis.dedup();
                    midis.truncate(12);
                    if !midis.is_empty() {
                        effects.push(KernelEffect::PlayAllTunedChime {
                            midis,
                            material: string_material.to_string(),
                        });
                    }
                }
            }
        }
    }

    pub fn observe_polled_frame(
        &mut self,
        mut snap: FrameSnapshot,
        now_s: f64,
        preset: Option<&TuningPresetDef>,
        tuner_capo_fret: u8,
        string_material: &str,
        fixture_locked: bool,
        effects: &mut Vec<KernelEffect>,
    ) {
        let live_pitch = !snap.mic_blank_active && snap.signal_state == SIGNAL_PITCH && snap.frequency_hz > 0.0;
        if live_pitch {
            if self.auto_mode {
                if let Some(p) = preset {
                    if snap.matched_string_index >= 0 && (snap.matched_string_index as usize) < p.strings.len() {
                        let raw_idx = snap.matched_string_index as usize;
                        let fresh_onset = !self.prev_live_pitch || snap.matched_string_index != self.prev_raw_matched_idx;
                        let resolved_idx = if fresh_onset {
                            let target = next_unison_partner_index(p, raw_idx, &self.tuned_strings).unwrap_or(raw_idx);
                            self.active_unison_target_index = Some(target);
                            target
                        } else {
                            self.active_unison_target_index
                                .filter(|&idx| idx < p.strings.len())
                                .unwrap_or(raw_idx)
                        };
                        self.prev_raw_matched_idx = snap.matched_string_index;
                        if resolved_idx != raw_idx {
                            snap.matched_string_index = resolved_idx as i32;
                            self.selected_string_index = resolved_idx;
                        }
                    } else {
                        self.active_unison_target_index = None;
                        self.prev_raw_matched_idx = snap.matched_string_index;
                    }
                }
            } else {
                self.active_unison_target_index = None;
                self.prev_raw_matched_idx = snap.matched_string_index;
            }
        } else {
            self.active_unison_target_index = None;
            self.prev_raw_matched_idx = -1;
        }
        self.prev_live_pitch = live_pitch;

        self.set_frame(snap.clone(), preset, tuner_capo_fret);
        let confirmed_in_tune = live_pitch && snap.in_tune;
        if confirmed_in_tune && !self.prev_in_tune {
            self.lock_burst_key += 1;
        }
        self.prev_in_tune = confirmed_in_tune;

        if live_pitch {
            if let Some(p) = preset {
                if snap.matched_string_index >= 0 && (snap.matched_string_index as usize) < p.strings.len() {
                    let sid = p.strings[snap.matched_string_index as usize].id.clone();
                    if snap.in_tune {
                        if !self.tuned_strings.contains(&sid) {
                            self.mark_string_tuned(
                                &sid,
                                preset,
                                tuner_capo_fret,
                                string_material,
                                fixture_locked,
                                effects,
                            );
                        }
                    } else if snap.direction == 1 || snap.direction == 2 {
                        if self.tuned_strings.remove(&sid) {
                            self.all_tuned_chime_played = false;
                        }
                    }
                }
            }
            self.trail_seq += 1;
            self.trail.push(PitchTrailSample {
                id: self.trail_seq,
                cents: snap.cents as f64,
                in_tune: snap.in_tune,
                timestamp: now_s,
            });
            self.trail.retain(|s| now_s - s.timestamp <= TRAIL_WINDOW_S);
            if self.trail.len() > MAX_TRAIL_SAMPLES {
                let drop_n = self.trail.len() - MAX_TRAIL_SAMPLES;
                self.trail.drain(0..drop_n);
            }
        }
    }

    pub fn resolved_target_string<'a>(
        &self,
        preset: Option<&'a TuningPresetDef>,
        mic_active: bool,
        is_self_testing: bool,
        fixture_locked: bool,
    ) -> Option<&'a TuningStringDef> {
        let p = preset?;
        if p.strings.is_empty() {
            return None;
        }
        if self.auto_mode
            && self.has_live_pitch_signal(mic_active, is_self_testing, fixture_locked)
            && self.frame.matched_string_index >= 0
            && (self.frame.matched_string_index as usize) < p.strings.len()
        {
            return Some(&p.strings[self.frame.matched_string_index as usize]);
        }
        let idx = self.selected_string_index.min(p.strings.len() - 1);
        Some(&p.strings[idx])
    }

    pub fn menu_bar_pitch_summary(
        &self,
        preset: Option<&TuningPresetDef>,
        tuner_capo_fret: u8,
        mic_active: bool,
        is_self_testing: bool,
        fixture_locked: bool,
    ) -> MenuBarPitchSummary {
        let has_signal = self.has_live_pitch_signal(mic_active, is_self_testing, fixture_locked);
        let is_wrong_string = (mic_active || fixture_locked)
            && !self.frame.mic_blank_active
            && self.frame.signal_state == SIGNAL_WRONG_STRING;
        let target_str = self.resolved_target_string(preset, mic_active, is_self_testing, fixture_locked);
        let is_flat = preset.map(|p| p.is_flat_tuning()).unwrap_or(false);
        let acc_code = accidental_pref_code(&self.accidental_pref);
        let spell = |m: i32| spell_note(m, acc_code, 0, is_flat).to_string();

        let note_label = if has_signal {
            if self.auto_mode && self.frame.matched_string_index >= 0 {
                target_str
                    .map(|s| spell(s.midi + tuner_capo_fret as i32))
                    .unwrap_or_else(|| spell(self.frame.detected_midi))
            } else if !self.auto_mode {
                target_str
                    .map(|s| spell(s.midi + tuner_capo_fret as i32))
                    .unwrap_or_else(|| spell(self.frame.detected_midi))
            } else {
                spell(self.frame.detected_midi)
            }
        } else if is_wrong_string || !self.auto_mode {
            target_str
                .map(|s| spell(s.midi + tuner_capo_fret as i32))
                .unwrap_or_else(|| "—".to_string())
        } else {
            "—".to_string()
        };

        let is_matched = has_signal
            && self.frame.matched_string_index >= 0
            && (self.auto_mode || self.frame.matched_string_index == self.selected_string_index as i32);
        let cents = if has_signal {
            if is_matched {
                self.frame.cents as f64
            } else {
                let ref_hz = target_frequency_hz(self.frame.detected_midi, self.a4_hz, &self.temperament);
                if ref_hz > 0.0 {
                    1200.0 * ((self.frame.frequency_hz as f64) / ref_hz).log2()
                } else {
                    0.0
                }
            }
        } else {
            0.0
        };
        let rounded = cents.round() as i64;
        let cents_label = if has_signal {
            if rounded > 0 {
                format!("+{rounded} ¢")
            } else {
                format!("{rounded} ¢")
            }
        } else {
            "— ¢".to_string()
        };
        let cents_norm = if has_signal {
            (cents / 50.0).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let hz_value = if has_signal {
            Some(self.frame.frequency_hz as f64)
        } else if !self.auto_mode || is_wrong_string {
            target_str.map(|s| {
                target_frequency_hz(s.midi, self.a4_hz, &self.temperament)
                    * 2.0_f64.powf(tuner_capo_fret as f64 / 12.0)
            })
        } else {
            None
        };
        let hz_label = hz_value
            .map(|h| format!("{h:.1} Hz"))
            .unwrap_or_else(|| "—".to_string());

        MenuBarPitchSummary {
            note_label,
            cents,
            cents_label,
            cents_norm,
            hz_label,
            has_signal,
            in_tune: has_signal && self.frame.in_tune,
        }
    }
}
