use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2, LinkwitzRiley4Stereo};

const DELAY_BUF_LEN: usize = 2048; // > 40 ms at 48 kHz
const FDN_BASE_LENGTHS: [usize; 4] = [677, 941, 1283, 1733];
const MAX_FDN_LEN: usize = 8192;

pub struct SpatialProcessor {
    // Speaker time-alignment fractional delay lines
    delay_buf_l: [f64; DELAY_BUF_LEN],
    delay_buf_r: [f64; DELAY_BUF_LEN],
    delay_pos: usize,

    // Frequency-split Mid/Side Stereo Widener
    width_xover: LinkwitzRiley4Stereo,
    haas_ap1: BiquadTdf2,
    haas_ap2: BiquadTdf2,

    // 4-channel Hadamard FDN Studio Room Reverb (heap-allocated once in new() to keep stack tiny)
    fdn_buf: Box<[[f64; MAX_FDN_LEN]; 4]>,
    fdn_pos: [usize; 4],
    fdn_len: [usize; 4],
    fdn_damp_state: [f64; 4],
    reverb_hp_l: BiquadTdf2,
    reverb_hp_r: BiquadTdf2,

    sr: f64,
    last_xover_hz: f64,
    last_size: f64,
}

impl SpatialProcessor {
    pub fn new(sr: f64) -> Self {
        let mut s = Self {
            delay_buf_l: [0.0; DELAY_BUF_LEN],
            delay_buf_r: [0.0; DELAY_BUF_LEN],
            delay_pos: 0,
            width_xover: LinkwitzRiley4Stereo::default(),
            haas_ap1: BiquadTdf2::default(),
            haas_ap2: BiquadTdf2::default(),
            fdn_buf: vec![[0.0; MAX_FDN_LEN]; 4].into_boxed_slice().try_into().unwrap(),
            fdn_pos: [0; 4],
            fdn_len: FDN_BASE_LENGTHS,
            fdn_damp_state: [0.0; 4],
            reverb_hp_l: BiquadTdf2::default(),
            reverb_hp_r: BiquadTdf2::default(),
            sr,
            last_xover_hz: -1.0,
            last_size: -1.0,
        };
        s.configure(145.0, 0.42, sr);
        s
    }

    pub fn configure(&mut self, xover_hz: f64, room_size: f64, sr: f64) {
        self.sr = sr.max(8000.0);
        if (xover_hz - self.last_xover_hz).abs() > 0.5 {
            self.last_xover_hz = xover_hz;
            self.width_xover.configure(xover_hz, self.sr);
            self.haas_ap1
                .set_coeffs(BiquadCoeffs::design(8, 420.0, 0.0, 0.85, self.sr));
            self.haas_ap2
                .set_coeffs(BiquadCoeffs::design(8, 1650.0, 0.0, 0.90, self.sr));
            let rhp = BiquadCoeffs::design(3, 185.0, 0.0, 0.71, self.sr);
            self.reverb_hp_l.set_coeffs(rhp);
            self.reverb_hp_r.set_coeffs(rhp);
        }
        if (room_size - self.last_size).abs() > 0.02 {
            self.last_size = room_size;
            let scale = (self.sr / 48000.0) * (0.45 + room_size.clamp(0.2, 1.0) * 1.15);
            for i in 0..4 {
                self.fdn_len[i] = ((FDN_BASE_LENGTHS[i] as f64) * scale)
                    .round()
                    .clamp(64.0, (MAX_FDN_LEN - 2) as f64) as usize;
                self.fdn_pos[i] %= self.fdn_len[i];
            }
        }
    }

    pub fn reset(&mut self) {
        self.delay_buf_l.fill(0.0);
        self.delay_buf_r.fill(0.0);
        self.delay_pos = 0;
        self.width_xover.reset();
        self.haas_ap1.reset();
        self.haas_ap2.reset();
        for ch in &mut self.fdn_buf {
            ch.fill(0.0);
        }
        self.fdn_pos = [0; 4];
        self.fdn_damp_state = [0.0; 4];
        self.reverb_hp_l.reset();
        self.reverb_hp_r.reset();
    }

    #[inline(always)]
    fn read_fractional(buf: &[f64; DELAY_BUF_LEN], write_pos: usize, delay_samples: f64) -> f64 {
        let d = delay_samples.clamp(0.0, (DELAY_BUF_LEN - 4) as f64);
        let int_d = d.floor() as usize;
        let frac = d - (int_d as f64);
        let idx0 = (write_pos + DELAY_BUF_LEN - int_d) & (DELAY_BUF_LEN - 1);
        let idx1 = (write_pos + DELAY_BUF_LEN - int_d - 1) & (DELAY_BUF_LEN - 1);
        buf[idx0] * (1.0 - frac) + buf[idx1] * frac
    }

    #[inline(always)]
    pub fn process_sample(
        &mut self,
        mut l: f64,
        mut r: f64,
        delay_left_ms: f64,
        delay_right_ms: f64,
        spatial_enabled: bool,
        stereo_width_pct: f64,
        haas_depth_pct: f64,
        reverb_enabled: bool,
        reverb_preset: u32,
        reverb_mix_pct: f64,
        reverb_damp: f64,
    ) -> (f64, f64) {
        // 1. Sub-millisecond Speaker Time-Alignment (for desk seating offset)
        self.delay_buf_l[self.delay_pos] = l;
        self.delay_buf_r[self.delay_pos] = r;
        if delay_left_ms > 0.001 {
            l = Self::read_fractional(
                &self.delay_buf_l,
                self.delay_pos,
                delay_left_ms * 0.001 * self.sr,
            );
        }
        if delay_right_ms > 0.001 {
            r = Self::read_fractional(
                &self.delay_buf_r,
                self.delay_pos,
                delay_right_ms * 0.001 * self.sr,
            );
        }
        self.delay_pos = (self.delay_pos + 1) & (DELAY_BUF_LEN - 1);

        if !spatial_enabled {
            return (l, r);
        }

        // 2. Frequency-Split Mid/Side Stereo Widener + Haas/Allpass Stage Depth
        let width_scale = (stereo_width_pct / 100.0).clamp(0.0, 2.5);
        let haas_amt = (haas_depth_pct / 100.0).clamp(0.0, 1.0);
        if (width_scale - 1.0).abs() > 0.01 || haas_amt > 0.01 {
            let ((low_l, low_r), (high_l, high_r)) = self.width_xover.split(l, r);
            let mid = 0.5 * (high_l + high_r);
            let mut side = 0.5 * (high_l - high_r) * width_scale;
            if haas_amt > 0.01 {
                // Decorrelate subtle allpass phase on side/mid blend for speaker detachment
                let ap = self.haas_ap2.process(self.haas_ap1.process(mid));
                side += ap * (haas_amt * 0.14);
            }
            // Slight energy compensation so widening doesn't thin out center vocals
            let mid_comp = 1.0 + ((width_scale - 1.0).max(0.0) * 0.08);
            l = low_l + (mid * mid_comp + side);
            r = low_r + (mid * mid_comp - side);
        }

        // 3. 4-Channel Unitary Hadamard FDN Studio Room Ambience
        if reverb_enabled && reverb_mix_pct > 0.1 {
            let dry_l = l;
            let dry_r = r;
            let wet_in_l = self.reverb_hp_l.process(dry_l);
            let wet_in_r = self.reverb_hp_r.process(dry_r);

            let (rt60_feedback, damp_bias, width_bias) = match reverb_preset {
                0 => (0.42, 0.15, 0.90), // Nearfield Studio
                1 => (0.56, 0.30, 0.80), // Vinyl Lounge (warmer highs)
                2 => (0.68, 0.10, 1.15), // IMAX Cinema 3D
                _ => (0.78, 0.05, 1.10), // Concert Hall
            };
            let damp = (reverb_damp + damp_bias).clamp(0.08, 0.92);

            let mut d = [0.0_f64; 4];
            for i in 0..4 {
                let pos = self.fdn_pos[i];
                let raw = self.fdn_buf[i][pos];
                // 1-pole air absorption LPF inside loop
                let lp = raw * (1.0 - damp) + self.fdn_damp_state[i] * damp;
                self.fdn_damp_state[i] = if lp.abs() < 1e-24 { 0.0 } else { lp };
                d[i] = lp * rt60_feedback;
            }

            // Unitary 4x4 Hadamard matrix (0.5 * H4)
            let h0 = 0.5 * (d[0] + d[1] + d[2] + d[3]);
            let h1 = 0.5 * (d[0] - d[1] + d[2] - d[3]);
            let h2 = 0.5 * (d[0] + d[1] - d[2] - d[3]);
            let h3 = 0.5 * (d[0] - d[1] - d[2] + d[3]);

            let next_vals = [
                h0 + wet_in_l * 0.55,
                h1 + wet_in_r * 0.55,
                h2 + (wet_in_l - wet_in_r) * 0.40,
                h3 + (wet_in_l + wet_in_r) * 0.35,
            ];

            for i in 0..4 {
                let pos = self.fdn_pos[i];
                self.fdn_buf[i][pos] = next_vals[i];
                self.fdn_pos[i] = (pos + 1) % self.fdn_len[i];
            }

            let rev_l = (d[0] + d[2] * width_bias - d[3] * 0.35) * 0.45;
            let rev_r = (d[1] - d[2] * width_bias + d[3] * 0.35) * 0.45;
            let mix = (reverb_mix_pct / 100.0).clamp(0.0, 0.45);
            l += rev_l * mix;
            r += rev_r * mix;
        }

        (l, r)
    }
}
