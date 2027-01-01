//! Adapt Tonus audio, temperament, playback, and capo status to Chorda.
use super::*;
use chorda::{AutoTuner, CapoStatus, Chromatic, ChromaticHop, Decision, Hop};

/// Zero-allocation tuner engine covering chromatic and 1..=12 string presets.
pub(super) enum TunerEngine {
    Chromatic(Chromatic),
    Strings1(AutoTuner<1>),
    Strings2(AutoTuner<2>),
    Strings3(AutoTuner<3>),
    Strings4(AutoTuner<4>),
    Strings5(AutoTuner<5>),
    Strings6(AutoTuner<6>),
    Strings7(AutoTuner<7>),
    Strings8(AutoTuner<8>),
    Strings9(AutoTuner<9>),
    Strings10(AutoTuner<10>),
    Strings11(AutoTuner<11>),
    Strings12(AutoTuner<12>),
}

macro_rules! for_strings {
    ($self:expr, $t:ident => $body:expr) => {
        match $self {
            TunerEngine::Strings1($t) => $body,
            TunerEngine::Strings2($t) => $body,
            TunerEngine::Strings3($t) => $body,
            TunerEngine::Strings4($t) => $body,
            TunerEngine::Strings5($t) => $body,
            TunerEngine::Strings6($t) => $body,
            TunerEngine::Strings7($t) => $body,
            TunerEngine::Strings8($t) => $body,
            TunerEngine::Strings9($t) => $body,
            TunerEngine::Strings10($t) => $body,
            TunerEngine::Strings11($t) => $body,
            TunerEngine::Strings12($t) => $body,
            TunerEngine::Chromatic(_) => unreachable!(),
        }
    };
}

impl TunerEngine {
    pub(super) fn new_for_config(cfg: &RuntimeConfig, floor: f32, auto_capo: bool) -> Self {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        if cfg.instrument == 3 || n == 0 {
            return TunerEngine::Chromatic(Chromatic::new(floor));
        }
        let make = |auto: bool| -> _ { auto };
        let auto = make(auto_capo);
        macro_rules! build {
            ($variant:ident) => {
                TunerEngine::$variant(if auto { AutoTuner::new(floor) } else { AutoTuner::new_fixed(floor) })
            };
        }
        match n {
            1 => build!(Strings1),
            2 => build!(Strings2),
            3 => build!(Strings3),
            4 => build!(Strings4),
            5 => build!(Strings5),
            6 => build!(Strings6),
            7 => build!(Strings7),
            8 => build!(Strings8),
            9 => build!(Strings9),
            10 => build!(Strings10),
            11 => build!(Strings11),
            _ => build!(Strings12),
        }
    }

    pub(super) fn variant_count(&self) -> usize {
        match self {
            TunerEngine::Chromatic(_) => 0,
            TunerEngine::Strings1(_) => 1,
            TunerEngine::Strings2(_) => 2,
            TunerEngine::Strings3(_) => 3,
            TunerEngine::Strings4(_) => 4,
            TunerEngine::Strings5(_) => 5,
            TunerEngine::Strings6(_) => 6,
            TunerEngine::Strings7(_) => 7,
            TunerEngine::Strings8(_) => 8,
            TunerEngine::Strings9(_) => 9,
            TunerEngine::Strings10(_) => 10,
            TunerEngine::Strings11(_) => 11,
            TunerEngine::Strings12(_) => 12,
        }
    }

    pub(super) fn matches_config(&self, cfg: &RuntimeConfig) -> bool {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let want = if cfg.instrument == 3 || n == 0 { 0 } else { n };
        self.variant_count() == want
    }

    pub(super) fn is_chromatic(&self) -> bool {
        matches!(self, TunerEngine::Chromatic(_))
    }

    pub(super) fn is_auto_capo(&self) -> bool {
        match self {
            TunerEngine::Chromatic(_) => false,
            other => for_strings!(other, t => t.is_auto_capo()),
        }
    }

    pub(super) fn set_auto_capo(&mut self, enabled: bool) {
        if !self.is_chromatic() {
            for_strings!(self, t => t.set_auto_capo(enabled));
        }
    }

    /// Reset `Survey` and pitch continuity while preserving `auto_capo` mode.
    pub(super) fn reset_survey(&mut self, floor: f32) {
        match self {
            TunerEngine::Chromatic(c) => c.release(),
            other => {
                if for_strings!(other, t => t.is_auto_capo()) {
                    for_strings!(other, t => {
                        t.set_auto_capo(false);
                        t.set_auto_capo(true);
                    });
                } else {
                    let count = other.variant_count();
                    let cfg = RuntimeConfig {
                        instrument: 0,
                        num_strings: count as u8,
                        ..RuntimeConfig::default()
                    };
                    *other = Self::new_for_config(&cfg, floor, false);
                }
            }
        }
    }

    pub(super) fn release_if_chromatic(&mut self) {
        if let TunerEngine::Chromatic(c) = self {
            c.release();
        }
    }

    pub(super) fn detected_capo(&self) -> Option<u8> {
        match self {
            TunerEngine::Chromatic(_) => None,
            other => for_strings!(other, t => t.detected_capo()),
        }
    }

    pub(super) fn capo_status(&self) -> Option<CapoStatus> {
        match self {
            TunerEngine::Chromatic(_) => None,
            other => Some(for_strings!(other, t => t.capo_status())),
        }
    }

    pub(super) fn string_cents(&self, index: usize) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(_) => None,
            other => for_strings!(other, t => t.string_cents(index)),
        }
    }

    pub(super) fn pitch_hz(&self) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(c) => c.pitch_hz(),
            other => for_strings!(other, t => t.pitch_hz()),
        }
    }

    pub(super) fn chromatic_midi(&self) -> Option<i32> {
        match self {
            TunerEngine::Chromatic(c) => c.midi(),
            _ => None,
        }
    }

    pub(super) fn noise_floor_rms(&self) -> Option<f32> {
        match self {
            TunerEngine::Chromatic(c) => Some(c.noise_floor_rms),
            _ => None,
        }
    }

    pub(super) fn measurement(&self) -> Option<chorda::Measurement> {
        match self {
            TunerEngine::Chromatic(c) => c.measurement,
            _ => None,
        }
    }
}

impl TonusPipeline {
    pub fn set_chorda(&mut self, enabled: bool) {
        self.capo_detect_mode = enabled;
        let floor = self.noise_floor_rms;
        self.engine = TunerEngine::new_for_config(&self.cfg, floor, enabled);
        self.full_filled = 0;
        self.ring_48k_filled = 0;
        self.bass_filled = 0;
        self.chimed_mask = 0;
        self.reset_lock();
    }

    /// Return `-2` when auto-capo is disabled, `-1` while awaiting confirmation,
    /// or `0..=12` when a capo offset is confirmed.
    pub fn chorda_capo(&self) -> i32 {
        if self.engine.is_chromatic() || !self.engine.is_auto_capo() {
            return -2;
        }
        self.engine.detected_capo().map_or(-1, i32::from)
    }

    pub fn chorda_string_cents(&self, index: usize) -> Option<f64> {
        if !self.engine.is_auto_capo() {
            return None;
        }
        self.engine.string_cents(index)
    }

    /// Return the latest zero-alloc Auto Capo estimate mapped from Chorda's `CapoStatus`.
    #[inline]
    pub fn capo_estimate(&self) -> CapoEstimate {
        let n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
        if !self.capo_detect_mode || self.engine.is_chromatic() || n < 3 || !self.engine.is_auto_capo() {
            return CapoEstimate {
                state: CAPO_STATE_IDLE,
                active_mode: 0,
                ..Default::default()
            };
        }
        let Some(s) = self.engine.capo_status() else {
            return CapoEstimate {
                state: CAPO_STATE_IDLE,
                active_mode: 0,
                ..Default::default()
            };
        };
        let state = if s.disputed {
            CAPO_STATE_AMBIGUOUS
        } else if let Some(k) = s.confirmed {
            if k == 0 { CAPO_STATE_NO_CAPO } else { CAPO_STATE_DETECTED }
        } else {
            CAPO_STATE_NEED_MORE
        };
        CapoEstimate {
            state,
            estimated_capo: s.confirmed.unwrap_or(0),
            runner_up_capo: s.runner_up,
            matched_count: s.matched_count,
            unmatched_count: s.unmatched_count,
            observation_count: s.observation_count,
            active_mode: 1,
            _pad0: 0,
            huber_mean_cc: 0,
            margin: s.margin,
            matched_string_mask: s.matched_mask,
            distinguishing_string_mask: s.distinguishing_mask,
        }
    }

    /// Enable or disable explicit Auto Capo detection mode (resets `Survey` on change).
    pub fn set_capo_detect_mode(&mut self, enabled: bool) {
        self.capo_detect_mode = enabled;
        self.engine.set_auto_capo(enabled);
        self.chimed_mask = 0;
        self.reset_lock();
    }

    /// Reset accumulated Auto Capo observations while preserving `capo_detect_mode`.
    pub fn reset_capo_detector(&mut self) {
        self.engine.reset_survey(self.noise_floor_rms);
        self.chimed_mask = 0;
        self.reset_lock();
    }

    pub(super) fn chorda_hop(&mut self, df: f64, rms: f64, reference: f32, dt: u64) -> bool {
        let cfg = self.cfg;
        let prior = self.chorda_capo();
        let is_chromatic = self.engine.is_chromatic();
        let auto_capo = self.engine.is_auto_capo();
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let mut targets = [0.0; MAX_STRINGS];
        for (i, t) in targets[..n].iter_mut().enumerate() {
            *t = midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament);
        }
        let a4_hz = (cfg.a4_milli_hz as f64).clamp(415_000.0, 466_000.0) / 1000.0;
        let tol_cents = cfg.tolerance_centi_cents as f64 / 100.0;
        let tones = &self.ref_tones_cache[..self.ref_tones_cache_len];
        self.last_chime_mask_active = self.synth.chime_active();
        self.last_n_harmonics = 0;
        self.last_best_score = 0.0;
        self.last_raw_confidence = 0.0;
        let bleed = |hz| {
            self.blank_rem_us > 0
                || (self.last_chime_mask_active && chorda::is_chime_freq(hz))
                || (cfg.route_is_speaker
                    && self.ref_tail_rem_us > 0
                    && reference > 1e-4
                    && (self.ref_chord_tail_rem_us > 0 || Self::matches_active_ref_tone(tones, hz))
                    && rms <= reference as f64)
        };
        let power: &[f64; 513] = self.psd_buf[..513].try_into().unwrap();
        let manual = usize::try_from(cfg.manual_string_index).ok().filter(|&i| i < n);
        let decision = match &mut self.engine {
            TunerEngine::Chromatic(c) => c.process(
                ChromaticHop {
                    power,
                    bin_hz: df,
                    rms,
                    a4_hz,
                    tolerance_cents: tol_cents,
                    noise_gate_rms: cfg.noise_gate_rms,
                    ignore_chime: self.last_chime_mask_active,
                },
                bleed,
            ),
            other => {
                macro_rules! run {
                    ($t:ident) => {
                        $t.process(
                            Hop {
                                power,
                                bin_hz: df,
                                rms,
                                targets_hz: std::array::from_fn(|i| targets[i]),
                                manual,
                                tolerance_cents: tol_cents,
                                noise_gate_rms: cfg.noise_gate_rms,
                            },
                            bleed,
                        )
                    };
                }
                for_strings!(other, t => run!(t))
            }
        };
        if let Some(nf) = self.engine.noise_floor_rms() {
            self.noise_floor_rms = nf;
        }
        if let Some(m) = self.engine.measurement() {
            self.last_best_score = m.score;
            self.last_n_harmonics = m.harmonics;
            self.last_raw_confidence = m.confidence;
        }
        let raw = self.engine.pitch_hz();
        self.last_raw_hz = raw.unwrap_or(0.0) as f32;
        match decision {
            Decision::Silent => {
                self.reset_lock();
                self.last_gate_state = 1;
                self.last_reject_reason = 1;
                self.commit_silent(SIGNAL_SILENT);
                return false;
            }
            Decision::Muted => {
                self.reset_lock();
                self.last_gate_state = 2;
                self.last_reject_reason = 2;
                self.commit_silent(SIGNAL_MUTED);
                return false;
            }
            Decision::Noise => {
                self.reset_lock();
                self.last_gate_state = 8;
                self.last_reject_reason = 8;
                self.commit_silent(SIGNAL_NOISE);
                return false;
            }
            _ => {}
        }
        if auto_capo {
            let k = self.chorda_capo();
            if k < 0 {
                self.last_gate_state = 10;
                self.last_reject_reason = 10;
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
        }
        if decision == Decision::Identifying {
            self.last_gate_state = 10;
            self.last_reject_reason = 10;
            self.commit_identifying();
            return false;
        }
        if let Decision::WrongString { target } = decision {
            let hz = raw.unwrap_or(0.0);
            let midi = if hz > 0.0 {
                (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32
            } else {
                0
            };
            let conf = if self.last_raw_confidence > 0.0 { self.last_raw_confidence } else { 0.85 };
            self.reset_lock();
            self.last_raw_hz = hz as f32;
            self.last_raw_confidence = conf;
            self.last_matched_idx = target as i32;
            self.last_target_hz = targets[target] as f32;
            self.last_midi = midi;
            self.last_signal_state = SIGNAL_WRONG_STRING;
            self.last_gate_state = 12;
            self.last_reject_reason = 0;
            self.emitted = EmittedDecision::WrongString {
                target_idx: target as i32,
                target_hz: targets[target] as f32,
                detected_hz: hz as f32,
                detected_midi: midi,
                confidence: conf,
            };
            return false;
        }
        let Decision::Locked { index, hz, mut cents, direction: mut dir, acquired } = decision else {
            unreachable!("only locked decisions remain");
        };
        if acquired {
            self.lock_hold_us = 0;
            self.out_of_tune_accum_us = 0;
            self.in_tune_accum_us = 0;
        }
        let (idx, target, midi) = if is_chromatic {
            let midi = self
                .engine
                .chromatic_midi()
                .unwrap_or_else(|| (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32);
            let target = midi_to_hz(midi, cfg.a4_milli_hz, cfg.temperament);
            if cfg.temperament != 0 {
                cents = 1200.0 * (hz / target).log2();
                dir = if cents.abs() <= tol_cents {
                    3
                } else if cents < 0.0 {
                    1
                } else {
                    2
                };
            }
            (-1, target, midi)
        } else {
            let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
            (index as i32, targets[index], midi)
        };
        let conf = if self.last_raw_confidence > 0.0 {
            self.last_raw_confidence
        } else {
            0.85
        };
        let in_tune = dir == 3;
        self.has_lock = true;
        self.last_raw_confidence = conf;
        self.last_matched_idx = idx;
        self.last_freq_hz = hz as f32;
        self.last_target_hz = target as f32;
        self.last_cents = cents as f32;
        self.last_confidence = conf;
        self.last_midi = midi;
        self.last_dir = dir as u64;
        self.last_signal_state = SIGNAL_PITCH;
        self.last_decay_frozen = false;
        self.last_gate_state = 12;
        self.last_reject_reason = 0;
        self.lock_hold_us += dt;
        self.emitted = EmittedDecision::Locked {
            idx,
            freq_hz: hz as f32,
            target_hz: target as f32,
            cents: cents as f32,
            confidence: conf,
            midi,
            dir,
            decay_frozen: false,
        };
        self.sequencer.record_mic_observation(midi, conf, self.sample_rate);
        self.in_tune_accum_us = if in_tune { self.in_tune_accum_us + dt } else { 0 };
        if cents.abs() > tol_cents + 2.0 {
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
            // Spectral rejection is active by default; arm deaf blanking only for
            // explicit non-default speaker isolation intervals requested by clients.
            if cfg.route_is_speaker
                && cfg.chime_blank_ms > 0
                && cfg.chime_blank_ms != RuntimeConfig::default().chime_blank_ms
            {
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
            let mut pipe = TonusPipeline::new(rate).unwrap();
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
        let mut pipe = TonusPipeline::new(48_000).unwrap();
        let (hann, norm) = make_hann_window(FULL_WIN_N);
        let mut win = vec![0.0_f32; FULL_WIN_N];
        for (i, x) in win.iter_mut().enumerate() {
            *x = 0.1 * (std::f32::consts::TAU * 110.0 * i as f32 / 48_000.0).sin();
        }
        pipe.fft_full.compute_hann_psd(&win, &hann, norm, &mut pipe.psd_buf);
        let df = 48_000.0 / FULL_FFT_N as f64;
        pipe.ref_tail_rem_us = 250_000;
        pipe.ref_chord_tail_rem_us = 300_000;
        for _ in 0..3 {
            pipe.chorda_hop(df, 0.07, 0.2, 20_000);
            assert_eq!(pipe.last_signal_state, SIGNAL_MUTED);
        }
        pipe.ref_tail_rem_us = 0;
        pipe.chorda_hop(df, 0.07, 0.0, 20_000);
        assert_eq!(pipe.last_signal_state, SIGNAL_IDENTIFYING);
    }
}
