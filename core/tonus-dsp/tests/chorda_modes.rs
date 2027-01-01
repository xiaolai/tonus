//! End-to-end tests for unified Chorda v0.2.2 modes across `TonusPipeline`.

use std::f64::consts::TAU;
use tonus_dsp::biquad::Butterworth4;
use tonus_dsp::pipeline::{
    RuntimeConfig, TonusPipeline, CAPO_STATE_DETECTED, CAPO_STATE_IDLE, MAX_STRINGS,
    SIGNAL_MUTED, SIGNAL_PITCH, SIGNAL_WRONG_STRING,
};

fn assert_steady_lock(
    mut errs: Vec<f64>,
    label: &str,
    min_frames: usize,
    max_median_c: f64,
    max_err_c: f64,
) {
    assert!(
        errs.len() >= min_frames,
        "{label}: expected >= {min_frames} steady frames (t >= 0.4s), got {}",
        errs.len()
    );
    let oct_errs = errs.iter().filter(|e| **e > 600.0).count();
    assert_eq!(oct_errs, 0, "{label}: unexpected octave errors ({oct_errs})");
    errs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = errs[errs.len() / 2];
    let max_e = *errs.last().unwrap();
    assert!(
        med < max_median_c,
        "{label}: median |err| {med:.3}c >= {max_median_c:.1}c (max={max_e:.3}c)"
    );
    assert!(
        max_e < max_err_c,
        "{label}: max |err| {max_e:.3}c >= {max_err_c:.1}c (med={med:.3}c)"
    );
}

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
        let mut errs = Vec::new();
        for (bi, chunk) in wav.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                assert_eq!(f.matched_string_index, (count / 2) as i32, "N={count}");
                errs.push((1200.0 * (f.frequency_hz as f64 / target_hz).log2()).abs());
            }
        }
        assert_steady_lock(errs, &format!("N={count} MIDI {target_midi}"), 10, 3.0, 10.0);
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
        let mut errs = Vec::new();
        for (bi, chunk) in wav.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && f.frequency_hz > 0.0 && t_s >= 0.4 {
                assert_eq!(f.matched_string_index, -1, "{label}: chromatic must emit idx=-1");
                errs.push((1200.0 * (f.frequency_hz as f64 / hz).log2()).abs());
            }
        }
        assert_steady_lock(errs, label, 10, 3.0, 10.0);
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
        let wav = render_harmonic_tone(sr, a4, 0.9, 0.32, 4);
        let mut errs = Vec::new();
        for (bi, chunk) in wav.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                assert_eq!(f.detected_midi, 69, "A4={a4} Hz wrong detected_midi");
                errs.push(f.cents.abs() as f64);
            }
        }
        assert_steady_lock(errs, &format!("A4={a4} Hz"), 10, 3.0, 10.0);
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
        let mut errs = Vec::new();
        for (bi, chunk) in raw.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                errs.push((1200.0 * (f.frequency_hz as f64 / f0).log2()).abs());
            }
        }
        assert_steady_lock(errs, label, 10, 3.0, 10.0);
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
    let wav = render_harmonic_tone(sr, g3_capo3, 0.9, 0.3, 4);
    let mut errs = Vec::new();
    for (bi, chunk) in wav.chunks_exact(512).enumerate() {
        let t_s = ((bi + 1) * 512) as f64 / sr as f64;
        let f = manual.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
            assert_eq!(f.matched_string_index, 3);
            errs.push((1200.0 * (f.frequency_hz as f64 / g3_capo3).log2()).abs());
        }
    }
    assert_steady_lock(errs, "manual shifted capo 3", 10, 3.0, 10.0);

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

#[test]
fn mandolin_capo_12_above_1200hz_maps_onto_strings() {
    // mandolin-standard [55, 62, 69, 76] + capo 12 = [67, 74, 81, 88]; MIDI 88 = 1318.51 Hz.
    let e6_hz = 440.0 * 2.0_f64.powf((88.0 - 69.0) / 12.0);
    let a5_hz = 440.0 * 2.0_f64.powf((81.0 - 69.0) / 12.0);
    let mut midis = [0i32; MAX_STRINGS];
    midis[..4].copy_from_slice(&[67, 74, 81, 88]);

    for &sr in &[44_100u32, 48_000, 96_000] {
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 0,
            num_strings: 4,
            string_midis: midis,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let wav = render_harmonic_tone(sr, e6_hz, 1.0, 0.35, 2);
        let mut errs = Vec::new();
        for (bi, chunk) in wav.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                assert_eq!(f.matched_string_index, 3, "sr={sr}: expected E6 string index 3");
                assert_eq!(f.detected_midi, 88, "sr={sr}: expected MIDI 88");
                errs.push((1200.0 * (f.frequency_hz as f64 / e6_hz).log2()).abs());
            }
        }
        assert_steady_lock(errs, &format!("mandolin capo 12 E6 @{sr}"), 10, 3.0, 10.0);
    }

    // Manual selection on string 3 while plucking string 2 (A5) emits WrongString { target: 3 }.
    let mut ws = TonusPipeline::new(48_000).unwrap();
    ws.set_config(RuntimeConfig {
        instrument: 0,
        num_strings: 4,
        string_midis: midis,
        manual_string_index: 3,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    let a5_wav = render_harmonic_tone(48_000, a5_hz, 0.9, 0.35, 3);
    let mut wrong_frames = 0usize;
    for chunk in a5_wav.chunks_exact(512) {
        let f = ws.process_block(chunk, None);
        assert_ne!(f.signal_state, SIGNAL_PITCH);
        if f.signal_state == SIGNAL_WRONG_STRING {
            assert_eq!(f.matched_string_index, 3);
            assert_eq!(f.direction, 0);
            assert_eq!(f.cents, 0.0);
            wrong_frames += 1;
        }
    }
    assert!(wrong_frames >= 10, "expected WrongString on high manual string mismatch, got {wrong_frames}");
}

#[test]
fn fewer_than_3_distinct_pitches_keep_auto_capo_idle_and_lock() {
    let sr = 48_000u32;
    let cases: &[(&str, &[i32], i32, i32)] = &[
        ("balalaika-prima", &[64, 64, 69], 69, 2),
        ("balalaika-secunda", &[57, 57, 62], 62, 2),
        ("balalaika-alto", &[52, 52, 57], 57, 2),
        ("custom-1-string", &[52], 52, 0),
        ("custom-2-string", &[59, 64], 64, 1),
    ];

    for &(label, notes, target_midi, want_idx) in cases {
        let mut midis = [0i32; MAX_STRINGS];
        midis[..notes.len()].copy_from_slice(notes);
        let mut pipe = TonusPipeline::new(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            instrument: 0,
            num_strings: notes.len() as u8,
            string_midis: midis,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        pipe.set_capo_detect_mode(true);
        assert_eq!(pipe.capo_estimate().state, CAPO_STATE_IDLE, "{label}: expected IDLE");
        assert_eq!(pipe.capo_estimate().active_mode, 0, "{label}: expected active_mode=0");
        assert_eq!(pipe.chorda_capo(), -2, "{label}: expected chorda_capo=-2");

        let target_hz = 440.0 * 2.0_f64.powf((target_midi as f64 - 69.0) / 12.0);
        let wav = render_harmonic_tone(sr, target_hz, 0.9, 0.35, 4);
        let mut errs = Vec::new();
        for (bi, chunk) in wav.chunks_exact(512).enumerate() {
            let t_s = ((bi + 1) * 512) as f64 / sr as f64;
            let f = pipe.process_block(chunk, None);
            if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                if label == "balalaika-prima" {
                    assert_eq!(f.matched_string_index, want_idx);
                }
                errs.push((1200.0 * (f.frequency_hz as f64 / target_hz).log2()).abs());
            }
        }
        assert_steady_lock(errs, label, 10, 3.0, 10.0);
        assert_eq!(pipe.capo_estimate().state, CAPO_STATE_IDLE, "{label}: stayed IDLE after lock");
    }

    // Also verify balalaika-prima locks E4 (duplicate pitch string) when auto-capo is requested.
    let mut midis = [0i32; MAX_STRINGS];
    midis[..3].copy_from_slice(&[64, 64, 69]);
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(RuntimeConfig {
        instrument: 0,
        num_strings: 3,
        string_midis: midis,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    pipe.set_capo_detect_mode(true);
    let e4_hz = 440.0 * 2.0_f64.powf((64.0 - 69.0) / 12.0);
    let wav = render_harmonic_tone(sr, e4_hz, 0.9, 0.35, 4);
    let mut errs = Vec::new();
    for (bi, chunk) in wav.chunks_exact(512).enumerate() {
        let t_s = ((bi + 1) * 512) as f64 / sr as f64;
        let f = pipe.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
            assert!(f.matched_string_index == 0 || f.matched_string_index == 1);
            errs.push((1200.0 * (f.frequency_hz as f64 / e4_hz).log2()).abs());
        }
    }
    assert_steady_lock(errs, "balalaika-prima E4", 10, 3.0, 10.0);
}

#[test]
fn rejected_mains_hum_does_not_confirm_false_capo() {
    let sr = 48_000u32;
    let mut midis = [0i32; MAX_STRINGS];
    midis[..4].copy_from_slice(&[28, 33, 38, 43]);
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(RuntimeConfig {
        instrument: 1,
        num_strings: 4,
        string_midis: midis,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    pipe.set_capo_detect_mode(true);

    // Feed MIDI 36, 41, 46 (shared between capo +3 and +8 -> unresolved).
    for m in [36, 41, 46] {
        let hz = 440.0 * 2.0_f64.powf((m as f64 - 69.0) / 12.0);
        let note = render_harmonic_tone(sr, hz, 0.5, 0.25, 5);
        for chunk in note.chunks_exact(512) {
            let _ = pipe.process_block(chunk, None);
        }
        let sil = [0.0f32; 512];
        for _ in 0..16 {
            let _ = pipe.process_block(&sil, None);
        }
    }
    assert_ne!(
        pipe.capo_estimate().state,
        CAPO_STATE_DETECTED,
        "shared notes [36,41,46] must start unresolved"
    );

    // Feed pure 50 Hz mains hum at amp 0.01 (previously flipped survey to capo 3).
    let n = sr as usize;
    let hum: Vec<f32> = (0..n)
        .map(|i| (0.01 * (TAU * 50.0 * i as f64 / sr as f64).sin()) as f32)
        .collect();
    for chunk in hum.chunks_exact(512) {
        let f = pipe.process_block(chunk, None);
        assert_ne!(f.signal_state, SIGNAL_PITCH, "pure 50 Hz hum must never lock");
    }
    assert_ne!(
        pipe.capo_estimate().state,
        CAPO_STATE_DETECTED,
        "rejected 50 Hz mains hum must not confirm capo {:?}",
        pipe.capo_estimate()
    );
}

#[test]
fn just_temperament_auto_and_manual_capo_parity() {
    let sr = 48_000u32;
    let b3_just = tonus_theory::pitch::midi_to_freq_hz(
        59,
        440_000,
        tonus_theory::pitch::Temperament::from_u8(1),
    );
    let want_hz = b3_just * 2.0_f64.powf(2.0 / 12.0);

    // Auto Capo +2 on guitar-standard with Just temperament.
    let mut auto = TonusPipeline::new(sr).unwrap();
    auto.set_config(RuntimeConfig {
        temperament: 1,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    auto.set_capo_detect_mode(true);
    for m in [40, 45, 50, 55, 59, 64] {
        let hz = tonus_theory::pitch::midi_to_freq_hz(
            m,
            440_000,
            tonus_theory::pitch::Temperament::from_u8(1),
        ) * 2.0_f64.powf(2.0 / 12.0);
        let note = render_harmonic_tone(sr, hz, 0.5, 0.25, 4);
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

    let b3_capo2 = render_harmonic_tone(sr, want_hz, 0.9, 0.3, 4);
    let mut auto_target = None;
    for chunk in b3_capo2.chunks_exact(512) {
        let f = auto.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && f.matched_string_index == 4 {
            auto_target = Some(f.target_frequency_hz as f64);
        }
    }
    let auto_target = auto_target.expect("expected auto capo B3+2 lock");

    // Manual Apply +2 using open string MIDIs + `capo_fret: 2`.
    let mut manual = TonusPipeline::new(sr).unwrap();
    manual.set_config(RuntimeConfig {
        temperament: 1,
        capo_fret: 2,
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut manual_target = None;
    for chunk in b3_capo2.chunks_exact(512) {
        let f = manual.process_block(chunk, None);
        if f.signal_state == SIGNAL_PITCH && f.matched_string_index == 4 {
            manual_target = Some(f.target_frequency_hz as f64);
        }
    }
    let manual_target = manual_target.expect("expected manual capo B3+2 lock");

    assert!((auto_target - want_hz).abs() < 0.05, "auto_target={auto_target:.3} want={want_hz:.3}");
    assert!((manual_target - want_hz).abs() < 0.05, "manual_target={manual_target:.3} want={want_hz:.3}");
    assert!((auto_target - manual_target).abs() < 0.01, "auto={auto_target:.3} manual={manual_target:.3}");
}

#[test]
fn mandolin_standard_auto_capo_11_and_12_confirm_and_lock() {
    // mandolin-standard [55, 62, 69, 76]:
    // - capo 11 -> [66, 73, 80, 87] (top string D#6 = 1244.51 Hz)
    // - capo 12 -> [67, 74, 81, 88] (top string E6  = 1318.51 Hz)
    let open = [55i32, 62, 69, 76];
    let mut midis = [0i32; MAX_STRINGS];
    midis[..4].copy_from_slice(&open);

    for &capo in &[11u8, 12u8] {
        for &sr in &[44_100u32, 48_000, 96_000] {
            let mut pipe = TonusPipeline::new(sr).unwrap();
            pipe.set_config(RuntimeConfig {
                instrument: 0,
                num_strings: 4,
                string_midis: midis,
                sound_enabled: false,
                ..RuntimeConfig::default()
            });
            pipe.set_capo_detect_mode(true);

            // Feed all 4 capoed strings once to confirm auto-capo detection.
            for &m in &open {
                let hz = 440.0 * 2.0_f64.powf(((m + capo as i32) as f64 - 69.0) / 12.0);
                let note = render_harmonic_tone(sr, hz, 0.5, 0.25, 2);
                for chunk in note.chunks_exact(512) {
                    let _ = pipe.process_block(chunk, None);
                }
                let sil = [0.0f32; 512];
                for _ in 0..16 {
                    let _ = pipe.process_block(&sil, None);
                }
            }
            let est = pipe.capo_estimate();
            assert_eq!(
                est.state, CAPO_STATE_DETECTED,
                "mandolin capo={capo} sr={sr}: expected DETECTED, got {est:?}"
            );
            assert_eq!(
                est.estimated_capo, capo,
                "mandolin capo={capo} sr={sr}: wrong estimated_capo {est:?}"
            );

            // Verify all 4 capoed strings lock accurately at steady state.
            for (idx, &m) in open.iter().enumerate() {
                let sounding_midi = m + capo as i32;
                let hz = 440.0 * 2.0_f64.powf((sounding_midi as f64 - 69.0) / 12.0);
                let wav = render_harmonic_tone(sr, hz, 0.9, 0.35, 2);
                let mut errs = Vec::new();
                for (bi, chunk) in wav.chunks_exact(512).enumerate() {
                    let t_s = ((bi + 1) * 512) as f64 / sr as f64;
                    let f = pipe.process_block(chunk, None);
                    if f.signal_state == SIGNAL_PITCH && t_s >= 0.4 {
                        assert_eq!(
                            f.matched_string_index, idx as i32,
                            "mandolin capo={capo} sr={sr} string {idx}: wrong index"
                        );
                        assert_eq!(
                            f.detected_midi, sounding_midi,
                            "mandolin capo={capo} sr={sr} string {idx}: wrong midi"
                        );
                        errs.push((1200.0 * (f.frequency_hz as f64 / hz).log2()).abs());
                    }
                }
                assert_steady_lock(
                    errs,
                    &format!("mandolin auto-capo {capo} str {idx} (MIDI {sounding_midi}) @{sr}"),
                    10,
                    3.0,
                    10.0,
                );
                let sil = [0.0f32; 512];
                for _ in 0..16 {
                    let _ = pipe.process_block(&sil, None);
                }
            }
        }
    }
}
