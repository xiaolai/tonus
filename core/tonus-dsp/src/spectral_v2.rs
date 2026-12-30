//! Zero-allocation 5-layer systematic spectral-harmonic pitch tracker (`tonus-dsp` v2).
//!
//! Layers:
//! - L1 `AmbientNoiseModel`: asymmetric per-bin ambient noise floor + self-chime C6/C7 mask
//! - L2 `SuperFluxOnset`: short-window log-mag positive flux onset detector + pre-onset residual PSD snapshot
//! - L3 `HarmonicScorer`: multi-hypothesis candidate pool (NSDF top-4 + excess-SNR spectral peaks {p, p/2, p/3}
//!   + continuity) scored by dB-capped Bayesian harmonic log-likelihood (H1..H8 + MDL penalties + midpoint penalty)
//! - L4 `TemporalTracker`: M=8 hypothesis tracker with octave-continuity transition prior (relaxed on onset)
//! - L5 `polish_f0_goertzel_huber`: 5-pt Goertzel parabolic polish on H1..H8 + Huber/IRLS `B_ema` fit (`B_init = 0`)

#![forbid(unsafe_code)]

use crate::harmonics::{goertzel_power, hum_is_rejected};
use std::f64::consts::PI;

pub const SPEC_BINS: usize = 1024;
pub const FULL_WIN_N: usize = 4096;
pub const FULL_FFT_N: usize = 8192;
pub const BASS_INIT_WIN_N: usize = 2048;
pub const BASS_WIN_N: usize = 3072;
pub const BASS_FFT_N: usize = 4096;
pub const FULL_SHORT_N: usize = 1024;
pub const BASS_SHORT_N: usize = 512;
const HIST_LEN: usize = 6;
const MIN_PSD_SLOTS: usize = 4;
const MIN_PSD_SLOT_HOPS: u32 = 80; // ~1.6 s per slot -> 6.4 s rolling history
const ENV_MIN_SLOTS: usize = 8;
const ENV_MIN_SLOT_HOPS: u32 = 20; // ~0.4 s per slot -> 3.2 s rolling history
const ENV_FLOOR_MIN: f64 = 0.0001; // -80 dBFS
const ENV_FLOOR_MAX: f64 = 0.15;   // -16.5 dBFS sanity cap (replaces old 0.008 / -42 dBFS cap)
const FLUX_HIST_LEN: usize = 25;
pub const MAX_CANDS: usize = 40;
pub const MAX_HYP: usize = 8;
pub const CHIME_MASK_TAIL_US: u64 = 350_000;

pub use chorda::is_chime_freq;

#[inline]
fn peak_psd(psd: &[f64], df: f64, target_hz: f64, tol_pct: f64) -> (f64, f64, usize, bool) {
    let bins = psd.len();
    let lo = ((target_hz * (1.0 - tol_pct) / df).floor() as isize).max(2) as usize;
    let hi = ((target_hz * (1.0 + tol_pct) / df).ceil() as isize).min(bins as isize - 3).max(lo as isize) as usize;
    let mut best = lo;
    let mut best_v = -1.0_f64;
    for k in lo..=hi {
        if psd[k] > best_v {
            best_v = psd[k];
            best = k;
        }
    }
    let is_local = psd[best] >= psd[best - 1] && psd[best] >= psd[best + 1];
    let y0 = (psd[best - 1] + 1e-24).ln();
    let y1 = (psd[best] + 1e-24).ln();
    let y2 = (psd[best + 1] + 1e-24).ln();
    let dn = y0 - 2.0 * y1 + y2;
    let sh = if dn.abs() > 1e-12 {
        (0.5 * (y0 - y2) / dn).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    (best_v, (best as f64 + sh) * df, best, is_local)
}

#[inline]
fn local_floor(psd: &[f64], k: usize) -> f64 {
    let bins = psd.len() as isize;
    let ki = k as isize;
    let mut vals = [0.0_f64; 24];
    let mut nv = 0usize;
    for d in -14isize..=14 {
        if d.abs() <= 2 {
            continue;
        }
        let kk = ki + d;
        if kk < 2 || kk >= bins {
            continue;
        }
        if nv < 24 {
            vals[nv] = psd[kk as usize];
            nv += 1;
        }
    }
    for i in 1..nv {
        let key = vals[i];
        let mut j = i;
        while j > 0 && vals[j - 1] > key {
            vals[j] = vals[j - 1];
            j -= 1;
        }
        vals[j] = key;
    }
    if nv > 0 { vals[nv / 3] } else { 1e-12 }
}

#[inline]
fn eff_floor_at(psd: &[f64], noise_psd: &[f64], res_psd: &[f64], k: usize) -> f64 {
    let nf = noise_psd[k];
    let rf = res_psd[k];
    let lf = local_floor(psd, k);
    nf.max(rf).max(lf) + 1e-13
}

/// Compute Wiener entropy (spectral flatness = geometric_mean / arithmetic_mean)
/// over `[f_lo, f_hi]` in `[0.0, 1.0]`.
#[inline]
pub fn spectral_flatness(psd: &[f64], df: f64, f_lo: f64, f_hi: f64) -> f64 {
    if psd.is_empty() || df <= 0.0 {
        return 1.0;
    }
    let lo = ((f_lo / df).floor() as usize).clamp(2, psd.len().saturating_sub(1));
    let hi = ((f_hi / df).ceil() as usize).clamp(lo, psd.len().saturating_sub(1));
    let mut sum_log = 0.0_f64;
    let mut sum_lin = 0.0_f64;
    let mut count = 0usize;
    for &p in &psd[lo..=hi] {
        let v = p.max(1e-20);
        sum_log += v.ln();
        sum_lin += v;
        count += 1;
    }
    if count == 0 || sum_lin <= 1e-20 {
        return 1.0;
    }
    let arith = sum_lin / (count as f64);
    let geom = (sum_log / (count as f64)).exp();
    (geom / arith).clamp(0.0, 1.0)
}

/// Layer 1: Adaptive asymmetric ambient noise/hum PSD + sliding minimum-statistics floor
/// + pre-onset residual PSD + C6/C7 chime mask.
pub struct AmbientNoiseModel {
    pub psd: Vec<f64>,
    pub noise_psd: Vec<f64>,
    pub res_psd: Vec<f64>,
    ring_hist_psd: Vec<[f32; SPEC_BINS]>,
    min_psd_slots: Vec<[f32; SPEC_BINS]>,
    min_psd_idx: usize,
    min_psd_hops: u32,
    min_psd_ready: usize,
    rh_idx: usize,
    env_slots: [f64; ENV_MIN_SLOTS],
    env_slot_cur: f64,
    env_slot_idx: usize,
    env_slot_hops: u32,
    env_slot_ready: usize,
    pub env_floor: f64,
    pub last_sfm: f64,
    pub last_peak_snr_db: f64,
    pub chime_mask_rem_us: u64,
    hann_win: Vec<f64>,
    hann_sum: f64,
    hann_init: Vec<f64>,
    hann_init_sum: f64,
}

impl AmbientNoiseModel {
    pub fn new(win_n: usize) -> Self {
        let mut hann_win = vec![0.0_f64; win_n];
        let mut hann_sum = 0.0_f64;
        let denom = (win_n.saturating_sub(1)).max(1) as f64;
        for (i, w) in hann_win.iter_mut().enumerate() {
            let v = 0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos());
            *w = v;
            hann_sum += v;
        }
        let (hann_init, hann_init_sum) = if win_n == BASS_WIN_N {
            let mut hi = vec![0.0_f64; BASS_INIT_WIN_N];
            let mut hs = 0.0_f64;
            let d = (BASS_INIT_WIN_N - 1) as f64;
            for (i, w) in hi.iter_mut().enumerate() {
                let v = 0.5 * (1.0 - (2.0 * PI * (i as f64) / d).cos());
                *w = v;
                hs += v;
            }
            (hi, hs)
        } else {
            (Vec::new(), 0.0)
        };
        Self {
            psd: vec![0.0; SPEC_BINS],
            noise_psd: vec![1e-8; SPEC_BINS],
            res_psd: vec![0.0; SPEC_BINS],
            ring_hist_psd: vec![[0.0; SPEC_BINS]; HIST_LEN],
            min_psd_slots: vec![[f32::INFINITY; SPEC_BINS]; MIN_PSD_SLOTS],
            min_psd_idx: 0,
            min_psd_hops: 0,
            min_psd_ready: 0,
            rh_idx: 0,
            env_slots: [f64::INFINITY; ENV_MIN_SLOTS],
            env_slot_cur: f64::INFINITY,
            env_slot_idx: 0,
            env_slot_hops: 0,
            env_slot_ready: 0,
            env_floor: 1e-4,
            last_sfm: 1.0,
            last_peak_snr_db: 0.0,
            chime_mask_rem_us: 0,
            hann_win,
            hann_sum,
            hann_init,
            hann_init_sum,
        }
    }

    #[inline]
    pub fn hann(&self) -> &[f64] {
        &self.hann_win
    }

    #[inline]
    pub fn psd_norm(&self) -> f64 {
        4.0 / (self.hann_sum * self.hann_sum).max(1e-12)
    }

    #[inline]
    pub fn hann_norm_psd_mut(&mut self) -> (&[f64], f64, &mut [f64]) {
        let norm = 4.0 / (self.hann_sum * self.hann_sum).max(1e-12);
        (&self.hann_win, norm, &mut self.psd)
    }

    #[inline]
    pub fn hann_norm_psd_mut_for(&mut self, win_len: usize) -> (&[f64], f64, &mut [f64]) {
        if win_len == BASS_INIT_WIN_N && !self.hann_init.is_empty() {
            let norm = 4.0 / (self.hann_init_sum * self.hann_init_sum).max(1e-12);
            (&self.hann_init, norm, &mut self.psd)
        } else {
            let norm = 4.0 / (self.hann_sum * self.hann_sum).max(1e-12);
            (&self.hann_win, norm, &mut self.psd)
        }
    }

    #[inline]
    pub fn chime_mask_active(&self) -> bool {
        self.chime_mask_rem_us > 0
    }

    /// Update adaptive noise floor, rolling minimum-statistics PSD, residual PSD decay, and 6-hop ring history.
    /// Returns `old_idx` pointing to the frame `~100 ms` prior to the current hop.
    pub fn update(&mut self, rms: f64, rms_db: f64, settle_hops: u32, hop_dt_us: u64) -> usize {
        self.update_with_band(rms, rms_db, settle_hops, hop_dt_us, 0.0, 68.0, 2000.0)
    }

    /// Band-aware noise update enabling Wiener-entropy separation of stationary broadband noise
    /// (e.g. `-36/-40 dBFS` cafe pink/white noise) from sustained tonal guitar notes.
    #[allow(clippy::too_many_arguments)]
    pub fn update_with_band(
        &mut self,
        rms: f64,
        _rms_db: f64,
        settle_hops: u32,
        hop_dt_us: u64,
        df: f64,
        f_lo: f64,
        f_hi: f64,
    ) -> usize {
        // Save current PSD into ring history before updating rh_idx
        let old_idx = (self.rh_idx + 1) % HIST_LEN;
        let dst = &mut self.ring_hist_psd[self.rh_idx];
        for (k, slot) in dst.iter_mut().enumerate() {
            *slot = self.psd[k] as f32;
        }
        self.rh_idx = old_idx;

        // Broadband flatness & spectral crest factor distinguish stationary noise from tonal plucks.
        let (sfm, crest_db, peak_snr_db) = if df > 0.0 {
            let lo = ((f_lo / df).floor() as usize).clamp(2, SPEC_BINS - 1);
            let hi = ((f_hi / df).ceil() as usize).clamp(lo, SPEC_BINS - 1);
            let mut sum_log = 0.0_f64;
            let mut sum_lin = 0.0_f64;
            let mut max_p = 0.0_f64;
            let mut max_snr = 0.0_f64;
            let mut cnt = 0usize;
            for k in lo..=hi {
                let p = self.psd[k];
                let pv = p.max(1e-20);
                sum_log += pv.ln();
                sum_lin += pv;
                if p > max_p {
                    max_p = p;
                }
                let snr = 10.0 * (p / self.noise_psd[k].max(1e-11)).max(1e-12).log10();
                if snr > max_snr {
                    max_snr = snr;
                }
                cnt += 1;
            }
            if cnt > 0 && sum_lin > 1e-20 {
                let arith = sum_lin / (cnt as f64);
                let geom = (sum_log / (cnt as f64)).exp();
                let sfm_v = (geom / arith).clamp(0.0, 1.0);
                let crest = 10.0 * (max_p / geom.max(1e-20)).max(1.0).log10();
                (sfm_v, crest, max_snr)
            } else {
                (1.0, 0.0, 0.0)
            }
        } else {
            (spectral_flatness(&self.psd, 5.86, f_lo, f_hi), 0.0, 0.0)
        };
        self.last_sfm = sfm;
        self.last_peak_snr_db = peak_snr_db;
        // White noise: sfm ~0.56, crest ~10-12 dB; pink noise (68..2000 Hz): sfm ~0.20..0.45, crest ~12-16 dB;
        // sustained guitar pluck in quiet room: sfm < 0.04, crest > 35 dB.
        let noise_like = df > 0.0 && sfm >= 0.14 && crest_db < 22.0;

        // Sliding 8-slot minimum-statistics RMS tracker (3.2 s window, uncapped to -16.5 dBFS).
        if rms < self.env_slot_cur {
            self.env_slot_cur = rms;
        }
        self.env_slot_hops = self.env_slot_hops.saturating_add(1);
        if self.env_slot_hops >= ENV_MIN_SLOT_HOPS {
            self.env_slots[self.env_slot_idx] = self.env_slot_cur;
            self.env_slot_idx = (self.env_slot_idx + 1) % ENV_MIN_SLOTS;
            if self.env_slot_ready < ENV_MIN_SLOTS {
                self.env_slot_ready += 1;
            }
            self.env_slot_cur = f64::INFINITY;
            self.env_slot_hops = 0;
        }

        if rms < self.env_floor {
            self.env_floor += 0.25 * (rms - self.env_floor);
        } else if noise_like {
            // Fast upward adaptation in stationary broadband noise (learns -36/-40 dBFS in < 0.4 s)
            self.env_floor += 0.12 * (rms.min(ENV_FLOOR_MAX) - self.env_floor);
        } else if self.env_slot_ready >= 4 {
            // Even without quiet pauses or high SFM, raise toward the 2nd-lowest sub-window (~25th percentile)
            // only if noise floor stayed persistently elevated across multiple sub-windows.
            let mut sorted = [f64::INFINITY; ENV_MIN_SLOTS];
            sorted[..self.env_slot_ready].copy_from_slice(&self.env_slots[..self.env_slot_ready]);
            for i in 1..self.env_slot_ready {
                let key = sorted[i];
                let mut j = i;
                while j > 0 && sorted[j - 1] > key {
                    sorted[j] = sorted[j - 1];
                    j -= 1;
                }
                sorted[j] = key;
            }
            let p25 = sorted[1.min(self.env_slot_ready - 1)];
            if p25.is_finite() && p25 > self.env_floor && p25 < rms * 0.95 {
                // Only nudge upward slowly for non-noise-like sustained audio
                self.env_floor += 0.004 * (p25.min(ENV_FLOOR_MAX) - self.env_floor);
            }
        }
        self.env_floor = self.env_floor.clamp(ENV_FLOOR_MIN, ENV_FLOOR_MAX);

        // Rolling 4-slot per-bin minimum PSD (6.4 s history, 1.5x Rayleigh bias compensation).
        let cur_slot = &mut self.min_psd_slots[self.min_psd_idx];
        for (k, slot) in cur_slot.iter_mut().enumerate() {
            let p32 = self.psd[k] as f32;
            if p32 < *slot {
                *slot = p32;
            }
        }
        self.min_psd_hops = self.min_psd_hops.saturating_add(1);
        if self.min_psd_hops >= MIN_PSD_SLOT_HOPS {
            self.min_psd_idx = (self.min_psd_idx + 1) % MIN_PSD_SLOTS;
            self.min_psd_slots[self.min_psd_idx].fill(f32::INFINITY);
            if self.min_psd_ready < MIN_PSD_SLOTS {
                self.min_psd_ready += 1;
            }
            self.min_psd_hops = 0;
        }

        let is_quiet = rms < self.env_floor * 2.2 || noise_like;
        let hop_dt_s = (hop_dt_us as f64) * 1e-6;
        // Slower 2.5 s decay prevents sustained residuals (e.g. D3 H2=297 Hz) from re-emerging prematurely
        let res_decay = (-hop_dt_s / 2.5).exp();
        let have_min_slot = self.min_psd_ready >= 1;

        for k in 0..SPEC_BINS {
            let p = self.psd[k];
            let np = &mut self.noise_psd[k];
            let min_est = if have_min_slot {
                let mut m = f32::INFINITY;
                for s in 0..MIN_PSD_SLOTS {
                    let v = self.min_psd_slots[s][k];
                    if v < m {
                        m = v;
                    }
                }
                if m.is_finite() { (m as f64) * 1.5 } else { 0.0 }
            } else {
                0.0
            };
            if p < *np {
                *np += 0.12 * (p - *np);
            } else if noise_like || is_quiet || min_est > *np {
                // Never pull noise_psd[k] up onto a sharp local harmonic peak (> +7.8 dB re local floor):
                // prevents sustained notes and low-SNR (0..+6 dB) plucks from erasing their own harmonics.
                let l_med = if p > *np * 1.5 || min_est > *np {
                    local_floor(&self.psd, k)
                } else {
                    p
                };
                let is_tonal_bin = p > l_med * 6.0;
                if is_tonal_bin {
                    *np += (*np * 0.0005).min(p - *np);
                } else if noise_like {
                    // Rapidly learn stationary broadband noise PSD (converges within ~0.5 s prelude)
                    *np += 0.08 * (p - *np);
                } else if is_quiet {
                    *np += 0.03 * (p - *np);
                } else if min_est <= l_med * 6.0 {
                    *np += 0.05 * (min_est - *np);
                } else {
                    *np += (*np * 0.0005).min(p - *np);
                }
            } else {
                // Multiplicative drift (+0.05%/hop ~= +0.11 dB/s) so a loud sustained note
                // never pulls its own noise floor bin up by 50 dB in < 1 second.
                *np += (*np * 0.0005).min(p - *np);
            }
            if *np < 1e-11 {
                *np = 1e-11;
            }
            let rp = &mut self.res_psd[k];
            *rp *= res_decay;
            if settle_hops > 8 && *rp > p * 1.15 {
                *rp = p * 1.15;
            }
        }
        old_idx
    }

    /// Snapshot pre-onset spectrum from ~100 ms prior into `res_psd` so ringing strings are masked.
    pub fn snapshot_residual(&mut self, old_idx: usize) {
        let hist = &self.ring_hist_psd[old_idx % HIST_LEN];
        for k in 0..SPEC_BINS {
            let oldp = hist[k] as f64;
            self.res_psd[k] = if oldp > self.noise_psd[k] * 4.0 {
                oldp * 1.3
            } else {
                0.0
            };
        }
    }

    pub fn clear_residual(&mut self) {
        self.res_psd.fill(0.0);
    }

    /// Update C6/C7 self-chime mask timer using both live `synth.chime_active()` and
    /// standalone spectral burst detection (handles baked-in acoustic loopback in offline replays).
    pub fn update_chime_mask(
        &mut self,
        df: f64,
        synth_chime_active: bool,
        enable_auto_detect: bool,
        hop_dt_us: u64,
    ) {
        if synth_chime_active {
            self.chime_mask_rem_us = CHIME_MASK_TAIL_US;
            return;
        }
        self.chime_mask_rem_us = self.chime_mask_rem_us.saturating_sub(hop_dt_us);
        if !enable_auto_detect {
            return;
        }
        let max_hz = (SPEC_BINS - 5) as f64 * df;
        if max_hz < 1100.0 {
            return;
        }
        let band_max = |lo_hz: f64, hi_hz: f64| -> f64 {
            let lo = ((lo_hz / df).floor() as usize).clamp(2, SPEC_BINS - 3);
            let hi = ((hi_hz / df).ceil() as usize).clamp(lo, SPEC_BINS - 3);
            let mut m = 0.0_f64;
            for k in lo..=hi {
                if self.psd[k] > m {
                    m = self.psd[k];
                }
            }
            m
        };
        let p_c6 = band_max(1028.0, 1065.0);
        if p_c6 < 1e-5 {
            return;
        }
        let k_c6 = ((1046.5 / df).round() as usize).clamp(2, SPEC_BINS - 3);
        if p_c6 < self.noise_psd[k_c6] * 25.0 {
            return;
        }
        // Check exact local peaks at C6 (1046.5 Hz) vs its sub-multiples C5 (523.25 Hz) & F4 (348.83 Hz).
        // Requiring `is_local` ensures A2's H3=330 Hz skirt never suppresses chime detection while E4+90c's
        // true fundamental at 347.2 Hz still blocks false masking.
        let (p_side_lo, _, _, _) = peak_psd(&self.psd, df, 1008.0, 0.012);
        let (p_side_hi, _, _, _) = peak_psd(&self.psd, df, 1084.0, 0.012);
        let p_side = p_side_lo.max(p_side_hi);
        let (p_h2_raw, _, _, h2_loc) = peak_psd(&self.psd, df, 523.25, 0.025);
        let (p_h3_raw, _, _, h3_loc) = peak_psd(&self.psd, df, 348.83, 0.028);
        let p_half = if h2_loc { p_h2_raw } else { 0.0 };
        let p_third = if h3_loc { p_h3_raw } else { 0.0 };
        if p_c6 > p_side * 4.0 && p_c6 > p_half * 4.0 && p_c6 > p_third * 4.0 {
            self.chime_mask_rem_us = CHIME_MASK_TAIL_US;
        }
    }

    pub fn reset(&mut self) {
        self.psd.fill(0.0);
        self.noise_psd.fill(1e-8);
        self.res_psd.fill(0.0);
        for slot in &mut self.ring_hist_psd {
            slot.fill(0.0);
        }
        for slot in &mut self.min_psd_slots {
            slot.fill(f32::INFINITY);
        }
        self.min_psd_idx = 0;
        self.min_psd_hops = 0;
        self.min_psd_ready = 0;
        self.rh_idx = 0;
        self.env_slots = [f64::INFINITY; ENV_MIN_SLOTS];
        self.env_slot_cur = f64::INFINITY;
        self.env_slot_idx = 0;
        self.env_slot_hops = 0;
        self.env_slot_ready = 0;
        self.env_floor = 1e-4;
        self.last_sfm = 1.0;
        self.last_peak_snr_db = 0.0;
        self.chime_mask_rem_us = 0;
    }
}

/// Layer 2: Short-window SuperFlux log-magnitude positive spectral flux onset detector.
pub struct SuperFluxOnset {
    n: usize,
    hann: Vec<f64>,
    re: Vec<f64>,
    im: Vec<f64>,
    bit_rev: Vec<usize>,
    tw_re: Vec<f64>,
    tw_im: Vec<f64>,
    prev_logmag: Vec<f32>,
    flux_hist: [f64; FLUX_HIST_LEN],
    fh_idx: usize,
    fh_len: usize,
    last_flux_med: f64,
    onset_cool: u32,
}

impl SuperFluxOnset {
    pub fn new(short_n: usize) -> Self {
        assert!(short_n.is_power_of_two() && short_n >= 256);
        let bits = short_n.trailing_zeros();
        let mut bit_rev = vec![0usize; short_n];
        for (i, slot) in bit_rev.iter_mut().enumerate() {
            *slot = i.reverse_bits() >> (usize::BITS - bits);
        }
        let mut tw_re = Vec::with_capacity(short_n / 2);
        let mut tw_im = Vec::with_capacity(short_n / 2);
        for k in 0..(short_n / 2) {
            let a = -2.0 * PI * (k as f64) / (short_n as f64);
            tw_re.push(a.cos());
            tw_im.push(a.sin());
        }
        let mut hann = vec![0.0_f64; short_n];
        let denom = (short_n - 1) as f64;
        for (i, w) in hann.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos());
        }
        Self {
            n: short_n,
            hann,
            re: vec![0.0; short_n],
            im: vec![0.0; short_n],
            bit_rev,
            tw_re,
            tw_im,
            prev_logmag: vec![0.0; short_n / 2],
            flux_hist: [0.0; FLUX_HIST_LEN],
            fh_idx: 0,
            fh_len: 0,
            last_flux_med: 0.0,
            onset_cool: 0,
        }
    }

    #[inline]
    pub fn short_n(&self) -> usize {
        self.n
    }

    #[inline]
    pub fn last_flux_med(&self) -> f64 {
        self.last_flux_med
    }

    fn fft_forward(&mut self) {
        let n = self.n;
        for i in 0..n {
            let j = self.bit_rev[i];
            if i < j {
                self.re.swap(i, j);
                self.im.swap(i, j);
            }
        }
        let mut len = 2usize;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut start = 0usize;
            while start < n {
                for k in 0..half {
                    let ti = k * step;
                    let wr = self.tw_re[ti];
                    let wi = self.tw_im[ti];
                    let a = start + k;
                    let b = a + half;
                    let tr = wr * self.re[b] - wi * self.im[b];
                    let ti_v = wr * self.im[b] + wi * self.re[b];
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti_v;
                    self.re[a] += tr;
                    self.im[a] += ti_v;
                }
                start += len;
            }
            len <<= 1;
        }
    }

    /// Compute `(flux, rms_short)` on the trailing `self.n` samples of `window` and detect onset.
    pub fn step(
        &mut self,
        window: &[f32],
        sr: f64,
        f_lo: f64,
        f_hi: f64,
        env_floor: f64,
        chime_mask_active: bool,
    ) -> (f64, f64, bool) {
        if window.len() < self.n {
            return (0.0, 0.0, false);
        }
        let tail = &window[window.len() - self.n..];
        let mut e = 0.0_f64;
        for i in 0..self.n {
            let v = tail[i] as f64;
            e += v * v;
            self.re[i] = v * self.hann[i];
            self.im[i] = 0.0;
        }
        let rms_short = (e / (self.n as f64)).sqrt();
        self.fft_forward();

        let df_s = sr / (self.n as f64);
        let k_lo = ((f_lo / df_s).floor() as usize).max(1);
        let k_hi = ((f_hi / df_s).ceil() as usize).min((self.n / 2).saturating_sub(2));
        let mag_scale = 2.0 / (self.n as f64);
        let mut max_m = 0.0_f64;
        for k in k_lo..=k_hi {
            let hz = (k as f64) * df_s;
            let is_chime_short = chime_mask_active
                && ((hz - 1046.5).abs() < 35.0 + 2.5 * df_s
                    || (hz - 2093.0).abs() < 55.0 + 2.5 * df_s);
            if is_chime_short {
                continue;
            }
            let m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * mag_scale;
            if m > max_m {
                max_m = m;
            }
        }
        // Ignore Hann far sidelobes (-50 dB below strongest unmasked bin) so a pure C6 chime burst cannot trigger flux
        let sidelobe_floor = max_m * 0.003;
        let mut flux = 0.0_f64;

        for k in k_lo..=k_hi {
            let hz = (k as f64) * df_s;
            // Include short-FFT Hann mainlobe + first sidelobe (+2.5 bins) so a C6/C7 chime skirt never fires SuperFlux
            let is_chime_short = chime_mask_active
                && ((hz - 1046.5).abs() < 35.0 + 2.5 * df_s
                    || (hz - 2093.0).abs() < 55.0 + 2.5 * df_s);
            if is_chime_short {
                continue;
            }
            let raw_m = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * mag_scale;
            let m = if raw_m < sidelobe_floor { 0.0 } else { raw_m };
            let lm = (1.0 + 1000.0 * m).ln();
            let prev_max = (self.prev_logmag[k] as f64)
                .max(self.prev_logmag[k - 1] as f64)
                .max(self.prev_logmag[k + 1] as f64);
            let d = lm - prev_max;
            if d > 0.0 {
                flux += d;
            }
            self.prev_logmag[k] = lm as f32;
        }

        self.flux_hist[self.fh_idx] = flux;
        self.fh_idx = (self.fh_idx + 1) % FLUX_HIST_LEN;
        if self.fh_len < FLUX_HIST_LEN {
            self.fh_len += 1;
        }
        let mut fs = [0.0_f64; FLUX_HIST_LEN];
        fs[..self.fh_len].copy_from_slice(&self.flux_hist[..self.fh_len]);
        for i in 1..self.fh_len {
            let key = fs[i];
            let mut j = i;
            while j > 0 && fs[j - 1] > key {
                fs[j] = fs[j - 1];
                j -= 1;
            }
            fs[j] = key;
        }
        let flux_med = fs[self.fh_len / 2];
        self.last_flux_med = flux_med;

        if self.onset_cool > 0 {
            self.onset_cool -= 1;
        }
        // Calibrated on real -30 dBFS guitar plucks (flux 1.7..5.6 vs steady sustain 0.01..0.45);
        // quiet-room floor lowered to -66 dBFS (0.0005) while env_floor * 3.0 rejects stationary noise.
        let fired = self.onset_cool == 0
            && self.fh_len >= 10
            && rms_short > env_floor * 3.0
            && rms_short > 0.0005
            && flux > (flux_med * 4.0).max(1.5);
        if fired {
            self.onset_cool = 8; // 160 ms refractory @ 20 ms hop
        }
        (flux, rms_short, fired)
    }

    pub fn reset(&mut self) {
        self.prev_logmag.fill(0.0);
        self.flux_hist.fill(0.0);
        self.fh_idx = 0;
        self.fh_len = 0;
        self.last_flux_med = 0.0;
        self.onset_cool = 0;
    }
}

/// Layer 3 scored candidate metadata.
#[derive(Clone, Copy, Debug, Default)]
pub struct CandidateScore {
    pub refined_f0: f64,
    pub score: f64,
    pub total_exc_db: f64,
    pub odd_snr: f64,
    pub n_supported: usize,
    pub n_odd_supported: usize,
    pub h1_supported: bool,
    pub h1_hz: f64,
    pub h12_power: f64,
    pub non_shared_low_power: f64,
}

/// Layer 3: Multi-hypothesis candidate generator + dB-capped Bayesian harmonic log-likelihood scorer.
pub struct HarmonicScorer;

impl HarmonicScorer {
    /// Score a single candidate `f0` over H1..H8 with MDL missing-odd penalty and midpoint penalty.
    /// Zero heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn score_candidate(
        f0: f64,
        psd: &[f64],
        noise_psd: &[f64],
        res_psd: &[f64],
        df: f64,
        sr: f64,
        chime_mask_active: bool,
        b_prior: f64,
    ) -> CandidateScore {
        Self::score_candidate_with_lock(
            f0,
            psd,
            noise_psd,
            res_psd,
            df,
            sr,
            chime_mask_active,
            b_prior,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn score_candidate_with_lock(
        f0: f64,
        psd: &[f64],
        noise_psd: &[f64],
        res_psd: &[f64],
        df: f64,
        sr: f64,
        chime_mask_active: bool,
        b_prior: f64,
        lock_hz: Option<f64>,
    ) -> CandidateScore {
        Self::score_candidate_with_bounds(
            f0,
            psd,
            noise_psd,
            res_psd,
            df,
            sr,
            30.0,
            chime_mask_active,
            b_prior,
            lock_hz,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn score_candidate_with_bounds(
        f0: f64,
        psd: &[f64],
        noise_psd: &[f64],
        res_psd: &[f64],
        df: f64,
        sr: f64,
        min_freq_hz: f64,
        chime_mask_active: bool,
        b_prior: f64,
        lock_hz: Option<f64>,
    ) -> CandidateScore {
        let max_bin_hz = (psd.len().saturating_sub(5) as f64) * df;
        let hi_limit = (sr * 0.40).min(max_bin_hz);
        let analysis_floor_hz = min_freq_hz.max(22.0);
        let b_use = b_prior.clamp(0.0, 0.0012);

        // 1. Coarse alignment using weighted median of strong partials h=1..8
        // (essential when a 120-180 Hz phone HPF strips H1-H4 of A0/B0/E1).
        let mut f0_votes = [0.0_f64; 8];
        let mut f0_w = [0.0_f64; 8];
        let mut nv = 0usize;
        for h in 1..=8usize {
            let hf = h as f64;
            let stretch = (1.0 + b_use * hf * hf).sqrt();
            let nom = f0 * hf * stretch;
            if nom >= hi_limit {
                break;
            }
            let (p, phz, pb, is_loc) = peak_psd(psd, df, nom, 0.028);
            if !is_loc || (chime_mask_active && is_chime_freq(phz)) {
                continue;
            }
            let fl = eff_floor_at(psd, noise_psd, res_psd, pb);
            let snr_db = 10.0 * (p / fl).max(1e-12).log10();
            if snr_db >= 8.0 && nv < 8 {
                f0_votes[nv] = phz / (hf * stretch);
                f0_w[nv] = snr_db.min(25.0);
                nv += 1;
            }
        }
        if nv == 0 {
            return CandidateScore { score: -1e9, ..Default::default() };
        }
        for i in 0..nv {
            for j in (i + 1)..nv {
                if f0_votes[j] < f0_votes[i] {
                    f0_votes.swap(i, j);
                    f0_w.swap(i, j);
                }
            }
        }
        let wtot: f64 = f0_w[..nv].iter().sum();
        let mut wacc = 0.0_f64;
        let mut f_use = f0;
        for i in 0..nv {
            wacc += f0_w[i];
            if wacc >= 0.5 * wtot {
                f_use = f0_votes[i];
                break;
            }
        }

        // 2. Score partials h=1..8 (or h=1..10 when f0 < 120 Hz) with relative-amplitude taper
        let dom_lo = ((analysis_floor_hz / df).floor() as usize).clamp(2, psd.len().saturating_sub(3));
        let dom_hi = ((hi_limit / df).ceil() as usize).clamp(dom_lo, psd.len().saturating_sub(3));
        let mut p_dom = 0.0_f64;
        for (k, &pv) in psd.iter().enumerate().take(dom_hi + 1).skip(dom_lo) {
            if chime_mask_active && is_chime_freq((k as f64) * df) {
                continue;
            }
            if pv > p_dom {
                p_dom = pv;
            }
        }
        let p_dom_safe = p_dom.max(1e-24);

        // Estimate low-end phone-mic HPF knee strictly for sub-75 Hz fundamentals when the
        // spectrum has zero strong content below 95 Hz (preserves exact E2 missing-H1 MDL penalties).
        let f_knee = if f_use < 75.0 {
            let k_hi = ((350.0 / df).ceil() as usize).clamp(dom_lo, psd.len().saturating_sub(3));
            let mut found = 0.0_f64;
            for k in dom_lo..=k_hi {
                if psd[k] > psd[k - 1] && psd[k] >= psd[k + 1] {
                    if chime_mask_active && is_chime_freq((k as f64) * df) {
                        continue;
                    }
                    let fl = eff_floor_at(psd, noise_psd, res_psd, k);
                    let snr_k = 10.0 * (psd[k] / fl).max(1e-12).log10();
                    let rel_k = 10.0 * (psd[k] / p_dom_safe).max(1e-12).log10();
                    if snr_k >= 10.0 && rel_k >= -26.0 {
                        found = (k as f64) * df;
                        break;
                    }
                }
            }
            found
        } else {
            0.0
        };
        let hpf_active = f_use < 75.0 && f_knee >= 95.0;

        let (is_locked_cand, is_sub_third_of_lock, is_sub_two_thirds_of_lock) =
            if let Some(lhz) = lock_hz {
                if lhz > 0.0 && f_use > 0.0 {
                    let abs_dc = (1200.0 * (f_use / lhz).log2()).abs();
                    let down_dc = 1200.0 * (lhz / f_use).log2();
                    (
                        abs_dc < 50.0,
                        f_use < lhz && (down_dc - 1902.0).abs() < 90.0,
                        f_use < lhz && (down_dc - 702.0).abs() < 90.0,
                    )
                } else {
                    (false, false, false)
                }
            } else {
                (false, false, false)
            };

        let mut score = 0.0_f64;
        let mut odd_snr = 0.0_f64;
        let mut total_exc_db = 0.0_f64;
        let mut n_supported = 0usize;
        let mut n_supported_high = 0usize;
        let mut n_odd_supported = 0usize;
        let mut h1_supported = false;
        let mut h1_hz = 0.0_f64;
        let mut p_h = [0.0_f64; 4]; // H1..H3 for Rattle hum_is_rejected guard & H1+H2 tracker guard
        let mut non_shared_low_power = 0.0_f64;
        let mut cand_max_p = 0.0_f64;
        let mut hpf_pen_saved = 0.0_f64;
        let mut n_non_mult3 = 0usize;
        let mut ref_votes = [0.0_f64; 10];
        let mut ref_w = [0.0_f64; 10];
        let mut nref = 0usize;
        let max_h = if f_use < 75.0 { 10usize } else { 8usize };

        for h in 1..=max_h {
            let hf = h as f64;
            let stretch = (1.0 + b_use * hf * hf).sqrt();
            let nom = f_use * hf * stretch;
            if nom >= hi_limit {
                break;
            }
            let tol = if h <= 2 { 0.024 } else { 0.018 };
            let (p, phz, pb, is_loc) = peak_psd(psd, df, nom, tol);
            if h <= 3 {
                p_h[h] = if is_loc { p } else { 0.0 };
            }
            if is_loc && p > cand_max_p {
                cand_max_p = p;
            }
            if chime_mask_active && is_chime_freq(phz) {
                continue;
            }
            // Discount shared partials (E2 H3/H6 = B3 H1/H2; E3 H3/H6 = B3 H2/H4) when
            // locked on the upper pitch without a fresh onset and the candidate lacks H1.
            if (is_sub_third_of_lock || is_sub_two_thirds_of_lock)
                && !h1_supported
                && (h == 3 || h == 6)
            {
                continue;
            }
            let fl = eff_floor_at(psd, noise_psd, res_psd, pb);
            let snr_db = 10.0 * (p / fl).max(1e-12).log10();
            // Clear the Hann mainlobe at sub-75 Hz fundamentals so A0/B0/E1/F#1 never self-mask.
            let side_off = if nom < 75.0 { 4usize } else { 2usize };
            let sl = pb.saturating_sub(side_off);
            let sr_b = (pb + side_off).min(psd.len().saturating_sub(1));
            let p_side = 0.5 * (psd[sl] + psd[sr_b]) + 1e-13;
            let prom_db = 10.0 * (p / p_side).max(1e-12).log10();
            // Taper individual weak partials (< -26 dB re dominant peak) while preserving strong H2/H3/H4
            let rel_db = 10.0 * (p / p_dom_safe).max(1e-12).log10();
            let rel_w = if rel_db >= -26.0 {
                1.0
            } else {
                ((rel_db + 34.0) / 8.0).clamp(0.0, 1.0)
            };
            if is_loc && snr_db >= 7.0 && prom_db >= 3.5 && rel_w > 0.0 {
                let c_snr = snr_db.min(30.0) * rel_w;
                let wh = if h <= 3 {
                    1.0
                } else if h <= 5 {
                    0.85
                } else if h <= 8 {
                    0.65
                } else {
                    0.50
                };
                score += wh * c_snr;
                total_exc_db += c_snr;
                if rel_w >= 0.25 {
                    n_supported += 1;
                    if h % 3 != 0 {
                        n_non_mult3 += 1;
                    }
                    if (is_sub_third_of_lock || is_sub_two_thirds_of_lock)
                        && (h == 1 || h == 2 || h == 4 || h == 5)
                    {
                        non_shared_low_power += p;
                    } else if !(is_sub_third_of_lock || is_sub_two_thirds_of_lock) && (h == 1 || h == 2) {
                        non_shared_low_power += p;
                    }
                    if h >= 2 {
                        n_supported_high += 1;
                    }
                    if h % 2 == 1 {
                        n_odd_supported += 1;
                        odd_snr += c_snr;
                    }
                    if h == 1 {
                        h1_supported = true;
                        h1_hz = phz;
                    }
                    let f0_i = phz / (hf * stretch);
                    let cents_off = 1200.0 * (f0_i / f_use.max(1e-6)).log2();
                    if cents_off.abs() < 25.0 && nref < 10 {
                        ref_votes[nref] = f0_i;
                        ref_w[nref] = c_snr * if h <= 4 { 1.0 } else { 0.8 };
                        nref += 1;
                    }
                }
            } else {
                // MDL penalty for missing low partials (attenuated below detected phone-mic HPF knee)
                let base_pen = match h {
                    1 => 5.0,
                    2 => 14.0,
                    3 => 18.0,
                    5 => 10.0,
                    _ => 0.0,
                };
                if base_pen > 0.0 {
                    let scale = if hpf_active && nom < f_knee {
                        (nom / f_knee).powi(2).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    score -= base_pen * scale;
                    hpf_pen_saved += base_pen * (1.0 - scale);
                }
            }
        }
        // Only grant phone-mic HPF missing-low-partial relief when a genuine dense comb survives
        // (>= 4 partials including >= 2 non-multiples of 3), preventing f0/3 speech sub-harmonics
        // (only H3, H6, H9 present) from masquerading as an HPF-filtered bass fundamental.
        if hpf_active && (n_supported < 4 || n_non_mult3 < 2) {
            score -= hpf_pen_saved;
        }

        // 3. Inter-harmonic midpoint penalty (kills 2*f0 like E3=164 Hz on missing-fundamental E2
        // and A1=55 Hz on HPF-filtered A0=27.5 Hz via H5/H7/H9 midpoints).
        let mid_count = if f_use < 75.0 { 6usize } else { 4usize };
        for m in 0..mid_count {
            let hm = (m as f64) + 1.5;
            let stretch = (1.0 + b_use * hm * hm).sqrt();
            let mid_hz = f_use * hm * stretch;
            if mid_hz >= hi_limit {
                break;
            }
            if chime_mask_active && is_chime_freq(mid_hz) {
                continue;
            }
            let (pm, mhz, mb, is_loc_m) = peak_psd(psd, df, mid_hz, 0.025);
            if !is_loc_m || (mhz - mid_hz).abs() / f_use.max(1e-6) > 0.14 {
                continue;
            }
            let fl_m = eff_floor_at(psd, noise_psd, res_psd, mb);
            let snr_m = 10.0 * (pm / fl_m).max(1e-12).log10();
            let m_off = if mid_hz < 75.0 { 4usize } else { 2usize };
            let ml = mb.saturating_sub(m_off);
            let mr = (mb + m_off).min(psd.len().saturating_sub(1));
            let side_m = 0.5 * (psd[ml] + psd[mr]) + 1e-13;
            let prom_m = 10.0 * (pm / side_m).max(1e-12).log10();
            if snr_m >= 8.0 && prom_m >= 5.0 {
                let c_m = snr_m.min(30.0);
                let wm = if m < 2 { 1.35 } else { 0.95 };
                score -= wm * c_m;
            }
        }

        // 3b. Sub-fundamental penalty (kills 3*f0 like 588 Hz on G3=196 Hz or 742 Hz on B3=247 Hz)
        // Gate on ps >= -20 dB re f_use's strongest partial, and require strong 1/3 before 4/3 or 5/3
        // whenever f_use/3 is within the >= analysis_floor_hz band (preserving unmuted E2->A2 arpeggios).
        let sub_power_floor = cand_max_p * 0.01;
        let can_check_third = f_use * (1.0_f64 / 3.0) >= analysis_floor_hz;
        let mut third_strong = !can_check_third;
        for (idx_f, frac) in [1.0_f64 / 3.0, 2.0_f64 / 3.0, 4.0_f64 / 3.0, 5.0_f64 / 3.0].into_iter().enumerate() {
            if is_locked_cand && idx_f >= 1 && !third_strong {
                continue;
            }
            if idx_f >= 2 && !third_strong {
                continue;
            }
            let sub_hz = f_use * frac;
            if sub_hz < analysis_floor_hz || sub_hz >= hi_limit {
                continue;
            }
            if chime_mask_active && is_chime_freq(sub_hz) {
                continue;
            }
            let (ps, shz, sb, is_loc_s) = peak_psd(psd, df, sub_hz, 0.025);
            if !is_loc_s || (shz - sub_hz).abs() / sub_hz > 0.03 {
                continue;
            }
            if ps < sub_power_floor {
                continue;
            }
            let fl_s = eff_floor_at(psd, noise_psd, res_psd, sb);
            let snr_s = 10.0 * (ps / fl_s).max(1e-12).log10();
            let s_off = if sub_hz < 75.0 { 4usize } else { 2usize };
            let sl = sb.saturating_sub(s_off);
            let sr_b = (sb + s_off).min(psd.len().saturating_sub(1));
            let side_s = 0.5 * (psd[sl] + psd[sr_b]) + 1e-13;
            let prom_s = 10.0 * (ps / side_s).max(1e-12).log10();
            if snr_s >= 10.0 && prom_s >= 5.0 {
                if idx_f == 0 {
                    third_strong = true;
                }
                score -= 0.75 * snr_s.min(30.0);
            }
        }

        // 4. Spurious-line, even-only sub-harmonic, and Rattle mains-hum rejection
        // A weak f0/2 body resonance (p_h[1] < -17 dB re p_h[2]) with no real higher odd partial
        // (e.g. steel G3: tiny 100 Hz resonance while 300/500 Hz are -65 dB) must NOT count as odd
        // evidence and beat the true fundamental 2*f0. Missing-fundamental E2 keeps odd support via H3/H5.
        if n_odd_supported == 1 && h1_supported && p_h[2] > 0.0 && p_h[1] < p_h[2] * 0.02 {
            n_odd_supported = 0;
            odd_snr = 0.0;
        }
        if n_supported < 2 && total_exc_db < 22.0 {
            score -= 40.0;
        }
        if n_odd_supported == 0 {
            score -= 60.0;
        }
        // Symmetric rule for multiples of 3: a candidate supported solely by {H3, H6, H9}
        // is strictly indistinguishable from 3*f0 (prevents bass-band f0/3 speech sub-harmonics).
        if n_non_mult3 == 0 {
            score -= 60.0;
        }
        if n_supported <= 2 && n_supported_high >= 1 && n_odd_supported == 0 {
            score -= 50.0;
        }

        let refined = if nref >= 1 {
            for i in 0..nref {
                for j in (i + 1)..nref {
                    if ref_votes[j] < ref_votes[i] {
                        ref_votes.swap(i, j);
                        ref_w.swap(i, j);
                    }
                }
            }
            let wt: f64 = ref_w[..nref].iter().sum();
            let mut wa = 0.0_f64;
            let mut med = ref_votes[0];
            for i in 0..nref {
                wa += ref_w[i];
                if wa >= 0.5 * wt {
                    med = ref_votes[i];
                    break;
                }
            }
            let mut num = 0.0_f64;
            let mut den = 0.0_f64;
            for i in 0..nref {
                if (1200.0 * (ref_votes[i] / med.max(1e-6)).log2()).abs() <= 6.0 {
                    num += ref_w[i] * ref_votes[i];
                    den += ref_w[i];
                }
            }
            if den > 0.0 { num / den } else { f_use }
        } else {
            f_use
        };

        // Formal Rattle hum guard: pure 50/60 Hz mains tone with < 4% H2+H3 energy
        // Check against both `refined_f0` and actual measured `h1_hz` so slightly offset candidates cannot slip through.
        let h23_ratio_bps = (((p_h[2] + p_h[3]) / (p_h[1] + 1e-18)) * 10_000.0).min(1_000_000.0) as u64;
        let refined_mhz = (refined * 1000.0).round() as u64;
        let h1_mhz = if h1_supported { (h1_hz * 1000.0).round() as u64 } else { refined_mhz };
        let h12_power = p_h[1] + p_h[2];
        if hum_is_rejected(refined_mhz, h23_ratio_bps, 400) || hum_is_rejected(h1_mhz, h23_ratio_bps, 400) {
            return CandidateScore {
                refined_f0: refined,
                score: -1e9,
                total_exc_db,
                odd_snr,
                n_supported,
                n_odd_supported,
                h1_supported,
                h1_hz,
                h12_power,
                non_shared_low_power,
            };
        }

        CandidateScore {
            refined_f0: refined,
            score,
            total_exc_db,
            odd_snr,
            n_supported,
            n_odd_supported,
            h1_supported,
            h1_hz,
            h12_power,
            non_shared_low_power,
        }
    }

    /// Generate deduplicated candidate pool (continuity + top-4 NSDF + top-8 spectral excess peaks {p, p/2, p/3}).
    #[allow(clippy::too_many_arguments)]
    pub fn generate_and_score(
        psd: &[f64],
        noise_psd: &[f64],
        res_psd: &[f64],
        df: f64,
        sr: f64,
        min_freq_hz: f64,
        max_freq_hz: f64,
        chime_mask_active: bool,
        b_prior: f64,
        nsdf_peaks: &[(f64, f64)],
        continuity_hz: Option<f64>,
        out_scored: &mut [CandidateScore; MAX_CANDS],
    ) -> usize {
        let mut cands = [0.0_f64; MAX_CANDS];
        let mut nc = 0usize;

        let mut push_cand = |cf: f64| {
            if !cf.is_finite() || cf < min_freq_hz || cf > max_freq_hz || nc >= MAX_CANDS {
                return;
            }
            for &existing in &cands[..nc] {
                if (existing - cf).abs() / cf < 0.022 {
                    return;
                }
            }
            cands[nc] = cf;
            nc += 1;
        };

        // 1. Continuity hypothesis when sustaining
        if let Some(chz) = continuity_hz {
            push_cand(chz);
        }

        // 2. Top-4 NSDF positive-lobe peaks (no +-6% lock trap!)
        for &(nf, _nc) in nsdf_peaks {
            push_cand(nf);
            push_cand(nf * 0.5);
        }

        // 3. Top-8 excess-SNR spectral peaks in [min_freq, min(2000, sr*0.40)] Hz -> propose {p, p/2, p/3}
        let pk0 = ((min_freq_hz / df).floor() as usize).clamp(2, psd.len().saturating_sub(3));
        let pk1 = ((2000.0_f64.min(sr * 0.40) / df).ceil() as usize).clamp(pk0, psd.len().saturating_sub(3));
        let mut spks = [(0.0_f64, 0.0_f64); 8];
        let mut nsp = 0usize;
        for k in pk0..=pk1 {
            let hz = (k as f64) * df;
            if chime_mask_active && is_chime_freq(hz) {
                continue;
            }
            if psd[k] > psd[k - 1] && psd[k] >= psd[k + 1] {
                let fl = eff_floor_at(psd, noise_psd, res_psd, k);
                let snr = 10.0 * (psd[k] / fl).max(1e-12).log10();
                if snr >= 8.0 {
                    let y0 = (psd[k - 1] + 1e-24).ln();
                    let y1 = (psd[k] + 1e-24).ln();
                    let y2 = (psd[k + 1] + 1e-24).ln();
                    let dn = y0 - 2.0 * y1 + y2;
                    let sh = if dn.abs() > 1e-12 {
                        (0.5 * (y0 - y2) / dn).clamp(-0.5, 0.5)
                    } else {
                        0.0
                    };
                    let phz = (k as f64 + sh) * df;
                    if nsp < 8 {
                        spks[nsp] = (phz, snr);
                        nsp += 1;
                    } else {
                        let mut min_i = 0usize;
                        for i in 1..8 {
                            if spks[i].1 < spks[min_i].1 {
                                min_i = i;
                            }
                        }
                        if snr > spks[min_i].1 {
                            spks[min_i] = (phz, snr);
                        }
                    }
                }
            }
        }
        for i in 0..nsp {
            for j in (i + 1)..nsp {
                if spks[j].1 > spks[i].1 {
                    spks.swap(i, j);
                }
            }
        }
        for (rank, &(phz, _snr)) in spks[..nsp].iter().enumerate() {
            let max_div = if rank < 6 { 5usize } else { 3usize };
            for div in 1..=max_div {
                push_cand(phz / (div as f64));
            }
        }
        // Adjacent-peak GCD spacing candidates recover sub-100 Hz fundamentals (A0/B0/E1)
        // when a 120-180 Hz phone-mic HPF strips H1-H4 while preserving H5-H10.
        let top_n = nsp.min(6);
        let mut top_hz = [0.0_f64; 6];
        for (i, &(phz, _)) in spks[..top_n].iter().enumerate() {
            top_hz[i] = phz;
        }
        for i in 0..top_n {
            for j in (i + 1)..top_n {
                if top_hz[j] < top_hz[i] {
                    top_hz.swap(i, j);
                }
            }
        }
        for i in 0..top_n.saturating_sub(1) {
            let diff = top_hz[i + 1] - top_hz[i];
            if diff >= min_freq_hz && diff <= 180.0 {
                push_cand(diff);
            }
        }

        let mut ns = 0usize;
        for &cf in &cands[..nc] {
            let cs = Self::score_candidate_with_bounds(
                cf,
                psd,
                noise_psd,
                res_psd,
                df,
                sr,
                min_freq_hz,
                chime_mask_active,
                b_prior,
                continuity_hz,
            );
            if cs.score > -1e8 {
                out_scored[ns] = cs;
                ns += 1;
            }
        }
        ns
    }
}

/// Active temporal tracker hypothesis.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrackerHyp {
    pub f0_hz: f64,
    pub log_prob: f64,
    pub active: bool,
}

/// Layer 4: Zero-alloc M=8 hypothesis tracker with octave-continuity transition prior.
#[derive(Clone, Debug)]
pub struct TemporalTracker {
    hyps: [TrackerHyp; MAX_HYP],
    n_hyps: usize,
}

impl Default for TemporalTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TemporalTracker {
    pub const fn new() -> Self {
        Self {
            hyps: [TrackerHyp { f0_hz: 0.0, log_prob: 0.0, active: false }; MAX_HYP],
            n_hyps: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Evaluate transition priors across scored candidates, update the M=8 hypothesis set,
    /// and return the winning accepted candidate (if any).
    pub fn select(
        &mut self,
        scored: &[CandidateScore],
        pending_onset: bool,
        has_lock: bool,
        lock_hz: f64,
    ) -> Option<CandidateScore> {
        if scored.is_empty() {
            return None;
        }
        if pending_onset {
            self.n_hyps = 0;
        }

        let mut totals = [-1e9_f64; MAX_CANDS];
        let count = scored.len().min(MAX_CANDS);
        let mut lock_h12 = 0.0_f64;
        let mut lock_cand_idx: Option<usize> = None;
        if !pending_onset && has_lock && lock_hz > 0.0 {
            let mut best_dc = 50.0_f64;
            for (i, c) in scored[..count].iter().enumerate() {
                let dc = (1200.0 * (c.refined_f0 / lock_hz).log2()).abs();
                if dc < best_dc {
                    best_dc = dc;
                    lock_h12 = c.h12_power;
                    lock_cand_idx = Some(i);
                }
            }
        }
        let mut best_idx = 0usize;
        let mut best_total = -1e9_f64;

        for (i, c) in scored[..count].iter().enumerate() {
            let mut prior = 0.0_f64;
            if !pending_onset {
                if has_lock && lock_hz > 0.0 {
                    let dc = (1200.0 * (c.refined_f0 / lock_hz).log2()).abs();
                    let down_dc = 1200.0 * (lock_hz / c.refined_f0.max(1e-6)).log2();
                    let is_down_sub_3_or_23 = c.refined_f0 < lock_hz
                        && ((down_dc - 1902.0).abs() < 90.0 || (down_dc - 702.0).abs() < 90.0);
                    prior = if dc < 50.0 {
                        10.0
                    } else if dc < 200.0 {
                        4.0
                    } else if (dc - 1200.0).abs() < 90.0 || (dc - 2400.0).abs() < 90.0 {
                        -22.0
                    } else if is_down_sub_3_or_23
                        && lock_h12 > 0.0
                        && c.h12_power < lock_h12 * 0.50
                    {
                        -22.0
                    } else if ((dc - 1902.0).abs() < 90.0 || (dc - 702.0).abs() < 90.0)
                        && lock_h12 > 0.0
                        && c.h12_power < lock_h12 * 0.125
                    {
                        -18.0
                    } else {
                        -4.0
                    };
                }
                // Gentle memory bonus from matching prior active hypotheses (never locks an error)
                let mut best_mem = -12.0_f64;
                for h in &self.hyps[..self.n_hyps] {
                    if !h.active || h.f0_hz <= 0.0 {
                        continue;
                    }
                    let dc = (1200.0 * (c.refined_f0 / h.f0_hz).log2()).abs();
                    let trans = if dc < 50.0 {
                        2.5 + 0.15 * h.log_prob
                    } else if dc < 200.0 {
                        0.5 + 0.15 * h.log_prob
                    } else {
                        -4.0
                    };
                    if trans > best_mem {
                        best_mem = trans;
                    }
                }
                if self.n_hyps > 0 && !has_lock {
                    prior += best_mem.clamp(-4.0, 2.5);
                }
            }
            let total = c.score + prior;
            totals[i] = total;
            if total > best_total {
                best_total = total;
                best_idx = i;
            }
        }

        // Update top-M active hypotheses (insertion selection, zero alloc)
        let mut used = [false; MAX_CANDS];
        let mut next_hyps = [TrackerHyp::default(); MAX_HYP];
        let mut next_n = 0usize;
        let take = count.min(MAX_HYP);
        for _ in 0..take {
            let mut pick = None;
            let mut pv = -1e9_f64;
            for i in 0..count {
                if !used[i] && totals[i] > pv {
                    pv = totals[i];
                    pick = Some(i);
                }
            }
            let Some(pi) = pick else { break };
            used[pi] = true;
            next_hyps[next_n] = TrackerHyp {
                f0_hz: scored[pi].refined_f0,
                log_prob: (totals[pi] - best_total).max(-40.0),
                active: true,
            };
            next_n += 1;
        }
        self.hyps = next_hyps;
        self.n_hyps = next_n;

        let win = scored[best_idx];
        // Acceptance gate: harmonic comb + odd partial support (zero magic odd_thresh_bps cliff!)
        let base_ok = win.refined_f0 > 0.0
            && win.score >= 12.0
            && win.n_supported >= 2
            && win.n_odd_supported >= 1
            && win.odd_snr >= 7.0;
        if !base_ok {
            return None;
        }

        // Non-onset transition guard: reject stale single-partial/H2 blips and require
        // independent H1 or non-shared low-harmonic dominance before dropping to f/3 or 2f/3.
        // Fall back to the still-valid locked candidate instead of returning None so 12
        // rejected hops never trigger a visible lock-drop / re-lock flicker.
        if !pending_onset && has_lock && lock_hz > 0.0 {
            let dc = (1200.0 * (win.refined_f0 / lock_hz).log2()).abs();
            let down_dc = 1200.0 * (lock_hz / win.refined_f0.max(1e-6)).log2();
            let is_down_sub_3_or_23 = win.refined_f0 < lock_hz
                && ((down_dc - 1902.0).abs() < 90.0 || (down_dc - 702.0).abs() < 90.0);
            if is_down_sub_3_or_23 {
                let non_shared_dom = lock_h12 > 0.0
                    && win.non_shared_low_power >= lock_h12 * 0.50
                    && win.n_supported >= 3;
                let reject_sub = !(win.h1_supported || non_shared_dom)
                    || (lock_h12 > 0.0 && win.h12_power < lock_h12 * 0.50 && !non_shared_dom);
                if reject_sub {
                    if let Some(li) = lock_cand_idx {
                        let lc = scored[li];
                        if lc.refined_f0 > 0.0
                            && lc.score >= 12.0
                            && lc.n_supported >= 2
                            && lc.n_odd_supported >= 1
                            && lc.odd_snr >= 7.0
                        {
                            return Some(lc);
                        }
                    }
                    return None;
                }
            } else if dc > 50.0 && !(win.h1_supported || win.n_supported >= 3) {
                return None;
            }
        }

        Some(win)
    }
}

/// Result of Layer 5 Goertzel parabolic polish + Huber/IRLS `B_ema` fit.
#[derive(Clone, Copy, Debug)]
pub struct PolishedPitch {
    pub f0_hz: f64,
    pub b_ema: f64,
    pub b_valid: bool,
    pub h1_hz: f64,
    pub partial_spread_cents: f64,
    pub n_partials: usize,
}

/// Layer 5: 5-point parabolic log-magnitude Goertzel polish on unmasked H1..H8 + Huber/IRLS
/// stiff-string inharmonicity fit (`B_init = 0.0`, `< +-0.2c` clean accuracy, rejects wolf-coupled H1).
#[allow(clippy::too_many_arguments)]
pub fn polish_f0_goertzel_huber(
    window: &[f32],
    sr: f64,
    f0_coarse: f64,
    psd: &[f64],
    noise_psd: &[f64],
    res_psd: &[f64],
    df: f64,
    chime_mask_active: bool,
    b_ema: f64,
    b_ema_valid: bool,
    can_update_b: bool,
) -> PolishedPitch {
    let b_hint = if b_ema_valid { b_ema.clamp(0.0, 0.0012) } else { 0.0 };
    let max_bin_hz = (psd.len().saturating_sub(5) as f64) * df;
    let hi_limit = (sr * 0.43).min(max_bin_hz);

    let mut hs = [0.0_f64; 10];
    let mut freqs = [0.0_f64; 10];
    let mut snrs = [0.0_f64; 10];
    let mut amps = [0.0_f64; 10];
    let mut count = 0usize;
    let mut h1_hz = 0.0_f64;

    let step_ratio = 2.0_f64.powf(5.0 / 1200.0); // 5-cent step across +-10 cents
    let step_log = step_ratio.ln();
    let max_h = if f0_coarse < 75.0 { 10usize } else { 8usize };

    for h in 1..=max_h {
        let hf = h as f64;
        let nom = f0_coarse * hf * (1.0 + b_hint * hf * hf).sqrt();
        if nom >= hi_limit || nom <= 10.0 {
            break;
        }
        let tol = if h <= 2 { 0.024 } else { 0.018 };
        let (p_bin, f_init, pb, is_loc) = peak_psd(psd, df, nom, tol);
        if !is_loc || (chime_mask_active && is_chime_freq(f_init)) {
            continue;
        }
        let fl = eff_floor_at(psd, noise_psd, res_psd, pb);
        let snr_db = 10.0 * (p_bin / fl).max(1e-12).log10();
        if snr_db < 10.0 {
            continue;
        }

        // 5-point parabolic log-magnitude Goertzel polish centered on f_init
        let mut pts = [0.0_f64; 5];
        let mut pfs = [0.0_f64; 5];
        let mut max_i = 2usize;
        let mut max_p = -1.0_f64;
        for (i, off) in (-2isize..=2).enumerate() {
            let f = f_init * step_ratio.powi(off as i32);
            if f <= 10.0 || f >= sr * 0.45 {
                pts[i] = 0.0;
                pfs[i] = f_init;
                continue;
            }
            let pw = goertzel_power(window, sr, f);
            pts[i] = pw;
            pfs[i] = f;
            if pw > max_p {
                max_p = pw;
                max_i = i;
            }
        }
        let f_refined = if max_i > 0 && max_i < 4 {
            let y0 = pts[max_i - 1].max(1e-24).ln();
            let y1 = pts[max_i].max(1e-24).ln();
            let y2 = pts[max_i + 1].max(1e-24).ln();
            let dn = y0 - 2.0 * y1 + y2;
            if dn.abs() > 1e-12 {
                let delta = (0.5 * (y0 - y2) / dn).clamp(-0.5, 0.5);
                (pfs[max_i].ln() + delta * step_log).exp()
            } else {
                pfs[max_i]
            }
        } else {
            pfs[max_i]
        };

        if h == 1 {
            h1_hz = f_refined;
        }
        if count < 10 {
            hs[count] = hf;
            freqs[count] = f_refined;
            snrs[count] = snr_db.min(30.0);
            amps[count] = p_bin.max(1e-24).sqrt();
            count += 1;
        }
    }

    if count == 0 {
        return PolishedPitch {
            f0_hz: f0_coarse,
            b_ema,
            b_valid: b_ema_valid,
            h1_hz,
            partial_spread_cents: 0.0,
            n_partials: 0,
        };
    }

    // Weighted median consensus under b_hint.
    // When < 6.5 cycles fit in the analysis window (e.g. bass B0 = 5.27 cycles), DC/negative-frequency
    // leakage makes weak H1 oscillate; use Cramér-Rao amp*snr_db weighting. Otherwise use capped snr_db
    // so no single beating partial dominates the harmonic consensus on polyphonic guitar strings.
    let cycles_in_win = f0_coarse * (window.len() as f64) / sr.max(1.0);
    let w_of = |amp: f64, snr: f64| -> f64 {
        if cycles_in_win < 6.5 { amp * snr } else { snr }
    };
    let mut ests = [0.0_f64; 10];
    let mut ws = [0.0_f64; 10];
    for i in 0..count {
        let hf = hs[i];
        ests[i] = freqs[i] / (hf * (1.0 + b_hint * hf * hf).sqrt());
        ws[i] = w_of(amps[i], snrs[i]) * if hf <= 4.0 { 1.0 } else { 0.85 };
    }
    let mut s_ests = ests;
    let mut s_ws = ws;
    for i in 0..count {
        for j in (i + 1)..count {
            if s_ests[j] < s_ests[i] {
                s_ests.swap(i, j);
                s_ws.swap(i, j);
            }
        }
    }
    let w_sum: f64 = s_ws[..count].iter().sum();
    let mut w_acc = 0.0_f64;
    let mut f0_med = s_ests[0];
    for i in 0..count {
        w_acc += s_ws[i];
        if w_acc >= 0.5 * w_sum {
            f0_med = s_ests[i];
            break;
        }
    }

    // Robust Huber/IRLS fit for (f0, B) when >= 3 partials pass
    let mut b_use = b_hint;
    let mut valid_out = b_ema_valid;

    if can_update_b && count >= 3 {
        let mut irls_w = [0.0_f64; 10];
        let mut f0_cur = f0_med;
        let mut b_cur = b_hint;
        let mut accepted = false;
        let mut b_fit = b_hint;

        for iter in 0..3usize {
            let mut inlier_count = 0usize;
            for i in 0..count {
                let hf = hs[i];
                let base_w = w_of(amps[i], snrs[i]) / (1.0 + 0.08 * hf);
                if iter == 0 {
                    let r = (1200.0 * (ests[i] / f0_med.max(1e-6)).log2()).abs();
                    // Wide gate on iter 0 keeps B=5e-4 H5 (+10.8c) while trimming wolf H1 (-19c)
                    let hw = if r <= 2.5 {
                        1.0
                    } else if r <= 12.0 {
                        2.5 / r
                    } else {
                        0.0
                    };
                    irls_w[i] = base_w * hw;
                } else {
                    let pred = hf * f0_cur * (1.0 + b_cur * hf * hf).sqrt();
                    let r = (1200.0 * (freqs[i] / pred.max(1e-6)).log2()).abs();
                    let hw = if r <= 2.0 {
                        1.0
                    } else if r <= 10.0 {
                        2.0 / r
                    } else {
                        0.0
                    };
                    irls_w[i] = base_w * hw;
                }
                if irls_w[i] > 0.0 {
                    inlier_count += 1;
                }
            }
            if inlier_count < 3 {
                // Fall back to unweighted base weights if initial median was skewed
                if iter == 0 {
                    for i in 0..count {
                        irls_w[i] = w_of(amps[i], snrs[i]) / (1.0 + 0.08 * hs[i]);
                    }
                } else {
                    break;
                }
            }

            let mut s_w = 0.0_f64;
            let mut s_wx = 0.0_f64;
            let mut s_wy = 0.0_f64;
            let mut s_wxx = 0.0_f64;
            let mut s_wxy = 0.0_f64;
            for i in 0..count {
                let w = irls_w[i];
                if w <= 0.0 {
                    continue;
                }
                let hf = hs[i];
                let x = hf * hf;
                let y = (freqs[i] / hf).powi(2);
                s_w += w;
                s_wx += w * x;
                s_wy += w * y;
                s_wxx += w * x * x;
                s_wxy += w * x * y;
            }
            let denom = s_w * s_wxx - s_wx * s_wx;
            if denom.abs() < 1e-9 {
                break;
            }
            let intercept = (s_wxx * s_wy - s_wx * s_wxy) / denom;
            let slope = (s_w * s_wxy - s_wx * s_wy) / denom;
            if intercept <= 0.0 || !intercept.is_finite() || !slope.is_finite() {
                break;
            }
            let f0_reg = intercept.sqrt();
            let b_raw = (slope / intercept).clamp(0.0, 0.0012);
            if !f0_reg.is_finite() || (1200.0 * (f0_reg / f0_coarse.max(1e-6)).log2()).abs() > 25.0 {
                break;
            }
            f0_cur = f0_reg;
            b_cur = b_raw;

            let mut max_inlier_r = 0.0_f64;
            let mut n_tight = 0usize;
            for i in 0..count {
                if irls_w[i] <= 0.0 {
                    continue;
                }
                let hf = hs[i];
                let pred = hf * f0_reg * (1.0 + b_raw * hf * hf).sqrt();
                let r = (1200.0 * (freqs[i] / pred.max(1e-6)).log2()).abs();
                if r > max_inlier_r {
                    max_inlier_r = r;
                }
                n_tight += 1;
            }
            if n_tight >= 3 && max_inlier_r < 3.0 {
                accepted = true;
                b_fit = b_raw;
            } else {
                accepted = false;
            }
        }

        if accepted {
            b_use = if valid_out {
                (b_use + 0.15 * (b_fit - b_use)).clamp(0.0, 0.0012)
            } else {
                b_fit
            };
            valid_out = true;
        }
    }

    // Final Huber-weighted f0 estimate using b_use (completely rejects wolf-coupled H1 outliers)
    for i in 0..count {
        let hf = hs[i];
        ests[i] = freqs[i] / (hf * (1.0 + b_use * hf * hf).sqrt());
    }
    let mut s2 = ests;
    let mut sw2 = ws;
    for i in 0..count {
        for j in (i + 1)..count {
            if s2[j] < s2[i] {
                s2.swap(i, j);
                sw2.swap(i, j);
            }
        }
    }
    let w2_sum: f64 = sw2[..count].iter().sum();
    let mut w2_acc = 0.0_f64;
    let mut med2 = s2[0];
    for i in 0..count {
        w2_acc += sw2[i];
        if w2_acc >= 0.5 * w2_sum {
            med2 = s2[i];
            break;
        }
    }
    let n_near_med = (0..count)
        .filter(|&i| (1200.0 * (ests[i] / med2.max(1e-6)).log2()).abs() <= 10.0)
        .count();
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    let mut min_r = f64::INFINITY;
    let mut max_r = f64::NEG_INFINITY;
    for i in 0..count {
        let r = 1200.0 * (ests[i] / med2.max(1e-6)).log2();
        let abs_r = r.abs();
        if n_near_med >= 2 && abs_r > 10.0 {
            continue;
        }
        let hw = if abs_r <= 2.0 { 1.0 } else { 2.0 / abs_r };
        let w = ws[i] * hw;
        num += w * ests[i];
        den += w;
        if r < min_r {
            min_r = r;
        }
        if r > max_r {
            max_r = r;
        }
    }
    let f0_final = if den > 1e-18 { num / den } else { med2 };
    let spread = if min_r.is_finite() && max_r.is_finite() {
        (max_r - min_r).max(0.0)
    } else {
        0.0
    };
    if !f0_final.is_finite() || (1200.0 * (f0_final / f0_coarse.max(1e-6)).log2()).abs() > 25.0 {
        return PolishedPitch {
            f0_hz: f0_coarse,
            b_ema: b_use,
            b_valid: valid_out,
            h1_hz,
            partial_spread_cents: spread,
            n_partials: count,
        };
    }

    PolishedPitch {
        f0_hz: f0_final,
        b_ema: b_use,
        b_valid: valid_out,
        h1_hz,
        partial_spread_cents: spread,
        n_partials: count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nsdf::NsdfDetector;

    fn synth_tone(sr: f64, n: usize, harms: &[(f64, f64)]) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f64 / sr;
                let mut v = 0.0;
                for &(f, a) in harms {
                    v += a * (2.0 * PI * f * t).sin();
                }
                v as f32
            })
            .collect()
    }

    #[test]
    fn scorer_recovers_missing_fundamental_e2_over_e3() {
        let sr = 48_000.0;
        let f0 = 82.4069;
        let win = synth_tone(
            sr,
            FULL_WIN_N,
            &[
                (f0 * 1.0, 0.004), // -40 dB re H2
                (f0 * 2.0, 0.40),
                (f0 * 3.0, 0.05),  // -18 dB re H2
                (f0 * 4.0, 0.032),
                (f0 * 5.0, 0.008), // -34 dB re H2
            ],
        );
        let noise = AmbientNoiseModel::new(FULL_WIN_N);
        let mut psd = vec![0.0_f64; SPEC_BINS];
        let mut nsdf = NsdfDetector::new(FULL_WIN_N);
        nsdf.compute_hann_psd(&win, noise.hann(), noise.psd_norm(), &mut psd);
        let df = sr / FULL_FFT_N as f64;

        let s_e2 = HarmonicScorer::score_candidate(f0, &psd, &noise.noise_psd, &noise.res_psd, df, sr, false, 0.0);
        let s_e3 = HarmonicScorer::score_candidate(f0 * 2.0, &psd, &noise.noise_psd, &noise.res_psd, df, sr, false, 0.0);
        assert!(s_e2.score > s_e3.score + 20.0, "E2 ({:.1}) must crush E3 ({:.1})", s_e2.score, s_e3.score);
    }

    #[test]
    fn goertzel_huber_rejects_wolf_coupled_h1_and_fits_b() {
        let sr = 48_000.0;
        let f0 = 146.8324;
        let h1_wolf = f0 * 2.0_f64.powf(-19.0 / 1200.0);
        let win = synth_tone(
            sr,
            FULL_WIN_N,
            &[
                (h1_wolf, 0.45),
                (f0 * 2.0, 0.25),
                (f0 * 3.0, 0.16),
                (f0 * 4.0, 0.10),
                (f0 * 5.0, 0.07),
                (f0 * 6.0, 0.045),
            ],
        );
        let noise = AmbientNoiseModel::new(FULL_WIN_N);
        let mut psd = vec![0.0_f64; SPEC_BINS];
        let mut nsdf = NsdfDetector::new(FULL_WIN_N);
        nsdf.compute_hann_psd(&win, noise.hann(), noise.psd_norm(), &mut psd);
        let df = sr / FULL_FFT_N as f64;

        let res = polish_f0_goertzel_huber(&win, sr, f0, &psd, &noise.noise_psd, &noise.res_psd, df, false, 0.0, false, true);
        let err_c = (1200.0 * (res.f0_hz / f0).log2()).abs();
        assert!(err_c < 0.2, "expected < 0.2c vs harmonic series, got {err_c:.3}c (f0={:.4})", res.f0_hz);
        let h1_err = (1200.0 * (res.h1_hz / h1_wolf).log2()).abs();
        assert!(h1_err < 0.3, "expected accurate h1_hz diagnostic, got {h1_err:.3}c");

        // Stiff string B = 0.0005 recovery
        let b_true = 0.0005;
        let e2 = 82.4069;
        let harms_b: Vec<(f64, f64)> = (1..=5)
            .map(|h| {
                let hf = h as f64;
                (e2 * hf * (1.0 + b_true * hf * hf).sqrt(), 0.3 / hf)
            })
            .collect();
        let win_b = synth_tone(sr, FULL_WIN_N, &harms_b);
        nsdf.compute_hann_psd(&win_b, noise.hann(), noise.psd_norm(), &mut psd);
        let res_b = polish_f0_goertzel_huber(&win_b, sr, e2, &psd, &noise.noise_psd, &noise.res_psd, df, false, 0.0, false, true);
        let err_b = (1200.0 * (res_b.f0_hz / e2).log2()).abs();
        assert!(err_b < 0.2, "expected < 0.2c with B=5e-4, got {err_b:.3}c (B={:.6})", res_b.b_ema);
        assert!(res_b.b_valid && (res_b.b_ema - b_true).abs() < 0.00005, "expected B≈0.0005, got {}", res_b.b_ema);
    }

    #[test]
    fn superflux_ignores_chime_burst_and_fires_on_new_pluck() {
        let sr = 48_000.0;
        let mut onset = SuperFluxOnset::new(FULL_SHORT_N);
        let quiet = synth_tone(sr, FULL_SHORT_N, &[(110.0, 0.05), (220.0, 0.03)]);
        for _ in 0..12 {
            let _ = onset.step(&quiet, sr, 70.0, 2600.0, 1e-4, true);
        }
        let chime = synth_tone(sr, FULL_SHORT_N, &[(110.0, 0.05), (220.0, 0.03), (1046.5, 0.15), (2093.0, 0.05)]);
        let (_, _, chime_fired) = onset.step(&chime, sr, 70.0, 2600.0, 1e-4, true);
        assert!(!chime_fired, "SuperFlux must ignore masked C6/C7 chime burst");

        let pluck = synth_tone(sr, FULL_SHORT_N, &[(110.0, 0.05), (196.0, 0.2), (392.0, 0.15), (588.0, 0.1), (784.0, 0.08), (980.0, 0.06), (1176.0, 0.05)]);
        let (_, _, pluck_fired) = onset.step(&pluck, sr, 70.0, 2600.0, 1e-4, true);
        assert!(pluck_fired, "SuperFlux must fire on fresh broadband pluck");
    }

    #[test]
    fn chime_auto_detect_distinguishes_c6_bell_from_sharp_e4() {
        let sr = 48_000.0;
        let df = sr / FULL_FFT_N as f64;
        let mut nsdf = NsdfDetector::new(FULL_WIN_N);

        // A2 + C6 chime loopback -> MUST trigger chime mask
        let mut noise = AmbientNoiseModel::new(FULL_WIN_N);
        let a2_chime = synth_tone(sr, FULL_WIN_N, &[(110.0, 0.15), (220.0, 0.08), (1046.5, 0.08), (2093.0, 0.02)]);
        let (hann, norm, psd_mut) = noise.hann_norm_psd_mut();
        nsdf.compute_hann_psd(&a2_chime, hann, norm, psd_mut);
        noise.update_chime_mask(df, false, true, 20_000);
        assert!(noise.chime_mask_active(), "expected auto chime mask on A2 + C6 bell");

        // E4 + 90c (f0=347.2 Hz, H3=1041.7 Hz) -> MUST NOT trigger chime mask
        let mut noise2 = AmbientNoiseModel::new(FULL_WIN_N);
        let e4_sharp = synth_tone(sr, FULL_WIN_N, &[(347.2, 0.25), (694.4, 0.35), (1041.7, 0.18), (1388.9, 0.10)]);
        let (hann2, norm2, psd_mut2) = noise2.hann_norm_psd_mut();
        nsdf.compute_hann_psd(&e4_sharp, hann2, norm2, psd_mut2);
        noise2.update_chime_mask(df, false, true, 20_000);
        assert!(!noise2.chime_mask_active(), "sharp E4+90c must NOT trigger false chime mask");
    }

    #[test]
    fn tracker_keeps_octave_without_onset_and_switches_on_onset() {
        let mut tr = TemporalTracker::new();
        let e2 = CandidateScore { refined_f0: 82.0, score: 40.0, total_exc_db: 50.0, odd_snr: 15.0, n_supported: 3, n_odd_supported: 1, h1_supported: false, h1_hz: 0.0, h12_power: 0.0, non_shared_low_power: 0.0 };
        let e3 = CandidateScore { refined_f0: 164.0, score: 48.0, total_exc_db: 55.0, odd_snr: 20.0, n_supported: 3, n_odd_supported: 2, h1_supported: true, h1_hz: 164.0, h12_power: 0.0, non_shared_low_power: 0.0 };
        // Without onset while locked at E2, octave continuity (-22 penalty) holds E2 over +8dB E3 blip
        let picked = tr.select(&[e2, e3], false, true, 82.0).unwrap();
        assert!((picked.refined_f0 - 82.0).abs() < 0.1, "expected octave hold on E2, got {}", picked.refined_f0);
        // With fresh onset, prior resets so new note wins immediately
        let picked_onset = tr.select(&[e2, e3], true, true, 82.0).unwrap();
        assert!((picked_onset.refined_f0 - 164.0).abs() < 0.1, "expected onset switch to E3, got {}", picked_onset.refined_f0);
    }

    #[test]
    fn tracker_downward_subharmonic_guard_branches_and_lock_fallback() {
        let mut tr = TemporalTracker::new();
        let b3 = CandidateScore { refined_f0: 246.94, score: 50.0, total_exc_db: 60.0, odd_snr: 18.0, n_supported: 3, n_odd_supported: 2, h1_supported: true, h1_hz: 246.94, h12_power: 1.0, non_shared_low_power: 1.0 };
        // 1. E2 with H1 supported but weak h12 (< 0.50 * lock_h12) and weak non_shared -> falls back to B3 (no None flicker!)
        let e2_weak = CandidateScore { refined_f0: 82.41, score: 90.0, total_exc_db: 90.0, odd_snr: 25.0, n_supported: 3, n_odd_supported: 2, h1_supported: true, h1_hz: 82.41, h12_power: 0.30, non_shared_low_power: 0.30 };
        let picked1 = tr.select(&[b3, e2_weak], false, true, 246.94).unwrap();
        assert!((picked1.refined_f0 - 246.94).abs() < 0.1, "weak H1-supported E2 must fall back to locked B3, got {}", picked1.refined_f0);
        // 2. E2 with strong non-shared low harmonics (>= 0.50 * lock_h12, >= 3 partials) -> allowed even without H1
        let e2_dom = CandidateScore { refined_f0: 82.41, score: 90.0, total_exc_db: 90.0, odd_snr: 25.0, n_supported: 3, n_odd_supported: 1, h1_supported: false, h1_hz: 0.0, h12_power: 0.60, non_shared_low_power: 0.60 };
        let picked2 = tr.select(&[b3, e2_dom], false, true, 246.94).unwrap();
        assert!((picked2.refined_f0 - 82.41).abs() < 0.1, "non-shared dominant E2 should win, got {}", picked2.refined_f0);
        // 3. When lock_h12 == 0 (locked pitch vanished), require h1_supported
        let e2_no_h1 = CandidateScore { refined_f0: 82.41, score: 80.0, total_exc_db: 80.0, odd_snr: 20.0, n_supported: 3, n_odd_supported: 1, h1_supported: false, h1_hz: 0.0, h12_power: 0.50, non_shared_low_power: 0.50 };
        assert!(tr.select(&[e2_no_h1], false, true, 246.94).is_none(), "missing-H1 subharmonic with no lock candidate must be rejected");
        let e2_with_h1 = CandidateScore { h1_supported: true, h1_hz: 82.41, ..e2_no_h1 };
        let picked3 = tr.select(&[e2_with_h1], false, true, 246.94).unwrap();
        assert!((picked3.refined_f0 - 82.41).abs() < 0.1, "H1-supported E2 should win when lock candidate vanished");
    }
}