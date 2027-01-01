//! Lock-free, zero-allocation real-time audio processing pipeline combining:
//! - Dual-band analyzer (full-rate 44.1/48 kHz or ÷2 decimated 96→48 kHz + ~12 kHz decimated bass band for B0/A0)
//! - DC blocker + gentle Butterworth HPF tuned to the active preset span
//! - Unified Chorda pitch engine (`Chromatic` + `AutoTuner<1..=12>`)
//! - Proved rational `metronome_clock` + pre-allocated `TonusSynth`

mod guitar;

use crate::biquad::{BassDecimator, Biquad, Butterworth4, DcBlocker};
use crate::fft::{make_hann_window, RealFft};
use crate::metronome::{MetroAdvancedConfig, MetroConfig, MetroEvent, MetronomeClock};
use crate::sequencer::{PatternSequencer, TrainerConfig, TrainerFrame};
use crate::synth::{TonusSynth, MAX_VOICES};
use guitar::TunerEngine;
use tonus_theory::pitch::{midi_to_freq_hz, Temperament};

pub const MAX_STRINGS: usize = 12;
pub const FULL_WIN_N: usize = 4096;
pub const FULL_FFT_N: usize = 8192;
pub const BASS_INIT_WIN_N: usize = 2048;
pub const BASS_WIN_N: usize = 3072;
pub const BASS_FFT_N: usize = 4096;
const FULL_RING_CAP: usize = 8192;
const BASS_RING_CAP: usize = 4096;
const ANALYSIS_48K_CAP: usize = 8192;
const CHIME_UNLATCH_HOLD_US: u64 = 180_000;

pub const SIGNAL_IDLE: u8 = 0;
pub const SIGNAL_SILENT: u8 = 1;
pub const SIGNAL_MUTED: u8 = 2;
pub const SIGNAL_WEAK: u8 = 3;
pub const SIGNAL_NOISE: u8 = 4;
pub const SIGNAL_PITCH: u8 = 5;
pub const SIGNAL_IDENTIFYING: u8 = 6;
pub const SIGNAL_WRONG_STRING: u8 = 7;

pub const CAPO_STATE_IDLE: u8 = 0;
pub const CAPO_STATE_NEED_MORE: u8 = 1;
pub const CAPO_STATE_DETECTED: u8 = 2;
pub const CAPO_STATE_AMBIGUOUS: u8 = 3;
pub const CAPO_STATE_NO_CAPO: u8 = 4;

/// C-ABI-stable Auto Capo snapshot mapped from Chorda's `CapoStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapoEstimate {
    pub state: u8,
    pub estimated_capo: u8,
    pub runner_up_capo: u8,
    pub matched_count: u8,
    pub unmatched_count: u8,
    pub observation_count: u8,
    pub active_mode: u8,
    pub _pad0: u8,
    pub huber_mean_cc: u32,
    pub margin: i32,
    pub matched_string_mask: u16,
    pub distinguishing_string_mask: u16,
}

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
            min_freq_hz: 23.5,
            max_freq_hz: 1600.0,
            high_pass_hz: 20.0,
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

/// Resolve dynamic band bounds `(eff_min_hz, eff_max_hz, eff_hp_hz, use_bass_band)`
/// from the active tuning's MIDI span.
fn effective_band_bounds(profile: AcousticProfile, cfg: &RuntimeConfig) -> (f64, f64, f64, bool) {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    if cfg.instrument == 3 || n == 0 {
        return (23.5, 1600.0, 20.0, false);
    }
    let capo_shift = cfg.capo_fret.min(12) as i32;
    let min_midi = cfg.string_midis[..n].iter().copied().min().unwrap_or(40) + capo_shift;
    let max_midi = cfg.string_midis[..n].iter().copied().max().unwrap_or(64) + capo_shift;
    let lo_hz = midi_to_hz(min_midi, cfg.a4_milli_hz, cfg.temperament);
    let hi_hz = midi_to_hz(max_midi, cfg.a4_milli_hz, cfg.temperament);

    if cfg.instrument == 0 && min_midi >= 40 && max_midi <= 64 {
        return (profile.min_freq_hz.max(68.0), profile.max_freq_hz, 28.0, false);
    }
    if cfg.instrument == 1 && min_midi >= 23 && max_midi <= 43 {
        return (profile.min_freq_hz, profile.max_freq_hz, 22.0, min_midi < 28);
    }
    if cfg.instrument == 2 && min_midi >= 55 && max_midi <= 72 {
        return (profile.min_freq_hz, profile.max_freq_hz, 120.0, false);
    }

    let base_min_cap = if cfg.instrument == 0 && min_midi >= 40 {
        profile.min_freq_hz.max(68.0)
    } else {
        profile.min_freq_hz
    };
    let eff_min_hz = (lo_hz * 0.65).clamp(23.5, base_min_cap);
    let eff_max_hz = (hi_hz * 1.45).max(profile.max_freq_hz).min(1600.0);
    let eff_hp_hz = (eff_min_hz * 0.75).clamp(18.0, 110.0);
    let use_bass_band = min_midi < 28 && max_midi <= 50;
    (eff_min_hz, eff_max_hz, eff_hp_hz, use_bass_band)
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
    pub capo_fret: u8,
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
            chime_blank_ms: 0,
            noise_gate_rms: 0.0040,
            manual_string_index: -1,
            instrument: 0,
            string_material: 0,
            temperament: 0,
            accidental_pref: 0,
            sound_enabled: true,
            route_is_speaker: true,
            num_strings: 6,
            capo_fret: 0,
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
    pub signal_state: u8, // 0=idle, 1=silent, 2=muted, 3=weak, 4=noise, 5=pitch, 6=identifying, 7=wrong_string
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
/// Internal fields (`h1_hz` .. `onset_fired`) are logged by `tonus-cli replay-debug`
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
    pub gate_state: u8,    // 0=idle,1=silent,2=chime_blank/muted,7=window_warming,8=noise,10=identifying,12=locked/wrong_string
    pub reject_reason: u8,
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
    engine: TunerEngine,
    capo_detect_mode: bool,
    sample_rate: u32,
    cfg: RuntimeConfig,
    profile: AcousticProfile,
    eff_min_freq_hz: f64,
    eff_high_pass_hz: f64,
    eff_use_bass_band: bool,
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
    fft_full: RealFft,
    hann_full: Vec<f64>,
    norm_full: f64,
    fft_bass: RealFft,
    hann_bass: Vec<f64>,
    norm_bass: f64,
    hann_bass_init: Vec<f64>,
    norm_bass_init: f64,
    psd_buf: [f64; 513],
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
    in_tune_accum_us: u64,
    out_of_tune_accum_us: u64,
    lock_hold_us: u64,
    chime_cooldown_rem_us: u64,
    blank_rem_us: u64,
    already_chimed: bool,
    chimed_mask: u16,
    last_dir: u64,
    last_matched_idx: i32,
    last_freq_hz: f32,
    last_target_hz: f32,
    last_cents: f32,
    last_confidence: f32,
    last_midi: i32,
    last_signal_state: u8,
    last_decay_frozen: bool,
    has_lock: bool,
    was_blanked: bool,
    emitted: EmittedDecision,
    // Read-only diagnostic telemetry state (0-alloc)
    last_raw_hz: f32,
    last_raw_confidence: f32,
    last_gate_state: u8,
    last_reject_reason: u8,
    last_hop_ran: bool,
    last_best_score: f32,
    last_n_harmonics: u8,
    last_chime_mask_active: bool,
    // Minimal stack-only acoustic guard state (0-alloc)
    prelock_hz: f64,
    prelock_accum_us: u64,
    b_ema: f64,
    b_ema_valid: bool,
    // Route-aware in-graph crosstalk / self-echo suppression telemetry (0-alloc)
    ref_tail_rem_us: u64,
    ref_chord_tail_rem_us: u64,
    click_tail_rem_us: u64,
    ref_rms_ring: [f32; 16],
    ref_rms_ring_idx: usize,
    ref_rms_hop_peak: f32,
    ref_tones_cache: [(f64, f32); MAX_VOICES],
    ref_tones_cache_len: usize,
}

impl TonusPipeline {
    pub fn new(sample_rate: u32) -> Result<Self, &'static str> {
        if !matches!(sample_rate, 44_100 | 48_000 | 96_000) {
            return Err("unsupported sample rate (expected 44100, 48000, or 96000)");
        }
        let cfg = RuntimeConfig::default();
        let profile = acoustic_profile(cfg.instrument, cfg.string_material);
        let (eff_min_freq_hz, _eff_max_freq_hz, eff_high_pass_hz, eff_use_bass_band) =
            effective_band_bounds(profile, &cfg);
        let sr_f = sample_rate as f64;
        let alpha_fast = 1.0 - (-1.0 / (sr_f * 0.006)).exp();
        let alpha_slow = 1.0 - (-1.0 / (sr_f * 0.045)).exp();
        let init_floor = 0.0012;
        let mut decimator = BassDecimator::new(sample_rate);
        decimator.set_hpf_hz(if eff_min_freq_hz < 32.0 { 16.0 } else { 22.0 });
        let (hann_full, norm_full) = make_hann_window(FULL_WIN_N);
        let (hann_bass, norm_bass) = make_hann_window(BASS_WIN_N);
        let (hann_bass_init, norm_bass_init) = make_hann_window(BASS_INIT_WIN_N);
        Ok(Self {
            engine: TunerEngine::new_for_config(&cfg, init_floor, false, eff_use_bass_band),
            capo_detect_mode: false,
            sample_rate,
            cfg,
            profile,
            eff_min_freq_hz,
            eff_high_pass_hz,
            eff_use_bass_band,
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
            fft_full: RealFft::new(FULL_FFT_N),
            hann_full,
            norm_full,
            fft_bass: RealFft::new(BASS_FFT_N),
            hann_bass,
            norm_bass,
            hann_bass_init,
            norm_bass_init,
            psd_buf: [0.0; 513],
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
            in_tune_accum_us: 0,
            out_of_tune_accum_us: 0,
            lock_hold_us: 0,
            chime_cooldown_rem_us: 0,
            blank_rem_us: 0,
            already_chimed: false,
            chimed_mask: 0,
            last_dir: 0,
            last_matched_idx: -1,
            last_freq_hz: 0.0,
            last_target_hz: 0.0,
            last_cents: 0.0,
            last_confidence: 0.0,
            last_midi: 0,
            last_signal_state: SIGNAL_SILENT,
            last_decay_frozen: false,
            has_lock: false,
            was_blanked: false,
            emitted: EmittedDecision::Silent { signal_state: SIGNAL_SILENT },
            last_raw_hz: 0.0,
            last_raw_confidence: 0.0,
            last_gate_state: 0,
            last_reject_reason: 0,
            last_hop_ran: false,
            last_best_score: 0.0,
            last_n_harmonics: 0,
            last_chime_mask_active: false,
            prelock_hz: 0.0,
            prelock_accum_us: 0,
            b_ema: 0.0,
            b_ema_valid: false,
            ref_tail_rem_us: 0,
            ref_chord_tail_rem_us: 0,
            click_tail_rem_us: 0,
            ref_rms_ring: [0.0; 16],
            ref_rms_ring_idx: 0,
            ref_rms_hop_peak: 0.0,
            ref_tones_cache: [(0.0, 0.0); MAX_VOICES],
            ref_tones_cache_len: 0,
        })
    }

    /// Return the latest internal DSP diagnostics without modifying state (0-alloc, 0-lock).
    #[inline]
    pub fn debug_info(&self) -> TunerDebugInfo {
        TunerDebugInfo {
            raw_hz: self.engine.pitch_hz().unwrap_or(0.0) as f32,
            smoothed_hz: if self.has_lock { self.last_freq_hz } else { 0.0 },
            raw_confidence: self.last_raw_confidence,
            env_fast_rms: self.env_fast_sq.max(0.0).sqrt() as f32,
            env_slow_rms: self.env_slow_sq.max(0.0).sqrt() as f32,
            noise_floor_rms: self.engine.noise_floor_rms(),
            inharmonicity_b: if self.b_ema_valid { self.b_ema as f32 } else { 0.0 },
            gate_state: self.last_gate_state,
            reject_reason: self.last_reject_reason,
            hop_ran: self.last_hop_ran as u8,
            _pad0: 0,
            h1_hz: 0.0,
            partial_spread_cents: 0.0,
            flux: 0.0,
            best_score: self.last_best_score,
            n_harmonics: self.last_n_harmonics,
            chime_mask_active: self.last_chime_mask_active as u8,
            onset_fired: 0,
        }
    }

    pub fn set_config(&mut self, cfg: RuntimeConfig) {
        let profile_changed = cfg.instrument != self.cfg.instrument || cfg.string_material != self.cfg.string_material;
        let new_profile = acoustic_profile(cfg.instrument, cfg.string_material);
        let (new_min_freq, _new_max_freq, new_hp_hz, new_use_bass) =
            effective_band_bounds(new_profile, &cfg);
        let hpf_changed = (new_hp_hz - self.eff_high_pass_hz).abs() > 0.5;
        let band_changed = new_use_bass != self.eff_use_bass_band;
        let capo_tuning_changed = profile_changed
            || hpf_changed
            || band_changed
            || cfg.a4_milli_hz != self.cfg.a4_milli_hz
            || cfg.temperament != self.cfg.temperament
            || cfg.num_strings != self.cfg.num_strings
            || cfg.capo_fret != self.cfg.capo_fret
            || cfg.string_midis != self.cfg.string_midis;
        let tuning_changed = capo_tuning_changed
            || cfg.tolerance_centi_cents != self.cfg.tolerance_centi_cents;
        let manual_changed = cfg.manual_string_index != self.cfg.manual_string_index;
        let variant_changed = !self.engine.matches_config(&cfg, self.capo_detect_mode, new_use_bass);
        self.cfg = cfg;
        self.profile = new_profile;
        self.eff_min_freq_hz = new_min_freq;
        self.eff_high_pass_hz = new_hp_hz;
        self.eff_use_bass_band = new_use_bass;
        if variant_changed {
            self.engine = TunerEngine::new_for_config(
                &self.cfg,
                self.noise_floor_rms,
                self.capo_detect_mode,
                self.eff_use_bass_band,
            );
            self.blank_rem_us = 0;
            self.chimed_mask = 0;
            self.clear_acoustic_guards();
            self.reset_lock();
        } else if capo_tuning_changed && self.engine.is_chromatic() {
            self.engine.release();
            self.chimed_mask = 0;
            self.clear_acoustic_guards();
            self.reset_lock();
        } else if tuning_changed || manual_changed {
            if tuning_changed {
                self.chimed_mask = 0;
                self.already_chimed = false;
                self.out_of_tune_accum_us = 0;
            }
            self.clear_acoustic_guards();
            self.reset_lock();
        }
        if profile_changed || hpf_changed || band_changed {
            self.hp = Biquad::butterworth_hp2(self.sample_rate as f64, self.eff_high_pass_hz);
            self.decimator.reset();
            self.decimator.set_hpf_hz(if self.eff_min_freq_hz < 32.0 { 16.0 } else { 22.0 });
            self.sr96_decim_lp.reset();
            self.sr96_phase = 0;
            self.full_filled = 0;
            self.ring_48k_filled = 0;
            self.bass_filled = 0;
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
        self.in_tune_accum_us = 0;
        self.already_chimed = false;
        self.last_dir = 0;
        self.last_decay_frozen = false;
        self.last_signal_state = SIGNAL_IDENTIFYING;
        self.emitted = EmittedDecision::Identifying;
    }

    fn reset_lock(&mut self) {
        self.has_lock = false;
        self.last_matched_idx = -1;
        self.last_dir = 0;
        self.in_tune_accum_us = 0;
        self.out_of_tune_accum_us = 0;
        self.lock_hold_us = 0;
        self.already_chimed = false;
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
    /// `chimed_mask` and `chime_cooldown_rem_us` intact so the chime never double-rings.
    fn reset_after_blanking(&mut self) {
        self.engine.release();
        self.clear_acoustic_guards();
        self.has_lock = false;
        self.last_matched_idx = -1;
        self.last_dir = 0;
        self.in_tune_accum_us = 0;
        self.last_freq_hz = 0.0;
        self.last_target_hz = 0.0;
        self.last_cents = 0.0;
        self.last_confidence = 0.0;
        self.last_midi = 0;
        self.last_signal_state = SIGNAL_SILENT;
        self.last_decay_frozen = false;
        self.emitted = EmittedDecision::Silent { signal_state: SIGNAL_SILENT };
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
        self.ref_rms_ring[self.ref_rms_ring_idx] = self.ref_rms_hop_peak;
        self.ref_rms_ring_idx = (self.ref_rms_ring_idx + 1) % self.ref_rms_ring.len();
        self.ref_rms_hop_peak = self.synth.ref_bus_rms();
        let ref_env = self.ref_rms_ring.iter().copied().fold(self.ref_rms_hop_peak, f32::max);

        // Select analysis band: bass (~12 kHz decimated, 2.93 Hz/bin, 2048 -> 3072 samples)
        // vs full (44.1/48 kHz or ÷2 decimated 96->48 kHz).
        let use_bass = self.eff_use_bass_band;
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

        let win_rms = if use_bass {
            Self::copy_ring_tail(&self.bass_ring, self.bass_head, &mut self.bass_scratch);
            let b_win = &self.bass_scratch[BASS_WIN_N - bass_win_len..];
            if bass_win_len == BASS_INIT_WIN_N {
                self.fft_bass.compute_hann_psd(b_win, &self.hann_bass_init, self.norm_bass_init, &mut self.psd_buf);
            } else {
                self.fft_bass.compute_hann_psd(b_win, &self.hann_bass, self.norm_bass, &mut self.psd_buf);
            }
            let e_sum: f64 = b_win.iter().map(|&v| (v as f64) * (v as f64)).sum();
            (e_sum / b_win.len() as f64).sqrt()
        } else {
            if self.sample_rate == 96_000 {
                Self::copy_ring_tail(&self.ring_48k, self.ring_48k_head, &mut self.full_scratch);
            } else {
                Self::copy_ring_tail(&self.full_ring, self.full_head, &mut self.full_scratch);
            }
            self.fft_full.compute_hann_psd(&self.full_scratch, &self.hann_full, self.norm_full, &mut self.psd_buf);
            let e_sum: f64 = self.full_scratch.iter().map(|&v| (v as f64) * (v as f64)).sum();
            (e_sum / self.full_scratch.len() as f64).sqrt()
        };
        let chime = self.chorda_hop(eff_sr, bass_win_len, df, win_rms, ref_env, hop_dt_us);
        if is_blanked {
            self.last_gate_state = 2;
            self.last_reject_reason = 2;
        }
        chime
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
        self.blank_rem_us = self.blank_rem_us.saturating_sub(dt_us);

        let target_hop = ((self.sample_rate as usize) / 50).max(256);
        let hop_dt_us = ((target_hop as u128 * 1_000_000) / self.sample_rate as u128) as u64;
        let is_blanked = self.blank_rem_us > 0;
        if self.was_blanked && !is_blanked {
            self.reset_after_blanking();
        }
        self.was_blanked = is_blanked;
        let mut chime_triggered = false;

        for &raw in mic_in {
            let dc = self.dc_blocker.process_sample(raw);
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

        let std_g = make_cfg(0, 0, &[40, 45, 50, 55, 59, 64]);
        let g_prof = acoustic_profile(0, 0);
        assert_eq!(effective_band_bounds(g_prof, &std_g), (68.0, 780.0, 28.0, false));

        let std_b5 = make_cfg(1, 0, &[23, 28, 33, 38, 43]);
        let b_prof = acoustic_profile(1, 0);
        assert_eq!(effective_band_bounds(b_prof, &std_b5), (26.0, 320.0, 22.0, true));

        let std_u = make_cfg(2, 1, &[67, 60, 64, 69]);
        let u_prof = acoustic_profile(2, 1);
        assert_eq!(effective_band_bounds(u_prof, &std_u), (140.0, 980.0, 120.0, false));

        let g8_e = make_cfg(0, 0, &[28, 35, 40, 45, 50, 55, 59, 64]);
        let (min_hz, _, hp_hz, use_bass) = effective_band_bounds(g_prof, &g8_e);
        assert!(min_hz < 30.0 && hp_hz < 25.0 && !use_bass);

        let b5_a = make_cfg(1, 0, &[21, 28, 33, 38, 43]);
        let (min_hz, _, hp_hz, use_bass) = effective_band_bounds(b_prof, &b5_a);
        assert!(min_hz <= 24.0 && hp_hz <= 19.0 && use_bass);

        let chrom = make_cfg(3, 0, &[]);
        assert_eq!(effective_band_bounds(acoustic_profile(3, 0), &chrom), (23.5, 1600.0, 20.0, false));
    }
}
