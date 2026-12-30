use std::f64::consts::TAU;
use tonus_dsp::pipeline::{RuntimeConfig, TonusPipeline, SIGNAL_PITCH};

fn string(phase: f64) -> f64 {
    phase.sin() + 0.6 * (2.0 * phase).sin() + 0.3 * (3.0 * phase).sin()
}

#[test]
fn manual_a2_follows_a_peg_turn_during_decay() {
    for sr in [44_100, 48_000, 96_000] {
        let mut pipe = TonusPipeline::new_with_guitar_tracker(sr).unwrap();
        pipe.set_config(RuntimeConfig {
            manual_string_index: 1,
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let mut phase = 0.0;
        let mut mic = vec![0.0; sr as usize / 100];
        let mut hits = [0; 2];
        for block in 0..120 {
            for (i, sample) in mic.iter_mut().enumerate() {
                let t = block as f64 * 0.01 + i as f64 / sr as f64;
                let cents = -15.0 + 30.0 * ((t - 0.6) / 0.15).clamp(0.0, 1.0);
                phase += TAU * 110.0 * 2.0_f64.powf(cents / 1200.0) / sr as f64;
                *sample = (0.25 * (-2.0 * t).exp() * string(phase)) as f32;
            }
            let f = pipe.process_block(&mic, None);
            let (side, expected) = match block {
                35..55 => (0, -15.0),
                95..115 => (1, 15.0),
                _ => continue,
            };
            if f.signal_state == SIGNAL_PITCH && !f.decay_frozen {
                assert_eq!(f.matched_string_index, 1);
                assert_eq!(f.direction, [1, 2][side], "{sr} Hz: {f:?}");
                hits[side] += i32::from((f.cents - expected).abs() <= 5.0);
            }
        }
        assert!(hits.iter().all(|&n| n >= 16), "{sr} Hz: {hits:?}");
    }
}

#[test]
fn auto_b3_replaces_ringing_g3_without_a_silent_gap() {
    let mut pipe = TonusPipeline::new_with_guitar_tracker(48_000).unwrap();
    pipe.set_config(RuntimeConfig {
        sound_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut hits = [0; 2];
    for block in 0..160 {
        let mut mic = [0.0; 480];
        for (i, sample) in mic.iter_mut().enumerate() {
            let t = (block * 480 + i) as f64 / 48_000.0;
            let g = 0.25 * (-1.8 * t).exp() * string(TAU * 196.0 * t);
            let b = 0.26 * string(TAU * 245.0 * (t - 0.8).max(0.0));
            *sample = (g + b) as f32;
        }
        let f = pipe.process_block(&mic, None);
        if block % 80 >= 40 && f.signal_state == SIGNAL_PITCH && !f.decay_frozen {
            let side = block / 80;
            assert_eq!(f.matched_string_index, [3, 4][side], "{block}: {f:?}");
            assert_eq!(f.direction, [3, 1][side], "{block}: {f:?}");
            hits[side] += 1;
        }
    }
    assert!(hits.iter().all(|&n| n >= 32), "{hits:?}");
}

#[test]
fn speaker_chime_sounds_without_blanking_and_silence_releases_pitch() {
    let mut pipe = TonusPipeline::new_with_guitar_tracker(48_000).unwrap();
    pipe.set_config(RuntimeConfig::default());
    let mut out = [0.0; 480];
    let mut audible = false;
    for block in 0..150 {
        let mut mic = [0.0; 480];
        if block < 120 {
            for (i, sample) in mic.iter_mut().enumerate() {
                let t = (block * 480 + i) as f64 / 48_000.0;
                *sample = (0.2 * string(TAU * 110.0 * t)) as f32;
            }
        }
        let f = pipe.process_block(&mic, Some(&mut out));
        audible |= out.iter().any(|x| x.abs() > 0.001);
        assert!(!f.mic_blank_active);
        if (40..120).contains(&block) {
            assert!(f.in_tune && !f.decay_frozen, "{block}: {f:?}");
        } else if block >= 145 {
            assert_eq!((f.frequency_hz, f.direction), (0.0, 0));
        }
    }
    assert!(audible, "chime must not be disabled to avoid blanking");
}

#[test]
fn manual_selection_never_reuses_a_previous_arrow() {
    use tonus_dsp::pipeline::SIGNAL_WRONG_STRING;
    let mut pipe = TonusPipeline::new_with_guitar_tracker(48_000).unwrap();
    let mut mic = [0.0; 480];
    for block in 0..120 {
        if block == 40 || block == 80 {
            pipe.set_config(RuntimeConfig {
                manual_string_index: if block == 40 { 3 } else { 4 },
                ..RuntimeConfig::default()
            });
        }
        for (i, sample) in mic.iter_mut().enumerate() {
            let t = (block * 480 + i) as f64 / 48_000.0;
            *sample = (0.2 * string(TAU * 245.0 * t)) as f32;
        }
        let f = pipe.process_block(&mic, None);
        if (40..80).contains(&block) {
            assert_eq!(f.direction, 0);
            if block >= 60 {
                assert_eq!((f.signal_state, f.matched_string_index), (SIGNAL_WRONG_STRING, 3));
            }
        } else if block % 40 >= 20 {
            assert_eq!((f.matched_string_index, f.direction), (4, 1));
        }
    }
}

#[test]
fn drop_d_switches_up_an_octave_without_silence() {
    let mut pipe = TonusPipeline::new_with_guitar_tracker(48_000).unwrap();
    let mut cfg = RuntimeConfig { sound_enabled: false, ..RuntimeConfig::default() };
    cfg.string_midis[0] = 38;
    pipe.set_config(cfg);
    for block in 0..120 {
        let mut mic = [0.0; 480];
        let hz = if block < 60 { 73.416 } else { 146.832 };
        for (i, sample) in mic.iter_mut().enumerate() {
            let t = ((block % 60) * 480 + i) as f64 / 48_000.0;
            *sample = (0.2 * string(TAU * hz * t)) as f32;
        }
        let f = pipe.process_block(&mic, None);
        if block % 60 >= 30 {
            assert_eq!(f.matched_string_index, if block < 60 { 0 } else { 2 }, "{block}: {f:?}");
            assert!((f.frequency_hz as f64 - hz).abs() < 1.0);
        }
    }
}
