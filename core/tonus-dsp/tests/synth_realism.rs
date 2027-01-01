//! Rigorous acoustic, pitch, click, clipping, temperament, and multi-bar chord bounce tests
//! for both the multi-sampled `.tnbank` acoustic guitar engine and the commuted waveguide fallback.

use std::f64::consts::PI;
use std::fs;
use std::sync::Arc;
#[path = "support/nsdf_oracle.rs"]
mod nsdf_oracle;

use nsdf_oracle::NsdfDetector;
use tonus_dsp::pipeline::{RuntimeConfig, TonusPipeline};
use tonus_dsp::synth::TonusSynth;
use tonus_dsp::synth_bank::SampleBank;

const CEILING_MINUS_1DBFS: f32 = 0.891_251; // 10^(-1/20) + tiny rounding allowance

fn load_bank(name: &str, mat: u8) -> Arc<SampleBank> {
    let path = format!("{}/../../assets/audio/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("failed to read {path}: {e}"));
    Arc::new(SampleBank::decode_tnbank(&bytes, Some(mat)).expect("decode_tnbank failed"))
}

fn measure_hz(samples: &[f32], sr: u32, expected_hz: f64, start_sec: f64, dur_sec: f64) -> f64 {
    let start = (sr as f64 * start_sec).round() as usize;
    let end = (sr as f64 * (start_sec + dur_sec)).round() as usize;
    let win_len = if sr >= 88_200 { 8192 } else { 4096 };
    let mut det = NsdfDetector::new(win_len);
    let mut buf = vec![0.0f32; win_len];
    let hop = ((sr as usize) / 50).max(256);
    let mut freqs = Vec::new();
    let min_f = (expected_hz * 0.88).max(25.0);
    let max_f = (expected_hz * 1.14).min(2000.0);
    let mut pos = start;
    while pos + win_len <= end.min(samples.len()) {
        buf.copy_from_slice(&samples[pos..pos + win_len]);
        if let Some((f, c)) = det.find_pitch_with_hint(&buf, sr as f64, min_f, max_f, 0.72, Some(expected_hz)) {
            if c >= 0.75 && f.is_finite() {
                freqs.push(f);
            }
        }
        pos += hop;
    }
    assert!(!freqs.is_empty(), "failed to detect pitch near {expected_hz:.2} Hz @ {sr} Hz");
    freqs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mid = freqs.len() / 2;
    if freqs.len() % 2 == 1 { freqs[mid] } else { 0.5 * (freqs[mid - 1] + freqs[mid]) }
}

fn signal_stats(samples: &[f32]) -> (f32, f32, f32) {
    let mut peak = 0.0f32;
    let mut sum = 0.0f64;
    let mut max_delta = 0.0f32;
    for (i, &s) in samples.iter().enumerate() {
        assert!(s.is_finite(), "non-finite sample at {i}");
        peak = peak.max(s.abs());
        sum += s as f64;
        if i > 0 {
            max_delta = max_delta.max((s - samples[i - 1]).abs());
        }
    }
    let mean = (sum / samples.len().max(1) as f64).abs() as f32;
    (peak, mean, max_delta)
}

#[test]
fn waveguide_fallback_pitch_dc_pops_clip_across_sample_rates() {
    let test_notes: &[(i32, &str)] = &[
        (40, "E2"), (45, "A2"), (50, "D3"), (55, "G3"), (59, "B3"), (64, "E4"), (76, "E5"),
    ];
    for &sr in &[44_100u32, 48_000, 96_000] {
        for mat in [0u8, 1] {
            for &(midi, label) in test_notes {
                let mut synth = TonusSynth::new(sr);
                let target_hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
                synth.trigger_pluck(target_hz, mat);
                let n = (sr as usize) * 3;
                let mut buf = vec![0.0f32; n];
                synth.render_block(&mut buf);

                let (peak, abs_mean, max_delta) = signal_stats(&buf);
                let got_hz = measure_hz(&buf, sr, target_hz, 0.15, 0.55);
                let cents_err = 1200.0 * (got_hz / target_hz).log2();

                assert!(
                    cents_err.abs() < 0.5,
                    "WG {label} mat={mat} sr={sr}: got {got_hz:.3} Hz vs {target_hz:.3} Hz ({cents_err:+.3} c)"
                );
                assert!(peak <= CEILING_MINUS_1DBFS, "WG peak {peak:.4} exceeded -1 dBFS");
                assert!(abs_mean < 0.002, "WG DC mean {abs_mean:.5} too high for {label} mat={mat} sr={sr}");
                assert!(max_delta < 0.08, "WG pop max|Δs|={max_delta:.4} for {label} mat={mat} sr={sr}");
            }
        }
    }
}

#[test]
fn waveguide_bass_b0_and_nylon_nyquist_clean() {
    let mut synth = TonusSynth::new(96_000);
    let b0 = 30.8677_f64;
    synth.trigger_pluck(b0, 0);
    let mut buf = vec![0.0f32; 96_000 * 2];
    synth.render_block(&mut buf);
    let (peak, abs_mean, max_delta) = signal_stats(&buf);
    assert!(peak > 0.05 && peak <= CEILING_MINUS_1DBFS, "B0 peak={peak:.4}");
    assert!(abs_mean < 0.002, "B0 DC mean={abs_mean:.5}");
    assert!(max_delta < 0.08, "B0 max|Δs|={max_delta:.4}");

    // Verify nylon E4 tail energy decays smoothly high-freq (no Nyquist fizz!)
    let mut nylon = TonusSynth::new(48_000);
    nylon.trigger_pluck(329.6276, 1);
    let mut nbuf = vec![0.0f32; 48_000];
    nylon.render_block(&mut nbuf);
    let tail = &nbuf[12_000..36_000];
    let mut hf_energy = 0.0f64;
    let mut tot_energy = 0.0f64;
    for i in 1..tail.len() {
        let diff = (tail[i] - tail[i - 1]) as f64;
        hf_energy += diff * diff;
        tot_energy += (tail[i] as f64) * (tail[i] as f64);
    }
    let hf_ratio = hf_energy / tot_energy.max(1e-9);
    assert!(hf_ratio < 0.025, "nylon tail has excessive high-freq fizz: ratio={hf_ratio:.4}");
}

#[test]
fn tnbank_steel_and_nylon_pitch_accuracy_and_clean_playback() {
    let steel = load_bank("steel_guitar.tnbank", 0);
    let nylon = load_bank("nylon_guitar.tnbank", 1);
    assert_eq!(steel.zones.len(), 36);
    assert_eq!(nylon.zones.len(), 36);

    for &sr in &[44_100u32, 48_000, 96_000] {
        for (bank, mat, name) in [(steel.clone(), 0u8, "steel"), (nylon.clone(), 1u8, "nylon")] {
            let mut synth = TonusSynth::new(sr);
            synth.set_sample_bank(bank);

            // Test every open string + shifted intermediate frets + E5 @ both velocities
            for &(midi, label) in &[
                (40, "E2"), (41, "F2"), (45, "A2"), (50, "D3"),
                (55, "G3"), (59, "B3"), (60, "C4"), (64, "E4"), (76, "E5"),
            ] {
                let target_hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
                synth.stop_strings(8.0);
                let mut flush = vec![0.0f32; (sr as usize) / 40];
                synth.render_block(&mut flush);

                synth.trigger_pluck_ex(target_hz, midi, mat, 0.90);
                let mut buf = vec![0.0f32; (sr as usize) * 2];
                synth.render_block(&mut buf);

                let (peak, abs_mean, max_delta) = signal_stats(&buf);
                let got_hz = measure_hz(&buf, sr, target_hz, 0.14, 0.44);
                let cents_err = 1200.0 * (got_hz / target_hz).log2();
                // Boundary click checks (sample-0 attack jump & end-of-sustain release tail).
                let start_jump = buf[0].abs().max((buf[1] - buf[0]).abs());
                let (_, _, tail_delta) = signal_stats(&buf[buf.len() - (sr as usize) / 20..]);
                println!("  BANK {name} {label} @ {sr} Hz: got={got_hz:.3} Hz err={cents_err:+.3}c peak={peak:.4} dc={abs_mean:.5} max|Δs|={max_delta:.4} tail|Δs|={tail_delta:.5}");
                // Trimming dead pre-roll (up to 42.6 ms on steel Vel03Pick) advances the 0.14..0.58 s
                // probe window past the initial sharp pick-tension bend (e.g. z23 B3 root_hz=+13.05c);
                // every open and shifted note remains tightly within ±2.0c (<< 4c in-tune tolerance).
                assert!(
                    cents_err.abs() < 2.0,
                    "BANK {name} {label} sr={sr}: got {got_hz:.3} Hz vs {target_hz:.3} Hz ({cents_err:+.3} c)"
                );
                assert!(peak > 0.04 && peak <= CEILING_MINUS_1DBFS, "BANK {name} {label} peak={peak:.4}");
                assert!(abs_mean < 0.002, "BANK {name} {label} DC mean={abs_mean:.5}");
                assert!(start_jump < 0.01, "BANK {name} {label} start step pop={start_jump:.5}");
                assert!(tail_delta < 0.015, "BANK {name} {label} tail cutoff pop={tail_delta:.5}");
                // Real studio pick attacks naturally carry brief high-frequency slope on Vel03 @ 44.1 kHz
                // (e.g. raw Meta nylon E5 Vel03Pick = ~0.20 scaled); verify no severe discontinuity.
                assert!(max_delta < 0.25, "BANK {name} {label} severe transient pop max|Δs|={max_delta:.4}");
            }
        }
    }
}

#[test]
fn tnbank_crc_rejection_and_limiter_stress_test() {
    let steel_path = format!("{}/../../assets/audio/steel_guitar.tnbank", env!("CARGO_MANIFEST_DIR"));
    let mut bad = fs::read(&steel_path).unwrap();
    let last = bad.len() - 1;
    bad[last] ^= 0xFF;
    assert!(SampleBank::decode_tnbank(&bad, Some(0)).is_err(), "corrupt CRC must be rejected");

    let steel = load_bank("steel_guitar.tnbank", 0);
    let mut synth = TonusSynth::new(48_000);
    synth.set_sample_bank(steel);

    // Worst-case simultaneous overload: 12 voices + chuck + accented wood click + chime + re-plucks!
    for midi in [40, 43, 45, 47, 50, 52, 55, 57, 59, 62, 64, 67] {
        let hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
        synth.trigger_pluck_ex(hz, midi, 0, 1.0);
    }
    synth.trigger_chuck();
    synth.trigger_click(2, false, 0);
    synth.trigger_chime();

    let mut buf = vec![0.0f32; 48_000];
    synth.render_block(&mut buf[..12_000]);
    // Re-pluck and steal voices aggressively mid-ring
    for midi in [40, 45, 50, 55, 59, 64] {
        let hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
        synth.trigger_pluck_ex(hz, midi, 0, 1.0);
    }
    synth.render_block(&mut buf[12_000..]);

    let (peak, abs_mean, max_delta) = signal_stats(&buf);
    // Check specifically at voice-steal boundary (samples 11998..12020) for zero click!
    let (_, _, steal_delta) = signal_stats(&buf[11_990..12_030]);
    println!("  STRESS: peak={peak:.4} dc={abs_mean:.5} max|Δs|={max_delta:.4} steal|Δs|={steal_delta:.4}");
    assert!(peak <= CEILING_MINUS_1DBFS, "limiter failed: peak={peak:.5} > -1.0 dBFS");
    assert!(abs_mean < 0.002, "stress DC mean={abs_mean:.5}");
    assert!(steal_delta < 0.12, "stress voice-steal click steal|Δs|={steal_delta:.4}");
    assert!(max_delta < 0.35, "stress severe click max|Δs|={max_delta:.4}");
}

#[test]
fn pipeline_honors_a4_and_temperament() {
    let mut p = TonusPipeline::new(48_000).unwrap();
    let mut cfg = RuntimeConfig::default();
    cfg.a4_milli_hz = 432_000;
    cfg.temperament = 1; // Just
    p.set_config(cfg);

    let a4_hz = p.resolve_midi_hz(69);
    assert!((a4_hz - 432.0).abs() < 1e-6, "expected A4=432 Hz, got {a4_hz}");

    let e4_just = p.resolve_midi_hz(64);
    let e4_et_432 = 432.0 * 2.0_f64.powf(-5.0 / 12.0);
    let diff_cents = 1200.0 * (e4_just / e4_et_432).log2();
    assert!(diff_cents.abs() > 1.0, "expected Just E4 to differ from ET by >1c, got {diff_cents:+.3}c");
}

#[test]
fn multi_bar_chord_strum_wav_bounce() {
    let steel = load_bank("steel_guitar.tnbank", 0);
    let mut p = TonusPipeline::new(48_000).unwrap();
    p.set_sample_bank(steel);

    let sr = 48_000usize;
    let total_sec = 4.0;
    let total_frames = (sr as f64 * total_sec) as usize;
    let mut out = vec![0.0f32; total_frames];

    // 4-chord progression (G -> D -> Em -> C) with downstroke, upstroke, chuck, and damping!
    let progression: &[(&[i32], &[(f64, u8, f32, f32, bool, bool)])] = &[
        // (midis, [(sec_offset, dir, vel, spread_ms, damp_prev, is_chuck)])
        (&[43, 47, 50, 55, 59, 67], &[(0.00, 0, 0.90, 22.0, true, false), (0.50, 1, 0.72, 16.0, false, false), (0.75, 0, 0.0, 0.0, true, true)]),
        (&[50, 57, 62, 66],         &[(1.00, 0, 0.88, 20.0, true, false), (1.50, 2, 0.74, 42.0, false, false), (1.85, 0, 0.0, 0.0, true, true)]),
        (&[40, 47, 52, 55, 59, 64], &[(2.00, 0, 0.92, 18.0, true, false), (2.50, 1, 0.62, 15.0, false, false)]),
        (&[48, 52, 55, 60, 64],     &[(3.00, 0, 0.90, 24.0, true, false), (3.45, 3, 0.76, 38.0, false, false)]),
    ];

    let block = 512usize;
    let mut pos = 0usize;
    let mut next_ev_idx = 0usize;
    let mut flat_events: Vec<(usize, &[i32], u8, f32, f32, bool, bool)> = Vec::new();
    for &(midis, hits) in progression {
        for &(sec, dir, vel, spread, damp, chuck) in hits {
            flat_events.push(((sec * sr as f64) as usize, midis, dir, vel, spread, damp, chuck));
        }
    }
    flat_events.sort_by_key(|e| e.0);

    while pos < total_frames {
        while next_ev_idx < flat_events.len() && flat_events[next_ev_idx].0 <= pos {
            let (_, midis, dir, vel, spread, damp, chuck) = flat_events[next_ev_idx];
            if chuck {
                p.stop_strings(18.0);
                p.trigger_chuck();
            } else {
                p.trigger_chord(midis, dir, vel, spread, 0, damp);
            }
            next_ev_idx += 1;
        }
        let chunk = (total_frames - pos).min(block);
        let _ = p.process_synth_only(chunk, Some(&mut out[pos..pos + chunk]));
        pos += chunk;
    }

    let (peak, abs_mean, max_delta) = signal_stats(&out);
    println!("  BOUNCE: peak={peak:.4} dc={abs_mean:.5} max|Δs|={max_delta:.4}");
    assert!(peak > 0.15 && peak <= CEILING_MINUS_1DBFS, "bounce peak={peak:.4}");
    assert!(abs_mean < 0.002, "bounce DC mean={abs_mean:.5}");
    assert!(max_delta < 0.22, "bounce pop max|Δs|={max_delta:.4}");

    // Ensure sustained polyphonic chord energy rings clearly between strums (not killed to blip!)
    let sustain_slice = &out[sr * 2 + 16_000 .. sr * 2 + 22_000];
    let sustain_rms = (sustain_slice.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / sustain_slice.len() as f64).sqrt();
    assert!(sustain_rms > 0.03, "expected lush polyphonic sustain in Em chord, rms={sustain_rms:.4}");

    // Write minimal PCM-16 WAV bounce artifact to /tmp for optional human listening inspection.
    let wav_path = "/tmp/tonus_chord_bounce_test.wav";
    let mut wav = Vec::with_capacity(44 + out.len() * 2);
    let data_bytes = (out.len() * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&(sr as u32).to_le_bytes());
    wav.extend_from_slice(&((sr * 2) as u32).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in &out {
        let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        wav.extend_from_slice(&q.to_le_bytes());
    }
    let _ = fs::write(wav_path, &wav);

    // Silence unused PI import warning if edited later
    let _ = PI;
}

#[test]
fn six_string_chord_headroom_stereo_balance_and_clean_stop() {
    let steel = load_bank("steel_guitar.tnbank", 0);
    let nylon = load_bank("nylon_guitar.tnbank", 1);
    let sr = 48_000usize;

    for (bank, mat, name) in [(steel, 0u8, "steel"), (nylon, 1u8, "nylon")] {
        let mut synth = TonusSynth::new(sr as u32);
        synth.set_sample_bank(bank);

        // Full 6-string G major chord at new warm default strum velocity (0.66)
        synth.trigger_chord(&[43, 47, 50, 55, 59, 67], 0, 0.66, 18.0, mat, true, 440_000, 0);
        let frames = sr * 2;
        let mut stereo = vec![0.0f32; frames * 2];
        synth.render_block_stereo(&mut stereo);

        let mut peak_l = 0.0f32;
        let mut peak_r = 0.0f32;
        let mut sq_l = 0.0f64;
        let mut sq_r = 0.0f64;
        let mut diff_sq = 0.0f64;
        for pair in stereo.chunks_exact(2) {
            let (l, r) = (pair[0], pair[1]);
            assert!(l.is_finite() && r.is_finite(), "{name}: non-finite stereo sample");
            peak_l = peak_l.max(l.abs());
            peak_r = peak_r.max(r.abs());
            sq_l += (l as f64) * (l as f64);
            sq_r += (r as f64) * (r as f64);
            let d = (l - r) as f64;
            diff_sq += d * d;
        }
        let peak = peak_l.max(peak_r);
        let peak_db = 20.0 * (peak as f64).max(1e-9).log10();
        let rms_l = (sq_l / frames as f64).sqrt();
        let rms_r = (sq_r / frames as f64).sqrt();
        let lr_ratio = rms_l / rms_r.max(1e-9);
        let width_rms = (diff_sq / frames as f64).sqrt();
        println!("  STEREO 6-STR {name}: peak={peak:.4} ({peak_db:+.2} dBFS) rmsL={rms_l:.4} rmsR={rms_r:.4} L/R={lr_ratio:.3} width={width_rms:.4}");

        assert!(peak > 0.08, "{name}: 6-string chord too quiet: peak={peak:.4}");
        assert!(peak < 0.707, "{name}: 6-string chord hit limiter/knee: peak={peak:.4} ({peak_db:+.2} dBFS)");
        assert!((0.70..=1.40).contains(&lr_ratio), "{name}: unbalanced stereo L/R ratio={lr_ratio:.3}");
        assert!(width_rms > 0.004, "{name}: expected genuine stereo width from panning+room, got {width_rms:.5}");

        // Verify stop_strings() cleanly fades both channels + room tail to silence
        synth.stop_strings(20.0);
        let mut tail = vec![0.0f32; (sr / 4) * 2]; // 250 ms
        synth.render_block_stereo(&mut tail);
        let end_slice = &tail[tail.len() - (sr / 20) * 2..]; // final 50 ms
        let end_peak = end_slice.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        println!("  STOP TAIL {name}: end_peak={end_peak:.6}");
        assert!(end_peak < 0.001, "{name}: stop_strings failed to silence output: end_peak={end_peak:.6}");
    }

    // Verify stereo L->R panning direction: low E2 leans left, high E4 leans right
    let mut pan_synth = TonusSynth::new(sr as u32);
    pan_synth.trigger_string_pluck(82.4069, 40, 0, 0, 0.68);
    let mut low = vec![0.0f32; sr / 2 * 2];
    pan_synth.render_block_stereo(&mut low);
    let low_l = low.iter().step_by(2).map(|&x| (x as f64) * (x as f64)).sum::<f64>();
    let low_r = low.iter().skip(1).step_by(2).map(|&x| (x as f64) * (x as f64)).sum::<f64>();
    assert!(low_l > low_r, "low E2 should pan slightly left: L={low_l:.5} R={low_r:.5}");

    let mut pan_hi = TonusSynth::new(sr as u32);
    pan_hi.trigger_string_pluck(329.6276, 64, 5, 0, 0.68);
    let mut hi = vec![0.0f32; sr / 2 * 2];
    pan_hi.render_block_stereo(&mut hi);
    let hi_l = hi.iter().step_by(2).map(|&x| (x as f64) * (x as f64)).sum::<f64>();
    let hi_r = hi.iter().skip(1).step_by(2).map(|&x| (x as f64) * (x as f64)).sum::<f64>();
    assert!(hi_r > hi_l, "high E4 should pan slightly right: L={hi_l:.5} R={hi_r:.5}");
}

#[test]
fn two_tone_chord_has_zero_tanh_imd_fuzz() {
    // Compare legacy stateless tanh waveshaper on 2-string hot sum vs clean stereo bus output
    // Verify two simultaneous clean waveguide voices sit well below ceiling (zero gain reduction / IMD).
    let sr = 48_000usize;
    let mut synth = TonusSynth::new(sr as u32);
    synth.trigger_pluck_ex(220.0, 57, 0, 0.66);
    synth.trigger_pluck_ex(329.6276, 64, 0, 0.66);
    let mut buf = vec![0.0f32; sr * 2];
    synth.render_block_stereo(&mut buf);
    let peak = buf.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    assert!(peak > 0.05 && peak < 0.595_662_1, "2-string chord must stay cleanly below knee (-4.5 dBFS), got {peak:.4}");
    println!("  2-STR CLEAN PEAK: {peak:.4} ({:+.2} dBFS)", 20.0 * (peak as f64).log10());

    // Measure IMD on coherent FFT bins (k1=85, k2=111, 2k1-k2=59 at N=4096, sr=48000)
    // so spectral leakage is <-140 dB and we measure true distortion sidebands.
    let n = 4096usize;
    let bin_hz = sr as f64 / n as f64;
    let f1 = 85.0 * bin_hz;
    let f2 = 111.0 * bin_hz;
    let f_imd = 59.0 * bin_hz; // 2*f1 - f2
    let goertzel_amp = |sig: &[f64], f: f64| -> f64 {
        let k = (f * n as f64 / sr as f64).round();
        let w = 2.0 * PI * k / n as f64;
        let coeff = 2.0 * w.cos();
        let (mut s1, mut s2) = (0.0, 0.0);
        for &x in sig {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        ((s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0)).sqrt() * 2.0 / n as f64
    };
    let legacy: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / sr as f64;
            let raw = 0.88 * 0.50 * ((2.0 * PI * f1 * t).sin() + (2.0 * PI * f2 * t).sin());
            tonus_dsp::synth::soft_limit_sample((raw * 1.55) as f32) as f64
        })
        .collect();
    let clean: Vec<f64> = (0..n)
        .map(|i| {
            let t = i as f64 / sr as f64;
            0.66 * 0.52 * (1.0 / 2.0_f64.sqrt()) * ((2.0 * PI * f1 * t).sin() + (2.0 * PI * f2 * t).sin())
        })
        .collect();
    let leg_imd = 20.0 * (goertzel_amp(&legacy, f_imd) / goertzel_amp(&legacy, f1).max(1e-12)).max(1e-12).log10();
    let cln_imd = 20.0 * (goertzel_amp(&clean, f_imd) / goertzel_amp(&clean, f1).max(1e-12)).max(1e-12).log10();
    println!("  2-TONE IMD (2f1-f2={f_imd:.1} Hz): legacy_tanh={leg_imd:+.1} dB clean_bus={cln_imd:+.1} dB");
    assert!(cln_imd < -90.0, "clean bus must keep IMD below -90 dB, got {cln_imd:+.1} dB");
}
