//! End-to-end tests for unified Chorda v0.2.1 modes across `TonusPipeline`.

use std::f64::consts::TAU;
use tonus_dsp::biquad::Butterworth4;
use tonus_dsp::pipeline::{
    RuntimeConfig, TonusPipeline, CAPO_STATE_DETECTED, CAPO_STATE_IDLE, MAX_STRINGS,
    SIGNAL_MUTED, SIGNAL_PITCH, SIGNAL_WRONG_STRING,
};

fn render_harmonic_tone(sr: u32, f0: f64, dur_s: f64, amp: f64, h_count: usize) -> Vec<f32> {
    let n = (sr as f64 * dur_s).round() as usize;
    let mut out = vec![0.0_f32; n];
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f64 / sr as f64;
        let atk = (t / 0.005).min(1.0);
        let mut v = 0.0;
        for h in 1..=h_count {
            let weight = if h == 2 { 1.0 } else { 1.0 / (h as f64 * 0.85) };
            v += weight * (TAU * f0 * h as f64 * t).sin();
        }
        *s = (amp * atk * v / 2.2).clamp(-1.0, 1.0) as f32;
    }
    out
}

#[test]
fn all_string_counts_1_through_12_lock_cleanly() {
    let sr = 48_000u32;
    for count in 1..=12usize {
        let mut midis = [0i32; MAX_STRINGS];
        for (i, slot) in midis[..count].iter_mut().enumerate() {
            *slot = 40 + (i as i32) * 2;
        }
        let target_midi = midis[count / 2];
        let target_hz = 440.0 * 2.0_f64.powf((target_midi as f64 - 69.0) / 12.0);
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 0,
            num_strings: count as u8,
            string_midis: midis,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let wav = render_harmonic_tone(sr, target_hz, 0.9, 0.35, 5);
        let mut locked = false;
        for chunk in wav.chunks_exact(512) {
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH {
                let err_c = (1200.0 * (f.frequency_hz as f64 / target_hz).log2()).abs();
                assert!(err_c < 3.0, "N={count}: err={err_c:.2}c");
                assert_eq!(f.matched_string_index, (count / 2) as i32, "N={count}");
                locked = true;
            }
        }
        assert!(locked, "N={count} failed to lock MIDI {target_midi}");
    }
}

#[test]
fn chromatic_covers_23_5_through_1600_hz_and_a4_calibration() {
    let sr = 48_000u32;
    for &(hz, label) in &[
        (23.5, "23.5Hz sub-bass"),
        (27.5, "A0"),
        (82.4069, "E2"),
        (440.0, "A4"),
        (1046.5023, "C6 quiet chime freq"),
        (1600.0, "1600Hz upper edge"),
    ] {
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 3,
            num_strings: 0,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let h_count = if hz < 60.0 { 10 } else if hz > 900.0 { 2 } else { 5 };
        let wav = render_harmonic_tone(sr, hz, 1.1, 0.35, h_count);
        let mut best_err = f64::INFINITY;
        let mut locked = false;
        for chunk in wav.chunks_exact(512) {
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && f.frequency_hz > 0.0 {
                assert_eq!(f.matched_string_index, -1, "{label}: chromatic must emit idx=-1");
                let err_c = (1200.0 * (f.frequency_hz as f64 / hz).log2()).abs();
                best_err = best_err.min(err_c);
                locked = true;
            }
        }
        assert!(locked, "{label}: chromatic failed to lock {hz} Hz");
        assert!(best_err < 3.0, "{label}: best error {best_err:.2}c");
    }

    // A4 calibration sweep across 415..=466 Hz.
    for &a4_mhz in &[415_000u32, 432_000, 440_000, 442_000, 466_000] {
        let a4 = a4_mhz as f64 / 1000.0;
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 3,
            num_strings: 0,
            a4_milli_hz: a4_mhz,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let wav = render_harmonic_tone(sr, a4, 0.8, 0.32, 4);
        let mut in_tune_seen = false;
        for chunk in wav.chunks_exact(512) {
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && f.detected_midi == 69 && f.cents.abs() < 3.0 {
                in_tune_seen = true;
            }
        }
        assert!(in_tune_seen, "A4={a4} Hz did not read MIDI 69 near 0c");
    }
}

#[test]
fn chromatic_non_equal_temperament_recomputes_target_and_cents() {
    let sr = 48_000u32;
    let e4_et = 440.0 * 2.0_f64.powf((64.0 - 69.0) / 12.0);
    let e4_just = tonus_theory::pitch::midi_to_freq_hz(
        64,
        440_000,
        tonus_theory::pitch::Temperament::from_u8(1),
    );
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(RuntimeConfig {
        instrument: 3,
        num_strings: 0,
        temperament: 1, // non-ET
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    let wav = render_harmonic_tone(sr, e4_et, 0.8, 0.3, 4);
    let mut saw = false;
    for chunk in wav.chunks_exact(512) {
        let f = pipe.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && f.detected_midi == 64 {
            assert!((f.target_frequency_hz as f64 - e4_just).abs() < 0.2);
            let want_cents = 1200.0 * (f.frequency_hz as f64 / e4_just).log2();
            assert!((f.cents as f64 - want_cents).abs() < 0.2);
            saw = true;
        }
    }
    assert!(saw, "expected non-ET chromatic lock on E4");
}

#[test]
fn bass_b0_and_a0_lock_under_150hz_hpf_via_decimated_band() {
    let sr = 48_000u32;
    for &(label, midis, f0) in &[
        ("Bass B0 HPF150", &[23, 28, 33, 38, 43][..], 30.8677),
        ("Bass A0 HPF150", &[21, 28, 33, 38, 43][..], 27.5),
    ] {
        let mut raw = render_harmonic_tone(sr, f0, 1.4, 0.45, 10);
        let mut hpf = Butterworth4::highpass(sr as f64, 150.0);
        for s in &mut raw {
            *s = hpf.process_sample(*s);
        }
        let mut arr = [0i32; MAX_STRINGS];
        arr[..midis.len()].copy_from_slice(midis);
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 1,
            num_strings: midis.len() as u8,
            string_midis: arr,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let mut locked = false;
        let mut best_err = f64::INFINITY;
        for chunk in raw.chunks_exact(512) {
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH {
                let err_c = (1200.0 * (f.frequency_hz as f64 / f0).log2()).abs();
                best_err = best_err.min(err_c);
                locked = true;
            }
        }
        assert!(locked, "{label} failed to lock");
        assert!(best_err < 2.0, "{label} err={best_err:.2}c");
    }
}

#[test]
fn manual_vs_auto_capo_speaker_bleed_and_wrong_string_latch() {
    let sr = 48_000u32;

    // Manual fixed mode stays IDLE and tracks shifted targets passed directly.
    let mut manual = TonusPipeline::new(sr).unwrap();
    let mut shifted_cfg = RuntimeConfig {
        sound_enabled: false,
        ..RuntimeConfig::default()
    };
    for m in &mut shifted_cfg.string_midis[..6] {
        *m += 3;
    }
    manual.set_config(shifted_cfg);
    assert_eq!(manual.capo_estimate().state, CAPO_STATE_IDLE);
    let g3_capo3 = 440.0 * 2.0_f64.powf((58.0 - 69.0) / 12.0);
    let wav = render_harmonic_tone(sr, g3_capo3, 0.8, 0.3, 4);
    let mut locked = false;
    for chunk in wav.chunks_exact(512) {
        let f = manual.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && f.matched_string_index == 3 {
            locked = true;
        }
    }
    assert!(locked, "manual shifted target must lock immediately");

    // Auto capo detects +2 when enabled on unshifted targets.
    let mut auto = TonusPipeline::new(sr).unwrap();
    auto.set_config(RuntimeConfig {
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    auto.set_capo_detect_mode(true);
    for m in [40, 45, 50, 55, 59, 64] {
        let hz = 440.0 * 2.0_f64.powf(((m + 2) as f64 - 69.0) / 12.0);
        let note = render_harmonic_tone(sr, hz, 0.45, 0.25, 4);
        for chunk in note.chunks_exact(512) {
            let _ = auto.process_block(chunk, None);
        }
        let sil = [0.0f32; 512];
        for _ in 0..16 {
            let _ = auto.process_block(&sil, None);
        }
    }
    assert_eq!(auto.capo_estimate().state, CAPO_STATE_DETECTED);
    assert_eq!(auto.capo_estimate().estimated_capo, 2);

    // Wrong-string latch emits SIGNAL_WRONG_STRING with direction=0, cents=0.0.
    let mut ws = TonusPipeline::new(sr).unwrap();
    ws.set_config(RuntimeConfig {
        manual_string_index: 2, // D3
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    let a2_wav = render_harmonic_tone(sr, 110.0, 1.0, 0.3, 4);
    let mut wrong_count = 0usize;
    for chunk in a2_wav.chunks_exact(512) {
        let f = ws.process_block(chunk, None);
        assert_ne!(f.signal_state, SIGNAL_PITCH);
        if f.signal_state == SIGNAL_WRONG_STRING {
            assert_eq!(f.direction, 0);
            assert_eq!(f.cents, 0.0);
            assert_eq!(f.matched_string_index, 2);
            wrong_count += 1;
        }
    }
    assert!(wrong_count >= 10, "expected continuous wrong-string latch, got {wrong_count}");

    // Speaker reference bleed stays muted / un-locked.
    let mut bleed = TonusPipeline::new(sr).unwrap();
    bleed.set_config(RuntimeConfig {
        route_is_speaker: true,
        sound_enabled: true,
        ..RuntimeConfig::default()
    });
    bleed.trigger_pluck_midi(55, 0, 0.9);
    let mut synth = [0.0f32; 256];
    let mut delay = vec![0.0f32; 512];
    let mut wi = 0usize;
    let mut ri = 128usize;
    let mut mic = [0.0f32; 256];
    let mut saw_muted = false;
    for _ in 0..250 {
        for s in &mut mic {
            *s = delay[ri] * 0.25;
            ri = (ri + 1) % delay.len();
        }
        let f = bleed.process_block(&mic, Some(&mut synth));
        for &y in &synth {
            delay[wi] = y;
            wi = (wi + 1) % delay.len();
        }
        assert_ne!(f.signal_state, SIGNAL_PITCH, "speaker bleed must not lock");
        if f.signal_state == SIGNAL_MUTED {
            saw_muted = true;
        }
    }
    assert!(saw_muted, "expected speaker reference bleed to return SIGNAL_MUTED");
}
