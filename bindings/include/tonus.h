/*
 * Tonus (弦准) — Version-locked C-ABI Contract (Draft v1)
 *
 * Generated/checked against `cbindgen` in Phase 1 (tonus-ffi).
 * License: MIT OR Apache-2.0
 *
 * Thread-safety & RT rules:
 * - `tonus_engine_process_block*` and `tonus_engine_process_synth_only*` hold sole
 *   exclusive ownership of the DSP pipeline on the single audio render thread
 *   (0-alloc, 0-dealloc, 0-lock, wait-free, panic-fenced).
 * - All mutating control setters (`tonus_engine_set_config`, `tonus_engine_set_mix`,
 *   `tonus_engine_trigger_*`, `tonus_engine_stop_strings`, `tonus_engine_load_sample_bank`,
 *   `tonus_metro_*`, `tonus_trainer_configure`, `tonus_trainer_transport`) serialize
 *   producers via a control-side mutex (never touched by the render thread) and enqueue
 *   into a bounded 256-slot lock-free SPSC command ring drained in FIFO order (capped at
 *   256 pops per block) at block boundaries. On overflow, drop-newest returns
 *   `TONUS_ERR_QUEUE_FULL`, except `STOP`/`RESET` transport commands which latch into
 *   dedicated wait-free atomic priority slots and return `TONUS_OK`.
 * - Callers must stop/join all audio render callbacks before calling `tonus_engine_free`.
 * - `tonus_store_migrate_json` is non-RT only; free output with `tonus_string_free`.
 */

#ifndef TONUS_H
#define TONUS_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define TONUS_ABI_VERSION 1u
#define TONUS_MAX_STRINGS 12u
#define TONUS_MAX_CHORD_STRINGS 8u

typedef struct TonusEngine TonusEngine;

typedef enum TonusStatus {
    TONUS_OK = 0,
    TONUS_ERR_NULL_PTR = 1,
    TONUS_ERR_INVALID_ARG = 2,
    TONUS_ERR_UNSUPPORTED_SAMPLE_RATE = 3,
    TONUS_ERR_BUFFER_TOO_SMALL = 4,
    TONUS_ERR_SCHEMA_INVALID = 5,
    TONUS_ERR_SCHEMA_UNSUPPORTED = 6,
    TONUS_ERR_QUEUE_FULL = 7,
    TONUS_ERR_INTERNAL_PANIC = 255
} TonusStatus;

typedef enum TonusInstrument {
    TONUS_INSTRUMENT_GUITAR = 0,
    TONUS_INSTRUMENT_BASS = 1,
    TONUS_INSTRUMENT_UKULELE = 2,
    TONUS_INSTRUMENT_CHROMATIC = 3
} TonusInstrument;

typedef enum TonusStringMaterial {
    TONUS_MATERIAL_STEEL = 0,
    TONUS_MATERIAL_NYLON = 1
} TonusStringMaterial;

typedef enum TonusTemperament {
    TONUS_TEMP_EQUAL = 0,
    TONUS_TEMP_JUST = 1,
    TONUS_TEMP_PYTHAGOREAN = 2,
    TONUS_TEMP_MEANTONE = 3,
    TONUS_TEMP_SWEETENED = 4
} TonusTemperament;

typedef enum TonusAccidentalPref {
    TONUS_ACC_AUTO = 0,
    TONUS_ACC_SHARPS = 1,
    TONUS_ACC_FLATS = 2
} TonusAccidentalPref;

typedef enum TonusSignalState {
    TONUS_SIGNAL_IDLE = 0,
    TONUS_SIGNAL_SILENT = 1,
    TONUS_SIGNAL_MUTED = 2,
    TONUS_SIGNAL_WEAK = 3,
    TONUS_SIGNAL_NOISE = 4,
    TONUS_SIGNAL_PITCH = 5,
    TONUS_SIGNAL_IDENTIFYING = 6,
    TONUS_SIGNAL_WRONG_STRING = 7
} TonusSignalState;

typedef enum TonusDirection {
    TONUS_DIR_NONE = 0,
    TONUS_DIR_LOW = 1,
    TONUS_DIR_HIGH = 2,
    TONUS_DIR_PERFECT = 3
} TonusDirection;

typedef enum TonusMetroCmd {
    TONUS_METRO_START = 0,
    TONUS_METRO_STOP = 1,
    TONUS_METRO_RESET = 2,
    TONUS_METRO_TAP = 3
} TonusMetroCmd;

typedef enum TonusBpmReference {
    TONUS_BPM_REF_QUARTER = 0,
    TONUS_BPM_REF_DOTTED_QUARTER = 1,
    TONUS_BPM_REF_EIGHTH = 2
} TonusBpmReference;

typedef struct TonusEngineConfig {
    uint32_t sample_rate_hz;      /* 44100, 48000, or 96000 */
    uint32_t max_block_frames;    /* Worst-case callback size */
    uint32_t a4_milli_hz;         /* 415000..466000 */
    uint8_t instrument;           /* TonusInstrument */
    uint8_t string_material;      /* TonusStringMaterial */
    uint8_t temperament;          /* TonusTemperament */
    uint8_t route_is_speaker;     /* 1 = speaker (enable chime blanking), 0 = headset */
} TonusEngineConfig;

typedef struct TonusMixConfig {
    float guitar_gain; /* 0.0..=1.5, default 1.0 */
    float metro_gain;  /* 0.0..=1.5, default 0.65 */
    float chime_gain;  /* 0.0..=1.5, default 1.0 */
} TonusMixConfig;

typedef struct TonusRuntimeConfig {
    uint32_t a4_milli_hz;
    uint32_t tolerance_centi_cents;
    uint32_t chime_blank_ms;
    float noise_gate_rms;
    int32_t manual_string_index;  /* -1 = auto mode, 0..N-1 = locked peg */
    uint8_t instrument;
    uint8_t string_material;
    uint8_t temperament;
    uint8_t accidental_pref;
    uint8_t sound_enabled;
    uint8_t route_is_speaker;
    uint8_t num_strings;
    uint8_t _pad0;
    int32_t string_midis[TONUS_MAX_STRINGS];
} TonusRuntimeConfig;

typedef struct TonusTunerFrame {
    uint64_t frame_index;
    float frequency_hz;
    float target_frequency_hz;
    float cents;
    float confidence;
    float rms;
    float db;
    int32_t detected_midi;
    int32_t matched_string_index; /* -1 when unmatched */
    uint8_t signal_state;         /* TonusSignalState */
    uint8_t direction;            /* TonusDirection */
    uint8_t in_tune;
    uint8_t chime_triggered;
    uint8_t mic_blank_active;
    uint8_t decay_frozen;
    uint8_t metro_beat_index;
    uint8_t metro_sub_index;
    uint64_t metro_bar_count;
    uint32_t metro_bpm_milli;
    uint8_t metro_event_flags;    /* bit0=click, bit1=strong, bit2=macro_secondary, bit3=sub, bit4=gap_bar */
    uint8_t _pad0;
    uint16_t metro_phase_q16;     /* 0..65535 continuous bar phase (0=beat 1 downbeat) */
} TonusTunerFrame;

typedef struct TonusDebugInfo {
    float raw_hz;
    float smoothed_hz;
    float raw_confidence;
    float env_fast_rms;
    float env_slow_rms;
    float noise_floor_rms;
    float inharmonicity_b;
    uint8_t gate_state;
    uint8_t reject_reason;
    uint8_t hop_ran;
    uint8_t _pad0;
} TonusDebugInfo;

typedef struct TonusCapoEstimate {
    uint8_t state;                  /* 0=IDLE, 1=NEED_MORE, 2=DETECTED, 3=AMBIGUOUS, 4=NO_CAPO */
    uint8_t estimated_capo;         /* 0..12 */
    uint8_t runner_up_capo;         /* 0..12 */
    uint8_t matched_count;
    uint8_t unmatched_count;
    uint8_t observation_count;
    uint8_t active_mode;            /* 0=passive, 1=explicit */
    uint8_t _pad0;
    uint32_t huber_mean_cc;
    int32_t margin;
    uint16_t matched_string_mask;
    uint16_t distinguishing_string_mask;
} TonusCapoEstimate;

typedef struct TonusMetroConfig {
    uint32_t bpm_milli;           /* 20000..300000 */
    uint8_t time_sig_num;         /* 1..16 */
    uint8_t time_sig_den;         /* 2, 4, 8, 16 */
    uint8_t compound_6_8;         /* 1 = [3,3] macro-beat grouping */
    uint8_t bpm_reference;        /* TonusBpmReference */
    uint8_t subdivision;          /* 1..4 */
    uint8_t voice;                /* 0=wood, 1=digital, 2=rim */
    uint16_t swing_bps;           /* 5000..7500 */
    uint8_t accents[16];          /* 0=mute, 1=weak, 2=strong */
    uint8_t trainer_enabled;
    uint8_t trainer_bars_per_step;
    uint16_t _pad0;
    uint32_t trainer_target_bpm_milli;
    uint32_t trainer_step_bpm_milli;
} TonusMetroConfig;

typedef struct TonusMetroAdvancedConfig {
    uint8_t enabled;
    uint8_t beat_count;           /* 1..=16 */
    uint8_t sub_accent_level;     /* 0=soft sub, 1=normal beat level */
    uint8_t poly_enabled;         /* 0/1 */
    uint8_t poly_pulses;          /* 1..=12 */
    uint8_t poly_span_beats;      /* 0=full bar, else 1..=16 */
    uint8_t poly_voice;           /* 0=wood, 1=digital, 2=rim, 3=clave */
    uint8_t gap_play_bars;        /* 0=off, 1..=16 */
    uint8_t gap_mute_bars;        /* 0..=8 */
    uint8_t _pad0[3];
    uint8_t beat_weights[16];     /* 1..=8 */
    uint8_t beat_subdivisions[16];/* 1..=6 */
    uint8_t beat_sub_masks[16];   /* bits 0..5 */
    uint8_t beat_accents[16];     /* 0..=3 */
} TonusMetroAdvancedConfig;

typedef struct TonusSpellContext {
    int32_t key_signature_fifths; /* -7..+7 (negative=flats, positive=sharps) */
    uint8_t accidental_pref;      /* TonusAccidentalPref */
    uint8_t tuning_is_flat;       /* 1 for Eb Standard, etc. */
    uint8_t _pad0[2];
} TonusSpellContext;

typedef struct TonusChordQuery {
    uint8_t root_pc;              /* 0..11 */
    uint8_t quality;              /* 0=maj,1=min,2=dom7,3=maj7,4=min7,5=sus4,6=add9 */
    uint8_t capo_fret;            /* 0..12 */
    uint8_t max_stretch;          /* default 4 */
    uint8_t num_strings;          /* 4..8 */
    uint8_t _pad0[3];
    int32_t open_midis[TONUS_MAX_CHORD_STRINGS];
} TonusChordQuery;

typedef struct TonusChordVoicing {
    int8_t frets[TONUS_MAX_CHORD_STRINGS];   /* -1=muted, >=0 absolute fret */
    uint8_t fingers[TONUS_MAX_CHORD_STRINGS];
    uint8_t base_fret;
    uint8_t barre_fret;                      /* 0 = none */
    uint8_t barre_from_string;
    uint8_t barre_to_string;
    uint8_t num_strings;
    uint8_t _pad0[3];
    uint32_t rank_score;
} TonusChordVoicing;

typedef struct TonusLibraryChord {
    uint8_t instrument;
    uint8_t root_pc;
    uint8_t quality;
    int8_t bass_pc;
    uint8_t style;
    uint8_t caged;
    uint8_t num_strings;
    uint8_t base_fret;
    uint8_t barre_fret;
    uint8_t barre_from_string;
    uint8_t barre_to_string;
    uint8_t root_string_mask;
    uint8_t lowest_bass_string;
    uint8_t primary_bass_string;
    uint8_t alt_bass_string;
    uint8_t difficulty;
    uint8_t reentrant_bass_exact;
    uint8_t _pad0[3];
    int8_t frets[8];
    uint8_t fingers[8];
    uint8_t intervals[8];
} TonusLibraryChord;

typedef struct TonusPatternInfo {
    uint16_t index;
    uint8_t category;
    uint8_t instrument_hint;
    uint8_t time_sig_num;
    uint8_t time_sig_den;
    uint8_t compound_6_8;
    uint8_t bpm_ref;
    uint8_t subdivision;
    uint8_t step_count;
    uint16_t default_bpm;
    uint16_t swing_bps;
    char id[32];
    uint8_t step_actions[32];
    uint8_t step_accents[32];
    uint8_t step_finger_masks[32];
    uint8_t step_targets[32];
    uint8_t step_roles[128];
    uint8_t genre;
    uint8_t difficulty;
    char title[40];
} TonusPatternInfo;

typedef struct TonusTrainerChordSlot {
    int32_t open_midis[8];
    int8_t frets[8];
    uint8_t num_strings;
    uint8_t root_pc;
    int8_t bass_pc;
    uint8_t primary_bass_string;
    uint8_t alt_bass_string;
    uint8_t lowest_bass_string;
    uint8_t beats;                /* 0 = fallback to cfg.beats_per_chord */
    uint8_t _pad0;
} TonusTrainerChordSlot;

typedef struct TonusTrainerConfig {
    uint8_t mode;
    uint16_t pattern_index;
    uint8_t chord_count;
    uint8_t beats_per_chord;
    uint8_t count_in_bars;
    uint8_t speed_pct;
    uint8_t click_mix;
    uint8_t material;
    uint8_t mic_check_enabled;
    uint8_t _pad0[2];
    uint32_t base_bpm_milli;
    uint8_t ramp_enabled;
    uint8_t ramp_bars_per_step;
    uint8_t _pad1[2];
    uint32_t ramp_target_bpm_milli;
    uint32_t ramp_step_bpm_milli;
    uint16_t swing_bps;
    uint8_t _pad2[2];
    TonusTrainerChordSlot slots[8];
} TonusTrainerConfig;

typedef struct TonusTrainerFrame {
    uint8_t playing;
    uint8_t in_count_in;
    uint8_t count_in_beats_left;
    uint8_t active_chord_slot;
    uint8_t next_chord_slot;
    uint8_t beats_until_change;
    uint8_t active_finger_mask;
    uint8_t active_action;
    int16_t active_step;
    uint8_t plucked_string_mask;
    uint8_t mic_match_score_q8;
    uint32_t practice_bar;
    uint32_t current_bpm_milli;
    int16_t last_onset_err_ms;
    uint8_t paused;
    uint8_t _pad0;
    uint8_t string_pulse_q8[8];
} TonusTrainerFrame;

uint32_t tonus_abi_version(void);

TonusStatus tonus_engine_new(
    const TonusEngineConfig *cfg,
    TonusEngine **out_engine
);

void tonus_engine_free(TonusEngine *engine);

TonusStatus tonus_engine_set_config(
    TonusEngine *engine,
    const TonusRuntimeConfig *cfg
);

TonusStatus tonus_engine_process_block(
    TonusEngine *engine,
    const float *mic_in,
    size_t n_frames,
    float *synth_out_opt,
    TonusTunerFrame *out_frame
);

TonusStatus tonus_engine_process_synth_only(
    TonusEngine *engine,
    float *synth_out,
    size_t n_frames,
    TonusTunerFrame *out_frame
);

TonusStatus tonus_engine_get_debug_info(
    const TonusEngine *engine,
    TonusDebugInfo *out_debug
);

TonusStatus tonus_engine_trigger_pluck(
    TonusEngine *engine,
    uint32_t midi_or_freq_milli_hz,
    uint8_t material
);

TonusStatus tonus_engine_trigger_chuck(TonusEngine *engine);

/* Off-RT only: decode a `.tnbank` multi-sample bank (`material`: 0=steel, 1=nylon). */
TonusStatus tonus_engine_load_sample_bank(
    TonusEngine *engine,
    const uint8_t *bytes,
    size_t len,
    uint8_t material
);

/* Sample-accurate chord strum/arpeggio (`direction`: 0=down, 1=up, 2=arpUp, 3=arpDown, 4=pinch). */
TonusStatus tonus_engine_trigger_chord(
    TonusEngine *engine,
    const int32_t *midis,
    size_t count,
    uint8_t direction,
    float velocity,
    float spread_ms,
    uint8_t material,
    uint8_t damp_prev
);

/* Smoothly damp all active ringing voices over `fade_ms` milliseconds. */
TonusStatus tonus_engine_stop_strings(
    TonusEngine *engine,
    float fade_ms
);

TonusStatus tonus_metro_configure(
    TonusEngine *engine,
    const TonusMetroConfig *cfg
);

TonusStatus tonus_metro_configure_advanced(
    TonusEngine *engine,
    const TonusMetroAdvancedConfig *cfg
);

TonusStatus tonus_metro_transport(
    TonusEngine *engine,
    TonusMetroCmd cmd
);

TonusStatus tonus_theory_spell_note(
    int32_t midi,
    const TonusSpellContext *ctx,
    char *out_buf,
    size_t cap
);

TonusStatus tonus_theory_solve_chords(
    const TonusChordQuery *q,
    TonusChordVoicing *out_arr,
    size_t max_out,
    size_t *out_count
);

TonusStatus tonus_store_migrate_json(
    const char *in_json,
    char **out_json,
    size_t *out_len
);

void tonus_string_free(char *ptr, size_t len);

/* Additive Trainer & Library v1 extensions (TONUS_ABI_VERSION remains 1u). */
TonusStatus tonus_theory_query_chords(
    uint8_t instrument,
    uint8_t root_pc,
    uint8_t quality,
    int8_t bass_pc,
    TonusLibraryChord *out_arr,
    size_t max_out,
    size_t *out_count
);

size_t tonus_theory_pattern_count(void);

TonusStatus tonus_theory_get_pattern(
    size_t index,
    TonusPatternInfo *out_info
);

TonusStatus tonus_theory_progression_json(
    char **out_json,
    size_t *out_len
);

TonusStatus tonus_engine_trigger_string_pluck(
    TonusEngine *engine,
    int32_t midi,
    int8_t string_index,
    float velocity,
    uint8_t material
);

TonusStatus tonus_trainer_configure(
    TonusEngine *engine,
    const TonusTrainerConfig *cfg
);

TonusStatus tonus_trainer_transport(
    TonusEngine *engine,
    uint32_t cmd
);

TonusStatus tonus_trainer_get_frame(
    const TonusEngine *engine,
    TonusTrainerFrame *out_frame
);

TonusStatus tonus_engine_process_block_stereo(
    TonusEngine *engine,
    const float *mic_in,
    size_t n_frames,
    float *synth_out_stereo_opt,
    TonusTunerFrame *out_frame
);

TonusStatus tonus_engine_process_synth_only_stereo(
    TonusEngine *engine,
    float *synth_out_stereo,
    size_t n_frames,
    TonusTunerFrame *out_frame
);

uint8_t tonus_engine_has_sample_bank(
    const TonusEngine *engine,
    uint8_t material
);

TonusStatus tonus_engine_set_mix(
    TonusEngine *engine,
    const TonusMixConfig *cfg
);

/* Additive Auto Capo Detection v1 extensions (TONUS_ABI_VERSION remains 1u). */
TonusStatus tonus_capo_set_detect_mode(
    TonusEngine *engine,
    uint8_t enabled
);

TonusStatus tonus_capo_get_estimate(
    const TonusEngine *engine,
    TonusCapoEstimate *out_estimate
);

TonusStatus tonus_capo_reset(
    TonusEngine *engine
);

#ifdef __cplusplus
}
#endif

#endif /* TONUS_H */
