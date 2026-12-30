//! Lock-free, zero-allocation real-time audio processing pipeline combining:
//! - Dual-band analyzer (full-rate 44.1/48 kHz or ÷2 decimated 96→48 kHz + ~12 kHz decimated bass band for B0 30.87 Hz)
//! - DC blocker + gentle Butterworth HPF (28 Hz guitar/chromatic, 22 Hz bass, 120 Hz ukulele; no 1100 Hz LPF blindfold)
//! - 5-layer `spectral_v2` pitch tracker (adaptive ambient/residual PSD + chime mask + SuperFlux onset +
//!   multi-hypothesis Bayesian harmonic log-likelihood + M=8 temporal tracker + Goertzel/Huber IRLS polish)
//! - Proved `tuner_state` state machine (hysteresis, chime blanking, decay freeze, auto/manual lock)
//! - Proved rational `metronome_clock` + pre-allocated `TonusSynth`

mod guitar;

use crate::biquad::{BassDecimator, Biquad, Butterworth4, DcBlocker};
use crate::capo_detect::{CapoDetector, CapoEstimate};
use crate::metronome::{MetroAdvancedConfig, MetroConfig, MetroEvent, MetronomeClock};
use crate::nsdf::NsdfDetector;
use crate::sequencer::{PatternSequencer, TrainerConfig, TrainerFrame};
use crate::spectral_v2::{
    polish_f0_goertzel_huber, AmbientNoiseModel, CandidateScore, HarmonicScorer, SuperFluxOnset,
    TemporalTracker, BASS_FFT_N, BASS_INIT_WIN_N, BASS_SHORT_N, BASS_WIN_N, FULL_FFT_N,
    FULL_SHORT_N, FULL_WIN_N, MAX_CANDS,
};
use crate::synth::{TonusSynth, MAX_VOICES};
use crate::tuner_state::{
    attack_skip_update, auto_match_allowed, chime_blank_update, chime_should_fire, decay_state,
    direction_hysteresis, display_deadband, dt_onset_step, onset_is_locked, PitchSmoother,
};
use tonus_theory::pitch::{midi_to_freq_hz, Temperament};

pub const MAX_STRINGS: usize = 12;
const FULL_RING_CAP: usize = 8192;
const BASS_RING_CAP: usize = 4096;
const ANALYSIS_48K_CAP: usize = 8192;
const CENTS_ZERO_OFFSET_CC: u64 = 50_000;
const DISPLAY_DEADBAND_CC: u64 = 50;
const PRO_DISPLAY_DEADBAND_CC: u64 = 35;
const DIRECTION_EXIT_HYST_CC: u64 = 200;
const ATTACK_SKIP_US: u64 = 55_000;
const ONSET_STABILITY_HOLD_US: u64 = 55_000;
const SWITCH_STABILITY_HOLD_US: u64 = 110_000;
const LOCKED_RANGE_SWITCH_HOLD_US: u64 = 380_000;
const DOWN_HARMONIC_SWITCH_HOLD_US: u64 = 480_000;
const CHIME_UNLATCH_HOLD_US: u64 = 180_000;
const AUTO_MATCH_SWITCH_HOLD_ONSET_US: u64 = 120_000;
const GAUGE_LOCK_RANGE_CENTS: f64 = 230.0;

#[inline]
fn register_effective_tol_cc(base_tol_cc: u64, f0_hz: f64) -> u64 {
    // Pro tight mode (<= ±2.0c) stays strictly flat across all strings.
    if base_tol_cc <= 200 || f0_hz <= 1.0 || f0_hz >= 110.0 {
        return base_tol_cc;
    }
    let base_c = (base_tol_cc as f64) * 0.01;
    let oct_below_a2 = (110.0 / f0_hz).log2().max(0.0);
    let cap_c = base_c.max(8.0);
    let eff_c = (base_c * (1.0 + 0.55 * oct_below_a2)).clamp(base_c, cap_c);
    (eff_c * 100.0).round() as u64
}

#[inline]
fn cycle_aware_enter_hold_us(target_hz: f64) -> u64 {
    ((16.0 * 1_000_000.0 / target_hz.max(20.0)).round() as u64).clamp(120_000, 260_000)
}
const NEIGHBOR_CLEAR_BAND_CENTS: f64 = 65.0;
const WRONG_STRING_MATCH_BAND_CENTS: f64 = 90.0;

pub const SIGNAL_IDLE: u8 = 0;
pub const SIGNAL_SILENT: u8 = 1;
pub const SIGNAL_MUTED: u8 = 2;
pub const SIGNAL_WEAK: u8 = 3;
pub const SIGNAL_NOISE: u8 = 4;
pub const SIGNAL_PITCH: u8 = 5;
pub const SIGNAL_IDENTIFYING: u8 = 6;
pub const SIGNAL_WRONG_STRING: u8 = 7;

#[derive(Clone, Copy, Debug)]
enum EmittedDecision {
    Silent { signal_state: u8 },
    Identifying,
    WrongString {
        target_idx: i32,
        target_hz: f32,
        detected_hz: f32,
        detected_midi: i32,
        confidence: f32,
    },
    Locked {
        idx: i32,
        freq_hz: f32,
        target_hz: f32,
        cents: f32,
        confidence: f32,
        midi: i32,
        dir: u8,
        decay_frozen: bool,
    },
}

enum AtomicStringMatch {
    Matched { idx: i32, target_hz: f64, cents: f64 },
    Identifying,
    WrongString { target_idx: i32, target_hz: f64 },
}

#[derive(Clone, Copy, Debug)]
pub struct AcousticProfile {
    pub min_freq_hz: f64,
    pub max_freq_hz: f64,
    pub high_pass_hz: f64,
    pub low_pass_hz: f64,
    pub decay_tail_ratio_bps: u64,
    pub decay_hold_us: u64,
    pub use_bass_band: bool,
}

pub fn acoustic_profile(instrument: u8, string_material: u8) -> AcousticProfile {
    match instrument {
        1 => AcousticProfile { // bass (incl. 5-string B0 = 30.87 Hz)
            min_freq_hz: 26.0,
            max_freq_hz: 320.0,
            high_pass_hz: 22.0,
            low_pass_hz: 480.0,
            decay_tail_ratio_bps: 1100,
            decay_hold_us: 1_500_000,
            use_bass_band: true,
        },
        2 => AcousticProfile { // ukulele (incl. Low-G G3 = 196 Hz flat tracking)
            min_freq_hz: 140.0,
            max_freq_hz: 980.0,
            high_pass_hz: 120.0,
            low_pass_hz: 1350.0,
            decay_tail_ratio_bps: 1100,
            decay_hold_us: 1_500_000,
            use_bass_band: false,
        },
        3 => AcousticProfile { // chromatic
            min_freq_hz: 26.0,
            max_freq_hz: 1200.0,
            high_pass_hz: 22.0,
            low_pass_hz: 1600.0,
            decay_tail_ratio_bps: 1100,
            decay_hold_us: 1_500_000,
            use_bass_band: false,
        },
        _ if string_material == 1 => AcousticProfile { // nylon guitar
            min_freq_hz: 52.0,
            max_freq_hz: 760.0,
            high_pass_hz: 44.0,
            low_pass_hz: 820.0,
            decay_tail_ratio_bps: 1100,
            decay_hold_us: 1_500_000,
            use_bass_band: false,
        },
        _ => AcousticProfile { // steel guitar (incl. 7/8-string down to F#1 = 46.25 Hz)
            min_freq_hz: 42.0,
            max_freq_hz: 780.0,
            high_pass_hz: 36.0,
            low_pass_hz: 1100.0,
            decay_tail_ratio_bps: 1100,
            decay_hold_us: 1_500_000,
            use_bass_band: false,
        },
    }
}

/// Resolve dynamic band bounds `(eff_min_hz, eff_max_hz, eff_hp_hz, use_bass_band, allow_bass_switch)`
/// from the active tuning's MIDI span. Standard 6-string guitar, 4/5/6-string bass, and standard/Low-G
/// ukulele retain exact bit-identical S1/S2 bounds; extended-range, drop, baritone, and high-register
/// instruments (e.g. A0 bass, 8-string Drop E, baritone ukulele D3, violin/mandolin E5) expand smoothly.
fn effective_band_bounds(profile: AcousticProfile, cfg: &RuntimeConfig) -> (f64, f64, f64, bool, bool) {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    // Chromatic mode covers A0 (27.50 Hz) through sharp/capoed E5+.
    if cfg.instrument == 3 || n == 0 {
        return (23.5, 1400.0, 20.0, false, true);
    }
    let min_midi = cfg.string_midis[..n].iter().copied().min().unwrap_or(40);
    let max_midi = cfg.string_midis[..n].iter().copied().max().unwrap_or(64);
    let lo_hz = midi_to_hz(min_midi, cfg.a4_milli_hz, cfg.temperament);
    let hi_hz = midi_to_hz(max_midi, cfg.a4_milli_hz, cfg.temperament);

    // Regression lock: bit-identical bounds for standard guitar and bass corpus presets.
    if cfg.instrument == 0 && min_midi >= 40 && max_midi <= 64 {
        return (profile.min_freq_hz.max(68.0), profile.max_freq_hz, 28.0, false, false);
    }
    if cfg.instrument == 1 && min_midi >= 23 && max_midi <= 43 {
        return (profile.min_freq_hz, profile.max_freq_hz, 22.0, true, false);
    }
    // Preserve 120 Hz HPF on standard High-G / Low-G ukulele.
    if cfg.instrument == 2 && min_midi >= 55 && max_midi <= 72 {
        return (profile.min_freq_hz, profile.max_freq_hz, 120.0, false, false);
    }

    let base_min_cap = if cfg.instrument == 0 && min_midi >= 40 {
        profile.min_freq_hz.max(68.0)
    } else {
        profile.min_freq_hz
    };
    let eff_min_hz = (lo_hz * 0.65).clamp(23.5, base_min_cap);
    let eff_max_hz = (hi_hz * 1.45).max(profile.max_freq_hz).min(1600.0);
    let eff_hp_hz = (eff_min_hz * 0.75).clamp(18.0, 110.0);
    let use_bass_band = max_midi <= 50;
    let allow_bass_switch = eff_min_hz < 70.0 && !use_bass_band;
    (eff_min_hz, eff_max_hz, eff_hp_hz, use_bass_band, allow_bass_switch)
}

#[derive(Clone, Copy, Debug)]
pub struct RuntimeConfig {
    pub a4_milli_hz: u32,
    pub tolerance_centi_cents: u32,
    pub chime_blank_ms: u32,
    pub noise_gate_rms: f32,
    pub manual_string_index: i32,
    pub instrument: u8,
    pub string_material: u8,
    pub temperament: u8,
    pub accidental_pref: u8,
    pub sound_enabled: bool,
    pub route_is_speaker: bool,
    pub num_strings: u8,
    pub string_midis: [i32; MAX_STRINGS],
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        let mut string_midis = [0i32; MAX_STRINGS];
        let std_guitar = [40, 45, 50, 55, 59, 64];
        string_midis[..6].copy_from_slice(&std_guitar);
        Self {
            a4_milli_hz: 440_000,
            tolerance_centi_cents: 400,
            chime_blank_ms: 900,
            noise_gate_rms: 0.0040,
            manual_string_index: -1,
            instrument: 0,
            string_material: 0,
            temperament: 0,
            accidental_pref: 0,
            sound_enabled: true,
            route_is_speaker: true,
            num_strings: 6,
            string_midis,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TunerFrame {
    pub frame_index: u64,
    pub frequency_hz: f32,
    pub target_frequency_hz: f32,
    pub cents: f32,
    pub confidence: f32,
    pub rms: f32,
    pub db: f32,
    pub detected_midi: i32,
    pub matched_string_index: i32,
    pub signal_state: u8, // 0=idle, 1=silent, 2=muted, 3=weak, 4=noise, 5=pitch
    pub direction: u8,    // 0=none, 1=low, 2=high, 3=perfect
    pub in_tune: bool,
    pub chime_triggered: bool,
    pub mic_blank_active: bool,
    pub decay_frozen: bool,
    pub metro_beat_index: u8,
    pub metro_sub_index: u8,
    pub metro_bar_count: u64,
    pub metro_bpm_milli: u32,
    pub metro_event_flags: u8,
    pub metro_phase_q16: u16,
}

/// Real-time diagnostic snapshot exposed via `tonus_engine_get_debug_info` (0-alloc, 0-lock).
/// Internal v2 spectral fields (`h1_hz` .. `onset_fired`) are logged by `tonus-cli replay-debug`
/// without altering the stable C-ABI `TonusDebugInfo` struct layout.
#[derive(Clone, Copy, Debug, Default)]
pub struct TunerDebugInfo {
    pub raw_hz: f32,
    pub smoothed_hz: f32,
    pub raw_confidence: f32,
    pub env_fast_rms: f32,
    pub env_slow_rms: f32,
    pub noise_floor_rms: f32,
    pub inharmonicity_b: f32,
    pub gate_state: u8,    // 0=idle,1=silent,2=chime_blank,3=attack_skip,4=tail_rearm,5=below_snr_acquire,6=below_snr_update,7=window_warming,8=nsdf_no_pitch,9=harmonic_rejected,10=smoother_warmup,11=decay_hold,12=locked_pitch
    pub reject_reason: u8, // 0=none,1=below_noise_gate,2=chime_blank,3=attack_skip,4=tail_rearm_latched,5=below_snr_acquire,6=below_snr_update,7=window_warming,8=nsdf_no_pitch,9=harmonic_comb_or_hum,10=smoother_warmup,11=decay_frozen,12=decay_expired
    pub hop_ran: u8,
    pub _pad0: u8,
    pub h1_hz: f32,
    pub partial_spread_cents: f32,
    pub flux: f32,
    pub best_score: f32,
    pub n_harmonics: u8,
    pub chime_mask_active: u8,
    pub onset_fired: u8,
}

#[inline]
fn midi_to_hz(midi: i32, a4_milli_hz: u32, temperament: u8) -> f64 {
    midi_to_freq_hz(midi, a4_milli_hz, Temperament::from_u8(temperament))
}

#[inline]
fn rms_to_db(rms: f32) -> f32 {
    if rms <= 1e-5 { -80.0 } else { (20.0 * rms.log10()).clamp(-80.0, 0.0) }
}

/// Complete real-time DSP + metronome + synth pipeline with 0 heap allocations in `process_block`.
pub struct TonusPipeline {
    guitar: Option<chorda::Tracker>,
    chorda_scan: Option<guitar::Scan>,
    sample_rate: u32,
    cfg: RuntimeConfig,
    profile: AcousticProfile,
    eff_min_freq_hz: f64,
    eff_max_freq_hz: f64,
    eff_high_pass_hz: f64,
    eff_use_bass_band: bool,
    allow_bass_band_switch: bool,
    dc_blocker: DcBlocker,
    hp: Biquad,
    decimator: BassDecimator,
    full_ring: Vec<f32>,
    full_head: usize,
    full_filled: usize,
    full_scratch: Vec<f32>,
    sr96_decim_lp: Butterworth4,
    sr96_phase: usize,
    ring_48k: Vec<f32>,
    ring_48k_head: usize,
    ring_48k_filled: usize,
    bass_ring: Vec<f32>,
    bass_head: usize,
    bass_filled: usize,
    bass_scratch: Vec<f32>,
    nsdf_full: NsdfDetector,
    nsdf_bass: NsdfDetector,
    noise_full: AmbientNoiseModel,
    noise_bass: AmbientNoiseModel,
    onset_full: SuperFluxOnset,
    onset_bass: SuperFluxOnset,
    tracker: TemporalTracker,
    scored_buf: [CandidateScore; MAX_CANDS],
    bass_scored_buf: [CandidateScore; MAX_CANDS],
    smoother: PitchSmoother,
    metro: MetronomeClock,
    sequencer: PatternSequencer,
    synth: TonusSynth,
    metro_events: [MetroEvent; 32],
    // State machine timers (microseconds) & dt-invariant envelopes
    frame_index: u64,
    hop_accum_frames: usize,
    alpha_fast: f64,
    alpha_slow: f64,
    env_fast_sq: f64,
    env_slow_sq: f64,
    noise_floor_rms: f32,
    peak_rms: f32,
    damped_rem_us: u64,
    attack_skip_rem_us: u64,
    attack_cooldown_rem_us: u64,
    in_tune_accum_us: u64,
    out_of_tune_accum_us: u64,
    lock_hold_us: u64,
    chime_cooldown_rem_us: u64,
    blank_rem_us: u64,
    decay_elapsed_us: u64,
    switch_accum_us: u64,
    tail_rearm_required: bool,
    pending_onset: bool,
    settle_hops: u32,
    quiet_hops: u32,
    no_match_hops: u32,
    flux_ring: [f32; 3],
    flux_ring_idx: usize,
    prev_raw_hz: Option<f64>,
    stability_hz: Option<f64>,
    stability_accum_us: u64,
    b_ema: f64,
    b_ema_valid: bool,
    b_frozen: bool,
    already_chimed: bool,
    chimed_mask: u16,
    last_dir: u64,
    last_matched_idx: i32,
    last_display_cents_signed_cc: u64,
    last_freq_hz: f32,
    last_target_hz: f32,
    last_cents: f32,
    last_confidence: f32,
    last_midi: i32,
    last_signal_state: u8,
    last_decay_frozen: bool,
    has_lock: bool,
    confirmed_in_tune: bool,
    was_blanked: bool,
    residual_active: bool,
    emitted: EmittedDecision,
    // Read-only diagnostic telemetry state (0-alloc)
    last_raw_hz: f32,
    last_raw_confidence: f32,
    last_gate_state: u8,
    last_reject_reason: u8,
    last_hop_ran: bool,
    last_h1_hz: f32,
    last_partial_spread_cents: f32,
    last_flux: f32,
    last_best_score: f32,
    last_n_harmonics: u8,
    last_chime_mask_active: bool,
    last_onset_fired: bool,
    // Route-aware in-graph crosstalk / self-echo suppression telemetry (0-alloc)
    echo_gain_est: f32,
    ref_tail_rem_us: u64,
    ref_chord_tail_rem_us: u64,
    click_tail_rem_us: u64,
    ref_rms_ring: [f32; 16],
    ref_rms_ring_idx: usize,
    ref_rms_hop_peak: f32,
    ref_tones_cache: [(f64, f32); MAX_VOICES],
    ref_tones_cache_len: usize,
    capo_detector: CapoDetector,
}

impl TonusPipeline {
    /// Opt in to independent six-string tracking; other presets retain their native path.
    pub fn new_with_guitar_tracker(sample_rate: u32) -> Result<Self, &'static str> {
        let mut pipe = Self::new(sample_rate)?;
        pipe.guitar = Some(chorda::Tracker::new(pipe.noise_floor_rms));
        Ok(pipe)
    }

    pub fn new(sample_rate: u32) -> Result<Self, &'static str> {
        if !matches!(sample_rate, 44_100 | 48_000 | 96_000) {
            return Err("unsupported sample rate (expected 44100, 48000, or 96000)");
        }
        let cfg = RuntimeConfig::default();
        let profile = acoustic_profile(cfg.instrument, cfg.string_material);
        let (eff_min_freq_hz, eff_max_freq_hz, eff_high_pass_hz, eff_use_bass_band, allow_bass_band_switch) =
            effective_band_bounds(profile, &cfg);
        let sr_f = sample_rate as f64;
        let alpha_fast = 1.0 - (-1.0 / (sr_f * 0.006)).exp();
        let alpha_slow = 1.0 - (-1.0 / (sr_f * 0.045)).exp();
        let init_floor = 0.0012;
        let mut decimator = BassDecimator::new(sample_rate);
        decimator.set_hpf_hz(if eff_min_freq_hz < 32.0 { 16.0 } else { 22.0 });
        Ok(Self {
            guitar: None,
            chorda_scan: None,
            sample_rate,
            cfg,
            profile,
            eff_min_freq_hz,
            eff_max_freq_hz,
            eff_high_pass_hz,
            eff_use_bass_band,
            allow_bass_band_switch,
            dc_blocker: DcBlocker::new(sr_f),
            hp: Biquad::butterworth_hp2(sr_f, eff_high_pass_hz),
            decimator,
            full_ring: vec![0.0; FULL_RING_CAP],
            full_head: 0,
            full_filled: 0,
            full_scratch: vec![0.0; FULL_WIN_N],
            sr96_decim_lp: Butterworth4::lowpass(sr_f, 12_000.0),
            sr96_phase: 0,
            ring_48k: vec![0.0; if sample_rate == 96_000 { ANALYSIS_48K_CAP } else { 0 }],
            ring_48k_head: 0,
            ring_48k_filled: 0,
            bass_ring: vec![0.0; BASS_RING_CAP],
            bass_head: 0,
            bass_filled: 0,
            bass_scratch: vec![0.0; BASS_WIN_N],
            nsdf_full: NsdfDetector::new(FULL_WIN_N),
            nsdf_bass: NsdfDetector::new(BASS_INIT_WIN_N),
            noise_full: AmbientNoiseModel::new(FULL_WIN_N),
            noise_bass: AmbientNoiseModel::new(BASS_WIN_N),
            onset_full: SuperFluxOnset::new(FULL_SHORT_N),
            onset_bass: SuperFluxOnset::new(BASS_SHORT_N),
            tracker: TemporalTracker::new(),
            scored_buf: [CandidateScore::default(); MAX_CANDS],
            bass_scored_buf: [CandidateScore::default(); MAX_CANDS],
            smoother: PitchSmoother::new(),
            metro: MetronomeClock::new(sample_rate),
            sequencer: PatternSequencer::new(),
            synth: TonusSynth::new(sample_rate),
            metro_events: [MetroEvent {
                offset_frames: 0,
                beat_index: 0,
                sub_index: 0,
                bar_count: 0,
                accent: 0,
                is_sub: false,
                lane: 0,
                is_gap: false,
            }; 32],
            frame_index: 0,
            hop_accum_frames: 0,
            alpha_fast,
            alpha_slow,
            env_fast_sq: 0.0,
            env_slow_sq: 0.0,
            noise_floor_rms: init_floor,
            peak_rms: 0.0,
            damped_rem_us: 0,
            attack_skip_rem_us: 0,
            attack_cooldown_rem_us: 0,
            in_tune_accum_us: 0,
            out_of_tune_accum_us: 0,
            lock_hold_us: 0,
            chime_cooldown_rem_us: 0,
            blank_rem_us: 0,
            decay_elapsed_us: 0,
            switch_accum_us: 0,
            tail_rearm_required: false,
            pending_onset: false,
            settle_hops: 0,
            quiet_hops: 0,
            no_match_hops: 0,
            flux_ring: [0.0; 3],
            flux_ring_idx: 0,
            prev_raw_hz: None,
            stability_hz: None,
            stability_accum_us: 0,
            b_ema: 0.0,
            b_ema_valid: false,
            b_frozen: false,
            already_chimed: false,
            chimed_mask: 0,
            last_dir: 0,
            last_matched_idx: -1,
            last_display_cents_signed_cc: CENTS_ZERO_OFFSET_CC,
            last_freq_hz: 0.0,
            last_target_hz: 0.0,
            last_cents: 0.0,
            last_confidence: 0.0,
            last_midi: 0,
            last_signal_state: SIGNAL_SILENT,
            last_decay_frozen: false,
            has_lock: false,
            confirmed_in_tune: false,
            was_blanked: false,
            residual_active: false,
            emitted: EmittedDecision::Silent { signal_state: SIGNAL_SILENT },
            last_raw_hz: 0.0,
            last_raw_confidence: 0.0,
            last_gate_state: 0,
            last_reject_reason: 0,
            last_hop_ran: false,
            last_h1_hz: 0.0,
            last_partial_spread_cents: 0.0,
            last_flux: 0.0,
            last_best_score: 0.0,
            last_n_harmonics: 0,
            last_chime_mask_active: false,
            last_onset_fired: false,
            echo_gain_est: 0.65,
            ref_tail_rem_us: 0,
            ref_chord_tail_rem_us: 0,
            click_tail_rem_us: 0,
            ref_rms_ring: [0.0; 16],
            ref_rms_ring_idx: 0,
            ref_rms_hop_peak: 0.0,
            ref_tones_cache: [(0.0, 0.0); MAX_VOICES],
            ref_tones_cache_len: 0,
            capo_detector: CapoDetector::new(),
        })
    }

    /// Return the latest internal DSP diagnostics without modifying state (0-alloc, 0-lock).
    #[inline]
    pub fn debug_info(&self) -> TunerDebugInfo {
        TunerDebugInfo {
            raw_hz: self.last_raw_hz,
            smoothed_hz: if self.has_lock { self.last_freq_hz } else { 0.0 },
            raw_confidence: self.last_raw_confidence,
            env_fast_rms: self.env_fast_sq.max(0.0).sqrt() as f32,
            env_slow_rms: self.env_slow_sq.max(0.0).sqrt() as f32,
            noise_floor_rms: self.noise_floor_rms,
            inharmonicity_b: if self.b_ema_valid { self.b_ema as f32 } else { 0.0 },
            gate_state: self.last_gate_state,
            reject_reason: self.last_reject_reason,
            hop_ran: self.last_hop_ran as u8,
            _pad0: 0,
            h1_hz: self.last_h1_hz,
            partial_spread_cents: self.last_partial_spread_cents,
            flux: self.last_flux,
            best_score: self.last_best_score,
            n_harmonics: self.last_n_harmonics,
            chime_mask_active: self.last_chime_mask_active as u8,
            onset_fired: self.last_onset_fired as u8,
        }
    }

    /// Return the latest zero-alloc Auto Capo estimate without modifying DSP state.
    #[inline]
    pub fn capo_estimate(&self) -> CapoEstimate {
        self.capo_detector.estimate()
    }

    /// Enable/disable explicit Auto Capo detection mode (clears stale clusters on enable).
    #[inline]
    pub fn set_capo_detect_mode(&mut self, enabled: bool) {
        self.capo_detector.set_detect_mode(enabled);
    }

    /// Clear accumulated Auto Capo pitch clusters while preserving the active detect mode flag.
    #[inline]
    pub fn reset_capo_detector(&mut self) {
        self.capo_detector.reset();
    }

    pub fn set_config(&mut self, cfg: RuntimeConfig) {
        let profile_changed = cfg.instrument != self.cfg.instrument || cfg.string_material != self.cfg.string_material;
        let new_profile = acoustic_profile(cfg.instrument, cfg.string_material);
        let (new_min_freq, new_max_freq, new_hp_hz, new_use_bass, new_allow_bass) =
            effective_band_bounds(new_profile, &cfg);
        let hpf_changed = (new_hp_hz - self.eff_high_pass_hz).abs() > 0.5;
        let band_changed = new_use_bass != self.eff_use_bass_band;
        let capo_tuning_changed = profile_changed
            || hpf_changed
            || band_changed
            || cfg.a4_milli_hz != self.cfg.a4_milli_hz
            || cfg.temperament != self.cfg.temperament
            || cfg.num_strings != self.cfg.num_strings
            || cfg.string_midis != self.cfg.string_midis;
        let tuning_changed = capo_tuning_changed
            || cfg.tolerance_centi_cents != self.cfg.tolerance_centi_cents;
        if let Some(tracker) = &mut self.guitar {
            if tuning_changed || cfg.manual_string_index != self.cfg.manual_string_index {
                *tracker = chorda::Tracker::new(self.noise_floor_rms);
                self.blank_rem_us = 0;
                self.full_filled = 0;
                self.ring_48k_filled = 0;
                self.reset_lock();
            }
        }
        self.cfg = cfg;
        self.eff_min_freq_hz = new_min_freq;
        self.eff_max_freq_hz = new_max_freq;
        self.eff_high_pass_hz = new_hp_hz;
        self.eff_use_bass_band = new_use_bass;
        self.allow_bass_band_switch = new_allow_bass;
        if tuning_changed {
            self.chimed_mask = 0;
            self.already_chimed = false;
            self.out_of_tune_accum_us = 0;
        }
        if capo_tuning_changed {
            self.capo_detector.reset();
            if self.chorda_scan.is_some() {
                self.set_chorda(true);
            }
        }
        if profile_changed || hpf_changed || band_changed {
            self.profile = new_profile;
            self.hp = Biquad::butterworth_hp2(self.sample_rate as f64, self.eff_high_pass_hz);
            self.decimator.reset();
            self.decimator.set_hpf_hz(if self.eff_min_freq_hz < 32.0 { 16.0 } else { 22.0 });
            self.sr96_decim_lp.reset();
            self.sr96_phase = 0;
            self.noise_full.reset();
            self.noise_bass.reset();
            self.residual_active = false;
            self.onset_full.reset();
            self.onset_bass.reset();
            self.tracker.reset();
            self.smoother.reset();
            self.pending_onset = false;
            self.settle_hops = 0;
            self.quiet_hops = 0;
            self.no_match_hops = 0;
            self.flux_ring = [0.0; 3];
            self.flux_ring_idx = 0;
            self.prev_raw_hz = None;
            self.stability_hz = None;
            self.stability_accum_us = 0;
            self.tail_rearm_required = false;
            self.attack_skip_rem_us = 0;
            self.attack_cooldown_rem_us = 0;
            self.reset_lock();
        }
    }

    pub fn configure_metro(&mut self, cfg: MetroConfig) {
        self.metro.configure(cfg);
    }

    pub fn configure_metro_advanced(&mut self, cfg: MetroAdvancedConfig) {
        self.metro.configure_advanced(cfg);
    }

    pub fn metro_transport(&mut self, cmd: u8) {
        self.metro.transport(cmd);
    }

    pub fn trigger_pluck(&mut self, freq_hz: f64, material: u8) {
        self.synth.trigger_pluck(freq_hz, material);
    }

    /// Resolve a MIDI note number using the active `a4_milli_hz` and `temperament` config.
    pub fn resolve_midi_hz(&self, midi: i32) -> f64 {
        tonus_theory::pitch::midi_to_freq_hz(
            midi,
            self.cfg.a4_milli_hz,
            tonus_theory::pitch::Temperament::from_u8(self.cfg.temperament),
        )
    }

    /// Trigger a plucked note by MIDI number, honoring `cfg.a4_milli_hz` and `cfg.temperament`.
    pub fn trigger_pluck_midi(&mut self, midi: i32, material: u8, velocity: f32) {
        let hz = self.resolve_midi_hz(midi);
        self.synth.trigger_pluck_ex(hz, midi, material, velocity);
    }

    /// Set independent guitar, metronome, and chime bus gains (`0.0..=1.5`).
    pub fn set_mix(&mut self, guitar_gain: f32, metro_gain: f32, chime_gain: f32) {
        self.synth.set_mix(guitar_gain, metro_gain, chime_gain);
    }

    #[inline]
    pub fn mix(&self) -> (f32, f32, f32) {
        self.synth.mix()
    }

    /// Install a decoded `.tnbank` sample bank off the RT render thread.
    pub fn set_sample_bank(&mut self, bank: std::sync::Arc<crate::synth_bank::SampleBank>) {
        self.synth.set_sample_bank(bank);
    }

    /// Swap in a decoded `.tnbank` sample bank, returning the previous bank for off-RT drop.
    pub fn replace_sample_bank(
        &mut self,
        bank: std::sync::Arc<crate::synth_bank::SampleBank>,
    ) -> Option<std::sync::Arc<crate::synth_bank::SampleBank>> {
        self.synth.replace_sample_bank(bank)
    }

    #[inline]
    pub fn has_sample_bank(&self, material: u8) -> bool {
        self.synth.has_sample_bank(material)
    }

    /// Schedule a sample-accurate chord strum / arpeggio using active A4 & temperament config.
    pub fn trigger_chord(
        &mut self,
        midis: &[i32],
        direction: u8,
        velocity: f32,
        spread_ms: f32,
        material: u8,
        damp_prev: bool,
    ) {
        self.synth.trigger_chord(
            midis,
            direction,
            velocity,
            spread_ms,
            material,
            damp_prev,
            self.cfg.a4_milli_hz,
            self.cfg.temperament,
        );
    }

    /// Smoothly damp all ringing strings over `fade_ms` milliseconds.
    pub fn stop_strings(&mut self, fade_ms: f32) {
        self.synth.stop_strings(fade_ms);
    }

    pub fn trigger_chuck(&mut self) {
        self.synth.trigger_chuck();
    }

    pub fn trigger_string_pluck(&mut self, midi: i32, string_index: i8, material: u8, velocity: f32) {
        let hz = self.resolve_midi_hz(midi);
        self.synth.trigger_string_pluck(hz, midi, string_index, material, velocity);
    }

    pub fn configure_trainer(&mut self, cfg: TrainerConfig) {
        self.sequencer.configure(cfg);
        if cfg.mode != 0 {
            let mc = self.sequencer.build_metro_config(self.metro.voice());
            self.metro.configure(mc);
        }
    }

    pub fn trainer_transport(&mut self, cmd: u8) {
        match cmd {
            0 => {
                if self.sequencer.mode() == 0 {
                    return;
                }
                self.sequencer.transport(0, &mut self.synth);
                self.metro.configure_advanced(MetroAdvancedConfig::default());
                self.metro.transport(2);
                let mc = self.sequencer.build_metro_config(self.metro.voice());
                self.metro.configure(mc);
                self.metro.transport(0);
            }
            1 => {
                self.sequencer.transport(1, &mut self.synth);
                self.metro.transport(1);
            }
            2 => {
                self.sequencer.transport(2, &mut self.synth);
                self.metro.transport(2);
            }
            3 => {
                if self.sequencer.is_playing() {
                    self.sequencer.transport(3, &mut self.synth);
                    self.metro.transport(1);
                }
            }
            4 => {
                if self.sequencer.is_paused() {
                    self.sequencer.transport(4, &mut self.synth);
                    self.metro.transport(0);
                }
            }
            _ => {}
        }
    }

    pub fn trainer_frame(&self) -> TrainerFrame {
        self.sequencer.snapshot(&self.synth)
    }

    #[inline]
    fn is_string_chimed(&self, idx: i32) -> bool {
        if idx >= 0 && (idx as usize) < MAX_STRINGS {
            (self.chimed_mask & (1u16 << (idx as u32))) != 0
        } else {
            self.already_chimed
        }
    }

    #[inline]
    fn set_string_chimed(&mut self, idx: i32, chimed: bool) {
        if idx >= 0 && (idx as usize) < MAX_STRINGS {
            let bit = 1u16 << (idx as u32);
            if chimed {
                self.chimed_mask |= bit;
            } else {
                self.chimed_mask &= !bit;
            }
        }
        self.already_chimed = chimed;
    }

    fn commit_silent(&mut self, signal_state: u8) {
        self.last_signal_state = signal_state;
        self.last_decay_frozen = false;
        self.emitted = EmittedDecision::Silent { signal_state };
    }

    fn commit_identifying(&mut self) {
        self.confirmed_in_tune = false;
        self.in_tune_accum_us = 0;
        self.already_chimed = false;
        self.last_dir = 0;
        self.last_decay_frozen = false;
        self.last_signal_state = SIGNAL_IDENTIFYING;
        self.emitted = EmittedDecision::Identifying;
    }

    fn reset_lock(&mut self) {
        self.has_lock = false;
        self.confirmed_in_tune = false;
        self.no_match_hops = 0;
        self.last_matched_idx = -1;
        self.last_dir = 0;
        self.in_tune_accum_us = 0;
        self.out_of_tune_accum_us = 0;
        self.lock_hold_us = 0;
        self.already_chimed = false;
        self.decay_elapsed_us = 0;
        self.damped_rem_us = 0;
        self.peak_rms = 0.0;
        self.switch_accum_us = 0;
        self.b_ema = 0.0;
        self.b_ema_valid = false;
        self.b_frozen = false;
        self.last_display_cents_signed_cc = CENTS_ZERO_OFFSET_CC;
        self.last_freq_hz = 0.0;
        self.last_target_hz = 0.0;
        self.last_cents = 0.0;
        self.last_confidence = 0.0;
        self.last_midi = 0;
        self.last_signal_state = SIGNAL_SILENT;
        self.last_decay_frozen = false;
        self.emitted = EmittedDecision::Silent { signal_state: SIGNAL_SILENT };
    }

    /// Re-acquire fresh pitch evidence after speaker chime blanking ends while keeping
    /// `already_chimed` and `chime_cooldown_rem_us` intact so the chime never double-rings.
    fn reset_after_blanking(&mut self) {
        if let Some(tracker) = &mut self.guitar {
            tracker.release();
        }
        self.has_lock = false;
        self.confirmed_in_tune = false;
        self.no_match_hops = 0;
        self.last_matched_idx = -1;
        self.last_dir = 0;
        self.in_tune_accum_us = 0;
        self.decay_elapsed_us = 0;
        self.switch_accum_us = 0;
        self.pending_onset = false;
        self.prev_raw_hz = None;
        self.stability_hz = None;
        self.stability_accum_us = 0;
        self.b_ema = 0.0;
        self.b_ema_valid = false;
        self.b_frozen = false;
        self.last_display_cents_signed_cc = CENTS_ZERO_OFFSET_CC;
        self.last_freq_hz = 0.0;
        self.last_target_hz = 0.0;
        self.last_cents = 0.0;
        self.last_confidence = 0.0;
        self.last_midi = 0;
        self.last_signal_state = SIGNAL_SILENT;
        self.last_decay_frozen = false;
        self.emitted = EmittedDecision::Silent { signal_state: SIGNAL_SILENT };
        self.tracker.reset();
        self.smoother.reset();
    }

    fn copy_ring_tail(ring: &[f32], head: usize, dst: &mut [f32]) {
        let cap = ring.len();
        let len = dst.len();
        let start = (head + cap - len) % cap;
        let first = (cap - start).min(len);
        dst[..first].copy_from_slice(&ring[start..start + first]);
        if first < len {
            dst[first..].copy_from_slice(&ring[..len - first]);
        }
    }

    /// Maximum cents excursion from `prev_idx` kept locked without a fresh onset.
    /// Clamps `GAUGE_LOCK_RANGE_CENTS` strictly below the nearest neighboring string on the
    /// same side so narrow-interval tunings (ukulele G4-A4, DADGAD G3-A3 at 200c) never swallow
    /// an in-tune neighbor string.
    fn locked_gauge_hold_radius_cents(&self, prev_idx: usize, candidate_hz: f64, a4_milli_hz: u32) -> f64 {
        let n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
        if prev_idx >= n || n <= 1 || candidate_hz <= 0.0 {
            return GAUGE_LOCK_RANGE_CENTS;
        }
        let temp = self.cfg.temperament;
        let prev_hz = midi_to_hz(self.cfg.string_midis[prev_idx], a4_milli_hz, temp);
        let dir = candidate_hz >= prev_hz;
        let mut min_gap = f64::INFINITY;
        for j in 0..n {
            if j == prev_idx {
                continue;
            }
            let other_hz = midi_to_hz(self.cfg.string_midis[j], a4_milli_hz, temp);
            if other_hz == prev_hz {
                continue;
            }
            if (other_hz > prev_hz) == dir {
                let gap = (1200.0 * (other_hz / prev_hz).log2()).abs();
                if gap < min_gap {
                    min_gap = gap;
                }
            }
        }
        if min_gap.is_finite() {
            GAUGE_LOCK_RANGE_CENTS.min((min_gap - NEIGHBOR_CLEAR_BAND_CENTS).max(0.0))
        } else {
            GAUGE_LOCK_RANGE_CENTS
        }
    }

    #[cfg(test)]
    fn match_string(&mut self, freq_hz: f64, a4_milli_hz: u32, dt_us: u64, fresh_onset_lock: bool) -> (i32, f64, f64) {
        let a4_hz = (a4_milli_hz as f64) * 0.001;
        let temp = self.cfg.temperament;
        let n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
        if n == 0 || self.cfg.instrument == 3 {
            let midi_f = 69.0 + 12.0 * (freq_hz / a4_hz).log2();
            let nearest = midi_f.round() as i32;
            let target = midi_to_hz(nearest, a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            return (-1, target, cents);
        }

        // Manual lock
        if self.cfg.manual_string_index >= 0 && (self.cfg.manual_string_index as usize) < n {
            let idx = self.cfg.manual_string_index as usize;
            let target = midi_to_hz(self.cfg.string_midis[idx], a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            return (idx as i32, target, cents);
        }

        // Auto match closest string within asymmetric tuning bands
        // Tie-breaking helper for unison pairs (e.g. 12-str B3/B3, E4/E4, mandolin, balalaika):
        // prefers an un-chimed unison partner on fresh acquisition/onset while holding steady
        // on the currently locked peg during sustain so the needle never flickers after chiming.
        let mut best_idx = 0usize;
        let mut best_abs = f64::INFINITY;
        let mut best_cents = 0.0_f64;
        let mut best_target = 0.0_f64;
        let last_idx = self.last_matched_idx;
        let has_lock = self.has_lock;
        for i in 0..n {
            let target = midi_to_hz(self.cfg.string_midis[i], a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            let abs_c = cents.abs();
            let better = abs_c + 1e-9 < best_abs
                || ((abs_c - best_abs).abs() <= 1e-9
                    && self.should_replace_unison_tie(best_idx, i, last_idx, has_lock, fresh_onset_lock));
            if better {
                best_abs = abs_c;
                best_idx = i;
                best_cents = cents;
                best_target = target;
            }
        }
        let same = best_idx as i32 == self.last_matched_idx;
        if same {
            self.switch_accum_us = 0;
        } else if !fresh_onset_lock
            && self.has_lock
            && self.last_matched_idx >= 0
            && (self.last_matched_idx as usize) < n
        {
            // Keep the displayed target note locked while pitch remains inside the dynamic
            // b X # gauge range (clamped below neighboring strings for narrow tunings like
            // ukulele G4-A4 / DADGAD G3-A3) without a fresh pluck onset.
            let prev = self.last_matched_idx as usize;
            let prev_target = midi_to_hz(self.cfg.string_midis[prev], a4_milli_hz, temp);
            let prev_cents = 1200.0 * (freq_hz / prev_target).log2();
            let lock_radius = self.locked_gauge_hold_radius_cents(prev, freq_hz, a4_milli_hz);
            if prev_cents.abs() <= lock_radius {
                self.switch_accum_us = 0;
                return (self.last_matched_idx, prev_target, prev_cents);
            }
            self.switch_accum_us = self.switch_accum_us.saturating_add(dt_us);
        } else {
            self.switch_accum_us = self.switch_accum_us.saturating_add(dt_us);
        }
        let mut min_midi = i32::MAX;
        let mut max_midi = i32::MIN;
        for i in 0..n {
            let m = self.cfg.string_midis[i];
            if m < min_midi { min_midi = m; }
            if m > max_midi { max_midi = m; }
        }
        let is_lowest = self.cfg.string_midis[best_idx] == min_midi;
        let is_highest = self.cfg.string_midis[best_idx] == max_midi;
        let cents_abs_cc = (best_abs * 100.0).round() as u64;
        let effective_switch_accum_us = if self.last_matched_idx < 0 || fresh_onset_lock {
            200_000
        } else {
            self.switch_accum_us
        };
        let allowed = auto_match_allowed(
            true,
            is_lowest,
            is_highest,
            cents_abs_cc,
            best_cents > 0.0,
            effective_switch_accum_us,
            AUTO_MATCH_SWITCH_HOLD_ONSET_US,
            same,
        );
        if allowed {
            if !same {
                self.already_chimed = self.is_string_chimed(best_idx as i32);
                self.in_tune_accum_us = 0;
                self.switch_accum_us = 0;
            }
            (best_idx as i32, best_target, best_cents)
        } else if self.last_matched_idx >= 0 && (self.last_matched_idx as usize) < n {
            let prev = self.last_matched_idx as usize;
            let target = midi_to_hz(self.cfg.string_midis[prev], a4_milli_hz, temp);
            (self.last_matched_idx, target, 1200.0 * (freq_hz / target).log2())
        } else {
            (-1, best_target, best_cents)
        }
    }

    #[inline]
    fn should_replace_unison_tie(
        &self,
        best_idx: usize,
        candidate_idx: usize,
        last_idx: i32,
        has_lock: bool,
        fresh_onset: bool,
    ) -> bool {
        let hold_best = !fresh_onset && has_lock && best_idx as i32 == last_idx;
        let hold_cand = !fresh_onset && has_lock && candidate_idx as i32 == last_idx;
        if hold_best {
            return false;
        }
        if hold_cand {
            return true;
        }
        let best_chimed = self.is_string_chimed(best_idx as i32);
        let cand_chimed = self.is_string_chimed(candidate_idx as i32);
        best_chimed && !cand_chimed
    }

    /// Atomic string matcher used by `run_hop`. NEVER pairs a newly detected frequency
    /// with an old target string during switch confirmation; manual lock keeps the user's
    /// target and returns `WrongString` when a clearly different string is plucked.
    fn resolve_atomic_match(
        &mut self,
        freq_hz: f64,
        a4_milli_hz: u32,
        dt_us: u64,
        switch_confirmed: bool,
    ) -> AtomicStringMatch {
        let a4_hz = (a4_milli_hz as f64) * 0.001;
        let temp = self.cfg.temperament;
        let n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
        if n == 0 || self.cfg.instrument == 3 {
            let midi_f = 69.0 + 12.0 * (freq_hz / a4_hz).log2();
            let nearest = midi_f.round() as i32;
            let target = midi_to_hz(nearest, a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            return AtomicStringMatch::Matched { idx: -1, target_hz: target, cents };
        }

        // Manual lock: NEVER auto-switch. Detect wrong string (>230c from target AND within ±90c of another string).
        if self.cfg.manual_string_index >= 0 && (self.cfg.manual_string_index as usize) < n {
            let idx = self.cfg.manual_string_index as usize;
            let target = midi_to_hz(self.cfg.string_midis[idx], a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            if cents.abs() > GAUGE_LOCK_RANGE_CENTS {
                for j in 0..n {
                    if j == idx {
                        continue;
                    }
                    let other_hz = midi_to_hz(self.cfg.string_midis[j], a4_milli_hz, temp);
                    let other_cents = (1200.0 * (freq_hz / other_hz).log2()).abs();
                    if other_cents <= WRONG_STRING_MATCH_BAND_CENTS {
                        return AtomicStringMatch::WrongString {
                            target_idx: idx as i32,
                            target_hz: target,
                        };
                    }
                }
            }
            return AtomicStringMatch::Matched { idx: idx as i32, target_hz: target, cents };
        }

        // Tie-breaking helper for unison pairs (e.g. 12-str B3/B3, E4/E4, mandolin, balalaika):
        // prefers an un-chimed unison partner on fresh acquisition/onset while holding steady
        // on the currently locked peg during sustain so the needle never flickers after chiming.
        let mut best_idx = 0usize;
        let mut best_abs = f64::INFINITY;
        let mut best_cents = 0.0_f64;
        let mut best_target = 0.0_f64;
        let last_idx = self.last_matched_idx;
        let has_lock = self.has_lock;
        for i in 0..n {
            let target = midi_to_hz(self.cfg.string_midis[i], a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            let abs_c = cents.abs();
            let better = abs_c + 1e-9 < best_abs
                || ((abs_c - best_abs).abs() <= 1e-9
                    && self.should_replace_unison_tie(best_idx, i, last_idx, has_lock, switch_confirmed));
            if better {
                best_abs = abs_c;
                best_idx = i;
                best_cents = cents;
                best_target = target;
            }
        }
        let same = best_idx as i32 == self.last_matched_idx;
        if same {
            self.switch_accum_us = 0;
        } else if !switch_confirmed
            && self.has_lock
            && self.last_matched_idx >= 0
            && (self.last_matched_idx as usize) < n
        {
            let prev = self.last_matched_idx as usize;
            let prev_target = midi_to_hz(self.cfg.string_midis[prev], a4_milli_hz, temp);
            let prev_cents = 1200.0 * (freq_hz / prev_target).log2();
            let lock_radius = self.locked_gauge_hold_radius_cents(prev, freq_hz, a4_milli_hz);
            if prev_cents.abs() <= lock_radius {
                self.switch_accum_us = 0;
                return AtomicStringMatch::Matched {
                    idx: self.last_matched_idx,
                    target_hz: prev_target,
                    cents: prev_cents,
                };
            }
            self.switch_accum_us = self.switch_accum_us.saturating_add(dt_us);
        } else {
            self.switch_accum_us = self.switch_accum_us.saturating_add(dt_us);
        }

        let mut min_midi = i32::MAX;
        let mut max_midi = i32::MIN;
        for i in 0..n {
            let m = self.cfg.string_midis[i];
            if m < min_midi { min_midi = m; }
            if m > max_midi { max_midi = m; }
        }
        let is_lowest = self.cfg.string_midis[best_idx] == min_midi;
        let is_highest = self.cfg.string_midis[best_idx] == max_midi;
        let cents_abs_cc = (best_abs * 100.0).round() as u64;
        let effective_switch_accum_us = if self.last_matched_idx < 0 || switch_confirmed {
            AUTO_MATCH_SWITCH_HOLD_ONSET_US
        } else {
            self.switch_accum_us
        };
        let allowed = auto_match_allowed(
            true,
            is_lowest,
            is_highest,
            cents_abs_cc,
            best_cents > 0.0,
            effective_switch_accum_us,
            AUTO_MATCH_SWITCH_HOLD_ONSET_US,
            same,
        );
        if allowed {
            if !same {
                self.already_chimed = self.is_string_chimed(best_idx as i32);
                self.confirmed_in_tune = false;
                self.in_tune_accum_us = 0;
                self.out_of_tune_accum_us = 0;
                self.switch_accum_us = 0;
            }
            AtomicStringMatch::Matched { idx: best_idx as i32, target_hz: best_target, cents: best_cents }
        } else if self.has_lock && self.last_matched_idx >= 0 {
            // Switching away from an existing locked string: NEVER pair new frequency with old target!
            AtomicStringMatch::Identifying
        } else {
            // No prior string lock and pitch lies outside the preset's open-string bands
            // (e.g. chromatic tone or ukulele G4 evaluated against default guitar midis):
            // report nearest semitone cleanly with matched_string_index = -1.
            let midi_f = 69.0 + 12.0 * (freq_hz / a4_hz).log2();
            let nearest = midi_f.round() as i32;
            let target = midi_to_hz(nearest, a4_milli_hz, temp);
            let cents = 1200.0 * (freq_hz / target).log2();
            AtomicStringMatch::Matched { idx: -1, target_hz: target, cents }
        }
    }

    fn build_frame_from_emitted(&self, chime_triggered: bool, is_blanked: bool, metro_flags: u8) -> TunerFrame {
        let rms = self.env_fast_sq.max(0.0).sqrt() as f32;
        if is_blanked {
            return TunerFrame {
                frame_index: self.frame_index,
                frequency_hz: 0.0,
                target_frequency_hz: 0.0,
                cents: 0.0,
                confidence: 0.0,
                rms,
                db: rms_to_db(rms),
                detected_midi: 0,
                matched_string_index: -1,
                signal_state: SIGNAL_MUTED,
                direction: 0,
                in_tune: false,
                chime_triggered: false,
                mic_blank_active: true,
                decay_frozen: false,
                metro_beat_index: self.metro.active_beat_index(),
                metro_sub_index: self.metro.active_sub_index(),
                metro_bar_count: self.metro.active_bar_count(),
                metro_bpm_milli: self.metro.bpm_milli(),
                metro_event_flags: metro_flags,
                metro_phase_q16: self.metro.phase_q16(),
            };
        }
        match self.emitted {
            EmittedDecision::Silent { signal_state } => TunerFrame {
                frame_index: self.frame_index,
                frequency_hz: 0.0,
                target_frequency_hz: 0.0,
                cents: 0.0,
                confidence: 0.0,
                rms,
                db: rms_to_db(rms),
                detected_midi: 0,
                matched_string_index: -1,
                signal_state,
                direction: 0,
                in_tune: false,
                chime_triggered: false,
                mic_blank_active: false,
                decay_frozen: false,
                metro_beat_index: self.metro.active_beat_index(),
                metro_sub_index: self.metro.active_sub_index(),
                metro_bar_count: self.metro.active_bar_count(),
                metro_bpm_milli: self.metro.bpm_milli(),
                metro_event_flags: metro_flags,
                metro_phase_q16: self.metro.phase_q16(),
            },
            EmittedDecision::Identifying => TunerFrame {
                frame_index: self.frame_index,
                frequency_hz: 0.0,
                target_frequency_hz: 0.0,
                cents: 0.0,
                confidence: 0.0,
                rms,
                db: rms_to_db(rms),
                detected_midi: 0,
                matched_string_index: -1,
                signal_state: SIGNAL_IDENTIFYING,
                direction: 0,
                in_tune: false,
                chime_triggered: false,
                mic_blank_active: false,
                decay_frozen: false,
                metro_beat_index: self.metro.active_beat_index(),
                metro_sub_index: self.metro.active_sub_index(),
                metro_bar_count: self.metro.active_bar_count(),
                metro_bpm_milli: self.metro.bpm_milli(),
                metro_event_flags: metro_flags,
                metro_phase_q16: self.metro.phase_q16(),
            },
            EmittedDecision::WrongString {
                target_idx,
                target_hz,
                detected_hz,
                detected_midi,
                confidence,
            } => TunerFrame {
                frame_index: self.frame_index,
                frequency_hz: detected_hz,
                target_frequency_hz: target_hz,
                cents: 0.0,
                confidence,
                rms,
                db: rms_to_db(rms),
                detected_midi,
                matched_string_index: target_idx,
                signal_state: SIGNAL_WRONG_STRING,
                direction: 0,
                in_tune: false,
                chime_triggered: false,
                mic_blank_active: false,
                decay_frozen: false,
                metro_beat_index: self.metro.active_beat_index(),
                metro_sub_index: self.metro.active_sub_index(),
                metro_bar_count: self.metro.active_bar_count(),
                metro_bpm_milli: self.metro.bpm_milli(),
                metro_event_flags: metro_flags,
                metro_phase_q16: self.metro.phase_q16(),
            },
            EmittedDecision::Locked {
                idx,
                freq_hz,
                target_hz,
                cents,
                confidence,
                midi,
                dir,
                decay_frozen,
            } => TunerFrame {
                frame_index: self.frame_index,
                frequency_hz: freq_hz,
                target_frequency_hz: target_hz,
                cents,
                confidence,
                rms,
                db: rms_to_db(rms),
                detected_midi: midi,
                matched_string_index: idx,
                signal_state: SIGNAL_PITCH,
                direction: dir,
                in_tune: dir == 3,
                chime_triggered,
                mic_blank_active: false,
                decay_frozen,
                metro_beat_index: self.metro.active_beat_index(),
                metro_sub_index: self.metro.active_sub_index(),
                metro_bar_count: self.metro.active_bar_count(),
                metro_bpm_milli: self.metro.bpm_milli(),
                metro_event_flags: metro_flags,
                metro_phase_q16: self.metro.phase_q16(),
            },
        }
    }

    fn render_synth_segment_mono(
        &mut self,
        start: usize,
        end: usize,
        synth_out: Option<&mut [f32]>,
        out_limit: usize,
    ) {
        if let Some(dst) = synth_out {
            let s = start.min(out_limit);
            let e = end.min(out_limit);
            if e > s {
                self.synth.render_block(&mut dst[s..e]);
            }
            for _ in (e.saturating_sub(s))..(end.saturating_sub(start)) {
                let _ = self.synth.next_sample();
            }
        } else {
            for _ in start..end {
                let _ = self.synth.next_sample();
            }
        }
    }

    fn render_synth_segment_stereo(
        &mut self,
        start: usize,
        end: usize,
        synth_out_stereo: Option<&mut [f32]>,
        out_frames: usize,
    ) {
        if let Some(dst) = synth_out_stereo {
            let s = start.min(out_frames);
            let e = end.min(out_frames);
            if e > s {
                self.synth.render_block_stereo(&mut dst[s * 2..e * 2]);
            }
            for _ in (e.saturating_sub(s))..(end.saturating_sub(start)) {
                let _ = self.synth.next_frame_stereo();
            }
        } else {
            for _ in start..end {
                let _ = self.synth.next_frame_stereo();
            }
        }
    }

    fn dispatch_metro_event(
        &mut self,
        ev: MetroEvent,
        seq_active: bool,
        sr: f64,
        a4: u32,
        temp: u8,
        primary_voice: u8,
        poly_voice: u8,
        metro_flags: &mut u8,
    ) {
        if ev.is_gap {
            *metro_flags |= 0x10;
        }
        if ev.lane == 0 {
            *metro_flags |= 0x01;
            if ev.accent == 2 { *metro_flags |= 0x02; }
            if ev.accent == 3 { *metro_flags |= 0x04; }
            if ev.is_sub { *metro_flags |= 0x08; }
        }
        if seq_active {
            if ev.lane == 0 {
                let (click_opt, ramp_bpm_opt) = self.sequencer.on_metro_event(
                    ev,
                    sr,
                    a4,
                    temp,
                    &mut self.synth,
                );
                if let Some(acc) = click_opt {
                    if !ev.is_gap {
                        self.synth.trigger_click_lane(0, acc, ev.is_sub, primary_voice);
                    }
                }
                if let Some(_new_bpm_milli) = ramp_bpm_opt {
                    let mc = self.sequencer.build_metro_config(primary_voice);
                    self.metro.configure(mc);
                }
            }
        } else if !ev.is_gap {
            if ev.lane == 1 {
                self.synth.trigger_click_lane(1, ev.accent, false, poly_voice);
            } else {
                self.synth.trigger_click_lane(0, ev.accent, ev.is_sub, primary_voice);
            }
        }
    }

    fn advance_metro_and_synth(&mut self, n_frames: usize, mut synth_out: Option<&mut [f32]>) -> u8 {
        if self.sequencer.is_playing() {
            self.sequencer.advance_frames(n_frames);
        }
        let n_ev = self.metro.advance(n_frames, &mut self.metro_events);
        let mut metro_flags = if self.metro.is_gap_bar(self.metro.active_bar_count()) {
            0x10u8
        } else {
            0u8
        };
        let seq_active = self.sequencer.is_playing();
        let sr = self.sample_rate as f64;
        let a4 = self.cfg.a4_milli_hz;
        let temp = self.cfg.temperament;
        let primary_voice = self.metro.voice();
        let poly_voice = self.metro.poly_voice();
        let out_limit = synth_out.as_ref().map(|d| d.len().min(n_frames)).unwrap_or(0);
        let mut pos = 0usize;

        for i in 0..n_ev {
            let ev = self.metro_events[i];
            let target = ev.offset_frames.min(n_frames).max(pos);
            if target > pos {
                self.render_synth_segment_mono(pos, target, synth_out.as_deref_mut(), out_limit);
                pos = target;
            }
            self.dispatch_metro_event(
                ev, seq_active, sr, a4, temp, primary_voice, poly_voice, &mut metro_flags,
            );
        }
        if n_frames > pos {
            self.render_synth_segment_mono(pos, n_frames, synth_out.as_deref_mut(), out_limit);
        }
        metro_flags
    }

    fn advance_metro_and_synth_stereo(&mut self, n_frames: usize, mut synth_out_stereo: Option<&mut [f32]>) -> u8 {
        if self.sequencer.is_playing() {
            self.sequencer.advance_frames(n_frames);
        }
        let n_ev = self.metro.advance(n_frames, &mut self.metro_events);
        let mut metro_flags = if self.metro.is_gap_bar(self.metro.active_bar_count()) {
            0x10u8
        } else {
            0u8
        };
        let seq_active = self.sequencer.is_playing();
        let sr = self.sample_rate as f64;
        let a4 = self.cfg.a4_milli_hz;
        let temp = self.cfg.temperament;
        let primary_voice = self.metro.voice();
        let poly_voice = self.metro.poly_voice();
        let out_frames = synth_out_stereo.as_ref().map(|d| (d.len() / 2).min(n_frames)).unwrap_or(0);
        let mut pos = 0usize;

        for i in 0..n_ev {
            let ev = self.metro_events[i];
            let target = ev.offset_frames.min(n_frames).max(pos);
            if target > pos {
                self.render_synth_segment_stereo(pos, target, synth_out_stereo.as_deref_mut(), out_frames);
                pos = target;
            }
            self.dispatch_metro_event(
                ev, seq_active, sr, a4, temp, primary_voice, poly_voice, &mut metro_flags,
            );
        }
        if n_frames > pos {
            self.render_synth_segment_stereo(pos, n_frames, synth_out_stereo.as_deref_mut(), out_frames);
        }
        metro_flags
    }

    #[inline]
    fn update_crosstalk_telemetry(&mut self, dt_us: u64) {
        let cur_ref_rms = self.synth.ref_bus_rms();
        if cur_ref_rms > self.ref_rms_hop_peak {
            self.ref_rms_hop_peak = cur_ref_rms;
        }
        let has_pending = self.synth.has_pending_strum();
        if cur_ref_rms > 1e-4 || has_pending {
            self.ref_tail_rem_us = 250_000;
        } else {
            self.ref_tail_rem_us = self.ref_tail_rem_us.saturating_sub(dt_us);
        }
        let voice_cnt = self.synth.active_ref_voice_count();
        if voice_cnt >= 2 || has_pending {
            self.ref_chord_tail_rem_us = 300_000;
        } else {
            self.ref_chord_tail_rem_us = self.ref_chord_tail_rem_us.saturating_sub(dt_us);
        }
        if self.synth.metro_click_active() {
            self.click_tail_rem_us = 60_000;
        } else {
            self.click_tail_rem_us = self.click_tail_rem_us.saturating_sub(dt_us);
        }
        if voice_cnt > 0 {
            self.ref_tones_cache_len = self.synth.active_ref_tones(&mut self.ref_tones_cache);
        } else if self.ref_tail_rem_us == 0 {
            self.ref_tones_cache_len = 0;
        }
    }

    #[inline]
    fn matches_active_ref_tone(tones: &[(f64, f32)], f0_hz: f64) -> bool {
        if f0_hz <= 0.0 {
            return false;
        }
        // Exclude 4x so genuine E4 (329.6 Hz) strings override ringing E2 (82.4 Hz) reference bleed.
        const MULTS: [f64; 6] = [0.5, 1.0, 2.0, 3.0, 5.0, 6.0];
        for &(rf, _) in tones {
            if rf <= 0.0 {
                continue;
            }
            for &m in &MULTS {
                let target = rf * m;
                if target > 0.0 && (1200.0 * (f0_hz / target).log2()).abs() <= 40.0 {
                    return true;
                }
            }
        }
        false
    }

    fn run_hop(&mut self, hop_dt_us: u64, is_blanked: bool) -> bool {
        self.last_hop_ran = true;
        self.last_raw_hz = 0.0;
        self.last_raw_confidence = 0.0;
        self.last_onset_fired = false;
        self.ref_rms_ring[self.ref_rms_ring_idx] = self.ref_rms_hop_peak;
        self.ref_rms_ring_idx = (self.ref_rms_ring_idx + 1) % self.ref_rms_ring.len();
        self.ref_rms_hop_peak = self.synth.ref_bus_rms();
        let ref_env = self.ref_rms_ring.iter().copied().fold(self.ref_rms_hop_peak, f32::max);
        let capo_n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
        self.capo_detector.advance(
            hop_dt_us,
            &self.cfg.string_midis[..capo_n],
            self.cfg.instrument == 3,
        );
        let fast_rms = self.env_fast_sq.max(0.0).sqrt() as f32;
        let slow_rms = self.env_slow_sq.max(0.0).sqrt() as f32;
        let env_rms = slow_rms;

        // Select analysis band: bass (~12 kHz decimated, 2.93 Hz/bin, 2048-sample initial -> 3072-sample full)
        // vs full (44.1/48 kHz or ÷2 decimated 96->48 kHz).
        let use_bass = self.eff_use_bass_band && self.chorda_scan.is_none();
        let bass_win_len = if self.bass_filled >= BASS_WIN_N { BASS_WIN_N } else { BASS_INIT_WIN_N };
        let (eff_sr, fft_n, ready) = if use_bass {
            (self.decimator.effective_rate(), BASS_FFT_N, self.bass_filled >= BASS_INIT_WIN_N)
        } else if self.sample_rate == 96_000 {
            (48_000.0, FULL_FFT_N, self.ring_48k_filled >= FULL_WIN_N)
        } else {
            (self.sample_rate as f64, FULL_FFT_N, self.full_filled >= FULL_WIN_N)
        };
        if !ready {
            self.last_gate_state = 7;
            self.last_reject_reason = 7;
            return false;
        }
        let df = eff_sr / (fft_n as f64);

        if use_bass {
            Self::copy_ring_tail(&self.bass_ring, self.bass_head, &mut self.bass_scratch);
        } else if self.sample_rate == 96_000 {
            Self::copy_ring_tail(&self.ring_48k, self.ring_48k_head, &mut self.full_scratch);
        } else {
            Self::copy_ring_tail(&self.full_ring, self.full_head, &mut self.full_scratch);
        }

        let win: &[f32] = if use_bass {
            &self.bass_scratch[BASS_WIN_N - bass_win_len..]
        } else {
            &self.full_scratch
        };
        let mut e_sum = 0.0_f64;
        for &v in win {
            let vd = v as f64;
            e_sum += vd * vd;
        }
        let win_rms = (e_sum / (win.len() as f64)).sqrt();
        if self.chorda_scan.is_some() || (self.guitar.is_some() && self.cfg.instrument == 0 && capo_n == 6 && !use_bass) {
            return self.guitar_hop(df, win_rms, ref_env, hop_dt_us);
        }
        let win_rms_db = 20.0 * (win_rms + 1e-12).log10();

        // Layer 1: Adaptive ambient noise/hum PSD + C6/C7 self-chime mask
        let synth_chime = self.synth.chime_active() || is_blanked;
        let enable_auto_chime = self.cfg.instrument != 3;
        let f_lo_flux = if use_bass { self.eff_min_freq_hz.min(26.0) } else { self.eff_min_freq_hz.min(70.0) };
        let (old_idx, chime_active, flux, rms_short, onset_fired) = if use_bass {
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            let (hann, norm, psd_mut) = self.noise_bass.hann_norm_psd_mut_for(bass_win_len);
            self.nsdf_bass.compute_hann_psd(b_win, hann, norm, psd_mut);
            let old = self.noise_bass.update_with_band(
                win_rms,
                win_rms_db,
                self.settle_hops,
                hop_dt_us,
                df,
                f_lo_flux,
                1100.0,
            );
            self.noise_bass.update_chime_mask(df, synth_chime, false, hop_dt_us);
            let chime_on = self.noise_bass.chime_mask_active();
            let (flx, rs, fired) = self.onset_bass.step(
                b_win,
                eff_sr,
                f_lo_flux,
                1100.0,
                self.noise_bass.env_floor,
                chime_on,
            );
            (old, chime_on, flx, rs, fired)
        } else {
            let (hann, norm, psd_mut) = self.noise_full.hann_norm_psd_mut();
            self.nsdf_full.compute_hann_psd(&self.full_scratch, hann, norm, psd_mut);
            let old = self.noise_full.update_with_band(
                win_rms,
                win_rms_db,
                self.settle_hops,
                hop_dt_us,
                df,
                f_lo_flux,
                2000.0,
            );
            self.noise_full.update_chime_mask(df, synth_chime, enable_auto_chime, hop_dt_us);
            let chime_on = self.noise_full.chime_mask_active();
            let (flx, rs, fired) = self.onset_full.step(
                &self.full_scratch,
                eff_sr,
                f_lo_flux,
                2600.0,
                self.noise_full.env_floor,
                chime_on,
            );
            (old, chime_on, flx, rs, fired)
        };
        self.last_flux = flux as f32;
        self.flux_ring[self.flux_ring_idx] = flux as f32;
        self.flux_ring_idx = (self.flux_ring_idx + 1) % 3;
        let flux_ma3 = (self.flux_ring[0] + self.flux_ring[1] + self.flux_ring[2]) / 3.0;
        let flux_med = if use_bass {
            self.onset_bass.last_flux_med() as f32
        } else {
            self.onset_full.last_flux_med() as f32
        };
        self.last_chime_mask_active = chime_active;
        let (noise_env_floor, sfm, peak_tonal_snr_db) = if use_bass {
            (self.noise_bass.env_floor, self.noise_bass.last_sfm, self.noise_bass.last_peak_snr_db)
        } else {
            (self.noise_full.env_floor, self.noise_full.last_sfm, self.noise_full.last_peak_snr_db)
        };
        self.noise_floor_rms = (noise_env_floor as f32).clamp(0.0001, 0.15);

        // During chime blanking, keep L1/L2 warm so the ring drains cleanly without emitting stale actions.
        if is_blanked {
            self.attack_skip_rem_us = attack_skip_update(self.attack_skip_rem_us, hop_dt_us, false, ATTACK_SKIP_US);
            self.commit_silent(SIGNAL_MUTED);
            self.last_gate_state = 2;
            self.last_reject_reason = 2;
            return false;
        }

        // Stage A (crosstalk): suppress metronome-click onsets on speakers so clicks never disrupt tuning.
        let onset_fired = onset_fired && !(self.cfg.route_is_speaker && self.click_tail_rem_us > 0);
        // Layer 2: Fresh SuperFlux onset -> snapshot pre-onset residual string spectrum (~100 ms prior).
        // Ignore low-flux beating ripples while an onset is unresolved or during the active dual-string
        // ring window (< 400 ms after last onset with falling energy) so `res_psd` never masks the new string!
        if onset_fired {
            let is_beating_ripple = (self.pending_onset && flux < 3.5)
                || (self.has_lock
                    && !self.pending_onset
                    && self.settle_hops < 14
                    && flux < 3.0
                    && (rms_short as f32) <= self.peak_rms * 1.15);
            if !is_beating_ripple {
                let tentative_low_flux = self.has_lock && !self.pending_onset && flux < 2.2;
                if !self.pending_onset {
                    if use_bass {
                        self.noise_bass.snapshot_residual(old_idx);
                    } else {
                        self.noise_full.snapshot_residual(old_idx);
                    }
                    self.residual_active = true;
                }
                self.last_onset_fired = true;
                self.settle_hops = 0;
                self.quiet_hops = 0;
                self.no_match_hops = 0;
                self.pending_onset = true;
                self.peak_rms = env_rms.max(rms_short as f32).max(fast_rms * 0.707);
                self.decay_elapsed_us = 0;
                self.damped_rem_us = 0;
                self.tail_rearm_required = false;
                self.b_frozen = false;
                self.b_ema = 0.0;
                self.b_ema_valid = false;
                self.lock_hold_us = 0;
                if !tentative_low_flux {
                    self.already_chimed = false;
                    self.confirmed_in_tune = false;
                    self.in_tune_accum_us = 0;
                    self.out_of_tune_accum_us = 0;
                }
                self.prev_raw_hz = None;
                self.stability_hz = None;
                self.stability_accum_us = 0;
                self.tracker.reset();
                self.smoother.reset();
                self.attack_skip_rem_us = attack_skip_update(self.attack_skip_rem_us, hop_dt_us, true, ATTACK_SKIP_US);
                if !tentative_low_flux {
                    if self.cfg.manual_string_index >= 0 {
                        self.commit_silent(SIGNAL_WEAK);
                    } else {
                        self.commit_identifying();
                    }
                }
                self.last_gate_state = 3;
                self.last_reject_reason = 3;
                return false;
            }
        }

        self.attack_skip_rem_us = attack_skip_update(self.attack_skip_rem_us, hop_dt_us, false, ATTACK_SKIP_US);
        if !self.tail_rearm_required && env_rms > self.peak_rms {
            self.peak_rms = env_rms;
        }

        // Room-relative SNR noise gate with hysteresis:
        // - Default slider (<= 0.0041) lets adaptive room floor govern down to -66/-70 dBFS so quiet
        //   nylon plucks (-50..-54 dBFS) lock cleanly while noisy cafes raise the floor automatically.
        // - Explicit user slider (> 0.0041) acts as a hard floor override.
        // - Narrowband tonal peaks (>= +11 dB over noise_psd) pass even at 0 dB broadband SNR.
        let gate_floor_db = if self.has_lock { -70.0 } else { -66.0 };
        let ambient_db = (20.0 * noise_env_floor.max(1e-4).log10()).clamp(-80.0, -18.0);
        let user_gate_floor = if self.cfg.noise_gate_rms > 0.0041 {
            self.cfg.noise_gate_rms as f64
        } else {
            0.0
        };
        let eff_gate = user_gate_floor
            .max(noise_env_floor * 2.2)
            .max(10.0_f64.powf(-66.0 / 20.0));
        let snr_open_db = if self.has_lock { 2.5 } else { 4.5 };
        let rel_ok = win_rms_db >= ambient_db + snr_open_db || peak_tonal_snr_db >= 11.0;
        let is_quiet = win_rms_db < gate_floor_db
            || win_rms < if self.has_lock { user_gate_floor * 0.63 } else { user_gate_floor }
            || !rel_ok;
        if is_quiet {
            self.quiet_hops = self.quiet_hops.saturating_add(1);
            if self.quiet_hops > 3 {
                self.pending_onset = false;
                self.prev_raw_hz = None;
                self.stability_hz = None;
                self.stability_accum_us = 0;
                self.tail_rearm_required = false;
                if use_bass {
                    self.noise_bass.clear_residual();
                } else {
                    self.noise_full.clear_residual();
                }
                self.residual_active = false;
                self.tracker.reset();
                self.reset_lock();
                self.smoother.reset();
            }
            self.last_gate_state = 1;
            self.last_reject_reason = 1;
            return false;
        }
        self.quiet_hops = 0;
        self.settle_hops = self.settle_hops.saturating_add(1);

        // Wait 3 hops (~60 ms) after onset so the analysis window fills with settled post-pluck sustain
        if self.pending_onset && self.settle_hops < 3 {
            if !self.has_lock {
                if self.cfg.manual_string_index >= 0 {
                    self.commit_silent(SIGNAL_WEAK);
                } else {
                    self.commit_identifying();
                }
            }
            self.last_gate_state = 3;
            self.last_reject_reason = 3;
            return false;
        }

        // No-relock tail latch when decay_hold expires while sustained energy stays above gate
        if self.tail_rearm_required {
            self.commit_silent(SIGNAL_SILENT);
            self.last_gate_state = 4;
            self.last_reject_reason = 4;
            return false;
        }

        // Formal Rattle decay_state guard (preserves INV_DECAY_TAIL_FREEZE).
        // When strong narrowband harmonic energy (>= +11 dB over noise_psd) is present during a
        // low-broadband-SNR pluck (0..6 dB SNR in cafe noise), use the adaptive ambient floor
        // rather than ambient+6.8dB so decay_state never kills an active tonal note mid-sustain.
        let mut chime_triggered = false;
        let decay_gate_rms = if user_gate_floor > 0.0 {
            user_gate_floor
        } else if peak_tonal_snr_db >= 11.0 {
            noise_env_floor.max(10.0_f64.powf(-66.0 / 20.0))
        } else {
            eff_gate
        };
        let rms_bps = ((env_rms * 10_000.0).round() as u64).min(10_000);
        let gate_bps = ((decay_gate_rms as f32 * 10_000.0).round() as u64).min(10_000);
        let peak_bps = ((self.peak_rms * 10_000.0).round() as u64).min(10_000);
        // A clean pluck sustain still >= +12 dB above the noise gate (e.g. percussive steel G3
        // decaying from 0.305 attack peak to 0.020 clean sustain) must not freeze early; once
        // near ambient noise, keep the strict 1100 bps (11%) tail freeze ratio.
        let eff_decay_ratio_bps = if env_rms as f64 >= decay_gate_rms * 4.0 {
            450
        } else {
            self.profile.decay_tail_ratio_bps
        };
        let d_state = decay_state(
            rms_bps,
            gate_bps,
            peak_bps,
            eff_decay_ratio_bps,
            self.decay_elapsed_us,
            self.profile.decay_hold_us,
            self.has_lock && !self.pending_onset,
        );

        if d_state == 0 && !self.pending_onset {
            let decay_expired = self.has_lock && env_rms as f64 >= decay_gate_rms;
            if decay_expired {
                self.tail_rearm_required = true;
            }
            self.reset_lock();
            self.tracker.reset();
            self.smoother.reset();
            self.stability_hz = None;
            self.stability_accum_us = 0;
            self.last_gate_state = 1;
            self.last_reject_reason = if decay_expired { 12 } else { 1 };
            return false;
        }
        if d_state == 2 && !self.pending_onset {
            self.decay_elapsed_us = self.decay_elapsed_us.saturating_add(hop_dt_us);
            self.b_frozen = true;
            self.last_decay_frozen = true;
            if let EmittedDecision::Locked { decay_frozen, .. } = &mut self.emitted {
                *decay_frozen = true;
            }
            self.last_gate_state = 11;
            self.last_reject_reason = 11;
            return false;
        }
        self.decay_elapsed_us = 0;
        self.last_decay_frozen = false;

        if self.has_lock && !self.pending_onset && slow_rms > 1e-4 && fast_rms < slow_rms * 0.78 {
            self.damped_rem_us = 400_000;
        } else {
            self.damped_rem_us = self.damped_rem_us.saturating_sub(hop_dt_us);
        }
        let env_ratio = if self.peak_rms > 1e-6 {
            (env_rms / self.peak_rms).clamp(0.0, 2.0)
        } else {
            1.0
        };
        if env_ratio < 0.40 {
            self.b_frozen = true;
        }

        // Wiener-entropy broadband flatness guard: reject unpitched white/wind/breath bursts
        // lacking any narrowband harmonic peak above the adaptive noise PSD.
        if sfm > 0.52 && peak_tonal_snr_db < 11.0 {
            self.prev_raw_hz = None;
            self.stability_hz = None;
            self.stability_accum_us = 0;
            self.last_gate_state = 9;
            self.last_reject_reason = 9;
            if !self.has_lock {
                self.commit_silent(SIGNAL_NOISE);
            }
            return false;
        }

        // Layer 3: Multi-hypothesis candidate generation + Bayesian harmonic log-likelihood
        let min_f = self.eff_min_freq_hz;
        let max_cand_f = match self.cfg.instrument {
            0 => {
                let n = (self.cfg.num_strings as usize).min(MAX_STRINGS);
                let max_midi = if n > 0 {
                    self.cfg.string_midis[..n].iter().copied().max().unwrap_or(64)
                } else {
                    64
                };
                // Keep 420 Hz ceiling only when locked to an open-tuning string (manual lock)
                // so passive & explicit auto-capo detection can hear frets 5..12 (up to E5 = 659 Hz).
                if max_midi <= 64 && self.cfg.manual_string_index >= 0 && !self.capo_detector.detect_mode() {
                    420.0
                } else {
                    self.eff_max_freq_hz
                }
            }
            1 => self.eff_max_freq_hz,
            2 => self.eff_max_freq_hz,
            _ => self.eff_max_freq_hz,
        };
        let continuity_hz = if self.has_lock && !self.pending_onset {
            Some(self.last_freq_hz as f64)
        } else {
            None
        };
        let b_prior = if self.b_ema_valid { self.b_ema } else { 0.0 };
        let mut nsdf_peaks = [(0.0_f64, 0.0_f64); 4];
        let mut bass_l3_computed = false;
        let mut n_scored = if use_bass {
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            let n_np = self.nsdf_bass.compute_nsdf_top_peaks(
                b_win,
                eff_sr,
                min_f,
                max_cand_f,
                0.55,
                &mut nsdf_peaks,
            );
            HarmonicScorer::generate_and_score(
                &self.noise_bass.psd,
                &self.noise_bass.noise_psd,
                &self.noise_bass.res_psd,
                df,
                eff_sr,
                min_f,
                max_cand_f,
                chime_active,
                b_prior,
                &nsdf_peaks[..n_np],
                continuity_hz,
                &mut self.scored_buf,
            )
        } else {
            let n_np = self.nsdf_full.compute_nsdf_top_peaks(
                &self.full_scratch,
                eff_sr,
                min_f,
                max_cand_f,
                0.55,
                &mut nsdf_peaks,
            );
            HarmonicScorer::generate_and_score(
                &self.noise_full.psd,
                &self.noise_full.noise_psd,
                &self.noise_full.res_psd,
                df,
                eff_sr,
                min_f,
                max_cand_f,
                chime_active,
                b_prior,
                &nsdf_peaks[..n_np],
                continuity_hz,
                &mut self.scored_buf,
            )
        };

        // Dual-band Layer 3 fusion for extended-range tunings (7/8-string guitar E1/F#1, baritone, chromatic):
        // score [eff_min_hz, 120 Hz] on the sharper ~12 kHz decimated bass ring so phone-mic HPFs
        // never lose low fundamentals while high strings retain full-band resolution.
        if !use_bass && self.allow_bass_band_switch && self.bass_filled >= BASS_INIT_WIN_N && min_f < 120.0 {
            bass_l3_computed = true;
            Self::copy_ring_tail(&self.bass_ring, self.bass_head, &mut self.bass_scratch);
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            let b_sr = self.decimator.effective_rate();
            let b_df = b_sr / (BASS_FFT_N as f64);
            let (hann, norm, psd_mut) = self.noise_bass.hann_norm_psd_mut_for(bass_win_len);
            self.nsdf_bass.compute_hann_psd(b_win, hann, norm, psd_mut);
            let _ = self.noise_bass.update_with_band(
                win_rms,
                win_rms_db,
                self.settle_hops,
                hop_dt_us,
                b_df,
                min_f,
                1100.0,
            );
            let mut b_peaks = [(0.0_f64, 0.0_f64); 4];
            let b_np = self.nsdf_bass.compute_nsdf_top_peaks(
                b_win,
                b_sr,
                min_f,
                130.0,
                0.55,
                &mut b_peaks,
            );
            let b_cont = continuity_hz.filter(|&hz| hz < 130.0);
            let b_hi = max_cand_f.min(120.0);
            let n_bass = HarmonicScorer::generate_and_score(
                &self.noise_bass.psd,
                &self.noise_bass.noise_psd,
                &self.noise_bass.res_psd,
                b_df,
                b_sr,
                min_f,
                b_hi,
                chime_active,
                b_prior,
                &b_peaks[..b_np],
                b_cont,
                &mut self.bass_scored_buf,
            );
            for bi in 0..n_bass {
                let bc = self.bass_scored_buf[bi];
                let mut merged = false;
                for fi in 0..n_scored {
                    let fc = self.scored_buf[fi];
                    if (fc.refined_f0 - bc.refined_f0).abs() / bc.refined_f0.max(1.0) < 0.022 {
                        if bc.score > fc.score {
                            self.scored_buf[fi] = bc;
                        }
                        merged = true;
                        break;
                    }
                }
                if !merged {
                    if n_scored < MAX_CANDS {
                        self.scored_buf[n_scored] = bc;
                        n_scored += 1;
                    } else {
                        let mut worst_i = 0usize;
                        for fi in 1..n_scored {
                            if self.scored_buf[fi].score < self.scored_buf[worst_i].score {
                                worst_i = fi;
                            }
                        }
                        if bc.score > self.scored_buf[worst_i].score {
                            self.scored_buf[worst_i] = bc;
                        }
                    }
                }
            }
        }

        // Layer 4: Zero-alloc M=8 temporal tracker with octave-continuity prior (relaxed on onset)
        let winner = self.tracker.select(
            &self.scored_buf[..n_scored],
            self.pending_onset,
            self.has_lock,
            self.last_freq_hz as f64,
        );

        let Some(win) = winner else {
            self.prev_raw_hz = None;
            self.stability_hz = None;
            self.stability_accum_us = 0;
            self.last_gate_state = if n_scored == 0 { 8 } else { 9 };
            self.last_reject_reason = self.last_gate_state;
            self.no_match_hops = self.no_match_hops.saturating_add(1);
            // If a residual snapshot masked a same-string re-pluck or beating onset while audio
            // stays clearly loud, clear it after 5 hops (~100 ms) so the tracker never goes deaf for 2.5 s
            // while still preserving the old-string mask long enough for a new arpeggio note to emerge.
            if self.residual_active && win_rms > eff_gate * 2.5 && self.no_match_hops >= 5 {
                if use_bass {
                    self.noise_bass.clear_residual();
                } else {
                    self.noise_full.clear_residual();
                }
                self.residual_active = false;
                self.tracker.reset();
            }
            if self.has_lock {
                // GuitarTuna-style non-sticky auto-release: drop transient/speech blips in <= 240 ms
                if self.no_match_hops >= 12 {
                    self.no_match_hops = 0;
                    self.reset_lock();
                    self.tracker.reset();
                    self.smoother.reset();
                    self.commit_silent(SIGNAL_NOISE);
                }
            } else {
                self.commit_silent(SIGNAL_NOISE);
            }
            return false;
        };
        self.no_match_hops = 0;

        // Layer 5: 5-pt Goertzel parabolic polish + Huber/IRLS B_ema fit (B_init = 0.0)
        // Extended-range low strings (< 120 Hz on 7/8-string guitar) refine on the decimated bass ring if ready.
        let use_bass_polish = use_bass
            || (self.allow_bass_band_switch && win.refined_f0 < 120.0 && self.bass_filled >= BASS_INIT_WIN_N);
        // Wait until settled past the initial pluck-bend window before updating per-pluck B_ema.
        // Bass rings already span 171-256 ms before the first hop, so 2 hops is well past attack bend.
        let min_b_hops = if use_bass { 2 } else { 5 };
        let can_update_b = !self.b_frozen
            && (self.has_lock || self.stability_accum_us > 0)
            && !self.pending_onset
            && self.settle_hops >= min_b_hops
            && env_ratio >= 0.40
            && win.n_supported >= 3;
        let polished = if use_bass_polish && !use_bass {
            let b_sr = self.decimator.effective_rate();
            let b_df = b_sr / (BASS_FFT_N as f64);
            if !bass_l3_computed {
                Self::copy_ring_tail(&self.bass_ring, self.bass_head, &mut self.bass_scratch);
                let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
                let (hann, norm, psd_mut) = self.noise_bass.hann_norm_psd_mut_for(bass_win_len);
                self.nsdf_bass.compute_hann_psd(b_win, hann, norm, psd_mut);
                let _ = self.noise_bass.update_with_band(
                    win_rms,
                    win_rms_db,
                    self.settle_hops,
                    hop_dt_us,
                    b_df,
                    min_f,
                    1100.0,
                );
            }
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            polish_f0_goertzel_huber(
                b_win,
                b_sr,
                win.refined_f0,
                &self.noise_bass.psd,
                &self.noise_bass.noise_psd,
                &self.noise_bass.res_psd,
                b_df,
                chime_active,
                self.b_ema,
                self.b_ema_valid,
                can_update_b,
            )
        } else if use_bass {
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            polish_f0_goertzel_huber(
                b_win,
                eff_sr,
                win.refined_f0,
                &self.noise_bass.psd,
                &self.noise_bass.noise_psd,
                &self.noise_bass.res_psd,
                df,
                chime_active,
                self.b_ema,
                self.b_ema_valid,
                can_update_b,
            )
        } else {
            polish_f0_goertzel_huber(
                &self.full_scratch,
                eff_sr,
                win.refined_f0,
                &self.noise_full.psd,
                &self.noise_full.noise_psd,
                &self.noise_full.res_psd,
                df,
                chime_active,
                self.b_ema,
                self.b_ema_valid,
                can_update_b,
            )
        };

        self.b_ema = polished.b_ema;
        self.b_ema_valid = polished.b_valid;
        let raw_hz = polished.f0_hz;
        // Stage B (crosstalk): route-aware reference-tone / chord bleed suppression (zero OS AEC).
        // Suppresses speaker self-locks and self-chimes while allowing loud live plucks to override.
        if self.cfg.route_is_speaker && self.ref_tail_rem_us > 0 && ref_env > 1e-4 {
            let chord_bleed = self.ref_chord_tail_rem_us > 0;
            let ref_match = Self::matches_active_ref_tone(&self.ref_tones_cache[..self.ref_tones_cache_len], raw_hz);
            let thresh_mult = if chord_bleed { 2.2_f32 } else { 2.5_f32 };
            let same_note_floor = if ref_match { 1.0_f32 } else { 0.0_f32 };
            let bleed_limit = (self.echo_gain_est * thresh_mult).max(same_note_floor) * ref_env;
            let win_rms_f = win_rms as f32;
            if (chord_bleed || ref_match) && win_rms_f <= bleed_limit {
                if ref_match && ref_env > 0.005 {
                    let obs_gain = (win_rms_f / ref_env).clamp(0.08, 4.0);
                    self.echo_gain_est += 0.25 * (obs_gain - self.echo_gain_est);
                }
                self.pending_onset = false;
                self.prev_raw_hz = None;
                self.stability_hz = None;
                self.stability_accum_us = 0;
                self.tracker.reset();
                self.smoother.reset();
                self.reset_lock();
                self.commit_silent(SIGNAL_MUTED);
                self.last_gate_state = 2;
                self.last_reject_reason = 2;
                return false;
            }
        }
        let conf = (win.score / 80.0).clamp(0.50, 0.99);
        self.last_raw_hz = raw_hz as f32;
        self.last_raw_confidence = conf as f32;
        self.last_h1_hz = polished.h1_hz as f32;
        self.last_partial_spread_cents = polished.partial_spread_cents as f32;
        self.last_best_score = win.score as f32;
        self.last_n_harmonics = win.n_supported.min(255) as u8;

        // Stability hold (speech-glide rejection via proved Rattle T2 dt_onset_step / onset_is_locked).
        // Engage noise-normalized SuperFlux (`flux_med * 1.65 / 2.1`) and jitter-bounded fallback
        // strictly when an elevated stationary ambient room floor is detected (`noise_env_floor >= 0.004`,
        // >= -48 dBFS and `flux_med >= 0.45`). Quiet-room speech glides (`nf = -80 dBFS`) never relax
        // `flux_ma3 <= 0.85`.
        let cand_jitter_cents = self
            .prev_raw_hz
            .filter(|&p| p > 0.0 && raw_hz > 0.0)
            .map(|p| (1200.0 * (raw_hz / p).log2()).abs())
            .unwrap_or(f64::INFINITY);
        self.prev_raw_hz = Some(raw_hz);
        let noisy_flux_floor = flux_med >= 0.45 && noise_env_floor >= 0.004;
        let quasi_stationary = if noisy_flux_floor {
            if self.pending_onset {
                flux_ma3 <= (flux_med * 2.1).max(2.2)
                    || (win.score >= 65.0 && polished.n_partials >= 3 && cand_jitter_cents <= 8.0)
            } else {
                flux_ma3 <= (flux_med * 1.65).max(0.85)
                    || (win.score >= 55.0 && polished.n_partials >= 3 && cand_jitter_cents <= 6.0)
            }
        } else {
            flux_ma3 <= 0.85
                || (self.pending_onset && flux_ma3 <= 2.2 && win.score >= 80.0 && polished.n_partials >= 4)
        };
        let manual_locked = self.cfg.manual_string_index >= 0
            && (self.cfg.manual_string_index as usize) < (self.cfg.num_strings as usize).min(MAX_STRINGS);
        let mut switch_confirmed = false;
        let mut hold_old_frame = false;
        let next_hz = if !self.has_lock || self.pending_onset {
            let in_band = if quasi_stationary && polished.n_partials >= 2 {
                match self.stability_hz {
                    Some(prev) if (1200.0 * (raw_hz / prev.max(1.0)).log2()).abs() <= 12.0 => 1,
                    _ => 0,
                }
            } else {
                0
            };
            if in_band == 1 {
                let prev = self.stability_hz.unwrap_or(raw_hz);
                self.stability_hz = Some(0.5 * (prev + raw_hz));
                self.stability_accum_us = dt_onset_step(
                    self.stability_accum_us,
                    hop_dt_us,
                    1,
                    ONSET_STABILITY_HOLD_US,
                );
            } else if quasi_stationary && polished.n_partials >= 2 {
                self.stability_hz = Some(raw_hz);
                self.stability_accum_us = dt_onset_step(0, hop_dt_us, 1, ONSET_STABILITY_HOLD_US);
            } else {
                self.stability_hz = None;
                self.stability_accum_us = 0;
            }
            if onset_is_locked(self.stability_accum_us, ONSET_STABILITY_HOLD_US, self.attack_skip_rem_us) {
                let locked = self.stability_hz.unwrap_or(raw_hz);
                switch_confirmed = self.pending_onset;
                self.pending_onset = false;
                self.stability_hz = None;
                self.stability_accum_us = 0;
                self.smoother.seed(locked);
                Some(locked)
            } else {
                // During tentative low-flux onset, only withdraw the old locked display once the
                // candidate actually diverges (>50c) from the locked pitch (keeps single-note AM
                // swells rock-steady while guaranteeing zero wrong-target pairing on a new string).
                let cand_diverged = !self.has_lock
                    || (1200.0 * (raw_hz / self.last_freq_hz.max(1.0) as f64).log2()).abs() > 50.0;
                if cand_diverged {
                    if manual_locked {
                        self.commit_silent(SIGNAL_WEAK);
                    } else {
                        self.commit_identifying();
                    }
                }
                self.last_gate_state = 10;
                self.last_reject_reason = 10;
                None
            }
        } else {
            let current = self.last_freq_hz as f64;
            let diff_cents = 1200.0 * (raw_hz / current.max(1.0)).log2();
            let abs_cents = diff_cents.abs();
            if abs_cents > 50.0 {
                let within_locked_gauge = !manual_locked
                    && self.last_matched_idx >= 0
                    && self.last_target_hz > 0.0
                    && (1200.0 * (raw_hz / self.last_target_hz as f64).log2()).abs()
                        <= self.locked_gauge_hold_radius_cents(
                            self.last_matched_idx as usize,
                            raw_hz,
                            self.cfg.a4_milli_hz,
                        );
                let is_down_harmonic_ratio = if !manual_locked
                    && self.cfg.instrument != 3
                    && raw_hz < current
                {
                    let down_dc = 1200.0 * (current / raw_hz.max(1.0)).log2();
                    (down_dc - 702.0).abs() < 90.0
                        || (down_dc - 1200.0).abs() < 90.0
                        || (down_dc - 1902.0).abs() < 90.0
                        || (down_dc - 2400.0).abs() < 90.0
                } else {
                    false
                };
                let required_hold_us = if within_locked_gauge {
                    LOCKED_RANGE_SWITCH_HOLD_US
                } else if is_down_harmonic_ratio {
                    DOWN_HARMONIC_SWITCH_HOLD_US
                } else {
                    SWITCH_STABILITY_HOLD_US
                };
                let strong_candidate = quasi_stationary
                    && (env_ratio >= 0.35
                        || (!within_locked_gauge
                            && self.damped_rem_us > 0
                            && env_rms as f64 >= eff_gate * 2.5
                            && win.score >= 60.0
                            && polished.n_partials >= 3))
                    && polished.n_partials >= 2;
                let in_band = if strong_candidate {
                    match self.stability_hz {
                        Some(prev) if (1200.0 * (raw_hz / prev.max(1.0)).log2()).abs() <= 12.0 => 1,
                        _ => 0,
                    }
                } else {
                    0
                };
                if in_band == 1 {
                    let prev = self.stability_hz.unwrap_or(raw_hz);
                    self.stability_hz = Some(0.5 * (prev + raw_hz));
                    self.stability_accum_us = dt_onset_step(
                        self.stability_accum_us,
                        hop_dt_us,
                        1,
                        required_hold_us,
                    );
                } else if strong_candidate {
                    self.stability_hz = Some(raw_hz);
                    self.stability_accum_us = dt_onset_step(0, hop_dt_us, 1, required_hold_us);
                } else {
                    self.stability_hz = None;
                    self.stability_accum_us = 0;
                }
                if self.stability_accum_us >= required_hold_us {
                    let switched = self.stability_hz.unwrap_or(raw_hz);
                    self.stability_hz = None;
                    self.stability_accum_us = 0;
                    self.b_frozen = false;
                    self.b_ema = 0.0;
                    self.b_ema_valid = false;
                    self.already_chimed = false;
                    self.confirmed_in_tune = false;
                    self.in_tune_accum_us = 0;
                    self.peak_rms = env_rms;
                    self.decay_elapsed_us = 0;
                    self.damped_rem_us = 0;
                    self.smoother.seed(switched);
                    self.lock_hold_us = 0;
                    switch_confirmed = true;
                    Some(switched)
                } else if within_locked_gauge || is_down_harmonic_ratio {
                    // Inside locked string's dynamic gauge range or waiting out a non-onset downward
                    // harmonic/sub-harmonic hold: keep OLD atomic Locked tuple intact!
                    hold_old_frame = true;
                    self.last_gate_state = 12;
                    self.last_reject_reason = 0;
                    Some(current)
                } else {
                    // Outside locked string's gauge range (switching strings): emit explicit Identifying
                    // state (~120 ms) and withdraw direction/chime/completion instead of pairing new
                    // frequency with old target string!
                    self.commit_identifying();
                    self.last_gate_state = 10;
                    self.last_reject_reason = 10;
                    None
                }
            } else {
                self.stability_hz = None;
                self.stability_accum_us = 0;
                // Guard against weak decay-tail jumps (>12c on <0.35 envelope or single partial)
                if abs_cents > 12.0 && (env_ratio < 0.35 || polished.n_partials < 2) {
                    Some(current)
                } else {
                    if self.smoother.smoothed().is_none() {
                        self.smoother.seed(current);
                    }
                    let win_snr_db = (win.total_exc_db / (win.n_supported.max(1) as f64)).clamp(0.0, 35.0);
                    self.smoother.push(raw_hz, conf, hop_dt_us, 0, win_snr_db, env_ratio)
                }
            }
        };

        if let Some(smoothed_hz) = next_hz {
            if hold_old_frame {
                // Keep previously committed atomic Locked tuple unchanged while holding inside gauge range.
                return false;
            }
            let a4_hz = (self.cfg.a4_milli_hz as f64) * 0.001;
            // Tap settled frequency *before* resolve_atomic_match() so high capos (4..12)
            // are observed cleanly without being dropped as out-of-band.
            self.lock_hold_us = self.lock_hold_us.saturating_add(hop_dt_us);
            self.capo_detector.observe(
                smoothed_hz,
                a4_hz,
                polished.n_partials,
                conf,
                self.lock_hold_us,
                &self.cfg.string_midis[..capo_n],
                self.cfg.instrument == 3,
            );
            let detected_midi = (69.0 + 12.0 * (smoothed_hz / a4_hz).log2()).round() as i32;
            match self.resolve_atomic_match(smoothed_hz, self.cfg.a4_milli_hz, hop_dt_us, switch_confirmed) {
                AtomicStringMatch::Identifying => {
                    self.commit_identifying();
                    self.last_gate_state = 10;
                    self.last_reject_reason = 10;
                }
                AtomicStringMatch::WrongString { target_idx, target_hz } => {
                    self.confirmed_in_tune = false;
                    self.in_tune_accum_us = 0;
                    self.already_chimed = false;
                    self.last_dir = 0;
                    self.last_matched_idx = target_idx;
                    self.last_target_hz = target_hz as f32;
                    self.last_cents = 0.0;
                    self.last_confidence = conf as f32;
                    self.last_midi = detected_midi;
                    self.last_signal_state = SIGNAL_WRONG_STRING;
                    self.last_decay_frozen = false;
                    self.emitted = EmittedDecision::WrongString {
                        target_idx,
                        target_hz: target_hz as f32,
                        detected_hz: smoothed_hz as f32,
                        detected_midi,
                        confidence: conf as f32,
                    };
                    self.last_gate_state = 12;
                    self.last_reject_reason = 0;
                }
                AtomicStringMatch::Matched { idx: matched_idx, target_hz, cents } => {
                    let raw_signed_cc = ((cents * 100.0).round() as i64 + CENTS_ZERO_OFFSET_CC as i64)
                        .clamp(0, (CENTS_ZERO_OFFSET_CC * 2) as i64) as u64;
                    let prev_signed_cc = if !self.has_lock || matched_idx != self.last_matched_idx {
                        raw_signed_cc
                    } else {
                        self.last_display_cents_signed_cc
                    };
                    let deadband_cc = if self.cfg.tolerance_centi_cents <= 200 {
                        PRO_DISPLAY_DEADBAND_CC
                    } else {
                        DISPLAY_DEADBAND_CC
                    };
                    let disp_signed_cc = display_deadband(prev_signed_cc, raw_signed_cc, deadband_cc);
                    self.last_display_cents_signed_cc = disp_signed_cc;
                    let disp_cents = (disp_signed_cc as i64 - CENTS_ZERO_OFFSET_CC as i64) as f64 * 0.01;
                    let disp_abs_cc = disp_signed_cc.abs_diff(CENTS_ZERO_OFFSET_CC);
                    let tol_cc = register_effective_tol_cc(self.cfg.tolerance_centi_cents as u64, target_hz);
                    let exit_hyst_cc = ((tol_cc as f64) * 0.45).round() as u64;
                    let exit_hyst_cc = exit_hyst_cc.max(DIRECTION_EXIT_HYST_CC);
                    let enter_hold_us = cycle_aware_enter_hold_us(target_hz);
                    let chime_hold_us = 250_000_u64.max(enter_hold_us.saturating_add(80_000));

                    let dir = if self.confirmed_in_tune && matched_idx == self.last_matched_idx {
                        let next_dir = direction_hysteresis(
                            3,
                            disp_abs_cc,
                            disp_cents > 0.0,
                            tol_cc,
                            exit_hyst_cc,
                        );
                        if next_dir == 3 {
                            self.in_tune_accum_us = self.in_tune_accum_us.saturating_add(hop_dt_us);
                            self.out_of_tune_accum_us = 0;
                        } else {
                            self.confirmed_in_tune = false;
                            self.in_tune_accum_us = 0;
                            self.out_of_tune_accum_us = self.out_of_tune_accum_us.saturating_add(hop_dt_us);
                            if self.out_of_tune_accum_us >= CHIME_UNLATCH_HOLD_US {
                                self.set_string_chimed(matched_idx, false);
                                self.out_of_tune_accum_us = 0;
                            }
                        }
                        next_dir
                    } else if disp_abs_cc <= tol_cc {
                        self.out_of_tune_accum_us = 0;
                        self.in_tune_accum_us = self.in_tune_accum_us.saturating_add(hop_dt_us);
                        if self.in_tune_accum_us >= enter_hold_us {
                            self.confirmed_in_tune = true;
                            3
                        } else {
                            0
                        }
                    } else {
                        self.confirmed_in_tune = false;
                        self.in_tune_accum_us = 0;
                        if disp_abs_cc > tol_cc.saturating_add(exit_hyst_cc) {
                            self.out_of_tune_accum_us = self.out_of_tune_accum_us.saturating_add(hop_dt_us);
                            if self.out_of_tune_accum_us >= CHIME_UNLATCH_HOLD_US {
                                self.set_string_chimed(matched_idx, false);
                                self.out_of_tune_accum_us = 0;
                            }
                        } else {
                            self.out_of_tune_accum_us = 0;
                        }
                        if disp_cents > 0.0 { 2 } else { 1 }
                    };

                    self.last_dir = dir;
                    self.last_matched_idx = matched_idx;
                    self.last_freq_hz = smoothed_hz as f32;
                    self.last_target_hz = target_hz as f32;
                    self.last_cents = disp_cents as f32;
                    self.last_confidence = conf as f32;
                    self.last_midi = detected_midi;
                    self.has_lock = true;
                    self.last_signal_state = SIGNAL_PITCH;
                    self.last_decay_frozen = false;
                    self.emitted = EmittedDecision::Locked {
                        idx: matched_idx,
                        freq_hz: smoothed_hz as f32,
                        target_hz: target_hz as f32,
                        cents: disp_cents as f32,
                        confidence: conf as f32,
                        midi: detected_midi,
                        dir: dir as u8,
                        decay_frozen: false,
                    };
                    self.last_gate_state = 12;
                    self.last_reject_reason = 0;
                    self.sequencer.record_mic_observation(self.last_midi, conf as f32, self.sample_rate);

                    if dir == 3
                        && self.confirmed_in_tune
                        && self.cfg.sound_enabled
                        && chime_should_fire(
                            true,
                            self.in_tune_accum_us,
                            chime_hold_us,
                            self.is_string_chimed(matched_idx),
                            self.chime_cooldown_rem_us,
                        )
                    {
                        chime_triggered = true;
                        self.set_string_chimed(matched_idx, true);
                        self.chime_cooldown_rem_us = 1_500_000;
                        self.synth.trigger_chime();
                        self.blank_rem_us = chime_blank_update(
                            self.blank_rem_us,
                            0,
                            true,
                            self.cfg.route_is_speaker,
                            (self.cfg.chime_blank_ms as u64) * 1000,
                        );
                    }
                }
            }
        }

        chime_triggered
    }

    fn build_synth_only_frame(&self, metro_flags: u8) -> TunerFrame {
        self.build_frame_from_emitted(false, self.blank_rem_us > 0, metro_flags)
    }

    /// Advance metronome & synth only (used on capture underrun so mic DSP state is never corrupted).
    /// Zero heap allocations, zero locks.
    pub fn process_synth_only(
        &mut self,
        n_frames: usize,
        synth_out: Option<&mut [f32]>,
    ) -> TunerFrame {
        self.frame_index = self.frame_index.saturating_add(1);
        let metro_flags = self.advance_metro_and_synth(n_frames, synth_out);
        self.build_synth_only_frame(metro_flags)
    }

    /// Stereo variant of `process_synth_only`: writes interleaved `[L0, R0, ...]` frames.
    pub fn process_synth_only_stereo(
        &mut self,
        n_frames: usize,
        synth_out_stereo: Option<&mut [f32]>,
    ) -> TunerFrame {
        self.frame_index = self.frame_index.saturating_add(1);
        let metro_flags = self.advance_metro_and_synth_stereo(n_frames, synth_out_stereo);
        self.build_synth_only_frame(metro_flags)
    }

    /// Process one audio block: 0 heap allocations, 0 locks.
    pub fn process_block(
        &mut self,
        mic_in: &[f32],
        synth_out: Option<&mut [f32]>,
    ) -> TunerFrame {
        let n_frames = mic_in.len();
        self.frame_index = self.frame_index.saturating_add(1);
        self.last_hop_ran = false;
        let metro_flags = self.advance_metro_and_synth(n_frames, synth_out);
        self.process_mic_and_build_frame(mic_in, metro_flags)
    }

    /// Stereo variant of `process_block`: writes interleaved `[L0, R0, ...]` synth frames.
    pub fn process_block_stereo(
        &mut self,
        mic_in: &[f32],
        synth_out_stereo: Option<&mut [f32]>,
    ) -> TunerFrame {
        let n_frames = mic_in.len();
        self.frame_index = self.frame_index.saturating_add(1);
        self.last_hop_ran = false;
        let metro_flags = self.advance_metro_and_synth_stereo(n_frames, synth_out_stereo);
        self.process_mic_and_build_frame(mic_in, metro_flags)
    }

    fn process_mic_and_build_frame(&mut self, mic_in: &[f32], metro_flags: u8) -> TunerFrame {
        let n_frames = mic_in.len();
        let dt_us = ((n_frames as u128 * 1_000_000) / self.sample_rate as u128) as u64;

        self.chime_cooldown_rem_us = self.chime_cooldown_rem_us.saturating_sub(dt_us);
        self.update_crosstalk_telemetry(dt_us);
        self.blank_rem_us = chime_blank_update(
            self.blank_rem_us,
            dt_us,
            false,
            self.cfg.route_is_speaker,
            (self.cfg.chime_blank_ms as u64) * 1000,
        );

        // 2. Always push mic samples through DC blocker, band-pass, bass decimator, and
        // band-passed envelope followers (even during chime blanking so rings stay fresh!).
        let target_hop = ((self.sample_rate as usize) / 50).max(256);
        let hop_dt_us = ((target_hop as u128 * 1_000_000) / self.sample_rate as u128) as u64;
        let is_blanked = self.blank_rem_us > 0;
        if self.was_blanked && !is_blanked {
            // Re-acquire fresh evidence after chime blanking finishes (never reuse pre-blank lock).
            self.reset_after_blanking();
        }
        self.was_blanked = is_blanked;
        let mut chime_triggered = false;

        for &raw in mic_in {
            let dc = self.dc_blocker.process_sample(raw);
            // Gentle 28 Hz HPF only (NO 1100 Hz LPF blindfold — preserves H1..H8 for harmonic scoring & E4 dipole)
            let hp_s = self.hp.process_sample(dc);
            let hp_d = hp_s as f64;
            let sq = hp_d * hp_d;
            self.env_fast_sq += self.alpha_fast * (sq - self.env_fast_sq);
            self.env_slow_sq += self.alpha_slow * (sq - self.env_slow_sq);

            self.full_ring[self.full_head] = hp_s;
            self.full_head = (self.full_head + 1) % FULL_RING_CAP;
            if self.full_filled < FULL_RING_CAP { self.full_filled += 1; }
            if self.sample_rate == 96_000 {
                let aa = self.sr96_decim_lp.process_sample(hp_s);
                self.sr96_phase += 1;
                if self.sr96_phase >= 2 {
                    self.sr96_phase = 0;
                    self.ring_48k[self.ring_48k_head] = aa;
                    self.ring_48k_head = (self.ring_48k_head + 1) % ANALYSIS_48K_CAP;
                    if self.ring_48k_filled < ANALYSIS_48K_CAP { self.ring_48k_filled += 1; }
                }
            }
            if let Some(dec) = self.decimator.push(dc) {
                self.bass_ring[self.bass_head] = dec;
                self.bass_head = (self.bass_head + 1) % BASS_RING_CAP;
                if self.bass_filled < BASS_RING_CAP { self.bass_filled += 1; }
            }

            self.hop_accum_frames += 1;
            if self.hop_accum_frames >= target_hop {
                self.hop_accum_frames = 0;
                if self.run_hop(hop_dt_us, self.blank_rem_us > 0) {
                    chime_triggered = true;
                }
            }
        }

        if is_blanked {
            self.last_gate_state = 2;
            self.last_reject_reason = 2;
        }

        self.build_frame_from_emitted(chime_triggered, is_blanked, metro_flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reentrant_high_g_ukulele_uses_pitch_extremes_for_auto_match_bands() {
        let mut p = TonusPipeline::new(48_000).unwrap();
        let mut cfg = p.cfg;
        cfg.instrument = 2; // ukulele
        cfg.manual_string_index = -1;
        cfg.num_strings = 4;
        cfg.string_midis[..4].copy_from_slice(&[67, 60, 64, 69]); // G4, C4, E4, A4
        p.set_config(cfg);

        // Actual lowest string C4 (index 1) gets the 550c flat band.
        let c4_flat_350 = midi_to_hz(60, 440_000, 0) * 2.0_f64.powf(-350.0 / 1200.0);
        assert_eq!(p.match_string(c4_flat_350, 440_000, 200_000, false).0, 1);

        // Actual highest string A4 (index 3) gets the 250c sharp band.
        let a4_sharp_220 = midi_to_hz(69, 440_000, 0) * 2.0_f64.powf(220.0 / 1200.0);
        assert_eq!(p.match_string(a4_sharp_220, 440_000, 200_000, false).0, 3);

        // Re-entrant index-0 string that is NOT the lowest pitch must NOT receive the 550c flat band.
        p.last_matched_idx = -1;
        cfg.string_midis[..4].copy_from_slice(&[74, 58, 62, 77]);
        p.set_config(cfg);
        let idx0_flat_250 = midi_to_hz(74, 440_000, 0) * 2.0_f64.powf(-250.0 / 1200.0);
        assert_eq!(p.match_string(idx0_flat_250, 440_000, 200_000, false).0, -1);
        let idx1_flat_350 = midi_to_hz(58, 440_000, 0) * 2.0_f64.powf(-350.0 / 1200.0);
        assert_eq!(p.match_string(idx1_flat_350, 440_000, 200_000, false).0, 1);
    }

    #[test]
    fn locked_string_holds_inside_gauge_range_without_fresh_onset() {
        let mut p = TonusPipeline::new(48_000).unwrap();
        let mut cfg = p.cfg;
        cfg.instrument = 0; // guitar standard E2 A2 D3 G3 B3 E4
        cfg.manual_string_index = -1;
        cfg.num_strings = 6;
        cfg.string_midis[..6].copy_from_slice(&[40, 45, 50, 55, 59, 64]);
        p.set_config(cfg);

        // Lock onto G3 (index 3, MIDI 55).
        let g3 = midi_to_hz(55, 440_000, 0);
        let (idx, _, _) = p.match_string(g3, 440_000, 200_000, true);
        assert_eq!(idx, 3);
        p.has_lock = true;
        p.last_matched_idx = idx;

        // Without a fresh onset, drifting +210c sharp (closer to B3 than G3, yet still inside b G # +-230c)
        // must keep target string G3 (index 3) locked even after repeated hops.
        let g3_sharp_210 = g3 * 2.0_f64.powf(210.0 / 1200.0);
        for _ in 0..30 {
            let (m, _, cents) = p.match_string(g3_sharp_210, 440_000, 20_000, false);
            assert_eq!(m, 3, "G3+210c drifted off G3 without fresh onset");
            assert!((cents - 210.0).abs() < 0.2);
        }

        // Beyond +-230c without a fresh onset, brief excursions (< 120 ms) must still hold G3,
        // and a sustained excursion (>= 120 ms) must switch cleanly to B3.
        let b3 = midi_to_hz(59, 440_000, 0);
        for _ in 0..5 {
            let (m, _, _) = p.match_string(b3, 440_000, 20_000, false);
            assert_eq!(m, 3, "transient B3 (< 120 ms) without onset hijacked locked G3");
        }
        let (m, _, cents) = p.match_string(b3, 440_000, 40_000, false);
        assert_eq!(m, 4, "sustained B3 (>= 120 ms) without onset must switch cleanly");
        assert!(cents.abs() < 0.2);

        // A genuine fresh pluck onset on G3 switches back immediately.
        let (m, _, cents) = p.match_string(g3, 440_000, 20_000, true);
        assert_eq!(m, 3, "fresh pluck on G3 must switch cleanly");
        assert!(cents.abs() < 0.2);

        // Narrow-interval tunings (200c spacing): Ukulele high-G G4-A4 and DADGAD G3-A3.
        // Hold slightly past the 100c midpoint (+120c <= 135c), but NEVER swallow an in-tune neighbor (+200c).
        let mut uke = TonusPipeline::new(48_000).unwrap();
        let mut ucfg = uke.cfg;
        ucfg.instrument = 2; // ukulele G4 C4 E4 A4
        ucfg.manual_string_index = -1;
        ucfg.num_strings = 4;
        ucfg.string_midis[..4].copy_from_slice(&[67, 60, 64, 69]);
        uke.set_config(ucfg);
        let g4 = midi_to_hz(67, 440_000, 0);
        let a4 = midi_to_hz(69, 440_000, 0);
        let (uidx, _, _) = uke.match_string(g4, 440_000, 200_000, true);
        assert_eq!(uidx, 0);
        uke.has_lock = true;
        uke.last_matched_idx = uidx;
        let g4_sharp_120 = g4 * 2.0_f64.powf(120.0 / 1200.0);
        for _ in 0..10 {
            assert_eq!(uke.match_string(g4_sharp_120, 440_000, 20_000, false).0, 0);
        }
        let mut switched_to_a4 = false;
        for _ in 0..8 {
            if uke.match_string(a4, 440_000, 20_000, false).0 == 3 {
                switched_to_a4 = true;
                break;
            }
        }
        assert!(switched_to_a4, "ukulele G4 lock swallowed in-tune neighbor A4 (200c away)");

        let mut dadgad = TonusPipeline::new(48_000).unwrap();
        let mut dcfg = dadgad.cfg;
        dcfg.instrument = 0; // guitar DADGAD D2 A2 D3 G3 A3 D4
        dcfg.manual_string_index = -1;
        dcfg.num_strings = 6;
        dcfg.string_midis[..6].copy_from_slice(&[38, 45, 50, 55, 57, 62]);
        dadgad.set_config(dcfg);
        let a3 = midi_to_hz(57, 440_000, 0);
        let (didx, _, _) = dadgad.match_string(g3, 440_000, 200_000, true);
        assert_eq!(didx, 3);
        dadgad.has_lock = true;
        dadgad.last_matched_idx = didx;
        let mut switched_to_a3 = false;
        for _ in 0..8 {
            if dadgad.match_string(a3, 440_000, 20_000, false).0 == 4 {
                switched_to_a3 = true;
                break;
            }
        }
        assert!(switched_to_a3, "DADGAD G3 lock swallowed in-tune neighbor A3 (200c away)");
    }

    #[test]
    fn locked_string_ignores_transient_non_onset_harmonic_blip_in_pipeline() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        p.set_config(cfg);

        let g3 = midi_to_hz(55, 440_000, 0);
        let g3_sharp_180 = g3 * 2.0_f64.powf(180.0 / 1200.0);
        let two_pi = 2.0 * std::f64::consts::PI;
        let sample = |t: f64, f0: f64, amp: f64| -> f32 {
            let s = amp
                * (0.55 * (two_pi * f0 * t).sin()
                    + 1.0 * (two_pi * 2.0 * f0 * t).sin()
                    + 0.70 * (two_pi * 3.0 * f0 * t).sin()
                    + 0.40 * (two_pi * 4.0 * f0 * t).sin());
            s.clamp(-1.0, 1.0) as f32
        };

        let mut wav = Vec::with_capacity(sr as usize * 2);
        let mut locked_g3 = false;
        let mut saw_raw_excursion = false;
        let mut saw_onset_during_blip = false;
        for i in 0..(sr as usize * 2) {
            let t = i as f64 / sr as f64;
            // Sustain G3, then crossfade cleanly to G3+180c (within +-230c lock window, > 50c switch threshold)
            // for 240 ms (< 380 ms LOCKED_RANGE_SWITCH_HOLD_US) and back, keeping envelope continuous.
            let fade = if t >= 0.9 && t < 1.14 {
                let x = (t - 0.9) / 0.24;
                (std::f64::consts::PI * x).sin().powi(2)
            } else {
                0.0
            };
            let g_amp = 0.28 * (-t * 0.20).exp() * (1.0 - fade);
            let s_amp = 0.28 * (-t * 0.20).exp() * fade;
            wav.push((sample(t, g3, g_amp) + sample(t, g3_sharp_180, s_amp)).clamp(-1.0, 1.0));
        }
        for (idx, chunk) in wav.chunks_exact(960).enumerate() {
            let f = p.process_block(chunk, None);
            let t_s = ((idx + 1) * 960) as f64 / sr as f64;
            if t_s >= 0.45 && t_s < 0.9 && f.signal_state == 5 && f.matched_string_index == 3 {
                locked_g3 = true;
            }
            if t_s >= 0.9 && t_s <= 1.2 {
                if p.last_onset_fired {
                    saw_onset_during_blip = true;
                }
                let raw_cents = (1200.0 * (p.last_raw_hz as f64 / g3).log2()).abs();
                if raw_cents > 60.0 {
                    saw_raw_excursion = true;
                }
            }
            if locked_g3 && t_s >= 0.5 && t_s <= 1.6 && f.signal_state == 5 {
                assert_eq!(
                    f.matched_string_index, 3,
                    "flickered off G3 at t={t_s:.2}s to idx={} ({} Hz)",
                    f.matched_string_index, f.frequency_hz
                );
                assert!(
                    (1200.0 * (f.frequency_hz as f64 / g3).log2()).abs() < 40.0,
                    "displayed frequency jumped inside lock window at t={t_s:.2}s: {} Hz",
                    f.frequency_hz
                );
            }
        }
        assert!(locked_g3, "expected pipeline to lock onto G3 before blip");
        assert!(saw_raw_excursion, "test fixture must actually drive raw_hz > 60c away from G3 to exercise hold");
        assert!(!saw_onset_during_blip, "test fixture should remain non-onset during smooth excursion");
    }

    #[test]
    fn ukulele_profile_covers_low_g_flat_tracking() {
        let prof = acoustic_profile(2, 1);
        assert!(prof.min_freq_hz <= 150.0, "Low-G flat tracking clipped: {}", prof.min_freq_hz);
        assert!(prof.high_pass_hz <= 120.0);
    }

    fn synth_tone(sr: u32, start_s: f64, dur_s: f64, f0: f64, amp: f64) -> Vec<f32> {
        let two_pi = 2.0 * std::f64::consts::PI;
        let n = (sr as f64 * dur_s).round() as usize;
        let mut out = vec![0.0_f32; n];
        for (i, dst) in out.iter_mut().enumerate() {
            let t = i as f64 / sr as f64;
            if t >= start_s {
                let dt = t - start_s;
                let atk = (dt / 0.005).min(1.0);
                let s = amp
                    * atk
                    * (0.60 * (two_pi * f0 * dt).sin()
                        + 1.0 * (two_pi * 2.0 * f0 * dt).sin()
                        + 0.65 * (two_pi * 3.0 * f0 * dt).sin()
                        + 0.35 * (two_pi * 4.0 * f0 * dt).sin());
                *dst = s.clamp(-1.0, 1.0) as f32;
            }
        }
        out
    }

    #[test]
    fn atomic_switch_emits_identifying_and_never_pairs_old_target() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        p.set_config(cfg);

        let d3 = midi_to_hz(50, 440_000, 0);
        let a2 = midi_to_hz(45, 440_000, 0);
        let mut wav = vec![0.0_f32; sr as usize * 2];
        for (i, dst) in wav.iter_mut().enumerate() {
            let t = i as f64 / sr as f64;
            let two_pi = 2.0 * std::f64::consts::PI;
            let s = if t < 0.8 {
                0.28 * (0.6 * (two_pi * d3 * t).sin()
                    + (two_pi * 2.0 * d3 * t).sin()
                    + 0.6 * (two_pi * 3.0 * d3 * t).sin())
            } else {
                let dt = t - 0.8;
                let atk = (dt / 0.005).min(1.0);
                0.28 * atk
                    * (0.6 * (two_pi * a2 * dt).sin()
                        + (two_pi * 2.0 * a2 * dt).sin()
                        + 0.6 * (two_pi * 3.0 * a2 * dt).sin())
            };
            *dst = s.clamp(-1.0, 1.0) as f32;
        }

        let mut locked_d3 = false;
        let mut saw_identifying = false;
        let mut locked_a2 = false;
        for chunk in wav.chunks_exact(512) {
            let f = p.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && f.matched_string_index == 2 {
                locked_d3 = true;
            }
            if locked_d3 && !locked_a2 && f.signal_state == SIGNAL_IDENTIFYING {
                saw_identifying = true;
                assert_eq!(f.direction, 0);
                assert!(!f.in_tune);
                assert!(!f.chime_triggered);
                assert_eq!(f.matched_string_index, -1);
                assert_eq!(f.frequency_hz, 0.0);
            }
            if f.signal_state == SIGNAL_PITCH {
                assert!(
                    f.cents.abs() <= 230.0,
                    "paired new frequency {} Hz with old target {} Hz ({:.2}c)",
                    f.frequency_hz,
                    f.target_frequency_hz,
                    f.cents
                );
                if f.matched_string_index == 1 {
                    locked_a2 = true;
                }
            }
        }
        assert!(locked_d3 && saw_identifying && locked_a2);
    }

    #[test]
    fn manual_lock_wrong_string_keeps_target_and_never_auto_switches() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        cfg.manual_string_index = 2; // D3
        p.set_config(cfg);

        let a2 = midi_to_hz(45, 440_000, 0);
        let d3 = midi_to_hz(50, 440_000, 0);
        let wav = synth_tone(sr, 0.0, 1.2, a2, 0.25);
        let mut saw_wrong = false;
        for chunk in wav.chunks_exact(512) {
            let f = p.process_block(chunk, None);
            assert_ne!(f.signal_state, SIGNAL_PITCH, "manual D3 must never lock onto A2");
            if f.signal_state == SIGNAL_WRONG_STRING {
                saw_wrong = true;
                assert_eq!(f.matched_string_index, 2);
                assert!((f.target_frequency_hz - d3 as f32).abs() < 0.2);
                assert_eq!(f.direction, 0);
                assert_eq!(f.cents, 0.0);
                assert!(!f.in_tune);
            }
        }
        assert!(saw_wrong, "expected SIGNAL_WRONG_STRING prompt");
    }

    #[test]
    fn register_tol_and_cycle_hold_match_plan_spec() {
        // Pro tight mode (<= 2.0c) stays strictly flat across all registers.
        assert_eq!(register_effective_tol_cc(200, 27.5), 200);
        assert_eq!(register_effective_tol_cc(100, 41.2), 100);
        // Standard 4.0c anchors A2..E5 at 4.0c exact and widens gently below A2 up to 8.0c.
        assert_eq!(register_effective_tol_cc(400, 659.25), 400);
        assert_eq!(register_effective_tol_cc(400, 110.0), 400);
        assert!((register_effective_tol_cc(400, 82.407) as i64 - 492).abs() <= 2);
        assert!((register_effective_tol_cc(400, 41.203) as i64 - 712).abs() <= 2);
        assert_eq!(register_effective_tol_cc(400, 27.5), 800);
        // Valid user settings above 8.0c (up to 15.0c / 1500 cc) must never panic.
        assert_eq!(register_effective_tol_cc(1000, 82.407), 1000);
        assert_eq!(register_effective_tol_cc(1500, 27.5), 1500);
        // Cycle-aware enter hold bounded to [120 ms, 260 ms].
        assert_eq!(cycle_aware_enter_hold_us(329.63), 120_000);
        assert!((cycle_aware_enter_hold_us(110.0) as i64 - 145_455).abs() <= 10);
        assert!((cycle_aware_enter_hold_us(82.407) as i64 - 194_158).abs() <= 10);
        assert_eq!(cycle_aware_enter_hold_us(27.5), 260_000);
    }

    #[test]
    fn in_tune_enter_hold_150ms_and_exit_hysteresis_2c() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        cfg.tolerance_centi_cents = 400; // +-4c
        p.set_config(cfg);

        let a2 = midi_to_hz(45, 440_000, 0);
        let two_pi = 2.0 * std::f64::consts::PI;
        let mut phase = 0.0_f64;
        let mut first_sig5_ms = None;
        let mut first_in_tune_ms = None;
        let mut exit_cents = None;

        for b in 0..((sr as usize * 3) / 512) {
            let t_s = (b * 512) as f64 / sr as f64;
            let cents_off = if t_s < 1.2 {
                0.0
            } else {
                ((t_s - 1.2) / 1.8) * 10.0
            };
            let f0 = a2 * 2.0_f64.powf(cents_off / 1200.0);
            let mut blk = [0.0_f32; 512];
            for s in blk.iter_mut() {
                phase += two_pi * f0 / sr as f64;
                *s = (0.25 * (0.6 * phase.sin() + (2.0 * phase).sin() + 0.6 * (3.0 * phase).sin())) as f32;
            }
            let f = p.process_block(&blk, None);
            let t_ms = ((b + 1) * 512) as f64 * 1000.0 / sr as f64;
            if f.signal_state == SIGNAL_PITCH && first_sig5_ms.is_none() {
                first_sig5_ms = Some(t_ms);
            }
            if f.in_tune && first_in_tune_ms.is_none() {
                first_in_tune_ms = Some(t_ms);
            }
            if first_in_tune_ms.is_some() && exit_cents.is_none() && t_s >= 1.2 && !f.in_tune && f.direction == 2 {
                exit_cents = Some(f.cents);
            }
        }
        let hold_ms = first_in_tune_ms.unwrap() - first_sig5_ms.unwrap();
        assert!(hold_ms >= 120.0 && hold_ms <= 200.0, "expected ~150ms in-tune enter hold, got {hold_ms:.1}ms");
        let ec = exit_cents.expect("expected exit from in-tune during +10c sweep");
        assert!(ec >= 5.5 && ec <= 8.0, "expected +6c (+2c exit hysteresis), got {ec:.2}c");
    }

    #[test]
    fn muted_old_string_recovers_quiet_new_string() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        p.set_config(cfg);

        let g3 = midi_to_hz(55, 440_000, 0);
        let d3 = midi_to_hz(50, 440_000, 0);
        let two_pi = 2.0 * std::f64::consts::PI;
        let mut wav = vec![0.0_f32; sr as usize * 2];
        for (i, dst) in wav.iter_mut().enumerate() {
            let t = i as f64 / sr as f64;
            let mut s = 0.0_f64;
            if t < 1.0 {
                s += 0.32 * (0.6 * (two_pi * g3 * t).sin()
                    + (two_pi * 2.0 * g3 * t).sin()
                    + 0.65 * (two_pi * 3.0 * g3 * t).sin()
                    + 0.35 * (two_pi * 4.0 * g3 * t).sin());
            }
            if t >= 0.7 {
                let dt = t - 0.7;
                let atk = (dt / 0.005).min(1.0);
                s += 0.055 * atk
                    * (0.6 * (two_pi * d3 * dt).sin()
                        + (two_pi * 2.0 * d3 * dt).sin()
                        + 0.65 * (two_pi * 3.0 * d3 * dt).sin()
                        + 0.35 * (two_pi * 4.0 * d3 * dt).sin());
            }
            *dst = s.clamp(-1.0, 1.0) as f32;
        }

        let mut recovered_ms = None;
        for (b, chunk) in wav.chunks_exact(512).enumerate() {
            let f = p.process_block(chunk, None);
            let t_ms = ((b + 1) * 512) as f64 * 1000.0 / sr as f64;
            if t_ms >= 1000.0 && f.signal_state == SIGNAL_PITCH && f.matched_string_index == 2 && recovered_ms.is_none() {
                recovered_ms = Some(t_ms - 1000.0);
            }
        }
        let lat = recovered_ms.expect("quiet D3 must recover after loud G3 is muted");
        assert!(lat <= 350.0, "expected mute recovery <= 350ms, got {lat:.1}ms");
    }

    #[test]
    fn effective_band_bounds_locks_standards_and_covers_extended_ranges() {
        let make_cfg = |inst: u8, mat: u8, midis: &[i32]| {
            let mut arr = [0i32; MAX_STRINGS];
            arr[..midis.len()].copy_from_slice(midis);
            RuntimeConfig {
                instrument: inst,
                string_material: mat,
                num_strings: midis.len() as u8,
                string_midis: arr,
                ..RuntimeConfig::default()
            }
        };

        // Regression lock: standard 6-string guitar steel & 5-string bass remain bit-identical.
        let std_g = make_cfg(0, 0, &[40, 45, 50, 55, 59, 64]);
        let g_prof = acoustic_profile(0, 0);
        assert_eq!(effective_band_bounds(g_prof, &std_g), (68.0, 780.0, 28.0, false, false));

        let std_b5 = make_cfg(1, 0, &[23, 28, 33, 38, 43]);
        let b_prof = acoustic_profile(1, 0);
        assert_eq!(effective_band_bounds(b_prof, &std_b5), (26.0, 320.0, 22.0, true, false));

        let std_u = make_cfg(2, 1, &[67, 60, 64, 69]);
        let u_prof = acoustic_profile(2, 1);
        assert_eq!(effective_band_bounds(u_prof, &std_u), (140.0, 980.0, 120.0, false, false));

        // 8-string Drop E (E1 = 41.20 Hz) must not clip at 42 Hz.
        let g8_e = make_cfg(0, 0, &[28, 35, 40, 45, 50, 55, 59, 64]);
        let (min_hz, max_hz, hp_hz, use_bass, allow_sw) = effective_band_bounds(g_prof, &g8_e);
        assert!(min_hz < 30.0 && hp_hz < 25.0 && !use_bass && allow_sw, "g8 drop E bounds: {:?}", (min_hz, max_hz, hp_hz, use_bass, allow_sw));

        // Bass 5-string Drop A (A0 = 27.50 Hz, -100c = 25.96 Hz).
        let b5_a = make_cfg(1, 0, &[21, 28, 33, 38, 43]);
        let (min_hz, _, hp_hz, use_bass, _) = effective_band_bounds(b_prof, &b5_a);
        assert!(min_hz <= 24.0 && hp_hz <= 19.0 && use_bass, "bass drop A bounds: {min_hz}, {hp_hz}");

        // Baritone ukulele D3 (146.83 Hz, -90c = 139.4 Hz) covered under both guitar and ukulele profiles.
        let uke_bar_g = make_cfg(0, 1, &[50, 55, 59, 64]);
        let (min_g, _, hp_g, _, _) = effective_band_bounds(acoustic_profile(0, 1), &uke_bar_g);
        assert!(min_g <= 100.0 && hp_g <= 80.0);
        let uke_bar_u = make_cfg(2, 1, &[50, 55, 59, 64]);
        let (min_u, _, hp_u, _, _) = effective_band_bounds(u_prof, &uke_bar_u);
        assert!(min_u <= 100.0 && hp_u <= 80.0);

        // Violin/Mandolin E5 (659.26 Hz) and capoed A5 (880.0 Hz) keep ample upper headroom.
        let violin = make_cfg(2, 0, &[55, 62, 69, 76]);
        let (_, max_v, _, _, _) = effective_band_bounds(acoustic_profile(2, 0), &violin);
        assert!(max_v >= 950.0);
        let violin_capo5 = make_cfg(2, 0, &[60, 67, 74, 81]);
        let (_, max_vc, _, _, _) = effective_band_bounds(acoustic_profile(2, 0), &violin_capo5);
        assert!(max_vc >= 1200.0);

        // Chromatic covers A0 through E5+.
        let chrom = make_cfg(3, 0, &[]);
        assert_eq!(effective_band_bounds(acoustic_profile(3, 0), &chrom), (23.5, 1400.0, 20.0, false, true));
    }

    #[test]
    fn unison_pair_tie_break_advances_after_chime_without_sustain_flicker() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        let g12 = [52, 40, 57, 45, 62, 50, 67, 55, 59, 59, 64, 64];
        cfg.num_strings = 12;
        cfg.string_midis = g12;
        p.set_config(cfg);

        let b3 = midi_to_hz(59, 440_000, 0);
        // Fresh acquisition picks first B3 peg (idx=8).
        match p.resolve_atomic_match(b3, 440_000, 20_000, true) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 8),
            _ => panic!("expected B3 match"),
        }
        p.has_lock = true;
        p.last_matched_idx = 8;
        p.set_string_chimed(8, true);

        // While still sustaining peg 8 (switch_confirmed=false), stay locked on 8 (zero flicker).
        match p.resolve_atomic_match(b3, 440_000, 20_000, false) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 8),
            _ => panic!("expected sustain hold on peg 8"),
        }

        // On fresh onset (switch_confirmed=true), advance automatically to untuned partner idx=9!
        match p.resolve_atomic_match(b3, 440_000, 20_000, true) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 9),
            _ => panic!("expected auto-advance to peg 9"),
        }

        // After peg 9 also chimes, both are tuned -> stable match on peg 8.
        p.has_lock = false;
        p.set_string_chimed(9, true);
        match p.resolve_atomic_match(b3, 440_000, 20_000, true) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 8),
            _ => panic!("expected deterministic match when both tuned"),
        }

        // Also check 3-string Balalaika Prima unison pair (idx 0/1 = E4, idx 2 = A4).
        cfg.instrument = 2;
        cfg.num_strings = 3;
        cfg.string_midis = [0; MAX_STRINGS];
        cfg.string_midis[..3].copy_from_slice(&[64, 64, 69]);
        p.set_config(cfg);
        let e4 = midi_to_hz(64, 440_000, 0);
        match p.resolve_atomic_match(e4, 440_000, 20_000, true) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 0),
            _ => panic!("expected balalaika E4 peg 0"),
        }
        p.set_string_chimed(0, true);
        p.has_lock = false;
        match p.resolve_atomic_match(e4, 440_000, 20_000, true) {
            AtomicStringMatch::Matched { idx, .. } => assert_eq!(idx, 1),
            _ => panic!("expected balalaika E4 peg 1"),
        }
    }

    #[test]
    fn guitar_12_octave_pair_isolates_e2_and_e3() {
        let sr = 48_000u32;
        let mut p = TonusPipeline::new(sr).unwrap();
        let mut cfg = RuntimeConfig::default();
        cfg.sound_enabled = false;
        cfg.num_strings = 12;
        cfg.string_midis = [52, 40, 57, 45, 62, 50, 67, 55, 59, 59, 64, 64];
        p.set_config(cfg);

        // E2 with strong H2 (= E3) must still lock E2-c6l (idx=1), never E3-c6h (idx=0).
        let e2 = midi_to_hz(40, 440_000, 0);
        let wav_e2 = synth_tone(sr, 0.0, 1.0, e2, 0.28);
        let mut locked_e2 = false;
        for chunk in wav_e2.chunks_exact(512) {
            let f = p.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH {
                assert_eq!(f.matched_string_index, 1, "E2 mis-locked onto idx={} ({} Hz)", f.matched_string_index, f.frequency_hz);
                locked_e2 = true;
            }
        }
        assert!(locked_e2, "expected E2-c6l lock");

        // Fresh pipeline: E3 must lock E3-c6h (idx=0), never E2-c6l (idx=1).
        let mut p2 = TonusPipeline::new(sr).unwrap();
        p2.set_config(cfg);
        let e3 = midi_to_hz(52, 440_000, 0);
        let wav_e3 = synth_tone(sr, 0.0, 1.0, e3, 0.28);
        let mut locked_e3 = false;
        for chunk in wav_e3.chunks_exact(512) {
            let f = p2.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH {
                assert_eq!(f.matched_string_index, 0, "E3 mis-locked onto idx={} ({} Hz)", f.matched_string_index, f.frequency_hz);
                locked_e3 = true;
            }
        }
        assert!(locked_e3, "expected E3-c6h lock");
    }

    #[test]
    fn extended_range_tones_track_a0_e1_d3_and_e5() {
        let cases: &[(u8, u8, &[i32], i32, i32, &str)] = &[
            (1, 0, &[21, 28, 33, 38, 43], 21, 0, "bass-5-drop-a A0"),
            (0, 0, &[28, 35, 40, 45, 50, 55, 59, 64], 28, 0, "guitar-8-drop-e E1"),
            (0, 1, &[50, 55, 59, 64], 50, 0, "ukulele-baritone D3"),
            (2, 0, &[55, 62, 69, 76], 76, 3, "violin-standard E5"),
        ];
        let sr = 48_000u32;
        for &(inst, mat, midis, target_midi, target_idx, label) in cases {
            let mut p = TonusPipeline::new(sr).unwrap();
            let mut cfg = RuntimeConfig::default();
            cfg.sound_enabled = false;
            cfg.instrument = inst;
            cfg.string_material = mat;
            cfg.num_strings = midis.len() as u8;
            cfg.string_midis = [0; MAX_STRINGS];
            cfg.string_midis[..midis.len()].copy_from_slice(midis);
            p.set_config(cfg);

            let f0 = midi_to_hz(target_midi, 440_000, 0);
            let wav = synth_tone(sr, 0.0, 1.4, f0, 0.28);
            let mut locked = false;
            for chunk in wav.chunks_exact(512) {
                let f = p.process_block(chunk, None);
                if f.signal_state == SIGNAL_PITCH && f.matched_string_index == target_idx {
                    assert!(f.cents.abs() < 8.0, "{label}: cents error {:.2}", f.cents);
                    locked = true;
                }
            }
            assert!(locked, "{label}: failed to lock {f0:.2} Hz");
        }
    }
}
