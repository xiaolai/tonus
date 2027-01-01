#![allow(unsafe_code)]

use serde_json::json;
use std::ptr;
use tonus_app::{
    spina_buf_free, spina_kernel_abi_version, spina_kernel_close, spina_kernel_dispatch,
    spina_kernel_open, spina_kernel_poll_effects, spina_kernel_snapshot, SpinaBuf,
    SpinaKernelHandle,
};

fn call_dispatch(h: *mut SpinaKernelHandle, cmd: serde_json::Value) -> (i32, serde_json::Value) {
    let bytes = serde_json::to_vec(&cmd).unwrap();
    let mut buf = SpinaBuf::EMPTY;
    let rc = spina_kernel_dispatch(h, bytes.as_ptr(), bytes.len(), &mut buf);
    let val: serde_json::Value = unsafe {
        serde_json::from_slice(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap()
    };
    spina_buf_free(buf);
    (rc, val)
}

fn call_snapshot(h: *mut SpinaKernelHandle) -> serde_json::Value {
    let mut buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_snapshot(h, &mut buf), 0);
    let val: serde_json::Value = unsafe {
        serde_json::from_slice(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap()
    };
    spina_buf_free(buf);
    val
}

fn call_effects(h: *mut SpinaKernelHandle) -> serde_json::Value {
    let mut buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_poll_effects(h, 64, &mut buf), 0);
    let val: serde_json::Value = unsafe {
        serde_json::from_slice(std::slice::from_raw_parts(buf.ptr, buf.len)).unwrap()
    };
    spina_buf_free(buf);
    val
}

#[test]
fn cabi_bytes_open_dispatch_snapshot_effects_and_lossless_roundtrip() {
    assert_eq!(spina_kernel_abi_version(), 1);
    let legacy = json!({
        "schema_version": 1,
        "language": "en",
        "theme": "emerald",
        "headstock_style": "acoustic",
        "string_material": "steel",
        "preset_id": "guitar-standard",
        "future_root_key": {"nested": 42},
        "tuner": {
            "a4_hz": 440.0,
            "temperament": "equal",
            "accidental_pref": "auto",
            "tolerance_cents": 4.0,
            "noise_gate_rms": 0.0012,
            "sound_enabled": true,
            "chime_blank_ms": 900,
            "haptics_enabled": true,
            "auto_mode": true,
            "capo_fret": 3,
            "future_tuner_flag": "keep_me"
        },
        "metronome": {
            "bpm": 100.0,
            "time_sig_num": 4,
            "time_sig_den": 4,
            "compound_6_8": false,
            "bpm_reference": "quarter",
            "subdivision": 1,
            "swing_bps": 5000,
            "voice": "wood",
            "accents": [2, 1, 1, 1],
            "trainer_enabled": false,
            "trainer_target_bpm": 140.0,
            "trainer_step_bpm": 2.0,
            "trainer_bars_per_step": 4,
            "future_metro_tag": true
        }
    });
    let cfg = serde_json::to_vec(&json!({ "persisted_json": legacy.to_string() })).unwrap();
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut open_buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_open(cfg.as_ptr(), cfg.len(), &mut h, &mut open_buf), 0);
    assert!(!h.is_null());
    spina_buf_free(open_buf);

    // 1. Legacy 0.0012 migrated to 0.0040; tunerCapoFret stays ephemeral 0; capoFret persisted 3.
    let snap = call_snapshot(h);
    assert!((snap["noise_gate_rms"].as_f64().unwrap() - 0.0040).abs() < 1e-6);
    assert_eq!(snap["capo_fret"], 3);
    assert_eq!(snap["tuner_capo_fret"], 0);

    // 2. Lossless export preserves unknown keys at root/tuner/metronome.
    let (rc, exp) = call_dispatch(h, json!({ "cmd": "export_persisted_json" }));
    assert_eq!(rc, 0);
    let saved: serde_json::Value = serde_json::from_str(exp["value"]["json"].as_str().unwrap()).unwrap();
    assert_eq!(saved["future_root_key"]["nested"], 42);
    assert_eq!(saved["tuner"]["future_tuner_flag"], "keep_me");
    assert_eq!(saved["metronome"]["future_metro_tag"], true);
    assert!((saved["tuner"]["noise_gate_rms"].as_f64().unwrap() - 0.0040).abs() < 1e-6);

    // 3. Capo FSM: explicit detect forces autoMode and emits StartMic.
    let _ = call_dispatch(h, json!({ "cmd": "set_auto_mode", "auto_mode": false }));
    let (rc, _) = call_dispatch(h, json!({ "cmd": "set_capo_detect_mode", "enabled": true }));
    assert_eq!(rc, 0);
    let snap = call_snapshot(h);
    assert_eq!(snap["auto_mode"], true);
    assert_eq!(snap["capo_detect_mode"], true);
    assert_eq!(snap["capo_estimate"]["state"], 1);
    let effs = call_effects(h);
    assert!(effs["effects"].as_array().unwrap().iter().any(|e| e["kind"] == "start_mic"));

    // 4. apply_tuner_capo(2, sync_chords: false) keeps Chords capo at 3, shifts summary to Capo 2.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "apply_tuner_capo", "fret": 2, "sync_chords": false }));
    assert_eq!(rc, 0);
    let snap = call_snapshot(h);
    assert_eq!(snap["tuner_capo_fret"], 2);
    assert_eq!(snap["capo_fret"], 3);
    assert_eq!(snap["active_tuning_summary_text"], "F# B E A C# F#");
    let _ = call_effects(h);

    // 5. Passive polled capo ignored while tuner_capo_fret > 0.
    let _ = call_dispatch(h, json!({
        "cmd": "apply_polled_capo_estimate",
        "estimate": {
            "state": 2, "estimated_capo": 5, "runner_up_capo": 0,
            "matched_count": 6, "unmatched_count": 0, "observation_count": 6,
            "active_mode": false, "huber_mean_cc": 100, "margin": 3,
            "matched_string_mask": 63, "distinguishing_string_mask": 0
        }
    }));
    assert_eq!(call_snapshot(h)["capo_estimate"]["state"], 0);

    // 6. Tap tempo + metro preset + volume mute roundtrip.
    let _ = call_dispatch(h, json!({ "cmd": "tap_tempo", "now_s": 10.0 }));
    let (_, tap) = call_dispatch(h, json!({ "cmd": "tap_tempo", "now_s": 10.5 }));
    assert_eq!(tap["value"]["bpm"], 120.0);
    let _ = call_dispatch(h, json!({ "cmd": "apply_metro_preset", "preset_id": "odd-78-223" }));
    assert_eq!(call_snapshot(h)["metro_pattern_badge_text"], "7/8 [2+2+3]");
    let _ = call_dispatch(h, json!({ "cmd": "toggle_metro_mute" }));
    assert_eq!(call_snapshot(h)["metro_volume"], 0.0);
    let _ = call_dispatch(h, json!({ "cmd": "toggle_metro_mute" }));
    assert!(call_snapshot(h)["metro_volume"].as_f64().unwrap() > 0.2);

    // 7. Trainer count-in exclusion, distinguishable live-frame path, ghost-credit clear, and streak.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "sync_snapshot_fields", "trainer_mode": "chord_drill", "trainer_playing": true, "trainer_count_in_bars": 1, "trainer_bpm": 120.0 }));
    assert_eq!(rc, 0);
    // Static count-in is 2s (earliest_practice_at_s=102.0), so flushing at 110.0 without live frames
    // would earn 8s. Because observe_trainer_frame reports in_count_in=true, pending stays 0 and earned=false.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "begin_trainer_segment", "now_s": 100.0, "include_count_in": true }));
    assert_eq!(rc, 0);
    let (rc, _) = call_dispatch(h, json!({
        "cmd": "observe_trainer_frame",
        "now_s": 101.0,
        "trainer_frame": {
            "playing": true, "in_count_in": true, "count_in_beats_left": 2,
            "active_chord_slot": 0, "next_chord_slot": 1, "beats_until_change": 4,
            "active_finger_mask": 0, "active_action": 0, "active_step": -1,
            "plucked_string_mask": 0, "mic_match_score_q8": 0, "practice_bar": 0,
            "current_bpm_milli": 120000, "last_onset_err_ms": 0, "string_pulse_q8": [0,0,0,0,0,0,0,0]
        }
    }));
    assert_eq!(rc, 0);
    let (rc, res) = call_dispatch(h, json!({ "cmd": "flush_and_record_trainer_session", "now_s": 110.0, "today_day": "2026-12-25" }));
    assert_eq!(rc, 0);
    assert_eq!(res["value"]["earned"], false);
    assert_eq!(call_snapshot(h)["pending_trainer_eligible_seconds"], 0);

    // Ghost-credit regression: flush 6s pending -> clear_pending_credit (abort) -> 0 pending.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "begin_trainer_segment", "now_s": 150.0, "include_count_in": false }));
    assert_eq!(rc, 0);
    let (rc, fl) = call_dispatch(h, json!({ "cmd": "flush_trainer_segment", "now_s": 156.0 }));
    assert_eq!(rc, 0);
    assert_eq!(fl["value"]["pending_seconds"], 6);
    let (rc, clr) = call_dispatch(h, json!({ "cmd": "clear_pending_credit" }));
    assert_eq!(rc, 0);
    assert_eq!(clr["value"]["pending_seconds"], 0);
    assert_eq!(call_snapshot(h)["pending_trainer_eligible_seconds"], 0);

    // Distinguishable positive control: static count-in is 8s (2 bars @ 60bpm => earliest=208.0),
    // but live frame exits count-in at 201.0 with practice_bar=0. Flushing at 206.0 yields 5s live
    // (0s static) and earns credit purely via the live-frame path (no practice_bar bypass).
    let (rc, _) = call_dispatch(h, json!({ "cmd": "sync_snapshot_fields", "trainer_count_in_bars": 2, "trainer_bpm": 60.0 }));
    assert_eq!(rc, 0);
    let (rc, _) = call_dispatch(h, json!({ "cmd": "begin_trainer_segment", "now_s": 200.0, "include_count_in": true }));
    assert_eq!(rc, 0);
    let (rc, _) = call_dispatch(h, json!({
        "cmd": "observe_trainer_frame",
        "now_s": 201.0,
        "trainer_frame": {
            "playing": true, "in_count_in": false, "count_in_beats_left": 0,
            "active_chord_slot": 0, "next_chord_slot": 1, "beats_until_change": 4,
            "active_finger_mask": 0, "active_action": 1, "active_step": 0,
            "plucked_string_mask": 0, "mic_match_score_q8": 0, "practice_bar": 0,
            "current_bpm_milli": 60000, "last_onset_err_ms": 0, "string_pulse_q8": [0,0,0,0,0,0,0,0]
        }
    }));
    assert_eq!(rc, 0);
    let (rc, res) = call_dispatch(h, json!({ "cmd": "flush_and_record_trainer_session", "now_s": 206.0, "today_day": "2026-12-25" }));
    assert_eq!(rc, 0);
    assert_eq!(res["value"]["earned"], true);
    assert_eq!(res["value"]["progress"]["streak_days"], 1);
    assert_eq!(res["value"]["progress"]["total_practice_s"], 5);

    // 8. Fixture loading works in Rust.
    let (rc, fx) = call_dispatch(h, json!({ "cmd": "apply_fixture", "name": "capo_active_2", "now_s": 500.0 }));
    assert_eq!(rc, 0);
    assert_eq!(fx["value"]["found"], true);
    let snap = call_snapshot(h);
    assert_eq!(snap["fixture_locked"], true);
    assert_eq!(snap["tuner_capo_fret"], 2);
    assert_eq!(snap["frame"]["detected_midi"], 61);

    spina_kernel_close(h);
}

#[test]
fn cabi_error_and_fail_closed_boundary_paths() {
    // 1. Null pointers return rc=1; close(null) and buf_free(EMPTY) are safe no-ops.
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_open(ptr::null(), 0, ptr::null_mut(), &mut buf), 1);
    assert_eq!(spina_kernel_open(ptr::null(), 0, &mut h, ptr::null_mut()), 1);
    assert_eq!(spina_kernel_dispatch(ptr::null_mut(), b"{}".as_ptr(), 2, &mut buf), 1);
    assert_eq!(spina_kernel_snapshot(ptr::null_mut(), &mut buf), 1);
    assert_eq!(spina_kernel_poll_effects(ptr::null_mut(), 4, &mut buf), 1);
    spina_kernel_close(ptr::null_mut());
    spina_buf_free(SpinaBuf::EMPTY);

    // 2. Invalid open config JSON returns rc=2 with null handle.
    let bad_cfg = b"{not json";
    assert_eq!(spina_kernel_open(bad_cfg.as_ptr(), bad_cfg.len(), &mut h, &mut buf), 2);
    assert!(h.is_null());
    spina_buf_free(buf);

    // 3. Future schema_version=2 reports persisted_load_error and blocks SaveState until acknowledged.
    let future_cfg = serde_json::to_vec(&json!({
        "persisted_json": r#"{"schema_version":2,"future":true}"#
    }))
    .unwrap();
    let mut open_buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_open(future_cfg.as_ptr(), future_cfg.len(), &mut h, &mut open_buf), 0);
    assert!(!h.is_null());
    let open_val: serde_json::Value = unsafe {
        serde_json::from_slice(std::slice::from_raw_parts(open_buf.ptr, open_buf.len)).unwrap()
    };
    spina_buf_free(open_buf);
    assert!(open_val["persisted_load_error"].as_str().unwrap().contains("SchemaUnsupported"));
    assert!(call_snapshot(h)["persisted_load_error"].is_string());

    // Mutating command must NOT emit SaveState while blocked, and export_persisted_json must fail closed (rc=4).
    let (rc, _) = call_dispatch(h, json!({ "cmd": "set_capo_fret", "fret": 2 }));
    assert_eq!(rc, 0);
    let effs = call_effects(h);
    assert!(!effs["effects"].as_array().unwrap().iter().any(|e| e["kind"] == "save_state"));
    let (rc, exp_blocked) = call_dispatch(h, json!({ "cmd": "export_persisted_json" }));
    assert_eq!(rc, 4);
    assert_eq!(exp_blocked["ok"], false);
    assert!(exp_blocked["error"].as_str().unwrap().contains("SchemaUnsupported"));

    // Invalid command JSON -> rc=2; unknown command / missing field -> rc=4.
    let bad_cmd = b"{bad";
    assert_eq!(spina_kernel_dispatch(h, bad_cmd.as_ptr(), bad_cmd.len(), &mut buf), 2);
    spina_buf_free(buf);
    let (rc, unk) = call_dispatch(h, json!({ "cmd": "no_such_command" }));
    assert_eq!(rc, 4);
    assert_eq!(unk["ok"], false);
    let (rc, miss) = call_dispatch(h, json!({ "cmd": "load_persisted_json" }));
    assert_eq!(rc, 4);
    assert_eq!(miss["ok"], false);

    // Explicit acknowledgement clears block and restores SaveState emission and export_persisted_json.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "acknowledge_persisted_load_error" }));
    assert_eq!(rc, 0);
    assert!(call_snapshot(h).get("persisted_load_error").is_none());
    let (rc, exp_ok) = call_dispatch(h, json!({ "cmd": "export_persisted_json" }));
    assert_eq!(rc, 0);
    assert_eq!(exp_ok["ok"], true);
    assert!(exp_ok["value"]["json"].is_string());
    let (rc, _) = call_dispatch(h, json!({ "cmd": "set_capo_fret", "fret": 4 }));
    assert_eq!(rc, 0);
    let effs = call_effects(h);
    assert!(effs["effects"].as_array().unwrap().iter().any(|e| e["kind"] == "save_state"));

    spina_kernel_close(h);
}

#[test]
fn tuning_catalog_109_presets_search_and_custom_crud_roundtrip() {
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut open_buf = SpinaBuf::EMPTY;
    let cfg = serde_json::to_vec(&json!({})).unwrap();
    assert_eq!(spina_kernel_open(cfg.as_ptr(), cfg.len(), &mut h, &mut open_buf), 0);
    spina_buf_free(open_buf);

    let snap = call_snapshot(h);
    assert_eq!(snap["tuning_catalog_version"], 2);
    assert_eq!(snap["custom_tunings"].as_array().unwrap().len(), 0);

    // 1. Query full catalog: 10 families, 12 instruments, 109 presets.
    let (rc, q_all) = call_dispatch(h, json!({ "cmd": "query_tuning_catalog" }));
    assert_eq!(rc, 0);
    assert_eq!(q_all["value"]["catalog_version"], 2);
    assert_eq!(q_all["value"]["families"].as_array().unwrap().len(), 10);
    assert_eq!(q_all["value"]["instruments"].as_array().unwrap().len(), 12);
    assert_eq!(q_all["value"]["presets"].as_array().unwrap().len(), 109);

    // Family + variant + query search.
    let (rc, q_g12) = call_dispatch(h, json!({ "cmd": "query_tuning_catalog", "family": "guitar", "variant": "12-string" }));
    assert_eq!(rc, 0);
    assert_eq!(q_g12["value"]["presets"].as_array().unwrap().len(), 6);

    let (rc, q_note) = call_dispatch(h, json!({ "cmd": "query_tuning_catalog", "query": "DADGAD" }));
    assert_eq!(rc, 0);
    assert!(q_note["value"]["presets"].as_array().unwrap().iter().any(|p| p["id"] == "guitar-dadgad"));
    assert!(q_note["value"]["presets"].as_array().unwrap().iter().any(|p| p["id"] == "guitar-12-dadgad"));

    // 2. Chord instrument guard: non-6-str / paired / violin presets do NOT change chord_instrument.
    let (rc, _) = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": "ukulele-standard" }));
    assert_eq!(rc, 0);
    assert_eq!(call_snapshot(h)["chord_instrument"], "ukulele_high_g");
    for pid in ["guitar-7-standard", "guitar-8-standard", "guitar-12-standard", "violin-standard", "banjo-5-open-g"] {
        let (rc, res) = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": pid }));
        assert_eq!(rc, 0, "select_preset failed for {pid}");
        assert_eq!(res["value"]["instrument_changed"], false, "{pid} must not touch chord_instrument");
        assert_eq!(call_snapshot(h)["chord_instrument"], "ukulele_high_g");
    }
    let (rc, res) = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": "guitar-standard" }));
    assert_eq!(rc, 0);
    assert_eq!(res["value"]["instrument_changed"], true);
    assert_eq!(call_snapshot(h)["chord_instrument"], "guitar_standard");
    let _ = call_effects(h);

    // 3. Create custom tuning from midis[] and select immediately.
    let (rc, created) = call_dispatch(h, json!({
        "cmd": "save_custom_tuning",
        "name": "My Open Fifths",
        "instrument": "guitar",
        "midis": [36, 43, 50, 57, 64, 71],
        "select": true,
        "now_unix_s": 1_700_000_000
    }));
    assert_eq!(rc, 0);
    let cid = created["value"]["tuning"]["id"].as_str().unwrap().to_string();
    assert!(cid.starts_with("custom-"));
    assert_eq!(created["value"]["selected"], true);
    assert_eq!(call_snapshot(h)["selected_preset_id"], cid);
    assert_eq!(call_snapshot(h)["custom_tunings"].as_array().unwrap().len(), 1);

    // Built-in ID collision must fail closed.
    let (rc, col) = call_dispatch(h, json!({
        "cmd": "save_custom_tuning",
        "id": "guitar-standard",
        "name": "Illegal Override",
        "instrument": "guitar",
        "midis": [40, 45, 50, 55, 59, 64]
    }));
    assert_eq!(rc, 4);
    assert_eq!(col["ok"], false);

    // Observe frame works while custom tuning is active.
    let (rc, _) = call_dispatch(h, json!({
        "cmd": "observe_frame",
        "now_s": 1.0,
        "frame": {
            "frame_index": 1, "frequency_hz": 65.41, "target_frequency_hz": 65.41,
            "cents": 0.0, "confidence": 0.98, "rms": 0.15, "db": -16.0,
            "detected_midi": 36, "matched_string_index": 0, "signal_state": 5,
            "direction": 3, "in_tune": true, "chime_triggered": false,
            "mic_blank_active": false, "decay_frozen": false,
            "metro_beat_index": 0, "metro_sub_index": 0, "metro_bar_count": 0,
            "metro_bpm_milli": 100000, "metro_event_flags": 0, "metro_phase_q16": 0
        }
    }));
    assert_eq!(rc, 0);
    assert!(call_snapshot(h)["tuned_strings"].as_array().unwrap().iter().any(|s| s == "s1-C2"));

    // Duplicate built-in 12-string preset to custom.
    let (rc, dup) = call_dispatch(h, json!({
        "cmd": "duplicate_preset_to_custom",
        "preset_id": "guitar-12-standard",
        "name": "Stage 12-Str",
        "select": false
    }));
    assert_eq!(rc, 0);
    let dup_id = dup["value"]["tuning"]["id"].as_str().unwrap().to_string();
    assert_eq!(dup["value"]["tuning"]["string_count"], 12);
    assert_eq!(dup["value"]["tuning"]["paired_courses"], true);

    // Export and reload into a fresh kernel handle -> exact round-trip preservation.
    let (rc, exp) = call_dispatch(h, json!({ "cmd": "export_persisted_json" }));
    assert_eq!(rc, 0);
    let exported_json = exp["value"]["json"].as_str().unwrap().to_string();
    let exported_val: serde_json::Value = serde_json::from_str(&exported_json).unwrap();
    assert_eq!(exported_val["schema_version"], 1);
    assert_eq!(exported_val["custom_tunings"].as_array().unwrap().len(), 2);

    let mut h2: *mut SpinaKernelHandle = ptr::null_mut();
    let mut ob2 = SpinaBuf::EMPTY;
    let cfg2 = serde_json::to_vec(&json!({ "persisted_json": exported_json })).unwrap();
    assert_eq!(spina_kernel_open(cfg2.as_ptr(), cfg2.len(), &mut h2, &mut ob2), 0);
    spina_buf_free(ob2);
    let s2 = call_snapshot(h2);
    assert_eq!(s2["selected_preset_id"], cid);
    assert_eq!(s2["custom_tunings"].as_array().unwrap().len(), 2);
    assert!(s2["custom_tunings"].as_array().unwrap().iter().any(|c| c["id"] == dup_id));
    spina_kernel_close(h2);

    // Delete active custom tuning -> falls back cleanly to guitar-standard.
    let (rc, del) = call_dispatch(h, json!({ "cmd": "delete_custom_tuning", "id": cid }));
    assert_eq!(rc, 0);
    assert_eq!(del["value"]["was_active"], true);
    assert_eq!(del["value"]["preset_id"], "guitar-standard");
    assert_eq!(call_snapshot(h)["selected_preset_id"], "guitar-standard");
    assert_eq!(call_snapshot(h)["custom_tunings"].as_array().unwrap().len(), 1);

    // Enforce max-64 custom tuning cap.
    for i in 1..64 {
        let (rc, _) = call_dispatch(h, json!({
            "cmd": "save_custom_tuning",
            "name": format!("Cap Test {i}"),
            "instrument": "guitar",
            "midis": [40, 45, 50, 55, 59, 64]
        }));
        assert_eq!(rc, 0, "expected custom #{i} to succeed");
    }
    let (rc, over) = call_dispatch(h, json!({
        "cmd": "save_custom_tuning",
        "name": "Cap Overflow",
        "instrument": "guitar",
        "midis": [40, 45, 50, 55, 59, 64]
    }));
    assert_eq!(rc, 4);
    assert!(over["error"].as_str().unwrap().contains("64"));

    spina_kernel_close(h);
}

#[test]
fn malformed_custom_tuning_quarantined_and_v1_0_state_loads_cleanly() {
    // 1. v1.0.0 state without custom_tunings opens cleanly.
    let v10 = json!({
        "schema_version": 1,
        "language": "en",
        "theme": "emerald",
        "headstock_style": "acoustic",
        "string_material": "steel",
        "preset_id": "guitar-drop-d",
        "tuner": {
            "a4_hz": 440.0, "temperament": "equal", "accidental_pref": "auto",
            "tolerance_cents": 4.0, "noise_gate_rms": 0.0040, "sound_enabled": true,
            "chime_blank_ms": 900, "haptics_enabled": true, "auto_mode": true
        },
        "metronome": {
            "bpm": 100.0, "time_sig_num": 4, "time_sig_den": 4, "compound_6_8": false,
            "bpm_reference": "quarter", "subdivision": 1, "swing_bps": 5000, "voice": "wood",
            "accents": [2, 1, 1, 1], "trainer_enabled": false, "trainer_target_bpm": 140.0,
            "trainer_step_bpm": 2.0, "trainer_bars_per_step": 4
        }
    });
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut ob = SpinaBuf::EMPTY;
    let cfg = serde_json::to_vec(&json!({ "persisted_json": v10.to_string() })).unwrap();
    assert_eq!(spina_kernel_open(cfg.as_ptr(), cfg.len(), &mut h, &mut ob), 0);
    spina_buf_free(ob);
    assert_eq!(call_snapshot(h)["selected_preset_id"], "guitar-drop-d");
    assert_eq!(call_snapshot(h)["custom_tunings"].as_array().unwrap().len(), 0);
    spina_kernel_close(h);

    // 2. Mixed valid + malformed entries in custom_tunings[]: bad entries quarantined, valid kept.
    let mut mixed = v10.clone();
    mixed["custom_tunings"] = json!([
        { "id": "custom-bad-empty", "name": "Bad Empty", "instrument": "guitar", "strings": [] },
        { "id": "custom-bad-midi", "name": "Bad Midi", "instrument": "guitar", "strings": [
            { "id": "s1", "label": "E", "octave": 4, "midi": 200, "side": "left", "position": 0, "gauge": 1, "string_number": 1 }
        ]},
        { "id": "custom-good", "name": "Good Tuning", "instrument": "violin", "strings": [
            { "id": "G3", "label": "G", "octave": 3, "midi": 55, "side": "left", "position": 0, "gauge": 4, "string_number": 4 },
            { "id": "D4", "label": "D", "octave": 4, "midi": 62, "side": "left", "position": 1, "gauge": 3, "string_number": 3 },
            { "id": "A4", "label": "A", "octave": 4, "midi": 69, "side": "right", "position": 1, "gauge": 2, "string_number": 2 },
            { "id": "E5", "label": "E", "octave": 5, "midi": 76, "side": "right", "position": 0, "gauge": 1, "string_number": 1 }
        ]}
    ]);
    mixed["preset_id"] = json!("custom-good");
    let cfg_m = serde_json::to_vec(&json!({ "persisted_json": mixed.to_string() })).unwrap();
    assert_eq!(spina_kernel_open(cfg_m.as_ptr(), cfg_m.len(), &mut h, &mut ob), 0);
    spina_buf_free(ob);
    let snap = call_snapshot(h);
    assert!(snap.get("persisted_load_error").is_none());
    assert_eq!(snap["custom_tunings"].as_array().unwrap().len(), 1);
    assert_eq!(snap["custom_tunings"][0]["id"], "custom-good");
    assert_eq!(snap["selected_preset_id"], "custom-good");
    spina_kernel_close(h);
}

#[test]
fn twelve_string_unison_advance_and_full_12_voice_all_tuned_chime() {
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut ob = SpinaBuf::EMPTY;
    let cfg = serde_json::to_vec(&json!({})).unwrap();
    assert_eq!(spina_kernel_open(cfg.as_ptr(), cfg.len(), &mut h, &mut ob), 0);
    spina_buf_free(ob);

    let (rc, _) = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": "guitar-12-standard" }));
    assert_eq!(rc, 0);
    let _ = call_effects(h);

    let send_frame = |h: *mut SpinaKernelHandle, idx: i32, sig: u8, hz: f32, midi: i32, in_tune: bool| {
        let _ = call_dispatch(h, json!({
            "cmd": "observe_frame",
            "now_s": 2.0,
            "frame": {
                "frame_index": 10, "frequency_hz": hz, "target_frequency_hz": hz,
                "cents": 0.0, "confidence": 0.98, "rms": if sig == 5 { 0.15 } else { 0.001 },
                "db": if sig == 5 { -16.0 } else { -60.0 }, "detected_midi": midi,
                "matched_string_index": idx, "signal_state": sig,
                "direction": if in_tune { 3 } else { 0 }, "in_tune": in_tune,
                "chime_triggered": false, "mic_blank_active": false, "decay_frozen": false,
                "metro_beat_index": 0, "metro_sub_index": 0, "metro_bar_count": 0,
                "metro_bpm_milli": 100000, "metro_event_flags": 0, "metro_phase_q16": 0
            }
        }));
    };

    // Tune first 8 octave strings (0..8) + first B3 (idx=8) + first E4 (idx=10).
    let freqs: &[(i32, f32, i32)] = &[
        (0, 164.81, 52), (1, 82.41, 40), (2, 220.0, 57), (3, 110.0, 45),
        (4, 293.66, 62), (5, 146.83, 50), (6, 392.0, 67), (7, 196.0, 55),
    ];
    for &(idx, hz, midi) in freqs {
        send_frame(h, idx, 5, hz, midi, true);
        send_frame(h, -1, 1, 0.0, 0, false);
    }

    // Pluck B3 twice with raw matched_string_index=8 each time:
    // first marks B3-c2a, second fresh onset auto-advances to B3-c2b!
    send_frame(h, 8, 5, 246.94, 59, true);
    assert!(call_snapshot(h)["tuned_strings"].as_array().unwrap().iter().any(|s| s == "B3-c2a"));
    assert!(!call_snapshot(h)["tuned_strings"].as_array().unwrap().iter().any(|s| s == "B3-c2b"));
    send_frame(h, -1, 1, 0.0, 0, false);
    send_frame(h, 8, 5, 246.94, 59, true);
    let snap = call_snapshot(h);
    assert_eq!(snap["frame"]["matched_string_index"], 9);
    assert_eq!(snap["selected_string_index"], 9);
    assert!(snap["tuned_strings"].as_array().unwrap().iter().any(|s| s == "B3-c2b"));
    send_frame(h, -1, 1, 0.0, 0, false);

    // Same for E4 unison pair (idx=10 -> auto-advance to idx=11).
    send_frame(h, 10, 5, 329.63, 64, true);
    send_frame(h, -1, 1, 0.0, 0, false);
    send_frame(h, 10, 5, 329.63, 64, true);
    let snap = call_snapshot(h);
    assert_eq!(snap["is_all_tuned"], true);
    let effs = call_effects(h);
    let chime = effs["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "play_all_tuned_chime")
        .expect("expected play_all_tuned_chime for 12-string guitar");
    // 12-string standard has 10 unique pitches ascending [40,45,50,52,55,57,59,62,64,67] — NOT truncated to 6!
    assert_eq!(
        chime["midis"],
        json!([40, 45, 50, 52, 55, 57, 59, 62, 64, 67])
    );

    // Also verify 8-string guitar emits all 8 ascending pitches.
    let _ = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": "guitar-8-standard" }));
    let _ = call_effects(h);
    let g8_midis = [30, 35, 40, 45, 50, 55, 59, 64];
    for (i, &m) in g8_midis.iter().enumerate() {
        let hz = 440.0 * 2.0_f32.powf((m - 69) as f32 / 12.0);
        send_frame(h, i as i32, 5, hz, m, true);
        send_frame(h, -1, 1, 0.0, 0, false);
    }
    let effs8 = call_effects(h);
    let chime8 = effs8["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["kind"] == "play_all_tuned_chime")
        .expect("expected play_all_tuned_chime for 8-string guitar");
    assert_eq!(chime8["midis"], json!([30, 35, 40, 45, 50, 55, 59, 64]));

    spina_kernel_close(h);
}

#[test]
fn auto_detected_capo_shifts_locked_midi_and_menu_bar_summary() {
    let mut h: *mut SpinaKernelHandle = ptr::null_mut();
    let mut open_buf = SpinaBuf::EMPTY;
    assert_eq!(spina_kernel_open(b"{}".as_ptr(), 2, &mut h, &mut open_buf), 0);
    spina_buf_free(open_buf);

    let _ = call_dispatch(h, json!({ "cmd": "select_preset", "preset_id": "guitar-standard" }));
    let _ = call_dispatch(h, json!({ "cmd": "set_mic_active", "active": true }));
    let (rc, _) = call_dispatch(h, json!({ "cmd": "set_capo_detect_mode", "enabled": true }));
    assert_eq!(rc, 0);
    let (rc, _) = call_dispatch(h, json!({ "cmd": "sync_snapshot_fields", "mic_active": true }));
    assert_eq!(rc, 0);
    let (rc, _) = call_dispatch(
        h,
        json!({
            "cmd": "apply_polled_capo_estimate",
            "estimate": {
                "state": 2,
                "estimated_capo": 2,
                "runner_up_capo": 0,
                "matched_count": 6,
                "unmatched_count": 0,
                "observation_count": 6,
                "active_mode": true,
                "huber_mean_cc": 0,
                "margin": 2,
                "matched_string_mask": 63,
                "distinguishing_string_mask": 0
            }
        }),
    );
    assert_eq!(rc, 0);

    // Lock B3 (index 4, open MIDI 59) under auto-detected capo +2 -> sounding MIDI 61 (C#4).
    let cs4_hz = 440.0 * 2.0_f32.powf((61 - 69) as f32 / 12.0);
    let (rc, _) = call_dispatch(
        h,
        json!({
            "cmd": "observe_frame",
            "now_s": 1.0,
            "frame": {
                "frame_index": 1,
                "frequency_hz": cs4_hz,
                "target_frequency_hz": cs4_hz,
                "cents": 0.0,
                "confidence": 0.95,
                "rms": 0.1,
                "db": -20.0,
                "detected_midi": 61,
                "matched_string_index": 4,
                "signal_state": 5,
                "direction": 3,
                "in_tune": true,
                "chime_triggered": false,
                "mic_blank_active": false,
                "decay_frozen": false,
                "metro_beat_index": 0,
                "metro_sub_index": 0,
                "metro_bar_count": 0,
                "metro_bpm_milli": 100000,
                "metro_event_flags": 0,
                "metro_phase_q16": 0
            }
        }),
    );
    assert_eq!(rc, 0);
    let snap = call_snapshot(h);
    assert_eq!(snap["tuner_capo_fret"], 0);
    assert_eq!(snap["last_locked_midi"], 61);
    let (rc, menu) = call_dispatch(h, json!({ "cmd": "menu_bar_pitch_summary" }));
    assert_eq!(rc, 0);
    assert!(
        menu["value"]["note_label"].as_str().unwrap_or("").starts_with("C#")
            || menu["value"]["note_label"].as_str().unwrap_or("").starts_with("Db"),
        "expected C#4/Db4 menu bar note, got {:?}",
        menu["value"]["note_label"]
    );

    // During speaker blanking, last_locked_midi stays 61 (never overwritten with open 59).
    let (rc, _) = call_dispatch(
        h,
        json!({
            "cmd": "observe_frame",
            "now_s": 1.1,
            "frame": {
                "frame_index": 2,
                "frequency_hz": 0.0,
                "target_frequency_hz": 0.0,
                "cents": 0.0,
                "confidence": 0.0,
                "rms": 0.0,
                "db": -80.0,
                "detected_midi": 0,
                "matched_string_index": -1,
                "signal_state": 2,
                "direction": 0,
                "in_tune": false,
                "chime_triggered": false,
                "mic_blank_active": true,
                "decay_frozen": false,
                "metro_beat_index": 0,
                "metro_sub_index": 0,
                "metro_bar_count": 0,
                "metro_bpm_milli": 100000,
                "metro_event_flags": 0,
                "metro_phase_q16": 0
            }
        }),
    );
    assert_eq!(rc, 0);
    assert_eq!(call_snapshot(h)["last_locked_midi"], 61);

    spina_kernel_close(h);
}
