//! Adapt Tonus audio, temperament and playback to Chorda's six-string decisions.
use super::*;
use chorda::{Decision, Hop};

impl TonusPipeline {
    pub(super) fn guitar_hop(&mut self, df: f64, rms: f64, reference: f32, dt: u64) -> bool {
        let cfg = self.cfg;
        let targets =
            std::array::from_fn(|i| midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament));
        let (hann, norm, psd) = self.noise_full.hann_norm_psd_mut();
        self.nsdf_full
            .compute_hann_psd(&self.full_scratch, hann, norm, psd);
        let tones = &self.ref_tones_cache[..self.ref_tones_cache_len];
        let tracker = self.guitar.as_mut().unwrap();
        let decision = tracker.process(
            Hop {
                power: psd[..513].try_into().unwrap(),
                bin_hz: df,
                rms,
                targets_hz: targets,
                manual: usize::try_from(cfg.manual_string_index).ok().filter(|&i| i < 6),
                tolerance_cents: cfg.tolerance_centi_cents as f64 / 100.0,
                noise_gate_rms: cfg.noise_gate_rms,
            },
            |hz| {
                cfg.route_is_speaker
                    && self.ref_tail_rem_us > 0
                    && reference > 1e-4
                    && (self.ref_chord_tail_rem_us > 0 || Self::matches_active_ref_tone(tones, hz))
                    && rms <= reference as f64
            },
        );
        self.noise_floor_rms = tracker.noise_floor_rms;
        self.last_chime_mask_active = self.synth.chime_active();
        self.last_n_harmonics = 0;
        self.last_best_score = 0.0;
        let Some(raw) = tracker.measurement else {
            self.reset_lock();
            if decision == Decision::Muted {
                self.commit_silent(SIGNAL_MUTED);
            } else {
                let silent = decision == Decision::Silent;
                self.last_gate_state = if silent { 1 } else { 8 };
                self.last_reject_reason = self.last_gate_state;
                self.commit_silent(if silent { SIGNAL_SILENT } else { SIGNAL_NOISE });
            }
            return false;
        };
        self.last_raw_hz = raw.hz as f32;
        self.last_best_score = raw.score;
        self.last_n_harmonics = raw.harmonics;
        self.last_raw_confidence = raw.confidence;
        if decision == Decision::Identifying {
            self.commit_identifying();
            return false;
        }
        let a4 = cfg.a4_milli_hz as f64 / 1000.0;
        let midi = (69.0 + 12.0 * (raw.hz / a4).log2()).round() as i32;
        if let Decision::WrongString { target } = decision {
            self.reset_lock();
            self.emitted = EmittedDecision::WrongString {
                target_idx: target as i32,
                target_hz: targets[target] as f32,
                detected_hz: raw.hz as f32,
                detected_midi: midi,
                confidence: raw.confidence,
            };
            return false;
        }
        let Decision::Locked { index, hz, cents, direction: dir, acquired } = decision else {
            unreachable!("only locked decisions have a confirmed pitch");
        };
        if acquired {
            self.lock_hold_us = 0;
            self.out_of_tune_accum_us = 0;
            self.in_tune_accum_us = 0;
        }
        let idx = index as i32;
        let target = targets[index];
        let in_tune = dir == 3;
        self.has_lock = true;
        self.last_matched_idx = idx;
        self.last_freq_hz = hz as f32;
        self.last_gate_state = 12;
        self.last_reject_reason = 0;
        self.lock_hold_us += dt;
        self.emitted = EmittedDecision::Locked {
            idx,
            freq_hz: hz as f32,
            target_hz: target as f32,
            cents: cents as f32,
            confidence: self.last_raw_confidence,
            midi,
            dir,
            decay_frozen: false,
        };
        self.capo_detector.observe(
            hz,
            a4,
            raw.harmonics as usize,
            self.last_raw_confidence as f64,
            self.lock_hold_us,
            &cfg.string_midis[..6],
            false,
        );
        self.sequencer
            .record_mic_observation(midi, self.last_raw_confidence, self.sample_rate);
        self.in_tune_accum_us = if in_tune { self.in_tune_accum_us + dt } else { 0 };
        if cents.abs() > cfg.tolerance_centi_cents as f64 / 100.0 + 2.0 {
            self.out_of_tune_accum_us += dt;
            if self.out_of_tune_accum_us >= CHIME_UNLATCH_HOLD_US {
                self.set_string_chimed(idx, false);
            }
        } else {
            self.out_of_tune_accum_us = 0;
        }
        if cfg.sound_enabled
            && self.in_tune_accum_us >= 200_000
            && self.chime_cooldown_rem_us == 0
            && !self.is_string_chimed(idx)
        {
            self.set_string_chimed(idx, true);
            self.synth.trigger_chime();
            // The standard Web profile uses spectral rejection. Keep explicit
            // speaker isolation intervals requested by other clients.
            if cfg.route_is_speaker && cfg.chime_blank_ms != RuntimeConfig::default().chime_blank_ms {
                self.blank_rem_us = cfg.chime_blank_ms as u64 * 1000;
            }
            self.chime_cooldown_rem_us = 1_500_000;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_bleed_does_not_prime_acquisition() {
        let mut pipe = TonusPipeline::new_with_guitar_tracker(48_000).unwrap();
        for (i, x) in pipe.full_scratch.iter_mut().enumerate() {
            *x = 0.1 * (std::f32::consts::TAU * 110.0 * i as f32 / 48_000.0).sin();
        }
        let df = 48_000.0 / FULL_FFT_N as f64;
        pipe.ref_tail_rem_us = 250_000;
        pipe.ref_chord_tail_rem_us = 300_000;
        for _ in 0..3 {
            pipe.guitar_hop(df, 0.07, 0.2, 20_000);
            assert_eq!(pipe.last_signal_state, SIGNAL_MUTED);
        }
        pipe.ref_tail_rem_us = 0;
        pipe.guitar_hop(df, 0.07, 0.0, 20_000);
        assert_eq!(pipe.last_signal_state, SIGNAL_IDENTIFYING);
    }
}
