//! Six-string tracker. Only the audio ring, FFT workspace and output protocol
//! are shared with the legacy tuner. The previous pitch is never a measurement.
use super::*;

const BINS: usize = 512;

pub(super) struct Tracker {
    background: [f32; BINS],
    pending: Option<(usize, f64, u8)>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            background: [0.0; BINS],
            pending: None,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Peak {
    hz: f64,
    amp: f64,
    rise: f64,
}

#[derive(Default)]
struct Note {
    index: usize,
    hz: f64,
    score: f64,
    count: u8,
    amplitude: f64,
}

// Hann main-lobe maxima, interpolated on the log spectrum. Measure growth
// separately from level so that a newly plucked string can beat louder sustain.
impl Tracker {
    fn measure(&mut self, psd: &[f64], df: f64, targets: &[f64; 6], previous_hz: f64) -> Option<Note> {
        let mut peaks = [Peak::default(); 32];
        let mut n = 0;
        let mut total = 0.0;
        let mut strongest = 0.0_f64;
        for (k, &power) in psd[..BINS].iter().enumerate().skip(9) {
            if !crate::spectral_v2::is_chime_freq(k as f64 * df) {
                total += power;
                strongest = strongest.max(power);
            }
        }
        // Reject diffuse spectra; don't need silence before the first pluck.
        for k in 9..BINS {
            let p = psd[k];
            let amp = p.sqrt();
            let old = self.background[k] as f64;
            self.background[k] = (old + 0.02 * (amp - old)) as f32;
            if p < strongest * 0.0009
                || p <= psd[k - 1]
                || p < psd[k + 1]
                || crate::spectral_v2::is_chime_freq(k as f64 * df)
            {
                continue;
            }
            // Keep adapting every bin. A low-frequency noise bed must not
            // fill the peak buffer before we reach the upper partials.
            let slot = if n < peaks.len() {
                n += 1;
                n - 1
            } else {
                let (i, weakest) = peaks.iter().enumerate()
                    .min_by(|a, b| a.1.amp.total_cmp(&b.1.amp)).unwrap();
                if amp <= weakest.amp {
                    continue;
                }
                i
            };
            let left = (psd[k - 1] / p).max(1e-12).ln();
            let right = (psd[k + 1] / p).max(1e-12).ln();
            let hz = (k as f64 + 0.5 * (left - right) / (left + right)) * df;
            peaks[slot] = Peak {
                hz,
                amp,
                rise: (amp - 1.2 * old).max(0.0),
            };
        }
        if strongest <= total * 0.045 {
            return None;
        }
        let peaks = &peaks[..n];
        let mut best = Note::default();
        for p in peaks {
            // The second or third partial may be much louder than the fundamental.
            for divisor in 1..=3 {
                let f = p.hz / divisor as f64;
                let mut index = 0;
                let mut distance = f64::INFINITY;
                for (j, target) in targets.iter().enumerate() {
                    let d = (f / target).log2().abs() * 1200.0;
                    if d < distance {
                        distance = d;
                        index = j;
                    }
                }
                if distance > 260.0 {
                    continue;
                }
                let mut note = Note {
                    index,
                    ..Note::default()
                };
                let mut weight = 0.0;
                let mut odd_score = 0.0;
                for q in peaks {
                    let h = (q.hz / f).round();
                    if !(1.0..=6.0).contains(&h) || (q.hz / h - f).abs() > 0.012 * f {
                        continue;
                    }
                    // Division by h reduces peak-location error, but upper
                    // partials stretch on stiff strings. Prefer the second.
                    let w = q.amp * h.min(4.0 / h);
                    note.hz += w * q.hz / h;
                    weight += w;
                    note.amplitude = note.amplitude.max(q.amp);
                    let score = (q.amp + 8.0 * q.rise) / h.sqrt();
                    note.score += score;
                    if h as u8 % 2 == 1 {
                        odd_score += score;
                    }
                    note.count += 1;
                }
                note.hz /= weight;
                // When another open string is an octave above, only odd
                // partials distinguish the sustained low note from a new pluck.
                if (note.hz - previous_hz).abs() < 0.035 * previous_hz {
                    let octave = targets[index] * 2.0;
                    if targets.iter().any(|&t| (t - octave).abs() < 0.012 * octave) {
                        note.score += 0.6 * odd_score;
                    } else {
                        note.score *= 1.6;
                    }
                }
                // Tuning is a prior for choosing a string, never a term in its measured Hz.
                note.score /= 1.0 + (distance / 165.0).powi(2);
                if note.score > best.score {
                    best = note;
                }
            }
        }
        (best.score > 0.0).then_some(best)
    }
}

impl TonusPipeline {
    pub(super) fn guitar_hop(&mut self, df: f64, rms: f64, reference: f32, dt: u64) -> bool {
        let cfg = self.cfg;
        let targets =
            std::array::from_fn(|i| midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament));
        let (hann, norm, psd) = self.noise_full.hann_norm_psd_mut();
        self.nsdf_full
            .compute_hann_psd(&self.full_scratch, hann, norm, psd);
        let tracker = self.guitar.as_mut().unwrap();
        let measurement = tracker.measure(psd, df, &targets, self.last_freq_hz as f64);
        self.last_chime_mask_active = self.synth.chime_active();
        self.last_n_harmonics = 0;
        self.last_best_score = 0.0;
        // The default gate is adaptive. An explicit raised slider is a floor.
        if measurement.is_none() {
            self.noise_floor_rms += 0.06 * (rms as f32 - self.noise_floor_rms);
        }
        let gate = if cfg.noise_gate_rms > 0.0041 {
            cfg.noise_gate_rms as f64
        } else {
            (self.noise_floor_rms as f64).clamp(0.0005, if self.has_lock { 0.001 } else { 0.004 })
        };
        let Some(note) = measurement.filter(|_| rms >= gate) else {
            tracker.pending = None;
            self.reset_lock();
            self.last_gate_state = if rms < gate { 1 } else { 8 };
            self.last_reject_reason = self.last_gate_state;
            self.commit_silent(if rms < gate { SIGNAL_SILENT } else { SIGNAL_NOISE });
            return false;
        };
        let pending = tracker.pending.take();
        if cfg.route_is_speaker
            && self.ref_tail_rem_us > 0
            && reference > 1e-4
            && (self.ref_chord_tail_rem_us > 0 || self.matches_active_ref_tone(note.hz))
            && rms <= reference as f64
        {
            self.reset_lock();
            self.commit_silent(SIGNAL_MUTED);
            return false;
        }
        self.last_raw_hz = note.hz as f32;
        self.last_best_score = note.score as f32;
        self.last_n_harmonics = note.count;
        self.last_raw_confidence = (note.amplitude / (rms * 2.0_f64.sqrt())).min(1.0) as f32;
        let idx = note.index as i32;
        let changed = idx != self.last_matched_idx;
        // A pink-noise peak can stay nearest the same open string for several
        // hops. Confirm the measured period, not just that string's identity.
        let acquire = changed || (note.hz / self.last_freq_hz as f64 - 1.0).abs() > 0.012;
        if acquire {
            let count = match pending {
                Some((index, hz, count)) if index == note.index && (note.hz / hz - 1.0).abs() < 0.012 => {
                    count + 1
                }
                _ => 1,
            };
            // Keep confirming a sustained off-target note in manual mode.
            self.guitar.as_mut().unwrap().pending = Some((note.index, note.hz, count.min(2)));
            if count < 3 {
                self.commit_identifying();
                return false;
            }
        }
        let a4 = cfg.a4_milli_hz as f64 / 1000.0;
        let midi = (69.0 + 12.0 * (note.hz / a4).log2()).round() as i32;
        if let Some(&target) = targets.get(cfg.manual_string_index as usize) {
            if idx != cfg.manual_string_index {
                self.reset_lock();
                self.emitted = EmittedDecision::WrongString {
                    target_idx: cfg.manual_string_index,
                    target_hz: target as f32,
                    detected_hz: note.hz as f32,
                    detected_midi: midi,
                    confidence: self.last_raw_confidence,
                };
                return false;
            }
        }
        if acquire {
            self.lock_hold_us = 0;
            self.out_of_tune_accum_us = 0;
            self.in_tune_accum_us = 0;
        }
        let hz = if acquire {
            note.hz
        } else {
            // Smooth only within the chosen string. Every accepted frame moves.
            let prev = self.last_freq_hz as f64;
            let alpha = if (note.hz / prev - 1.0).abs() > 0.004 {
                0.55
            } else {
                0.18
            };
            prev + alpha * (note.hz - prev)
        };
        let target = targets[note.index];
        let cents = 1200.0 * (hz / target).log2();
        let in_tune = cents.abs() <= cfg.tolerance_centi_cents as f64 / 100.0;
        let dir = if in_tune {
            3
        } else if cents < 0.0 {
            1
        } else {
            2
        };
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
            note.count as usize,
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

    #[test]
    fn strong_high_partial_survives_a_crowded_low_band() {
        let mut tracker = Tracker::default();
        let mut psd = [0.0; BINS + 1];
        for k in (10..106).step_by(3) {
            psd[k] = 0.001;
        }
        psd[112] = 1.0;
        let targets = [82.4, 110.0, 146.8, 196.0, 246.9, 329.6];
        let note = tracker.measure(&psd, 48_000.0 / 8192.0, &targets, 0.0).unwrap();
        assert_eq!(note.index, 5);
        assert!(tracker.background[112] > 0.0);
    }
}
