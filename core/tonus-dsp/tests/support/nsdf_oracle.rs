//! Test-only FFT-accelerated McLeod Pitch Method (NSDF) oracle.
//!
//! Uses a self-contained iterative radix-2 Cooley-Tukey FFT with pre-computed
//! bit-reversal indices and twiddle tables.

#![allow(dead_code)]

use std::f64::consts::PI;

/// Pre-allocated FFT-NSDF detector for a fixed power-of-two window size `n`.
/// Uses a packed `fft_n / 2` complex FFT for purely real signals (zero alloc, >2x faster than complex N-pt).
pub struct NsdfDetector {
    n: usize,
    fft_n: usize,
    re: Vec<f64>,
    im: Vec<f64>,
    pwr: Vec<f64>,
    bit_rev: Vec<usize>,
    tw_re: Vec<f64>,
    tw_im: Vec<f64>,
    nsdf: Vec<f64>,
    acf: Vec<f64>,
    m_vec: Vec<f64>,
}

impl NsdfDetector {
    pub fn new(window_size: usize) -> Self {
        assert!(window_size.is_power_of_two() && window_size >= 256);
        let fft_n = window_size * 2;
        let half_n = fft_n / 2;
        let bits = half_n.trailing_zeros();
        let mut bit_rev = vec![0usize; half_n];
        for (i, slot) in bit_rev.iter_mut().enumerate() {
            *slot = i.reverse_bits() >> (usize::BITS - bits);
        }
        let mut tw_re = Vec::with_capacity(half_n);
        let mut tw_im = Vec::with_capacity(half_n);
        for k in 0..half_n {
            let angle = -2.0 * PI * (k as f64) / (fft_n as f64);
            tw_re.push(angle.cos());
            tw_im.push(angle.sin());
        }
        Self {
            n: window_size,
            fft_n,
            re: vec![0.0; half_n],
            im: vec![0.0; half_n],
            pwr: vec![0.0; half_n + 1],
            bit_rev,
            tw_re,
            tw_im,
            nsdf: vec![0.0; window_size],
            acf: vec![0.0; window_size],
            m_vec: vec![0.0; window_size],
        }
    }

    #[inline]
    pub fn window_size(&self) -> usize {
        self.n
    }

    /// In-place radix-2 complex FFT over `m = fft_n / 2` elements reusing full-`fft_n` twiddles (`step = fft_n / len`).
    #[inline]
    fn fft_half_in_place(&mut self, inverse: bool) {
        let m = self.fft_n / 2;
        let re = &mut self.re[..m];
        let im = &mut self.im[..m];
        let bit_rev = &self.bit_rev[..m];
        for i in 0..m {
            let j = bit_rev[i];
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let tw_re = &self.tw_re;
        let tw_im = &self.tw_im;
        let mut len = 2usize;
        while len <= m {
            let half = len / 2;
            let step = self.fft_n / len;
            let mut start = 0usize;
            while start < m {
                let mut tw_idx = 0usize;
                for k in 0..half {
                    let wr = tw_re[tw_idx];
                    let wi = if inverse { -tw_im[tw_idx] } else { tw_im[tw_idx] };
                    let a = start + k;
                    let b = a + half;
                    let rb = re[b];
                    let ib = im[b];
                    let tr = wr * rb - wi * ib;
                    let ti = wr * ib + wi * rb;
                    let ra = re[a];
                    let ia = im[a];
                    re[b] = ra - tr;
                    im[b] = ia - ti;
                    re[a] = ra + tr;
                    im[a] = ia + ti;
                    tw_idx += step;
                }
                start += len;
            }
            len <<= 1;
        }
        if inverse {
            let inv_m = 1.0 / (m as f64);
            for i in 0..m {
                re[i] *= inv_m;
                im[i] *= inv_m;
            }
        }
    }

    /// Compute real autocorrelation `acf[0..n]` using packed `fft_n / 2` forward+inverse real FFT.
    #[inline]
    fn compute_real_acf(&mut self, win: &[f32]) {
        let n = self.n;
        let m = self.fft_n / 2;
        let half_pairs = n / 2;
        for i in 0..half_pairs {
            self.re[i] = win[2 * i] as f64;
            self.im[i] = win[2 * i + 1] as f64;
        }
        for i in half_pairs..m {
            self.re[i] = 0.0;
            self.im[i] = 0.0;
        }
        self.fft_half_in_place(false);

        let r0 = self.re[0];
        let i0 = self.im[0];
        let dc = r0 + i0;
        let nyq = r0 - i0;
        self.pwr[0] = dc * dc;
        self.pwr[m] = nyq * nyq;
        let q = m / 2;
        for k in 1..q {
            let mk = m - k;
            let r1 = self.re[k];
            let i1 = self.im[k];
            let r2 = self.re[mk];
            let i2 = self.im[mk];
            let ur = 0.5 * (r1 + r2);
            let ui = 0.5 * (i1 - i2);
            let vr = 0.5 * (i1 + i2);
            let vi = -0.5 * (r1 - r2);
            let wr = self.tw_re[k];
            let wi = self.tw_im[k];
            let tr = wr * vr - wi * vi;
            let ti = wr * vi + wi * vr;
            let xkr = ur + tr;
            let xki = ui + ti;
            let xmr = ur - tr;
            let xmi = -(ui - ti);
            self.pwr[k] = xkr * xkr + xki * xki;
            self.pwr[mk] = xmr * xmr + xmi * xmi;
        }
        let rq = self.re[q];
        let iq = self.im[q];
        self.pwr[q] = rq * rq + iq * iq;

        // Pack purely real even power spectrum back for m-pt inverse FFT (0.5 / m = 1 / fft_n).
        self.re[0] = 0.5 * (self.pwr[0] + self.pwr[m]);
        self.im[0] = 0.5 * (self.pwr[0] - self.pwr[m]);
        for k in 1..q {
            let mk = m - k;
            let pk = self.pwr[k];
            let pm = self.pwr[mk];
            let u = 0.5 * (pk + pm);
            let d = 0.5 * (pk - pm);
            let wr = self.tw_re[k];
            let wi = self.tw_im[k];
            let im_val = wr * d;
            self.re[k] = u + wi * d;
            self.im[k] = im_val;
            self.re[mk] = u - wi * d;
            self.im[mk] = im_val;
        }
        self.re[q] = self.pwr[q];
        self.im[q] = 0.0;

        self.fft_half_in_place(true);
        for i in 0..half_pairs {
            self.acf[2 * i] = self.re[i];
            self.acf[2 * i + 1] = self.im[i];
        }
    }

    /// Find pitch frequency (Hz) and clarity (0..1) using McLeod Pitch Method.
    /// Zero heap allocations.
    pub fn find_pitch(
        &mut self,
        window: &[f32],
        sample_rate: f64,
        min_freq_hz: f64,
        max_freq_hz: f64,
        clarity_threshold: f64,
    ) -> Option<(f64, f64)> {
        self.find_pitch_with_hint(window, sample_rate, min_freq_hz, max_freq_hz, clarity_threshold, None)
    }

    /// Find pitch frequency (Hz) and clarity (0..1) using McLeod Pitch Method, optionally
    /// biasing toward `expected_freq_hz` (±6% tau window) when already locked and not re-plucking.
    /// Zero heap allocations.
    pub fn find_pitch_with_hint(
        &mut self,
        window: &[f32],
        sample_rate: f64,
        min_freq_hz: f64,
        max_freq_hz: f64,
        clarity_threshold: f64,
        expected_freq_hz: Option<f64>,
    ) -> Option<(f64, f64)> {
        if window.len() < self.n || min_freq_hz <= 0.0 || max_freq_hz <= min_freq_hz {
            return None;
        }
        let n = self.n;
        let offset = window.len() - n;
        let win = &window[offset..];

        // Real autocorrelation via packed fft_n/2 FFT -> |X|^2 -> IFFT
        self.compute_real_acf(win);

        // McLeod normalizing term m(tau) = sum(x_i^2, i=0..n-tau-1) + sum(x_{i+tau}^2, i=0..n-tau-1)
        let mut total_energy = 0.0_f64;
        for &x in win {
            let xd = x as f64;
            total_energy += xd * xd;
        }
        if total_energy <= 1e-12 {
            return None;
        }
        let mut m = 2.0 * total_energy;
        self.m_vec[0] = m;
        self.nsdf[0] = 1.0;
        for tau in 1..n {
            let left = win[tau - 1] as f64;
            let right = win[n - tau] as f64;
            m -= left * left + right * right;
            self.m_vec[tau] = m;
            self.nsdf[tau] = if m > 1e-12 {
                (2.0 * self.acf[tau] / m).clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }

        let min_tau = ((sample_rate / max_freq_hz).floor() as usize).max(2);
        let max_tau = ((sample_rate / min_freq_hz).ceil() as usize).min(n - 2);
        if min_tau >= max_tau {
            return None;
        }

        // Find the first negative zero-crossing after lag 0, then pick key maxima in positive lobes.
        let mut i = 1usize;
        while i < max_tau && self.nsdf[i] > 0.0 {
            i += 1;
        }
        let mut best_global_val = 0.0_f64;
        let mut chosen_tau = 0.0_f64;
        let mut chosen_val = 0.0_f64;

        // First pass: find highest positive-lobe maximum strictly inside [min_tau, max_tau]
        let mut scan = i.max(1);
        while scan < max_tau {
            while scan < max_tau && self.nsdf[scan] <= 0.0 {
                scan += 1;
            }
            if scan >= max_tau {
                break;
            }
            let mut lobe_max_val = -1.0_f64;
            while scan < max_tau && self.nsdf[scan] > 0.0 {
                if scan >= min_tau && self.nsdf[scan] > lobe_max_val {
                    lobe_max_val = self.nsdf[scan];
                }
                scan += 1;
            }
            if lobe_max_val > best_global_val {
                best_global_val = lobe_max_val;
            }
        }

        if best_global_val < clarity_threshold {
            return None;
        }

        // Helper for parabolic peak interpolation around `lobe_idx`.
        let interpolate = |nsdf: &[f64], lobe_idx: usize| -> (f64, f64) {
            let y0 = nsdf[lobe_idx - 1];
            let y1 = nsdf[lobe_idx];
            let y2 = nsdf[lobe_idx + 1];
            let denom = y0 - 2.0 * y1 + y2;
            let shift = if denom.abs() > 1e-12 {
                (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            (lobe_idx as f64 + shift, (y1 - 0.25 * (y0 - y2) * shift).clamp(0.0, 1.0))
        };

        // Optional continuity bias when locked & not re-plucking: prefer lobe within +/-6% of expected_tau
        // as long as its peak reaches >= 0.80 * best_global_val (and clarity_threshold).
        if let Some(ef) = expected_freq_hz {
            if ef.is_finite() && ef >= min_freq_hz && ef <= max_freq_hz {
                let exp_tau = sample_rate / ef;
                let lo_tau = exp_tau * 0.94;
                let hi_tau = exp_tau * 1.06;
                let bias_thresh = (best_global_val * 0.80).max(clarity_threshold);
                let mut best_bias_val = -1.0_f64;
                let mut best_bias_idx = 0usize;
                let mut scan_b = i.max(1);
                while scan_b < max_tau {
                    while scan_b < max_tau && self.nsdf[scan_b] <= 0.0 {
                        scan_b += 1;
                    }
                    if scan_b >= max_tau {
                        break;
                    }
                    let mut lobe_idx = scan_b;
                    let mut lobe_val = -1.0_f64;
                    while scan_b < max_tau && self.nsdf[scan_b] > 0.0 {
                        if scan_b >= min_tau && self.nsdf[scan_b] > lobe_val {
                            lobe_val = self.nsdf[scan_b];
                            lobe_idx = scan_b;
                        }
                        scan_b += 1;
                    }
                    let tau_f = lobe_idx as f64;
                    if lobe_val >= bias_thresh
                        && lobe_idx >= min_tau
                        && lobe_idx + 1 < n
                        && tau_f >= lo_tau
                        && tau_f <= hi_tau
                        && lobe_val > best_bias_val
                    {
                        best_bias_val = lobe_val;
                        best_bias_idx = lobe_idx;
                    }
                }
                if best_bias_idx >= min_tau && best_bias_idx + 1 < n {
                    let (t, v) = interpolate(&self.nsdf, best_bias_idx);
                    chosen_tau = t;
                    chosen_val = v;
                }
            }
        }

        // Second pass (MPM rule): take the FIRST key maximum >= k * best_global_val
        // Use k = 0.90 to favor true fundamental even when 2nd harmonic is strong.
        if chosen_tau <= 0.0 {
            let threshold = best_global_val * 0.90;
            let mut scan2 = i.max(1);
            while scan2 < max_tau {
                while scan2 < max_tau && self.nsdf[scan2] <= 0.0 {
                    scan2 += 1;
                }
                if scan2 >= max_tau {
                    break;
                }
                let mut lobe_idx = scan2;
                let mut lobe_val = -1.0_f64;
                while scan2 < max_tau && self.nsdf[scan2] > 0.0 {
                    if scan2 >= min_tau && self.nsdf[scan2] > lobe_val {
                        lobe_val = self.nsdf[scan2];
                        lobe_idx = scan2;
                    }
                    scan2 += 1;
                }
                if lobe_val >= threshold && lobe_idx >= min_tau && lobe_idx + 1 < n {
                    let (t, v) = interpolate(&self.nsdf, lobe_idx);
                    chosen_tau = t;
                    chosen_val = v;
                    break;
                }
            }
        }

        if chosen_tau <= 0.0 {
            return None;
        }
        let freq = sample_rate / chosen_tau;
        if !freq.is_finite() || freq < min_freq_hz || freq > max_freq_hz || chosen_val < clarity_threshold {
            return None;
        }
        Some((freq, chosen_val))
    }

    /// Compute zero-padded Hann-windowed one-sided power spectral density into `out_psd`
    /// using packed `fft_n / 2` real FFT (0 heap allocations).
    pub(crate) fn compute_hann_psd(&mut self, window: &[f32], hann: &[f64], norm: f64, out_psd: &mut [f64]) {
        // Allow zero-padded windows larger than `self.n` (e.g. 3072-sample bass window in 4096-pt FFT).
        let n = window.len().min(hann.len()).min(self.fft_n);
        let m = self.fft_n / 2;
        let full_pairs = n / 2;
        for i in 0..full_pairs {
            self.re[i] = (window[2 * i] as f64) * hann[2 * i];
            self.im[i] = (window[2 * i + 1] as f64) * hann[2 * i + 1];
        }
        let mut start = full_pairs;
        if n & 1 == 1 {
            self.re[full_pairs] = (window[n - 1] as f64) * hann[n - 1];
            self.im[full_pairs] = 0.0;
            start = full_pairs + 1;
        }
        for i in start..m {
            self.re[i] = 0.0;
            self.im[i] = 0.0;
        }
        self.fft_half_in_place(false);

        let bins = out_psd.len().min(m);
        if bins > 0 {
            let dc = self.re[0] + self.im[0];
            out_psd[0] = dc * dc * norm;
        }
        let q = m / 2;
        for k in 1..q {
            let mk = m - k;
            let r1 = self.re[k];
            let i1 = self.im[k];
            let r2 = self.re[mk];
            let i2 = self.im[mk];
            let ur = 0.5 * (r1 + r2);
            let ui = 0.5 * (i1 - i2);
            let vr = 0.5 * (i1 + i2);
            let vi = -0.5 * (r1 - r2);
            let wr = self.tw_re[k];
            let wi = self.tw_im[k];
            let tr = wr * vr - wi * vi;
            let ti = wr * vi + wi * vr;
            if k < bins {
                let xkr = ur + tr;
                let xki = ui + ti;
                out_psd[k] = (xkr * xkr + xki * xki) * norm;
            }
            if mk < bins {
                let xmr = ur - tr;
                let xmi = -(ui - ti);
                out_psd[mk] = (xmr * xmr + xmi * xmi) * norm;
            }
        }
        if q < bins {
            let rq = self.re[q];
            let iq = self.im[q];
            out_psd[q] = (rq * rq + iq * iq) * norm;
        }
        for slot in &mut out_psd[bins..] {
            *slot = 0.0;
        }
    }

    /// Return up to 4 strongest positive-lobe NSDF peaks `(freq_hz, clarity)` sorted descending
    /// by clarity, without any `±6%` continuity lock trap. Zero heap allocations.
    pub(crate) fn compute_nsdf_top_peaks(
        &mut self,
        window: &[f32],
        sample_rate: f64,
        min_freq_hz: f64,
        max_freq_hz: f64,
        clarity_threshold: f64,
        out: &mut [(f64, f64); 4],
    ) -> usize {
        if window.len() < self.n || min_freq_hz <= 0.0 || max_freq_hz <= min_freq_hz {
            return 0;
        }
        let n = self.n;
        let offset = window.len() - n;
        let win = &window[offset..];

        self.compute_real_acf(win);

        let mut total_energy = 0.0_f64;
        for &x in win {
            let xd = x as f64;
            total_energy += xd * xd;
        }
        if total_energy <= 1e-12 {
            return 0;
        }
        let mut m = 2.0 * total_energy;
        self.m_vec[0] = m;
        self.nsdf[0] = 1.0;
        for tau in 1..n {
            let left = win[tau - 1] as f64;
            let right = win[n - tau] as f64;
            m -= left * left + right * right;
            self.m_vec[tau] = m;
            self.nsdf[tau] = if m > 1e-12 {
                (2.0 * self.acf[tau] / m).clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }

        let min_tau = ((sample_rate / max_freq_hz).floor() as usize).max(2);
        let max_tau = ((sample_rate / min_freq_hz).ceil() as usize).min(n - 2);
        if min_tau >= max_tau {
            return 0;
        }

        // Skip lag-0 lobe
        let mut scan = 1usize;
        while scan < max_tau && self.nsdf[scan] > 0.0 {
            scan += 1;
        }

        let mut count = 0usize;
        while scan < max_tau {
            while scan < max_tau && self.nsdf[scan] <= 0.0 {
                scan += 1;
            }
            if scan >= max_tau {
                break;
            }
            let mut lobe_idx = scan;
            let mut lobe_val = -1.0_f64;
            while scan < max_tau && self.nsdf[scan] > 0.0 {
                if scan >= min_tau && self.nsdf[scan] > lobe_val {
                    lobe_val = self.nsdf[scan];
                    lobe_idx = scan;
                }
                scan += 1;
            }
            if lobe_val >= clarity_threshold && lobe_idx >= min_tau && lobe_idx + 1 < n {
                let y0 = self.nsdf[lobe_idx - 1];
                let y1 = self.nsdf[lobe_idx];
                let y2 = self.nsdf[lobe_idx + 1];
                let denom = y0 - 2.0 * y1 + y2;
                let shift = if denom.abs() > 1e-12 {
                    (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5)
                } else {
                    0.0
                };
                let tau_interp = lobe_idx as f64 + shift;
                let val_interp = (y1 - 0.25 * (y0 - y2) * shift).clamp(0.0, 1.0);
                let freq = sample_rate / tau_interp;
                if freq.is_finite() && freq >= min_freq_hz && freq <= max_freq_hz && val_interp >= clarity_threshold {
                    if count < 4 {
                        out[count] = (freq, val_interp);
                        count += 1;
                    } else {
                        let mut min_i = 0usize;
                        for j in 1..4 {
                            if out[j].1 < out[min_i].1 {
                                min_i = j;
                            }
                        }
                        if val_interp > out[min_i].1 {
                            out[min_i] = (freq, val_interp);
                        }
                    }
                }
            }
        }

        // Sort descending by clarity
        for i in 0..count {
            for j in (i + 1)..count {
                if out[j].1 > out[i].1 {
                    out.swap(i, j);
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_real_fft_matches_direct_acf_and_dft() {
        let n = 256usize;
        let mut det = NsdfDetector::new(n);
        let mut win = vec![0.0_f32; n];
        let mut hann = vec![0.0_f64; n];
        for i in 0..n {
            win[i] = ((i as f64 * 0.13).sin() + 0.5 * (i as f64 * 0.37).cos()) as f32;
            hann[i] = 0.5 * (1.0 - (2.0 * PI * i as f64 / (n - 1) as f64).cos());
        }
        det.compute_real_acf(&win);
        for lag in [0usize, 1, 2, 7, 19, 64, 127, 255] {
            let mut exact = 0.0_f64;
            for i in 0..(n - lag) {
                exact += (win[i] as f64) * (win[i + lag] as f64);
            }
            assert!((det.acf[lag] - exact).abs() < 1e-9, "acf lag={lag}: got {} want {exact}", det.acf[lag]);
        }
        let mut psd = vec![0.0_f64; n];
        det.compute_hann_psd(&win, &hann, 1.0, &mut psd);
        let fft_n = n * 2;
        for k in [0usize, 1, 5, 63, 128, 255] {
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for i in 0..n {
                let ang = -2.0 * PI * (k * i) as f64 / fft_n as f64;
                let s = (win[i] as f64) * hann[i];
                re += s * ang.cos();
                im += s * ang.sin();
            }
            let exact = re * re + im * im;
            assert!((psd[k] - exact).abs() < 1e-7, "psd k={k}: got {} want {exact}", psd[k]);
        }
    }
}
