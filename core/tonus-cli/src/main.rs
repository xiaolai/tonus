//! Real binary replay harness invoked by Rattle Stage 3 `verify.py` (`replay_target: "REAL_IMPL"`)
//! and `verification/dsp_eval/run_corpus.py`.

#[path = "../../tonus-dsp/tests/support/nsdf_oracle.rs"]
mod nsdf_oracle;

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use tonus_dsp::metronome::{
    bresenham_next_carry, bresenham_next_rem, bresenham_step_period, compound_6_8_accent,
    compound_6_8_beats_per_bar, rescale_phase_rem, reset_counter_value, swing_even_frames,
    swing_odd_frames, trainer_next_bpm, transport_next_running,
};
use tonus_dsp::pipeline::{RuntimeConfig, TonusPipeline};
use tonus_store::schema::{clamp_bpm_milli, store_migrate_status};
use tonus_theory::chord_library::{
    all_voicings_for, audit_table_expansions, ChordInstrument, NUM_QUALITIES,
};
use tonus_theory::chords::{barre_string_ok, solve_chords, voicing_fret_in_window, voicing_stretch_ok};
use tonus_theory::pattern_library::PATTERN_LIBRARY;
use tonus_theory::pitch::{clamp_a4_mhz, et_octave_freq, temperament_strict_order};
use tonus_theory::progressions::progressions_and_presets_json;
use tonus_theory::spelling::{spell_pc_index, use_flats_for_spelling};

fn replay_metronome_clock() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines().map_while(Result::ok) {
        let vals: Vec<u64> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        if vals.is_empty() { continue; }
        let res: u64 = match vals[0] {
            1 => bresenham_next_rem(vals[1], vals[2], vals[3]),
            2 => bresenham_next_carry(vals[1], vals[2], vals[3]),
            3 => bresenham_step_period(vals[1], vals[2], vals[3], vals[4]),
            4 => swing_even_frames(vals[1], vals[2]),
            5 => swing_odd_frames(vals[1], vals[2]),
            6 => compound_6_8_accent(vals[1], vals[2] != 0),
            7 => compound_6_8_beats_per_bar(vals[1] != 0, vals[2]),
            8 => trainer_next_bpm(vals[1], vals[2], vals[3], vals[4], vals[5], vals[6], vals[7], vals[8] != 0),
            9 => rescale_phase_rem(vals[1], vals[2], vals[3]),
            10 => transport_next_running(vals[1], vals[2]),
            11 => reset_counter_value(vals[1], vals[2]),
            _ => continue,
        };
        writeln!(out, "{res}").unwrap();
    }
}

fn replay_music_theory() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines().map_while(Result::ok) {
        let vals: Vec<u64> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
        if vals.is_empty() { continue; }
        let res: u64 = match vals[0] {
            1 => et_octave_freq(vals[1]),
            2 => clamp_a4_mhz(vals[1]),
            3 => temperament_strict_order(vals[1], vals[2], vals[3], vals[4]) as u64,
            4 => use_flats_for_spelling(vals[1], vals[2] != 0, vals[3] != 0) as u64,
            5 => spell_pc_index(vals[1] as i32) as u64,
            6 => voicing_fret_in_window(vals[1], vals[2] != 0, vals[3], vals[4]) as u64,
            7 => voicing_stretch_ok(vals[1], vals[2], vals[3], vals[4] != 0) as u64,
            8 => barre_string_ok(vals[1] != 0, vals[2] != 0, vals[3], vals[4]) as u64,
            9 => store_migrate_status(vals[1], vals[2] != 0),
            10 => clamp_bpm_milli(vals[1]),
            _ => continue,
        };
        writeln!(out, "{res}").unwrap();
    }
}

/// Minimal RIFF/WAVE reader supporting PCM16 (tag 1), PCM32 (tag 1), IEEE Float32 (tag 3),
/// and WAVE_FORMAT_EXTENSIBLE (tag 0xFFFE). Multi-channel files are averaged to mono.
fn read_wav_mono(path: &str) -> Result<(u32, Vec<f32>), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("invalid RIFF/WAVE header".into());
    }
    let mut pos = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sr = 0u32;
    let mut bits_per_sample = 0u16;
    let mut pcm: Option<&[u8]> = None;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        pos += 8;
        if pos + size > data.len() { break; }
        if id == b"fmt " && size >= 16 {
            audio_format = u16::from_le_bytes([data[pos], data[pos + 1]]);
            channels = u16::from_le_bytes([data[pos + 2], data[pos + 3]]);
            sr = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]);
            bits_per_sample = u16::from_le_bytes([data[pos + 14], data[pos + 15]]);
            if audio_format == 0xFFFE && size >= 40 {
                // First 2 bytes of SubFormat GUID encode the underlying format tag (1=PCM, 3=IEEE float)
                audio_format = u16::from_le_bytes([data[pos + 24], data[pos + 25]]);
            }
        } else if id == b"data" {
            pcm = Some(&data[pos..pos + size]);
        }
        pos += size + (size & 1);
    }
    let raw = pcm.ok_or_else(|| "missing data chunk".to_string())?;
    if sr == 0 || channels == 0 || bits_per_sample == 0 {
        return Err("invalid WAV fmt chunk".into());
    }
    let ch = channels as usize;
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    let frame_bytes = ch.checked_mul(bytes_per_sample).ok_or("frame size overflow")?;
    if frame_bytes == 0 {
        return Err("zero frame size".into());
    }
    let n_frames = raw.len() / frame_bytes;
    let inv_ch = 1.0f32 / (ch as f32);
    let mut samples = Vec::with_capacity(n_frames);
    match (audio_format, bits_per_sample) {
        (1, 16) => {
            for frame in raw.chunks_exact(frame_bytes) {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = c * 2;
                    acc += i16::from_le_bytes([frame[o], frame[o + 1]]) as f32 / 32768.0;
                }
                samples.push(acc * inv_ch);
            }
        }
        (1, 32) => {
            for frame in raw.chunks_exact(frame_bytes) {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = c * 4;
                    acc += i32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]) as f32 / 2_147_483_648.0;
                }
                samples.push(acc * inv_ch);
            }
        }
        (3, 32) => {
            for frame in raw.chunks_exact(frame_bytes) {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = c * 4;
                    acc += f32::from_le_bytes([frame[o], frame[o + 1], frame[o + 2], frame[o + 3]]);
                }
                samples.push(acc * inv_ch);
            }
        }
        _ => return Err(format!("unsupported WAV format tag={audio_format} bits={bits_per_sample}")),
    }
    Ok((sr, samples))
}

fn gate_state_name(code: u8) -> &'static str {
    match code {
        0 => "idle",
        1 => "silent",
        2 => "chime_blank",
        3 => "attack_skip",
        4 => "tail_rearm",
        5 => "below_snr_acquire",
        6 => "below_snr_update",
        7 => "window_warming",
        8 => "nsdf_no_pitch",
        9 => "harmonic_rejected",
        10 => "smoother_warmup",
        11 => "decay_hold",
        12 => "locked_pitch",
        _ => "unknown",
    }
}

fn reject_reason_name(code: u8) -> &'static str {
    match code {
        0 => "none",
        1 => "below_noise_gate",
        2 => "chime_blank",
        3 => "attack_skip",
        4 => "tail_rearm_latched",
        5 => "below_snr_acquire",
        6 => "below_snr_update",
        7 => "window_warming",
        8 => "nsdf_no_pitch",
        9 => "harmonic_comb_or_hum",
        10 => "smoother_warmup",
        11 => "decay_frozen",
        12 => "decay_expired",
        _ => "unknown",
    }
}

fn opt_f32_json(v: f32) -> String {
    if v.is_finite() && v > 0.0 {
        format!("{v:.4}")
    } else {
        "null".to_string()
    }
}

fn rms_to_db_str(rms: f32) -> String {
    if rms <= 1e-5 {
        "-80.00".to_string()
    } else {
        format!("{:.2}", (20.0 * rms.log10()).clamp(-80.0, 0.0))
    }
}

fn string_label(idx: i32, midis: &[i32; 12], num_strings: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    if idx < 0 || idx as usize >= num_strings as usize {
        return "null".to_string();
    }
    let m = midis[idx as usize];
    let pc = m.rem_euclid(12) as usize;
    let oct = m.div_euclid(12) - 1;
    format!("\"{}{}\"", NAMES[pc], oct)
}

fn note_name_json(midi: i32, locked: bool) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    if !locked || midi <= 0 {
        return "\"\"".to_string();
    }
    let pc = midi.rem_euclid(12) as usize;
    let oct = midi.div_euclid(12) - 1;
    format!("\"{}{}\"", NAMES[pc], oct)
}

fn build_cfg(instrument_str: &str, material_str: &str, extended_guitar: bool, sound_enabled: bool, route_is_speaker: bool) -> RuntimeConfig {
    let instrument = match instrument_str {
        "bass" => 1,
        "ukulele" => 2,
        "chromatic" => 3,
        _ => 0,
    };
    let material = if material_str == "nylon" { 1 } else { 0 };
    let mut cfg = RuntimeConfig::default();
    cfg.instrument = instrument;
    cfg.string_material = material;
    cfg.sound_enabled = sound_enabled;
    cfg.route_is_speaker = route_is_speaker;
    if instrument == 1 {
        cfg.num_strings = 5;
        cfg.string_midis = [23, 28, 33, 38, 43, 0, 0, 0, 0, 0, 0, 0];
    } else if instrument == 2 {
        cfg.num_strings = 4;
        cfg.string_midis = [55, 60, 64, 69, 0, 0, 0, 0, 0, 0, 0, 0];
    } else if instrument == 0 && material == 0 && extended_guitar {
        // Golden corpus evaluates extended 8-string steel range (F#1 = MIDI 30 through E4 = 64)
        // plus 58 Hz detuned-string control.
        cfg.num_strings = 8;
        cfg.string_midis = [30, 35, 40, 45, 50, 55, 59, 64, 0, 0, 0, 0];
    }
    cfg
}

fn eval_wav(path: &str, instrument_str: &str, material_str: &str) {
    let (sr, samples) = read_wav_mono(path).unwrap_or_else(|e| {
        eprintln!("read_wav error: {e}");
        std::process::exit(1);
    });
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(build_cfg(instrument_str, material_str, true, false, true));

    let hop = ((sr as usize) / 50).max(256); // ~20 ms hop
    let mut locked_freqs: Vec<f64> = Vec::new();
    let mut first_lock_ms: Option<f64> = None;
    let mut pos = 0usize;
    while pos + hop <= samples.len() {
        let frame = pipe.process_block(&samples[pos..pos + hop], None);
        pos += hop;
        if frame.frequency_hz > 0.0 && frame.signal_state == 5 && !frame.decay_frozen {
            let t_ms = (pos as f64 / sr as f64) * 1000.0;
            if first_lock_ms.is_none() {
                first_lock_ms = Some(t_ms);
            }
            if t_ms >= 250.0 {
                locked_freqs.push(frame.frequency_hz as f64);
            }
        }
    }
    let any_lock = first_lock_ms.is_some();
    let lock_ms = first_lock_ms.unwrap_or(-1.0);
    let freqs_json: Vec<String> = locked_freqs.iter().map(|f| format!("{f:.4}")).collect();
    println!(
        "{{\"sample_rate_hz\":{sr},\"any_lock\":{any_lock},\"first_lock_ms\":{lock_ms:.2},\"freqs\":[{}]}}",
        freqs_json.join(",")
    );
}

fn replay_debug(args: &[String]) {
    let path = &args[0];
    let mut block_size: usize = 512;
    let mut instrument_str = "guitar";
    let mut material_str = "steel";
    let mut sound_enabled = false;
    let mut route_is_speaker = true;
    let mut extended_guitar = false;
    let mut custom_midis: Option<Vec<i32>> = None;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--block" if i + 1 < args.len() => {
                block_size = args[i + 1].parse().unwrap_or(512).max(64);
                i += 2;
            }
            "--instrument" if i + 1 < args.len() => {
                instrument_str = args[i + 1].as_str();
                i += 2;
            }
            "--material" if i + 1 < args.len() => {
                material_str = args[i + 1].as_str();
                i += 2;
            }
            "--custom-midis" if i + 1 < args.len() => {
                let parsed: Vec<i32> = args[i + 1]
                    .split(',')
                    .filter_map(|s| s.trim().parse::<i32>().ok())
                    .take(12)
                    .collect();
                if !parsed.is_empty() {
                    custom_midis = Some(parsed);
                }
                i += 2;
            }
            "--sound-enabled" => {
                sound_enabled = true;
                i += 1;
            }
            "--no-speaker" => {
                route_is_speaker = false;
                i += 1;
            }
            "--extended" => {
                extended_guitar = true;
                i += 1;
            }
            other => {
                eprintln!("unknown replay-debug option: {other}");
                std::process::exit(2);
            }
        }
    }

    let (sr, samples) = read_wav_mono(path).unwrap_or_else(|e| {
        eprintln!("read_wav error: {e}");
        std::process::exit(1);
    });
    let mut cfg = build_cfg(instrument_str, material_str, extended_guitar, sound_enabled, route_is_speaker);
    if let Some(midis) = custom_midis {
        cfg.num_strings = midis.len() as u8;
        cfg.string_midis = [0; 12];
        for (idx, m) in midis.into_iter().enumerate() {
            cfg.string_midis[idx] = m;
        }
    }
    let mut pipe = TonusPipeline::new(sr).unwrap();
    pipe.set_config(cfg);

    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut pos = 0usize;
    while pos + block_size <= samples.len() {
        let frame = pipe.process_block(&samples[pos..pos + block_size], None);
        pos += block_size;
        let dbg = pipe.debug_info();
        if dbg.hop_ran == 0 && !frame.chime_triggered {
            continue;
        }
        let t_s = pos as f64 / sr as f64;
        let locked = frame.signal_state == 5 && frame.frequency_hz > 0.0;
        let cents_json = if locked { format!("{:.2}", frame.cents) } else { "null".to_string() };
        let midi_json = if locked { format!("{}", frame.detected_midi) } else { "null".to_string() };
        writeln!(
            out,
            "{{\"t_s\":{t_s:.4},\"frame_idx\":{},\"sample_rate\":{sr},\"buffer_frames\":{block_size},\
             \"raw_hz\":{},\"smoothed_hz\":{},\"target_hz\":{},\"cents\":{cents_json},\
             \"confidence\":{:.4},\"raw_confidence\":{:.4},\
             \"rms_db\":{:.2},\"env_rms_db\":{},\"noise_floor_db\":{},\
             \"inharmonicity_b\":{:.6},\"detected_midi\":{midi_json},\
             \"note_name\":{},\"matched_string\":{},\
             \"signal_state\":{},\"gate_state\":\"{}\",\"reject_reason\":\"{}\",\
             \"direction\":{},\"is_in_tune\":{},\"chime_triggered\":{},\
             \"mic_blank_active\":{},\"decay_frozen\":{},\"hop_ran\":{},\
             \"h1_hz\":{},\"partial_spread_cents\":{:.2},\"flux\":{:.2},\
             \"best_score\":{:.2},\"n_harmonics\":{},\"chime_mask_active\":{},\"onset_fired\":{}}}",
            frame.frame_index,
            opt_f32_json(dbg.raw_hz),
            opt_f32_json(if locked { frame.frequency_hz } else { 0.0 }),
            opt_f32_json(if locked { frame.target_frequency_hz } else { 0.0 }),
            frame.confidence,
            dbg.raw_confidence,
            frame.db,
            rms_to_db_str(dbg.env_slow_rms),
            rms_to_db_str(dbg.noise_floor_rms),
            dbg.inharmonicity_b,
            note_name_json(frame.detected_midi, locked),
            string_label(frame.matched_string_index, &cfg.string_midis, cfg.num_strings),
            frame.signal_state,
            gate_state_name(dbg.gate_state),
            reject_reason_name(dbg.reject_reason),
            frame.direction,
            frame.in_tune,
            frame.chime_triggered,
            frame.mic_blank_active,
            frame.decay_frozen,
            dbg.hop_ran != 0,
            opt_f32_json(dbg.h1_hz),
            dbg.partial_spread_cents,
            dbg.flux,
            dbg.best_score,
            dbg.n_harmonics,
            dbg.chime_mask_active != 0,
            dbg.onset_fired != 0,
        ).unwrap();
    }
}

fn detect_hz_pcm16(path: &str, expected_hz: f64) {
    let (sr, samples) = read_wav_mono(path).unwrap_or_else(|e| {
        eprintln!("read_wav error: {e}");
        std::process::exit(1);
    });
    // Measure steady tail (120–600 ms) using tonus-dsp NsdfDetector directly so offline
    // bank packing tags exact root frequency for < ±0.2 cent playback pitch accuracy.
    let start = ((sr as f64) * 0.120).round() as usize;
    let end = ((sr as f64) * 0.600).round() as usize;
    let end = end.min(samples.len());
    let win_len = if sr >= 88_200 { 4096 } else { 4096 };
    if end <= start + 1024 {
        println!("{{\"detected_hz\":{expected_hz:.6},\"clarity\":0.0,\"samples\":0}}");
        return;
    }
    let min_f = (expected_hz * 0.85).max(30.0);
    let max_f = (expected_hz * 1.18).min(2000.0);
    let mut det = nsdf_oracle::NsdfDetector::new(win_len);
    let mut window = vec![0.0f32; win_len];
    let hop = ((sr as usize) / 50).max(256); // 20 ms
    let mut freqs: Vec<f64> = Vec::new();
    let mut clarities: Vec<f64> = Vec::new();
    let mut pos = start;
    while pos + win_len <= end {
        window.copy_from_slice(&samples[pos..pos + win_len]);
        if let Some((f, c)) = det.find_pitch_with_hint(&window, sr as f64, min_f, max_f, 0.70, Some(expected_hz)) {
            if f.is_finite() && (f / expected_hz).log2().abs() * 1200.0 < 80.0 {
                freqs.push(f);
                clarities.push(c);
            }
        }
        pos += hop;
    }
    // Fallback if clip tail is shorter than win_len (e.g. start + 4096 > end)
    if freqs.is_empty() && start + win_len <= samples.len() {
        window.copy_from_slice(&samples[start..start + win_len]);
        if let Some((f, c)) = det.find_pitch_with_hint(&window, sr as f64, min_f, max_f, 0.65, Some(expected_hz)) {
            freqs.push(f);
            clarities.push(c);
        }
    }
    let detected = if freqs.is_empty() {
        expected_hz
    } else {
        freqs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = freqs.len() / 2;
        if freqs.len() % 2 == 1 { freqs[mid] } else { 0.5 * (freqs[mid - 1] + freqs[mid]) }
    };
    let med_c = if clarities.is_empty() {
        0.0
    } else {
        clarities.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        clarities[clarities.len() / 2]
    };
    println!(
        "{{\"detected_hz\":{detected:.6},\"clarity\":{med_c:.4},\"samples\":{}}}",
        freqs.len()
    );
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

fn fmt_i8_slice(xs: &[i8]) -> String {
    let parts: Vec<String> = xs.iter().map(|v| v.to_string()).collect();
    format!("[{}]", parts.join(","))
}

fn fmt_u8_slice(xs: &[u8]) -> String {
    let parts: Vec<String> = xs.iter().map(|v| v.to_string()).collect();
    format!("[{}]", parts.join(","))
}

fn fmt_i32_slice(xs: &[i32]) -> String {
    let parts: Vec<String> = xs.iter().map(|v| v.to_string()).collect();
    format!("[{}]", parts.join(","))
}

fn dump_theory_ssot() {
    let instruments = [
        ChordInstrument::GuitarStandard,
        ChordInstrument::UkuleleHighG,
        ChordInstrument::UkuleleLowG,
    ];
    let mut out = String::with_capacity(256 * 1024);
    out.push_str("{\"instruments\":[");
    for (ii, inst) in instruments.iter().enumerate() {
        if ii > 0 { out.push(','); }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"code\":{},\"num_strings\":{},\"is_reentrant\":{},\"max_diagram_fret\":{},\"open_midis\":{}}}",
            inst.preset_id(),
            *inst as u8,
            inst.num_strings(),
            inst.is_reentrant(),
            inst.max_diagram_fret(),
            fmt_i32_slice(inst.open_midis())
        ));
    }
    out.push_str("],\"table_audit\":[");
    let audit = audit_table_expansions();
    for (ai, e) in audit.iter().enumerate() {
        if ai > 0 { out.push(','); }
        let n = e.num_strings as usize;
        out.push_str(&format!(
            "{{\"kind\":\"{}\",\"instrument\":\"{}\",\"root_pc\":{},\"quality\":{},\"bass_pc\":{},\"frets\":{},\"fingers\":{},\"valid\":{}}}",
            e.kind,
            e.instrument.preset_id(),
            e.root_pc,
            e.quality,
            e.bass_pc,
            fmt_i8_slice(&e.frets[..n]),
            fmt_u8_slice(&e.fingers[..n]),
            e.valid
        ));
    }
    out.push_str("],\"chord_library\":[");
    let mut first_v = true;
    for inst in instruments {
        for v in all_voicings_for(inst) {
            if !first_v { out.push(','); }
            first_v = false;
            let n = v.num_strings as usize;
            out.push_str(&format!(
                "{{\"instrument\":\"{}\",\"root_pc\":{},\"quality\":{},\"bass_pc\":{},\"style\":{},\"base_fret\":{},\"barre_fret\":{},\"barre_from\":{},\"barre_to\":{},\"primary_bass_string\":{},\"lowest_bass_string\":{},\"reentrant_bass_exact\":{},\"frets\":{},\"fingers\":{}}}",
                inst.preset_id(),
                v.root_pc,
                v.quality,
                v.bass_pc,
                v.style as u8,
                v.base_fret,
                v.barre_fret,
                v.barre_from_string,
                v.barre_to_string,
                v.primary_bass_string,
                v.lowest_bass_string,
                v.reentrant_bass_exact,
                fmt_i8_slice(&v.frets[..n]),
                fmt_u8_slice(&v.fingers[..n])
            ));
        }
    }
    out.push_str("],\"solver_samples\":[");
    let mut first_s = true;
    for inst in [ChordInstrument::GuitarStandard, ChordInstrument::UkuleleHighG] {
        for root in 0..12u8 {
            for q in 0..NUM_QUALITIES {
                for capo in [0u8, 2, 5] {
                    let vs = solve_chords(root, q, capo, 4, inst.open_midis(), 6);
                    for v in vs {
                        if !first_s { out.push(','); }
                        first_s = false;
                        let n = v.num_strings as usize;
                        out.push_str(&format!(
                            "{{\"instrument\":\"{}\",\"root_pc\":{},\"quality\":{},\"capo_fret\":{},\"base_fret\":{},\"barre_fret\":{},\"barre_from\":{},\"barre_to\":{},\"frets\":{},\"fingers\":{}}}",
                            inst.preset_id(),
                            root,
                            q,
                            capo,
                            v.base_fret,
                            v.barre_fret,
                            v.barre_from_string,
                            v.barre_to_string,
                            fmt_i8_slice(&v.frets[..n]),
                            fmt_u8_slice(&v.fingers[..n])
                        ));
                    }
                }
            }
        }
    }
    out.push_str("],\"patterns\":[");
    for (pi, p) in PATTERN_LIBRARY.iter().enumerate() {
        if pi > 0 { out.push(','); }
        out.push_str(&format!(
            "{{\"id\":\"{}\",\"title\":\"{}\",\"category\":{},\"genre\":{},\"difficulty\":{},\"time_sig_num\":{},\"time_sig_den\":{},\"compound_6_8\":{},\"bpm_ref\":{},\"subdivision\":{},\"default_bpm\":{},\"swing_bps\":{},\"step_count\":{},\"steps\":[",
            json_escape(p.id),
            json_escape(p.title),
            p.category as u8,
            p.genre as u8,
            p.difficulty,
            p.time_sig_num,
            p.time_sig_den,
            p.compound_6_8,
            p.bpm_ref,
            p.subdivision,
            p.default_bpm,
            p.swing_bps,
            p.step_count
        ));
        for (si, st) in p.steps.iter().enumerate() {
            if si > 0 { out.push(','); }
            let roles: Vec<u8> = st.roles.iter().take(st.role_count as usize).map(|r| *r as u8).collect();
            out.push_str(&format!(
                "{{\"action\":{},\"accent\":{},\"finger_mask\":{},\"target_mode\":{},\"roles\":{}}}",
                st.action as u8,
                st.accent,
                st.finger_mask,
                st.target_mode as u8,
                fmt_u8_slice(&roles)
            ));
        }
        out.push_str("]}");
    }
    out.push_str("],\"bundle\":");
    out.push_str(&progressions_and_presets_json());
    out.push('}');
    println!("{out}");
}

fn replay_crosstalk(args: &[String]) {
    let mut mode = "pluck";
    let mut ref_midi: i32 = 55; // G3
    let mut coupling_db: f64 = -12.0;
    let mut delay_ms: f64 = 8.0;
    let mut duration_s: f64 = 2.0;
    let mut sr: u32 = 48_000;
    let mut block_size: usize = 256;
    let mut override_midi: Option<i32> = None;
    let mut override_at_s: f64 = 0.5;
    let mut override_gain_db: f64 = 10.0;
    let mut route_is_speaker = true;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" if i + 1 < args.len() => { mode = args[i + 1].as_str(); i += 2; }
            "--midi" if i + 1 < args.len() => { ref_midi = args[i + 1].parse().unwrap_or(55); i += 2; }
            "--coupling-db" if i + 1 < args.len() => { coupling_db = args[i + 1].parse().unwrap_or(-12.0); i += 2; }
            "--delay-ms" if i + 1 < args.len() => { delay_ms = args[i + 1].parse().unwrap_or(8.0); i += 2; }
            "--duration-s" if i + 1 < args.len() => { duration_s = args[i + 1].parse().unwrap_or(2.0); i += 2; }
            "--sr" if i + 1 < args.len() => { sr = args[i + 1].parse().unwrap_or(48_000); i += 2; }
            "--block" if i + 1 < args.len() => { block_size = args[i + 1].parse().unwrap_or(256).max(64); i += 2; }
            "--override-midi" if i + 1 < args.len() => { override_midi = args[i + 1].parse().ok(); i += 2; }
            "--override-at-s" if i + 1 < args.len() => { override_at_s = args[i + 1].parse().unwrap_or(0.5); i += 2; }
            "--override-gain-db" if i + 1 < args.len() => { override_gain_db = args[i + 1].parse().unwrap_or(10.0); i += 2; }
            "--no-speaker" => { route_is_speaker = false; i += 1; }
            other => {
                eprintln!("unknown replay-crosstalk option: {other}");
                std::process::exit(2);
            }
        }
    }

    let mut pipe = TonusPipeline::new(sr).unwrap();
    let cfg = build_cfg("guitar", "steel", false, true, route_is_speaker);
    pipe.set_config(cfg);

    let ref_gain = 10.0_f64.powf(coupling_db / 20.0) as f32;
    let delay_frames = ((sr as f64 * delay_ms * 0.001).round() as usize).max(1);
    let step = block_size.min(delay_frames).max(1);
    let mut delay_buf = vec![0.0_f32; delay_frames + step * 2];
    let mut write_idx = 0usize;
    let mut read_idx = delay_buf.len() - delay_frames;
    let mut synth_out = vec![0.0_f32; step];
    let mut mic_in = vec![0.0_f32; step];

    let total_frames = (sr as f64 * duration_s).round() as usize;
    let mut pos = 0usize;
    let mut triggered = false;
    let mut ref_rms_peak = 0.0_f32;
    let mut hops = 0usize;
    let mut locked_hops = 0usize;
    let mut self_chimes = 0usize;
    let mut override_first_lock_ms: Option<f64> = None;
    let mut override_errs_sq = 0.0_f64;
    let mut override_err_n = 0usize;
    let mut override_oct_errs = 0usize;
    let override_hz = override_midi.map(|m| tonus_theory::pitch::midi_to_freq_hz(m, 440_000, tonus_theory::pitch::Temperament::Equal));
    let mut lp_state = 0.0_f32;

    while pos + step <= total_frames {
        let t_s = pos as f64 / sr as f64;
        if !triggered && t_s >= 0.08 {
            triggered = true;
            match mode {
                "chord" => pipe.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.9, 18.0, 0, true),
                "metro" => {
                    let mut mcfg = tonus_dsp::metronome::MetroConfig::default();
                    mcfg.bpm_milli = 120_000;
                    pipe.configure_metro(mcfg);
                    pipe.metro_transport(0);
                }
                _ => pipe.trigger_pluck_midi(ref_midi, 0, 0.9),
            }
        }

        // Feed delayed + softly low-passed previous speaker output into mic_in (simulates room bleed).
        for n in 0..step {
            let delayed = delay_buf[read_idx];
            read_idx = (read_idx + 1) % delay_buf.len();
            lp_state += 0.35 * (delayed - lp_state);
            let mut s = lp_state * ref_gain;
            if let (Some(ohz), true) = (override_hz, t_s + (n as f64 / sr as f64) >= override_at_s) {
                let dt = (pos + n) as f64 / sr as f64 - override_at_s;
                let atk = (dt / 0.005).min(1.0);
                let dec = (-dt * 0.45).exp();
                let target_amp = (ref_rms_peak.max(0.08) * ref_gain * 10.0_f32.powf(override_gain_db as f32 / 20.0)).min(0.45);
                let tp = 2.0 * std::f64::consts::PI * dt * ohz;
                s += (target_amp as f64 * atk * dec * (0.65 * tp.sin() + 0.9 * (2.0 * tp).sin() + 0.5 * (3.0 * tp).sin() + 0.25 * (4.0 * tp).sin())) as f32;
            }
            mic_in[n] = s.clamp(-1.0, 1.0);
        }

        let frame = pipe.process_block(&mic_in, Some(&mut synth_out));
        let mut blk_sq = 0.0_f32;
        for &y in &synth_out {
            blk_sq += y * y;
            delay_buf[write_idx] = y;
            write_idx = (write_idx + 1) % delay_buf.len();
        }
        let blk_rms = (blk_sq / step as f32).sqrt();
        if blk_rms > ref_rms_peak {
            ref_rms_peak = blk_rms;
        }
        pos += step;
        let dbg = pipe.debug_info();
        let cur_t_s = pos as f64 / sr as f64;
        if frame.chime_triggered
            && override_hz.map_or(true, |ohz| cur_t_s < override_at_s || (frame.frequency_hz as f64 - ohz).abs() > 10.0)
        {
            self_chimes += 1;
        }
        if dbg.hop_ran == 0 {
            continue;
        }
        hops += 1;
        if frame.signal_state == 5 && frame.frequency_hz > 0.0 {
            if let Some(ohz) = override_hz {
                if cur_t_s >= override_at_s {
                    let err_c = 1200.0 * ((frame.frequency_hz as f64) / ohz).log2();
                    if override_first_lock_ms.is_none() && err_c.abs() < 100.0 {
                        override_first_lock_ms = Some((cur_t_s - override_at_s) * 1000.0);
                    }
                    if cur_t_s >= override_at_s + 0.25 && !frame.decay_frozen {
                        override_errs_sq += err_c * err_c;
                        override_err_n += 1;
                        if err_c.abs() > 600.0 {
                            override_oct_errs += 1;
                        }
                    }
                } else {
                    locked_hops += 1;
                }
            } else {
                locked_hops += 1;
            }
        }
    }

    let rmse_str = if override_err_n > 0 {
        format!("{:.4}", (override_errs_sq / override_err_n as f64).sqrt())
    } else {
        "null".to_string()
    };
    let ov_ms_str = match override_first_lock_ms {
        Some(ms) => format!("{ms:.2}"),
        None => "null".to_string(),
    };
    println!(
        "{{\"mode\":\"{mode}\",\"ref_midi\":{ref_midi},\"coupling_db\":{coupling_db},\"delay_ms\":{delay_ms},\
         \"hops\":{hops},\"false_locked_hops\":{locked_hops},\"self_chimes\":{self_chimes},\
         \"override_first_lock_ms\":{ov_ms_str},\"override_rmse_cents\":{rmse_str},\
         \"override_oct_errs\":{override_oct_errs},\"override_samples\":{override_err_n}}}"
    );
}

fn bench_cpu(args: &[String]) {
    let mut blocks: usize = 10_000;
    let mut block_size: usize = 256;
    let mut sr: u32 = 48_000;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--blocks" if i + 1 < args.len() => { blocks = args[i + 1].parse().unwrap_or(10_000).max(100); i += 2; }
            "--block" if i + 1 < args.len() => { block_size = args[i + 1].parse().unwrap_or(256).max(64); i += 2; }
            "--sr" if i + 1 < args.len() => { sr = args[i + 1].parse().unwrap_or(48_000); i += 2; }
            other => {
                eprintln!("unknown bench-cpu option: {other}");
                std::process::exit(2);
            }
        }
    }

    let audio_s = (blocks * block_size) as f64 / sr as f64;
    // Generate continuous phase-coherent 110 Hz A2 across all blocks (avoid 187.5 Hz block repeat).
    let mut mic_all = vec![0.0_f32; blocks * block_size];
    let mut out = vec![0.0_f32; block_size];
    let mut phase = 0.0_f64;
    for s in mic_all.iter_mut() {
        *s = (0.3 * (2.0 * std::f64::consts::PI * phase).sin()
            + 0.2 * (4.0 * std::f64::consts::PI * phase).sin()) as f32;
        phase = (phase + 110.0 / sr as f64) % 1.0;
    }

    // 1. Pitch-only (no synth output, no metro/trainer running)
    let mut p_pitch = TonusPipeline::new(sr).unwrap();
    p_pitch.set_config(RuntimeConfig::default());
    let _ = p_pitch.process_block(&mic_all[..block_size], None);
    let t0 = std::time::Instant::now();
    let mut sink = 0.0_f32;
    for b in 0..blocks {
        let f = p_pitch.process_block(&mic_all[b * block_size..(b + 1) * block_size], None);
        sink += f.frequency_hz;
    }
    let pitch_wall_s = t0.elapsed().as_secs_f64();

    // 2. Synth + metro + chord only (no mic DSP)
    let mut p_synth = TonusPipeline::new(sr).unwrap();
    p_synth.set_config(RuntimeConfig::default());
    p_synth.metro_transport(0);
    p_synth.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.88, 18.0, 0, true);
    let t1 = std::time::Instant::now();
    for b in 0..blocks {
        if b % 200 == 199 {
            p_synth.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.88, 18.0, 0, true);
        }
        let f = p_synth.process_synth_only(block_size, Some(&mut out));
        sink += out[0] + f.frequency_hz;
    }
    let synth_wall_s = t1.elapsed().as_secs_f64();

    // 3. Combined pitch + synth + metro + chord
    let mut p_both = TonusPipeline::new(sr).unwrap();
    p_both.set_config(RuntimeConfig::default());
    p_both.metro_transport(0);
    p_both.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.88, 18.0, 0, true);
    let t2 = std::time::Instant::now();
    for b in 0..blocks {
        if b % 200 == 199 {
            p_both.trigger_chord(&[40, 45, 50, 55, 59, 64], 0, 0.88, 18.0, 0, true);
        }
        let f = p_both.process_block(&mic_all[b * block_size..(b + 1) * block_size], Some(&mut out));
        sink += out[0] + f.frequency_hz;
    }
    let combined_wall_s = t2.elapsed().as_secs_f64();

    // 4. Bass-band pitch-only (decimated ~12 kHz ring)
    let mut p_bass = TonusPipeline::new(sr).unwrap();
    let bcfg = build_cfg("bass", "steel", false, false, true);
    p_bass.set_config(bcfg);
    let _ = p_bass.process_block(&mic_all[..block_size], None);
    let t3 = std::time::Instant::now();
    for b in 0..blocks {
        let f = p_bass.process_block(&mic_all[b * block_size..(b + 1) * block_size], None);
        sink += f.frequency_hz;
    }
    let bass_wall_s = t3.elapsed().as_secs_f64();

    std::hint::black_box(sink);
    println!(
        "{{\"sr\":{sr},\"block\":{block_size},\"blocks\":{blocks},\"audio_s\":{audio_s:.3},\
         \"pitch_only_wall_s\":{pitch_wall_s:.4},\"pitch_only_rt_ratio\":{:.4},\
         \"bass_only_wall_s\":{bass_wall_s:.4},\"bass_only_rt_ratio\":{:.4},\
         \"synth_only_wall_s\":{synth_wall_s:.4},\"synth_only_rt_ratio\":{:.4},\
         \"combined_wall_s\":{combined_wall_s:.4},\"combined_rt_ratio\":{:.4}}}",
        pitch_wall_s / audio_s,
        bass_wall_s / audio_s,
        synth_wall_s / audio_s,
        combined_wall_s / audio_s,
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: tonus-cli <replay-metronome-clock|replay-music-theory|dump-theory-ssot|eval-wav|replay-debug|replay-crosstalk|bench-cpu|detect-hz ...>");
        std::process::exit(2);
    }
    match args[1].as_str() {
        "replay-metronome-clock" => replay_metronome_clock(),
        "replay-music-theory" => replay_music_theory(),
        "dump-theory-ssot" => dump_theory_ssot(),
        "eval-wav" if args.len() == 5 => eval_wav(&args[2], &args[3], &args[4]),
        "replay-debug" if args.len() >= 3 => replay_debug(&args[2..]),
        "replay-crosstalk" => replay_crosstalk(&args[2..]),
        "bench-cpu" => bench_cpu(&args[2..]),
        "detect-hz" if args.len() == 4 => {
            let hz: f64 = args[3].parse().unwrap_or(0.0);
            detect_hz_pcm16(&args[2], hz);
        }
        other => {
            eprintln!("unknown subcommand: {other}");
            std::process::exit(2);
        }
    }
}
