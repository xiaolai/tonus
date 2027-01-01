//! Adapt Tonus audio, temperament, playback, acoustic guards, and capo status to Chorda.
use super::*;
use chorda::{AutoTuner, CapoStatus, Chromatic, ChromaticHop, Decision, Hop, Tracker};

const PRELOCK_HOLD_US: u64 = 80_000;
const PRELOCK_TOL_CENTS: f64 = 12.0;
const B_MIN: f64 = 0.0;
const B_MAX: f64 = 0.0006;
const B_EMA_ALPHA: f64 = 0.15;

/// Zero-allocation tuner engine covering chromatic, fixed 6-string guitar, and 1..=12 string presets.
pub(super) enum TunerEngine {
    Chromatic(Chromatic),
    Guitar6Fixed(Tracker),
    Strings1(AutoTuner<1>),
    Strings2(AutoTuner<2>),
    Strings3(AutoTuner<3>),
    Strings4(AutoTuner<4>),
    Strings5(AutoTuner<5>),
    Strings6(AutoTuner<6>),
    Strings7(AutoTuner<7>),
    Strings8(AutoTuner<8>),
    Strings9(AutoTuner<9>),
    Strings10(AutoTuner<10>),
    Strings11(AutoTuner<11>),
    Strings12(AutoTuner<12>),
}

macro_rules! for_strings {
    ($self:expr, $t:ident => $body:expr) => {
        match $self {
            TunerEngine::Strings1($t) => $body,
            TunerEngine::Strings2($t) => $body,
            TunerEngine::Strings3($t) => $body,
            TunerEngine::Strings4($t) => $body,
            TunerEngine::Strings5($t) => $body,
            TunerEngine::Strings6($t) => $body,
            TunerEngine::Strings7($t) => $body,
            TunerEngine::Strings8($t) => $body,
            TunerEngine::Strings9($t) => $body,
            TunerEngine::Strings10($t) => $body,
            TunerEngine::Strings11($t) => $body,
            TunerEngine::Strings12($t) => $body,
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => unreachable!(),
        }
    };
}

#[inline]
fn distinct_midis(midis: &[i32]) -> usize {
    let mut unique = 0usize;
    for (i, &m) in midis.iter().enumerate() {
        if !midis[..i].contains(&m) {
            unique += 1;
        }
    }
    unique
}

/// Shared Auto Capo eligibility predicate: non-chromatic, 3..=12 strings,
/// and at least 3 distinct integer MIDI pitches.
#[inline]
pub(super) fn supports_auto_capo(cfg: &RuntimeConfig) -> bool {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    cfg.instrument != 3
        && (3..=MAX_STRINGS).contains(&n)
        && distinct_midis(&cfg.string_midis[..n]) >= 3
}

/// Return true when any configured target pitch (including any manual `capo_fret`
/// equal-tempered fret shift) exceeds Chorda's 1200 Hz ceiling.
#[inline]
fn has_high_target_above_chorda_cap(cfg: &RuntimeConfig) -> bool {
    let n = (cfg.num_strings as usize).min(MAX_STRINGS);
    let scale = 2.0_f64.powf(cfg.capo_fret.min(12) as f64 / 12.0);
    cfg.string_midis[..n]
        .iter()
        .any(|&m| midi_to_hz(m, cfg.a4_milli_hz, cfg.temperament) * scale > 1160.0)
}

impl TunerEngine {
    pub(super) fn new_for_config(
        cfg: &RuntimeConfig,
        floor: f32,
        auto_capo: bool,
        use_bass_band: bool,
    ) -> Self {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        // Note: `auto_capo == true` on presets whose capoed pitch exceeds 1200 Hz
        // remains capped by chorda v0.2.2 (1200 Hz).
        let effective_auto_capo = auto_capo && supports_auto_capo(cfg);
        if cfg.instrument == 3
            || n == 0
            || (!effective_auto_capo && has_high_target_above_chorda_cap(cfg))
        {
            return TunerEngine::Chromatic(Chromatic::new(floor));
        }
        if !effective_auto_capo && cfg.instrument == 0 && n == 6 && !use_bass_band {
            return TunerEngine::Guitar6Fixed(Tracker::new(floor));
        }
        macro_rules! build {
            ($variant:ident) => {
                TunerEngine::$variant(if effective_auto_capo {
                    AutoTuner::new(floor)
                } else {
                    AutoTuner::new_fixed(floor)
                })
            };
        }
        match n {
            1 => build!(Strings1),
            2 => build!(Strings2),
            3 => build!(Strings3),
            4 => build!(Strings4),
            5 => build!(Strings5),
            6 => build!(Strings6),
            7 => build!(Strings7),
            8 => build!(Strings8),
            9 => build!(Strings9),
            10 => build!(Strings10),
            11 => build!(Strings11),
            _ => build!(Strings12),
        }
    }

    pub(super) fn matches_config(
        &self,
        cfg: &RuntimeConfig,
        auto_capo: bool,
        use_bass_band: bool,
    ) -> bool {
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let effective_auto_capo = auto_capo && supports_auto_capo(cfg);
        if cfg.instrument == 3
            || n == 0
            || (!effective_auto_capo && has_high_target_above_chorda_cap(cfg))
        {
            return matches!(self, TunerEngine::Chromatic(_));
        }
        if !effective_auto_capo && cfg.instrument == 0 && n == 6 && !use_bass_band {
            return matches!(self, TunerEngine::Guitar6Fixed(_));
        }
        let count = match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => return false,
            TunerEngine::Strings1(_) => 1,
            TunerEngine::Strings2(_) => 2,
            TunerEngine::Strings3(_) => 3,
            TunerEngine::Strings4(_) => 4,
            TunerEngine::Strings5(_) => 5,
            TunerEngine::Strings6(_) => 6,
            TunerEngine::Strings7(_) => 7,
            TunerEngine::Strings8(_) => 8,
            TunerEngine::Strings9(_) => 9,
            TunerEngine::Strings10(_) => 10,
            TunerEngine::Strings11(_) => 11,
            TunerEngine::Strings12(_) => 12,
        };
        count == n && self.is_auto_capo() == effective_auto_capo
    }

    pub(super) fn is_chromatic(&self) -> bool {
        matches!(self, TunerEngine::Chromatic(_))
    }

    pub(super) fn is_auto_capo(&self) -> bool {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => false,
            other => for_strings!(other, t => t.is_auto_capo()),
        }
    }

    pub(super) fn release(&mut self) {
        match self {
            TunerEngine::Chromatic(c) => c.release(),
            TunerEngine::Guitar6Fixed(t) => t.release(),
            other => for_strings!(other, t => t.release()),
        }
    }

    /// Reset `Survey` and pitch continuity while preserving `auto_capo` mode.
    pub(super) fn reset_survey(&mut self) {
        match self {
            TunerEngine::Chromatic(c) => c.release(),
            TunerEngine::Guitar6Fixed(t) => t.release(),
            other => {
                if for_strings!(other, t => t.is_auto_capo()) {
                    for_strings!(other, t => {
                        t.set_auto_capo(false);
                        t.set_auto_capo(true);
                    });
                } else {
                    for_strings!(other, t => t.release());
                }
            }
        }
    }

    pub(super) fn detected_capo(&self) -> Option<u8> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => for_strings!(other, t => t.detected_capo()),
        }
    }

    pub(super) fn capo_status(&self) -> Option<CapoStatus> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => Some(for_strings!(other, t => t.capo_status())),
        }
    }

    pub(super) fn string_cents(&self, index: usize) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(_) | TunerEngine::Guitar6Fixed(_) => None,
            other => for_strings!(other, t => t.string_cents(index)),
        }
    }

    pub(super) fn pitch_hz(&self) -> Option<f64> {
        match self {
            TunerEngine::Chromatic(c) => c.pitch_hz(),
            TunerEngine::Guitar6Fixed(t) => t.measurement.map(|m| m.hz),
            other => for_strings!(other, t => t.pitch_hz()),
        }
    }

    pub(super) fn noise_floor_rms(&self) -> f32 {
        match self {
            TunerEngine::Chromatic(c) => c.noise_floor_rms,
            TunerEngine::Guitar6Fixed(t) => t.noise_floor_rms,
            other => for_strings!(other, t => t.noise_floor_rms()),
        }
    }

    pub(super) fn measurement(&self) -> Option<chorda::Measurement> {
        match self {
            TunerEngine::Chromatic(c) => c.measurement,
            TunerEngine::Guitar6Fixed(t) => t.measurement,
            _ => None,
        }
    }
}

/// Parabolic log-power peak near `center_hz` within `±half_bins` of `psd[2..512]`.
#[inline]
fn psd_peak_near(psd: &[f64], df: f64, center_hz: f64, half_bins: usize) -> (f64, f64) {
    let len = psd.len();
    if df <= 0.0 || center_hz <= 0.0 || len < 5 {
        return (0.0, center_hz);
    }
    let k0 = (center_hz / df).round() as isize;
    if k0 < 0 || k0 as usize >= len.saturating_sub(1) {
        return (0.0, center_hz);
    }
    let lo = (k0 - half_bins as isize).max(2) as usize;
    let hi = (k0 + half_bins as isize).min(len as isize - 2) as usize;
    if lo > hi {
        return (0.0, center_hz);
    }
    let mut best = lo;
    let mut best_p = -1.0_f64;
    for k in lo..=hi {
        if psd[k] > best_p {
            best_p = psd[k];
            best = k;
        }
    }
    if best_p <= 0.0 || best == 0 || best + 1 >= len {
        return (best_p.max(0.0), best as f64 * df);
    }
    let y0 = psd[best - 1].max(1e-24).ln();
    let y1 = psd[best].max(1e-24).ln();
    let y2 = psd[best + 1].max(1e-24).ln();
    let dn = y0 - 2.0 * y1 + y2;
    let shift = if dn.abs() > 1e-12 {
        (0.5 * (y0 - y2) / dn).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    (best_p, (best as f64 + shift) * df)
}

#[inline]
fn psd_bin_near(psd: &[f64], df: f64, hz: f64) -> f64 {
    let len = psd.len();
    let k = (hz / df).round() as isize;
    if k >= 2 && (k as usize) < len.saturating_sub(1) {
        psd[k as usize]
    } else {
        0.0
    }
}

/// Guard (b): reject stationary 50/60 Hz mains hum lacking harmonic content.
#[inline]
fn is_mains_hum(psd: &[f64], df: f64, hz: f64) -> bool {
    let near_50 = (48.2..=51.8).contains(&hz);
    let near_60 = (58.2..=61.8).contains(&hz);
    if !near_50 && !near_60 {
        return false;
    }
    let (p1, _) = psd_peak_near(psd, df, hz, 2);
    if p1 <= 1e-12 {
        return false;
    }
    let (p2, _) = psd_peak_near(psd, df, hz * 2.0, 2);
    let (p3, _) = psd_peak_near(psd, df, hz * 3.0, 2);
    if (p2 + p3) / p1 >= 0.04 {
        return false;
    }
    // A bass note whose H2 lands near 50/60 Hz (e.g. B0 H2 = 61.74 Hz) still carries
    // an aligned H3 at 1.5 * H2 (92.61 Hz) late in decay; pure mains hum does not.
    let target_15 = hz * 1.5;
    let (p15, f15) = psd_peak_near(psd, df, target_15, 2);
    if p15 > 0.04 * p1 && f15 > 0.0 && (1200.0 * (f15 / target_15).log2()).abs() <= 35.0 {
        return false;
    }
    true
}

/// Guard (a): dual-odd sub-octave recovery when H1 is suppressed (e.g. missing-fundamental E2).
/// Requires both 3rd and 5th odd harmonics as sharp, aligned spectral peaks above a skirt-free floor
/// so ringing lower strings (`adv_unmuted_arpeggio`) and pure-sine sympathetic tones (`E4+sympE3`)
/// never trigger a false sub-octave drop.
#[inline]
fn dual_odd_sub_octave(psd: &[f64], df: f64, hz: f64, min_freq_hz: f64) -> Option<f64> {
    let half = hz * 0.5;
    if half < min_freq_hz || half < 23.0 {
        return None;
    }
    let (p1, _) = psd_peak_near(psd, df, half, 2);
    let (p2, f2) = psd_peak_near(psd, df, hz, 2);
    let (p3, f3) = psd_peak_near(psd, df, half * 3.0, 2);
    let (p4, _) = psd_peak_near(psd, df, hz * 2.0, 2);
    let (p5, f5) = psd_peak_near(psd, df, half * 5.0, 2);
    if p2 <= 1e-12 || f2 <= 0.0 {
        return None;
    }
    // Check floor away from H2's Hann skirt (3.5× / 4.5× / 5.5× half).
    let n_a = psd_bin_near(psd, df, half * 3.5);
    let n_b = psd_bin_near(psd, df, half * 4.5);
    let n_c = psd_bin_near(psd, df, half * 5.5);
    let local_min = n_a.min(n_b).min(n_c).max(1e-12);
    let noise_floor = (local_min * 3.0 + 1e-12).max(p2 * 1e-7);
    let k3 = (half * 3.0 / df).round() as usize;
    let k5 = (half * 5.0 / df).round() as usize;
    let p3_peak = k3 >= 2 && k3 + 2 < psd.len() && p3 > psd[k3 - 2] && p3 > psd[k3 + 2];
    let p5_peak = k5 >= 2 && k5 + 2 < psd.len() && p5 > psd[k5 - 2] && p5 > psd[k5 + 2];
    if !p3_peak || !p5_peak {
        return None;
    }
    if p3 <= noise_floor * 20.0 || p5 <= noise_floor * 20.0 {
        return None;
    }
    if p3 <= p2 * 1e-3 || p5 <= p2 * 5e-5 {
        return None;
    }
    // Odd partials must align with exact harmonics of `f2 / 2` (allowing modest B stretch).
    let f_half = f2 * 0.5;
    let err3_c = (1200.0 * (f3 / (3.0 * f_half)).log2()).abs();
    let err5_c = (1200.0 * (f5 / (5.0 * f_half)).log2()).abs();
    if err3_c > 15.0 || err5_c > 25.0 {
        return None;
    }
    let odd_power = p1 + p3 + p5;
    let even_power = p2 + p4 + 1e-12;
    let half_in_hum = (46.0..=64.0).contains(&half) && min_freq_hz >= 40.0;
    let odd_ratio_min = if half_in_hum { 0.25 } else { 0.008 };
    (odd_power / even_power > odd_ratio_min).then_some(f_half)
}

/// Guard (d): fast PSD-only stiff-string inharmonicity `B` de-stretching (`n = 1..=5`, 0 alloc).
/// Returns `(stretch_factor, next_b_ema, next_b_ema_valid)` where `stretch_factor` is a pure
/// dimensionless multiplier applied to Chorda's smoothed pitch estimate so zero single-hop FFT
/// jitter leaks into steady tones when `B == 0` or when `< 3` clean partials are visible.
fn destretch_factor_psd(
    psd: &[f64],
    df: f64,
    approx_f0_hz: f64,
    min_bin: usize,
    b_ema: f64,
    b_ema_valid: bool,
    can_update_b: bool,
) -> (f64, f64, bool) {
    let mut ns = [0usize; 8];
    let mut f_peaks = [0.0_f64; 8];
    let mut powers = [0.0_f64; 8];
    let mut count = 0usize;
    let b_hint = if b_ema_valid { b_ema.clamp(B_MIN, B_MAX) } else { 0.00015 };
    let max_n = if approx_f0_hz < 60.0 { 8 } else { 5 };

    for n in 1..=max_n {
        let nominal = approx_f0_hz * n as f64;
        if nominal < min_bin as f64 * df {
            continue;
        }
        if nominal >= 500.0 * df {
            break;
        }
        let stretch_center = nominal * (1.0 + b_hint * (n * n) as f64).sqrt();
        let half_bins = ((stretch_center * 0.015) / df).ceil().max(1.0).min(4.0) as usize;
        let (power, f_peak) = psd_peak_near(psd, df, stretch_center, half_bins);
        if power <= 1e-12 || f_peak <= 0.0 {
            continue;
        }
        let dev_c = (1200.0 * (f_peak / stretch_center).log2()).abs();
        if dev_c > 22.0 {
            continue;
        }
        let lo_v = psd_bin_near(psd, df, nominal - 0.5 * approx_f0_hz);
        let hi_v = psd_bin_near(psd, df, nominal + 0.5 * approx_f0_hz);
        let valley = if lo_v > 0.0 && hi_v > 0.0 {
            0.5 * (lo_v + hi_v) + 1e-12
        } else {
            lo_v.max(hi_v) + 1e-12
        };
        let snr = power / valley;
        if snr > 10.0 {
            ns[count] = n;
            f_peaks[count] = f_peak;
            powers[count] = power;
            count += 1;
        }
    }
    if count < 2 {
        return (1.0, b_ema, b_ema_valid);
    }

    let mut b_use = if b_ema_valid { b_ema.clamp(B_MIN, B_MAX) } else { 0.0 };
    let mut valid_out = b_ema_valid;
    if can_update_b && count >= 3 {
        let regress = |skip: Option<usize>| -> Option<(f64, f64, usize)> {
            let (mut sw, mut swx, mut swy, mut swxx, mut swxy, mut used) =
                (0.0, 0.0, 0.0, 0.0, 0.0, 0usize);
            for i in 0..count {
                if skip == Some(i) {
                    continue;
                }
                let n = ns[i] as f64;
                let x = n * n;
                let y = (f_peaks[i] / n).powi(2);
                let w = powers[i].sqrt();
                sw += w;
                swx += w * x;
                swy += w * y;
                swxx += w * x * x;
                swxy += w * x * y;
                used += 1;
            }
            if used < 3 {
                return None;
            }
            let denom = sw * swxx - swx * swx;
            if denom.abs() < 1e-9 {
                return None;
            }
            let intercept = (swxx * swy - swx * swxy) / denom;
            let slope = (sw * swxy - swx * swy) / denom;
            if intercept <= 0.0 || !intercept.is_finite() || !slope.is_finite() {
                return None;
            }
            let f0_reg = intercept.sqrt();
            if (1200.0 * (f0_reg / approx_f0_hz).log2()).abs() > 25.0 {
                return None;
            }
            let b_raw = (slope / intercept).clamp(B_MIN, B_MAX);
            let (mut max_r, mut worst_i) = (0.0_f64, 0usize);
            for i in 0..count {
                if skip == Some(i) {
                    continue;
                }
                let n = ns[i] as f64;
                let pred = n * f0_reg * (1.0 + b_raw * n * n).sqrt();
                let r = (1200.0 * (f_peaks[i] / pred).log2()).abs();
                if r > max_r {
                    max_r = r;
                    worst_i = i;
                }
            }
            Some((b_raw, max_r, worst_i))
        };
        let accepted = regress(None).and_then(|(b_raw, mr, wi)| {
            if mr < 3.0 {
                Some(b_raw)
            } else if count >= 4 {
                regress(Some(wi)).and_then(|(b2, r2, _)| (r2 < 3.0).then_some(b2))
            } else {
                None
            }
        });
        if let Some(b_raw) = accepted {
            b_use = if valid_out {
                (b_use + B_EMA_ALPHA * (b_raw - b_use)).clamp(B_MIN, B_MAX)
            } else {
                b_raw
            };
            valid_out = true;
        }
    }

    if !valid_out || b_use <= 1e-8 {
        return (1.0, b_use, valid_out);
    }

    // Pure dimensionless ratio of B-corrected vs unstretched harmonic weights:
    // removes systematic partial stretching without leaking single-hop FFT jitter.
    // When a low-bass fundamental's 2nd harmonic sits inside the 50/60 Hz mains-hum
    // band (e.g. 5-string bass B0: 2*30.87 = 61.74 Hz beating against 60 Hz hum),
    // compute the de-stretched fundamental directly from the hum-free higher partials
    // (`n >= 3`) when at least two clean upper partials are present.
    let h2 = 2.0 * approx_f0_hz;
    let h2_near_hum = approx_f0_hz < 35.0
        && ((48.0..=52.0).contains(&h2) || (58.0..=62.5).contains(&h2));
    if h2_near_hum {
        let (mut num_clean, mut den_clean, mut clean_n) = (0.0_f64, 0.0_f64, 0usize);
        for i in 0..count {
            let n = ns[i] as f64;
            if ns[i] < 3 {
                continue;
            }
            let w = powers[i].sqrt() * n.min(4.0 / n);
            let corr_i = f_peaks[i] / (n * (1.0 + b_use * n * n).sqrt());
            num_clean += w * corr_i;
            den_clean += w;
            clean_n += 1;
        }
        if clean_n >= 2 && den_clean > 1e-18 {
            let f0_clean = num_clean / den_clean;
            if f0_clean.is_finite() && (1200.0 * (f0_clean / approx_f0_hz).log2()).abs() <= 15.0 {
                return ((f0_clean / approx_f0_hz).clamp(0.990, 1.010), b_use, valid_out);
            }
        }
    }
    let (mut num_b, mut num_raw, mut den) = (0.0_f64, 0.0_f64, 0.0_f64);
    for i in 0..count {
        let n = ns[i] as f64;
        let w = powers[i].sqrt() * n.min(4.0 / n);
        let raw_i = f_peaks[i] / n;
        let corr_i = raw_i / (1.0 + b_use * n * n).sqrt();
        num_b += w * corr_i;
        num_raw += w * raw_i;
        den += w;
    }
    if den > 1e-18 && num_raw > 1e-18 {
        let factor = (num_b / num_raw).clamp(0.995, 1.0);
        if factor.is_finite() {
            return (factor, b_use, valid_out);
        }
    }
    (1.0, b_use, valid_out)
}

impl TonusPipeline {
    pub(super) fn clear_acoustic_guards(&mut self) {
        self.prelock_hz = 0.0;
        self.prelock_accum_us = 0;
        self.b_ema = 0.0;
        self.b_ema_valid = false;
    }

    pub fn set_chorda(&mut self, enabled: bool) {
        self.capo_detect_mode = enabled;
        let floor = self.engine.noise_floor_rms();
        self.noise_floor_rms = floor;
        self.engine =
            TunerEngine::new_for_config(&self.cfg, floor, enabled, self.eff_use_bass_band);
        self.full_filled = 0;
        self.ring_48k_filled = 0;
        self.bass_filled = 0;
        self.chimed_mask = 0;
        self.clear_acoustic_guards();
        self.reset_lock();
    }

    /// Return `-2` when auto-capo is disabled or ineligible, `-1` while awaiting
    /// confirmation, or `0..=12` when a capo offset is confirmed.
    pub fn chorda_capo(&self) -> i32 {
        if !self.capo_detect_mode
            || !supports_auto_capo(&self.cfg)
            || self.engine.is_chromatic()
            || !self.engine.is_auto_capo()
        {
            return -2;
        }
        self.engine.detected_capo().map_or(-1, i32::from)
    }

    pub fn chorda_string_cents(&self, index: usize) -> Option<f64> {
        if !self.engine.is_auto_capo() || !supports_auto_capo(&self.cfg) {
            return None;
        }
        self.engine.string_cents(index)
    }

    /// Return the latest zero-alloc Auto Capo estimate mapped from Chorda's `CapoStatus`.
    #[inline]
    pub fn capo_estimate(&self) -> CapoEstimate {
        if !self.capo_detect_mode
            || !supports_auto_capo(&self.cfg)
            || self.engine.is_chromatic()
            || !self.engine.is_auto_capo()
        {
            return CapoEstimate {
                state: CAPO_STATE_IDLE,
                active_mode: 0,
                ..Default::default()
            };
        }
        let Some(s) = self.engine.capo_status() else {
            return CapoEstimate {
                state: CAPO_STATE_IDLE,
                active_mode: 0,
                ..Default::default()
            };
        };
        let state = if s.disputed {
            CAPO_STATE_AMBIGUOUS
        } else if let Some(k) = s.confirmed {
            if k == 0 { CAPO_STATE_NO_CAPO } else { CAPO_STATE_DETECTED }
        } else {
            CAPO_STATE_NEED_MORE
        };
        CapoEstimate {
            state,
            estimated_capo: s.confirmed.unwrap_or(0),
            runner_up_capo: s.runner_up,
            matched_count: s.matched_count,
            unmatched_count: s.unmatched_count,
            observation_count: s.observation_count,
            active_mode: 1,
            _pad0: 0,
            huber_mean_cc: 0,
            margin: s.margin,
            matched_string_mask: s.matched_mask,
            distinguishing_string_mask: s.distinguishing_mask,
        }
    }

    /// Enable or disable explicit Auto Capo detection mode (resets `Survey` on change).
    pub fn set_capo_detect_mode(&mut self, enabled: bool) {
        self.capo_detect_mode = enabled;
        let floor = self.engine.noise_floor_rms();
        self.noise_floor_rms = floor;
        if !self.engine.matches_config(&self.cfg, enabled, self.eff_use_bass_band) {
            self.engine =
                TunerEngine::new_for_config(&self.cfg, floor, enabled, self.eff_use_bass_band);
        }
        self.chimed_mask = 0;
        self.clear_acoustic_guards();
        self.reset_lock();
    }

    /// Reset accumulated Auto Capo observations while preserving `capo_detect_mode`.
    pub fn reset_capo_detector(&mut self) {
        self.engine.reset_survey();
        self.chimed_mask = 0;
        self.clear_acoustic_guards();
        self.reset_lock();
    }

    pub(super) fn chorda_hop(&mut self, eff_sr: f64, bass_win_len: usize, df: f64, rms: f64, reference: f32, dt: u64) -> bool {
        let cfg = self.cfg;
        let prior = self.chorda_capo();
        let is_chromatic = self.engine.is_chromatic();
        let auto_capo = self.engine.is_auto_capo() && supports_auto_capo(&cfg);
        let is_guitar6_fixed = matches!(self.engine, TunerEngine::Guitar6Fixed(_));
        let n = (cfg.num_strings as usize).min(MAX_STRINGS);
        let mut targets = [0.0; MAX_STRINGS];
        for (i, t) in targets[..n].iter_mut().enumerate() {
            *t = midi_to_hz(cfg.string_midis[i], cfg.a4_milli_hz, cfg.temperament);
        }
        if !auto_capo && cfg.capo_fret > 0 {
            let scale = 2.0_f64.powf(cfg.capo_fret.min(12) as f64 / 12.0);
            for t in &mut targets[..n] {
                *t *= scale;
            }
        }
        let a4_hz = (cfg.a4_milli_hz as f64).clamp(415_000.0, 466_000.0) / 1000.0;
        let tol_cents = cfg.tolerance_centi_cents as f64 / 100.0;
        let tones = &self.ref_tones_cache[..self.ref_tones_cache_len];
        self.last_chime_mask_active = self.synth.chime_active();
        self.last_n_harmonics = 0;
        self.last_best_score = 0.0;
        self.last_raw_confidence = 0.0;

        // Guard (b) pre-filter: reject dominant stationary 50/60 Hz mains hum
        // BEFORE feeding Chorda / Capo Survey so hum never records a false capo vote.
        let (mut strongest_p, mut strongest_k) = (0.0_f64, 0usize);
        for k in 3..512usize {
            if self.last_chime_mask_active && chorda::is_chime_freq(k as f64 * df) {
                continue;
            }
            if self.psd_buf[k] > strongest_p {
                strongest_p = self.psd_buf[k];
                strongest_k = k;
            }
        }
        if strongest_k >= 3 && strongest_p > 1e-12 {
            let y0 = self.psd_buf[strongest_k - 1].max(1e-24).ln();
            let y1 = self.psd_buf[strongest_k].max(1e-24).ln();
            let y2 = self.psd_buf[strongest_k + 1].max(1e-24).ln();
            let dn = y0 - 2.0 * y1 + y2;
            let shift = if dn.abs() > 1e-12 {
                (0.5 * (y0 - y2) / dn).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            let dom_hz = (strongest_k as f64 + shift) * df;
            if is_mains_hum(&self.psd_buf, df, dom_hz) {
                self.engine.release();
                self.clear_acoustic_guards();
                self.reset_lock();
                self.last_raw_hz = dom_hz as f32;
                self.last_gate_state = 8;
                self.last_reject_reason = 8;
                self.commit_silent(SIGNAL_NOISE);
                return false;
            }
        }
        let bleed = |hz| {
            self.blank_rem_us > 0
                || (self.last_chime_mask_active && chorda::is_chime_freq(hz))
                || (cfg.route_is_speaker
                    && self.ref_tail_rem_us > 0
                    && reference > 1e-4
                    && (self.ref_chord_tail_rem_us > 0 || Self::matches_active_ref_tone(tones, hz))
                    && rms <= reference as f64)
        };
        let power: &[f64; 513] = self.psd_buf[..513].try_into().unwrap();
        let manual = usize::try_from(cfg.manual_string_index).ok().filter(|&i| i < n);
        let decision = match &mut self.engine {
            TunerEngine::Chromatic(c) => c.process(
                ChromaticHop {
                    power,
                    bin_hz: df,
                    rms,
                    a4_hz,
                    tolerance_cents: tol_cents,
                    noise_gate_rms: cfg.noise_gate_rms,
                    ignore_chime: self.last_chime_mask_active,
                },
                bleed,
            ),
            TunerEngine::Guitar6Fixed(t) => t.process(
                Hop {
                    power,
                    bin_hz: df,
                    rms,
                    targets_hz: std::array::from_fn(|i| targets[i]),
                    manual,
                    tolerance_cents: tol_cents,
                    noise_gate_rms: cfg.noise_gate_rms,
                },
                bleed,
            ),
            other => {
                macro_rules! run {
                    ($t:ident) => {
                        $t.process(
                            Hop {
                                power,
                                bin_hz: df,
                                rms,
                                targets_hz: std::array::from_fn(|i| targets[i]),
                                manual,
                                tolerance_cents: tol_cents,
                                noise_gate_rms: cfg.noise_gate_rms,
                            },
                            bleed,
                        )
                    };
                }
                for_strings!(other, t => run!(t))
            }
        };
        self.noise_floor_rms = self.engine.noise_floor_rms();
        if let Some(m) = self.engine.measurement() {
            self.last_best_score = m.score;
            self.last_n_harmonics = m.harmonics;
            self.last_raw_confidence = m.confidence;
        }
        let raw = self.engine.pitch_hz();
        self.last_raw_hz = raw.unwrap_or(0.0) as f32;

        // Guard (b): reject stationary 50/60 Hz mains hum lacking harmonic content.
        let hum_rejected = raw
            .filter(|_| !matches!(decision, Decision::Silent | Decision::Muted | Decision::Noise))
            .is_some_and(|check_hz| is_mains_hum(&self.psd_buf, df, check_hz));
        if hum_rejected {
            self.clear_acoustic_guards();
            self.reset_lock();
            self.last_gate_state = 8;
            self.last_reject_reason = 8;
            self.commit_silent(SIGNAL_NOISE);
            return false;
        }

        // Guard (c): track pre-lock pitch stability across Identifying + early Locked hops.
        // Bypassed completely once locked so real-time tracking & bends have zero lag.
        if !self.has_lock && !matches!(decision, Decision::Silent | Decision::Muted | Decision::Noise) {
            if let Some(obs_hz) = raw.filter(|&h| h > 0.0) {
                if self.prelock_hz > 0.0 && (1200.0 * (obs_hz / self.prelock_hz).log2()).abs() <= PRELOCK_TOL_CENTS {
                    self.prelock_accum_us = self.prelock_accum_us.saturating_add(dt);
                } else {
                    self.prelock_hz = obs_hz;
                    self.prelock_accum_us = dt;
                }
            }
        }

        match decision {
            Decision::Silent => {
                self.clear_acoustic_guards();
                self.reset_lock();
                self.last_gate_state = 1;
                self.last_reject_reason = 1;
                self.commit_silent(SIGNAL_SILENT);
                return false;
            }
            Decision::Muted => {
                self.clear_acoustic_guards();
                self.reset_lock();
                self.last_gate_state = 2;
                self.last_reject_reason = 2;
                self.commit_silent(SIGNAL_MUTED);
                return false;
            }
            Decision::Noise => {
                self.clear_acoustic_guards();
                self.reset_lock();
                self.last_gate_state = 8;
                self.last_reject_reason = 8;
                self.commit_silent(SIGNAL_NOISE);
                return false;
            }
            _ => {}
        }
        if auto_capo {
            let k = self.chorda_capo();
            if k < 0 {
                self.last_gate_state = 10;
                self.last_reject_reason = 10;
                self.commit_identifying();
                return false;
            }
            if k != prior {
                self.chimed_mask = 0;
                self.reset_lock();
            }
            let scale = 2.0_f64.powf(k as f64 / 12.0);
            for target in &mut targets[..n] {
                *target *= scale;
            }
        }
        if decision == Decision::Identifying {
            self.last_gate_state = 10;
            self.last_reject_reason = 10;
            self.commit_identifying();
            return false;
        }
        if let Decision::WrongString { target } = decision {
            let hz = raw.unwrap_or(0.0);
            let midi = if hz > 0.0 {
                (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32
            } else {
                0
            };
            let conf = if self.last_raw_confidence > 0.0 { self.last_raw_confidence } else { 0.85 };
            self.reset_lock();
            self.last_raw_hz = hz as f32;
            self.last_raw_confidence = conf;
            self.last_matched_idx = target as i32;
            self.last_target_hz = targets[target] as f32;
            self.last_midi = midi;
            self.last_signal_state = SIGNAL_WRONG_STRING;
            self.last_gate_state = 12;
            self.last_reject_reason = 0;
            self.emitted = EmittedDecision::WrongString {
                target_idx: target as i32,
                target_hz: targets[target] as f32,
                detected_hz: hz as f32,
                detected_midi: midi,
                confidence: conf,
            };
            return false;
        }
        let Decision::Locked { index, mut hz, mut cents, direction: mut dir, acquired } = decision else {
            unreachable!("only locked decisions remain");
        };
        if !self.has_lock && self.prelock_accum_us < PRELOCK_HOLD_US {
            self.last_gate_state = 10;
            self.last_reject_reason = 10;
            self.commit_identifying();
            return false;
        }
        if acquired {
            self.lock_hold_us = 0;
            self.out_of_tune_accum_us = 0;
            self.in_tune_accum_us = 0;
            self.b_ema = 0.0;
            self.b_ema_valid = false;
        }

        // Guard (a): dual-odd sub-octave recovery (e.g. missing-fundamental E2 locked at E3).
        let mut eff_index = index;
        if !is_chromatic && !auto_capo && manual.is_none() {
            if let Some(half) = dual_odd_sub_octave(&self.psd_buf, df, hz, self.eff_min_freq_hz) {
                hz = half;
                let mut best = (0usize, f64::INFINITY);
                for (i, &t) in targets[..n].iter().enumerate() {
                    let dc = (1200.0 * (hz / t).log2()).abs();
                    if dc < best.1 {
                        best = (i, dc);
                    }
                }
                eff_index = best.0;
            }
        }

        // Guard (d): fast PSD-only stiff-string inharmonicity B de-stretching.
        // Measure physical wire stiffness B during high-SNR sustain, then freeze so
        // late-decay 50/60 Hz hum beating cannot modulate B.
        let _ = (eff_sr, bass_win_len);
        let (min_b_us, max_b_us, min_bin) = if self.eff_use_bass_band {
            (40_000, 300_000, 3)
        } else {
            (100_000, 450_000, 9)
        };
        let can_update_b = self.has_lock
            && !acquired
            && self.lock_hold_us >= min_b_us
            && (!self.b_ema_valid || self.lock_hold_us <= max_b_us);
        let (stretch_factor, next_b, next_b_valid) = destretch_factor_psd(
            &self.psd_buf,
            df,
            hz,
            min_bin,
            self.b_ema,
            self.b_ema_valid,
            can_update_b,
        );
        self.b_ema = next_b;
        self.b_ema_valid = next_b_valid;
        hz *= stretch_factor;

        let (idx, target, midi) = if is_chromatic && (cfg.instrument == 3 || n == 0) {
            let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
            let target = midi_to_hz(midi, cfg.a4_milli_hz, cfg.temperament);
            cents = 1200.0 * (hz / target).log2();
            dir = if cents.abs() <= tol_cents {
                3
            } else if cents < 0.0 {
                1
            } else {
                2
            };
            (-1, target, midi)
        } else if is_chromatic {
            // High-pitch fixed presets (e.g. mandolin capo 12 > 1160 Hz) route
            // through Chromatic (full 23.5..=1600 Hz band) and map back onto targets[..n].
            let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
            let mapped = if let Some(m) = manual {
                let c_m = (1200.0 * (hz / targets[m]).log2()).abs();
                let other_hit = (0..n)
                    .any(|i| i != m && (1200.0 * (hz / targets[i]).log2()).abs() <= 90.0);
                if c_m > 230.0 && other_hit {
                    let conf = if self.last_raw_confidence > 0.0 {
                        self.last_raw_confidence
                    } else {
                        0.85
                    };
                    self.reset_lock();
                    self.last_raw_hz = hz as f32;
                    self.last_raw_confidence = conf;
                    self.last_matched_idx = m as i32;
                    self.last_target_hz = targets[m] as f32;
                    self.last_midi = midi;
                    self.last_signal_state = SIGNAL_WRONG_STRING;
                    self.last_gate_state = 12;
                    self.last_reject_reason = 0;
                    self.emitted = EmittedDecision::WrongString {
                        target_idx: m as i32,
                        target_hz: targets[m] as f32,
                        detected_hz: hz as f32,
                        detected_midi: midi,
                        confidence: conf,
                    };
                    return false;
                }
                m
            } else {
                let mut best = (0usize, f64::INFINITY);
                for (i, &t) in targets[..n].iter().enumerate() {
                    let dc = (1200.0 * (hz / t).log2()).abs();
                    if dc < best.1 {
                        best = (i, dc);
                    }
                }
                if best.1 > 260.0 {
                    self.last_gate_state = 10;
                    self.last_reject_reason = 10;
                    self.commit_identifying();
                    return false;
                }
                best.0
            };
            let target = targets[mapped];
            cents = 1200.0 * (hz / target).log2();
            dir = if cents.abs() <= tol_cents {
                3
            } else if cents < 0.0 {
                1
            } else {
                2
            };
            (mapped as i32, target, midi)
        } else {
            let target = targets[eff_index];
            let midi = (69.0 + 12.0 * (hz / a4_hz).log2()).round() as i32;
            if !is_guitar6_fixed || eff_index != index || next_b_valid {
                cents = 1200.0 * (hz / target).log2();
                dir = if cents.abs() <= tol_cents {
                    3
                } else if cents < 0.0 {
                    1
                } else {
                    2
                };
            }
            (eff_index as i32, target, midi)
        };
        let conf = if self.last_raw_confidence > 0.0 {
            self.last_raw_confidence
        } else {
            0.85
        };
        let in_tune = dir == 3;
        self.has_lock = true;
        self.last_raw_confidence = conf;
        self.last_matched_idx = idx;
        self.last_freq_hz = hz as f32;
        self.last_target_hz = target as f32;
        self.last_cents = cents as f32;
        self.last_confidence = conf;
        self.last_midi = midi;
        self.last_dir = dir as u64;
        self.last_signal_state = SIGNAL_PITCH;
        self.last_decay_frozen = false;
        self.last_gate_state = 12;
        self.last_reject_reason = 0;
        self.lock_hold_us += dt;
        self.emitted = EmittedDecision::Locked {
            idx,
            freq_hz: hz as f32,
            target_hz: target as f32,
            cents: cents as f32,
            confidence: conf,
            midi,
            dir,
            decay_frozen: false,
        };
        self.sequencer.record_mic_observation(midi, conf, self.sample_rate);
        self.in_tune_accum_us = if in_tune { self.in_tune_accum_us + dt } else { 0 };
        if cents.abs() > tol_cents + 2.0 {
            self.out_of_tune_accum_us += dt;
            if self.out_of_tune_accum_us >= CHIME_UNLATCH_HOLD_US {
                self.set_string_chimed(idx, false);
            }
        } else {
            self.out_of_tune_accum_us = 0;
        }
        if cfg.sound_enabled
            && self.in_tune_accum_us >= 200_000
            && self.chime_cooldown_rem_us == 0
            && !self.is_string_chimed(idx)
        {
            self.set_string_chimed(idx, true);
            self.synth.trigger_chime();
            // Spectral rejection is active by default (chime_blank_ms = 0); arm
            // deaf blanking whenever speaker clients explicitly request > 0 ms.
            if cfg.route_is_speaker && cfg.chime_blank_ms > 0 {
                self.blank_rem_us = cfg.chime_blank_ms as u64 * 1000;
            }
            self.chime_cooldown_rem_us = 1_500_000;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chorda_scan_gates_output_and_preserves_shift_when_selecting_a_string() {
        for (rate, instrument, notes) in [(96_000, 1, [28, 33, 38, 43]), (44_100, 2, [67, 60, 64, 69])] {
            let mut pipe = TonusPipeline::new(rate).unwrap();
            let mut cfg = RuntimeConfig { instrument, num_strings: 4, ..RuntimeConfig::default() };
            cfg.string_midis[..4].copy_from_slice(&notes);
            pipe.set_config(cfg);
            assert_eq!(pipe.chorda_capo(), -2);
            pipe.set_chorda(true);
            let mut hop = vec![0.0; rate as usize / 50];
            for (index, note) in notes.into_iter().enumerate() {
                let hz = midi_to_hz(note + 2, cfg.a4_milli_hz, 0);
                for j in 0..20 {
                    let start = j * hop.len();
                    for (i, v) in hop.iter_mut().enumerate() {
                        let phase = std::f64::consts::TAU * hz * (i + start) as f64 / rate as f64;
                        *v = (0.1 * phase.sin() + 0.06 * (2.0 * phase).sin()) as f32;
                    }
                    let f = pipe.process_block(&hop, None);
                    if index < 2 {
                        assert_eq!(pipe.chorda_capo(), -1);
                        assert_eq!(pipe.chorda_string_cents(0), None);
                        assert_eq!((f.direction, f.matched_string_index), (0, -1));
                        assert!(!f.chime_triggered);
                    }
                    if index == 3 && j == 19 {
                        assert_eq!(pipe.chorda_capo(), 2);
                        assert_eq!((f.detected_midi, f.matched_string_index), (note + 2, 3));
                        assert!((f.target_frequency_hz - hz as f32).abs() < 0.01);
                    }
                }
                hop.fill(0.0);
                for _ in 0..8 {
                    pipe.process_block(&hop, None);
                }
            }
            for i in 0..notes.len() {
                assert!(pipe.chorda_string_cents(i).unwrap().abs() < 5.0);
            }
            cfg.manual_string_index = 1;
            pipe.set_config(cfg);
            assert_eq!(pipe.chorda_capo(), 2);
            pipe.set_chorda(true);
            assert_eq!(pipe.chorda_capo(), -1);
            pipe.set_chorda(false);
            assert_eq!(pipe.chorda_capo(), -2);
        }
    }

    #[test]
    fn reference_bleed_does_not_prime_acquisition() {
        let mut pipe = TonusPipeline::new(48_000).unwrap();
        let (hann, norm) = make_hann_window(FULL_WIN_N);
        let mut win = vec![0.0_f32; FULL_WIN_N];
        for (i, x) in win.iter_mut().enumerate() {
            *x = 0.1 * (std::f32::consts::TAU * 110.0 * i as f32 / 48_000.0).sin();
        }
        pipe.fft_full.compute_hann_psd(&win, &hann, norm, &mut pipe.psd_buf);
        let df = 48_000.0 / FULL_FFT_N as f64;
        pipe.ref_tail_rem_us = 250_000;
        pipe.ref_chord_tail_rem_us = 300_000;
        for _ in 0..3 {
            pipe.chorda_hop(48_000.0, BASS_WIN_N, df, 0.07, 0.2, 20_000);
            assert_eq!(pipe.last_signal_state, SIGNAL_MUTED);
        }
        pipe.ref_tail_rem_us = 0;
        pipe.chorda_hop(48_000.0, BASS_WIN_N, df, 0.07, 0.0, 20_000);
        assert_eq!(pipe.last_signal_state, SIGNAL_IDENTIFYING);
    }
}
