//! Integration tests for Chorda-backed Auto Capo detection through `TonusPipeline`.
//!
//! Note on behavior change from legacy `capo_detect.rs`:
//! Auto Capo detection is now **opt-in** (`set_capo_detect_mode(true)`), NOT passive.
//! When `capo_detect_mode == false`, `AutoTuner::new_fixed` runs against unshifted targets
//! and `capo_estimate().state` stays `CAPO_STATE_IDLE (0)`.

use std::path::PathBuf;
use std::sync::Arc;
use tonus_dsp::pipeline::{
    RuntimeConfig, TonusPipeline, CAPO_STATE_AMBIGUOUS, CAPO_STATE_DETECTED, CAPO_STATE_IDLE,
    CAPO_STATE_NEED_MORE, CAPO_STATE_NO_CAPO, SIGNAL_PITCH,
};
use tonus_dsp::synth_bank::SampleBank;

const STANDARD: &[i32] = &[40, 45, 50, 55, 59, 64];

fn render_shifted_tnbank_note(
    bank: &SampleBank,
    src_midi: i32,
    shift_semitones: i32,
    sr: u32,
    dur_s: f64,
) -> Vec<f32> {
    let target_midi = src_midi + shift_semitones;
    let target_hz = 440.0 * 2.0_f64.powf((target_midi - 69) as f64 / 12.0);
    let (_zi, zone) = bank
        .select_zone(src_midi as f64, 0.8, 12.0)
        .unwrap_or_else(|| panic!("no steel zone for MIDI {src_midi}"));
    let zone_hz = zone.detected_root_hz as f64;
    let exact_step = (target_hz / zone_hz) * (bank.sample_rate_hz as f64 / sr as f64);

    let n = (dur_s * sr as f64) as usize;
    let mut out = vec![0.0f32; n];
    let mut phase = zone.onset_start_frame as f64;
    let max_idx = zone.sample_len.saturating_sub(2) as f64;
    for s in out.iter_mut() {
        if phase >= max_idx {
            break;
        }
        *s = (bank.sample_cubic_hermite(zone, phase) * 0.55).clamp(-1.0, 1.0);
        phase += exact_step;
    }
    out
}

fn feed_audio(pipe: &mut TonusPipeline, samples: &[f32], block: usize) {
    for chunk in samples.chunks_exact(block) {
        let _ = pipe.process_block(chunk, None);
    }
}

fn feed_silence(pipe: &mut TonusPipeline, sr: u32, ms: usize, block: usize) {
    let n = (sr as usize * ms) / 1000;
    let silence = vec![0.0f32; n];
    feed_audio(pipe, &silence, block);
}

fn feed_synth_note(pipe: &mut TonusPipeline, sr: u32, midi: i32, dur_ms: usize) {
    let hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
    let n = (sr as usize * dur_ms) / 1000;
    let mut buf = vec![0.0f32; n];
    for (i, s) in buf.iter_mut().enumerate() {
        let t = i as f64 / sr as f64;
        let phase = std::f64::consts::TAU * hz * t;
        *s = (0.18 * phase.sin() + 0.12 * (2.0 * phase).sin() + 0.06 * (3.0 * phase).sin()) as f32;
    }
    feed_audio(pipe, &buf, 960);
    feed_silence(pipe, sr, 180, 960);
}

#[test]
fn real_cc0_steel_guitar_pipeline_detects_capo_1_through_12() {
    let bank_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/steel_guitar.tnbank");
    let bytes = std::fs::read(&bank_path)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", bank_path.display()));
    let bank =
        Arc::new(SampleBank::decode_tnbank(&bytes, Some(0)).expect("decode steel_guitar.tnbank"));
    let sr = 48_000u32;

    for k in 1..=12u8 {
        let mut pipe = TonusPipeline::new(sr).unwrap();
        let cfg = RuntimeConfig {
            sound_enabled: false,
            instrument: 0,
            ..RuntimeConfig::default()
        };
        pipe.set_config(cfg);
        pipe.set_capo_detect_mode(true);

        for &open_midi in STANDARD {
            let note = render_shifted_tnbank_note(&bank, open_midi, k as i32, sr, 0.75);
            feed_audio(&mut pipe, &note, 960);
            feed_silence(&mut pipe, sr, 180, 960);
        }
        let est = pipe.capo_estimate();
        println!(
            "  Real steel .tnbank k={k:2} -> state={} est={} runner={} m={} u={} obs={} margin={}",
            est.state,
            est.estimated_capo,
            est.runner_up_capo,
            est.matched_count,
            est.unmatched_count,
            est.observation_count,
            est.margin
        );
        assert_eq!(est.state, CAPO_STATE_DETECTED, "real audio k={k}: got {est:?}");
        assert_eq!(est.estimated_capo, k, "real audio k={k}: wrong capo {est:?}");
        assert_eq!(est.active_mode, 1);
        assert_eq!(est.huber_mean_cc, 0);
    }
}

#[test]
fn real_cc0_pipeline_k0_negative_control_and_opt_in_default_idle() {
    let bank_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio/steel_guitar.tnbank");
    let bytes = std::fs::read(&bank_path).expect("read steel_guitar.tnbank");
    let bank =
        Arc::new(SampleBank::decode_tnbank(&bytes, Some(0)).expect("decode steel_guitar.tnbank"));
    let sr = 48_000u32;
    let cfg = RuntimeConfig {
        sound_enabled: false,
        instrument: 0,
        ..RuntimeConfig::default()
    };

    // Opt-in contract: default fixed mode stays IDLE even after hearing capo 5 audio.
    let mut fixed = TonusPipeline::new(sr).unwrap();
    fixed.set_config(cfg);
    for &open_midi in STANDARD {
        let note = render_shifted_tnbank_note(&bank, open_midi, 5, sr, 0.75);
        feed_audio(&mut fixed, &note, 960);
        feed_silence(&mut fixed, sr, 160, 960);
    }
    assert_eq!(fixed.capo_estimate().state, CAPO_STATE_IDLE);
    assert_eq!(fixed.capo_estimate().active_mode, 0);
    assert_eq!(fixed.chorda_capo(), -2);

    // Explicit auto-capo k=0 reports NO_CAPO (4).
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(cfg);
    pipe.set_capo_detect_mode(true);
    assert_eq!(pipe.capo_estimate().state, CAPO_STATE_NEED_MORE);
    for &open_midi in STANDARD {
        let note = render_shifted_tnbank_note(&bank, open_midi, 0, sr, 0.75);
        feed_audio(&mut pipe, &note, 960);
        feed_silence(&mut pipe, sr, 160, 960);
    }
    let k0_est = pipe.capo_estimate();
    assert_eq!(k0_est.state, CAPO_STATE_NO_CAPO, "k=0 negative control failed: {k0_est:?}");
    assert_eq!(k0_est.estimated_capo, 0);

    // Tolerance update preserves survey observations.
    let mut cfg2 = cfg;
    cfg2.tolerance_centi_cents = 600;
    pipe.set_config(cfg2);
    assert_eq!(pipe.capo_estimate().observation_count, k0_est.observation_count);

    // reset_capo_detector clears Survey while preserving active_mode == 1.
    pipe.reset_capo_detector();
    let reset_est = pipe.capo_estimate();
    assert_eq!(reset_est.state, CAPO_STATE_NEED_MORE);
    assert_eq!(reset_est.active_mode, 1);
    assert_eq!(reset_est.observation_count, 0);

    // Disabling returns IDLE and clears active_mode.
    pipe.set_capo_detect_mode(false);
    let off = pipe.capo_estimate();
    assert_eq!(off.state, CAPO_STATE_IDLE);
    assert_eq!(off.active_mode, 0);
}

#[test]
fn ambiguous_shared_notes_and_chromatic_idle_and_live_guidance_gating() {
    let sr = 48_000u32;
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(RuntimeConfig {
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    pipe.set_capo_detect_mode(true);

    // {47, 52, 57} are shared between Capo +2 and Capo +7 -> never confirmed as DETECTED.
    // Live pitch guidance remains gated (no SIGNAL_PITCH) while auto_capo awaits confirmation.
    let mut saw_pitch = false;
    for &midi in &[47, 52, 57] {
        let hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
        let n = (sr as usize * 500) / 1000;
        let mut buf = vec![0.0f32; n];
        for (i, s) in buf.iter_mut().enumerate() {
            let phase = std::f64::consts::TAU * hz * i as f64 / sr as f64;
            *s = (0.18 * phase.sin() + 0.12 * (2.0 * phase).sin()) as f32;
        }
        for chunk in buf.chunks_exact(960) {
            if pipe.process_block(chunk, None).signal_state == SIGNAL_PITCH {
                saw_pitch = true;
            }
        }
        feed_silence(&mut pipe, sr, 180, 960);
    }
    assert!(!saw_pitch, "must not emit live guidance before capo confirmation");
    let est = pipe.capo_estimate();
    assert!(
        matches!(est.state, CAPO_STATE_NEED_MORE | CAPO_STATE_AMBIGUOUS),
        "shared notes must not falsely confirm capo: {est:?}"
    );
    if est.state == CAPO_STATE_AMBIGUOUS {
        assert_ne!(est.distinguishing_string_mask, 0);
    }

    // Playing the remaining Capo +2 notes resolves to DETECTED(2).
    for &midi in &[42, 61, 66] {
        feed_synth_note(&mut pipe, sr, midi, 500);
    }
    let resolved = pipe.capo_estimate();
    assert_eq!(resolved.state, CAPO_STATE_DETECTED, "expected Capo 2 resolution: {resolved:?}");
    assert_eq!(resolved.estimated_capo, 2);

    // Chromatic mode always reports IDLE even if capo_detect_mode is true.
    pipe.set_config(RuntimeConfig {
        instrument: 3,
        num_strings: 0,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    assert_eq!(pipe.capo_estimate().state, CAPO_STATE_IDLE);
    assert_eq!(pipe.capo_estimate().active_mode, 0);
    assert_eq!(pipe.chorda_capo(), -2);
}
