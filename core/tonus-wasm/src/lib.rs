//! Pure zero-dependency WebAssembly ABI for `AudioWorkletProcessor`.
//! Uses linear memory directly — zero wasm-bindgen bloat, zero JS glue, zero GC per audio quantum.

#![allow(unsafe_code)]

use std::alloc::{alloc, dealloc, Layout};
use std::slice;
use tonus_dsp::metronome::MetroConfig;
use tonus_dsp::pipeline::{RuntimeConfig, TonusPipeline, MAX_STRINGS};
use tonus_dsp::sequencer::{TrainerChordSlot, TrainerConfig, MAX_TRAINER_SLOTS};
use tonus_theory::chord_library::{
    query_chords as query_lib_chords, query_slash_chords_for_root, ChordInstrument, MAX_LIB_STRINGS,
    NUM_QUALITIES,
};
use tonus_theory::pattern_library::PATTERN_LIBRARY;
use tonus_theory::pitch::{midi_to_freq_hz, Temperament};
use tonus_theory::progressions::progressions_and_presets_json;
use tonus_theory::spelling::spell_note;

pub const TONUS_WASM_ABI_VERSION: u32 = 1;

#[no_mangle]
pub extern "C" fn tonus_wasm_abi_version() -> u32 {
    TONUS_WASM_ABI_VERSION
}

#[no_mangle]
pub extern "C" fn tonus_wasm_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(len, 1) else {
        return std::ptr::null_mut();
    };
    unsafe { alloc(layout) }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        unsafe { dealloc(ptr, layout) };
    }
}

#[no_mangle]
pub extern "C" fn tonus_wasm_new(
    sample_rate_hz: u32,
    a4_milli_hz: u32,
    instrument: u8,
    string_material: u8,
    temperament: u8,
    route_is_speaker: u8,
) -> *mut TonusPipeline {
    let mut pipeline = match TonusPipeline::new(sample_rate_hz) {
        Ok(p) => p,
        Err(_) => return std::ptr::null_mut(),
    };
    let mut rt = RuntimeConfig::default();
    rt.a4_milli_hz = a4_milli_hz.clamp(415_000, 466_000);
    rt.instrument = instrument;
    rt.string_material = string_material;
    rt.temperament = temperament;
    rt.route_is_speaker = route_is_speaker != 0;
    pipeline.set_config(rt);
    Box::into_raw(Box::new(pipeline))
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_free(ptr: *mut TonusPipeline) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr) });
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_set_config(
    ptr: *mut TonusPipeline,
    a4_milli_hz: u32,
    tolerance_centi_cents: u32,
    chime_blank_ms: u32,
    noise_gate_rms: f32,
    manual_string_index: i32,
    instrument: u8,
    string_material: u8,
    temperament: u8,
    accidental_pref: u8,
    sound_enabled: u8,
    route_is_speaker: u8,
    midis_ptr: *const i32,
    num_strings: u32,
) {
    if ptr.is_null() {
        return;
    }
    let eng = unsafe { &mut *ptr };
    let mut string_midis = [0i32; MAX_STRINGS];
    let n = (num_strings as usize).min(MAX_STRINGS);
    if !midis_ptr.is_null() && n > 0 {
        let src = unsafe { slice::from_raw_parts(midis_ptr, n) };
        string_midis[..n].copy_from_slice(src);
    }
    eng.set_config(RuntimeConfig {
        a4_milli_hz: a4_milli_hz.clamp(415_000, 466_000),
        tolerance_centi_cents: tolerance_centi_cents.clamp(50, 1500),
        chime_blank_ms: chime_blank_ms.min(3000),
        noise_gate_rms: if noise_gate_rms.is_finite() { noise_gate_rms.clamp(0.0001, 0.05) } else { 0.0040 },
        manual_string_index,
        instrument,
        string_material,
        temperament,
        accidental_pref,
        sound_enabled: sound_enabled != 0,
        route_is_speaker: route_is_speaker != 0,
        num_strings: n as u8,
        capo_fret: 0,
        string_midis,
    });
}

/// Start a fresh automatic capo scan after setting unshifted string targets.
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_set_chorda(ptr: *mut TonusPipeline, enabled: u8) {
    if let Some(eng) = unsafe { ptr.as_mut() } {
        eng.set_chorda(enabled != 0);
    }
}

/// -2 disabled, -1 awaiting enough distinct strings, 0..12 confirmed offset.
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_chorda_capo(ptr: *const TonusPipeline) -> i32 {
    unsafe { ptr.as_ref() }.map_or(-2, TonusPipeline::chorda_capo)
}

/// Zero-based physical string. NaN means no settled reading, not "in tune".
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_chorda_string_cents(ptr: *const TonusPipeline, index: usize) -> f64 {
    unsafe { ptr.as_ref() }
        .and_then(|eng| eng.chorda_string_cents(index))
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_metro_configure(
    ptr: *mut TonusPipeline,
    bpm_milli: u32,
    time_sig_num: u8,
    time_sig_den: u8,
    compound_6_8: u8,
    bpm_reference: u8,
    subdivision: u8,
    voice: u8,
    swing_bps: u16,
    trainer_enabled: u8,
    trainer_bars_per_step: u8,
    trainer_target_bpm_milli: u32,
    trainer_step_bpm_milli: u32,
) {
    if ptr.is_null() {
        return;
    }
    let eng = unsafe { &mut *ptr };
    let mut accents = [1u8; 16];
    accents[0] = 2;
    if compound_6_8 != 0 && time_sig_num == 6 {
        accents[3] = 2;
    }
    let safe_den = match time_sig_den {
        2 | 4 | 8 | 16 => time_sig_den,
        _ => 4,
    };
    eng.configure_metro(MetroConfig {
        bpm_milli: bpm_milli.clamp(20_000, 300_000),
        time_sig_num: time_sig_num.clamp(1, 16),
        time_sig_den: safe_den,
        compound_6_8: compound_6_8 != 0,
        bpm_reference,
        subdivision: subdivision.clamp(1, 4),
        voice,
        swing_bps: swing_bps.clamp(5000, 7500),
        accents,
        trainer_enabled: trainer_enabled != 0,
        trainer_bars_per_step: trainer_bars_per_step.max(1),
        trainer_target_bpm_milli,
        trainer_step_bpm_milli,
    });
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_metro_transport(ptr: *mut TonusPipeline, cmd: u32) {
    if !ptr.is_null() && cmd <= 3 {
        unsafe { (&mut *ptr).metro_transport(cmd as u8) };
    }
}

#[no_mangle]
pub extern "C" fn tonus_wasm_midi_to_hz(midi: i32, a4_milli_hz: u32, temperament: u8) -> f64 {
    midi_to_freq_hz(midi, a4_milli_hz, Temperament::from_u8(temperament))
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trigger_pluck(ptr: *mut TonusPipeline, midi_or_freq_mhz: u32, material: u8) {
    if !ptr.is_null() {
        let eng = unsafe { &mut *ptr };
        if midi_or_freq_mhz <= 127 {
            eng.trigger_pluck_midi(midi_or_freq_mhz as i32, material, 0.85);
        } else {
            eng.trigger_pluck(midi_or_freq_mhz as f64 / 1000.0, material);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trigger_chuck(ptr: *mut TonusPipeline) {
    if !ptr.is_null() {
        unsafe { (&mut *ptr).trigger_chuck() };
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_load_sample_bank(
    ptr: *mut TonusPipeline,
    bytes_ptr: *const u8,
    len: usize,
    material: u8,
) -> i32 {
    if ptr.is_null() || bytes_ptr.is_null() || len == 0 || material > 1 {
        return 1;
    }
    let data = unsafe { slice::from_raw_parts(bytes_ptr, len) };
    let bank = match tonus_dsp::synth_bank::SampleBank::decode_tnbank(data, Some(material)) {
        Ok(b) => std::sync::Arc::new(b),
        Err(_) => return 2,
    };
    unsafe { (&mut *ptr).set_sample_bank(bank) };
    0
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trigger_chord(
    ptr: *mut TonusPipeline,
    midis_ptr: *const i32,
    count: usize,
    direction: u8,
    velocity: f32,
    spread_ms: f32,
    material: u8,
    damp_prev: u8,
) {
    if ptr.is_null() || midis_ptr.is_null() || count == 0 {
        return;
    }
    let midis = unsafe { slice::from_raw_parts(midis_ptr, count.min(12)) };
    unsafe {
        (&mut *ptr).trigger_chord(midis, direction, velocity, spread_ms, material, damp_prev != 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_stop_strings(ptr: *mut TonusPipeline, fade_ms: f32) {
    if !ptr.is_null() {
        unsafe { (&mut *ptr).stop_strings(fade_ms) };
    }
}

/// Processes one AudioWorklet block (`n_frames`, typically 128) and writes 13 `f64` snapshot values
/// into `out_snap_ptr` (ABI v1 exact contract, 104 bytes): [frame_index, freq_hz, target_hz, cents,
/// conf, rms, detected_midi, matched_idx, signal_state, direction, in_tune, metro_beat_index, decay_frozen].
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_process_block(
    ptr: *mut TonusPipeline,
    in_ptr: *const f32,
    n_frames: usize,
    out_ptr: *mut f32,
    out_snap_ptr: *mut f64,
) -> i32 {
    if ptr.is_null() || in_ptr.is_null() || out_snap_ptr.is_null() {
        return 1;
    }
    let eng = unsafe { &mut *ptr };
    let mic = unsafe { slice::from_raw_parts(in_ptr, n_frames) };
    let synth_opt = if out_ptr.is_null() {
        None
    } else {
        Some(unsafe { slice::from_raw_parts_mut(out_ptr, n_frames) })
    };
    let f = eng.process_block(mic, synth_opt);
    let snap = unsafe { slice::from_raw_parts_mut(out_snap_ptr, 13) };
    snap[0] = f.frame_index as f64;
    snap[1] = f.frequency_hz as f64;
    snap[2] = f.target_frequency_hz as f64;
    snap[3] = f.cents as f64;
    snap[4] = f.confidence as f64;
    snap[5] = f.rms as f64;
    snap[6] = f.detected_midi as f64;
    snap[7] = f.matched_string_index as f64;
    snap[8] = f.signal_state as f64;
    snap[9] = f.direction as f64;
    snap[10] = if f.in_tune { 1.0 } else { 0.0 };
    snap[11] = f.metro_beat_index as f64;
    snap[12] = if f.decay_frozen { 1.0 } else { 0.0 };
    0
}

/// Additive v2 variant writing 14 `f64` snapshot values (112 bytes), appending `mic_blank_active`.
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_process_block_v2(
    ptr: *mut TonusPipeline,
    in_ptr: *const f32,
    n_frames: usize,
    out_ptr: *mut f32,
    out_snap_ptr: *mut f64,
) -> i32 {
    if ptr.is_null() || in_ptr.is_null() || out_snap_ptr.is_null() {
        return 1;
    }
    let eng = unsafe { &mut *ptr };
    let mic = unsafe { slice::from_raw_parts(in_ptr, n_frames) };
    let synth_opt = if out_ptr.is_null() {
        None
    } else {
        Some(unsafe { slice::from_raw_parts_mut(out_ptr, n_frames) })
    };
    let f = eng.process_block(mic, synth_opt);
    let snap = unsafe { slice::from_raw_parts_mut(out_snap_ptr, 14) };
    snap[0] = f.frame_index as f64;
    snap[1] = f.frequency_hz as f64;
    snap[2] = f.target_frequency_hz as f64;
    snap[3] = f.cents as f64;
    snap[4] = f.confidence as f64;
    snap[5] = f.rms as f64;
    snap[6] = f.detected_midi as f64;
    snap[7] = f.matched_string_index as f64;
    snap[8] = f.signal_state as f64;
    snap[9] = f.direction as f64;
    snap[10] = if f.in_tune { 1.0 } else { 0.0 };
    snap[11] = f.metro_beat_index as f64;
    snap[12] = if f.decay_frozen { 1.0 } else { 0.0 };
    snap[13] = if f.mic_blank_active { 1.0 } else { 0.0 };
    0
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_spell_note(
    midi: i32,
    key_sig_fifths: i32,
    accidental_pref: u8,
    tuning_is_flat: u8,
    out_ptr: *mut u8,
    cap: usize,
) -> usize {
    if out_ptr.is_null() || cap == 0 {
        return 0;
    }
    let s = spell_note(midi, accidental_pref, key_sig_fifths, tuning_is_flat != 0);
    let bytes = s.as_bytes();
    let n = bytes.len().min(cap);
    let dst = unsafe { slice::from_raw_parts_mut(out_ptr, n) };
    dst.copy_from_slice(&bytes[..n]);
    n
}

fn push_json_str(out: &mut String, v: &str) {
    out.push('"');
    for ch in v.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(ch),
        }
    }
    out.push('"');
}

fn write_string_to_buf(s: &str, out_ptr: *mut u8, cap: usize) -> usize {
    if out_ptr.is_null() || cap == 0 {
        return s.len();
    }
    let bytes = s.as_bytes();
    if bytes.len() > cap {
        return bytes.len();
    }
    let dst = unsafe { slice::from_raw_parts_mut(out_ptr, bytes.len()) };
    dst.copy_from_slice(bytes);
    bytes.len()
}

/// Off-RT query returning compact JSON for chord voicings.
/// If `quality == 255`, returns all qualities (`0..13`) + slash chords for `(instrument, root_pc)` (or all roots if `root_pc == 255`).
/// Returns full byte length; caller allocates larger buffer and retries if return > `cap`.
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_query_chords_json(
    instrument: u8,
    root_pc: u8,
    quality: u8,
    bass_pc: i8,
    out_ptr: *mut u8,
    cap: usize,
) -> usize {
    let inst = ChordInstrument::from_u8(instrument);
    let mut voicings = Vec::new();
    let roots: Vec<u8> = if root_pc == 255 { (0..12u8).collect() } else { vec![root_pc % 12] };
    for r in roots {
        if quality == 255 {
            for q in 0..NUM_QUALITIES {
                voicings.extend(query_lib_chords(inst, r, q, -1));
            }
            voicings.extend(query_slash_chords_for_root(inst, r));
        } else {
            voicings.extend(query_lib_chords(inst, r, quality, bass_pc));
        }
    }
    let mut s = String::with_capacity(voicings.len().saturating_mul(110).max(64));
    s.push('[');
    for (i, v) in voicings.iter().enumerate() {
        if i > 0 { s.push(','); }
        let n = v.num_strings as usize;
        s.push_str(&format!(
            "{{\"inst\":{},\"root\":{},\"q\":{},\"bass\":{},\"style\":{},\"caged\":{},\"ns\":{},\"base\":{},\"bf\":{},\"bfrom\":{},\"bto\":{},\"rm\":{},\"low\":{},\"pb\":{},\"ab\":{},\"diff\":{},\"exact\":{},\"f\":[",
            v.instrument as u8, v.root_pc, v.quality, v.bass_pc, v.style as u8, v.caged as u8,
            v.num_strings, v.base_fret, v.barre_fret, v.barre_from_string, v.barre_to_string,
            v.root_string_mask, v.lowest_bass_string, v.primary_bass_string, v.alt_bass_string,
            v.difficulty, v.reentrant_bass_exact as u8
        ));
        for si in 0..n {
            if si > 0 { s.push(','); }
            s.push_str(&v.frets[si].to_string());
        }
        s.push_str("],\"fg\":[");
        for si in 0..n {
            if si > 0 { s.push(','); }
            s.push_str(&v.fingers[si].to_string());
        }
        s.push_str("],\"iv\":[");
        for si in 0..n {
            if si > 0 { s.push(','); }
            s.push_str(&(v.intervals[si] as u8).to_string());
        }
        s.push_str("]}");
    }
    s.push(']');
    write_string_to_buf(&s, out_ptr, cap)
}

/// Off-RT query returning patterns + progressions + practice presets JSON in one call.
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_patterns_json(out_ptr: *mut u8, cap: usize) -> usize {
    let pp = progressions_and_presets_json();
    let mut s = String::with_capacity(pp.len() + 8192);
    s.push_str("{\"patterns\":[");
    for (pi, p) in PATTERN_LIBRARY.iter().enumerate() {
        if pi > 0 { s.push(','); }
        s.push_str("{\"index\":");
        s.push_str(&pi.to_string());
        s.push_str(",\"id\":");
        push_json_str(&mut s, p.id);
        s.push_str(",\"title\":");
        push_json_str(&mut s, p.title);
        s.push_str(&format!(
            ",\"category\":{},\"genre\":{},\"difficulty\":{},\"instrument_hint\":{},\"time_sig_num\":{},\"time_sig_den\":{},\"compound_6_8\":{},\"bpm_ref\":{},\"subdivision\":{},\"default_bpm\":{},\"swing_bps\":{},\"steps\":[",
            p.category as u8, p.genre as u8, p.difficulty, p.instrument_hint, p.time_sig_num, p.time_sig_den,
            p.compound_6_8 as u8, p.bpm_ref, p.subdivision, p.default_bpm, p.swing_bps
        ));
        for (si, st) in p.steps.iter().enumerate() {
            if si > 0 { s.push(','); }
            s.push_str(&format!(
                "{{\"a\":{},\"acc\":{},\"fm\":{},\"tm\":{},\"r\":[{},{},{},{}]}}",
                st.action as u8, st.accent, st.finger_mask, st.target_mode as u8,
                st.roles[0] as u8, st.roles[1] as u8, st.roles[2] as u8, st.roles[3] as u8
            ));
        }
        s.push_str("]}");
    }
    s.push_str("],");
    if let Some(rest) = pp.strip_prefix('{') {
        s.push_str(rest);
    } else {
        s.push('}');
    }
    write_string_to_buf(&s, out_ptr, cap)
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trigger_string_pluck(
    ptr: *mut TonusPipeline,
    midi: i32,
    string_index: i8,
    velocity: f32,
    material: u8,
) {
    if !ptr.is_null() {
        unsafe { (&mut *ptr).trigger_string_pluck(midi, string_index, material, velocity) };
    }
}

/// Configure `PatternSequencer` from a flat 412-byte little-endian buffer (0 heap alloc).
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trainer_configure(
    ptr: *mut TonusPipeline,
    buf_ptr: *const u8,
    len: usize,
) {
    if ptr.is_null() || buf_ptr.is_null() || len < 28 {
        return;
    }
    let b = unsafe { slice::from_raw_parts(buf_ptr, len) };
    let u16_le = |off: usize| u16::from_le_bytes([b[off], b[off + 1]]);
    let u32_le = |off: usize| u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]);
    let mut slots = [TrainerChordSlot::default(); MAX_TRAINER_SLOTS];
    for si in 0..MAX_TRAINER_SLOTS {
        let base = 28 + si * 48;
        if base + 48 > len {
            break;
        }
        let mut open_midis = [0i32; MAX_LIB_STRINGS];
        for i in 0..MAX_LIB_STRINGS {
            let o = base + i * 4;
            open_midis[i] = i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        }
        let mut frets = [-1i8; MAX_LIB_STRINGS];
        for i in 0..MAX_LIB_STRINGS {
            frets[i] = b[base + 32 + i] as i8;
        }
        slots[si] = TrainerChordSlot {
            open_midis,
            frets,
            num_strings: b[base + 40],
            root_pc: b[base + 41],
            bass_pc: b[base + 42] as i8,
            primary_bass_string: b[base + 43],
            alt_bass_string: b[base + 44],
            lowest_bass_string: b[base + 45],
            beats: b[base + 46],
        };
    }
    unsafe {
        (&mut *ptr).configure_trainer(TrainerConfig {
            mode: b[0],
            chord_count: b[1],
            pattern_index: u16_le(2),
            beats_per_chord: b[4],
            count_in_bars: b[5],
            speed_pct: b[6],
            click_mix: b[7],
            material: b[8],
            mic_check_enabled: b[9],
            ramp_enabled: b[10],
            ramp_bars_per_step: b[11],
            base_bpm_milli: u32_le(12),
            ramp_target_bpm_milli: u32_le(16),
            ramp_step_bpm_milli: u32_le(20),
            swing_bps: u16_le(24),
            slots,
        });
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trainer_transport(ptr: *mut TonusPipeline, cmd: u32) {
    if !ptr.is_null() && cmd <= 4 {
        unsafe { (&mut *ptr).trainer_transport(cmd as u8) };
    }
}

/// Write a fixed 32-byte binary `TrainerFrame` snapshot into `out_ptr` (0 alloc inside AudioWorklet).
#[no_mangle]
pub unsafe extern "C" fn tonus_wasm_trainer_read_frame(ptr: *const TonusPipeline, out_ptr: *mut u8) -> i32 {
    if ptr.is_null() || out_ptr.is_null() {
        return 1;
    }
    let tf = unsafe { &*ptr }.trainer_frame();
    let dst = unsafe { slice::from_raw_parts_mut(out_ptr, 32) };
    dst[0] = tf.playing;
    dst[1] = tf.in_count_in;
    dst[2] = tf.count_in_beats_left;
    dst[3] = tf.active_chord_slot;
    dst[4] = tf.next_chord_slot;
    dst[5] = tf.beats_until_change;
    dst[6] = tf.active_finger_mask;
    dst[7] = tf.active_action;
    dst[8..10].copy_from_slice(&tf.active_step.to_le_bytes());
    dst[10] = tf.plucked_string_mask;
    dst[11] = tf.mic_match_score_q8;
    dst[12..16].copy_from_slice(&tf.practice_bar.to_le_bytes());
    dst[16..20].copy_from_slice(&tf.current_bpm_milli.to_le_bytes());
    dst[20..22].copy_from_slice(&tf.last_onset_err_ms.to_le_bytes());
    dst[22] = tf.paused;
    dst[23] = 0;
    dst[24..32].copy_from_slice(&tf.string_pulse_q8);
    0
}
