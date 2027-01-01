//! Self-contained iterative packed real radix-2 FFT and Hann window generator.
//!
//! Zero external dependencies and zero heap allocations inside `compute_hann_psd`.

use std::f64::consts::PI;

/// Build a symmetric Hann window of length `win_n` and its one-sided power
/// normalization factor `4.0 / sum(w)^2` matching Chorda's spectrum contract.
pub fn make_hann_window(win_n: usize) -> (Vec<f64>, f64) {
    let mut hann = vec![0.0_f64; win_n];
    let mut sum = 0.0_f64;
    let denom = (win_n.saturating_sub(1)).max(1) as f64;
    for (i, w) in hann.iter_mut().enumerate() {
        let v = 0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos());
        *w = v;
        sum += v;
    }
    let norm = 4.0 / (sum * sum).max(1e-12);
    (hann, norm)
}

/// Pre-allocated packed `fft_n / 2` complex FFT for purely real Hann-windowed PSD.
pub struct RealFft {
    fft_n: usize,
    re: Vec<f64>,
    im: Vec<f64>,
    bit_rev: Vec<usize>,
    tw_re: Vec<f64>,
    tw_im: Vec<f64>,
}

impl RealFft {
    pub fn new(fft_n: usize) -> Self {
        assert!(fft_n.is_power_of_two() && fft_n >= 512);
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
            fft_n,
            re: vec![0.0; half_n],
            im: vec![0.0; half_n],
            bit_rev,
            tw_re,
            tw_im,
        }
    }

    #[inline]
    fn fft_half_forward(&mut self) {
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
                    let wi = tw_im[tw_idx];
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
    }

    /// Compute zero-padded Hann-windowed one-sided power spectral density into
    /// `out_psd` using a packed `fft_n / 2` real FFT (0 heap allocations).
    pub fn compute_hann_psd(&mut self, window: &[f32], hann: &[f64], norm: f64, out_psd: &mut [f64]) {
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
        self.fft_half_forward();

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_real_fft_matches_direct_dft() {
        let win_n = 256usize;
        let fft_n = 512usize;
        let mut fft = RealFft::new(fft_n);
        let (hann, norm) = make_hann_window(win_n);
        let mut win = vec![0.0_f32; win_n];
        for (i, slot) in win.iter_mut().enumerate() {
            *slot = ((i as f64 * 0.13).sin() + 0.5 * (i as f64 * 0.37).cos()) as f32;
        }
        let mut psd = vec![0.0_f64; 257];
        fft.compute_hann_psd(&win, &hann, norm, &mut psd);
        for k in [0usize, 1, 5, 63, 128, 255] {
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for i in 0..win_n {
                let ang = -2.0 * PI * (k * i) as f64 / fft_n as f64;
                let s = (win[i] as f64) * hann[i];
                re += s * ang.cos();
                im += s * ang.sin();
            }
            let exact = (re * re + im * im) * norm;
            assert!((psd[k] - exact).abs() < 1e-10, "psd k={k}: got {} want {exact}", psd[k]);
        }
    }
}
