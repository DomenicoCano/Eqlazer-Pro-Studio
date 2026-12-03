pub mod biquad;
pub mod dynamics;
pub mod exciter_transient;
pub mod spatial;
pub mod sub_bass;

use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2};
use crate::dsp::dynamics::DynamicsProcessor;
use crate::dsp::exciter_transient::ExciterTransientProcessor;
use crate::dsp::spatial::SpatialProcessor;
use crate::dsp::sub_bass::SubBassProcessor;
use eqlazer_common::{DspParams, SharedMemoryLayout, EQ_BAND_COUNT, RING_FRAMES};
use std::sync::atomic::Ordering;

pub struct MasteringEngine {
    sr: f64,
    eq_l: [BiquadTdf2; EQ_BAND_COUNT],
    eq_r: [BiquadTdf2; EQ_BAND_COUNT],
    solo_l: BiquadTdf2,
    solo_r: BiquadTdf2,

    sub_bass: SubBassProcessor,
    exciter_transient: ExciterTransientProcessor,
    spatial: SpatialProcessor,
    dynamics: DynamicsProcessor,

    last_params: DspParams,
    last_param_gen: u32,
    smooth_bypass: f64,
    smooth_preamp: f64,
    smooth_c: f64,
    rms_c: f64,
    meter_c: f64,

    // Loudness matching RMS trackers (input vs output)
    rms_in_sq: f64,
    rms_out_sq: f64,

    // Metering accumulators
    in_peak_l: f32,
    in_peak_r: f32,
    out_peak_l: f32,
    out_peak_r: f32,
    corr_num: f64,
    corr_den_l: f64,
    corr_den_r: f64,
    lufs_acc_sq: f64,
}

impl MasteringEngine {
    pub fn new(sr: f64) -> Self {
        let sr = sr.max(8000.0);
        let default_params = DspParams::default();
        let mut engine = Self {
            sr,
            eq_l: [BiquadTdf2::default(); EQ_BAND_COUNT],
            eq_r: [BiquadTdf2::default(); EQ_BAND_COUNT],
            solo_l: BiquadTdf2::default(),
            solo_r: BiquadTdf2::default(),
            sub_bass: SubBassProcessor::new(sr),
            exciter_transient: ExciterTransientProcessor::new(sr),
            spatial: SpatialProcessor::new(sr),
            dynamics: DynamicsProcessor::new(sr),
            last_params: default_params,
            last_param_gen: 0,
            smooth_bypass: if default_params.master_enabled != 0 {
                1.0
            } else {
                0.0
            },
            smooth_preamp: 10.0_f64.powf(default_params.preamp_db as f64 / 20.0),
            smooth_c: (-1.0 / (0.008 * sr)).exp(),
            rms_c: (-1.0 / (0.350 * sr)).exp(),
            meter_c: (-1.0 / (0.200 * sr)).exp(),
            rms_in_sq: 1e-6,
            rms_out_sq: 1e-6,
            in_peak_l: 0.0,
            in_peak_r: 0.0,
            out_peak_l: 0.0,
            out_peak_r: 0.0,
            corr_num: 0.0,
            corr_den_l: 1e-9,
            corr_den_r: 1e-9,
            lufs_acc_sq: 1e-8,
        };
        engine.apply_params(default_params);
        engine
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        let sr = sr.max(8000.0);
        if (sr - self.sr).abs() > 1.0 {
            self.sr = sr;
            self.smooth_c = (-1.0 / (0.008 * sr)).exp();
            self.rms_c = (-1.0 / (0.350 * sr)).exp();
            self.meter_c = (-1.0 / (0.200 * sr)).exp();
            self.sub_bass.reset();
            self.exciter_transient.configure(sr);
            self.spatial.configure(
                self.last_params.width_low_crossover_hz as f64,
                self.last_params.reverb_size as f64,
                sr,
            );
            self.dynamics.configure(sr);
            self.apply_params(self.last_params);
        }
    }

    pub fn apply_params(&mut self, p: DspParams) {
        let p = p.sanitized();
        for i in 0..EQ_BAND_COUNT {
            let b = p.bands[i];
            let coeffs = if b.enabled != 0 {
                BiquadCoeffs::design(
                    b.filter_type,
                    b.freq_hz as f64,
                    b.gain_db as f64,
                    b.q as f64,
                    self.sr,
                )
            } else {
                BiquadCoeffs::bypass()
            };
            self.eq_l[i].set_coeffs(coeffs);
            self.eq_r[i].set_coeffs(coeffs);
        }

        if p.solo_band_index >= 0 && (p.solo_band_index as usize) < EQ_BAND_COUNT {
            let b = p.bands[p.solo_band_index as usize];
            let solo_c = BiquadCoeffs::design(7, b.freq_hz as f64, 0.0, b.q.max(0.8) as f64, self.sr);
            self.solo_l.set_coeffs(solo_c);
            self.solo_r.set_coeffs(solo_c);
        }

        self.sub_bass.configure(
            p.subsonic_cut_hz as f64,
            p.bass_mono_freq_hz as f64,
            p.sub_freq_hz as f64,
            self.sr,
        );
        self.spatial.configure(
            p.width_low_crossover_hz as f64,
            p.reverb_size as f64,
            self.sr,
        );
        self.last_params = p;
    }

    #[inline(always)]
    fn sanitize_sample(x: f64) -> f64 {
        if x.is_finite() {
            x.clamp(-16.0, 16.0)
        } else {
            0.0
        }
    }

    pub fn process_block(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        shm: Option<&SharedMemoryLayout>,
    ) {
        let frames = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        if frames == 0 {
            return;
        }

        if let Some(layout) = shm {
            let gen = layout.param_gen.load(Ordering::Acquire);
            if gen != self.last_param_gen {
                let p = layout.read_params();
                self.apply_params(p);
                self.last_param_gen = gen;
            }
        }

        let p = self.last_params;
        let target_bypass = if p.master_enabled != 0 { 1.0 } else { 0.0 };
        let target_preamp = 10.0_f64.powf(p.preamp_db as f64 / 20.0);

        let smooth_c = self.smooth_c;
        let rms_c = self.rms_c;
        let meter_c = self.meter_c;

        let bal_l = if p.balance > 0.0 {
            1.0 - p.balance as f64
        } else {
            1.0
        };
        let bal_r = if p.balance < 0.0 {
            1.0 + p.balance as f64
        } else {
            1.0
        };

        let mut ring_pos = shm
            .map(|s| s.ring_write_pos.load(Ordering::Relaxed) as usize)
            .unwrap_or(0);

        self.in_peak_l *= 0.85;
        self.in_peak_r *= 0.85;
        self.out_peak_l *= 0.85;
        self.out_peak_r *= 0.85;

        // Fast bypass path: skip Stages 1-7 completely once crossfade hits 0
        if p.master_enabled == 0 && self.smooth_bypass < 1e-5 {
            self.smooth_bypass = 0.0;
            for idx in 0..frames {
                let raw_l = Self::sanitize_sample(in_l[idx] as f64);
                let raw_r = Self::sanitize_sample(in_r[idx] as f64);
                let abs_l = raw_l.abs() as f32;
                let abs_r = raw_r.abs() as f32;
                self.in_peak_l = self.in_peak_l.max(abs_l);
                self.in_peak_r = self.in_peak_r.max(abs_r);
                self.out_peak_l = self.out_peak_l.max(abs_l);
                self.out_peak_r = self.out_peak_r.max(abs_r);

                let in_sq = 0.5 * (raw_l * raw_l + raw_r * raw_r);
                self.rms_in_sq = rms_c * self.rms_in_sq + (1.0 - rms_c) * in_sq;
                self.rms_out_sq = rms_c * self.rms_out_sq + (1.0 - rms_c) * in_sq;
                self.corr_num = meter_c * self.corr_num + (1.0 - meter_c) * (raw_l * raw_r);
                self.corr_den_l = meter_c * self.corr_den_l + (1.0 - meter_c) * (raw_l * raw_l);
                self.corr_den_r = meter_c * self.corr_den_r + (1.0 - meter_c) * (raw_r * raw_r);
                self.lufs_acc_sq = meter_c * self.lufs_acc_sq + (1.0 - meter_c) * in_sq;

                out_l[idx] = raw_l as f32;
                out_r[idx] = raw_r as f32;

                if let Some(layout) = shm {
                    let slot = ring_pos & (RING_FRAMES - 1);
                    unsafe {
                        *(layout.pre_l.as_ptr() as *mut f32).add(slot) = raw_l as f32;
                        *(layout.pre_r.as_ptr() as *mut f32).add(slot) = raw_r as f32;
                        *(layout.post_l.as_ptr() as *mut f32).add(slot) = raw_l as f32;
                        *(layout.post_r.as_ptr() as *mut f32).add(slot) = raw_r as f32;
                    }
                    ring_pos = ring_pos.wrapping_add(1);
                }
            }
        } else {
        for idx in 0..frames {
            self.smooth_bypass = smooth_c * self.smooth_bypass + (1.0 - smooth_c) * target_bypass;
            self.smooth_preamp = smooth_c * self.smooth_preamp + (1.0 - smooth_c) * target_preamp;

            let raw_l = Self::sanitize_sample(in_l[idx] as f64);
            let raw_r = Self::sanitize_sample(in_r[idx] as f64);

            self.in_peak_l = self.in_peak_l.max(raw_l.abs() as f32);
            self.in_peak_r = self.in_peak_r.max(raw_r.abs() as f32);

            let mut l = raw_l * self.smooth_preamp * bal_l;
            let mut r = raw_r * self.smooth_preamp * bal_r;

            if p.phase_invert_l != 0 {
                l = -l;
            }
            if p.phase_invert_r != 0 {
                r = -r;
            }

            // Stage 1: Subsonic Guard + Bass Mono-Maker + Psychoacoustic Sub-Bass
            (l, r) = self.sub_bass.process_sample(
                l,
                r,
                p.subsonic_enabled != 0,
                p.bass_mono_enabled != 0,
                p.sub_enabled != 0,
                p.sub_mode,
                p.sub_drive as f64,
            );

            // Stage 2: 12-Band Pro Parametric EQ (Stereo / Mid / Side) + Optional Band Solo
            if p.eq_enabled != 0 {
                if p.solo_band_index >= 0 {
                    l = self.solo_l.process(l);
                    r = self.solo_r.process(r);
                } else {
                    for band_idx in 0..EQ_BAND_COUNT {
                        let b = p.bands[band_idx];
                        if b.enabled == 0 {
                            continue;
                        }
                        if b.filter_type < 3 && b.gain_db.abs() < 0.01 {
                            continue;
                        }
                        match b.placement {
                            0 => {
                                l = self.eq_l[band_idx].process(l);
                                r = self.eq_r[band_idx].process(r);
                            }
                            1 => {
                                // Mid only
                                let m = 0.5 * (l + r);
                                let s = 0.5 * (l - r);
                                let m_eq = self.eq_l[band_idx].process(m);
                                l = m_eq + s;
                                r = m_eq - s;
                            }
                            _ => {
                                // Side only
                                let m = 0.5 * (l + r);
                                let s = 0.5 * (l - r);
                                let s_eq = self.eq_r[band_idx].process(s);
                                l = m + s_eq;
                                r = m - s_eq;
                            }
                        }
                    }
                }
            }

            // Stage 3 & 4: Transient Shaper + Dual-Band Harmonic Exciter
            (l, r) = self.exciter_transient.process_sample(
                l,
                r,
                p.transient_enabled != 0,
                p.transient_attack as f64,
                p.transient_sustain as f64,
                p.exciter_enabled != 0,
                p.exciter_warmth as f64,
                p.exciter_air as f64,
                p.exciter_deharsh as f64,
            );

            // Stage 5: Time-Alignment + 3D Mid/Side Widener + FDN Room Ambience
            (l, r) = self.spatial.process_sample(
                l,
                r,
                p.delay_left_ms as f64,
                p.delay_right_ms as f64,
                p.spatial_enabled != 0,
                p.stereo_width as f64,
                p.haas_depth as f64,
                p.reverb_enabled != 0,
                p.reverb_preset,
                p.reverb_mix as f64,
                p.reverb_damp as f64,
            );

            // Stage 6: ISO 226 Loudness Contour + 3-Band Smart Glue Compressor
            (l, r) = self.dynamics.process_loudness_and_comp(
                l,
                r,
                p.loudness_enabled != 0,
                p.loudness_amount as f64,
                p.comp_enabled != 0,
                p.comp_glue_amount as f64,
                p.comp_upward_amount as f64,
                [
                    p.comp_low_gain_db as f64,
                    p.comp_mid_gain_db as f64,
                    p.comp_high_gain_db as f64,
                ],
            );

            // Monitor listen modes (0=Stereo, 1=MonoSum, 2=SideOnly)
            match p.monitor_mode {
                1 => {
                    let m = 0.5 * (l + r);
                    l = m;
                    r = m;
                }
                2 => {
                    let s = 0.5 * (l - r);
                    l = s;
                    r = -s;
                }
                _ => {}
            }

            // Stage 7: Lookahead True-Peak Brickwall Limiter
            (l, r) = self.dynamics.process_limiter(
                l,
                r,
                p.limiter_enabled != 0,
                p.limiter_ceiling_db as f64,
            );

            // Track RMS for Level-Matched A/B Bypass
            let in_sq = 0.5 * (raw_l * raw_l + raw_r * raw_r);
            let proc_sq = 0.5 * (l * l + r * r);
            self.rms_in_sq = rms_c * self.rms_in_sq + (1.0 - rms_c) * in_sq;
            self.rms_out_sq = rms_c * self.rms_out_sq + (1.0 - rms_c) * proc_sq;

            let match_gain = if p.loudness_match_bypass != 0 && self.rms_in_sq > 1e-8 {
                (self.rms_out_sq / self.rms_in_sq).sqrt().clamp(0.35, 2.2)
            } else {
                1.0
            };

            let dry_l = raw_l * match_gain;
            let dry_r = raw_r * match_gain;
            let wet = self.smooth_bypass;

            let final_l = Self::sanitize_sample(l * wet + dry_l * (1.0 - wet));
            let final_r = Self::sanitize_sample(r * wet + dry_r * (1.0 - wet));

            out_l[idx] = final_l as f32;
            out_r[idx] = final_r as f32;

            // Telemetry accumulators
            self.out_peak_l = self.out_peak_l.max(final_l.abs() as f32);
            self.out_peak_r = self.out_peak_r.max(final_r.abs() as f32);
            self.corr_num = meter_c * self.corr_num + (1.0 - meter_c) * (final_l * final_r);
            self.corr_den_l = meter_c * self.corr_den_l + (1.0 - meter_c) * (final_l * final_l);
            self.corr_den_r = meter_c * self.corr_den_r + (1.0 - meter_c) * (final_r * final_r);
            let final_sq = 0.5 * (final_l * final_l + final_r * final_r);
            self.lufs_acc_sq = meter_c * self.lufs_acc_sq + (1.0 - meter_c) * final_sq;

            if let Some(layout) = shm {
                let slot = ring_pos & (RING_FRAMES - 1);
                unsafe {
                    let pre_l_ptr = layout.pre_l.as_ptr() as *mut f32;
                    let pre_r_ptr = layout.pre_r.as_ptr() as *mut f32;
                    let post_l_ptr = layout.post_l.as_ptr() as *mut f32;
                    let post_r_ptr = layout.post_r.as_ptr() as *mut f32;
                    *pre_l_ptr.add(slot) = raw_l as f32;
                    *pre_r_ptr.add(slot) = raw_r as f32;
                    *post_l_ptr.add(slot) = final_l as f32;
                    *post_r_ptr.add(slot) = final_r as f32;
                }
                ring_pos = ring_pos.wrapping_add(1);
            }
        }
        }

        if let Some(layout) = shm {
            layout
                .ring_write_pos
                .store((ring_pos & (RING_FRAMES - 1)) as u32, Ordering::Release);
            layout
                .sample_rate_hz
                .store(self.sr.round() as u32, Ordering::Relaxed);
            layout
                .block_size
                .store(frames as u32, Ordering::Relaxed);
            layout
                .in_peak_l_bits
                .store(self.in_peak_l.to_bits(), Ordering::Relaxed);
            layout
                .in_peak_r_bits
                .store(self.in_peak_r.to_bits(), Ordering::Relaxed);
            layout
                .out_peak_l_bits
                .store(self.out_peak_l.to_bits(), Ordering::Relaxed);
            layout
                .out_peak_r_bits
                .store(self.out_peak_r.to_bits(), Ordering::Relaxed);

            let lufs = (-0.691 + 10.0 * (self.lufs_acc_sq + 1e-10).log10()).clamp(-70.0, 0.0) as f32;
            layout
                .lufs_short_bits
                .store(lufs.to_bits(), Ordering::Relaxed);

            let denom = (self.corr_den_l * self.corr_den_r).sqrt();
            let corr = if denom > 1e-9 {
                (self.corr_num / denom).clamp(-1.0, 1.0) as f32
            } else {
                1.0
            };
            layout
                .phase_corr_bits
                .store(corr.to_bits(), Ordering::Relaxed);

            layout
                .gr_low_db_bits
                .store(self.dynamics.gr_bands_db[0].to_bits(), Ordering::Relaxed);
            layout
                .gr_mid_db_bits
                .store(self.dynamics.gr_bands_db[1].to_bits(), Ordering::Relaxed);
            layout
                .gr_high_db_bits
                .store(self.dynamics.gr_bands_db[2].to_bits(), Ordering::Relaxed);
            layout
                .gr_limiter_db_bits
                .store(self.dynamics.gr_limiter_db.to_bits(), Ordering::Relaxed);
            layout.dsp_heartbeat.fetch_add(1, Ordering::Release);
        }
    }
}
