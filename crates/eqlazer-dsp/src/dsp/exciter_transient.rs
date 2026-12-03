use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2};

pub struct ExciterTransientProcessor {
    // Transient shaper dual-envelope state
    fast_env: f64,
    slow_env: f64,
    fast_atk_c: f64,
    fast_rel_c: f64,
    slow_atk_c: f64,
    slow_rel_c: f64,

    // Dual-band harmonic exciter filters
    warm_bp_l: BiquadTdf2,
    warm_bp_r: BiquadTdf2,
    warm_dc_x_l: f64,
    warm_dc_y_l: f64,
    warm_dc_x_r: f64,
    warm_dc_y_r: f64,

    air_hp_l: BiquadTdf2,
    air_hp_r: BiquadTdf2,
    deharsh_bp_l: BiquadTdf2,
    deharsh_bp_r: BiquadTdf2,
    deharsh_dyn_l: BiquadTdf2,
    deharsh_dyn_r: BiquadTdf2,
    deharsh_env: f64,
    last_deharsh_db: f64,

    sr: f64,
}

impl ExciterTransientProcessor {
    pub fn new(sr: f64) -> Self {
        let mut s = Self {
            fast_env: 0.0,
            slow_env: 0.0,
            fast_atk_c: 0.0,
            fast_rel_c: 0.0,
            slow_atk_c: 0.0,
            slow_rel_c: 0.0,
            warm_bp_l: BiquadTdf2::default(),
            warm_bp_r: BiquadTdf2::default(),
            warm_dc_x_l: 0.0,
            warm_dc_y_l: 0.0,
            warm_dc_x_r: 0.0,
            warm_dc_y_r: 0.0,
            air_hp_l: BiquadTdf2::default(),
            air_hp_r: BiquadTdf2::default(),
            deharsh_bp_l: BiquadTdf2::default(),
            deharsh_bp_r: BiquadTdf2::default(),
            deharsh_dyn_l: BiquadTdf2::default(),
            deharsh_dyn_r: BiquadTdf2::default(),
            deharsh_env: 0.0,
            last_deharsh_db: 0.0,
            sr,
        };
        s.configure(sr);
        s
    }

    pub fn configure(&mut self, sr: f64) {
        self.sr = sr.max(8000.0);
        self.fast_atk_c = (-1.0 / (0.0008 * self.sr)).exp();
        self.fast_rel_c = (-1.0 / (0.016 * self.sr)).exp();
        self.slow_atk_c = (-1.0 / (0.022 * self.sr)).exp();
        self.slow_rel_c = (-1.0 / (0.110 * self.sr)).exp();

        let warm_c = BiquadCoeffs::design(7, 290.0, 0.0, 0.75, self.sr);
        self.warm_bp_l.set_coeffs(warm_c);
        self.warm_bp_r.set_coeffs(warm_c);

        let air_c = BiquadCoeffs::design(3, 5200.0, 0.0, 0.71, self.sr);
        self.air_hp_l.set_coeffs(air_c);
        self.air_hp_r.set_coeffs(air_c);

        let dh_bp = BiquadCoeffs::design(7, 6500.0, 0.0, 1.8, self.sr);
        self.deharsh_bp_l.set_coeffs(dh_bp);
        self.deharsh_bp_r.set_coeffs(dh_bp);
    }

    pub fn reset(&mut self) {
        self.fast_env = 0.0;
        self.slow_env = 0.0;
        self.warm_bp_l.reset();
        self.warm_bp_r.reset();
        self.warm_dc_x_l = 0.0;
        self.warm_dc_y_l = 0.0;
        self.warm_dc_x_r = 0.0;
        self.warm_dc_y_r = 0.0;
        self.air_hp_l.reset();
        self.air_hp_r.reset();
        self.deharsh_bp_l.reset();
        self.deharsh_bp_r.reset();
        self.deharsh_dyn_l.reset();
        self.deharsh_dyn_r.reset();
        self.deharsh_env = 0.0;
        self.last_deharsh_db = 0.0;
    }

    #[inline(always)]
    pub fn process_sample(
        &mut self,
        mut l: f64,
        mut r: f64,
        transient_enabled: bool,
        attack_pct: f64,
        sustain_pct: f64,
        exciter_enabled: bool,
        warmth_pct: f64,
        air_pct: f64,
        deharsh_pct: f64,
    ) -> (f64, f64) {
        // 1. Differential Transient Shaper
        if transient_enabled && (attack_pct.abs() > 0.2 || sustain_pct.abs() > 0.2) {
            let level = l.abs().max(r.abs());
            let fc = if level > self.fast_env {
                self.fast_atk_c
            } else {
                self.fast_rel_c
            };
            let sc = if level > self.slow_env {
                self.slow_atk_c
            } else {
                self.slow_rel_c
            };
            self.fast_env = fc * self.fast_env + (1.0 - fc) * level;
            self.slow_env = sc * self.slow_env + (1.0 - sc) * level;

            let denom = self.slow_env + 0.0025;
            let diff = (self.fast_env - self.slow_env) / denom;
            let atk_delta = diff.max(0.0).min(2.5) * (attack_pct / 100.0) * 6.5;
            let sus_delta = (-diff).max(0.0).min(2.0) * (sustain_pct / 100.0) * 5.0;
            let gain_db = (atk_delta + sus_delta).clamp(-10.0, 10.0);
            let gain_lin = 10.0_f64.powf(gain_db / 20.0);
            l *= gain_lin;
            r *= gain_lin;
        }

        // 2. Dual-Band Harmonic Exciter (Tube Warmth + Crystalline Air + De-Harsh)
        if exciter_enabled {
            if warmth_pct > 0.2 {
                let w_amt = (warmth_pct / 100.0).clamp(0.0, 1.0);
                let wl = self.warm_bp_l.process(l);
                let wr = self.warm_bp_r.process(r);

                // Asymmetric tube transfer function generating rich even 2nd harmonics
                let sat_l = (wl + 0.42 * wl * wl) / (1.0 + 0.55 * wl.abs()) - wl;
                let sat_r = (wr + 0.42 * wr * wr) / (1.0 + 0.55 * wr.abs()) - wr;

                let dc_l = sat_l - self.warm_dc_x_l + 0.996 * self.warm_dc_y_l;
                self.warm_dc_x_l = sat_l;
                self.warm_dc_y_l = if dc_l.abs() < 1e-24 { 0.0 } else { dc_l };

                let dc_r = sat_r - self.warm_dc_x_r + 0.996 * self.warm_dc_y_r;
                self.warm_dc_x_r = sat_r;
                self.warm_dc_y_r = if dc_r.abs() < 1e-24 { 0.0 } else { dc_r };

                let mix = w_amt * 0.55;
                l += dc_l * mix;
                r += dc_r * mix;
            }

            if air_pct > 0.2 {
                let a_amt = (air_pct / 100.0).clamp(0.0, 1.0);
                let hl = self.air_hp_l.process(l);
                let hr = self.air_hp_r.process(r);
                // Clean harmonic shimmer above 5.2 kHz
                let drive = 1.0 + a_amt * 2.8;
                let air_l = (hl * drive).tanh() - hl * 0.72;
                let air_r = (hr * drive).tanh() - hr * 0.72;
                let mix = a_amt * 0.34;
                l += air_l * mix;
                r += air_r * mix;
            }

            if deharsh_pct > 1.0 {
                let dh_amt = (deharsh_pct / 100.0).clamp(0.0, 1.0);
                let s_l = self.deharsh_bp_l.process(l);
                let s_r = self.deharsh_bp_r.process(r);
                let s_lvl = s_l.abs().max(s_r.abs());
                let c = if s_lvl > self.deharsh_env {
                    self.fast_atk_c
                } else {
                    self.fast_rel_c
                };
                self.deharsh_env = c * self.deharsh_env + (1.0 - c) * s_lvl;
                let over = (self.deharsh_env - 0.065).max(0.0);
                let cut_db = -(over * 22.0 * dh_amt).min(6.0);
                if cut_db < -0.05 {
                    if (cut_db - self.last_deharsh_db).abs() > 0.15 {
                        self.last_deharsh_db = cut_db;
                        let dyn_c = BiquadCoeffs::design(0, 6500.0, cut_db, 2.0, self.sr);
                        self.deharsh_dyn_l.set_coeffs(dyn_c);
                        self.deharsh_dyn_r.set_coeffs(dyn_c);
                    }
                    l = self.deharsh_dyn_l.process(l);
                    r = self.deharsh_dyn_r.process(r);
                } else {
                    self.last_deharsh_db = 0.0;
                }
            }
        }

        (l, r)
    }
}
