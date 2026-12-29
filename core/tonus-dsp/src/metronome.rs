//! Sample-accurate exact rational metronome clock (zero secular drift over 10,000+ beats).
//!
//! Pure fixed-point decision functions mirror the formally proved Rattle `metronome_clock`
//! contract identically. `u128` numerator/denominator arithmetic eliminates IEEE-754 drift.

/// Proved Rattle contract (`INV_ZERO_SECULAR_DRIFT`).
#[inline]
pub fn bresenham_next_rem(rem: u64, period_rem: u64, den: u64) -> u64 {
    let sum = rem + period_rem;
    if sum >= den { sum - den } else { sum }
}

/// Proved Rattle contract (`INV_ZERO_SECULAR_DRIFT`).
#[inline]
pub fn bresenham_next_carry(rem: u64, period_rem: u64, den: u64) -> u64 {
    let sum = rem + period_rem;
    if sum >= den { 1 } else { 0 }
}

/// Proved Rattle contract (`INV_ZERO_SECULAR_DRIFT`).
#[inline]
pub fn bresenham_step_period(period_int: u64, rem: u64, period_rem: u64, den: u64) -> u64 {
    let sum = rem + period_rem;
    if sum >= den { period_int + 1 } else { period_int }
}

/// Proved Rattle contract (`INV_SWING_SUM_PRESERVATION`).
#[inline]
pub fn swing_even_frames(beat_frames: u64, swing_bps: u64) -> u64 {
    (beat_frames * swing_bps) / 10_000
}

/// Proved Rattle contract (`INV_SWING_SUM_PRESERVATION`).
#[inline]
pub fn swing_odd_frames(beat_frames: u64, swing_bps: u64) -> u64 {
    beat_frames - swing_even_frames(beat_frames, swing_bps)
}

/// Proved Rattle contract (`INV_COMPOUND_6_8_GROUPING`).
/// Returns: 2 = primary accent (slot 0), 1 = secondary macro accent (slot 3 in compound 6/8), 0 = weak.
#[inline]
pub fn compound_6_8_accent(slot: u64, compound_mode: bool) -> u64 {
    if slot == 0 {
        2
    } else if compound_mode && slot == 3 { 1 } else { 0 }
}

/// Proved Rattle contract (`INV_COMPOUND_6_8_GROUPING`).
/// `bpm_ref`: 0=QUARTER, 1=DOTTED_QUARTER, 2=EIGHTH.
#[inline]
pub fn compound_6_8_beats_per_bar(compound_mode: bool, bpm_ref: u64) -> u64 {
    if compound_mode && bpm_ref == 1 { 2 } else { 6 }
}

/// Proved Rattle contract (`INV_TRAINER_RAMP_BOUNDED`).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn trainer_next_bpm(
    cur_bpm_milli: u64,
    target_bpm_milli: u64,
    step_bpm_milli: u64,
    bar_count: u64,
    bars_per_step: u64,
    sub: u64,
    beat: u64,
    enabled: bool,
) -> u64 {
    if enabled && sub == 0 && beat == 0 && bar_count > 0 && bars_per_step > 0 && bar_count % bars_per_step == 0 {
        if cur_bpm_milli < target_bpm_milli {
            let next = cur_bpm_milli + step_bpm_milli;
            next.min(target_bpm_milli)
        } else {
            cur_bpm_milli
        }
    } else {
        cur_bpm_milli
    }
}

/// Proved Rattle contract (`INV_LIVE_BPM_PHASE_CONTINUITY`).
#[inline]
pub fn rescale_phase_rem(old_rem: u64, old_den: u64, new_den: u64) -> u64 {
    if old_den == 0 {
        return 0;
    }
    ((old_rem as u128 * new_den as u128) / old_den as u128) as u64
}

/// Proved Rattle contract (`INV_STOP_RESET_CLEAN`).
/// `cmd`: 0=START, 1=STOP, 2=RESET.
#[inline]
pub fn transport_next_running(running: u64, cmd: u64) -> u64 {
    match cmd {
        0 => 1,
        1 | 2 => 0,
        _ => if running == 1 { 1 } else { 0 },
    }
}

/// Proved Rattle contract (`INV_STOP_RESET_CLEAN`).
#[inline]
pub fn reset_counter_value(cmd: u64, current: u64) -> u64 {
    if cmd == 2 { 0 } else { current }
}

/// Metronome runtime configuration (flat Copy struct for RT lock-free handoff).
#[derive(Clone, Copy, Debug)]
pub struct MetroConfig {
    pub bpm_milli: u32,
    pub time_sig_num: u8,
    pub time_sig_den: u8,
    pub compound_6_8: bool,
    pub bpm_reference: u8, // 0=quarter, 1=dotted_quarter, 2=eighth
    pub subdivision: u8,   // 1..4
    pub voice: u8,         // 0=wood, 1=digital, 2=rim
    pub swing_bps: u16,    // 5000..7500
    pub accents: [u8; 16], // 0=mute, 1=weak, 2=strong
    pub trainer_enabled: bool,
    pub trainer_bars_per_step: u8,
    pub trainer_target_bpm_milli: u32,
    pub trainer_step_bpm_milli: u32,
}

impl Default for MetroConfig {
    fn default() -> Self {
        let mut accents = [1u8; 16];
        accents[0] = 2;
        Self {
            bpm_milli: 100_000,
            time_sig_num: 4,
            time_sig_den: 4,
            compound_6_8: false,
            bpm_reference: 0,
            subdivision: 1,
            voice: 0,
            swing_bps: 5000,
            accents,
            trainer_enabled: false,
            trainer_bars_per_step: 4,
            trainer_target_bpm_milli: 140_000,
            trainer_step_bpm_milli: 2_000,
        }
    }
}

/// Advanced per-beat / Aksak / polyrhythm / gap-drill metronome configuration.
/// Kept separate from `MetroConfig` so `TonusMetroConfig` (40 bytes) remains ABI-stable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetroAdvancedConfig {
    pub enabled: bool,
    pub beat_count: u8,              // 1..=16
    pub sub_accent_level: u8,        // 0=soft_sub, 1=normal_beat_level
    pub poly_enabled: bool,
    pub poly_pulses: u8,             // 1..=12
    pub poly_span_beats: u8,         // 0=full bar, else 1..=16
    pub poly_voice: u8,              // 0=wood, 1=digital, 2=rim, 3=clave
    pub gap_play_bars: u8,           // 0=off, 1..=16
    pub gap_mute_bars: u8,           // 0..=8
    pub beat_weights: [u8; 16],      // 1..=8
    pub beat_subdivisions: [u8; 16], // 1..=6
    pub beat_sub_masks: [u8; 16],    // bits 0..5 (bit 0=main beat, bit k=sub k)
    pub beat_accents: [u8; 16],      // 0=mute, 1=normal, 2=strong, 3=macro_secondary
}

impl Default for MetroAdvancedConfig {
    fn default() -> Self {
        let mut beat_accents = [1u8; 16];
        beat_accents[0] = 2;
        Self {
            enabled: false,
            beat_count: 4,
            sub_accent_level: 0,
            poly_enabled: false,
            poly_pulses: 3,
            poly_span_beats: 0,
            poly_voice: 3,
            gap_play_bars: 0,
            gap_mute_bars: 0,
            beat_weights: [1; 16],
            beat_subdivisions: [1; 16],
            beat_sub_masks: [0x3F; 16],
            beat_accents,
        }
    }
}

/// Event emitted at an exact sample offset within an audio callback block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetroEvent {
    pub offset_frames: usize,
    pub beat_index: u8,
    pub sub_index: u8,
    pub bar_count: u64,
    pub accent: u8,          // 0=mute, 1=weak, 2=strong, 3=macro_secondary
    pub is_sub: bool,
    pub lane: u8,            // 0=primary Track A, 1=polyrhythm Track B
    pub is_gap: bool,        // true during silent gap-drill bars (clock continues silently)
}

const LCM_SUB: u128 = 60;
const SWING_SCALE: u128 = 10_000;

/// Zero-allocation rational sample-accurate metronome accumulator.
#[derive(Clone, Debug)]
pub struct MetronomeClock {
    sample_rate: u32,
    cfg: MetroConfig,
    adv: MetroAdvancedConfig,
    running: bool,
    bar_count: u64,
    beat_index: u8,
    sub_index: u8,
    active_bar_count: u64,
    active_beat_index: u8,
    active_sub_index: u8,
    elapsed_frames: u64,
    frames_until_next: u64,
    current_slot_frames: u64,
    rem: u64,
    den: u64,
    // Exact rational u128 state for advanced mode (lcm(1..6)=60 * 10_000 swing scale)
    adv_rem: u128,
    adv_den: u128,
    // Independent Bresenham accumulator for Track B polyrhythm
    poly_pulse_index: u8,
    poly_frames_until_next: u64,
    poly_rem: u128,
    poly_den: u128,
    poly_first_pending: bool,
    first_tick_pending: bool,
    tap_samples: [u64; 8],
    tap_len: usize,
    tap_head: usize,
}

impl MetronomeClock {
    pub fn new(sample_rate: u32) -> Self {
        let cfg = MetroConfig::default();
        let mut clock = Self {
            sample_rate,
            cfg,
            adv: MetroAdvancedConfig::default(),
            running: false,
            bar_count: 0,
            beat_index: 0,
            sub_index: 0,
            active_bar_count: 0,
            active_beat_index: 0,
            active_sub_index: 0,
            elapsed_frames: 0,
            frames_until_next: 0,
            current_slot_frames: 1,
            rem: 0,
            den: cfg.bpm_milli as u64,
            adv_rem: 0,
            adv_den: (cfg.bpm_milli as u128) * LCM_SUB * SWING_SCALE,
            poly_pulse_index: 0,
            poly_frames_until_next: 0,
            poly_rem: 0,
            poly_den: 1,
            poly_first_pending: true,
            first_tick_pending: true,
            tap_samples: [0; 8],
            tap_len: 0,
            tap_head: 0,
        };
        clock.den = clock.period_denominator();
        clock.adv_den = clock.adv_common_denominator();
        clock.poly_den = clock.poly_denominator();
        clock
    }

    #[inline]
    pub fn is_running(&self) -> bool { self.running }
    #[inline]
    pub fn bar_count(&self) -> u64 { self.bar_count }
    #[inline]
    pub fn beat_index(&self) -> u8 { self.beat_index }
    #[inline]
    pub fn sub_index(&self) -> u8 { self.sub_index }
    #[inline]
    pub fn active_bar_count(&self) -> u64 { self.active_bar_count }
    #[inline]
    pub fn active_beat_index(&self) -> u8 { self.active_beat_index }
    #[inline]
    pub fn active_sub_index(&self) -> u8 { self.active_sub_index }
    #[inline]
    pub fn bpm_milli(&self) -> u32 { self.cfg.bpm_milli }
    #[inline]
    pub fn voice(&self) -> u8 { self.cfg.voice }
    #[inline]
    pub fn poly_voice(&self) -> u8 { self.adv.poly_voice }
    #[inline]
    pub fn advanced_enabled(&self) -> bool { self.adv.enabled }

    #[inline]
    pub fn is_gap_bar(&self, bar_count: u64) -> bool {
        if !self.adv.enabled || self.adv.gap_play_bars == 0 || self.adv.gap_mute_bars == 0 {
            return false;
        }
        let cycle = self.adv.gap_play_bars as u64 + self.adv.gap_mute_bars as u64;
        (bar_count % cycle) >= self.adv.gap_play_bars as u64
    }

    #[inline]
    fn total_bar_weight(&self) -> u128 {
        let bpb = self.beats_per_bar() as usize;
        let mut sum = 0u128;
        for b in 0..bpb {
            sum += self.adv.beat_weights[b].clamp(1, 8) as u128;
        }
        sum.max(1)
    }

    #[inline]
    fn poly_span_weight(&self) -> u128 {
        let bpb = self.beats_per_bar() as usize;
        let span = self.adv.poly_span_beats as usize;
        if span == 0 || span >= bpb {
            return self.total_bar_weight();
        }
        let mut sum = 0u128;
        for b in 0..span {
            sum += self.adv.beat_weights[b].clamp(1, 8) as u128;
        }
        sum.max(1)
    }

    #[inline]
    fn adv_den_unit(&self) -> u128 {
        let bpm = (self.cfg.bpm_milli as u128).clamp(20_000, 300_000);
        if self.cfg.time_sig_den == 8 {
            match self.cfg.bpm_reference {
                0 => bpm * 2, // quarter note = 2 eighth units
                1 => bpm * 3, // dotted quarter = 3 eighth units
                _ => bpm,     // eighth note = 1 eighth unit
            }
        } else {
            bpm
        }
    }

    #[inline]
    fn adv_common_denominator(&self) -> u128 {
        self.adv_den_unit() * LCM_SUB * SWING_SCALE
    }

    #[inline]
    fn poly_denominator(&self) -> u128 {
        self.adv_common_denominator() * (self.adv.poly_pulses.clamp(1, 12) as u128)
    }

    /// Continuous C0-compatible bar phase quantized to `0..=65535` (`0` = Beat 1 downbeat).
    /// Accounts for mixed subdivisions, unequal Aksak beat weights, and 8th/16th swing ratios.
    #[inline]
    pub fn phase_q16(&self) -> u16 {
        if !self.running || self.first_tick_pending {
            return 0;
        }
        if self.adv.enabled {
            let bpb = self.beats_per_bar() as usize;
            let total_w = self.total_bar_weight() as f64;
            let beat = (self.active_beat_index as usize).min(bpb.saturating_sub(1));
            let mut w_before = 0.0_f64;
            for i in 0..beat {
                w_before += self.adv.beat_weights[i].clamp(1, 8) as f64;
            }
            let cur_w = self.adv.beat_weights[beat].clamp(1, 8) as f64;
            let spb = self.adv.beat_subdivisions[beat].clamp(1, 6) as u32;
            let slot_total = self.current_slot_frames.max(1) as f64;
            let remaining = (self.frames_until_next as f64).min(slot_total);
            let slot_frac = ((slot_total - remaining) / slot_total).clamp(0.0, 1.0);
            let sub = (self.active_sub_index as u32).min(spb.saturating_sub(1));
            let swung = (spb == 2 || spb == 4) && self.cfg.swing_bps > 5000;
            let (slot_start, slot_width) = if swung {
                let pair_idx = (sub / 2) as f64;
                let pair_w = 2.0 / (spb as f64);
                let ratio = (self.cfg.swing_bps as f64) / 10_000.0;
                if sub % 2 == 0 {
                    (pair_idx * pair_w, pair_w * ratio)
                } else {
                    (pair_idx * pair_w + pair_w * ratio, pair_w * (1.0 - ratio))
                }
            } else {
                let w = 1.0 / (spb as f64);
                ((sub as f64) * w, w)
            };
            let bar_phase = (w_before + cur_w * (slot_start + slot_width * slot_frac)) / total_w;
            return (bar_phase.clamp(0.0, 0.999985) * 65_536.0).floor() as u16;
        }
        let bpb = self.beats_per_bar().max(1) as f64;
        let spb = self.subs_per_beat().max(1) as u32;
        let slot_total = self.current_slot_frames.max(1) as f64;
        let remaining = (self.frames_until_next as f64).min(slot_total);
        let slot_frac = ((slot_total - remaining) / slot_total).clamp(0.0, 1.0);

        let sub = self.active_sub_index as u32;
        let swung = (spb == 2 || spb == 4) && self.cfg.swing_bps > 5000;
        let (slot_start, slot_width) = if swung {
            let pair_idx = (sub / 2) as f64;
            let pair_w = 2.0 / (spb as f64);
            let ratio = (self.cfg.swing_bps as f64) / 10_000.0;
            if sub % 2 == 0 {
                (pair_idx * pair_w, pair_w * ratio)
            } else {
                (pair_idx * pair_w + pair_w * ratio, pair_w * (1.0 - ratio))
            }
        } else {
            let w = 1.0 / (spb as f64);
            ((sub as f64) * w, w)
        };
        let beat = (self.active_beat_index as f64).min(bpb - 1.0);
        let bar_phase = (beat + slot_start + slot_width * slot_frac) / bpb;
        (bar_phase.clamp(0.0, 0.999985) * 65_536.0).floor() as u16
    }

    #[inline]
    fn beats_per_bar(&self) -> u8 {
        if self.adv.enabled {
            return self.adv.beat_count.clamp(1, 16);
        }
        if self.cfg.time_sig_num == 6 && self.cfg.time_sig_den == 8 {
            compound_6_8_beats_per_bar(self.cfg.compound_6_8, self.cfg.bpm_reference as u64) as u8
        } else if self.cfg.time_sig_num == 12 && self.cfg.time_sig_den == 8 && self.cfg.compound_6_8 && self.cfg.bpm_reference == 1 {
            4
        } else {
            self.cfg.time_sig_num.clamp(1, 16)
        }
    }

    #[inline]
    fn subs_per_beat(&self) -> u8 {
        if self.adv.enabled {
            return self.subs_for_beat(self.beat_index);
        }
        if (self.cfg.time_sig_num == 6 || self.cfg.time_sig_num == 12) && self.cfg.time_sig_den == 8 && self.cfg.compound_6_8 && self.cfg.bpm_reference == 1 {
            3 // dotted-quarter macro-beat divides cleanly into 3 eighth notes
        } else {
            self.cfg.subdivision.clamp(1, 4)
        }
    }

    #[inline]
    fn subs_for_beat(&self, beat: u8) -> u8 {
        self.adv.beat_subdivisions[(beat as usize) % 16].clamp(1, 6)
    }

    #[inline]
    fn period_numerator(&self) -> u128 {
        (self.sample_rate as u128) * 60_000u128
    }

    #[inline]
    fn period_denominator(&self) -> u64 {
        let bpm = (self.cfg.bpm_milli as u64).clamp(20_000, 300_000);
        let subs = self.subs_per_beat() as u64;
        bpm * subs
    }

    #[inline]
    fn rescale_u128(rem: u128, old_den: u128, new_den: u128) -> u128 {
        if old_den == 0 {
            return 0;
        }
        (rem.min(old_den - 1) * new_den) / old_den
    }

    /// Update advanced configuration live with exact phase continuity.
    pub fn configure_advanced(&mut self, mut next: MetroAdvancedConfig) {
        next.beat_count = next.beat_count.clamp(1, 16);
        next.sub_accent_level = next.sub_accent_level.min(1);
        next.poly_pulses = next.poly_pulses.clamp(1, 12);
        next.poly_span_beats = next.poly_span_beats.min(16);
        next.poly_voice = next.poly_voice.min(3);
        next.gap_play_bars = next.gap_play_bars.min(16);
        next.gap_mute_bars = next.gap_mute_bars.min(8);
        for i in 0..16 {
            next.beat_weights[i] = next.beat_weights[i].clamp(1, 8);
            next.beat_subdivisions[i] = next.beat_subdivisions[i].clamp(1, 6);
            next.beat_sub_masks[i] &= 0x3F;
            next.beat_accents[i] = next.beat_accents[i].min(3);
        }

        let was_enabled = self.adv.enabled;
        let poly_changed = next.poly_enabled != self.adv.poly_enabled
            || next.poly_pulses != self.adv.poly_pulses
            || next.poly_span_beats != self.adv.poly_span_beats;
        self.adv = next;

        if next.enabled {
            let old_den = self.adv_den.max(1);
            let new_den = self.adv_common_denominator().max(1);
            if !was_enabled {
                self.adv_rem = Self::rescale_u128(self.rem as u128, self.den.max(1) as u128, new_den);
            } else {
                self.adv_rem = Self::rescale_u128(self.adv_rem, old_den, new_den);
            }
            self.adv_den = new_den;

            let old_pden = self.poly_den.max(1);
            let new_pden = self.poly_denominator().max(1);
            if poly_changed || !was_enabled {
                self.poly_rem = 0;
                self.poly_pulse_index = 0;
                self.poly_frames_until_next = 0;
                self.poly_first_pending = true;
            } else {
                self.poly_rem = Self::rescale_u128(self.poly_rem, old_pden, new_pden);
            }
            self.poly_den = new_pden;
        } else {
            self.poly_first_pending = true;
            self.poly_pulse_index = 0;
            self.poly_rem = 0;
            self.poly_frames_until_next = 0;
            if was_enabled {
                let new_den = self.period_denominator().max(1);
                self.rem = Self::rescale_u128(self.adv_rem, self.adv_den.max(1), new_den as u128) as u64;
                self.den = new_den;
            }
        }

        let bpb = self.beats_per_bar();
        if self.beat_index >= bpb { self.beat_index = 0; }
        if self.active_beat_index >= bpb { self.active_beat_index = 0; }
        let spb = self.subs_for_beat(self.beat_index);
        if self.sub_index >= spb { self.sub_index = 0; }
        let active_spb = self.subs_for_beat(self.active_beat_index);
        if self.active_sub_index >= active_spb { self.active_sub_index = 0; }
    }

    /// Update configuration live without resetting step index to 0 (`INV_LIVE_BPM_PHASE_CONTINUITY`).
    pub fn configure(&mut self, mut next: MetroConfig) {
        next.bpm_milli = next.bpm_milli.clamp(20_000, 300_000);
        next.time_sig_num = next.time_sig_num.clamp(1, 16);
        next.subdivision = next.subdivision.clamp(1, 4);
        next.swing_bps = next.swing_bps.clamp(5000, 7500);
        next.trainer_bars_per_step = next.trainer_bars_per_step.clamp(1, 64);
        next.trainer_target_bpm_milli = next.trainer_target_bpm_milli.clamp(20_000, 300_000);

        let old_den = self.den.max(1);
        let old_remaining = self.frames_until_next;
        let old_beat_period = self.period_numerator() / (old_den as u128);
        let old_adv_den = self.adv_den.max(1);
        let old_adv_unit = self.adv_den_unit().max(1);
        let old_poly_den = self.poly_den.max(1);
        self.cfg = next;
        let new_den = self.period_denominator().max(1);
        let new_beat_period = self.period_numerator() / (new_den as u128);

        self.rem = rescale_phase_rem(self.rem.min(old_den - 1), old_den, new_den);
        self.den = new_den;

        let new_adv_den = self.adv_common_denominator().max(1);
        let new_adv_unit = self.adv_den_unit().max(1);
        self.adv_rem = Self::rescale_u128(self.adv_rem, old_adv_den, new_adv_den);
        self.adv_den = new_adv_den;
        let new_poly_den = self.poly_denominator().max(1);
        self.poly_rem = Self::rescale_u128(self.poly_rem, old_poly_den, new_poly_den);
        self.poly_den = new_poly_den;

        if !self.first_tick_pending {
            if self.adv.enabled && old_adv_unit > 0 && new_adv_unit > 0 {
                let rescaled = ((old_remaining as u128) * old_adv_unit) / new_adv_unit;
                self.frames_until_next = (rescaled as u64).max(1);
                let rescaled_slot = ((self.current_slot_frames as u128) * old_adv_unit) / new_adv_unit;
                self.current_slot_frames = (rescaled_slot as u64).max(self.frames_until_next).max(1);
                if self.adv.poly_enabled && !self.poly_first_pending {
                    let p_rescaled = ((self.poly_frames_until_next as u128) * old_adv_unit) / new_adv_unit;
                    self.poly_frames_until_next = (p_rescaled as u64).max(1);
                }
            } else if old_beat_period > 0 {
                let rescaled = ((old_remaining as u128) * new_beat_period) / old_beat_period;
                self.frames_until_next = (rescaled as u64).max(1);
                let rescaled_slot = ((self.current_slot_frames as u128) * new_beat_period) / old_beat_period;
                self.current_slot_frames = (rescaled_slot as u64).max(self.frames_until_next).max(1);
            }
        }
        let bpb = self.beats_per_bar();
        if self.beat_index >= bpb {
            self.beat_index = 0;
        }
        if self.active_beat_index >= bpb {
            self.active_beat_index = 0;
        }
        let spb = self.subs_per_beat();
        if self.sub_index >= spb {
            self.sub_index = 0;
        }
        if self.active_sub_index >= spb {
            self.active_sub_index = 0;
        }
    }

    /// Execute transport command: 0=START, 1=STOP, 2=RESET, 3=TAP.
    pub fn transport(&mut self, cmd: u8) {
        if cmd == 3 {
            let now = self.elapsed_frames;
            self.tap_samples[self.tap_head] = now;
            self.tap_head = (self.tap_head + 1) % 8;
            if self.tap_len < 8 { self.tap_len += 1; }
            if self.tap_len >= 2 {
                let mut sum = 0u64;
                let mut cnt = 0u64;
                for i in 1..self.tap_len {
                    let cur = self.tap_samples[(self.tap_head + 8 - i) % 8];
                    let prev = self.tap_samples[(self.tap_head + 8 - i - 1) % 8];
                    let dt = cur.saturating_sub(prev);
                    if dt > (self.sample_rate as u64 / 6) && dt < (self.sample_rate as u64 * 3) {
                        sum += dt;
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    let avg = sum / cnt;
                    let bpm = ((self.sample_rate as u128 * 60_000) / avg as u128) as u32;
                    let mut c = self.cfg;
                    c.bpm_milli = bpm.clamp(20_000, 300_000);
                    self.configure(c);
                }
            }
            return;
        }
        let next_run = transport_next_running(self.running as u64, cmd as u64);
        self.running = next_run == 1;
        if cmd == 0 && self.first_tick_pending {
            self.active_bar_count = 0;
            self.active_beat_index = 0;
            self.active_sub_index = 0;
            self.poly_pulse_index = 0;
            self.poly_first_pending = true;
        } else if cmd == 2 {
            self.bar_count = reset_counter_value(2, self.bar_count);
            self.beat_index = 0;
            self.sub_index = 0;
            self.active_bar_count = 0;
            self.active_beat_index = 0;
            self.active_sub_index = 0;
            self.elapsed_frames = 0;
            self.frames_until_next = 0;
            self.current_slot_frames = 1;
            self.rem = 0;
            self.adv_rem = 0;
            self.poly_pulse_index = 0;
            self.poly_frames_until_next = 0;
            self.poly_rem = 0;
            self.poly_first_pending = true;
            self.first_tick_pending = true;
        }
    }

    fn next_slot_frames(&mut self) -> u64 {
        if self.adv.enabled {
            return self.next_adv_slot_frames();
        }
        let spb = self.subs_per_beat() as u64;
        let num = self.period_numerator();
        let den = self.den as u128;
        let p_int = (num / den) as u64;
        let p_rem = (num % den) as u64;
        let base_slot = bresenham_step_period(p_int, self.rem, p_rem, self.den);
        self.rem = bresenham_next_rem(self.rem, p_rem, self.den);

        // Apply exact sum-preserving swing on 8th pairs (spb == 2) and 16th pairs (spb == 4)
        if (spb == 2 || spb == 4) && self.cfg.swing_bps > 5000 {
            let pair_frames = base_slot * 2;
            if self.sub_index % 2 == 0 {
                swing_even_frames(pair_frames, self.cfg.swing_bps as u64)
            } else {
                swing_odd_frames(pair_frames, self.cfg.swing_bps as u64)
            }
        } else {
            base_slot
        }
    }

    fn next_adv_slot_frames(&mut self) -> u64 {
        let b = (self.beat_index as usize) % 16;
        let w_b = self.adv.beat_weights[b].clamp(1, 8) as u128;
        let s_b = self.adv.beat_subdivisions[b].clamp(1, 6) as u128;
        let u_num = self.period_numerator();
        let base_num = u_num * w_b * (LCM_SUB / s_b);
        let swung = (s_b == 2 || s_b == 4) && self.cfg.swing_bps > 5000;
        let slot_num = if swung {
            let pair_num = base_num * 2;
            let even_num = pair_num * (self.cfg.swing_bps as u128);
            if self.sub_index % 2 == 0 {
                even_num
            } else {
                pair_num * SWING_SCALE - even_num
            }
        } else {
            base_num * SWING_SCALE
        };
        let den = self.adv_den.max(1);
        let total = slot_num + self.adv_rem;
        let frames = (total / den) as u64;
        self.adv_rem = total % den;
        frames
    }

    fn next_poly_step_frames(&mut self) -> u64 {
        let span_w = self.poly_span_weight();
        let poly_total_num = self.period_numerator() * span_w * LCM_SUB * SWING_SCALE;
        let den = self.poly_den.max(1);
        let total = poly_total_num + self.poly_rem;
        let frames = (total / den) as u64;
        self.poly_rem = total % den;
        frames
    }

    fn advance_poly(&mut self, n_frames: usize, out_events: &mut [MetroEvent], emitted: &mut usize) {
        if !self.adv.enabled || !self.adv.poly_enabled {
            return;
        }
        let pulses = self.adv.poly_pulses.clamp(1, 12);
        let mut cursor = 0usize;
        while cursor < n_frames {
            if self.poly_first_pending {
                self.poly_first_pending = false;
                self.poly_frames_until_next = 0;
            }
            if self.poly_frames_until_next >= (n_frames - cursor) as u64 {
                self.poly_frames_until_next -= (n_frames - cursor) as u64;
                break;
            }
            cursor += self.poly_frames_until_next as usize;
            let accent = if self.poly_pulse_index == 0 { 2 } else { 1 };
            let is_gap = self.is_gap_bar(self.bar_count);
            if *emitted < out_events.len() {
                out_events[*emitted] = MetroEvent {
                    offset_frames: cursor.min(n_frames - 1),
                    beat_index: self.poly_pulse_index,
                    sub_index: 0,
                    bar_count: self.bar_count,
                    accent,
                    is_sub: false,
                    lane: 1,
                    is_gap,
                };
                *emitted += 1;
            }
            self.poly_pulse_index = (self.poly_pulse_index + 1) % pulses;
            self.poly_frames_until_next = self.next_poly_step_frames().max(1);
        }
    }

    /// Advance the clock by `n_frames` samples, writing emitted events into `out_events`.
    /// Returns the number of events written (0 heap allocations). Events are sorted
    /// chronologically by `offset_frames` (primary Track A before polyrhythm Track B on ties).
    pub fn advance(&mut self, n_frames: usize, out_events: &mut [MetroEvent]) -> usize {
        self.elapsed_frames = self.elapsed_frames.saturating_add(n_frames as u64);
        if !self.running || n_frames == 0 {
            return 0;
        }
        let mut cursor = 0usize;
        let mut emitted = 0usize;
        let start_bar_for_poly = self.bar_count;
        let _ = start_bar_for_poly;

        while cursor < n_frames {
            if self.first_tick_pending {
                self.first_tick_pending = false;
                self.frames_until_next = 0;
            }
            if self.frames_until_next >= (n_frames - cursor) as u64 {
                self.frames_until_next -= (n_frames - cursor) as u64;
                break;
            }
            let wait = self.frames_until_next as usize;
            cursor += wait;

            let is_sub = self.sub_index > 0;
            let is_gap = self.is_gap_bar(self.bar_count);
            let mut should_emit = true;
            let accent = if self.adv.enabled {
                let b = (self.beat_index as usize) % 16;
                let mask_bit = 1u8 << (self.sub_index.min(5));
                let slot_enabled = (self.adv.beat_sub_masks[b] & mask_bit) != 0;
                if is_sub {
                    if !slot_enabled {
                        should_emit = false;
                        0
                    } else if self.adv.sub_accent_level == 1 {
                        1
                    } else {
                        0
                    }
                } else if !slot_enabled {
                    0
                } else {
                    self.adv.beat_accents[b]
                }
            } else if is_sub {
                0
            } else if self.cfg.time_sig_num == 6 && self.cfg.time_sig_den == 8 && self.cfg.compound_6_8 {
                let slot = if self.cfg.bpm_reference == 1 {
                    (self.beat_index * 3 + self.sub_index) as u64
                } else {
                    self.beat_index as u64
                };
                let configured = self.cfg.accents[slot as usize % 16];
                if configured == 2 && compound_6_8_accent(slot, true) == 1 {
                    3
                } else {
                    configured
                }
            } else if self.cfg.time_sig_num == 12 && self.cfg.time_sig_den == 8 && self.cfg.compound_6_8 && self.cfg.bpm_reference == 1 {
                let configured = self.cfg.accents[self.beat_index as usize % 16];
                if self.beat_index == 2 && configured == 1 {
                    3
                } else {
                    configured
                }
            } else {
                self.cfg.accents[self.beat_index as usize % 16]
            };

            self.active_beat_index = self.beat_index;
            self.active_sub_index = self.sub_index;
            self.active_bar_count = self.bar_count;

            if should_emit && emitted < out_events.len() {
                out_events[emitted] = MetroEvent {
                    offset_frames: cursor.min(n_frames - 1),
                    beat_index: self.beat_index,
                    sub_index: self.sub_index,
                    bar_count: self.bar_count,
                    accent,
                    is_sub,
                    lane: 0,
                    is_gap,
                };
                emitted += 1;
            }

            let step_frames = self.next_slot_frames();
            self.frames_until_next = step_frames.max(1);
            self.current_slot_frames = self.frames_until_next;

            // Advance slot counters + bar-boundary trainer ramp
            let spb = self.subs_per_beat();
            let bpb = self.beats_per_bar();
            self.sub_index += 1;
            if self.sub_index >= spb {
                self.sub_index = 0;
                self.beat_index += 1;
                if self.beat_index >= bpb {
                    self.beat_index = 0;
                    self.bar_count += 1;
                    let next_bpm = trainer_next_bpm(
                        self.cfg.bpm_milli as u64,
                        self.cfg.trainer_target_bpm_milli as u64,
                        self.cfg.trainer_step_bpm_milli as u64,
                        self.bar_count,
                        self.cfg.trainer_bars_per_step as u64,
                        self.sub_index as u64,
                        self.beat_index as u64,
                        self.cfg.trainer_enabled,
                    );
                    if next_bpm != self.cfg.bpm_milli as u64 {
                        self.cfg.bpm_milli = next_bpm as u32;
                        let new_den = self.period_denominator().max(1);
                        self.rem = rescale_phase_rem(self.rem.min(self.den - 1), self.den, new_den);
                        self.den = new_den;
                        let old_adv_den = self.adv_den.max(1);
                        let new_adv_den = self.adv_common_denominator().max(1);
                        self.adv_rem = Self::rescale_u128(self.adv_rem, old_adv_den, new_adv_den);
                        self.adv_den = new_adv_den;
                        let old_poly_den = self.poly_den.max(1);
                        let new_poly_den = self.poly_denominator().max(1);
                        self.poly_rem = Self::rescale_u128(self.poly_rem, old_poly_den, new_poly_den);
                        self.poly_den = new_poly_den;
                    }
                }
            }
        }

        if self.adv.enabled && self.adv.poly_enabled {
            self.advance_poly(n_frames, out_events, &mut emitted);
            // Insertion sort (0-alloc, tiny N <= 32, preserves Track A before Track B on ties)
            for i in 1..emitted {
                let key = out_events[i];
                let mut j = i;
                while j > 0
                    && (out_events[j - 1].offset_frames > key.offset_frames
                        || (out_events[j - 1].offset_frames == key.offset_frames
                            && out_events[j - 1].lane > key.lane))
                {
                    out_events[j] = out_events[j - 1];
                    j -= 1;
                }
                out_events[j] = key;
            }
        }

        emitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteenth_swing_preserves_pair_sum_and_phase_q16_is_monotonic() {
        let mut clock = MetronomeClock::new(48_000);
        let mut cfg = MetroConfig::default();
        cfg.bpm_milli = 120_000;
        cfg.subdivision = 4;
        cfg.swing_bps = 6200;
        clock.configure(cfg);
        clock.transport(0);

        let mut events = [MetroEvent {
            offset_frames: 0,
            beat_index: 0,
            sub_index: 0,
            bar_count: 0,
            accent: 0,
            is_sub: false,
            lane: 0,
            is_gap: false,
        }; 32];

        let mut tick_offsets = Vec::new();
        let mut prev_phase = 0u16;
        let mut wraps = 0u32;
        let hop = 256usize;
        for step in 0..400 {
            let n = clock.advance(hop, &mut events);
            for ev in &events[..n] {
                tick_offsets.push((step * hop + ev.offset_frames, ev.beat_index, ev.sub_index, ev.bar_count));
            }
            let ph = clock.phase_q16();
            if ph < prev_phase {
                wraps += 1;
            }
            prev_phase = ph;
        }
        assert!(wraps >= 1, "expected radial phase to wrap cleanly across bar boundaries");
        assert!(tick_offsets.len() >= 16);
        let dt_even = tick_offsets[1].0 - tick_offsets[0].0;
        let dt_odd = tick_offsets[2].0 - tick_offsets[1].0;
        assert!(dt_even > dt_odd, "expected swung 16th even slot ({dt_even}) > odd slot ({dt_odd})");
        // Half-beat at 120 BPM @ 48 kHz = 12,000 frames (exact sum preservation)
        assert_eq!(dt_even + dt_odd, 12_000);
    }

    fn empty_events() -> [MetroEvent; 32] {
        [MetroEvent {
            offset_frames: 0,
            beat_index: 0,
            sub_index: 0,
            bar_count: 0,
            accent: 0,
            is_sub: false,
            lane: 0,
            is_gap: false,
        }; 32]
    }

    #[test]
    fn mixed_4_4_2223_closes_bar_with_zero_drift() {
        let mut clock = MetronomeClock::new(48_000);
        let mut cfg = MetroConfig::default();
        cfg.bpm_milli = 120_000;
        cfg.time_sig_num = 4;
        cfg.time_sig_den = 4;
        clock.configure(cfg);
        let mut adv = MetroAdvancedConfig::default();
        adv.enabled = true;
        adv.beat_count = 4;
        adv.beat_subdivisions[..4].copy_from_slice(&[2, 2, 2, 3]);
        clock.configure_advanced(adv);
        clock.transport(0);

        let mut events = empty_events();
        let mut bar_starts = Vec::new();
        let mut slots_per_bar = [0usize; 4];
        let hop = 512usize;
        for step in 0..2000 {
            let n = clock.advance(hop, &mut events);
            for ev in &events[..n] {
                if ev.bar_count < 4 {
                    slots_per_bar[ev.bar_count as usize] += 1;
                }
                if ev.beat_index == 0 && ev.sub_index == 0 {
                    bar_starts.push(step * hop + ev.offset_frames);
                }
            }
        }
        assert_eq!(slots_per_bar, [9, 9, 9, 9]);
        // At 120 BPM 4/4 @ 48kHz, bar = 96,000 samples exact!
        for i in 1..bar_starts.len() {
            assert_eq!(bar_starts[i] - bar_starts[i - 1], 96_000, "bar {i} drifted");
        }
    }

    #[test]
    fn mixed_quintuplet_4445_and_aksak_78_98_zero_drift() {
        let mut clock = MetronomeClock::new(48_000);
        let mut cfg = MetroConfig::default();
        cfg.bpm_milli = 117_000;
        cfg.time_sig_num = 4;
        cfg.time_sig_den = 4;
        clock.configure(cfg);
        let mut adv = MetroAdvancedConfig::default();
        adv.enabled = true;
        adv.beat_count = 4;
        adv.beat_subdivisions[..4].copy_from_slice(&[4, 4, 4, 5]);
        clock.configure_advanced(adv);
        clock.transport(0);

        let mut events = empty_events();
        let mut last_bar0_sample = None;
        let hop = 256usize;
        let expected_bar = (4.0 * 48_000.0 * 60_000.0) / 117_000.0;
        let mut bars_seen = 0u64;
        for step in 0..10_000 {
            let n = clock.advance(hop, &mut events);
            for ev in &events[..n] {
                if ev.beat_index == 0 && ev.sub_index == 0 {
                    let s = step * hop + ev.offset_frames;
                    bars_seen = ev.bar_count;
                    last_bar0_sample = Some(s);
                }
            }
        }
        assert!(bars_seen >= 20);
        let actual = last_bar0_sample.unwrap() as f64;
        let expected = (bars_seen as f64) * expected_bar;
        assert!((actual - expected).abs() <= 1.0, "drift too large: actual={actual} expected={expected}");

        // Aksak 7/8 [2,2,3] at 120 quarter-BPM @ 48 kHz -> 84,000 frames/bar
        let mut c7 = MetronomeClock::new(48_000);
        let mut cfg7 = MetroConfig::default();
        cfg7.bpm_milli = 120_000;
        cfg7.time_sig_num = 7;
        cfg7.time_sig_den = 8;
        cfg7.bpm_reference = 0;
        c7.configure(cfg7);
        let mut adv7 = MetroAdvancedConfig::default();
        adv7.enabled = true;
        adv7.beat_count = 3;
        adv7.beat_weights[..3].copy_from_slice(&[2, 2, 3]);
        adv7.beat_subdivisions[..3].copy_from_slice(&[2, 2, 3]);
        c7.configure_advanced(adv7);
        c7.transport(0);
        let mut b7 = Vec::new();
        for step in 0..1000 {
            let n = c7.advance(512, &mut events);
            for ev in &events[..n] {
                if ev.beat_index == 0 && ev.sub_index == 0 {
                    b7.push(step * 512 + ev.offset_frames);
                }
            }
        }
        for i in 1..b7.len() {
            assert_eq!(b7[i] - b7[i - 1], 84_000);
        }

        // Aksak 9/8 [2,2,2,3] -> 108,000 frames/bar
        let mut c9 = MetronomeClock::new(48_000);
        let mut cfg9 = cfg7;
        cfg9.time_sig_num = 9;
        c9.configure(cfg9);
        let mut adv9 = MetroAdvancedConfig::default();
        adv9.enabled = true;
        adv9.beat_count = 4;
        adv9.beat_weights[..4].copy_from_slice(&[2, 2, 2, 3]);
        adv9.beat_subdivisions[..4].copy_from_slice(&[2, 2, 2, 3]);
        c9.configure_advanced(adv9);
        c9.transport(0);
        let mut b9 = Vec::new();
        for step in 0..1000 {
            let n = c9.advance(512, &mut events);
            for ev in &events[..n] {
                if ev.beat_index == 0 && ev.sub_index == 0 {
                    b9.push(step * 512 + ev.offset_frames);
                }
            }
        }
        for i in 1..b9.len() {
            assert_eq!(b9[i] - b9[i - 1], 108_000);
        }
    }

    #[test]
    fn polyrhythm_3_2_4_3_5_4_and_gap_drill_and_offbeat_mask() {
        let mut events = empty_events();
        for (beats, poly) in [(2u8, 3u8), (3u8, 4u8), (4u8, 5u8)] {
            let mut clock = MetronomeClock::new(48_000);
            let mut cfg = MetroConfig::default();
            cfg.bpm_milli = 120_000;
            cfg.time_sig_num = beats;
            cfg.time_sig_den = 4;
            clock.configure(cfg);
            let mut adv = MetroAdvancedConfig::default();
            adv.enabled = true;
            adv.beat_count = beats;
            adv.poly_enabled = true;
            adv.poly_pulses = poly;
            clock.configure_advanced(adv);
            clock.transport(0);

            let mut lane0 = Vec::new();
            let mut lane1 = Vec::new();
            let bar_frames = beats as usize * 24_000;
            for step in 0..(bar_frames * 4 / 512 + 2) {
                let n = clock.advance(512, &mut events);
                for ev in &events[..n] {
                    let s = step * 512 + ev.offset_frames;
                    if ev.lane == 0 {
                        lane0.push(s);
                    } else {
                        lane1.push(s);
                    }
                    // Verify chronological ordering inside block
                }
                for w in events[..n].windows(2) {
                    assert!(
                        w[0].offset_frames < w[1].offset_frames
                            || (w[0].offset_frames == w[1].offset_frames && w[0].lane <= w[1].lane)
                    );
                }
            }
            assert_eq!(lane0[0], 0);
            assert_eq!(lane1[0], 0);
            assert!(lane1.contains(&bar_frames), "poly {poly}:{beats} must lock on bar boundary");
            assert!(lane1.contains(&(bar_frames * 2)));
        }

        // Off-beat "&" mask (bit 1 only) with sub_accent_level = 1 + gap drill (play=2, mute=1)
        let mut clock = MetronomeClock::new(48_000);
        let mut cfg = MetroConfig::default();
        cfg.bpm_milli = 120_000;
        clock.configure(cfg);
        let mut adv = MetroAdvancedConfig::default();
        adv.enabled = true;
        adv.beat_count = 4;
        adv.beat_subdivisions[..4].copy_from_slice(&[2, 2, 2, 2]);
        adv.beat_sub_masks[..4].copy_from_slice(&[0b10, 0b10, 0b10, 0b10]);
        adv.sub_accent_level = 1;
        adv.gap_play_bars = 2;
        adv.gap_mute_bars = 1;
        clock.configure_advanced(adv);
        clock.transport(0);

        let mut gap_bars = Vec::new();
        let mut offbeats_loud = 0usize;
        for _ in 0..800 {
            let n = clock.advance(512, &mut events);
            for ev in &events[..n] {
                if ev.is_sub {
                    assert_eq!(ev.accent, 1);
                    offbeats_loud += 1;
                } else {
                    assert_eq!(ev.accent, 0);
                }
                if ev.is_gap && !gap_bars.contains(&ev.bar_count) {
                    gap_bars.push(ev.bar_count);
                }
            }
        }
        assert!(offbeats_loud >= 12);
        assert!(gap_bars.contains(&2));
        assert!(!gap_bars.contains(&0));
        assert!(!gap_bars.contains(&1));
    }
}
