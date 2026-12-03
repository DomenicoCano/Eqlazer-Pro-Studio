use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2, LinkwitzRiley4Stereo};

const LIMITER_LOOKAHEAD: usize = 72; // ~1.5 ms at 48 kHz
const LIMITER_BUF_LEN: usize = 128;

pub struct DynamicsProcessor {
    // ISO 226 dynamic loudness contour
    loud_low_l: BiquadTdf2,
    loud_low_r: BiquadTdf2,
    loud_high_l: BiquadTdf2,
    loud_high_r: BiquadTdf2,
    loud_env: f64,
    last_loud_db: f64,

    // 3-band Linkwitz-Riley Mastering Compressor ("Smart Glue / OTT")
    xover_low_mid: LinkwitzRiley4Stereo,
    xover_mid_high: LinkwitzRiley4Stereo,
    band_env: [f64; 3],
    pub gr_bands_db: [f32; 3],

    // Lookahead True-Peak Brickwall Limiter
    lim_buf_l: [f64; LIMITER_BUF_LEN],
    lim_buf_r: [f64; LIMITER_BUF_LEN],
    lim_pos: usize,
    lim_gain: f64,
    pub gr_limiter_db: f32,

    sr: f64,
    lookahead_samples: usize,
    atk_c: f64,
    rel_c: f64,
    lim_rel_c: f64,
    loud_c: f64,
    comp_sub_tick: u8,
    cached_band_gain_lin: [f64; 3],
    last_ceiling_db: f64,
    cached_ceiling_lin: f64,
    cached_window_peak: f64,
    cached_peak_age: usize,
}

impl DynamicsProcessor {
    pub fn new(sr: f64) -> Self {
        let mut s = Self {
            loud_low_l: BiquadTdf2::default(),
            loud_low_r: BiquadTdf2::default(),
            loud_high_l: BiquadTdf2::default(),
            loud_high_r: BiquadTdf2::default(),
            loud_env: 0.0,
            last_loud_db: -100.0,
            xover_low_mid: LinkwitzRiley4Stereo::default(),
            xover_mid_high: LinkwitzRiley4Stereo::default(),
            band_env: [0.0; 3],
            gr_bands_db: [0.0; 3],
            lim_buf_l: [0.0; LIMITER_BUF_LEN],
            lim_buf_r: [0.0; LIMITER_BUF_LEN],
            lim_pos: 0,
            lim_gain: 1.0,
            gr_limiter_db: 0.0,
            sr,
            lookahead_samples: LIMITER_LOOKAHEAD,
            atk_c: 0.0,
            rel_c: 0.0,
            lim_rel_c: 0.0,
            loud_c: 0.0,
            comp_sub_tick: 0,
            cached_band_gain_lin: [1.0; 3],
            last_ceiling_db: -999.0,
            cached_ceiling_lin: 0.988,
            cached_window_peak: 0.0,
            cached_peak_age: LIMITER_LOOKAHEAD,
        };
        s.configure(sr);
        s
    }

    pub fn configure(&mut self, sr: f64) {
        self.sr = sr.max(8000.0);
        self.xover_low_mid.configure(180.0, self.sr);
        self.xover_mid_high.configure(2800.0, self.sr);
        self.lookahead_samples = ((0.0015 * self.sr).round() as usize).clamp(16, LIMITER_BUF_LEN - 2);
        self.atk_c = (-1.0 / (0.008 * self.sr)).exp();
        self.rel_c = (-1.0 / (0.095 * self.sr)).exp();
        self.lim_rel_c = (-1.0 / (0.055 * self.sr)).exp();
        self.loud_c = (-1.0 / (0.180 * self.sr)).exp();
    }

    pub fn reset(&mut self) {
        self.loud_low_l.reset();
        self.loud_low_r.reset();
        self.loud_high_l.reset();
        self.loud_high_r.reset();
        self.loud_env = 0.0;
        self.last_loud_db = -100.0;
        self.xover_low_mid.reset();
        self.xover_mid_high.reset();
        self.band_env = [0.0; 3];
        self.gr_bands_db = [0.0; 3];
        self.lim_buf_l.fill(0.0);
        self.lim_buf_r.fill(0.0);
        self.lim_pos = 0;
        self.lim_gain = 1.0;
        self.gr_limiter_db = 0.0;
        self.comp_sub_tick = 0;
        self.cached_band_gain_lin = [1.0; 3];
        self.cached_window_peak = 0.0;
        self.cached_peak_age = self.lookahead_samples;
    }

    #[inline(always)]
    pub fn process_loudness_and_comp(
        &mut self,
        mut l: f64,
        mut r: f64,
        loudness_enabled: bool,
        loudness_pct: f64,
        comp_enabled: bool,
        glue_pct: f64,
        upward_pct: f64,
        band_gains_db: [f64; 3],
    ) -> (f64, f64) {
        // 1. ISO 226 Fletcher-Munson dynamic loudness contour
        if loudness_enabled && loudness_pct > 0.5 {
            let level = 0.5 * (l.abs() + r.abs());
            let lc = self.loud_c;
            self.loud_env = lc * self.loud_env + (1.0 - lc) * level;
            let env_db = 20.0 * (self.loud_env + 1e-6).log10();
            // Boost gently at quiet listening levels (-40..-12 dBFS), ease off near 0 dBFS
            let quiet_factor = ((-8.0 - env_db) / 28.0).clamp(0.15, 1.0);
            let boost_db = (loudness_pct / 100.0) * 5.2 * quiet_factor;
            if (boost_db - self.last_loud_db).abs() > 0.15 {
                self.last_loud_db = boost_db;
                let lc_c = BiquadCoeffs::design(1, 92.0, boost_db, 0.65, self.sr);
                let hc_c = BiquadCoeffs::design(2, 9600.0, boost_db * 0.65, 0.70, self.sr);
                self.loud_low_l.set_coeffs(lc_c);
                self.loud_low_r.set_coeffs(lc_c);
                self.loud_high_l.set_coeffs(hc_c);
                self.loud_high_r.set_coeffs(hc_c);
            }
            l = self.loud_high_l.process(self.loud_low_l.process(l));
            r = self.loud_high_r.process(self.loud_low_r.process(r));
        }

        // 2. 3-Band Linkwitz-Riley Smart Glue + Upward Micro-Detail Compressor
        if comp_enabled
            && (glue_pct > 0.2
                || upward_pct > 0.2
                || band_gains_db.iter().any(|g| g.abs() > 0.05))
        {
            let ((low_l, low_r), (mh_l, mh_r)) = self.xover_low_mid.split(l, r);
            let ((mid_l, mid_r), (high_l, high_r)) = self.xover_mid_high.split(mh_l, mh_r);

            let mut bands_l = [low_l, mid_l, high_l];
            let mut bands_r = [low_r, mid_r, high_r];

            for i in 0..3 {
                let peak = bands_l[i].abs().max(bands_r[i].abs());
                let c = if peak > self.band_env[i] {
                    self.atk_c
                } else {
                    self.rel_c
                };
                self.band_env[i] = c * self.band_env[i] + (1.0 - c) * peak;
            }

            // Recompute dB/powf gain curves every 4 samples (0.083 ms vs 8 ms attack)
            if (self.comp_sub_tick & 3) == 0 {
                let glue = (glue_pct / 100.0).clamp(0.0, 1.0);
                let upward = (upward_pct / 100.0).clamp(0.0, 1.0);
                let thresholds = [-16.0_f64, -18.0, -20.0];

                for i in 0..3 {
                    let env_db = 20.0 * (self.band_env[i] + 1e-7).log10();
                    let mut gain_db = band_gains_db[i];

                    if glue > 0.005 && env_db > thresholds[i] {
                        let over = env_db - thresholds[i];
                        let ratio_factor = 0.52 * glue;
                        let down = -over * ratio_factor;
                        gain_db += down;
                        self.gr_bands_db[i] = down as f32;
                    } else {
                        self.gr_bands_db[i] *= 0.996;
                    }

                    if upward > 0.005 && env_db > -60.0 && env_db < -20.0 {
                        let gate = ((env_db + 60.0) / 8.0).clamp(0.0, 1.0);
                        let under = (-20.0 - env_db).min(24.0);
                        let up = under * 0.24 * upward * gate;
                        gain_db += up.min(5.5);
                    }

                    gain_db += glue * 1.1;
                    self.cached_band_gain_lin[i] =
                        10.0_f64.powf(gain_db.clamp(-12.0, 10.0) / 20.0);
                }
            }
            self.comp_sub_tick = self.comp_sub_tick.wrapping_add(1);

            for i in 0..3 {
                let g_lin = self.cached_band_gain_lin[i];
                bands_l[i] *= g_lin;
                bands_r[i] *= g_lin;
            }

            l = bands_l[0] + bands_l[1] + bands_l[2];
            r = bands_r[0] + bands_r[1] + bands_r[2];
        } else {
            self.gr_bands_db = [0.0; 3];
        }

        (l, r)
    }

    #[inline(always)]
    pub fn process_limiter(
        &mut self,
        l: f64,
        r: f64,
        limiter_enabled: bool,
        ceiling_db: f64,
    ) -> (f64, f64) {
        if !limiter_enabled {
            self.gr_limiter_db = 0.0;
            return (l, r);
        }

        if (ceiling_db - self.last_ceiling_db).abs() > 1e-4 {
            self.last_ceiling_db = ceiling_db;
            self.cached_ceiling_lin = 10.0_f64.powf(ceiling_db.clamp(-6.0, -0.02) / 20.0);
        }
        let ceiling = self.cached_ceiling_lin;

        // Write incoming sample to lookahead ring
        self.lim_buf_l[self.lim_pos] = l;
        self.lim_buf_r[self.lim_pos] = r;

        let in_peak = l.abs().max(r.abs());
        if in_peak >= self.cached_window_peak {
            self.cached_window_peak = in_peak;
            self.cached_peak_age = 0;
        } else {
            self.cached_peak_age += 1;
            if self.cached_peak_age >= self.lookahead_samples {
                let mut window_peak = 0.0_f64;
                let mut best_age = 0usize;
                for offset in 0..self.lookahead_samples {
                    let idx = (self.lim_pos + LIMITER_BUF_LEN - offset) & (LIMITER_BUF_LEN - 1);
                    let p = self.lim_buf_l[idx].abs().max(self.lim_buf_r[idx].abs());
                    if p > window_peak {
                        window_peak = p;
                        best_age = offset;
                    }
                }
                self.cached_window_peak = window_peak;
                self.cached_peak_age = best_age;
            }
        }
        let window_peak = self.cached_window_peak;

        let target_gain = if window_peak > ceiling {
            ceiling / window_peak
        } else {
            1.0
        };

        // Instant attack when gain must drop; smooth 55ms release
        if target_gain < self.lim_gain {
            self.lim_gain = target_gain;
        } else {
            self.lim_gain = self.lim_rel_c * self.lim_gain + (1.0 - self.lim_rel_c) * target_gain;
        }

        let read_idx = (self.lim_pos + LIMITER_BUF_LEN - self.lookahead_samples) & (LIMITER_BUF_LEN - 1);
        let mut out_l = self.lim_buf_l[read_idx] * self.lim_gain;
        let mut out_r = self.lim_buf_r[read_idx] * self.lim_gain;

        // Brickwall safety soft-clip guard guaranteeing |out| <= ceiling even on sudden impulses
        if out_l.abs() > ceiling {
            out_l = ceiling * (out_l / ceiling).tanh();
            if out_l.abs() > ceiling {
                out_l = out_l.signum() * ceiling;
            }
        }
        if out_r.abs() > ceiling {
            out_r = ceiling * (out_r / ceiling).tanh();
            if out_r.abs() > ceiling {
                out_r = out_r.signum() * ceiling;
            }
        }

        self.lim_pos = (self.lim_pos + 1) & (LIMITER_BUF_LEN - 1);
        if (self.lim_pos & 31) == 0 {
            self.gr_limiter_db = (20.0 * self.lim_gain.max(1e-6).log10()) as f32;
        }

        (out_l, out_r)
    }
}
