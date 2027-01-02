//! Adapt Tonus audio, temperament, playback, DisplayMeter, and capo status to Chorda v0.4.3.
use super::*;
use chorda::frontend::AnalyzedFrame;
use chorda::harmonics::{
    interpolate_peak_hz, is_chime_dominated, is_mains_hum, StiffnessEstimator,
};
use chorda::meter::{DisplayMeter, MeterInput};
use chorda::{AutoTuner, CapoStatus, Chromatic, Decision, Hop, Tracker};

const PRELOCK_HOLD_US: u64 = 90_000;
const PRELOCK_TOL_CENTS: f64 = 6.0;

#[inline]
fn dominant_bin_is_mains_hum(
    psd: &[f64],
    inst_hz: Option<&[f64; 513]>,
    df: f64,
) -> bool {
    if !df.is_finite() || df <= 0.0 || psd.len() < 6 {
        return false;
    }
    let mut best_k = 0usize;
    let mut best_p = 0.0_f64;
    for (k, &p) in psd.iter().enumerate().take(psd.len() - 1).skip(3) {
        if p > best_p {
            best_p = p;
            best_k = k;
        }
    }
    if best_p <= 0.0 {
        return false;
    }
    let peak_hz = interpolate_peak_hz(psd, df, best_k, best_p, inst_hz);
    is_mains_hum(psd, df, peak_hz)
}

/// Zero-allocation tuner engine covering chromatic, fixed 6-string guitar, and 1..=12 string presets.
pub(super) enum TunerEngine {
    Chromatic(Chromatic),
    Guitar6Fixed(Tracker),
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
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => unreachable!(),
        }
    };
}

#[inline]
fn distinct_midis(midis: &[i32]) -> usize {
    let mut unique = 0usize;
    for (i, &m) in midis.iter().enumerate() {
        if !midis[..i].contains(&m) {
            unique += 1;
        }
    }
    unique
}

/// Shared Auto Capo eligibility predicate: non-chromatic, 3..=12 strings,
/// and at least 3 distinct integer MIDI pitches.
#[inline]
pub(super) fn supports_auto_capo(cfg: &RuntimeConfig) -> bool {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    cfg.instrument != 3
        && (3..=MAX_STRINGS).contains(&n)
        && distinct_midis(&cfg.string_midis[..n]) >= 3
}

/// Return true when a fixed 6-string guitar preset sits in normal guitar
/// register (`< 900 Hz` including any manual capo shift) so high-register
/// 6-string presets route through `AutoTuner<6>::new_fixed`.
#[inline]
fn is_normal_guitar6_fixed(
    cfg: &RuntimeConfig,
    effective_auto_capo: bool,
    use_bass_band: bool,
) -> bool {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    if effective_auto_capo || cfg.instrument != 0 || n != 6 || use_bass_band {
        return false;
    }
    let scale = 2.0_f64.powf(cfg.capo_fret.min(12) as f64 / 12.0);
    let max_target = cfg.string_midis[..n]
        .iter()
        .map(|&m| midi_to_hz(m, cfg.a4_milli_hz, cfg.temperament) * scale)
        .fold(0.0_f64, f64::max);
    max_target < 900.0
}

impl TunerEngine {
    pub(super) fn new_for_config(
        cfg: &RuntimeConfig,
        floor: f32,
        auto_capo: bool,
        use_bass_band: bool,
    ) -> Self {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let effective_auto_capo = auto_capo && supports_auto_capo(cfg);
        if cfg.instrument == 3 || n == 0 {
            return TunerEngine::Chromatic(Chromatic::new(floor));
        }
        if is_normal_guitar6_fixed(cfg, effective_auto_capo, use_bass_band) {
            return TunerEngine::Guitar6Fixed(Tracker::new(floor));
        }
        macro_rules! build {
            ($variant:ident) => {
                TunerEngine::$variant(if effective_auto_capo {
                    AutoTuner::new(floor)
                } else {
                    AutoTuner::new_fixed(floor)
                })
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

    pub(super) fn matches_config(
        &self,
        cfg: &RuntimeConfig,
        auto_capo: bool,
        use_bass_band: bool,
    ) -> bool {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let effective_auto_capo = auto_capo && supports_auto_capo(cfg);
        if cfg.instrument == 3 || n == 0 {
            return matches!(self, TunerEngine::Chromatic(_));
        }
        if is_normal_guitar6_fixed(cfg, effective_auto_capo, use_bass_band) {
            return matches!(self, TunerEngine::Guitar6Fixed(_));
        }
        let count = match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => return false,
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
        };
        count == n && self.is_auto_capo() == effective_auto_capo
    }

    pub(super) fn is_chromatic(&self) -> bool {
        matches!(self, TunerEngine::Chromatic(_))
    }

    pub(super) fn is_auto_capo(&self) -> bool {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => false,
            other => for_strings!(other, t => t.is_auto_capo()),
        }
    }

    pub(super) fn release(&mut self) {
        match self {
            TunerEngine::Chromatic(c) => c.release(),
            TunerEngine::Guitar6Fixed(t) => t.release(),
            other => for_strings!(other, t => t.release()),
        }
    }

    /// Reset `Survey` and pitch continuity while preserving `auto_capo` mode.
    pub(super) fn reset_survey(&mut self) {
        match self {
            TunerEngine::Chromatic(c) => c.release(),
            TunerEngine::Guitar6Fixed(t) => t.release(),
            other => {
                if for_strings!(other, t => t.is_auto_capo()) {
                    for_strings!(other, t => {
                        t.set_auto_capo(false);
                        t.set_auto_capo(true);
                    });
                } else {
                    for_strings!(other, t => t.release());
                }
            }
        }
    }

    pub(super) fn detected_capo(&self) -> Option<u8> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => for_strings!(other, t => t.detected_capo()),
        }
    }

    pub(super) fn capo_status(&self) -> Option<CapoStatus> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => Some(for_strings!(other, t => t.capo_status())),
        }
    }

    pub(super) fn string_cents(&self, index: usize) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => for_strings!(other, t => t.string_cents(index)),
        }
    }

    pub(super) fn pitch_hz(&self) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(c) => c.pitch_hz(),
            TunerEngine::Guitar6Fixed(t) => t.measurement.map(|m| m.hz),
            other => for_strings!(other, t => t.pitch_hz()),
        }
    }

    pub(super) fn noise_floor_rms(&self) -> f32 {
        match self {
            TunerEngine::Chromatic(c) => c.noise_floor_rms,
            TunerEngine::Guitar6Fixed(t) => t.noise_floor_rms,
            other => for_strings!(other, t => t.noise_floor_rms()),
        }
    }

    pub(super) fn measurement(&self) -> Option<chorda::Measurement> {
        match self {
            TunerEngine::Chromatic(c) => c.measurement,
            TunerEngine::Guitar6Fixed(t) => t.measurement,
            other => for_strings!(other, t => t.measurement()),
        }
    }
}

#[inline]
fn capo_code(
    engine: &TunerEngine,
    cfg: &RuntimeConfig,
    capo_detect_mode: bool,
) -> i32 {
    if !capo_detect_mode
        || !supports_auto_capo(cfg)
        || engine.is_chromatic()
        || !engine.is_auto_capo()
    {
        return -2;
    }
    engine.detected_capo().map_or(-1, i32::from)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_chorda_hop(
    frame: &AnalyzedFrame,
    reference: f32,
    dt: u64,
    cfg: RuntimeConfig,
    capo_detect_mode: bool,
    sample_rate: u32,
    eff_use_bass_band: bool,
    engine: &mut TunerEngine,
    meter: &mut DisplayMeter,
    stiffness: &mut StiffnessEstimator,
    synth: &mut TonusSynth,
    sequencer: &mut PatternSequencer,
    noise_floor_rms: &mut f32,
    lock_hold_us: &mut u64,
    prelock_hold_us: &mut u64,
    prelock_idx: &mut i32,
    prelock_midi: &mut i32,
    prelock_cents: &mut f64,
    blank_rem_us: &mut u64,
    last_dir: &mut u64,
    last_matched_idx: &mut i32,
    last_freq_hz: &mut f32,
    last_target_hz: &mut f32,
    last_cents: &mut f32,
    last_confidence: &mut f32,
    last_midi: &mut i32,
    last_signal_state: &mut u8,
    last_decay_frozen: &mut bool,
    has_lock: &mut bool,
    emitted: &mut EmittedDecision,
    last_raw_hz: &mut f32,
    last_raw_confidence: &mut f32,
    last_partial_spread_cents: &mut f32,
    last_gate_state: &mut u8,
    last_reject_reason: &mut u8,
    last_best_score: &mut f32,
    last_n_harmonics: &mut u8,
    last_chime_mask_active: &mut bool,
    ref_tail_rem_us: u64,
    ref_chord_tail_rem_us: u64,
    ref_tones: &[(f64, f32)],
) -> bool {
    meter.set_hop_dt_us(dt);
    meter.tick_hop();

    let clear_lock_fields = |has_lock: &mut bool,
                             last_matched_idx: &mut i32,
                             last_dir: &mut u64,
                             lock_hold_us: &mut u64,
                             prelock_hold_us: &mut u64,
                             prelock_idx: &mut i32,
                             prelock_midi: &mut i32,
                             prelock_cents: &mut f64,
                             stiffness: &mut StiffnessEstimator,
                             last_freq_hz: &mut f32,
                             last_target_hz: &mut f32,
                             last_cents: &mut f32,
                             last_confidence: &mut f32,
                             last_midi: &mut i32,
                             last_decay_frozen: &mut bool,
                             last_partial_spread_cents: &mut f32| {
        stiffness.reset();
        *has_lock = false;
        *last_matched_idx = -1;
        *last_dir = 0;
        *lock_hold_us = 0;
        *prelock_hold_us = 0;
        *prelock_idx = -1;
        *prelock_midi = 0;
        *prelock_cents = 0.0;
        *last_freq_hz = 0.0;
        *last_target_hz = 0.0;
        *last_cents = 0.0;
        *last_confidence = 0.0;
        *last_midi = 0;
        *last_decay_frozen = false;
        *last_partial_spread_cents = 0.0;
    };

    let prior = capo_code(engine, &cfg, capo_detect_mode);
    let is_chromatic = engine.is_chromatic();
    let auto_capo = engine.is_auto_capo() && supports_auto_capo(&cfg);
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    let mut targets = [0.0; MAX_STRINGS];
    let mut min_target = f64::INFINITY;
    let mut max_target = 0.0_f64;
    for (i, t) in targets[..n].iter_mut().enumerate() {
        let hz = midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament);
        *t = hz;
        min_target = min_target.min(hz);
        max_target = max_target.max(hz);
    }
    if !auto_capo && cfg.capo_fret > 0 {
        let scale = 2.0_f64.powf(cfg.capo_fret.min(12) as f64 / 12.0);
        min_target *= scale;
        max_target *= scale;
        for t in &mut targets[..n] {
            *t *= scale;
        }
    }
    let a4_hz = (cfg.a4_milli_hz as f64).clamp(415_000.0, 466_000.0) / 1000.0;
    let tol_cents = cfg.tolerance_centi_cents as f64 / 100.0;
    let chime_mask_active = synth.chime_active();
    *last_chime_mask_active = chime_mask_active;
    *last_n_harmonics = 0;
    *last_best_score = 0.0;
    *last_raw_confidence = 0.0;

    // Self-chime dominance protection via chorda::harmonics + DisplayMeter hold.
    if chime_mask_active && is_chime_dominated(&frame.power, frame.bin_hz) {
        if let Some(m) = meter.on_chime_dominated() {
            if *has_lock {
                *last_partial_spread_cents = m.spread_cents as f32;
                *last_decay_frozen = m.decay_frozen;
                return false;
            }
        }
        engine.release();
        clear_lock_fields(
            has_lock,
            last_matched_idx,
            last_dir,
            lock_hold_us,
            prelock_hold_us,
            prelock_idx,
            prelock_midi,
            prelock_cents,
            stiffness,
            last_freq_hz,
            last_target_hz,
            last_cents,
            last_confidence,
            last_midi,
            last_decay_frozen,
            last_partial_spread_cents,
        );
        *last_gate_state = 2;
        *last_reject_reason = 2;
        *last_signal_state = SIGNAL_MUTED;
        *emitted = EmittedDecision::Silent {
            signal_state: SIGNAL_MUTED,
        };
        return false;
    }

    let rms = frame.rms;
    let bleed = |hz| {
        *blank_rem_us > 0
            || (chime_mask_active && chorda::is_chime_freq(hz))
            || (cfg.route_is_speaker
                && ref_tail_rem_us > 0
                && reference > 1e-4
                && (ref_chord_tail_rem_us > 0
                    || TonusPipeline::matches_active_ref_tone(ref_tones, hz))
                && rms <= reference as f64)
    };
    let manual = usize::try_from(cfg.manual_string_index)
        .ok()
        .filter(|&i| i < n);
    // In fixed mode (no auto-capo), route guitar/bass tunings whose highest open
    // string fits comfortably inside 0..1500 Hz (max <= 350 Hz, covering standard E2..E4
    // and 7/8-string extended ranges) through the 12 kHz 2x-padded Bass FFT (df ~ 2.93 Hz)
    // so closely spaced low strings (e.g. E2 = 82.4 Hz & A2 = 110 Hz) never overlap in a
    // 2048-Hann mainlobe during unmuted arpeggios.
    let force_bass = !auto_capo && (eff_use_bass_band || (n > 0 && max_target <= 350.0));
    let use_bass_psd =
        force_bass && frame.use_bass_band && frame.bass_bin_hz > 0.0 && !engine.is_auto_capo();
    let (active_psd, active_inst_hz, active_df): (&[f64; 513], Option<&[f64; 513]>, f64) =
        if use_bass_psd {
            (&frame.bass_power, None, frame.bass_bin_hz)
        } else {
            (&frame.power, Some(&frame.inst_hz), frame.bin_hz)
        };

    // Pure-sine 50/60 Hz mains hum pre-rejection via chorda::harmonics::is_mains_hum
    // (preserves Baritone B1 = 61.7 Hz and weak-H1 B0 = 30.87 Hz via 2nd/3rd harmonics).
    // Prefer the narrower 12 kHz Bass FFT (df ~ 2.93 Hz) when available so 50 Hz's
    // Hann mainlobe skirt never leaks into the 100 Hz 2nd-harmonic probe bins.
    let (hum_psd, hum_inst_hz, hum_df): (&[f64; 513], Option<&[f64; 513]>, f64) =
        if frame.use_bass_band && frame.bass_bin_hz > 0.0 {
            (&frame.bass_power, None, frame.bass_bin_hz)
        } else {
            (active_psd, active_inst_hz, active_df)
        };
    if dominant_bin_is_mains_hum(hum_psd, hum_inst_hz, hum_df) {
        engine.release();
        meter.clear_lock();
        clear_lock_fields(
            has_lock,
            last_matched_idx,
            last_dir,
            lock_hold_us,
            prelock_hold_us,
            prelock_idx,
            prelock_midi,
            prelock_cents,
            stiffness,
            last_freq_hz,
            last_target_hz,
            last_cents,
            last_confidence,
            last_midi,
            last_decay_frozen,
            last_partial_spread_cents,
        );
        *last_gate_state = 8;
        *last_reject_reason = 8;
        *last_signal_state = SIGNAL_NOISE;
        *emitted = EmittedDecision::Silent {
            signal_state: SIGNAL_NOISE,
        };
        return false;
    }

    let decision = match &mut *engine {
        TunerEngine::Chromatic(c) => c.process_analyzed(
            frame,
            a4_hz,
            tol_cents,
            cfg.noise_gate_rms,
            chime_mask_active,
            bleed,
        ),
        TunerEngine::Guitar6Fixed(t) => {
            t.set_ignore_chime(chime_mask_active);
            if use_bass_psd {
                t.process(
                    Hop {
                        power: &frame.bass_power,
                        bin_hz: frame.bass_bin_hz,
                        rms: frame.rms,
                        targets_hz: std::array::from_fn(|i| targets[i]),
                        manual,
                        tolerance_cents: tol_cents,
                        noise_gate_rms: cfg.noise_gate_rms,
                    },
                    bleed,
                )
            } else {
                t.process_analyzed(
                    frame,
                    std::array::from_fn::<f64, 6, _>(|i| targets[i]),
                    manual,
                    tol_cents,
                    cfg.noise_gate_rms,
                    chime_mask_active,
                    bleed,
                )
            }
        }
        other => {
            macro_rules! run {
                ($t:ident) => {{
                    $t.set_ignore_chime(chime_mask_active);
                    if force_bass && frame.use_bass_band && frame.bass_bin_hz > 0.0 && !$t.is_auto_capo() {
                        $t.process(
                            Hop {
                                power: &frame.bass_power,
                                bin_hz: frame.bass_bin_hz,
                                rms: frame.rms,
                                targets_hz: std::array::from_fn(|i| targets[i]),
                                manual,
                                tolerance_cents: tol_cents,
                                noise_gate_rms: cfg.noise_gate_rms,
                            },
                            bleed,
                        )
                    } else {
                        $t.process_analyzed(
                            frame,
                            std::array::from_fn(|i| targets[i]),
                            manual,
                            tol_cents,
                            cfg.noise_gate_rms,
                            chime_mask_active,
                            bleed,
                        )
                    }
                }};
            }
            for_strings!(other, t => run!(t))
        }
    };

    *noise_floor_rms = engine.noise_floor_rms();
    let meas = engine.measurement();
    if let Some(m) = meas {
        *last_best_score = m.score;
        *last_n_harmonics = m.harmonics;
        *last_raw_confidence = m.confidence;
    }
    let raw = engine.pitch_hz();
    *last_raw_hz = raw.unwrap_or(0.0) as f32;

    // Track pre-lock pitch stability in parallel with Chorda's multi-hop acquisition
    // (!has_lock only; zero lag once locked) using unsmoothed engine.pitch_hz().
    if !*has_lock {
        if let Some(p) = raw.filter(|&p| p.is_finite() && p > 0.0) {
            let p_abs_c = 1200.0 * (p / 440.0).log2();
            if *prelock_idx == 1 && (p_abs_c - *prelock_cents).abs() <= PRELOCK_TOL_CENTS {
                *prelock_hold_us = prelock_hold_us.saturating_add(dt);
            } else {
                *prelock_idx = 1;
                *prelock_cents = p_abs_c;
                *prelock_hold_us = 0;
            }
        }
    }

    match decision {
        Decision::Silent => {
            meter.clear_lock();
            clear_lock_fields(
                has_lock,
                last_matched_idx,
                last_dir,
                lock_hold_us,
                prelock_hold_us,
                prelock_idx,
                prelock_midi,
                prelock_cents,
                stiffness,
                last_freq_hz,
                last_target_hz,
                last_cents,
                last_confidence,
                last_midi,
                last_decay_frozen,
                last_partial_spread_cents,
            );
            *last_gate_state = 1;
            *last_reject_reason = 1;
            *last_signal_state = SIGNAL_SILENT;
            *emitted = EmittedDecision::Silent {
                signal_state: SIGNAL_SILENT,
            };
            return false;
        }
        Decision::Muted => {
            meter.clear_lock();
            clear_lock_fields(
                has_lock,
                last_matched_idx,
                last_dir,
                lock_hold_us,
                prelock_hold_us,
                prelock_idx,
                prelock_midi,
                prelock_cents,
                stiffness,
                last_freq_hz,
                last_target_hz,
                last_cents,
                last_confidence,
                last_midi,
                last_decay_frozen,
                last_partial_spread_cents,
            );
            *last_gate_state = 2;
            *last_reject_reason = 2;
            *last_signal_state = SIGNAL_MUTED;
            *emitted = EmittedDecision::Silent {
                signal_state: SIGNAL_MUTED,
            };
            return false;
        }
        Decision::Noise => {
            meter.clear_lock();
            clear_lock_fields(
                has_lock,
                last_matched_idx,
                last_dir,
                lock_hold_us,
                prelock_hold_us,
                prelock_idx,
                prelock_midi,
                prelock_cents,
                stiffness,
                last_freq_hz,
                last_target_hz,
                last_cents,
                last_confidence,
                last_midi,
                last_decay_frozen,
                last_partial_spread_cents,
            );
            *last_gate_state = 8;
            *last_reject_reason = 8;
            *last_signal_state = SIGNAL_NOISE;
            *emitted = EmittedDecision::Silent {
                signal_state: SIGNAL_NOISE,
            };
            return false;
        }
        _ => {}
    }

    if auto_capo {
        let k = capo_code(engine, &cfg, capo_detect_mode);
        if k < 0 {
            meter.clear_lock();
            clear_lock_fields(
                has_lock,
                last_matched_idx,
                last_dir,
                lock_hold_us,
                prelock_hold_us,
                prelock_idx,
                prelock_midi,
                prelock_cents,
                stiffness,
                last_freq_hz,
                last_target_hz,
                last_cents,
                last_confidence,
                last_midi,
                last_decay_frozen,
                last_partial_spread_cents,
            );
            *last_gate_state = 10;
            *last_reject_reason = 10;
            *last_signal_state = SIGNAL_IDENTIFYING;
            *emitted = EmittedDecision::Identifying;
            return false;
        }
        if k != prior {
            meter.clear_tuned_mask();
            meter.clear_lock();
            clear_lock_fields(
                has_lock,
                last_matched_idx,
                last_dir,
                lock_hold_us,
                prelock_hold_us,
                prelock_idx,
                prelock_midi,
                prelock_cents,
                stiffness,
                last_freq_hz,
                last_target_hz,
                last_cents,
                last_confidence,
                last_midi,
                last_decay_frozen,
                last_partial_spread_cents,
            );
        }
        let scale = 2.0_f64.powf(k as f64 / 12.0);
        for target in &mut targets[..n] {
            *target *= scale;
        }
    }

    if decision == Decision::Identifying {
        if let Some(m) = meter.on_identifying() {
            if *has_lock {
                *last_partial_spread_cents = m.spread_cents as f32;
                *last_decay_frozen = m.decay_frozen;
                return false;
            }
        }
        // Preserve prelock_* while !has_lock so stability accumulates in parallel
        // with Chorda's multi-hop acquisition (zero extra serialized delay).
        let saved_prelock = (*prelock_hold_us, *prelock_idx, *prelock_midi, *prelock_cents);
        clear_lock_fields(
            has_lock,
            last_matched_idx,
            last_dir,
            lock_hold_us,
            prelock_hold_us,
            prelock_idx,
            prelock_midi,
            prelock_cents,
            stiffness,
            last_freq_hz,
            last_target_hz,
            last_cents,
            last_confidence,
            last_midi,
            last_decay_frozen,
            last_partial_spread_cents,
        );
        if raw.is_some() {
            (*prelock_hold_us, *prelock_idx, *prelock_midi, *prelock_cents) = saved_prelock;
        }
        *last_gate_state = 10;
        *last_reject_reason = 10;
        *last_signal_state = SIGNAL_IDENTIFYING;
        *emitted = EmittedDecision::Identifying;
        return false;
    }

    if let Decision::WrongString { target } = decision {
        let hz = raw.unwrap_or(0.0);
        let midi = if hz > 0.0 {
            (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32
        } else {
            0
        };
        let conf = if *last_raw_confidence > 0.0 {
            *last_raw_confidence
        } else {
            0.85
        };
        meter.clear_lock();
        clear_lock_fields(
            has_lock,
            last_matched_idx,
            last_dir,
            lock_hold_us,
            prelock_hold_us,
            prelock_idx,
            prelock_midi,
            prelock_cents,
            stiffness,
            last_freq_hz,
            last_target_hz,
            last_cents,
            last_confidence,
            last_midi,
            last_decay_frozen,
            last_partial_spread_cents,
        );
        *last_raw_hz = hz as f32;
        *last_raw_confidence = conf;
        *last_matched_idx = target as i32;
        *last_target_hz = targets[target] as f32;
        *last_midi = midi;
        *last_signal_state = SIGNAL_WRONG_STRING;
        *last_gate_state = 12;
        *last_reject_reason = 0;
        *emitted = EmittedDecision::WrongString {
            target_idx: target as i32,
            target_hz: targets[target] as f32,
            detected_hz: hz as f32,
            detected_midi: midi,
            confidence: conf,
        };
        return false;
    }

    let Decision::Locked {
        index,
        hz,
        cents: _,
        direction: _,
        acquired,
    } = decision
    else {
        unreachable!("only locked decisions remain");
    };

    // Post-decision pure-sine 50/60 Hz mains hum guard.
    if is_mains_hum(hum_psd, hum_df, hz)
        || raw.is_some_and(|r| is_mains_hum(hum_psd, hum_df, r))
    {
        engine.release();
        meter.clear_lock();
        clear_lock_fields(
            has_lock,
            last_matched_idx,
            last_dir,
            lock_hold_us,
            prelock_hold_us,
            prelock_idx,
            prelock_midi,
            prelock_cents,
            stiffness,
            last_freq_hz,
            last_target_hz,
            last_cents,
            last_confidence,
            last_midi,
            last_decay_frozen,
            last_partial_spread_cents,
        );
        *last_gate_state = 8;
        *last_reject_reason = 8;
        *last_signal_state = SIGNAL_NOISE;
        *emitted = EmittedDecision::Silent {
            signal_state: SIGNAL_NOISE,
        };
        return false;
    }

    let (idx, target, midi) = if is_chromatic {
        let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
        let target = midi_to_hz(midi, cfg.a4_milli_hz, cfg.temperament);
        (-1, target, midi)
    } else {
        let target = targets[index];
        let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
        (index as i32, target, midi)
    };

    if idx != *last_matched_idx {
        stiffness.reset();
    }
    let min_bin = if active_df > 0.0 && min_target.is_finite() {
        ((min_target * 0.72).max(20.0) / active_df).floor().max(3.0) as usize
    } else {
        3
    };
    // Run stiffness OLS across all steel/bass strings; below 35 Hz (A0/B0), bound
    // the correction to physical bass wire stiffness (sf >= 0.9995, ~-0.86c) so pink
    // noise and phone HPF rolloff cannot bias n=2..6 fits out to B ~ 0.00044 (-4.6c).
    let sf_raw = stiffness.destretch_pv(
        active_psd,
        active_inst_hz,
        active_df,
        hz,
        min_bin,
        true,
        use_bass_psd,
    );
    let stretch_factor = if hz < 35.0 { sf_raw.max(0.9995) } else { sf_raw };
    let hz = hz * stretch_factor;
    let raw_adj = raw.map(|r| r * stretch_factor);

    let instant_hz = raw_adj
        .filter(|&p| p.is_finite() && p > 0.0 && (p / hz).log2().abs() * 1200.0 < 50.0)
        .unwrap_or(hz);
    let instant_cents_raw = 1200.0 * (instant_hz / target).log2();
    let raw_cents = 1200.0 * (hz / target).log2();
    if !*has_lock && *prelock_hold_us < PRELOCK_HOLD_US {
        *last_gate_state = 10;
        *last_reject_reason = 10;
        *last_signal_state = SIGNAL_IDENTIFYING;
        *emitted = EmittedDecision::Identifying;
        return false;
    }

    // Guard against engine.pitch_hz() occasionally returning an octave-displaced raw
    // peak while Decision::Locked::hz stays on the matched target series.
    let instant_cents = instant_cents_raw;
    let conf = meas.map_or(
        if *last_raw_confidence > 0.0 {
            *last_raw_confidence
        } else {
            0.85
        },
        |m| m.confidence,
    );
    let harmonic_fit = meas.map_or(1.0, |m| m.harmonic_fit);
    let eff_acquired = acquired || !*has_lock;
    if eff_acquired {
        *lock_hold_us = 0;
    }
    let out = meter.update(MeterInput {
        raw_cents,
        instant_cents,
        rms: frame.rms,
        tolerance_cents: tol_cents,
        noise_gate_rms: cfg.noise_gate_rms,
        confidence: conf,
        harmonic_fit,
        string_index: (idx >= 0).then_some(idx as usize),
        string_count: if is_chromatic { 0 } else { n },
        chromatic_midi: is_chromatic.then_some(midi),
        acquired: eff_acquired,
    });

    let disp_cents = out.display_cents;
    let dir: u8 = if out.in_tune_confirmed || disp_cents.abs() <= tol_cents {
        3
    } else if disp_cents < 0.0 {
        1
    } else {
        2
    };
    let disp_hz = target * 2.0_f64.powf(disp_cents / 1200.0);

    *has_lock = true;
    *prelock_hold_us = 0;
    *prelock_idx = -1;
    *last_raw_confidence = conf;
    *last_partial_spread_cents = out.spread_cents as f32;
    *last_matched_idx = idx;
    *last_freq_hz = disp_hz as f32;
    *last_target_hz = target as f32;
    *last_cents = disp_cents as f32;
    *last_confidence = conf;
    *last_midi = midi;
    *last_dir = dir as u64;
    *last_signal_state = SIGNAL_PITCH;
    *last_decay_frozen = out.decay_frozen;
    *last_gate_state = 12;
    *last_reject_reason = 0;
    *lock_hold_us = lock_hold_us.saturating_add(dt);
    *emitted = EmittedDecision::Locked {
        idx,
        freq_hz: disp_hz as f32,
        target_hz: target as f32,
        cents: disp_cents as f32,
        confidence: conf,
        midi,
        dir,
        decay_frozen: out.decay_frozen,
    };
    sequencer.record_mic_observation(midi, conf, sample_rate);

    if cfg.sound_enabled && out.chime_triggered {
        synth.trigger_chime();
        // Spectral rejection is active by default (chime_blank_ms = 0); arm
        // deaf blanking whenever speaker clients explicitly request > 0 ms.
        if cfg.route_is_speaker && cfg.chime_blank_ms > 0 {
            *blank_rem_us = cfg.chime_blank_ms as u64 * 1000;
        }
        return true;
    }
    false
}

impl TonusPipeline {
    pub fn set_chorda(&mut self, enabled: bool) {
        self.capo_detect_mode = enabled;
        let floor = self.engine.noise_floor_rms();
        self.noise_floor_rms = floor;
        self.engine =
            TunerEngine::new_for_config(&self.cfg, floor, enabled, self.eff_use_bass_band);
        configure_frontend(
            &mut self.frontend,
            &self.cfg,
            enabled,
            self.eff_use_bass_band,
        );
        self.frontend.reset();
        self.meter.clear_tuned_mask();
        self.reset_lock();
    }

    /// Return `-2` when auto-capo is disabled or ineligible, `-1` while awaiting
    /// confirmation, or `0..=12` when a capo offset is confirmed.
    pub fn chorda_capo(&self) -> i32 {
        capo_code(&self.engine, &self.cfg, self.capo_detect_mode)
    }

    pub fn chorda_string_cents(&self, index: usize) -> Option<f64> {
        if !self.engine.is_auto_capo() || !supports_auto_capo(&self.cfg) {
            return None;
        }
        self.engine.string_cents(index)
    }

    /// Return the latest zero-alloc Auto Capo estimate mapped from Chorda's `CapoStatus`.
    #[inline]
    pub fn capo_estimate(&self) -> CapoEstimate {
        if !self.capo_detect_mode
            || !supports_auto_capo(&self.cfg)
            || self.engine.is_chromatic()
            || !self.engine.is_auto_capo()
        {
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
            if k == 0 {
                CAPO_STATE_NO_CAPO
            } else {
                CAPO_STATE_DETECTED
            }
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
        let floor = self.engine.noise_floor_rms();
        self.noise_floor_rms = floor;
        if !self
            .engine
            .matches_config(&self.cfg, enabled, self.eff_use_bass_band)
        {
            self.engine =
                TunerEngine::new_for_config(&self.cfg, floor, enabled, self.eff_use_bass_band);
        }
        configure_frontend(
            &mut self.frontend,
            &self.cfg,
            enabled,
            self.eff_use_bass_band,
        );
        self.meter.clear_tuned_mask();
        self.reset_lock();
    }

    /// Reset accumulated Auto Capo observations while preserving `capo_detect_mode`.
    pub fn reset_capo_detector(&mut self) {
        self.engine.reset_survey();
        self.meter.clear_tuned_mask();
        self.reset_lock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chorda_scan_gates_output_and_preserves_shift_when_selecting_a_string() {
        for (rate, instrument, notes) in [
            (96_000, 1, [28, 33, 38, 43]),
            (44_100, 2, [67, 60, 64, 69]),
        ] {
            let mut pipe = TonusPipeline::new(rate).unwrap();
            let mut cfg = RuntimeConfig {
                instrument,
                num_strings: 4,
                ..RuntimeConfig::default()
            };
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
                        let phase =
                            std::f64::consts::TAU * hz * (i + start) as f64 / rate as f64;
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
                let c = pipe.chorda_string_cents(i).unwrap();
                assert!(c.abs() < 5.0, "rate={rate} inst={instrument} i={i} cents={c:.3}");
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
        let mut fe = PcmFrontend::new(48_000.0);
        let mut captured = None;
        for i in 0..(48_000 / 8) {
            let s = 0.1 * (std::f32::consts::TAU * 110.0 * i as f32 / 48_000.0).sin();
            if let Some(frame) = fe.push_sample(s) {
                captured = Some(frame.clone());
            }
        }
        let frame = captured.expect("expected analyzed frame");
        let run_once = |pipe: &mut TonusPipeline, ref_env: f32| {
            guitar::run_chorda_hop(
                &frame,
                ref_env,
                frame.hop_dt_us,
                pipe.cfg,
                pipe.capo_detect_mode,
                pipe.sample_rate,
                pipe.eff_use_bass_band,
                &mut pipe.engine,
                &mut pipe.meter,
                &mut pipe.stiffness,
                &mut pipe.synth,
                &mut pipe.sequencer,
                &mut pipe.noise_floor_rms,
                &mut pipe.lock_hold_us,
                &mut pipe.prelock_hold_us,
                &mut pipe.prelock_idx,
                &mut pipe.prelock_midi,
                &mut pipe.prelock_cents,
                &mut pipe.blank_rem_us,
                &mut pipe.last_dir,
                &mut pipe.last_matched_idx,
                &mut pipe.last_freq_hz,
                &mut pipe.last_target_hz,
                &mut pipe.last_cents,
                &mut pipe.last_confidence,
                &mut pipe.last_midi,
                &mut pipe.last_signal_state,
                &mut pipe.last_decay_frozen,
                &mut pipe.has_lock,
                &mut pipe.emitted,
                &mut pipe.last_raw_hz,
                &mut pipe.last_raw_confidence,
                &mut pipe.last_partial_spread_cents,
                &mut pipe.last_gate_state,
                &mut pipe.last_reject_reason,
                &mut pipe.last_best_score,
                &mut pipe.last_n_harmonics,
                &mut pipe.last_chime_mask_active,
                pipe.ref_tail_rem_us,
                pipe.ref_chord_tail_rem_us,
                &pipe.ref_tones_cache[..pipe.ref_tones_cache_len],
            );
        };
        pipe.ref_tail_rem_us = 250_000;
        pipe.ref_chord_tail_rem_us = 300_000;
        for _ in 0..3 {
            run_once(&mut pipe, 0.2);
            assert_eq!(pipe.last_signal_state, SIGNAL_MUTED);
        }
        pipe.ref_tail_rem_us = 0;
        run_once(&mut pipe, 0.0);
        assert_eq!(pipe.last_signal_state, SIGNAL_IDENTIFYING);
    }
}
