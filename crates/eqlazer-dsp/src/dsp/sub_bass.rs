use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2, LinkwitzRiley4Stereo};

pub struct SubBassProcessor {
    subsonic_l1: BiquadTdf2,
    subsonic_l2: BiquadTdf2,
    subsonic_r1: BiquadTdf2,
    subsonic_r2: BiquadTdf2,

    bass_mono_xover: LinkwitzRiley4Stereo,

    // Psychoacoustic harmonic synthesizer (MaxxBass-style missing fundamental)
    fund_bp: BiquadTdf2,
    harm_lp: BiquadTdf2,
    harm_hp: BiquadTdf2,
    dc_prev_x: f64,
    dc_prev_y: f64,
    env: f64,

    // Sub-octave divider state
    sub_oct_sign: bool,
    sub_oct_phase: f64,
    sub_oct_lp: BiquadTdf2,

    sr: f64,
    env_atk_c: f64,
    env_rel_c: f64,
    last_subsonic_hz: f64,
    last_mono_hz: f64,
    last_sub_freq: f64,
}

impl SubBassProcessor {
    pub fn new(sr: f64) -> Self {
        let mut s = Self {
            subsonic_l1: BiquadTdf2::default(),
            subsonic_l2: BiquadTdf2::default(),
            subsonic_r1: BiquadTdf2::default(),
            subsonic_r2: BiquadTdf2::default(),
            bass_mono_xover: LinkwitzRiley4Stereo::default(),
            fund_bp: BiquadTdf2::default(),
            harm_lp: BiquadTdf2::default(),
            harm_hp: BiquadTdf2::default(),
            dc_prev_x: 0.0,
            dc_prev_y: 0.0,
            env: 0.0,
            sub_oct_sign: false,
            sub_oct_phase: 1.0,
            sub_oct_lp: BiquadTdf2::default(),
            sr,
            env_atk_c: (-1.0 / (0.004 * sr.max(8000.0))).exp(),
            env_rel_c: (-1.0 / (0.065 * sr.max(8000.0))).exp(),
            last_subsonic_hz: -1.0,
            last_mono_hz: -1.0,
            last_sub_freq: -1.0,
        };
        s.configure(34.0, 135.0, 64.0, sr);
        s
    }

    pub fn configure(&mut self, subsonic_hz: f64, mono_hz: f64, sub_freq_hz: f64, sr: f64) {
        self.sr = sr.max(8000.0);
        self.env_atk_c = (-1.0 / (0.004 * self.sr)).exp();
        self.env_rel_c = (-1.0 / (0.065 * self.sr)).exp();
        if (subsonic_hz - self.last_subsonic_hz).abs() > 0.25 {
            self.last_subsonic_hz = subsonic_hz;
            let q = std::f64::consts::FRAC_1_SQRT_2;
            let hp = BiquadCoeffs::design(3, subsonic_hz, 0.0, q, self.sr);
            self.subsonic_l1.set_coeffs(hp);
            self.subsonic_l2.set_coeffs(hp);
            self.subsonic_r1.set_coeffs(hp);
            self.subsonic_r2.set_coeffs(hp);
        }
        if (mono_hz - self.last_mono_hz).abs() > 0.5 {
            self.last_mono_hz = mono_hz;
            self.bass_mono_xover.configure(mono_hz, self.sr);
        }
        if (sub_freq_hz - self.last_sub_freq).abs() > 0.5 {
            self.last_sub_freq = sub_freq_hz;
            self.fund_bp
                .set_coeffs(BiquadCoeffs::design(7, sub_freq_hz, 0.0, 1.35, self.sr));
            self.harm_hp.set_coeffs(BiquadCoeffs::design(
                3,
                (sub_freq_hz * 1.15).max(55.0),
                0.0,
                0.71,
                self.sr,
            ));
            self.harm_lp.set_coeffs(BiquadCoeffs::design(
                4,
                (sub_freq_hz * 3.1).min(260.0),
                0.0,
                0.71,
                self.sr,
            ));
            self.sub_oct_lp
                .set_coeffs(BiquadCoeffs::design(4, 72.0, 0.0, 0.71, self.sr));
        }
    }

    pub fn reset(&mut self) {
        self.subsonic_l1.reset();
        self.subsonic_l2.reset();
        self.subsonic_r1.reset();
        self.subsonic_r2.reset();
        self.bass_mono_xover.reset();
        self.fund_bp.reset();
        self.harm_lp.reset();
        self.harm_hp.reset();
        self.sub_oct_lp.reset();
        self.dc_prev_x = 0.0;
        self.dc_prev_y = 0.0;
        self.env = 0.0;
    }

    #[inline(always)]
    pub fn process_sample(
        &mut self,
        mut l: f64,
        mut r: f64,
        subsonic_enabled: bool,
        bass_mono_enabled: bool,
        sub_enabled: bool,
        sub_mode: u32,
        sub_drive_pct: f64,
    ) -> (f64, f64) {
        // 1. Subsonic cone protection filter (protects 2.0 monitor woofers from sub-34 Hz excursion)
        if subsonic_enabled {
            l = self.subsonic_l2.process(self.subsonic_l1.process(l));
            r = self.subsonic_r2.process(self.subsonic_r1.process(r));
        }

        // 2. Bass Mono-Maker (centers sub-bass for tight punch without phase cancellation)
        if bass_mono_enabled {
            let ((low_l, low_r), (high_l, high_r)) = self.bass_mono_xover.split(l, r);
            let mono_low = 0.5 * (low_l + low_r);
            l = mono_low + high_l;
            r = mono_low + high_r;
        }

        // 3. Psychoacoustic Sub-Bass Synthesizer
        if sub_enabled && sub_drive_pct > 0.1 {
            let drive_norm = (sub_drive_pct / 100.0).clamp(0.0, 1.0);
            let mono_in = 0.5 * (l + r);
            let fund = self.fund_bp.process(mono_in);

            // Smooth program envelope follower (~4 ms attack, ~65 ms release)
            let abs_f = fund.abs();
            let coeff = if abs_f > self.env {
                self.env_atk_c
            } else {
                self.env_rel_c
            };
            self.env = coeff * self.env + (1.0 - coeff) * abs_f;

            // Noise gate below -66 dBFS so silent passages stay spotless
            let gate = ((self.env - 0.0005) * 400.0).clamp(0.0, 1.0);

            if sub_mode == 0 {
                // MaxxBass-style missing-fundamental harmonic generator:
                // Full-wave rectification creates strong 2nd harmonic + tanh creates odd 3rd harmonic.
                let rect2 = fund * fund * 3.5;
                let dc_free2 = rect2 - self.dc_prev_x + 0.996 * self.dc_prev_y;
                self.dc_prev_x = rect2;
                self.dc_prev_y = if dc_free2.abs() < 1e-24 { 0.0 } else { dc_free2 };

                let norm_fund = if self.env > 1e-5 {
                    (fund / (self.env * 1.8 + 1e-4)).clamp(-2.5, 2.5)
                } else {
                    0.0
                };
                let odd3 = (norm_fund * 2.4).tanh() - norm_fund * 0.72;

                let raw_harm = dc_free2 * 0.85 + odd3 * self.env * 0.75;
                let shaped = self.harm_lp.process(self.harm_hp.process(raw_harm));
                let mix = drive_norm * 0.42 * gate;
                l += shaped * mix;
                r += shaped * mix;
            } else {
                // Deep Sub-Octave mode (for subwoofer or extended bass)
                let sign_now = fund >= 0.0;
                if sign_now && !self.sub_oct_sign {
                    self.sub_oct_phase = -self.sub_oct_phase;
                }
                self.sub_oct_sign = sign_now;
                let sub_sq = self.sub_oct_phase * self.env * 1.15;
                let sub_clean = self.sub_oct_lp.process(sub_sq);
                let mix = drive_norm * 0.50 * gate;
                l += sub_clean * mix;
                r += sub_clean * mix;
            }
        }

        (l, r)
    }
}
