//! Adapt Tonus audio, temperament and playback to Chorda's tuning decisions.
use super::*;
use chorda::{AutoTuner, Decision, Hop};

// Keep the preset's physical string count, including unisons. No boxed
// per-instrument processors or padded phantom strings on the audio thread.
pub(super) enum Scan {
    Four(AutoTuner<4>),
    Five(AutoTuner<5>),
    Six(AutoTuner<6>),
    Seven(AutoTuner<7>),
    Eight(AutoTuner<8>),
    Twelve(AutoTuner<12>),
}

impl TonusPipeline {
    pub fn set_chorda(&mut self, enabled: bool) {
        let floor = self.noise_floor_rms;
        self.chorda_scan = match (enabled, self.cfg.num_strings) {
            (true, 4) => Some(Scan::Four(AutoTuner::new(floor))),
            (true, 5) => Some(Scan::Five(AutoTuner::new(floor))),
            (true, 6) => Some(Scan::Six(AutoTuner::new(floor))),
            (true, 7) => Some(Scan::Seven(AutoTuner::new(floor))),
            (true, 8) => Some(Scan::Eight(AutoTuner::new(floor))),
            (true, 12) => Some(Scan::Twelve(AutoTuner::new(floor))),
            _ => None,
        };
        if let Some(tracker) = &mut self.guitar {
            tracker.release();
        }
        self.full_filled = 0;
        self.ring_48k_filled = 0;
        self.chimed_mask = 0;
        self.reset_lock();
    }

    pub fn chorda_capo(&self) -> i32 {
        match &self.chorda_scan {
            None => return -2,
            Some(Scan::Four(t)) => t.detected_capo(),
            Some(Scan::Five(t)) => t.detected_capo(),
            Some(Scan::Six(t)) => t.detected_capo(),
            Some(Scan::Seven(t)) => t.detected_capo(),
            Some(Scan::Eight(t)) => t.detected_capo(),
            Some(Scan::Twelve(t)) => t.detected_capo(),
        }.map_or(-1, i32::from)
    }

    pub fn chorda_string_cents(&self, index: usize) -> Option<f64> {
        match self.chorda_scan.as_ref()? {
            Scan::Four(t) => t.string_cents(index),
            Scan::Five(t) => t.string_cents(index),
            Scan::Six(t) => t.string_cents(index),
            Scan::Seven(t) => t.string_cents(index),
            Scan::Eight(t) => t.string_cents(index),
            Scan::Twelve(t) => t.string_cents(index),
        }
    }

    pub(super) fn guitar_hop(&mut self, df: f64, rms: f64, reference: f32, dt: u64) -> bool {
        let cfg = self.cfg;
        let prior = self.chorda_capo();
        let n = cfg.num_strings as usize;
        let mut targets = [0.0; MAX_STRINGS];
        for (i, t) in targets[..n].iter_mut().enumerate() {
            *t = midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament);
        }
        let (hann, norm, psd) = self.noise_full.hann_norm_psd_mut();
        self.nsdf_full
            .compute_hann_psd(&self.full_scratch, hann, norm, psd);
        let tones = &self.ref_tones_cache[..self.ref_tones_cache_len];
        let scanning = self.chorda_scan.is_some();
        self.last_chime_mask_active = self.synth.chime_active();
        self.last_n_harmonics = 0;
        self.last_best_score = 0.0;
        let bleed = |hz| {
            cfg.route_is_speaker && (
                (scanning && (self.blank_rem_us > 0 || (self.last_chime_mask_active && chorda::is_chime_freq(hz))))
                || (self.ref_tail_rem_us > 0
                    && reference > 1e-4
                    && (self.ref_chord_tail_rem_us > 0 || Self::matches_active_ref_tone(tones, hz))
                    && rms <= reference as f64))
        };
        macro_rules! measure {
            ($tracker:expr) => {
                $tracker.process(Hop {
                    power: psd[..513].try_into().unwrap(),
                    bin_hz: df,
                    rms,
                    targets_hz: std::array::from_fn(|i| targets[i]),
                    manual: usize::try_from(cfg.manual_string_index).ok().filter(|&i| i < n),
                    tolerance_cents: cfg.tolerance_centi_cents as f64 / 100.0,
                    noise_gate_rms: cfg.noise_gate_rms,
                }, bleed)
            };
        }
        macro_rules! auto {
            ($t:ident) => { (measure!($t), $t.pitch_hz()) };
        }
        let (decision, raw) = match &mut self.chorda_scan {
            Some(Scan::Four(t)) => auto!(t),
            Some(Scan::Five(t)) => auto!(t),
            Some(Scan::Six(t)) => auto!(t),
            Some(Scan::Seven(t)) => auto!(t),
            Some(Scan::Eight(t)) => auto!(t),
            Some(Scan::Twelve(t)) => auto!(t),
            None => {
                let tracker = self.guitar.as_mut().unwrap();
                let decision = measure!(tracker);
                self.noise_floor_rms = tracker.noise_floor_rms;
                (decision, tracker.measurement.map(|m| {
                    self.last_best_score = m.score;
                    self.last_n_harmonics = m.harmonics;
                    self.last_raw_confidence = m.confidence;
                    m.hz
                }))
            }
        };
        let Some(mut hz) = raw else {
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
        if scanning {
            let k = self.chorda_capo();
            if k < 0 {
                self.commit_identifying();
                return false;
            }
            if k != prior {
                self.chimed_mask = 0;
                self.reset_lock();
            }
            let scale = 2.0_f64.powf(k as f64 / 12.0);
            for target in &mut targets[..n] {
                *target *= scale;
            }
            if let Decision::Locked { hz: locked, .. } = decision {
                hz = locked;
            }
        }
        self.last_raw_hz = hz as f32;
        if decision == Decision::Identifying {
            self.commit_identifying();
            return false;
        }
        let a4 = cfg.a4_milli_hz as f64 / 1000.0;
        let midi = (69.0 + 12.0 * (hz / a4).log2()).round() as i32;
        if let Decision::WrongString { target } = decision {
            self.reset_lock();
            self.emitted = EmittedDecision::WrongString {
                target_idx: target as i32,
                target_hz: targets[target] as f32,
                detected_hz: hz as f32,
                detected_midi: midi,
                confidence: self.last_raw_confidence,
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
        if !scanning {
            self.capo_detector.observe(
                hz,
                a4,
                self.last_n_harmonics as usize,
                self.last_raw_confidence as f64,
                self.lock_hold_us,
                &cfg.string_midis[..6],
                false,
            );
        }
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
    fn chorda_scan_gates_output_and_preserves_shift_when_selecting_a_string() {
        for (rate, instrument, notes) in [(96_000, 1, [28, 33, 38, 43]), (44_100, 2, [67, 60, 64, 69])] {
            let mut pipe = TonusPipeline::new_with_guitar_tracker(rate).unwrap();
            let mut cfg = RuntimeConfig { instrument, num_strings: 4, ..RuntimeConfig::default() };
            cfg.string_midis[..4].copy_from_slice(&notes);
            pipe.set_config(cfg);
            assert_eq!(pipe.chorda_capo(), -2);
            pipe.set_chorda(true);
            let mut hop = vec![0.0; rate as usize / 50];
            for (index, note) in notes.into_iter().enumerate() {
                let hz = midi_to_hz(note + 2, cfg.a4_milli_hz, 0);
                for j in 0..20 {
                    let start = j * hop.len();
                    for (i, v) in hop.iter_mut().enumerate() {
                        let phase = std::f64::consts::TAU * hz * (i + start) as f64 / rate as f64;
                        *v = (0.1 * phase.sin() + 0.06 * (2.0 * phase).sin()) as f32;
                    }
                    let f = pipe.process_block(&hop, None);
                    if index < 2 {
                        assert_eq!(pipe.chorda_capo(), -1);
                        assert_eq!(pipe.chorda_string_cents(0), None);
                        assert_eq!((f.direction, f.matched_string_index), (0, -1));
                        assert!(!f.chime_triggered);
                    }
                    if index == 3 && j == 19 {
                        assert_eq!(pipe.chorda_capo(), 2);
                        assert_eq!((f.detected_midi, f.matched_string_index), (note + 2, 3));
                        assert!((f.target_frequency_hz - hz as f32).abs() < 0.01);
                    }
                }
                hop.fill(0.0);
                for _ in 0..8 {
                    pipe.process_block(&hop, None);
                }
            }
            for i in 0..notes.len() {
                assert!(pipe.chorda_string_cents(i).unwrap().abs() < 5.0);
            }
            cfg.manual_string_index = 1;
            pipe.set_config(cfg);
            assert_eq!(pipe.chorda_capo(), 2);
            pipe.set_chorda(true);
            assert_eq!(pipe.chorda_capo(), -1);
            pipe.set_chorda(false);
            assert_eq!(pipe.chorda_capo(), -2);
        }
    }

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
