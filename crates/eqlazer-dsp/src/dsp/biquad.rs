use std::f64::consts::PI;

#[derive(Clone, Copy, Debug)]
pub struct BiquadCoeffs {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self::bypass()
    }
}

impl BiquadCoeffs {
    pub const fn bypass() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    pub fn design(filter_type: u32, freq_hz: f64, gain_db: f64, q: f64, sr: f64) -> Self {
        let sr = sr.max(8000.0);
        let fc = freq_hz.clamp(10.0, sr * 0.48);
        let q = q.clamp(0.15, 24.0);
        let w0 = 2.0 * PI * fc / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a_lin = 10.0_f64.powf(gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match filter_type {
            // 0 = Bell / Peaking EQ
            0 => {
                if gain_db.abs() < 1e-4 {
                    return Self::bypass();
                }
                (
                    1.0 + alpha * a_lin,
                    -2.0 * cos_w0,
                    1.0 - alpha * a_lin,
                    1.0 + alpha / a_lin,
                    -2.0 * cos_w0,
                    1.0 - alpha / a_lin,
                )
            }
            // 1 = LowShelf
            1 => {
                if gain_db.abs() < 1e-4 {
                    return Self::bypass();
                }
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    2.0 * a_lin * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    -2.0 * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            // 2 = HighShelf
            2 => {
                if gain_db.abs() < 1e-4 {
                    return Self::bypass();
                }
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    -2.0 * a_lin * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    2.0 * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            // 3 = HighPass (Low Cut)
            3 => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            // 4 = LowPass (High Cut)
            4 => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            // 5 = Notch
            5 => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            // 6 = Tilt EQ (gentle broad 1st/2nd-order shelf centered at fc)
            6 => {
                if gain_db.abs() < 1e-4 {
                    return Self::bypass();
                }
                // Broad low/high tilt around fc using wide Q=0.45 high-shelf + inverse half gain
                let tilt_alpha = sin_w0 / (2.0 * 0.45);
                let half_a = 10.0_f64.powf(gain_db / 40.0);
                let two_sqrt = 2.0 * half_a.sqrt() * tilt_alpha;
                let inv_scale = 10.0_f64.powf(-gain_db / 40.0);
                let b0s = half_a * ((half_a + 1.0) + (half_a - 1.0) * cos_w0 + two_sqrt) * inv_scale;
                let b1s = -2.0 * half_a * ((half_a - 1.0) + (half_a + 1.0) * cos_w0) * inv_scale;
                let b2s = half_a * ((half_a + 1.0) + (half_a - 1.0) * cos_w0 - two_sqrt) * inv_scale;
                (
                    b0s,
                    b1s,
                    b2s,
                    (half_a + 1.0) - (half_a - 1.0) * cos_w0 + two_sqrt,
                    2.0 * ((half_a - 1.0) - (half_a + 1.0) * cos_w0),
                    (half_a + 1.0) - (half_a - 1.0) * cos_w0 - two_sqrt,
                )
            }
            // 7 = BandPass (constant 0 dB peak gain, used for Solo)
            7 => (
                alpha,
                0.0,
                -alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            // 8 = AllPass (for phase dispersion / Haas depth)
            8 => (
                1.0 - alpha,
                -2.0 * cos_w0,
                1.0 + alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            _ => return Self::bypass(),
        };

        let inv_a0 = 1.0 / a0;
        Self {
            b0: b0 * inv_a0,
            b1: b1 * inv_a0,
            b2: b2 * inv_a0,
            a1: a1 * inv_a0,
            a2: a2 * inv_a0,
        }
    }

    /// Exact magnitude response |H(e^{jw})| in dB at `freq_hz`.
    pub fn magnitude_db_at(&self, freq_hz: f64, sr: f64) -> f64 {
        let w = 2.0 * PI * freq_hz.clamp(1.0, sr * 0.499) / sr;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_2w = (2.0 * w).cos();
        let sin_2w = (2.0 * w).sin();

        let num_re = self.b0 + self.b1 * cos_w + self.b2 * cos_2w;
        let num_im = -self.b1 * sin_w - self.b2 * sin_2w;
        let den_re = 1.0 + self.a1 * cos_w + self.a2 * cos_2w;
        let den_im = -self.a1 * sin_w - self.a2 * sin_2w;

        let num_sq = num_re * num_re + num_im * num_im;
        let den_sq = (den_re * den_re + den_im * den_im).max(1e-24);
        10.0 * (num_sq / den_sq).max(1e-24).log10()
    }
}

/// 64-bit Transposed Direct Form II Biquad (zero low-frequency quantization noise).
#[derive(Clone, Copy, Debug, Default)]
pub struct BiquadTdf2 {
    pub coeffs: BiquadCoeffs,
    z1: f64,
    z2: f64,
}

impl BiquadTdf2 {
    pub fn set_coeffs(&mut self, coeffs: BiquadCoeffs) {
        self.coeffs = coeffs;
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.coeffs.b0 * x + self.z1;
        let z1_next = self.coeffs.b1 * x - self.coeffs.a1 * y + self.z2;
        let z2_next = self.coeffs.b2 * x - self.coeffs.a2 * y;
        // Denormal clamp
        self.z1 = if z1_next.abs() < 1e-24 { 0.0 } else { z1_next };
        self.z2 = if z2_next.abs() < 1e-24 { 0.0 } else { z2_next };
        y
    }
}

/// 4th-order Linkwitz-Riley stereo crossover filter pair (2 cascaded Butterworth stages).
#[derive(Clone, Copy, Debug, Default)]
pub struct LinkwitzRiley4Stereo {
    lp1_l: BiquadTdf2,
    lp2_l: BiquadTdf2,
    lp1_r: BiquadTdf2,
    lp2_r: BiquadTdf2,
    hp1_l: BiquadTdf2,
    hp2_l: BiquadTdf2,
    hp1_r: BiquadTdf2,
    hp2_r: BiquadTdf2,
}

impl LinkwitzRiley4Stereo {
    pub fn configure(&mut self, freq_hz: f64, sr: f64) {
        let q_bw = std::f64::consts::FRAC_1_SQRT_2;
        let lp = BiquadCoeffs::design(4, freq_hz, 0.0, q_bw, sr);
        let hp = BiquadCoeffs::design(3, freq_hz, 0.0, q_bw, sr);
        self.lp1_l.set_coeffs(lp);
        self.lp2_l.set_coeffs(lp);
        self.lp1_r.set_coeffs(lp);
        self.lp2_r.set_coeffs(lp);
        self.hp1_l.set_coeffs(hp);
        self.hp2_l.set_coeffs(hp);
        self.hp1_r.set_coeffs(hp);
        self.hp2_r.set_coeffs(hp);
    }

    pub fn reset(&mut self) {
        self.lp1_l.reset();
        self.lp2_l.reset();
        self.lp1_r.reset();
        self.lp2_r.reset();
        self.hp1_l.reset();
        self.hp2_l.reset();
        self.hp1_r.reset();
        self.hp2_r.reset();
    }

    #[inline(always)]
    pub fn split(&mut self, l: f64, r: f64) -> ((f64, f64), (f64, f64)) {
        let low_l = self.lp2_l.process(self.lp1_l.process(l));
        let low_r = self.lp2_r.process(self.lp1_r.process(r));
        let high_l = self.hp2_l.process(self.hp1_l.process(l));
        let high_r = self.hp2_r.process(self.hp1_r.process(r));
        ((low_l, low_r), (high_l, high_r))
    }
}
