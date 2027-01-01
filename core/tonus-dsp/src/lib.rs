//! Real-time DSP, tuner state machine, rational metronome clock, and audio synth.
//!
//! Zero heap allocations occur inside `TonusPipeline::process_block`.

pub mod biquad;
pub mod fft;
pub mod metronome;
pub mod pipeline;
pub mod sequencer;
pub mod strum;
pub mod synth;
pub mod synth_bank;

#[cfg(test)]
mod tests {
    use super::pipeline::{RuntimeConfig, TonusPipeline};

    #[test]
    fn pipeline_detects_a2_and_bass_b0_96k() {
        let mut p = TonusPipeline::new(48_000).unwrap();
        p.set_config(RuntimeConfig {
            sound_enabled: false,
            ..RuntimeConfig::default()
        });
        let mut block = [0.0f32; 1024];
        let mut synth = [0.0f32; 1024];
        let mut phase = 0.0f64;
        let f0 = 110.0f64;
        let mut last = p.process_block(&block, Some(&mut synth));
        for _ in 0..40 {
            for s in block.iter_mut() {
                *s = (0.3 * (2.0 * std::f64::consts::PI * phase).sin()
                    + 0.25 * (4.0 * std::f64::consts::PI * phase).sin()
                    + 0.15 * (6.0 * std::f64::consts::PI * phase).sin()) as f32;
                phase += f0 / 48_000.0;
            }
            last = p.process_block(&block, Some(&mut synth));
        }
        assert!(last.frequency_hz > 109.5 && last.frequency_hz < 110.5, "got {}", last.frequency_hz);

        // Bass B0 (30.868 Hz) at 96 kHz via decimated dual-band analyzer
        let mut pb = TonusPipeline::new(96_000).unwrap();
        pb.set_config(RuntimeConfig {
            instrument: 1,
            sound_enabled: false,
            num_strings: 5,
            string_midis: [23, 28, 33, 38, 43, 0, 0, 0, 0, 0, 0, 0],
            ..RuntimeConfig::default()
        });
        let mut b96 = [0.0f32; 2048];
        let mut s96 = [0.0f32; 2048];
        let mut ph = 0.0f64;
        let b0 = 30.8677f64;
        let mut lb = pb.process_block(&b96, Some(&mut s96));
        for _ in 0..45 {
            for s in b96.iter_mut() {
                *s = (0.05 * (2.0 * std::f64::consts::PI * ph).sin()
                    + 0.4 * (4.0 * std::f64::consts::PI * ph).sin()
                    + 0.3 * (6.0 * std::f64::consts::PI * ph).sin()
                    + 0.2 * (8.0 * std::f64::consts::PI * ph).sin()) as f32;
                ph += b0 / 96_000.0;
            }
            lb = pb.process_block(&b96, Some(&mut s96));
        }
        let cents_err = (1200.0 * ((lb.frequency_hz as f64) / b0).log2()).abs();
        assert!(cents_err < 1.5, "B0 @ 96kHz got {} Hz (err {:.3}c)", lb.frequency_hz, cents_err);
    }

    #[test]
    fn speaker_chime_arms_mic_blank_window() {
        let mut p = TonusPipeline::new(48_000).unwrap();
        p.set_config(RuntimeConfig {
            sound_enabled: true,
            route_is_speaker: true,
            chime_blank_ms: 900,
            ..RuntimeConfig::default()
        });
        let mut block = [0.0f32; 1024];
        let mut phase = 0.0f64;
        let mut chime_count = 0usize;
        let mut blank_blocks = 0usize;
        for _ in 0..80 {
            for s in block.iter_mut() {
                *s = (0.3 * (2.0 * std::f64::consts::PI * phase).sin()
                    + 0.25 * (4.0 * std::f64::consts::PI * phase).sin()
                    + 0.15 * (6.0 * std::f64::consts::PI * phase).sin()) as f32;
                phase += 110.0 / 48_000.0;
            }
            let f = p.process_block(&block, None);
            if f.chime_triggered { chime_count += 1; }
            if f.mic_blank_active { blank_blocks += 1; }
        }
        assert_eq!(chime_count, 1, "expected in-tune chime to trigger exactly once, got {chime_count}");
        assert!((35..=50).contains(&blank_blocks), "expected ~900 ms speaker blanking (35..=50 blocks), got {blank_blocks}");
    }

    #[test]
    fn metronome_zero_drift_10k_beats() {
        let cases = [(44_100u64, 73_333u64), (48_000, 117_000), (96_000, 139_700)];
        for (sr, bpm_milli) in cases {
            let num = sr * 60_000;
            let den = bpm_milli;
            let p_int = num / den;
            let p_rem = num % den;
            let mut rem = 0u64;
            let mut cum = 0u128;
            for n in 1..=10_000u128 {
                let step = super::metronome::bresenham_step_period(p_int, rem, p_rem, den);
                rem = super::metronome::bresenham_next_rem(rem, p_rem, den);
                cum += step as u128;
                let exact_floor = (n * num as u128) / (den as u128);
                assert_eq!(cum, exact_floor, "drift at beat {n} for sr={sr} bpm={bpm_milli}");
            }
        }
    }
}
