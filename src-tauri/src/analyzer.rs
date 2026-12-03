use eqlazer_common::{DspParams, SharedMemoryLayout, EQ_BAND_COUNT, RING_FRAMES};
use eqlazer_dsp::dsp::biquad::BiquadCoeffs;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::Serialize;
use std::f32::consts::PI;
use std::sync::atomic::Ordering;

const FFT_SIZE: usize = 2048;
const SPECTRUM_BINS: usize = 112;
const VECTORSCOPE_POINTS: usize = 96;
const EQ_CURVE_POINTS: usize = 220;

#[derive(Clone, Debug, Serialize)]
pub struct TelemetrySnapshot {
    pub dsp_heartbeat: u32,
    pub sample_rate_hz: u32,
    pub in_peak_l_db: f32,
    pub in_peak_r_db: f32,
    pub out_peak_l_db: f32,
    pub out_peak_r_db: f32,
    pub lufs_short: f32,
    pub phase_corr: f32,
    pub gr_low_db: f32,
    pub gr_mid_db: f32,
    pub gr_high_db: f32,
    pub gr_limiter_db: f32,
    pub pre_spectrum_db: Vec<f32>,
    pub post_spectrum_db: Vec<f32>,
    pub vectorscope: Vec<[f32; 2]>, // [x = (L-R)*0.707, y = (L+R)*0.707]
}

#[derive(Clone, Debug, Serialize)]
pub struct EqCurveResponse {
    pub freqs: Vec<f32>,
    pub total_db: Vec<f32>,
    pub mid_db: Vec<f32>,
    pub side_db: Vec<f32>,
}

pub struct SpectrumAnalyzer {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    hann: Vec<f32>,
    smooth_pre: Vec<f32>,
    smooth_post: Vec<f32>,
    pre_buf: Vec<Complex<f32>>,
    post_buf: Vec<Complex<f32>>,
}

impl SpectrumAnalyzer {
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let hann = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * (i as f32) / ((FFT_SIZE - 1) as f32)).cos()))
            .collect();
        Self {
            fft,
            hann,
            smooth_pre: vec![-90.0; SPECTRUM_BINS],
            smooth_post: vec![-90.0; SPECTRUM_BINS],
            pre_buf: vec![Complex::new(0.0_f32, 0.0); FFT_SIZE],
            post_buf: vec![Complex::new(0.0_f32, 0.0); FFT_SIZE],
        }
    }

    fn lin_to_db(lin: f32) -> f32 {
        (20.0 * (lin.max(1e-5)).log10()).clamp(-90.0, 6.0)
    }

    pub fn compute_telemetry(&mut self, shm: &SharedMemoryLayout) -> TelemetrySnapshot {
        let in_l = f32::from_bits(shm.in_peak_l_bits.load(Ordering::Relaxed));
        let in_r = f32::from_bits(shm.in_peak_r_bits.load(Ordering::Relaxed));
        let out_l = f32::from_bits(shm.out_peak_l_bits.load(Ordering::Relaxed));
        let out_r = f32::from_bits(shm.out_peak_r_bits.load(Ordering::Relaxed));
        let sr = shm.sample_rate_hz.load(Ordering::Relaxed).max(8000);

        if in_l < 1e-5 && in_r < 1e-5 && out_l < 1e-5 && out_r < 1e-5 {
            for b in 0..SPECTRUM_BINS {
                self.smooth_pre[b] = (self.smooth_pre[b] * 0.72 + (-90.0) * 0.28).max(-90.0);
                self.smooth_post[b] = (self.smooth_post[b] * 0.72 + (-90.0) * 0.28).max(-90.0);
            }
            return TelemetrySnapshot {
                dsp_heartbeat: shm.dsp_heartbeat.load(Ordering::Relaxed),
                sample_rate_hz: sr,
                in_peak_l_db: -90.0,
                in_peak_r_db: -90.0,
                out_peak_l_db: -90.0,
                out_peak_r_db: -90.0,
                lufs_short: f32::from_bits(shm.lufs_short_bits.load(Ordering::Relaxed)),
                phase_corr: f32::from_bits(shm.phase_corr_bits.load(Ordering::Relaxed)),
                gr_low_db: f32::from_bits(shm.gr_low_db_bits.load(Ordering::Relaxed)),
                gr_mid_db: f32::from_bits(shm.gr_mid_db_bits.load(Ordering::Relaxed)),
                gr_high_db: f32::from_bits(shm.gr_high_db_bits.load(Ordering::Relaxed)),
                gr_limiter_db: f32::from_bits(shm.gr_limiter_db_bits.load(Ordering::Relaxed)),
                pre_spectrum_db: self.smooth_pre.clone(),
                post_spectrum_db: self.smooth_post.clone(),
                vectorscope: Vec::new(),
            };
        }

        let write_pos = shm.ring_write_pos.load(Ordering::Acquire) as usize;
        let sr_f = sr as f32;
        let mut vec_pts = Vec::with_capacity(VECTORSCOPE_POINTS);

        for i in 0..FFT_SIZE {
            let idx = (write_pos + RING_FRAMES - FFT_SIZE + i) & (RING_FRAMES - 1);
            let w = self.hann[i];
            let pl = shm.pre_l[idx];
            let pr = shm.pre_r[idx];
            let ql = shm.post_l[idx];
            let qr = shm.post_r[idx];
            self.pre_buf[i] = Complex::new(0.5 * (pl + pr) * w, 0.0);
            self.post_buf[i] = Complex::new(0.5 * (ql + qr) * w, 0.0);

            if i >= FFT_SIZE - VECTORSCOPE_POINTS * 4 && (i % 4 == 0) {
                let x = (ql - qr) * 0.7071;
                let y = (ql + qr) * 0.7071;
                vec_pts.push([x.clamp(-1.2, 1.2), y.clamp(-1.2, 1.2)]);
            }
        }

        self.fft.process(&mut self.pre_buf);
        self.fft.process(&mut self.post_buf);

        let norm = 2.0 / (FFT_SIZE as f32 * 0.5); // Hann coherent gain compensation
        let nyquist = sr_f * 0.5;
        let half = FFT_SIZE / 2;

        let mut pre_out = Vec::with_capacity(SPECTRUM_BINS);
        let mut post_out = Vec::with_capacity(SPECTRUM_BINS);

        for b in 0..SPECTRUM_BINS {
            let t0 = b as f32 / SPECTRUM_BINS as f32;
            let t1 = (b + 1) as f32 / SPECTRUM_BINS as f32;
            let f0 = 20.0 * (1000.0_f32).powf(t0);
            let f1 = 20.0 * (1000.0_f32).powf(t1);
            let k0 = ((f0 / nyquist) * half as f32).floor().clamp(1.0, (half - 1) as f32) as usize;
            let k1 = ((f1 / nyquist) * half as f32).ceil().clamp(k0 as f32, (half - 1) as f32) as usize;

            let mut max_pre = 0.0_f32;
            let mut max_post = 0.0_f32;
            for k in k0..=k1 {
                let mp = self.pre_buf[k].norm() * norm;
                let mq = self.post_buf[k].norm() * norm;
                if mp > max_pre {
                    max_pre = mp;
                }
                if mq > max_post {
                    max_post = mq;
                }
            }

            let db_pre = Self::lin_to_db(max_pre);
            let db_post = Self::lin_to_db(max_post);

            // Fast attack, smooth visual decay
            let s_pre = if db_pre > self.smooth_pre[b] {
                self.smooth_pre[b] * 0.25 + db_pre * 0.75
            } else {
                self.smooth_pre[b] * 0.78 + db_pre * 0.22
            };
            let s_post = if db_post > self.smooth_post[b] {
                self.smooth_post[b] * 0.25 + db_post * 0.75
            } else {
                self.smooth_post[b] * 0.78 + db_post * 0.22
            };
            self.smooth_pre[b] = s_pre;
            self.smooth_post[b] = s_post;
            pre_out.push(s_pre);
            post_out.push(s_post);
        }

        TelemetrySnapshot {
            dsp_heartbeat: shm.dsp_heartbeat.load(Ordering::Relaxed),
            sample_rate_hz: sr,
            in_peak_l_db: Self::lin_to_db(in_l),
            in_peak_r_db: Self::lin_to_db(in_r),
            out_peak_l_db: Self::lin_to_db(out_l),
            out_peak_r_db: Self::lin_to_db(out_r),
            lufs_short: f32::from_bits(shm.lufs_short_bits.load(Ordering::Relaxed)),
            phase_corr: f32::from_bits(shm.phase_corr_bits.load(Ordering::Relaxed)),
            gr_low_db: f32::from_bits(shm.gr_low_db_bits.load(Ordering::Relaxed)),
            gr_mid_db: f32::from_bits(shm.gr_mid_db_bits.load(Ordering::Relaxed)),
            gr_high_db: f32::from_bits(shm.gr_high_db_bits.load(Ordering::Relaxed)),
            gr_limiter_db: f32::from_bits(shm.gr_limiter_db_bits.load(Ordering::Relaxed)),
            pre_spectrum_db: pre_out,
            post_spectrum_db: post_out,
            vectorscope: vec_pts,
        }
    }
}

pub fn compute_eq_curve(params: &DspParams, sr: f64) -> EqCurveResponse {
    let mut freqs = Vec::with_capacity(EQ_CURVE_POINTS);
    let mut total_db = Vec::with_capacity(EQ_CURVE_POINTS);
    let mut mid_db = Vec::with_capacity(EQ_CURVE_POINTS);
    let mut side_db = Vec::with_capacity(EQ_CURVE_POINTS);

    let subsonic = if params.subsonic_enabled != 0 {
        Some(BiquadCoeffs::design(
            3,
            params.subsonic_cut_hz as f64,
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
            sr,
        ))
    } else {
        None
    };

    let band_coeffs: Vec<(u32, BiquadCoeffs)> = (0..EQ_BAND_COUNT)
        .filter_map(|i| {
            let b = params.bands[i];
            if params.eq_enabled == 0 || b.enabled == 0 {
                return None;
            }
            if b.filter_type < 3 && b.gain_db.abs() < 0.01 {
                return None;
            }
            Some((
                b.placement,
                BiquadCoeffs::design(
                    b.filter_type,
                    b.freq_hz as f64,
                    b.gain_db as f64,
                    b.q as f64,
                    sr,
                ),
            ))
        })
        .collect();

    for i in 0..EQ_CURVE_POINTS {
        let t = i as f64 / (EQ_CURVE_POINTS - 1) as f64;
        let f = 20.0 * (1000.0_f64).powf(t);
        freqs.push(f as f32);

        let mut base = 0.0_f64;
        if let Some(ref sc) = subsonic {
            // LR4 = 2 cascaded stages
            base += 2.0 * sc.magnitude_db_at(f, sr);
        }
        let mut m = base;
        let mut s = base;
        for &(placement, ref c) in &band_coeffs {
            let db = c.magnitude_db_at(f, sr);
            match placement {
                0 => {
                    m += db;
                    s += db;
                }
                1 => m += db,
                _ => s += db,
            }
        }
        total_db.push((0.5 * (m + s)).clamp(-24.0, 24.0) as f32);
        mid_db.push(m.clamp(-24.0, 24.0) as f32);
        side_db.push(s.clamp(-24.0, 24.0) as f32);
    }

    EqCurveResponse {
        freqs,
        total_db,
        mid_db,
        side_db,
    }
}
