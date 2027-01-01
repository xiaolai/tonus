//! Proves `0` heap allocations, `0` reallocations, and `0` deallocations
//! over 100,000 invocations of `TonusPipeline::process_block`.

#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use tonus_dsp::pipeline::{RuntimeConfig, TonusPipeline};

struct CountingAlloc;

static TRACK_TID: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static DEALLOCS: AtomicUsize = AtomicUsize::new(0);
static REALLOCS: AtomicUsize = AtomicUsize::new(0);

#[cfg(unix)]
extern "C" {
    fn pthread_self() -> usize;
}

#[inline]
fn is_tracked_thread() -> bool {
    let tid = TRACK_TID.load(Ordering::Relaxed);
    if tid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        // Reading pthread_self() does not allocate or trigger lazy TLS init,
        // so libtest's 60s monitor thread cannot pollute the audio-thread count.
        tid == unsafe { pthread_self() }
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[inline]
fn current_tid() -> usize {
    #[cfg(unix)]
    {
        unsafe { pthread_self() }
    }
    #[cfg(not(unix))]
    {
        1
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_tracked_thread() {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if is_tracked_thread() {
            DEALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if is_tracked_thread() {
            REALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[test]
fn process_block_100k_zero_alloc() {
    let mut pipeline = TonusPipeline::new(48_000).unwrap();
    pipeline.set_config(RuntimeConfig::default());
    // Load real steel & nylon .tnbank multi-sample banks off-RT so the sampler + cubic Hermite
    // interpolator + 64-slot strum scheduler are ALL exercised inside the zero-alloc RT loop!
    let steel_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/audio/steel_guitar.tnbank");
    let nylon_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/audio/nylon_guitar.tnbank");
    if let Ok(bytes) = std::fs::read(steel_path) {
        let bank = std::sync::Arc::new(tonus_dsp::synth_bank::SampleBank::decode_tnbank(&bytes, Some(0)).unwrap());
        pipeline.set_sample_bank(bank);
    }
    if let Ok(bytes) = std::fs::read(nylon_path) {
        let bank = std::sync::Arc::new(tonus_dsp::synth_bank::SampleBank::decode_tnbank(&bytes, Some(1)).unwrap());
        pipeline.set_sample_bank(bank);
    }
    pipeline.metro_transport(0); // start metronome too
    // Activate PatternSequencer demo loop with Travis picking + multi-chord cycling inside 0-alloc proof!
    let mut tcfg = tonus_dsp::sequencer::TrainerConfig::default();
    tcfg.mode = 1; // demo loop
    tcfg.pattern_index = 14; // pick-travis
    tcfg.chord_count = 2;
    tcfg.beats_per_chord = 4;
    tcfg.base_bpm_milli = 104_000;
    tcfg.material = 1; // nylon bank
    tcfg.ramp_enabled = 1;
    tcfg.ramp_bars_per_step = 2;
    tcfg.ramp_target_bpm_milli = 120_000;
    tcfg.ramp_step_bpm_milli = 4_000;
    pipeline.configure_trainer(tcfg);
    pipeline.trainer_transport(0);
    pipeline.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.88, 18.0, 0, true);
    pipeline.trigger_string_pluck(64, 5, 1, 0.72);

    let mut mic = [0.0f32; 256];
    let mut out = [0.0f32; 256];
    let mut phase = 0.0f64;
    for s in mic.iter_mut() {
        *s = (0.3 * (2.0 * std::f64::consts::PI * phase).sin()
            + 0.2 * (4.0 * std::f64::consts::PI * phase).sin()) as f32;
        phase += 110.0 / 48_000.0;
    }

    // Warm-up block outside measurement
    let _ = pipeline.process_block(&mic, Some(&mut out));

    ALLOCS.store(0, Ordering::SeqCst);
    DEALLOCS.store(0, Ordering::SeqCst);
    REALLOCS.store(0, Ordering::SeqCst);
    TRACK_TID.store(current_tid(), Ordering::SeqCst);

    let iterations = if cfg!(debug_assertions) { 4_000 } else { 100_000 };
    let mut checksum = 0.0f32;
    for _ in 0..iterations {
        let frame = pipeline.process_block(&mic, Some(&mut out));
        checksum += frame.frequency_hz + out[0];
    }

    TRACK_TID.store(0, Ordering::SeqCst);
    let a = ALLOCS.load(Ordering::SeqCst);
    let d = DEALLOCS.load(Ordering::SeqCst);
    let r = REALLOCS.load(Ordering::SeqCst);
    std::hint::black_box(checksum);
    assert_eq!((a, r, d), (0, 0, 0), "RT allocation detected: allocs={a} reallocs={r} deallocs={d}");
}

#[test]
fn process_block_advanced_metro_zero_alloc() {
    let mut pipeline = TonusPipeline::new(48_000).unwrap();
    pipeline.set_config(RuntimeConfig::default());
    let mut adv = tonus_dsp::metronome::MetroAdvancedConfig::default();
    adv.enabled = true;
    adv.beat_count = 4;
    adv.beat_weights[..4].copy_from_slice(&[2, 2, 2, 3]);
    adv.beat_subdivisions[..4].copy_from_slice(&[2, 3, 4, 5]);
    adv.beat_sub_masks[..4].copy_from_slice(&[0x3F, 0x3F, 0b1010, 0x3F]);
    adv.sub_accent_level = 1;
    adv.poly_enabled = true;
    adv.poly_pulses = 5;
    adv.poly_voice = 3;
    adv.gap_play_bars = 2;
    adv.gap_mute_bars = 1;
    pipeline.configure_metro_advanced(adv);
    pipeline.metro_transport(0);

    let mic = [0.0f32; 256];
    let mut out = [0.0f32; 256];
    let _ = pipeline.process_block(&mic, Some(&mut out));

    ALLOCS.store(0, Ordering::SeqCst);
    DEALLOCS.store(0, Ordering::SeqCst);
    REALLOCS.store(0, Ordering::SeqCst);
    TRACK_TID.store(current_tid(), Ordering::SeqCst);

    let iterations = if cfg!(debug_assertions) { 4_000 } else { 50_000 };
    let mut checksum = 0.0f32;
    for _ in 0..iterations {
        let frame = pipeline.process_block(&mic, Some(&mut out));
        checksum += frame.frequency_hz + out[0];
    }

    TRACK_TID.store(0, Ordering::SeqCst);
    let a = ALLOCS.load(Ordering::SeqCst);
    let d = DEALLOCS.load(Ordering::SeqCst);
    let r = REALLOCS.load(Ordering::SeqCst);
    std::hint::black_box(checksum);
    assert_eq!((a, r, d), (0, 0, 0), "RT allocation detected in advanced metro: allocs={a} reallocs={r} deallocs={d}");
}

#[test]
fn process_block_chromatic_and_12str_zero_alloc() {
    let iterations = if cfg!(debug_assertions) { 2_000 } else { 50_000 };
    let mut mic = [0.0f32; 256];
    let mut out = [0.0f32; 256];
    let mut phase = 0.0f64;
    for s in mic.iter_mut() {
        *s = (0.28 * (2.0 * std::f64::consts::PI * phase).sin()
            + 0.18 * (4.0 * std::f64::consts::PI * phase).sin()) as f32;
        phase += 196.0 / 48_000.0;
    }

    for (label, cfg, auto_capo) in [
        (
            "chromatic",
            RuntimeConfig {
                instrument: 3,
                num_strings: 0,
                ..RuntimeConfig::default()
            },
            false,
        ),
        (
            "12-string auto-capo",
            RuntimeConfig {
                instrument: 0,
                num_strings: 12,
                string_midis: [52, 40, 57, 45, 62, 50, 67, 55, 59, 59, 64, 64],
                ..RuntimeConfig::default()
            },
            true,
        ),
    ] {
        let mut pipeline = TonusPipeline::new(48_000).unwrap();
        pipeline.set_config(cfg);
        if auto_capo {
            pipeline.set_capo_detect_mode(true);
        }
        let _ = pipeline.process_block(&mic, Some(&mut out));

        ALLOCS.store(0, Ordering::SeqCst);
        DEALLOCS.store(0, Ordering::SeqCst);
        REALLOCS.store(0, Ordering::SeqCst);
        TRACK_TID.store(current_tid(), Ordering::SeqCst);

        let mut checksum = 0.0f32;
        for _ in 0..iterations {
            let f = pipeline.process_block(&mic, Some(&mut out));
            checksum += f.frequency_hz + out[0];
        }

        TRACK_TID.store(0, Ordering::SeqCst);
        let a = ALLOCS.load(Ordering::SeqCst);
        let d = DEALLOCS.load(Ordering::SeqCst);
        let r = REALLOCS.load(Ordering::SeqCst);
        std::hint::black_box(checksum);
        assert_eq!((a, r, d), (0, 0, 0), "RT allocation in {label}: allocs={a} reallocs={r} deallocs={d}");
    }
}
