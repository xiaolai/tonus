//! Panic-fenced C-ABI boundary matching `bindings/include/tonus.h` verbatim.

#![allow(unsafe_code)]

use std::cell::UnsafeCell;
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_float};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::slice;
use std::sync::atomic::{fence as atomic_fence, AtomicBool, AtomicU64, AtomicU8, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tonus_dsp::metronome::{MetroAdvancedConfig, MetroConfig};
use tonus_dsp::pipeline::{CapoEstimate, RuntimeConfig, TonusPipeline, TunerDebugInfo, MAX_STRINGS};
use tonus_dsp::sequencer::{TrainerChordSlot, TrainerConfig, TrainerFrame, MAX_TRAINER_SLOTS};
use tonus_dsp::synth_bank::SampleBank;
use tonus_store::schema::{migrate_json_str, StoreError};
use tonus_theory::chord_library::{
    query_chords as query_lib_chords, ChordInstrument, MAX_LIB_STRINGS,
};
use tonus_theory::chords::{solve_chords, MAX_CHORD_STRINGS};
use tonus_theory::pattern_library::{get_pattern, PATTERN_LIBRARY};
use tonus_theory::progressions::progressions_and_presets_json;
use tonus_theory::spelling::spell_note;

pub const TONUS_ABI_VERSION: u32 = 1;

// Retain all 7 `tonus-app` `cabi-bytes` v1 symbols inside `libtonus_ffi`.
#[used]
static _SPINA_RETAIN_ABI: extern "C" fn() -> u32 = tonus_app::spina_kernel_abi_version;
#[used]
static _SPINA_RETAIN_OPEN: extern "C" fn(*const u8, usize, *mut *mut tonus_app::SpinaKernelHandle, *mut tonus_app::SpinaBuf) -> i32 = tonus_app::spina_kernel_open;
#[used]
static _SPINA_RETAIN_DISPATCH: extern "C" fn(*mut tonus_app::SpinaKernelHandle, *const u8, usize, *mut tonus_app::SpinaBuf) -> i32 = tonus_app::spina_kernel_dispatch;
#[used]
static _SPINA_RETAIN_SNAPSHOT: extern "C" fn(*mut tonus_app::SpinaKernelHandle, *mut tonus_app::SpinaBuf) -> i32 = tonus_app::spina_kernel_snapshot;
#[used]
static _SPINA_RETAIN_POLL: extern "C" fn(*mut tonus_app::SpinaKernelHandle, u32, *mut tonus_app::SpinaBuf) -> i32 = tonus_app::spina_kernel_poll_effects;
#[used]
static _SPINA_RETAIN_CLOSE: extern "C" fn(*mut tonus_app::SpinaKernelHandle) = tonus_app::spina_kernel_close;
#[used]
static _SPINA_RETAIN_FREE: extern "C" fn(tonus_app::SpinaBuf) = tonus_app::spina_buf_free;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TonusStatus {
    TonusOk = 0,
    TonusErrNullPtr = 1,
    TonusErrInvalidArg = 2,
    TonusErrUnsupportedSampleRate = 3,
    TonusErrBufferTooSmall = 4,
    TonusErrSchemaInvalid = 5,
    TonusErrSchemaUnsupported = 6,
    TonusErrQueueFull = 7,
    TonusErrInternalPanic = 255,
}

const CMD_RING_CAP: usize = 256;
const MAX_DRAIN_PER_BLOCK: usize = CMD_RING_CAP;
const RETIRED_BANK_CAP: usize = 16;

struct QueuedCommand {
    seq: u64,
    cmd: EngineCommand,
}

#[inline]
fn pack_urgent_cmd(seq: u64, cmd: u8) -> u64 {
    (seq << 2) | ((cmd as u64) & 0x3)
}

#[inline]
fn unpack_urgent_cmd(packed: u64) -> (u64, u8) {
    (packed >> 2, (packed & 0x3) as u8)
}

#[repr(align(64))]
struct CachePadded<T>(T);

/// Bounded lock-free single-producer, single-consumer ring buffer.
/// Producer calls `push` (serialized by `control_mu` on control threads);
/// consumer calls `pop` exclusively on the single audio render thread.
struct SpscQueue<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    cap: usize,
    mask: usize,
    head: CachePadded<AtomicUsize>,
    tail: CachePadded<AtomicUsize>,
}

// Safety: SPSC discipline is enforced by `TonusEngine` (`control_mu` for producers,
// `render_in_use` for the sole consumer). Values are moved across threads via Acquire/Release.
unsafe impl<T: Send> Send for SpscQueue<T> {}
unsafe impl<T: Send> Sync for SpscQueue<T> {}

impl<T> SpscQueue<T> {
    fn new(cap: usize) -> Self {
        debug_assert!(cap.is_power_of_two() && cap >= 2);
        let mut v = Vec::with_capacity(cap);
        for _ in 0..cap {
            v.push(UnsafeCell::new(MaybeUninit::uninit()));
        }
        Self {
            slots: v.into_boxed_slice(),
            cap,
            mask: cap - 1,
            head: CachePadded(AtomicUsize::new(0)),
            tail: CachePadded(AtomicUsize::new(0)),
        }
    }

    fn push(&self, value: T) -> Result<(), T> {
        let t = self.tail.0.load(Ordering::Relaxed);
        let h = self.head.0.load(Ordering::Acquire);
        if t.wrapping_sub(h) >= self.cap {
            return Err(value);
        }
        let idx = t & self.mask;
        // Safety: producer exclusively owns slots in `[tail, head + cap)`.
        unsafe {
            (*self.slots[idx].get()).write(value);
        }
        self.tail.0.store(t.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    fn pop(&self) -> Option<T> {
        let h = self.head.0.load(Ordering::Relaxed);
        let t = self.tail.0.load(Ordering::Acquire);
        if h == t {
            return None;
        }
        let idx = h & self.mask;
        // Safety: consumer exclusively owns slots in `[head, tail)`.
        let value = unsafe { (*self.slots[idx].get()).assume_init_read() };
        self.head.0.store(h.wrapping_add(1), Ordering::Release);
        Some(value)
    }
}

impl<T> Drop for SpscQueue<T> {
    fn drop(&mut self) {
        let mut h = *self.head.0.get_mut();
        let t = *self.tail.0.get_mut();
        while h != t {
            let idx = h & self.mask;
            // Safety: `&mut self` proves exclusive teardown access; slots in `[h, t)` are initialized.
            unsafe {
                (*self.slots[idx].get()).assume_init_drop();
            }
            h = h.wrapping_add(1);
        }
    }
}

/// Data-race-free seqlock snapshot backed exclusively by `AtomicU32` words
/// (no torn reads, no non-atomic aliasing UB under TSan/Miri, wait-free writer).
struct AtomicSnapshot<const WORDS: usize> {
    seq: AtomicUsize,
    words: [AtomicU32; WORDS],
}

impl<const WORDS: usize> AtomicSnapshot<WORDS> {
    fn new(initial: [u32; WORDS]) -> Self {
        Self {
            seq: AtomicUsize::new(0),
            words: std::array::from_fn(|i| AtomicU32::new(initial[i])),
        }
    }

    fn write(&self, values: [u32; WORDS]) {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        atomic_fence(Ordering::Release);
        for (slot, val) in self.words.iter().zip(values.iter()) {
            slot.store(*val, Ordering::Relaxed);
        }
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }

    fn read(&self) -> [u32; WORDS] {
        loop {
            let s1 = self.seq.load(Ordering::Acquire);
            if (s1 & 1) != 0 {
                std::hint::spin_loop();
                continue;
            }
            let mut out = [0u32; WORDS];
            for (dst, slot) in out.iter_mut().zip(self.words.iter()) {
                *dst = slot.load(Ordering::Relaxed);
            }
            atomic_fence(Ordering::Acquire);
            let s2 = self.seq.load(Ordering::Relaxed);
            if s1 == s2 {
                return out;
            }
            std::hint::spin_loop();
        }
    }
}

fn pack_debug_info(d: TunerDebugInfo) -> [u32; 8] {
    let flags = (d.gate_state as u32)
        | ((d.reject_reason as u32) << 8)
        | ((d.hop_ran as u32) << 16);
    [
        d.raw_hz.to_bits(),
        d.smoothed_hz.to_bits(),
        d.raw_confidence.to_bits(),
        d.env_fast_rms.to_bits(),
        d.env_slow_rms.to_bits(),
        d.noise_floor_rms.to_bits(),
        d.inharmonicity_b.to_bits(),
        flags,
    ]
}

fn unpack_debug_info(w: [u32; 8]) -> TonusDebugInfo {
    TonusDebugInfo {
        raw_hz: f32::from_bits(w[0]),
        smoothed_hz: f32::from_bits(w[1]),
        raw_confidence: f32::from_bits(w[2]),
        env_fast_rms: f32::from_bits(w[3]),
        env_slow_rms: f32::from_bits(w[4]),
        noise_floor_rms: f32::from_bits(w[5]),
        inharmonicity_b: f32::from_bits(w[6]),
        gate_state: (w[7] & 0xFF) as u8,
        reject_reason: ((w[7] >> 8) & 0xFF) as u8,
        hop_ran: ((w[7] >> 16) & 0xFF) as u8,
        _pad0: 0,
    }
}

fn pack_trainer_frame(tf: TrainerFrame) -> [u32; 8] {
    let w0 = (tf.playing as u32)
        | ((tf.in_count_in as u32) << 8)
        | ((tf.count_in_beats_left as u32) << 16)
        | ((tf.active_chord_slot as u32) << 24);
    let w1 = (tf.next_chord_slot as u32)
        | ((tf.beats_until_change as u32) << 8)
        | ((tf.active_finger_mask as u32) << 16)
        | ((tf.active_action as u32) << 24);
    let w2 = (tf.active_step as u16 as u32)
        | ((tf.plucked_string_mask as u32) << 16)
        | ((tf.mic_match_score_q8 as u32) << 24);
    let p = tf.string_pulse_q8;
    [
        w0,
        w1,
        w2,
        tf.practice_bar,
        tf.current_bpm_milli,
        (tf.last_onset_err_ms as u16 as u32) | ((tf.paused as u32) << 16),
        u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
        u32::from_le_bytes([p[4], p[5], p[6], p[7]]),
    ]
}

fn unpack_trainer_frame(w: [u32; 8]) -> TonusTrainerFrame {
    let p_lo = w[6].to_le_bytes();
    let p_hi = w[7].to_le_bytes();
    TonusTrainerFrame {
        playing: (w[0] & 0xFF) as u8,
        in_count_in: ((w[0] >> 8) & 0xFF) as u8,
        count_in_beats_left: ((w[0] >> 16) & 0xFF) as u8,
        active_chord_slot: ((w[0] >> 24) & 0xFF) as u8,
        next_chord_slot: (w[1] & 0xFF) as u8,
        beats_until_change: ((w[1] >> 8) & 0xFF) as u8,
        active_finger_mask: ((w[1] >> 16) & 0xFF) as u8,
        active_action: ((w[1] >> 24) & 0xFF) as u8,
        active_step: (w[2] & 0xFFFF) as u16 as i16,
        plucked_string_mask: ((w[2] >> 16) & 0xFF) as u8,
        mic_match_score_q8: ((w[2] >> 24) & 0xFF) as u8,
        practice_bar: w[3],
        current_bpm_milli: w[4],
        last_onset_err_ms: (w[5] & 0xFFFF) as u16 as i16,
        paused: ((w[5] >> 16) & 0xFF) as u8,
        _pad0: 0,
        string_pulse_q8: [
            p_lo[0], p_lo[1], p_lo[2], p_lo[3],
            p_hi[0], p_hi[1], p_hi[2], p_hi[3],
        ],
    }
}

fn pack_capo_estimate(e: CapoEstimate) -> [u32; 5] {
    let w0 = (e.state as u32)
        | ((e.estimated_capo as u32) << 8)
        | ((e.runner_up_capo as u32) << 16)
        | ((e.matched_count as u32) << 24);
    let w1 = (e.unmatched_count as u32)
        | ((e.observation_count as u32) << 8)
        | ((e.active_mode as u32) << 16);
    let w4 = (e.matched_string_mask as u32)
        | ((e.distinguishing_string_mask as u32) << 16);
    [w0, w1, e.huber_mean_cc, e.margin as u32, w4]
}

fn unpack_capo_estimate(w: [u32; 5]) -> TonusCapoEstimate {
    TonusCapoEstimate {
        state: (w[0] & 0xFF) as u8,
        estimated_capo: ((w[0] >> 8) & 0xFF) as u8,
        runner_up_capo: ((w[0] >> 16) & 0xFF) as u8,
        matched_count: ((w[0] >> 24) & 0xFF) as u8,
        unmatched_count: (w[1] & 0xFF) as u8,
        observation_count: ((w[1] >> 8) & 0xFF) as u8,
        active_mode: ((w[1] >> 16) & 0xFF) as u8,
        _pad0: 0,
        huber_mean_cc: w[2],
        margin: w[3] as i32,
        matched_string_mask: (w[4] & 0xFFFF) as u16,
        distinguishing_string_mask: ((w[4] >> 16) & 0xFFFF) as u16,
    }
}

enum EngineCommand {
    SetConfig(RuntimeConfig),
    SetCapoDetectMode(bool),
    ResetCapo,
    SetMix { guitar_gain: f32, metro_gain: f32, chime_gain: f32 },
    TriggerPluckMidi { midi: i32, material: u8, velocity: f32 },
    TriggerPluckHz { freq_hz: f64, material: u8 },
    TriggerChuck,
    LoadSampleBank(Arc<SampleBank>),
    TriggerChord {
        midis: [i32; 12],
        len: u8,
        direction: u8,
        velocity: f32,
        spread_ms: f32,
        material: u8,
        damp_prev: bool,
    },
    StopStrings { fade_ms: f32 },
    TriggerStringPluck { midi: i32, string_index: i8, velocity: f32, material: u8 },
    ConfigureMetro(MetroConfig),
    ConfigureMetroAdvanced(MetroAdvancedConfig),
    MetroTransport(u8),
    ConfigureTrainer(TrainerConfig),
    TrainerTransport(u8),
}

struct ControlState {
    next_seq: u64,
    trainer_mode: u8,
    banks_enqueued: usize,
    banks_retired_popped: usize,
}

/// Single-writer audio engine handle.
///
/// Ownership invariants:
/// - `pipeline` is accessed exclusively on the single render thread guarded by `render_in_use`.
/// - Control setters serialize exclusively under `control_mu` (never touched by the render thread)
///   and push bounded `QueuedCommand` values into `commands`.
/// - Priority `STOP`/`RESET` transport commands latch into dedicated atomic slots when `commands`
///   is saturated so Stop can never be dropped.
/// - Replaced `SampleBank` `Arc`s are returned via `retired_banks` to the control thread so no
///   deallocation ever executes on the render thread.
/// - Readback APIs observe atomic snapshots without touching `pipeline`.
pub struct TonusEngine {
    pipeline: UnsafeCell<TonusPipeline>,
    max_block_frames: usize,
    render_in_use: AtomicBool,
    commands: SpscQueue<QueuedCommand>,
    retired_banks: SpscQueue<Arc<SampleBank>>,
    banks_processed: AtomicUsize,
    banks_retired_pushed: AtomicUsize,
    control_mu: Mutex<ControlState>,
    sample_bank_mask: AtomicU8,
    has_rendered: AtomicBool,
    /// Pre-first-render transport state override: 0=none, 1=stopped, 2=playing, 3=paused.
    pending_trainer_playing: AtomicU8,
    /// Lock-free priority Stop/Reset slots packed as `(seq << 2) | cmd` (0 = empty).
    urgent_metro_cmd: AtomicU64,
    urgent_trainer_cmd: AtomicU64,
    /// Last transport command sequence applied on the sole render thread.
    last_metro_cmd_seq: AtomicU64,
    last_trainer_cmd_seq: AtomicU64,
    dropped_commands: AtomicU64,
    debug_snap: AtomicSnapshot<8>,
    trainer_snap: AtomicSnapshot<8>,
    capo_snap: AtomicSnapshot<5>,
}

// Safety: see ownership invariants documented on `TonusEngine`.
unsafe impl Send for TonusEngine {}
unsafe impl Sync for TonusEngine {}

struct RenderGuard<'a>(&'a AtomicBool);
impl Drop for RenderGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl TonusEngine {
    fn alloc_seq(ctrl: &mut ControlState) -> u64 {
        ctrl.next_seq = ctrl.next_seq.wrapping_add(1).max(1);
        ctrl.next_seq
    }

    fn enqueue(&self, cmd: EngineCommand) -> TonusStatus {
        let mut ctrl = self.control_mu.lock().unwrap_or_else(|e| e.into_inner());
        while self.retired_banks.pop().is_some() {
            ctrl.banks_retired_popped = ctrl.banks_retired_popped.saturating_add(1);
        }
        let next_trainer_mode = match &cmd {
            EngineCommand::ConfigureTrainer(cfg) => Some(cfg.mode),
            _ => None,
        };
        let next_trainer_transport = match &cmd {
            EngineCommand::TrainerTransport(c) => Some(*c),
            _ => None,
        };
        let urgent_metro = match &cmd {
            EngineCommand::MetroTransport(c @ (1 | 2)) => Some(*c),
            _ => None,
        };
        let urgent_trainer = match &cmd {
            EngineCommand::TrainerTransport(c @ (1 | 2)) => Some(*c),
            _ => None,
        };
        let seq = Self::alloc_seq(&mut ctrl);
        if self.commands.push(QueuedCommand { seq, cmd }).is_err() {
            if let Some(mcmd) = urgent_metro {
                self.urgent_metro_cmd.store(pack_urgent_cmd(seq, mcmd), Ordering::Release);
                return TonusStatus::TonusOk;
            }
            if let Some(tcmd) = urgent_trainer {
                self.urgent_trainer_cmd.store(pack_urgent_cmd(seq, tcmd), Ordering::Release);
                if !self.has_rendered.load(Ordering::Acquire) {
                    self.pending_trainer_playing.store(1, Ordering::Release);
                }
                return TonusStatus::TonusOk;
            }
            self.dropped_commands.fetch_add(1, Ordering::Relaxed);
            return TonusStatus::TonusErrQueueFull;
        }
        if !self.has_rendered.load(Ordering::Acquire) {
            if let Some(mode) = next_trainer_mode {
                ctrl.trainer_mode = mode;
                if mode == 0 {
                    self.pending_trainer_playing.store(1, Ordering::Release);
                }
            }
            if let Some(tcmd) = next_trainer_transport {
                match tcmd {
                    0 if ctrl.trainer_mode != 0 => {
                        self.pending_trainer_playing.store(2, Ordering::Release);
                    }
                    1 | 2 => {
                        self.pending_trainer_playing.store(1, Ordering::Release);
                    }
                    3 if self.pending_trainer_playing.load(Ordering::Relaxed) == 2 => {
                        self.pending_trainer_playing.store(3, Ordering::Release);
                    }
                    4 if self.pending_trainer_playing.load(Ordering::Relaxed) == 3 => {
                        self.pending_trainer_playing.store(2, Ordering::Release);
                    }
                    _ => {}
                }
            }
        } else if let Some(mode) = next_trainer_mode {
            ctrl.trainer_mode = mode;
        }
        TonusStatus::TonusOk
    }

    fn enqueue_sample_bank(&self, bank: Arc<SampleBank>) -> TonusStatus {
        let material = bank.material.min(1);
        let mut ctrl = self.control_mu.lock().unwrap_or_else(|e| e.into_inner());
        while self.retired_banks.pop().is_some() {
            ctrl.banks_retired_popped = ctrl.banks_retired_popped.saturating_add(1);
        }
        // Guarantee room in `retired_banks` so render thread never drops or leaks an `Arc`.
        let in_flight = ctrl.banks_enqueued.saturating_sub(self.banks_processed.load(Ordering::Acquire));
        let unpopped = self.banks_retired_pushed.load(Ordering::Acquire).saturating_sub(ctrl.banks_retired_popped);
        if in_flight.saturating_add(unpopped) >= RETIRED_BANK_CAP {
            self.dropped_commands.fetch_add(1, Ordering::Relaxed);
            return TonusStatus::TonusErrQueueFull;
        }
        let seq = Self::alloc_seq(&mut ctrl);
        if self.commands.push(QueuedCommand { seq, cmd: EngineCommand::LoadSampleBank(bank) }).is_err() {
            self.dropped_commands.fetch_add(1, Ordering::Relaxed);
            return TonusStatus::TonusErrQueueFull;
        }
        ctrl.banks_enqueued = ctrl.banks_enqueued.saturating_add(1);
        self.sample_bank_mask.fetch_or(1u8 << material, Ordering::Release);
        TonusStatus::TonusOk
    }

    fn apply_command(&self, pipeline: &mut TonusPipeline, seq: u64, cmd: EngineCommand) {
        match cmd {
            EngineCommand::SetConfig(cfg) => pipeline.set_config(cfg),
            EngineCommand::SetCapoDetectMode(enabled) => pipeline.set_capo_detect_mode(enabled),
            EngineCommand::ResetCapo => pipeline.reset_capo_detector(),
            EngineCommand::SetMix { guitar_gain, metro_gain, chime_gain } => {
                pipeline.set_mix(guitar_gain, metro_gain, chime_gain);
            }
            EngineCommand::TriggerPluckMidi { midi, material, velocity } => {
                pipeline.trigger_pluck_midi(midi, material, velocity);
            }
            EngineCommand::TriggerPluckHz { freq_hz, material } => {
                pipeline.trigger_pluck(freq_hz, material);
            }
            EngineCommand::TriggerChuck => pipeline.trigger_chuck(),
            EngineCommand::LoadSampleBank(bank) => {
                let material = bank.material.min(1);
                if let Some(old) = pipeline.replace_sample_bank(bank) {
                    if let Err(unreturned) = self.retired_banks.push(old) {
                        // Unreachable under `in_flight + unpopped < RETIRED_BANK_CAP`; avoid RT dealloc.
                        debug_assert!(false, "retired_banks ring unexpectedly full");
                        std::mem::forget(unreturned);
                    } else {
                        self.banks_retired_pushed.fetch_add(1, Ordering::Release);
                    }
                }
                self.sample_bank_mask.fetch_or(1u8 << material, Ordering::Release);
                self.banks_processed.fetch_add(1, Ordering::Release);
            }
            EngineCommand::TriggerChord {
                midis,
                len,
                direction,
                velocity,
                spread_ms,
                material,
                damp_prev,
            } => {
                pipeline.trigger_chord(
                    &midis[..len as usize],
                    direction,
                    velocity,
                    spread_ms,
                    material,
                    damp_prev,
                );
            }
            EngineCommand::StopStrings { fade_ms } => pipeline.stop_strings(fade_ms),
            EngineCommand::TriggerStringPluck { midi, string_index, velocity, material } => {
                pipeline.trigger_string_pluck(midi, string_index, material, velocity);
            }
            EngineCommand::ConfigureMetro(cfg) => pipeline.configure_metro(cfg),
            EngineCommand::ConfigureMetroAdvanced(cfg) => pipeline.configure_metro_advanced(cfg),
            EngineCommand::MetroTransport(cmd) => {
                if cmd <= 2 {
                    self.last_metro_cmd_seq.store(seq, Ordering::Relaxed);
                }
                pipeline.metro_transport(cmd);
            }
            EngineCommand::ConfigureTrainer(cfg) => pipeline.configure_trainer(cfg),
            EngineCommand::TrainerTransport(cmd) => {
                if cmd <= 4 {
                    self.last_trainer_cmd_seq.store(seq, Ordering::Relaxed);
                    self.last_metro_cmd_seq.store(seq, Ordering::Relaxed);
                }
                pipeline.trainer_transport(cmd);
            }
        }
    }

    fn apply_urgent_transports(&self, pipeline: &mut TonusPipeline) {
        let m_packed = self.urgent_metro_cmd.load(Ordering::Acquire);
        let t_packed = self.urgent_trainer_cmd.load(Ordering::Acquire);
        if m_packed == 0 && t_packed == 0 {
            return;
        }
        let mut items = [(0u64, 0u8, 0u8, 0u64); 2];
        let mut n = 0usize;
        if m_packed != 0 {
            let (seq, cmd) = unpack_urgent_cmd(m_packed);
            items[n] = (seq, 0, cmd, m_packed);
            n += 1;
        }
        if t_packed != 0 {
            let (seq, cmd) = unpack_urgent_cmd(t_packed);
            items[n] = (seq, 1, cmd, t_packed);
            n += 1;
        }
        if n == 2 && items[1].0 < items[0].0 {
            items.swap(0, 1);
        }
        for &(seq, kind, cmd, packed) in &items[..n] {
            if kind == 0 {
                let last_m = self.last_metro_cmd_seq.load(Ordering::Relaxed);
                if seq >= last_m {
                    pipeline.metro_transport(cmd);
                    self.last_metro_cmd_seq.store(seq, Ordering::Relaxed);
                }
                let _ = self.urgent_metro_cmd.compare_exchange(
                    packed,
                    0,
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                );
            } else {
                let last_t = self.last_trainer_cmd_seq.load(Ordering::Relaxed);
                if seq >= last_t {
                    pipeline.trainer_transport(cmd);
                    self.last_trainer_cmd_seq.store(seq, Ordering::Relaxed);
                    let last_m = self.last_metro_cmd_seq.load(Ordering::Relaxed);
                    if seq >= last_m {
                        self.last_metro_cmd_seq.store(seq, Ordering::Relaxed);
                    }
                }
                let _ = self.urgent_trainer_cmd.compare_exchange(
                    packed,
                    0,
                    Ordering::AcqRel,
                    Ordering::Relaxed,
                );
            }
        }
    }

    fn with_render_pipeline<F>(&self, f: F) -> TonusStatus
    where
        F: FnOnce(&mut TonusPipeline) -> TonusStatus,
    {
        // Reject illegal concurrent render re-entry without blocking on the audio thread.
        if self
            .render_in_use
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return TonusStatus::TonusErrInvalidArg;
        }
        let _guard = RenderGuard(&self.render_in_use);
        // Safety: `render_in_use` grants this call sole exclusive `&mut` access to `pipeline`.
        let pipeline = unsafe { &mut *self.pipeline.get() };
        for _ in 0..MAX_DRAIN_PER_BLOCK {
            let Some(entry) = self.commands.pop() else {
                break;
            };
            self.apply_command(pipeline, entry.seq, entry.cmd);
        }
        self.apply_urgent_transports(pipeline);
        let status = f(pipeline);
        self.debug_snap.write(pack_debug_info(pipeline.debug_info()));
        self.trainer_snap.write(pack_trainer_frame(pipeline.trainer_frame()));
        self.capo_snap.write(pack_capo_estimate(pipeline.capo_estimate()));
        if !self.has_rendered.load(Ordering::Relaxed) {
            self.pending_trainer_playing.store(0, Ordering::Release);
            self.has_rendered.store(true, Ordering::Release);
        }
        status
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusEngineConfig {
    pub sample_rate_hz: u32,
    pub max_block_frames: u32,
    pub a4_milli_hz: u32,
    pub instrument: u8,
    pub string_material: u8,
    pub temperament: u8,
    pub route_is_speaker: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusMixConfig {
    pub guitar_gain: c_float, /* 0.0..=1.5, default 1.0 */
    pub metro_gain: c_float,  /* 0.0..=1.5, default 0.65 */
    pub chime_gain: c_float,  /* 0.0..=1.5, default 1.0 */
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusRuntimeConfig {
    pub a4_milli_hz: u32,
    pub tolerance_centi_cents: u32,
    pub chime_blank_ms: u32,
    pub noise_gate_rms: c_float,
    pub manual_string_index: i32,
    pub instrument: u8,
    pub string_material: u8,
    pub temperament: u8,
    pub accidental_pref: u8,
    pub sound_enabled: u8,
    pub route_is_speaker: u8,
    pub num_strings: u8,
    pub _pad0: u8,
    pub string_midis: [i32; MAX_STRINGS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusTunerFrame {
    pub frame_index: u64,
    pub frequency_hz: c_float,
    pub target_frequency_hz: c_float,
    pub cents: c_float,
    pub confidence: c_float,
    pub rms: c_float,
    pub db: c_float,
    pub detected_midi: i32,
    pub matched_string_index: i32,
    pub signal_state: u8,
    pub direction: u8,
    pub in_tune: u8,
    pub chime_triggered: u8,
    pub mic_blank_active: u8,
    pub decay_frozen: u8,
    pub metro_beat_index: u8,
    pub metro_sub_index: u8,
    pub metro_bar_count: u64,
    pub metro_bpm_milli: u32,
    pub metro_event_flags: u8,
    pub _pad0: u8,
    pub metro_phase_q16: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusDebugInfo {
    pub raw_hz: c_float,
    pub smoothed_hz: c_float,
    pub raw_confidence: c_float,
    pub env_fast_rms: c_float,
    pub env_slow_rms: c_float,
    pub noise_floor_rms: c_float,
    pub inharmonicity_b: c_float,
    pub gate_state: u8,
    pub reject_reason: u8,
    pub hop_ran: u8,
    pub _pad0: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusCapoEstimate {
    pub state: u8,
    pub estimated_capo: u8,
    pub runner_up_capo: u8,
    pub matched_count: u8,
    pub unmatched_count: u8,
    pub observation_count: u8,
    pub active_mode: u8,
    pub _pad0: u8,
    pub huber_mean_cc: u32,
    pub margin: i32,
    pub matched_string_mask: u16,
    pub distinguishing_string_mask: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusMetroConfig {
    pub bpm_milli: u32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: u8,
    pub bpm_reference: u8,
    pub subdivision: u8,
    pub voice: u8,
    pub swing_bps: u16,
    pub accents: [u8; 16],
    pub trainer_enabled: u8,
    pub trainer_bars_per_step: u8,
    pub _pad0: u16,
    pub trainer_target_bpm_milli: u32,
    pub trainer_step_bpm_milli: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusMetroAdvancedConfig {
    pub enabled: u8,
    pub beat_count: u8,
    pub sub_accent_level: u8,
    pub poly_enabled: u8,
    pub poly_pulses: u8,
    pub poly_span_beats: u8,
    pub poly_voice: u8,
    pub gap_play_bars: u8,
    pub gap_mute_bars: u8,
    pub _pad0: [u8; 3],
    pub beat_weights: [u8; 16],
    pub beat_subdivisions: [u8; 16],
    pub beat_sub_masks: [u8; 16],
    pub beat_accents: [u8; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusSpellContext {
    pub key_signature_fifths: i32,
    pub accidental_pref: u8,
    pub tuning_is_flat: u8,
    pub _pad0: [u8; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusChordQuery {
    pub root_pc: u8,
    pub quality: u8,
    pub capo_fret: u8,
    pub max_stretch: u8,
    pub num_strings: u8,
    pub _pad0: [u8; 3],
    pub open_midis: [i32; MAX_CHORD_STRINGS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusChordVoicing {
    pub frets: [i8; MAX_CHORD_STRINGS],
    pub fingers: [u8; MAX_CHORD_STRINGS],
    pub base_fret: u8,
    pub barre_fret: u8,
    pub barre_from_string: u8,
    pub barre_to_string: u8,
    pub num_strings: u8,
    pub _pad0: [u8; 3],
    pub rank_score: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusLibraryChord {
    pub instrument: u8,
    pub root_pc: u8,
    pub quality: u8,
    pub bass_pc: i8,
    pub style: u8,
    pub caged: u8,
    pub num_strings: u8,
    pub base_fret: u8,
    pub barre_fret: u8,
    pub barre_from_string: u8,
    pub barre_to_string: u8,
    pub root_string_mask: u8,
    pub lowest_bass_string: u8,
    pub primary_bass_string: u8,
    pub alt_bass_string: u8,
    pub difficulty: u8,
    pub reentrant_bass_exact: u8,
    pub _pad0: [u8; 3],
    pub frets: [i8; MAX_LIB_STRINGS],
    pub fingers: [u8; MAX_LIB_STRINGS],
    pub intervals: [u8; MAX_LIB_STRINGS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TonusPatternInfo {
    pub index: u16,
    pub category: u8,
    pub instrument_hint: u8,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: u8,
    pub bpm_ref: u8,
    pub subdivision: u8,
    pub step_count: u8,
    pub default_bpm: u16,
    pub swing_bps: u16,
    pub id: [c_char; 32],
    pub step_actions: [u8; 32],
    pub step_accents: [u8; 32],
    pub step_finger_masks: [u8; 32],
    pub step_targets: [u8; 32],
    pub step_roles: [u8; 128],
    pub genre: u8,
    pub difficulty: u8,
    pub title: [c_char; 40],
}

impl Default for TonusPatternInfo {
    fn default() -> Self {
        Self {
            index: 0,
            category: 0,
            instrument_hint: 0,
            time_sig_num: 4,
            time_sig_den: 4,
            compound_6_8: 0,
            bpm_ref: 0,
            subdivision: 2,
            step_count: 0,
            default_bpm: 96,
            swing_bps: 5000,
            id: [0; 32],
            step_actions: [0; 32],
            step_accents: [0; 32],
            step_finger_masks: [0; 32],
            step_targets: [0; 32],
            step_roles: [0; 128],
            genre: 0,
            difficulty: 1,
            title: [0; 40],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusTrainerChordSlot {
    pub open_midis: [i32; MAX_LIB_STRINGS],
    pub frets: [i8; MAX_LIB_STRINGS],
    pub num_strings: u8,
    pub root_pc: u8,
    pub bass_pc: i8,
    pub primary_bass_string: u8,
    pub alt_bass_string: u8,
    pub lowest_bass_string: u8,
    pub beats: u8,
    pub _pad0: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusTrainerConfig {
    pub mode: u8,
    pub pattern_index: u16,
    pub chord_count: u8,
    pub beats_per_chord: u8,
    pub count_in_bars: u8,
    pub speed_pct: u8,
    pub click_mix: u8,
    pub material: u8,
    pub mic_check_enabled: u8,
    pub _pad0: [u8; 2],
    pub base_bpm_milli: u32,
    pub ramp_enabled: u8,
    pub ramp_bars_per_step: u8,
    pub _pad1: [u8; 2],
    pub ramp_target_bpm_milli: u32,
    pub ramp_step_bpm_milli: u32,
    pub swing_bps: u16,
    pub _pad2: [u8; 2],
    pub slots: [TonusTrainerChordSlot; MAX_TRAINER_SLOTS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TonusTrainerFrame {
    pub playing: u8,
    pub in_count_in: u8,
    pub count_in_beats_left: u8,
    pub active_chord_slot: u8,
    pub next_chord_slot: u8,
    pub beats_until_change: u8,
    pub active_finger_mask: u8,
    pub active_action: u8,
    pub active_step: i16,
    pub plucked_string_mask: u8,
    pub mic_match_score_q8: u8,
    pub practice_bar: u32,
    pub current_bpm_milli: u32,
    pub last_onset_err_ms: i16,
    pub paused: u8,
    pub _pad0: u8,
    pub string_pulse_q8: [u8; 8],
}

fn fence<F: FnOnce() -> TonusStatus>(f: F) -> TonusStatus {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(s) => s,
        Err(_) => TonusStatus::TonusErrInternalPanic,
    }
}

#[no_mangle]
pub extern "C" fn tonus_abi_version() -> u32 {
    TONUS_ABI_VERSION
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_new(
    cfg: *const TonusEngineConfig,
    out_engine: *mut *mut TonusEngine,
) -> TonusStatus {
    fence(|| {
        if cfg.is_null() || out_engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*cfg };
        let mut pipeline = match TonusPipeline::new(c.sample_rate_hz) {
            Ok(p) => p,
            Err(_) => return TonusStatus::TonusErrUnsupportedSampleRate,
        };
        let mut rt = RuntimeConfig::default();
        rt.a4_milli_hz = c.a4_milli_hz.clamp(415_000, 466_000);
        rt.instrument = c.instrument;
        rt.string_material = c.string_material;
        rt.temperament = c.temperament;
        rt.route_is_speaker = c.route_is_speaker != 0;
        pipeline.set_config(rt);
        let max_block_frames = if c.max_block_frames == 0 {
            4096
        } else {
            c.max_block_frames as usize
        };
        let initial_debug = pack_debug_info(pipeline.debug_info());
        let initial_trainer = pack_trainer_frame(pipeline.trainer_frame());
        let initial_capo = pack_capo_estimate(pipeline.capo_estimate());
        let boxed = Box::new(TonusEngine {
            pipeline: UnsafeCell::new(pipeline),
            max_block_frames,
            render_in_use: AtomicBool::new(false),
            commands: SpscQueue::new(CMD_RING_CAP),
            retired_banks: SpscQueue::new(RETIRED_BANK_CAP),
            banks_processed: AtomicUsize::new(0),
            banks_retired_pushed: AtomicUsize::new(0),
            control_mu: Mutex::new(ControlState {
                next_seq: 0,
                trainer_mode: 0,
                banks_enqueued: 0,
                banks_retired_popped: 0,
            }),
            sample_bank_mask: AtomicU8::new(0),
            has_rendered: AtomicBool::new(false),
            pending_trainer_playing: AtomicU8::new(0),
            urgent_metro_cmd: AtomicU64::new(0),
            urgent_trainer_cmd: AtomicU64::new(0),
            last_metro_cmd_seq: AtomicU64::new(0),
            last_trainer_cmd_seq: AtomicU64::new(0),
            dropped_commands: AtomicU64::new(0),
            debug_snap: AtomicSnapshot::new(initial_debug),
            trainer_snap: AtomicSnapshot::new(initial_trainer),
            capo_snap: AtomicSnapshot::new(initial_capo),
        });
        unsafe { *out_engine = Box::into_raw(boxed); }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_free(engine: *mut TonusEngine) {
    if !engine.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(unsafe { Box::from_raw(engine) });
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_set_config(
    engine: *mut TonusEngine,
    cfg: *const TonusRuntimeConfig,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || cfg.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        let c = unsafe { &*cfg };
        eng.enqueue(EngineCommand::SetConfig(RuntimeConfig {
            a4_milli_hz: c.a4_milli_hz.clamp(415_000, 466_000),
            tolerance_centi_cents: c.tolerance_centi_cents.clamp(50, 1500),
            chime_blank_ms: c.chime_blank_ms.min(3000),
            noise_gate_rms: c.noise_gate_rms.clamp(0.0001, 0.05),
            manual_string_index: c.manual_string_index,
            instrument: c.instrument,
            string_material: c.string_material,
            temperament: c.temperament,
            accidental_pref: c.accidental_pref,
            sound_enabled: c.sound_enabled != 0,
            route_is_speaker: c.route_is_speaker != 0,
            num_strings: c.num_strings,
            // Carry optional manual capo fret shift (0..=12) inside existing reserved
            // byte `_pad0` so `TONUS_ABI_VERSION = 1` and C struct layout stay identical.
            capo_fret: c._pad0.min(12),
            string_midis: c.string_midis,
        }))
    })
}

fn to_ffi_frame(f: tonus_dsp::pipeline::TunerFrame) -> TonusTunerFrame {
    TonusTunerFrame {
        frame_index: f.frame_index,
        frequency_hz: f.frequency_hz,
        target_frequency_hz: f.target_frequency_hz,
        cents: f.cents,
        confidence: f.confidence,
        rms: f.rms,
        db: f.db,
        detected_midi: f.detected_midi,
        matched_string_index: f.matched_string_index,
        signal_state: f.signal_state,
        direction: f.direction,
        in_tune: f.in_tune as u8,
        chime_triggered: f.chime_triggered as u8,
        mic_blank_active: f.mic_blank_active as u8,
        decay_frozen: f.decay_frozen as u8,
        metro_beat_index: f.metro_beat_index,
        metro_sub_index: f.metro_sub_index,
        metro_bar_count: f.metro_bar_count,
        metro_bpm_milli: f.metro_bpm_milli,
        metro_event_flags: f.metro_event_flags,
        _pad0: 0,
        metro_phase_q16: f.metro_phase_q16,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_process_block(
    engine: *mut TonusEngine,
    mic_in: *const c_float,
    n_frames: usize,
    synth_out_opt: *mut c_float,
    out_frame: *mut TonusTunerFrame,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || mic_in.is_null() || out_frame.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        if n_frames > eng.max_block_frames {
            return TonusStatus::TonusErrBufferTooSmall;
        }
        let mic = unsafe { slice::from_raw_parts(mic_in, n_frames) };
        let synth_slice = if synth_out_opt.is_null() {
            None
        } else {
            Some(unsafe { slice::from_raw_parts_mut(synth_out_opt, n_frames) })
        };
        eng.with_render_pipeline(|pipeline| {
            let f = pipeline.process_block(mic, synth_slice);
            unsafe { *out_frame = to_ffi_frame(f); }
            TonusStatus::TonusOk
        })
    })
}

/// Advance metronome/synth output and return the last locked tuner frame without
/// mutating microphone DSP state (used during capture ring-buffer underruns).
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_process_synth_only(
    engine: *mut TonusEngine,
    synth_out: *mut c_float,
    n_frames: usize,
    out_frame: *mut TonusTunerFrame,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || out_frame.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        if n_frames > eng.max_block_frames {
            return TonusStatus::TonusErrBufferTooSmall;
        }
        let synth_slice = if synth_out.is_null() {
            None
        } else {
            Some(unsafe { slice::from_raw_parts_mut(synth_out, n_frames) })
        };
        eng.with_render_pipeline(|pipeline| {
            let f = pipeline.process_synth_only(n_frames, synth_slice);
            unsafe { *out_frame = to_ffi_frame(f); }
            TonusStatus::TonusOk
        })
    })
}

/// Stereo variant of `tonus_engine_process_block`: writes `n_frames * 2` interleaved `[L, R]` floats.
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_process_block_stereo(
    engine: *mut TonusEngine,
    mic_in: *const c_float,
    n_frames: usize,
    synth_out_stereo_opt: *mut c_float,
    out_frame: *mut TonusTunerFrame,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || mic_in.is_null() || out_frame.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        if n_frames > eng.max_block_frames {
            return TonusStatus::TonusErrBufferTooSmall;
        }
        let mic = unsafe { slice::from_raw_parts(mic_in, n_frames) };
        let synth_slice = if synth_out_stereo_opt.is_null() {
            None
        } else {
            Some(unsafe { slice::from_raw_parts_mut(synth_out_stereo_opt, n_frames * 2) })
        };
        eng.with_render_pipeline(|pipeline| {
            let f = pipeline.process_block_stereo(mic, synth_slice);
            unsafe { *out_frame = to_ffi_frame(f); }
            TonusStatus::TonusOk
        })
    })
}

/// Stereo variant of `tonus_engine_process_synth_only`: writes `n_frames * 2` interleaved `[L, R]` floats.
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_process_synth_only_stereo(
    engine: *mut TonusEngine,
    synth_out_stereo: *mut c_float,
    n_frames: usize,
    out_frame: *mut TonusTunerFrame,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || out_frame.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        if n_frames > eng.max_block_frames {
            return TonusStatus::TonusErrBufferTooSmall;
        }
        let synth_slice = if synth_out_stereo.is_null() {
            None
        } else {
            Some(unsafe { slice::from_raw_parts_mut(synth_out_stereo, n_frames * 2) })
        };
        eng.with_render_pipeline(|pipeline| {
            let f = pipeline.process_synth_only_stereo(n_frames, synth_slice);
            unsafe { *out_frame = to_ffi_frame(f); }
            TonusStatus::TonusOk
        })
    })
}

/// Returns `1` if the multi-sample `.tnbank` for `material` (`0`=steel, `1`=nylon) is loaded, else `0`.
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_has_sample_bank(
    engine: *const TonusEngine,
    material: u8,
) -> u8 {
    if engine.is_null() || material > 1 {
        return 0;
    }
    let mask = unsafe { (&*engine).sample_bank_mask.load(Ordering::Acquire) };
    ((mask & (1u8 << material)) != 0) as u8
}

/// Additive v1 mix bus control for independent guitar, metronome, and chime gains (`0.0..=1.5`).
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_set_mix(
    engine: *mut TonusEngine,
    cfg: *const TonusMixConfig,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || cfg.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*cfg };
        unsafe { &*engine }.enqueue(EngineCommand::SetMix {
            guitar_gain: c.guitar_gain,
            metro_gain: c.metro_gain,
            chime_gain: c.chime_gain,
        })
    })
}

/// Read the latest internal DSP diagnostics (0-alloc, 0-lock, panic-fenced).
#[no_mangle]
pub unsafe extern "C" fn tonus_engine_get_debug_info(
    engine: *const TonusEngine,
    out_debug: *mut TonusDebugInfo,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || out_debug.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let words = unsafe { &*engine }.debug_snap.read();
        unsafe { *out_debug = unpack_debug_info(words); }
        TonusStatus::TonusOk
    })
}

/// Enable/disable explicit Auto Capo detection mode (clears stale clusters on enable).
#[no_mangle]
pub unsafe extern "C" fn tonus_capo_set_detect_mode(
    engine: *mut TonusEngine,
    enabled: u8,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        eng.enqueue(EngineCommand::SetCapoDetectMode(enabled != 0))
    })
}

/// Read the latest lock-free Auto Capo detection estimate (0-alloc, 0-lock, panic-fenced).
#[no_mangle]
pub unsafe extern "C" fn tonus_capo_get_estimate(
    engine: *const TonusEngine,
    out_estimate: *mut TonusCapoEstimate,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || out_estimate.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let words = unsafe { &*engine }.capo_snap.read();
        unsafe { *out_estimate = unpack_capo_estimate(words); }
        TonusStatus::TonusOk
    })
}

/// Clear accumulated Auto Capo pitch clusters while preserving current detect mode.
#[no_mangle]
pub unsafe extern "C" fn tonus_capo_reset(
    engine: *mut TonusEngine,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        eng.enqueue(EngineCommand::ResetCapo)
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_trigger_pluck(
    engine: *mut TonusEngine,
    midi_or_freq_milli_hz: u32,
    material: u8,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        if midi_or_freq_milli_hz <= 127 {
            eng.enqueue(EngineCommand::TriggerPluckMidi {
                midi: midi_or_freq_milli_hz as i32,
                material,
                velocity: 0.85,
            })
        } else {
            let freq_hz = (midi_or_freq_milli_hz as f64) * 0.001;
            eng.enqueue(EngineCommand::TriggerPluckHz { freq_hz, material })
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_trigger_chuck(engine: *mut TonusEngine) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        unsafe { &*engine }.enqueue(EngineCommand::TriggerChuck)
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_load_sample_bank(
    engine: *mut TonusEngine,
    bytes: *const u8,
    len: usize,
    material: u8,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || bytes.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        if len == 0 || material > 1 {
            return TonusStatus::TonusErrInvalidArg;
        }
        let data = unsafe { slice::from_raw_parts(bytes, len) };
        let bank = match SampleBank::decode_tnbank(data, Some(material)) {
            Ok(b) => Arc::new(b),
            Err(_) => return TonusStatus::TonusErrInvalidArg,
        };
        unsafe { &*engine }.enqueue_sample_bank(bank)
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_trigger_chord(
    engine: *mut TonusEngine,
    midis: *const i32,
    count: usize,
    direction: u8,
    velocity: c_float,
    spread_ms: c_float,
    material: u8,
    damp_prev: u8,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || midis.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        if count == 0 {
            return TonusStatus::TonusErrInvalidArg;
        }
        let n = count.min(12);
        let src = unsafe { slice::from_raw_parts(midis, n) };
        let mut buf = [0i32; 12];
        buf[..n].copy_from_slice(src);
        unsafe { &*engine }.enqueue(EngineCommand::TriggerChord {
            midis: buf,
            len: n as u8,
            direction,
            velocity,
            spread_ms,
            material,
            damp_prev: damp_prev != 0,
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_stop_strings(
    engine: *mut TonusEngine,
    fade_ms: c_float,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        unsafe { &*engine }.enqueue(EngineCommand::StopStrings { fade_ms })
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_metro_configure(
    engine: *mut TonusEngine,
    cfg: *const TonusMetroConfig,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || cfg.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*cfg };
        unsafe { &*engine }.enqueue(EngineCommand::ConfigureMetro(MetroConfig {
            bpm_milli: c.bpm_milli,
            time_sig_num: c.time_sig_num,
            time_sig_den: c.time_sig_den,
            compound_6_8: c.compound_6_8 != 0,
            bpm_reference: c.bpm_reference,
            subdivision: c.subdivision,
            voice: c.voice,
            swing_bps: c.swing_bps,
            accents: c.accents,
            trainer_enabled: c.trainer_enabled != 0,
            trainer_bars_per_step: c.trainer_bars_per_step,
            trainer_target_bpm_milli: c.trainer_target_bpm_milli,
            trainer_step_bpm_milli: c.trainer_step_bpm_milli,
        }))
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_metro_configure_advanced(
    engine: *mut TonusEngine,
    cfg: *const TonusMetroAdvancedConfig,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || cfg.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*cfg };
        unsafe { &*engine }.enqueue(EngineCommand::ConfigureMetroAdvanced(MetroAdvancedConfig {
            enabled: c.enabled != 0,
            beat_count: c.beat_count,
            sub_accent_level: c.sub_accent_level,
            poly_enabled: c.poly_enabled != 0,
            poly_pulses: c.poly_pulses,
            poly_span_beats: c.poly_span_beats,
            poly_voice: c.poly_voice,
            gap_play_bars: c.gap_play_bars,
            gap_mute_bars: c.gap_mute_bars,
            beat_weights: c.beat_weights,
            beat_subdivisions: c.beat_subdivisions,
            beat_sub_masks: c.beat_sub_masks,
            beat_accents: c.beat_accents,
        }))
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_metro_transport(
    engine: *mut TonusEngine,
    cmd: u32,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        if cmd > 3 {
            return TonusStatus::TonusErrInvalidArg;
        }
        unsafe { &*engine }.enqueue(EngineCommand::MetroTransport(cmd as u8))
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_theory_spell_note(
    midi: i32,
    ctx: *const TonusSpellContext,
    out_buf: *mut c_char,
    cap: usize,
) -> TonusStatus {
    fence(|| {
        if ctx.is_null() || out_buf.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*ctx };
        let name = spell_note(midi, c.accidental_pref, c.key_signature_fifths, c.tuning_is_flat != 0);
        let bytes = name.as_bytes();
        if cap < bytes.len() + 1 {
            return TonusStatus::TonusErrBufferTooSmall;
        }
        let dst = unsafe { slice::from_raw_parts_mut(out_buf as *mut u8, cap) };
        dst[..bytes.len()].copy_from_slice(bytes);
        dst[bytes.len()] = 0;
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_theory_solve_chords(
    q: *const TonusChordQuery,
    out_arr: *mut TonusChordVoicing,
    max_out: usize,
    out_count: *mut usize,
) -> TonusStatus {
    fence(|| {
        if q.is_null() || out_arr.is_null() || out_count.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let query = unsafe { &*q };
        let ns = (query.num_strings as usize).min(MAX_CHORD_STRINGS);
        if ns < 3 {
            return TonusStatus::TonusErrInvalidArg;
        }
        let voicings = solve_chords(
            query.root_pc,
            query.quality,
            query.capo_fret,
            query.max_stretch,
            &query.open_midis[..ns],
            max_out,
        );
        let dst = unsafe { slice::from_raw_parts_mut(out_arr, max_out) };
        for (i, v) in voicings.iter().enumerate() {
            dst[i] = TonusChordVoicing {
                frets: v.frets,
                fingers: v.fingers,
                base_fret: v.base_fret,
                barre_fret: v.barre_fret,
                barre_from_string: v.barre_from_string,
                barre_to_string: v.barre_to_string,
                num_strings: v.num_strings,
                _pad0: [0; 3],
                rank_score: v.rank_score,
            };
        }
        unsafe { *out_count = voicings.len(); }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_store_migrate_json(
    in_json: *const c_char,
    out_json: *mut *mut c_char,
    out_len: *mut usize,
) -> TonusStatus {
    fence(|| {
        if in_json.is_null() || out_json.is_null() || out_len.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let s = match unsafe { CStr::from_ptr(in_json) }.to_str() {
            Ok(s) => s,
            Err(_) => return TonusStatus::TonusErrSchemaInvalid,
        };
        let state = match migrate_json_str(s) {
            Ok(st) => st,
            Err(StoreError::SchemaUnsupported(_)) => return TonusStatus::TonusErrSchemaUnsupported,
            Err(_) => return TonusStatus::TonusErrSchemaInvalid,
        };
        let serialized = match serde_json::to_string(&state) {
            Ok(j) => j,
            Err(_) => return TonusStatus::TonusErrSchemaInvalid,
        };
        let len = serialized.len();
        let cstr = match CString::new(serialized) {
            Ok(c) => c,
            Err(_) => return TonusStatus::TonusErrSchemaInvalid,
        };
        unsafe {
            *out_json = cstr.into_raw();
            *out_len = len;
        }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_string_free(ptr: *mut c_char, _len: usize) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(unsafe { CString::from_raw(ptr) });
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn tonus_theory_query_chords(
    instrument: u8,
    root_pc: u8,
    quality: u8,
    bass_pc: i8,
    out_arr: *mut TonusLibraryChord,
    max_out: usize,
    out_count: *mut usize,
) -> TonusStatus {
    fence(|| {
        if out_arr.is_null() || out_count.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let voicings = query_lib_chords(ChordInstrument::from_u8(instrument), root_pc, quality, bass_pc);
        let n = voicings.len().min(max_out);
        let dst = unsafe { slice::from_raw_parts_mut(out_arr, max_out) };
        for (i, v) in voicings.iter().take(n).enumerate() {
            let mut ivs = [0u8; MAX_LIB_STRINGS];
            for s in 0..MAX_LIB_STRINGS {
                ivs[s] = v.intervals[s] as u8;
            }
            dst[i] = TonusLibraryChord {
                instrument: v.instrument as u8,
                root_pc: v.root_pc,
                quality: v.quality,
                bass_pc: v.bass_pc,
                style: v.style as u8,
                caged: v.caged as u8,
                num_strings: v.num_strings,
                base_fret: v.base_fret,
                barre_fret: v.barre_fret,
                barre_from_string: v.barre_from_string,
                barre_to_string: v.barre_to_string,
                root_string_mask: v.root_string_mask,
                lowest_bass_string: v.lowest_bass_string,
                primary_bass_string: v.primary_bass_string,
                alt_bass_string: v.alt_bass_string,
                difficulty: v.difficulty,
                reentrant_bass_exact: v.reentrant_bass_exact as u8,
                _pad0: [0; 3],
                frets: v.frets,
                fingers: v.fingers,
                intervals: ivs,
            };
        }
        unsafe { *out_count = n; }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub extern "C" fn tonus_theory_pattern_count() -> usize {
    PATTERN_LIBRARY.len()
}

#[no_mangle]
pub unsafe extern "C" fn tonus_theory_get_pattern(
    index: usize,
    out_info: *mut TonusPatternInfo,
) -> TonusStatus {
    fence(|| {
        if out_info.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let Some(p) = get_pattern(index) else {
            return TonusStatus::TonusErrInvalidArg;
        };
        let mut info = TonusPatternInfo {
            index: index as u16,
            category: p.category as u8,
            instrument_hint: p.instrument_hint,
            time_sig_num: p.time_sig_num,
            time_sig_den: p.time_sig_den,
            compound_6_8: p.compound_6_8 as u8,
            bpm_ref: p.bpm_ref,
            subdivision: p.subdivision,
            step_count: p.step_count,
            default_bpm: p.default_bpm,
            swing_bps: p.swing_bps,
            genre: p.genre as u8,
            difficulty: p.difficulty,
            ..TonusPatternInfo::default()
        };
        let id_bytes = p.id.as_bytes();
        let copy_len = id_bytes.len().min(31);
        for i in 0..copy_len {
            info.id[i] = id_bytes[i] as c_char;
        }
        let title_bytes = p.title.as_bytes();
        let title_len = title_bytes.len().min(39);
        for i in 0..title_len {
            info.title[i] = title_bytes[i] as c_char;
        }
        for (si, st) in p.steps.iter().take(32).enumerate() {
            info.step_actions[si] = st.action as u8;
            info.step_accents[si] = st.accent;
            info.step_finger_masks[si] = st.finger_mask;
            info.step_targets[si] = st.target_mode as u8;
            for ri in 0..4 {
                info.step_roles[si * 4 + ri] = st.roles[ri] as u8;
            }
        }
        unsafe { *out_info = info; }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_theory_progression_json(
    out_json: *mut *mut c_char,
    out_len: *mut usize,
) -> TonusStatus {
    fence(|| {
        if out_json.is_null() || out_len.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let s = progressions_and_presets_json();
        let len = s.len();
        let Ok(cstr) = CString::new(s) else {
            return TonusStatus::TonusErrSchemaInvalid;
        };
        unsafe {
            *out_json = cstr.into_raw();
            *out_len = len;
        }
        TonusStatus::TonusOk
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_engine_trigger_string_pluck(
    engine: *mut TonusEngine,
    midi: i32,
    string_index: i8,
    velocity: c_float,
    material: u8,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        unsafe { &*engine }.enqueue(EngineCommand::TriggerStringPluck {
            midi,
            string_index,
            velocity,
            material,
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_trainer_configure(
    engine: *mut TonusEngine,
    cfg: *const TonusTrainerConfig,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || cfg.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let c = unsafe { &*cfg };
        let mut slots = [TrainerChordSlot::default(); MAX_TRAINER_SLOTS];
        for i in 0..MAX_TRAINER_SLOTS {
            slots[i] = TrainerChordSlot {
                open_midis: c.slots[i].open_midis,
                frets: c.slots[i].frets,
                num_strings: c.slots[i].num_strings,
                root_pc: c.slots[i].root_pc,
                bass_pc: c.slots[i].bass_pc,
                primary_bass_string: c.slots[i].primary_bass_string,
                alt_bass_string: c.slots[i].alt_bass_string,
                lowest_bass_string: c.slots[i].lowest_bass_string,
                beats: c.slots[i].beats,
            };
        }
        unsafe { &*engine }.enqueue(EngineCommand::ConfigureTrainer(TrainerConfig {
            mode: c.mode,
            pattern_index: c.pattern_index,
            chord_count: c.chord_count,
            beats_per_chord: c.beats_per_chord,
            count_in_bars: c.count_in_bars,
            speed_pct: c.speed_pct,
            click_mix: c.click_mix,
            material: c.material,
            mic_check_enabled: c.mic_check_enabled,
            base_bpm_milli: c.base_bpm_milli,
            ramp_enabled: c.ramp_enabled,
            ramp_bars_per_step: c.ramp_bars_per_step,
            ramp_target_bpm_milli: c.ramp_target_bpm_milli,
            ramp_step_bpm_milli: c.ramp_step_bpm_milli,
            swing_bps: c.swing_bps,
            slots,
        }))
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_trainer_transport(
    engine: *mut TonusEngine,
    cmd: u32,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        if cmd > 4 {
            return TonusStatus::TonusErrInvalidArg;
        }
        unsafe { &*engine }.enqueue(EngineCommand::TrainerTransport(cmd as u8))
    })
}

#[no_mangle]
pub unsafe extern "C" fn tonus_trainer_get_frame(
    engine: *const TonusEngine,
    out_frame: *mut TonusTrainerFrame,
) -> TonusStatus {
    fence(|| {
        if engine.is_null() || out_frame.is_null() {
            return TonusStatus::TonusErrNullPtr;
        }
        let eng = unsafe { &*engine };
        let pending = eng.pending_trainer_playing.load(Ordering::Acquire);
        let mut frame = unpack_trainer_frame(eng.trainer_snap.read());
        if !eng.has_rendered.load(Ordering::Acquire) && pending != 0 {
            match pending {
                2 => {
                    frame.playing = 1;
                    frame.paused = 0;
                }
                3 => {
                    frame.playing = 1;
                    frame.paused = 1;
                }
                _ => {
                    frame.playing = 0;
                    frame.paused = 0;
                }
            }
        }
        unsafe { *out_frame = frame; }
        TonusStatus::TonusOk
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trainer_frame_abi_size_remains_32_bytes_and_urgent_stop_overrides_pause() {
        assert_eq!(std::mem::size_of::<TonusTrainerFrame>(), 32);

        let ecfg = TonusEngineConfig {
            sample_rate_hz: 48_000,
            max_block_frames: 512,
            a4_milli_hz: 440_000,
            instrument: 0,
            string_material: 0,
            temperament: 0,
            route_is_speaker: 1,
        };
        let mut ptr: *mut TonusEngine = std::ptr::null_mut();
        assert_eq!(unsafe { tonus_engine_new(&ecfg, &mut ptr) }, TonusStatus::TonusOk);
        assert!(!ptr.is_null());

        let mut tcfg = TonusTrainerConfig::default();
        tcfg.mode = 1;
        tcfg.chord_count = 4;
        tcfg.beats_per_chord = 4;
        tcfg.base_bpm_milli = 96_000;
        tcfg.speed_pct = 100;
        assert_eq!(unsafe { tonus_trainer_configure(ptr, &tcfg) }, TonusStatus::TonusOk);
        assert_eq!(unsafe { tonus_trainer_transport(ptr, 0) }, TonusStatus::TonusOk);
        assert_eq!(unsafe { tonus_trainer_transport(ptr, 3) }, TonusStatus::TonusOk);

        // Pre-first-render frame reports active + paused.
        let mut pre_frame = TonusTrainerFrame::default();
        assert_eq!(unsafe { tonus_trainer_get_frame(ptr, &mut pre_frame) }, TonusStatus::TonusOk);
        assert_eq!(pre_frame.playing, 1);
        assert_eq!(pre_frame.paused, 1);

        // Fill remaining command ring slots so the next PAUSE fails with QUEUE_FULL while STOP succeeds urgently.
        let mut saw_queue_full_pause = false;
        for _ in 0..(CMD_RING_CAP + 8) {
            let st = unsafe { tonus_trainer_transport(ptr, 3) };
            if st == TonusStatus::TonusErrQueueFull {
                saw_queue_full_pause = true;
                break;
            }
            assert_eq!(st, TonusStatus::TonusOk);
        }
        assert!(saw_queue_full_pause, "expected queue-full rejection for PAUSE when ring saturated");

        // Urgent STOP bypasses full ring, overrides queued PAUSEs, and returns TONUS_OK.
        assert_eq!(unsafe { tonus_trainer_transport(ptr, 1) }, TonusStatus::TonusOk);

        let mut out = [0.0f32; 512];
        let mut tframe = TonusTunerFrame::default();
        assert_eq!(
            unsafe { tonus_engine_process_synth_only(ptr, out.as_mut_ptr(), 512, &mut tframe) },
            TonusStatus::TonusOk
        );
        let mut after_frame = TonusTrainerFrame::default();
        assert_eq!(unsafe { tonus_trainer_get_frame(ptr, &mut after_frame) }, TonusStatus::TonusOk);
        assert_eq!(after_frame.playing, 0, "urgent STOP must override queued PAUSEs");
        assert_eq!(after_frame.paused, 0, "urgent STOP must clear paused flag");

        unsafe { tonus_engine_free(ptr) };
    }
}
