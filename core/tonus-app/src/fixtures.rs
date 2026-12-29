//! Deterministic visual-matrix fixtures shared across all Tonus platform shells.

use crate::state::AppState;
use crate::types::{
    CapoEstimateSnapshot, ChordDisplayMode, ChordInstrumentKind, ChordLibraryCategory,
    FrameSnapshot, PitchTrailSample, TonusTab, TrainerFrameSnapshot, TrainerStudioMode,
    TransportOwner, DEFAULT_GUITAR_VOLUME, DEFAULT_METRO_VOLUME, SIGNAL_IDENTIFYING,
    SIGNAL_MUTED, SIGNAL_PITCH, SIGNAL_SILENT, SIGNAL_WRONG_STRING,
};
use std::collections::BTreeSet;
use tonus_theory::pattern_library::PATTERN_LIBRARY;

fn make_frame(
    frame_index: u64,
    frequency_hz: f32,
    target_frequency_hz: f32,
    cents: f32,
    confidence: f32,
    rms: f32,
    db: f32,
    detected_midi: i32,
    matched_string_index: i32,
    signal_state: u8,
    direction: u8,
    in_tune: bool,
    mic_blank_active: bool,
) -> FrameSnapshot {
    FrameSnapshot {
        frame_index,
        frequency_hz,
        target_frequency_hz,
        cents,
        confidence,
        rms,
        db,
        detected_midi,
        matched_string_index,
        signal_state,
        direction,
        in_tune,
        chime_triggered: false,
        mic_blank_active,
        decay_frozen: false,
        metro_beat_index: 0,
        metro_sub_index: 0,
        metro_bar_count: 1,
        metro_bpm_milli: 100_000,
        metro_event_flags: 0,
        metro_phase_q16: 0,
    }
}

fn tuned(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

pub fn apply_fixture(state: &mut AppState, name: &str, now_s: f64) -> bool {
    state.fixture_locked = true;
    state.fixture_badge = Some(name.to_string());
    state.fixture_show_capo_popover = false;
    match name {
        "idle_no_mic" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = false;
            state.tuner.auto_mode = true;
            state.tuner.tuned_strings.clear();
            state.tuner.frame = FrameSnapshot::default();
        }
        "idle_mic_active" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.tuned_strings = tuned(&["E2", "A2"]);
            state.tuner.frame = make_frame(10, 0.0, 0.0, 0.0, 0.0, 0.002, -54.0, 0, -1, SIGNAL_SILENT, 0, false, false);
        }
        "too_low_18c" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.selected_string_index = 4;
            state.tuner.tuned_strings = tuned(&["E2", "A2", "D3", "G3"]);
            state.tuner.frame = make_frame(98, 244.39, 246.942, -18.0, 0.97, 0.19, -14.8, 59, 4, SIGNAL_PITCH, 1, false, false);
        }
        "confirming_in_tune" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.selected_string_index = 4;
            state.tuner.tuned_strings = tuned(&["E2", "A2", "D3", "G3"]);
            state.tuner.frame = make_frame(120, 247.08, 246.942, 1.0, 0.98, 0.21, -13.6, 59, 4, SIGNAL_PITCH, 0, false, false);
        }
        "all_tuned_6_of_6" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.tuned_strings = state
                .current_preset()
                .map(|p| p.strings.iter().map(|s| s.id.clone()).collect())
                .unwrap_or_else(|| tuned(&["E2", "A2", "D3", "G3", "B3", "E4"]));
            state.tuner.frame = make_frame(200, 0.0, 0.0, 0.0, 0.0, 0.002, -54.0, 0, -1, SIGNAL_SILENT, 0, false, false);
        }
        "wide_accidental_csharp6" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.selected_preset_id = "chromatic".to_string();
            state.tuner.accidental_pref = "sharps".to_string();
            state.tuner.frame = make_frame(210, 1108.73, 1108.73, 0.0, 0.99, 0.22, -13.2, 85, -1, SIGNAL_PITCH, 3, true, false);
        }
        "identifying_string" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.tuned_strings = tuned(&["E2", "D3"]);
            state.tuner.frame = make_frame(140, 0.0, 0.0, 0.0, 0.0, 0.14, -17.1, 0, -1, SIGNAL_IDENTIFYING, 0, false, false);
        }
        "wrong_string" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = false;
            state.tuner.selected_string_index = 2;
            state.tuner.tuned_strings = tuned(&["E2"]);
            state.tuner.frame = make_frame(145, 110.07, 146.832, 0.0, 0.94, 0.16, -15.9, 45, 2, SIGNAL_WRONG_STRING, 0, false, false);
        }
        "chime_blanking" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.auto_mode = true;
            state.tuner.tuned_strings = tuned(&["E2", "A2"]);
            let midi = state
                .current_preset()
                .and_then(|p| p.strings.iter().find(|s| s.id == "A2"))
                .map(|s| s.midi);
            state.tuner.last_locked_string_id = midi.map(|_| "A2".to_string());
            state.tuner.last_locked_midi = midi;
            state.tuner.frame = make_frame(150, 0.0, 0.0, 0.0, 0.0, 0.08, -21.9, 0, -1, SIGNAL_MUTED, 0, false, true);
        }
        "active_pitch_lock" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.tuner.tuned_strings = tuned(&["E2", "A2"]);
            state.tuner.selected_string_index = 2;
            state.tuner.lock_burst_key = 1;
            state.tuner.prev_in_tune = true;
            state.tuner.frame = make_frame(128, 146.832, 146.832, 0.4, 0.99, 0.24, -12.4, 50, 2, SIGNAL_PITCH, 3, true, false);
            state.tuner.trail = (0..32)
                .map(|i| {
                    let age = (31 - i) as f64 * 0.055;
                    let c = if i > 22 { 0.35 } else { (22 - i) as f64 * -0.95 * (i as f64 * 0.35).cos() };
                    PitchTrailSample { id: (i + 100) as u64, cents: c, in_tune: c.abs() <= state.tuner.tolerance_cents, timestamp: now_s - age }
                })
                .collect();
        }
        "active_pitch_flat" => {
            state.selected_tab = TonusTab::Tuner;
            state.tuner.tuned_strings = tuned(&["E2"]);
            state.tuner.selected_string_index = 1;
            state.tuner.frame = make_frame(96, 108.45, 110.0, -24.6, 0.96, 0.19, -15.2, 45, 1, SIGNAL_PITCH, 1, false, false);
            state.tuner.trail = (0..28)
                .map(|i| {
                    let age = (27 - i) as f64 * 0.06;
                    let c = -24.6 - (27 - i) as f64 * 0.45 * (i as f64 * 0.4).sin();
                    PitchTrailSample { id: (i + 150) as u64, cents: c, in_tune: false, timestamp: now_s - age }
                })
                .collect();
        }
        "active_pitch_sharp" => {
            state.selected_tab = TonusTab::Tuner;
            state.tuner.tuned_strings = tuned(&["E2", "A2", "D3"]);
            state.tuner.selected_string_index = 3;
            state.tuner.frame = make_frame(112, 198.48, 196.0, 21.8, 0.97, 0.21, -13.8, 55, 3, SIGNAL_PITCH, 2, false, false);
            state.tuner.trail = (0..28)
                .map(|i| {
                    let age = (27 - i) as f64 * 0.06;
                    let c = 21.8 + (27 - i) as f64 * 0.35 * (i as f64 * 0.45).sin();
                    PitchTrailSample { id: (i + 180) as u64, cents: c, in_tune: false, timestamp: now_s - age }
                })
                .collect();
        }
        "bass_b0_lock" => {
            state.selected_tab = TonusTab::Tuner;
            state.mic_active = true;
            state.selected_preset_id = "bass-5-standard".to_string();
            state.headstock_style = "electric".to_string();
            state.tuner.selected_string_index = 0;
            state.tuner.lock_burst_key = 1;
            state.tuner.prev_in_tune = true;
            state.tuner.frame = make_frame(240, 30.868, 30.868, -0.3, 0.96, 0.19, -14.1, 23, 0, SIGNAL_PITCH, 3, true, false);
            state.tuner.trail = (0..28)
                .map(|i| {
                    let age = (27 - i) as f64 * 0.055;
                    let c = if i > 20 { -0.3 } else { (i - 20) as f64 * 0.65 };
                    PitchTrailSample { id: (i + 200) as u64, cents: c, in_tune: c.abs() <= state.tuner.tolerance_cents, timestamp: now_s - age }
                })
                .collect();
        }
        "metronome_mid_beat_trainer_on" => {
            state.selected_tab = TonusTab::Metronome;
            state.metro.time_sig_num = 6; state.metro.time_sig_den = 8; state.metro.compound_6_8 = true;
            state.metro.bpm_reference = "dotted_quarter".to_string();
            state.metro.rhythm_preset_id = "std-6-8".to_string();
            state.metro.bpm = 72.0; state.metro.trainer_enabled = true; state.metro.trainer_target_bpm = 112.0;
            state.metro.swing_bps = 5800; state.metro.metro_running = true;
            state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 1; state.metro.metro_bar_count = 7; state.metro.metro_phase_q16 = 41_943;
        }
        "metronome_44_swung" => {
            state.selected_tab = TonusTab::Metronome;
            state.metro.time_sig_num = 4; state.metro.time_sig_den = 4; state.metro.compound_6_8 = false;
            state.metro.bpm_reference = "quarter".to_string(); state.metro.subdivision = 2;
            state.metro.bpm = 96.0; state.metro.swing_bps = 6600; state.metro.metro_running = true;
            state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 0; state.metro.metro_bar_count = 3; state.metro.metro_phase_q16 = 10_800;
        }
        "metro_mixed_2223" => {
            state.selected_tab = TonusTab::Metronome; state.metro.bpm = 112.0;
            state.metro.apply_metro_preset_id("mix-44-2223");
            state.metro.metro_running = true; state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 3; state.metro.metro_bar_count = 2; state.metro.metro_phase_q16 = 54_000;
        }
        "metro_aksak_78_223" => {
            state.selected_tab = TonusTab::Metronome; state.metro.bpm = 120.0;
            state.metro.apply_metro_preset_id("odd-78-223");
            state.metro.metro_running = true; state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 2; state.metro.metro_bar_count = 4; state.metro.metro_phase_q16 = 46_000;
        }
        "metro_poly_32" => {
            state.selected_tab = TonusTab::Metronome; state.metro.bpm = 104.0;
            state.metro.apply_metro_preset_id("poly-3-2");
            state.metro.metro_running = true; state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 1; state.metro.metro_bar_count = 3; state.metro.metro_phase_q16 = 42_000;
        }
        "metro_gap_muted" => {
            state.selected_tab = TonusTab::Metronome; state.metro.bpm = 100.0;
            state.metro.apply_metro_preset_id("gap-3-1");
            state.metro.metro_running = true; state.metro.transport_owner = TransportOwner::Metronome;
            state.metro.metro_beat_index = 1; state.metro.metro_bar_count = 4; state.metro.metro_is_gap_bar = true; state.metro.metro_phase_q16 = 22_000;
        }
        "metronome_quarter_swing_off" => {
            state.selected_tab = TonusTab::Metronome; state.metro.time_sig_num = 4; state.metro.time_sig_den = 4;
            state.metro.compound_6_8 = false; state.metro.bpm_reference = "quarter".to_string(); state.metro.subdivision = 1;
            state.metro.bpm = 104.0; state.metro.trainer_enabled = true; state.metro.trainer_target_bpm = 140.0;
            state.metro.trainer_step_bpm = 2.5; state.metro.trainer_bars_per_step = 4; state.metro.swing_bps = 5800;
        }
        "metronome_ramp_off" => {
            state.selected_tab = TonusTab::Metronome; state.metro.time_sig_num = 4; state.metro.time_sig_den = 4;
            state.metro.compound_6_8 = false; state.metro.bpm_reference = "quarter".to_string(); state.metro.subdivision = 1;
            state.metro.bpm = 100.0; state.metro.trainer_enabled = false; state.metro.trainer_target_bpm = 140.0;
            state.metro.trainer_step_bpm = 2.0; state.metro.trainer_bars_per_step = 4; state.metro.swing_bps = 5800;
        }
        "metronome_swing_on" => {
            state.selected_tab = TonusTab::Metronome; state.metro.time_sig_num = 4; state.metro.time_sig_den = 4;
            state.metro.compound_6_8 = false; state.metro.bpm_reference = "quarter".to_string(); state.metro.subdivision = 2;
            state.metro.bpm = 96.0; state.metro.trainer_enabled = true; state.metro.trainer_target_bpm = 132.0;
            state.metro.trainer_step_bpm = 2.0; state.metro.trainer_bars_per_step = 8; state.metro.swing_bps = 6200;
        }
        "chord_capo_base_fret" => {
            state.selected_tab = TonusTab::Chords; state.capo.capo_fret = 2; state.trainer.selected_chord_id = "Bm".to_string();
        }
        "rhythm_playback" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_playing = true;
        }
        "settings_toggles_on" => {
            state.selected_tab = TonusTab::Settings; state.tuner.temperament = "sweetened".to_string();
            state.tuner.sound_enabled = true; state.tuner.haptics_enabled = true; state.left_handed = true;
            state.metro.trainer_enabled = true; state.headstock_style = "classical".to_string();
            state.theme = "amber".to_string(); state.tuner.chime_blank_ms = 900;
        }
        "settings_wave_d" => {
            state.selected_tab = TonusTab::Settings; state.theme = "auto".to_string();
            state.tuner.noise_gate_rms = 0.0040; state.tuner.a4_hz = 440.0;
            state.tuner.temperament = "sweetened".to_string(); state.tuner.sound_enabled = true;
            state.tuner.haptics_enabled = true; state.metro.trainer_enabled = true;
        }
        "all_tuned" => {
            state.selected_tab = TonusTab::Tuner;
            if let Some(p) = state.current_preset().cloned() {
                state.tuner.tuned_strings = p.strings.iter().map(|s| s.id.clone()).collect();
                state.tuner.all_tuned_chime_played = true;
                state.tuner.selected_string_index = p.strings.len().saturating_sub(1);
                state.tuner.lock_burst_key = 1;
                state.tuner.prev_in_tune = true;
                if let Some(last) = p.strings.last() {
                    let freq = (state.tuner.a4_hz * 2.0_f64.powf((last.midi - 69) as f64 / 12.0)) as f32;
                    state.tuner.frame = make_frame(320, freq, freq, 0.2, 0.99, 0.22, -13.1, last.midi, (p.strings.len() - 1) as i32, SIGNAL_PITCH, 3, true, false);
                }
            }
        }
        "chords_guitar_voicings" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_root_pc = 0; state.trainer.chord_quality = 0; state.trainer.chord_display_mode = ChordDisplayMode::Both;
            state.trainer.chord_voicing_index = 0;
        }
        "chords_auditioning" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_root_pc = 0; state.trainer.chord_quality = 0; state.trainer.chord_display_mode = ChordDisplayMode::Both;
            state.trainer.chord_voicing_index = 0; state.is_auditioning_chord = true;
            state.metro.transport_owner = TransportOwner::ChordAudition;
        }
        "chords_cm_8fr" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_root_pc = 0; state.trainer.chord_quality = 1; state.trainer.chord_display_mode = ChordDisplayMode::Both;
        }
        "chords_ukulele_high_g" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::UkuleleHighG;
            state.trainer.chord_lib_category = ChordLibraryCategory::Slash; state.trainer.chord_root_pc = 0;
            state.trainer.chord_quality = 0; state.trainer.chord_slash_bass_pc = 4; state.trainer.chord_display_mode = ChordDisplayMode::Both;
        }
        "trainer_demo_active" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::Demo;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.trainer.use_progression_loop = true;
            state.trainer.selected_progression_id = "pop-1564".to_string(); state.trainer.selected_pattern_index = 14;
            state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 0, next_chord_slot: 1, beats_until_change: 2, active_finger_mask: 0x05, active_action: 5, active_step: 2, plucked_string_mask: 0x12, mic_match_score_q8: 0, practice_bar: 3, current_bpm_milli: 92_000, last_onset_err_ms: 0, paused: false, string_pulse_q8: [20, 220, 80, 140, 240, 60, 0, 0] };
        }
        "demo_stopped_preview" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::Demo;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.trainer.use_progression_loop = true;
            state.trainer.selected_progression_id = "pop-1564".to_string(); state.trainer.selected_pattern_index = 1;
            state.trainer.trainer_playing = false; state.trainer.trainer_paused = false;
            state.trainer.inspected_chord_slot = Some(3);
            state.trainer.trainer_frame = TrainerFrameSnapshot::default();
        }
        "demo_paused_preview" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::Demo;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.trainer.use_progression_loop = true;
            state.trainer.selected_progression_id = "pop-1564".to_string(); state.trainer.selected_pattern_index = 1;
            state.trainer.trainer_playing = true; state.trainer.trainer_paused = true;
            state.trainer.inspected_chord_slot = Some(3); state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 1, next_chord_slot: 2, beats_until_change: 2, active_finger_mask: 0, active_action: 3, active_step: 4, plucked_string_mask: 0, mic_match_score_q8: 0, practice_bar: 2, current_bpm_milli: 96_000, last_onset_err_ms: 0, paused: true, string_pulse_q8: [0; 8] };
        }
        "trainer_chord_drill" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::ChordDrill;
            state.trainer.trainer_ramp_enabled = true; state.trainer.trainer_ramp_target_bpm = 112.0;
            state.trainer.trainer_mic_check_enabled = true; state.trainer.trainer_count_in_bars = 1;
            state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 1, next_chord_slot: 2, beats_until_change: 2, active_finger_mask: 0, active_action: 2, active_step: 4, plucked_string_mask: 0x3F, mic_match_score_q8: 204, practice_bar: 5, current_bpm_milli: 88_000, last_onset_err_ms: -12, paused: false, string_pulse_q8: [210, 180, 160, 150, 130, 190, 0, 0] };
        }
        "trainer_pattern_drill_slow" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::PatternDrill;
            state.trainer.chord_instrument = ChordInstrumentKind::UkuleleHighG; state.selected_preset_id = "ukulele-standard".to_string();
            state.string_material = "nylon".to_string(); state.trainer.selected_pattern_index = 2;
            state.trainer.trainer_speed_pct = 70; state.trainer.trainer_single_bar_loop = true; state.trainer.trainer_click_mix = 2;
            state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 0, next_chord_slot: 0, beats_until_change: 4, active_finger_mask: 0, active_action: 4, active_step: 2, plucked_string_mask: 0, mic_match_score_q8: 0, practice_bar: 2, current_bpm_milli: 70_000, last_onset_err_ms: 0, paused: false, string_pulse_q8: [0; 8] };
        }
        "trainer_presets_progress" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::ChordDrill;
            state.trainer.trainer_bpm = 84.0; state.trainer.trainer_ramp_enabled = true; state.trainer.trainer_ramp_target_bpm = 108.0;
            state.trainer.trainer_progress.streak_days = 5; state.trainer.trainer_progress.total_practice_s = 2400;
            state.trainer.trainer_progress.pattern_best_bpm.insert("strum-folk-island".to_string(), 96.0);
            state.trainer.trainer_playing = false; state.trainer.trainer_frame = TrainerFrameSnapshot::default();
        }
        "chords_wave_c_slash_capo" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_lib_category = ChordLibraryCategory::Slash; state.capo.capo_fret = 2;
            state.trainer.starred_chords = vec!["0:0:-1".into(), "9:1:-1".into(), "7:0:11".into()];
            state.trainer.chord_root_pc = 2; state.trainer.chord_quality = 0; state.trainer.chord_slash_bass_pc = 6;
        }
        "chords_wave_c_search" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_search_query = "F#m7".to_string();
            state.trainer.starred_chords = vec!["6:4:-1".into(), "0:0:-1".into(), "9:1:-1".into()];
            state.trainer.chord_root_pc = 6; state.trainer.chord_quality = 4; state.trainer.chord_slash_bass_pc = -1;
        }
        "trainer_chord_drill_idle" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::ChordDrill;
            state.trainer.trainer_bpm = 88.0; state.trainer.trainer_ramp_enabled = true; state.trainer.trainer_ramp_target_bpm = 112.0;
            state.trainer.trainer_playing = false; state.trainer.trainer_frame = TrainerFrameSnapshot::default();
        }
        "trainer_pattern_drill_chord" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::PatternDrill;
            state.trainer.selected_pattern_index = 1; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_root_pc = 9; state.trainer.chord_quality = 1;
            state.trainer.starred_chords = vec!["0:0:-1".into(), "7:0:-1".into(), "9:1:-1".into(), "5:0:-1".into()];
            state.trainer.trainer_progress.pattern_best_bpm.insert("strum-folk-island".to_string(), 104.0);
            state.trainer.trainer_speed_pct = 80; state.trainer.trainer_single_bar_loop = true; state.trainer.trainer_click_mix = 1;
            state.trainer.trainer_playing = false;
        }
        "chords_capo_hero_selected" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.trainer.chord_lib_category = ChordLibraryCategory::All; state.trainer.chord_root_pc = 2;
            state.trainer.chord_quality = 0; state.trainer.chord_slash_bass_pc = -1; state.capo.capo_fret = 2;
        }
        "demo_uke_pattern_selected" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::Demo;
            state.trainer.chord_instrument = ChordInstrumentKind::UkuleleHighG; state.selected_preset_id = "ukulele-standard".to_string();
            state.string_material = "nylon".to_string(); state.trainer.use_progression_loop = true;
            if let Some((idx, pat)) = PATTERN_LIBRARY.iter().enumerate().find(|(_, p)| p.id == "strum-uke-island-chuck") {
                state.trainer.selected_pattern_index = idx;
                state.trainer.trainer_bpm = pat.default_bpm as f64;
            }
            state.trainer.trainer_playing = false; state.trainer.trainer_frame = TrainerFrameSnapshot::default();
        }
        "demo_royal_road_pop16" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::Demo;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.selected_preset_id = "guitar-standard".to_string();
            state.trainer.use_progression_loop = true; state.trainer.selected_progression_id = "royal-road-4536".to_string();
            state.trainer.trainer_key_pc = 0; state.trainer.trainer_bpm = 84.0;
            state.trainer.trainer_speed_pct = 100; state.trainer.trainer_click_mix = 2;
            state.metro.metro_volume = DEFAULT_METRO_VOLUME; state.metro.practice_guitar_volume = DEFAULT_GUITAR_VOLUME;
            if let Some((idx, pat)) = PATTERN_LIBRARY.iter().enumerate().find(|(_, p)| p.id == "strum-pop-16th-groove") {
                state.trainer.selected_pattern_index = idx;
                state.trainer.trainer_bpm = pat.default_bpm as f64;
            }
            state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 0, next_chord_slot: 1, beats_until_change: 2, active_finger_mask: 0, active_action: 3, active_step: 10, plucked_string_mask: 0x38, mic_match_score_q8: 0, practice_bar: 1, current_bpm_milli: 84_000, last_onset_err_ms: 0, paused: false, string_pulse_q8: [0, 0, 0, 140, 185, 230, 0, 0] };
        }
        "trainer_pattern_drill_capo" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::PatternDrill;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.capo.capo_fret = 2;
            state.trainer.chord_root_pc = 0; state.trainer.chord_quality = 0; state.trainer.chord_slash_bass_pc = -1;
            if let Some((idx, pat)) = PATTERN_LIBRARY.iter().enumerate().find(|(_, p)| p.id == "strum-pop-16th-groove") {
                state.trainer.selected_pattern_index = idx;
                state.trainer.trainer_bpm = pat.default_bpm as f64;
            }
            state.trainer.trainer_speed_pct = 80; state.trainer.trainer_click_mix = 2;
            state.metro.metro_volume = 0.55; state.metro.practice_guitar_volume = DEFAULT_GUITAR_VOLUME;
            state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: false, count_in_beats_left: 0, active_chord_slot: 0, next_chord_slot: 0, beats_until_change: 3, active_finger_mask: 0, active_action: 3, active_step: 13, plucked_string_mask: 0x38, mic_match_score_q8: 0, practice_bar: 1, current_bpm_milli: 67_200, last_onset_err_ms: 0, paused: false, string_pulse_q8: [0, 0, 0, 120, 165, 220, 0, 0] };
        }
        "trainer_chord_drill_countin" => {
            state.selected_tab = TonusTab::Rhythms; state.trainer.trainer_mode = TrainerStudioMode::ChordDrill;
            state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard; state.trainer.trainer_count_in_bars = 1;
            state.trainer.trainer_click_mix = 2; state.metro.metro_volume = 0.60; state.metro.practice_guitar_volume = DEFAULT_GUITAR_VOLUME;
            state.trainer.trainer_bpm = 88.0; state.trainer.trainer_playing = true; state.metro.transport_owner = TransportOwner::Trainer;
            state.trainer.trainer_frame = TrainerFrameSnapshot { playing: true, in_count_in: true, count_in_beats_left: 1, active_chord_slot: 0, next_chord_slot: 1, beats_until_change: 4, active_finger_mask: 0, active_action: 0, active_step: -1, plucked_string_mask: 0, mic_match_score_q8: 0, practice_bar: 0, current_bpm_milli: 88_000, last_onset_err_ms: 0, paused: false, string_pulse_q8: [0; 8] };
        }
        "capo_detecting" => {
            state.selected_tab = TonusTab::Tuner; state.selected_preset_id = "guitar-standard".to_string();
            state.mic_active = true; state.tuner.auto_mode = true; state.capo.tuner_capo_fret = 0;
            state.capo.capo_detect_mode = true; state.fixture_show_capo_popover = true;
            state.capo.capo_estimate = CapoEstimateSnapshot { state: 1, estimated_capo: 0, runner_up_capo: 0, matched_count: 2, unmatched_count: 0, observation_count: 2, active_mode: true, huber_mean_cc: 380, margin: 0, matched_string_mask: 0x05, distinguishing_string_mask: 0 };
            state.tuner.frame = make_frame(410, 0.0, 0.0, 0.0, 0.0, 0.002, -54.0, 0, -1, SIGNAL_SILENT, 0, false, false);
        }
        "capo_detected" => {
            state.selected_tab = TonusTab::Tuner; state.selected_preset_id = "guitar-standard".to_string();
            state.mic_active = true; state.tuner.auto_mode = true; state.capo.tuner_capo_fret = 0;
            state.capo.capo_detect_mode = true; state.fixture_show_capo_popover = true; state.tuner.frame = FrameSnapshot::default();
            state.capo.capo_estimate = CapoEstimateSnapshot { state: 2, estimated_capo: 2, runner_up_capo: 7, matched_count: 5, unmatched_count: 0, observation_count: 5, active_mode: true, huber_mean_cc: 340, margin: 2, matched_string_mask: 0x37, distinguishing_string_mask: 0 };
        }
        "capo_ambiguous" => {
            state.selected_tab = TonusTab::Tuner; state.selected_preset_id = "guitar-standard".to_string();
            state.mic_active = true; state.tuner.auto_mode = true; state.capo.tuner_capo_fret = 0;
            state.capo.capo_detect_mode = true; state.fixture_show_capo_popover = true; state.tuner.frame = FrameSnapshot::default();
            state.capo.capo_estimate = CapoEstimateSnapshot { state: 3, estimated_capo: 2, runner_up_capo: 7, matched_count: 4, unmatched_count: 0, observation_count: 4, active_mode: true, huber_mean_cc: 410, margin: 0, matched_string_mask: 0x1E, distinguishing_string_mask: 0x39 };
        }
        "capo_active_2" => {
            state.selected_tab = TonusTab::Tuner; state.selected_preset_id = "guitar-standard".to_string();
            state.mic_active = true; state.tuner.auto_mode = true; state.capo.tuner_capo_fret = 2;
            state.capo.capo_fret = 2; state.capo.capo_detect_mode = false;
            state.capo.capo_estimate = CapoEstimateSnapshot::default(); state.tuner.tuned_strings = tuned(&["E2", "A2"]);
            state.tuner.frame = make_frame(430, 277.183, 277.183, 0.2, 0.99, 0.22, -13.1, 61, 4, SIGNAL_PITCH, 3, true, false);
        }
        "chords_capo_12" => {
            state.selected_tab = TonusTab::Chords; state.trainer.chord_instrument = ChordInstrumentKind::GuitarStandard;
            state.selected_preset_id = "guitar-standard".to_string(); state.trainer.chord_root_pc = 0;
            state.trainer.chord_quality = 0; state.trainer.chord_slash_bass_pc = -1; state.capo.capo_fret = 12;
        }
        "mic_denied" | "output_error" => {
            // Error strings are localized by the shell; mark fixture active cleanly.
        }
        _ => return false,
    }
    true
}
