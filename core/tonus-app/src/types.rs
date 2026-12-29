//! Serializable control-plane state, command, snapshot, and effect types for `tonus-app`.
//!
//! All user-facing JSON envelopes carry `#[serde(flatten)] extra` so unknown fields survive
//! round-trips without silent loss (`json-lossless`).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const DEFAULT_PRESET_ID: &str = "guitar-standard";
pub const NOISE_GATE_LEGACY_DEFAULT_RMS: f64 = 0.0012;
pub const NOISE_GATE_DEFAULT_RMS: f64 = 0.0040;
pub const NOISE_GATE_SCHEMA_MIN_RMS: f64 = 0.0001;
pub const NOISE_GATE_SCHEMA_MAX_RMS: f64 = 0.0500;
pub const SIGNAL_IDLE: u8 = 0;
pub const SIGNAL_SILENT: u8 = 1;
pub const SIGNAL_MUTED: u8 = 2;
pub const SIGNAL_WEAK: u8 = 3;
pub const SIGNAL_NOISE: u8 = 4;
pub const SIGNAL_PITCH: u8 = 5;
pub const SIGNAL_IDENTIFYING: u8 = 6;
pub const SIGNAL_WRONG_STRING: u8 = 7;
pub const DEFAULT_METRO_VOLUME: f64 = 0.85;
pub const DEFAULT_GUITAR_VOLUME: f64 = 0.80;
pub const MAX_CAPO_FRET: u8 = 12;
pub const MAX_TRAIL_SAMPLES: usize = 120;
pub const TRAIL_WINDOW_S: f64 = 2.2;
pub const MIN_PRACTICE_CREDIT_SECONDS: i64 = 4;

pub const SPINA_KERNEL_ABI_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocalizedText {
    pub zh: String,
    pub en: String,
    pub ja: String,
    pub es: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TuningFamilyDef {
    pub id: String,
    pub name_key: String,
    pub icon: String,
    pub sort_order: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct InstrumentDef {
    pub id: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub dsp_profile: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bowed: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TuningStringDef {
    pub id: String,
    pub label: String,
    pub octave: i32,
    pub midi: i32,
    pub side: String,
    pub position: i32,
    pub gauge: i32,
    pub string_number: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course_id: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course_role: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TuningPresetDef {
    pub id: String,
    pub instrument: String,
    #[serde(default)]
    pub family: String,
    #[serde(default)]
    pub variant: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub dsp_profile: String,
    pub string_count: usize,
    #[serde(default)]
    pub paired_courses: bool,
    pub accidental_context: String,
    pub headstock_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_key: Option<String>,
    pub name: LocalizedText,
    pub short_name: String,
    pub strings: Vec<TuningStringDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_custom: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at_unix_s: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at_unix_s: Option<i64>,
}

impl TuningPresetDef {
    pub fn is_flat_tuning(&self) -> bool {
        self.accidental_context == "flats"
    }

    pub fn instrument_code(&self) -> u8 {
        let key = if self.dsp_profile.is_empty() {
            self.instrument.as_str()
        } else {
            self.dsp_profile.as_str()
        };
        match key {
            "guitar" | "viola" | "cello" => 0,
            "bass" | "double_bass" => 1,
            "ukulele" | "violin" | "banjo" | "mandolin" | "cavaquinho" | "balalaika" => 2,
            "chromatic" => 3,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TuningsSeedFile {
    pub schema_version: u64,
    #[serde(default)]
    pub catalog_version: u32,
    #[serde(default)]
    pub families: Vec<TuningFamilyDef>,
    #[serde(default)]
    pub instruments: Vec<InstrumentDef>,
    pub presets: Vec<TuningPresetDef>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TonusTab {
    #[default]
    Tuner,
    Metronome,
    Chords,
    Rhythms,
    Settings,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TransportOwner {
    #[default]
    None,
    Metronome,
    Trainer,
    ChordAudition,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrainerStudioMode {
    #[default]
    Demo,
    ChordDrill,
    PatternDrill,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CapoChordViewMode {
    #[default]
    Shape,
    Sounding,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChordDisplayMode {
    #[default]
    Fingers,
    Intervals,
    Both,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChordLibraryCategory {
    #[default]
    All,
    Triads,
    Seventh,
    SusColor,
    Slash,
    Starred,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChordInstrumentKind {
    #[default]
    GuitarStandard,
    UkuleleHighG,
    UkuleleLowG,
}

impl ChordInstrumentKind {
    pub fn as_u8(self) -> u8 {
        match self {
            Self::GuitarStandard => 0,
            Self::UkuleleHighG => 1,
            Self::UkuleleLowG => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::UkuleleHighG,
            2 => Self::UkuleleLowG,
            _ => Self::GuitarStandard,
        }
    }

    pub fn is_ukulele(self) -> bool {
        matches!(self, Self::UkuleleHighG | Self::UkuleleLowG)
    }

    pub fn open_midis(self) -> &'static [i32] {
        match self {
            Self::GuitarStandard => &[40, 45, 50, 55, 59, 64],
            Self::UkuleleHighG => &[67, 60, 64, 69],
            Self::UkuleleLowG => &[55, 60, 64, 69],
        }
    }

    pub fn preset_id(self) -> &'static str {
        match self {
            Self::GuitarStandard => "guitar-standard",
            Self::UkuleleHighG => "ukulele-standard",
            Self::UkuleleLowG => "ukulele-low-g",
        }
    }

    pub fn default_material(self) -> &'static str {
        if self.is_ukulele() {
            "nylon"
        } else {
            "steel"
        }
    }

    pub fn from_preset_id(id: &str) -> Self {
        match id {
            "ukulele-standard" => Self::UkuleleHighG,
            "ukulele-low-g" => Self::UkuleleLowG,
            _ => Self::GuitarStandard,
        }
    }
}

/// Tuner frame snapshot (matches Swift `TonusFrameSnapshot` integer codes).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FrameSnapshot {
    pub frame_index: u64,
    pub frequency_hz: f32,
    pub target_frequency_hz: f32,
    pub cents: f32,
    pub confidence: f32,
    pub rms: f32,
    pub db: f32,
    pub detected_midi: i32,
    pub matched_string_index: i32,
    /// 0=idle, 1=silent, 2=muted, 3=weak, 4=noise, 5=pitch, 6=identifying, 7=wrong_string
    pub signal_state: u8,
    /// 0=none, 1=low, 2=high, 3=perfect
    pub direction: u8,
    pub in_tune: bool,
    pub chime_triggered: bool,
    pub mic_blank_active: bool,
    pub decay_frozen: bool,
    pub metro_beat_index: u8,
    pub metro_sub_index: u8,
    pub metro_bar_count: u64,
    pub metro_bpm_milli: u32,
    pub metro_event_flags: u8,
    #[serde(default)]
    pub metro_phase_q16: u16,
}

impl Default for FrameSnapshot {
    fn default() -> Self {
        Self {
            frame_index: 0,
            frequency_hz: 0.0,
            target_frequency_hz: 0.0,
            cents: 0.0,
            confidence: 0.0,
            rms: 0.0,
            db: -96.0,
            detected_midi: 0,
            matched_string_index: -1,
            signal_state: 0,
            direction: 0,
            in_tune: false,
            chime_triggered: false,
            mic_blank_active: false,
            decay_frozen: false,
            metro_beat_index: 0,
            metro_sub_index: 0,
            metro_bar_count: 0,
            metro_bpm_milli: 100_000,
            metro_event_flags: 0,
            metro_phase_q16: 0,
        }
    }
}

/// Auto-capo estimate snapshot (matches `TonusCapoEstimate`).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CapoEstimateSnapshot {
    /// 0=idle, 1=need_more, 2=detected, 3=ambiguous, 4=no_capo
    pub state: u8,
    pub estimated_capo: u8,
    pub runner_up_capo: u8,
    pub matched_count: u8,
    pub unmatched_count: u8,
    pub observation_count: u8,
    pub active_mode: bool,
    pub huber_mean_cc: u32,
    pub margin: u8,
    pub matched_string_mask: u16,
    pub distinguishing_string_mask: u16,
}

/// Trainer sequencer frame snapshot (matches `TonusTrainerFrameSnapshot`).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TrainerFrameSnapshot {
    pub playing: bool,
    pub in_count_in: bool,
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
    #[serde(default)]
    pub paused: bool,
    pub string_pulse_q8: [u8; 8],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PitchTrailSample {
    pub id: u64,
    pub cents: f64,
    pub in_tune: bool,
    pub timestamp: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MenuBarPitchSummary {
    pub note_label: String,
    pub cents: f64,
    pub cents_label: String,
    pub cents_norm: f64,
    pub hz_label: String,
    pub has_signal: bool,
    pub in_tune: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MetroPresetDef {
    pub id: &'static str,
    pub category: &'static str,
    pub name_key: &'static str,
    pub name_fallback: &'static str,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: bool,
    pub bpm_reference: &'static str,
    pub beat_weights: &'static [u8],
    pub beat_subdivisions: &'static [u8],
    pub beat_sub_masks: &'static [u8],
    pub beat_accents: &'static [u8],
    pub sub_accent_level: u8,
    pub poly_enabled: bool,
    pub poly_pulses: u8,
    pub poly_span_beats: u8,
    pub poly_voice: u8,
    pub gap_play_bars: u8,
    pub gap_mute_bars: u8,
    pub uses_advanced_engine: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct PresetProgressState {
    #[serde(default)]
    pub completed_steps: Vec<String>,
    #[serde(default)]
    pub best_bpm: f64,
    #[serde(default)]
    pub last_practiced_unix_s: i64,
    #[serde(default)]
    pub mastery_pct: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct TrainerProgressState {
    #[serde(default)]
    pub preset_progress: BTreeMap<String, PresetProgressState>,
    #[serde(default)]
    pub pattern_best_bpm: BTreeMap<String, f64>,
    #[serde(default)]
    pub streak_days: i32,
    #[serde(default)]
    pub last_session_day: String,
    #[serde(default)]
    pub total_practice_s: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TrainerActiveSegment {
    pub pattern_id: String,
    pub started_at_s: f64,
    pub earliest_practice_at_s: f64,
    pub effective_bpm: f64,
    pub saw_live_frame: bool,
    pub live_practice_started_at_s: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RuntimeParamsOut {
    pub a4_milli_hz: u32,
    pub tolerance_centi_cents: u32,
    pub chime_blank_ms: u32,
    pub noise_gate_rms: f32,
    pub manual_string_index: i32,
    pub instrument: u8,
    pub string_material: String,
    pub temperament: String,
    pub accidental_pref: String,
    pub sound_enabled: bool,
    pub string_midis: Vec<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MetroParamsOut {
    pub bpm_milli: u32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: bool,
    pub bpm_reference: String,
    pub subdivision: u8,
    pub voice: u8,
    pub swing_bps: u16,
    pub accents: Vec<u8>,
    pub trainer_enabled: bool,
    pub trainer_bars_per_step: u8,
    pub trainer_target_bpm_milli: u32,
    pub trainer_step_bpm_milli: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MetroAdvancedParamsOut {
    pub enabled: bool,
    pub beat_count: u8,
    pub sub_accent_level: u8,
    pub poly_enabled: bool,
    pub poly_pulses: u8,
    pub poly_span_beats: u8,
    pub poly_voice: u8,
    pub gap_play_bars: u8,
    pub gap_mute_bars: u8,
    pub beat_weights: [u8; 16],
    pub beat_subdivisions: [u8; 16],
    pub beat_sub_masks: [u8; 16],
    pub beat_accents: [u8; 16],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MixParamsOut {
    pub guitar_gain: f32,
    pub metro_gain: f32,
    pub chime_gain: f32,
}

/// Persisted schema v1 envelope preserving unknown keys (`json-lossless`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PersistedEnvelope {
    pub schema_version: u64,
    pub language: String,
    pub theme: String,
    pub headstock_style: String,
    pub string_material: String,
    #[serde(default)]
    pub left_handed: bool,
    pub preset_id: String,
    pub input_device_label: Option<String>,
    pub tuner: Map<String, Value>,
    pub metronome: Map<String, Value>,
    #[serde(default)]
    pub tuned_strings: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starred_chords: Option<Vec<String>>,
    #[serde(default)]
    pub custom_tunings: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainer_progress: Option<TrainerProgressState>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Outbound shell effect emitted by `tonus-app` and drained via `spina_kernel_poll_effects`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KernelEffect {
    SaveState { json: String },
    SyncEngine {
        runtime: RuntimeParamsOut,
        mix: MixParamsOut,
        metro: MetroParamsOut,
        metro_advanced: MetroAdvancedParamsOut,
    },
    UpdateRuntime { runtime: RuntimeParamsOut },
    UpdateMix { mix: MixParamsOut },
    UpdateMetronome { metro: MetroParamsOut },
    UpdateMetronomeAdvanced { metro_advanced: MetroAdvancedParamsOut },
    CapoSetDetectMode { enabled: bool },
    CapoReset,
    RecomputeChords,
    PushTrainerConfig,
    TriggerHaptic,
    PlayAllTunedChime { midis: Vec<i32>, material: String },
    TriggerPluck { midi: i32, material: String },
    StopChordAudition { fade_ms: f32 },
    StartMic,
    StopAudio,
    MetroTransport { cmd: u8 },
    TrainerTransport { cmd: u8 },
    SyncMacAppearance,
    Custom { name: String, payload: Value },
}

/// Compact dynamic state snapshot returned by `spina_kernel_snapshot`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KernelSnapshot {
    pub abi_version: u32,
    pub rev: u64,
    pub selected_tab: TonusTab,
    pub lang: String,
    pub theme: String,
    pub headstock_style: String,
    pub string_material: String,
    pub left_handed: bool,
    pub selected_preset_id: String,
    pub selected_input_id: String,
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
    pub capo_fret: u8,
    pub tuner_capo_fret: u8,
    pub capo_detect_mode: bool,
    pub capo_estimate: CapoEstimateSnapshot,
    pub fixture_locked: bool,
    pub fixture_badge: Option<String>,
    pub fixture_show_capo_popover: bool,
    pub appearance_override: Option<bool>,
    pub bpm: f64,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: bool,
    pub bpm_reference: String,
    pub subdivision: u8,
    pub metro_voice: u8,
    pub swing_bps: u16,
    pub accents: Vec<u8>,
    pub trainer_enabled: bool,
    pub trainer_target_bpm: f64,
    pub trainer_step_bpm: f64,
    pub trainer_bars_per_step: u8,
    pub rhythm_preset_id: String,
    pub metro_advanced_enabled: bool,
    pub beat_weights: Vec<u8>,
    pub beat_subdivisions: Vec<u8>,
    pub beat_sub_masks: Vec<u8>,
    pub sub_accent_level: u8,
    pub poly_enabled: bool,
    pub poly_pulses: u8,
    pub poly_span_beats: u8,
    pub poly_voice: u8,
    pub gap_play_bars: u8,
    pub gap_mute_bars: u8,
    pub metro_is_gap_bar: bool,
    pub metro_running: bool,
    pub metro_beat_index: usize,
    pub metro_sub_index: usize,
    pub metro_bar_count: u64,
    pub metro_phase_q16: u16,
    pub metro_volume: f64,
    pub practice_guitar_volume: f64,
    pub last_non_zero_metro_volume: f64,
    pub last_non_zero_guitar_volume: f64,
    pub transport_owner: TransportOwner,
    pub mic_active: bool,
    pub is_self_testing: bool,
    pub is_auditioning_chord: bool,
    pub lock_burst_key: u64,
    pub peg_pulse_string_id: Option<String>,
    pub peg_pulse_key: u64,
    pub frame: FrameSnapshot,
    pub trail: Vec<PitchTrailSample>,
    pub chord_lib_category: ChordLibraryCategory,
    pub chord_search_query: String,
    pub starred_chords: Vec<String>,
    pub chord_instrument: ChordInstrumentKind,
    pub chord_root_pc: u8,
    pub chord_quality: u8,
    pub chord_slash_bass_pc: i8,
    pub chord_voicing_index: usize,
    pub selected_capo_voicing_id: Option<String>,
    pub chord_display_mode: ChordDisplayMode,
    pub selected_chord_id: String,
    pub trainer_mode: TrainerStudioMode,
    pub selected_pattern_index: usize,
    pub selected_progression_id: String,
    pub use_progression_loop: bool,
    pub trainer_key_pc: u8,
    pub trainer_bpm: f64,
    pub trainer_speed_pct: i32,
    pub trainer_beats_per_chord: i32,
    pub trainer_count_in_bars: i32,
    pub trainer_click_mix: i32,
    pub trainer_single_bar_loop: bool,
    pub trainer_ramp_enabled: bool,
    pub trainer_ramp_target_bpm: f64,
    pub trainer_ramp_step_bpm: f64,
    pub trainer_ramp_bars_per_step: i32,
    pub trainer_mic_check_enabled: bool,
    pub trainer_custom_slots: Vec<[u8; 2]>,
    pub trainer_playing: bool,
    #[serde(default)]
    pub trainer_paused: bool,
    #[serde(default)]
    pub inspected_chord_slot: Option<usize>,
    pub trainer_frame: TrainerFrameSnapshot,
    pub trainer_progress: TrainerProgressState,
    pub pending_trainer_eligible_seconds: i64,
    pub metro_pattern_badge_text: String,
    pub active_tuning_summary_text: String,
    pub is_all_tuned: bool,
    pub tuner_hint_dismissed: bool,
    #[serde(default)]
    pub custom_tunings: Vec<TuningPresetDef>,
    #[serde(default)]
    pub tuning_catalog_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persisted_load_error: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lossless JSON envelope returned by `spina_kernel_open`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenResponse {
    pub snapshot: KernelSnapshot,
    pub abi_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persisted_load_error: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lossless JSON envelope for `spina_kernel_open` config input.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct OpenConfig {
    #[serde(default)]
    pub persisted_json: Option<String>,
    #[serde(default)]
    pub tuner_hint_dismissed: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Lossless command envelope for `spina_kernel_dispatch`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandEnvelope {
    pub cmd: String,
    #[serde(flatten)]
    pub payload: Map<String, Value>,
}

/// Response returned by `spina_kernel_dispatch`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DispatchResponse {
    pub ok: bool,
    pub rev: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Response returned by `spina_kernel_poll_effects`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EffectsResponse {
    pub effects: Vec<KernelEffect>,
    pub remaining: usize,
}
