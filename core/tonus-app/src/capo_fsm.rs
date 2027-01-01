//! Seam 1: Auto-capo detection FSM and ephemeral tuned-at-capo state.

use crate::types::{CapoEstimateSnapshot, KernelEffect, TuningPresetDef, MAX_CAPO_FRET};
use tonus_theory::spelling::spell_note;

#[derive(Clone, Debug, Default)]
pub struct CapoFsm {
    /// Persisted Chords-tab capo fret (`0..=12`).
    pub capo_fret: u8,
    /// Ephemeral session-only Tuner capo fret (`0..=12`; never persisted).
    pub tuner_capo_fret: u8,
    pub capo_detect_mode: bool,
    pub capo_estimate: CapoEstimateSnapshot,
}

impl CapoFsm {
    pub fn effective_capo_fret(&self) -> u8 {
        if self.tuner_capo_fret > 0 {
            self.tuner_capo_fret
        } else if self.capo_detect_mode && self.capo_estimate.state == 2 {
            self.capo_estimate.estimated_capo
        } else {
            0
        }
    }

    pub fn effective_midi(&self, open_midi: i32) -> i32 {
        open_midi + self.effective_capo_fret() as i32
    }

    pub fn clear_detect_state(&mut self, effects: &mut Vec<KernelEffect>) {
        self.capo_detect_mode = false;
        self.capo_estimate = CapoEstimateSnapshot::default();
        effects.push(KernelEffect::CapoSetDetectMode { enabled: false });
    }

    pub fn reset_for_preset_switch(&mut self, effects: &mut Vec<KernelEffect>) {
        self.tuner_capo_fret = 0;
        self.capo_detect_mode = false;
        self.capo_estimate = CapoEstimateSnapshot::default();
        effects.push(KernelEffect::CapoSetDetectMode { enabled: false });
        effects.push(KernelEffect::CapoReset);
    }

    pub fn rearm_after_engine_start(&self, auto_mode: bool, effects: &mut Vec<KernelEffect>) {
        if self.capo_detect_mode && auto_mode && self.tuner_capo_fret == 0 {
            effects.push(KernelEffect::CapoSetDetectMode { enabled: true });
        } else {
            effects.push(KernelEffect::CapoReset);
        }
    }

    /// Sets Chords-tab capo fret (`0..=12`). Returns `true` if the value changed.
    pub fn set_capo_fret(&mut self, fret: u8, effects: &mut Vec<KernelEffect>) -> bool {
        let clamped = fret.min(MAX_CAPO_FRET);
        if clamped == self.capo_fret {
            return false;
        }
        self.capo_fret = clamped;
        effects.push(KernelEffect::StopChordAudition { fade_ms: 22.0 });
        effects.push(KernelEffect::RecomputeChords);
        true
    }

    /// Applies session-only tuner capo offset (`0..=12`). Returns `Err` if unsupported headstock.
    pub fn prepare_apply_tuner_capo(
        &mut self,
        k: u8,
        headstock_type: &str,
        sync_chords: bool,
        effects: &mut Vec<KernelEffect>,
    ) -> Result<bool, &'static str> {
        let clamped = k.min(MAX_CAPO_FRET);
        if headstock_type == "none" && clamped != 0 {
            return Err("capo unsupported on chromatic preset");
        }
        self.tuner_capo_fret = clamped;
        self.capo_detect_mode = false;
        self.capo_estimate = CapoEstimateSnapshot::default();
        effects.push(KernelEffect::CapoSetDetectMode { enabled: false });
        effects.push(KernelEffect::CapoReset);
        let chords_changed = if sync_chords {
            self.set_capo_fret(clamped, effects)
        } else {
            false
        };
        Ok(chords_changed)
    }

    /// Gating rule for polled DSP capo estimates (`tuner_capo_fret > 0`, `!auto_mode`, passive `.detected`-only).
    pub fn apply_polled_estimate(&mut self, est: CapoEstimateSnapshot, auto_mode: bool) {
        if self.tuner_capo_fret > 0 || !auto_mode {
            self.capo_estimate = CapoEstimateSnapshot::default();
            return;
        }
        if self.capo_detect_mode {
            if est.active_mode {
                self.capo_estimate = est;
            }
        } else if est.state == 2 && est.estimated_capo > 0 {
            self.capo_estimate = est;
        } else if self.capo_estimate != CapoEstimateSnapshot::default() {
            self.capo_estimate = CapoEstimateSnapshot::default();
        }
    }

    pub fn capo_mask_string_names(
        preset: Option<&TuningPresetDef>,
        mask: u16,
        accidental_pref_code: u8,
    ) -> String {
        let Some(p) = preset else {
            return String::new();
        };
        let mut names = Vec::new();
        for (idx, s) in p.strings.iter().enumerate() {
            if idx >= 16 {
                break;
            }
            if (mask & (1u16 << idx)) != 0 {
                let note = spell_note(s.midi, accidental_pref_code, 0, p.is_flat_tuning());
                if p.instrument == "guitar" && s.string_number == 1 && note == "E" {
                    names.push("e");
                } else {
                    names.push(note);
                }
            }
        }
        names.join(", ")
    }

    pub fn active_tuning_summary_text(
        &self,
        preset: Option<&TuningPresetDef>,
        accidental_pref_code: u8,
    ) -> String {
        let Some(p) = preset else {
            return String::new();
        };
        p.strings
            .iter()
            .map(|s| {
                let note = spell_note(
                    self.effective_midi(s.midi),
                    accidental_pref_code,
                    0,
                    p.is_flat_tuning(),
                );
                if p.instrument == "guitar" && s.string_number == 1 && note == "E" {
                    "e"
                } else {
                    note
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
