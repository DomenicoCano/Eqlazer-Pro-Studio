use crate::dsp::biquad::{BiquadCoeffs, BiquadTdf2};
use eqlazer_common::mic::MicParams;
use std::f64::consts::{PI, TAU};

const PITCH_BUF_LEN: usize = 4096;
const PITCH_GRAIN_SIZE: f64 = 640.0; // ~13.3 ms @ 48 kHz
const REV_BUF_LEN: usize = 32768;
const ECHO_BUF_LEN: usize = 65536; // > 1.36 s @ 48 kHz
const REV_FDN_MAX: usize = 4096;
const REV_FDN_BASE: [usize; 4] = [449, 641, 887, 1153];
pub const MAX_PHRASE_SAMPLES: usize = 48000 * 6; // 6 seconds mono

#[derive(Clone, Copy, Debug, Default)]
pub struct MicDspTelemetry {
    pub in_peak_db: f32,
    pub out_peak_db: f32,
    pub gate_open: bool,
    pub limiter_gr_db: f32,
    pub phrase_recording: bool,
    pub phrase_playing: bool,
    pub phrase_duration_ms: u32,
    pub algo_latency_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundpadFx {
    VineBoom = 1,
    Rimshot = 2,
    Airhorn = 3,
    RadioSquelch = 4,
    UfoLaser = 5,
    CustomWav = 6,
}

struct ActiveSoundpad {
    fx: SoundpadFx,
    age: usize,
    len: usize,
}

pub struct MicDspEngine {
    sr: f64,
    params: MicParams,

    // Filters
    hp_filter: BiquadTdf2,
    warmth_filter: BiquadTdf2,
    presence_filter: BiquadTdf2,
    radio_hp: BiquadTdf2,
    radio_bp: BiquadTdf2,
    radio_lp: BiquadTdf2,
    sub_lp: BiquadTdf2,
    last_hp_hz: f64,
    last_warmth_db: f64,
    last_presence_db: f64,
    last_radio_mode: u32,

    // Gate + Compressor + Limiter
    gate_env: f64,
    gate_gain: f64,
    gate_was_open: bool,
    gate_open_samples: usize,
    gate_hold_left: usize,
    gate_atk_c: f64,
    gate_rel_c: f64,
    gate_gain_atk_c: f64,
    gate_gain_rel_c: f64,
    comp_env: f64,
    comp_atk_c: f64,
    comp_rel_c: f64,
    lim_gain: f64,
    lim_rel_c: f64,
    limiter_gr_db: f32,

    // Low-latency Dual-Grain Pitch Shifter
    pitch_buf: Vec<f64>,
    pitch_write: usize,
    pitch_phase: f64,

    // Sub-octave divider & Modulation (Robot / Bitcrush / Vibrato)
    sub_zero_prev: f64,
    sub_flip: f64,
    sub_env: f64,
    robot_phase: f64,
    vibrato_phase: f64,
    vib_buf: Vec<f64>,
    vib_pos: usize,
    crush_counter: u32,
    crush_hold: f64,

    // Live Reverse double-grain
    rev_buf: Vec<f64>,
    rev_write: usize,
    rev_read_pos: usize,
    rev_grain_samples: usize,

    // Stereo Ping-Pong Echo & 4-ch Hadamard Reverb
    echo_l: Vec<f64>,
    echo_r: Vec<f64>,
    echo_pos: usize,
    echo_damp_l: f64,
    echo_damp_r: f64,
    fdn_buf: [Vec<f64>; 4],
    fdn_pos: [usize; 4],
    fdn_len: [usize; 4],
    fdn_damp: [f64; 4],

    // Phrase Reverse Recorder / Looper (up to 6s)
    phrase_buf: Vec<f32>,
    phrase_len: usize,
    phrase_recording: bool,
    phrase_playing: bool,
    phrase_reverse: bool,
    phrase_loop: bool,
    phrase_speed: f64,
    phrase_cursor: f64,

    // Censorship Bleep + Soundpad + Roger Beep tail
    bleep_active: bool,
    bleep_phase: f64,
    bleep_env: f64,
    roger_samples_left: usize,
    roger_total: usize,
    noise_seed: u32,
    active_fx: Option<ActiveSoundpad>,
    custom_wav: Vec<f32>,
    custom_wav_pos: usize,
    custom_wav_playing: bool,

    // Telemetry
    in_peak: f32,
    out_peak: f32,
}

impl MicDspEngine {
    pub fn new(sr: f64) -> Self {
        let sr = sr.max(8000.0);
        let mut engine = Self {
            sr,
            params: MicParams::default(),
            hp_filter: BiquadTdf2::default(),
            warmth_filter: BiquadTdf2::default(),
            presence_filter: BiquadTdf2::default(),
            radio_hp: BiquadTdf2::default(),
            radio_bp: BiquadTdf2::default(),
            radio_lp: BiquadTdf2::default(),
            sub_lp: BiquadTdf2::default(),
            last_hp_hz: -1.0,
            last_warmth_db: -999.0,
            last_presence_db: -999.0,
            last_radio_mode: 99,
            gate_env: 0.0,
            gate_gain: 0.0,
            gate_was_open: false,
            gate_open_samples: 0,
            gate_hold_left: 0,
            gate_atk_c: (-1.0 / (0.0012 * sr)).exp(),
            gate_rel_c: (-1.0 / (0.085 * sr)).exp(),
            gate_gain_atk_c: (-1.0 / (0.0025 * sr)).exp(),
            gate_gain_rel_c: (-1.0 / (0.070 * sr)).exp(),
            comp_env: 0.0,
            comp_atk_c: (-1.0 / (0.004 * sr)).exp(),
            comp_rel_c: (-1.0 / (0.075 * sr)).exp(),
            lim_gain: 1.0,
            lim_rel_c: (-1.0 / (0.045 * sr)).exp(),
            limiter_gr_db: 0.0,
            pitch_buf: vec![0.0; PITCH_BUF_LEN],
            pitch_write: 0,
            pitch_phase: 0.0,
            sub_zero_prev: 0.0,
            sub_flip: 1.0,
            sub_env: 0.0,
            robot_phase: 0.0,
            vibrato_phase: 0.0,
            vib_buf: vec![0.0; 1024],
            vib_pos: 0,
            crush_counter: 0,
            crush_hold: 0.0,
            rev_buf: vec![0.0; REV_BUF_LEN],
            rev_write: 0,
            rev_read_pos: 0,
            rev_grain_samples: (0.28 * sr).round() as usize,
            echo_l: vec![0.0; ECHO_BUF_LEN],
            echo_r: vec![0.0; ECHO_BUF_LEN],
            echo_pos: 0,
            echo_damp_l: 0.0,
            echo_damp_r: 0.0,
            fdn_buf: [
                vec![0.0; REV_FDN_MAX],
                vec![0.0; REV_FDN_MAX],
                vec![0.0; REV_FDN_MAX],
                vec![0.0; REV_FDN_MAX],
            ],
            fdn_pos: [0; 4],
            fdn_len: REV_FDN_BASE,
            fdn_damp: [0.0; 4],
            phrase_buf: Vec::with_capacity(MAX_PHRASE_SAMPLES),
            phrase_len: 0,
            phrase_recording: false,
            phrase_playing: false,
            phrase_reverse: true,
            phrase_loop: false,
            phrase_speed: 1.0,
            phrase_cursor: 0.0,
            bleep_active: false,
            bleep_phase: 0.0,
            bleep_env: 0.0,
            roger_samples_left: 0,
            roger_total: 1,
            noise_seed: 0x1357_9BDF,
            active_fx: None,
            custom_wav: Vec::new(),
            custom_wav_pos: 0,
            custom_wav_playing: false,
            in_peak: 0.0,
            out_peak: 0.0,
        };
        engine.set_sample_rate(sr);
        engine.apply_params(MicParams::default());
        engine
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        self.sr = sr.max(8000.0);
        self.gate_atk_c = (-1.0 / (0.0012 * self.sr)).exp();
        self.gate_rel_c = (-1.0 / (0.085 * self.sr)).exp();
        self.gate_gain_atk_c = (-1.0 / (0.0025 * self.sr)).exp();
        self.gate_gain_rel_c = (-1.0 / (0.070 * self.sr)).exp();
        self.comp_atk_c = (-1.0 / (0.004 * self.sr)).exp();
        self.comp_rel_c = (-1.0 / (0.075 * self.sr)).exp();
        self.lim_rel_c = (-1.0 / (0.045 * self.sr)).exp();
        self.sub_lp
            .set_coeffs(BiquadCoeffs::design(4, 150.0, 0.0, 0.71, self.sr));
        self.last_hp_hz = -1.0;
        self.last_warmth_db = -999.0;
        self.last_presence_db = -999.0;
        self.last_radio_mode = 99;
        let p = self.params;
        self.apply_params(p);
    }

    pub fn apply_params(&mut self, p: MicParams) {
        let p = p.sanitized();
        if (p.highpass_hz as f64 - self.last_hp_hz).abs() > 0.5 {
            self.last_hp_hz = p.highpass_hz as f64;
            self.hp_filter.set_coeffs(BiquadCoeffs::design(
                3,
                self.last_hp_hz,
                0.0,
                0.71,
                self.sr,
            ));
        }
        if (p.warmth_db as f64 - self.last_warmth_db).abs() > 0.05 {
            self.last_warmth_db = p.warmth_db as f64;
            self.warmth_filter.set_coeffs(BiquadCoeffs::design(
                1,
                125.0,
                self.last_warmth_db,
                0.70,
                self.sr,
            ));
        }
        if (p.presence_db as f64 - self.last_presence_db).abs() > 0.05 {
            self.last_presence_db = p.presence_db as f64;
            self.presence_filter.set_coeffs(BiquadCoeffs::design(
                0,
                3400.0,
                self.last_presence_db,
                1.05,
                self.sr,
            ));
        }
        if p.radio_mode != self.last_radio_mode {
            self.last_radio_mode = p.radio_mode;
            match p.radio_mode {
                1 => {
                    // Walkie-Talkie: tight 480..2900 Hz + nasal hump
                    self.radio_hp
                        .set_coeffs(BiquadCoeffs::design(3, 480.0, 0.0, 0.9, self.sr));
                    self.radio_bp
                        .set_coeffs(BiquadCoeffs::design(0, 1450.0, 7.5, 1.8, self.sr));
                    self.radio_lp
                        .set_coeffs(BiquadCoeffs::design(4, 2900.0, 0.0, 0.9, self.sr));
                }
                2 => {
                    // Megaphone: 620..3600 Hz bark
                    self.radio_hp
                        .set_coeffs(BiquadCoeffs::design(3, 620.0, 0.0, 1.1, self.sr));
                    self.radio_bp
                        .set_coeffs(BiquadCoeffs::design(0, 1950.0, 9.0, 2.1, self.sr));
                    self.radio_lp
                        .set_coeffs(BiquadCoeffs::design(4, 3600.0, 0.0, 0.85, self.sr));
                }
                3 => {
                    // Old Phone: 380..2400 Hz
                    self.radio_hp
                        .set_coeffs(BiquadCoeffs::design(3, 380.0, 0.0, 0.8, self.sr));
                    self.radio_bp
                        .set_coeffs(BiquadCoeffs::design(0, 1100.0, 4.5, 1.4, self.sr));
                    self.radio_lp
                        .set_coeffs(BiquadCoeffs::design(4, 2400.0, 0.0, 0.85, self.sr));
                }
                _ => {}
            }
        }

        let grain = ((p.live_reverse_grain_ms as f64 * 0.001 * self.sr).round() as usize)
            .clamp(2048, REV_BUF_LEN / 2);
        self.rev_grain_samples = grain;

        let scale = (self.sr / 48000.0) * (0.45 + (p.reverb_size as f64) * 1.1);
        for i in 0..4 {
            self.fdn_len[i] = ((REV_FDN_BASE[i] as f64) * scale)
                .round()
                .clamp(64.0, (REV_FDN_MAX - 2) as f64) as usize;
            self.fdn_pos[i] %= self.fdn_len[i];
        }

        self.params = p;
    }

    pub fn set_bleep(&mut self, active: bool) {
        self.bleep_active = active;
    }

    pub fn trigger_soundpad(&mut self, fx: SoundpadFx) {
        if fx == SoundpadFx::CustomWav {
            if !self.custom_wav.is_empty() {
                self.custom_wav_pos = 0;
                self.custom_wav_playing = true;
            }
            return;
        }
        let len_sec = match fx {
            SoundpadFx::VineBoom => 1.35,
            SoundpadFx::Rimshot => 1.05,
            SoundpadFx::Airhorn => 0.95,
            SoundpadFx::RadioSquelch => 0.34,
            SoundpadFx::UfoLaser => 0.85,
            SoundpadFx::CustomWav => 0.0,
        };
        self.active_fx = Some(ActiveSoundpad {
            fx,
            age: 0,
            len: (len_sec * self.sr).round() as usize,
        });
    }

    pub fn stop_soundpad(&mut self) {
        self.active_fx = None;
        self.custom_wav_playing = false;
        self.custom_wav_pos = 0;
    }

    pub fn load_custom_wav(&mut self, samples_48k: Vec<f32>) {
        self.custom_wav = samples_48k;
        self.custom_wav_pos = 0;
        self.custom_wav_playing = false;
    }

    pub fn start_phrase_record(&mut self) {
        self.phrase_playing = false;
        self.phrase_buf.clear();
        self.phrase_len = 0;
        self.phrase_recording = true;
    }

    pub fn stop_phrase_record(&mut self) {
        if !self.phrase_recording {
            return;
        }
        self.phrase_recording = false;
        // Auto-trim quiet edges below -52 dBFS (~0.0025) so reverse reply starts immediately!
        let thresh = 0.0025_f32;
        if let (Some(first), Some(last)) = (
            self.phrase_buf.iter().position(|&x| x.abs() > thresh),
            self.phrase_buf.iter().rposition(|&x| x.abs() > thresh),
        ) {
            let start = first.saturating_sub(480);
            let end = (last + 960).min(self.phrase_buf.len());
            if end > start {
                let trimmed = self.phrase_buf[start..end].to_vec();
                self.phrase_buf = trimmed;
            }
        }
        self.phrase_len = self.phrase_buf.len();
    }

    pub fn play_phrase(&mut self, reverse: bool, loop_mode: bool, speed: f64) {
        if self.phrase_recording {
            self.stop_phrase_record();
        }
        if self.phrase_buf.is_empty() {
            return;
        }
        self.phrase_len = self.phrase_buf.len();
        self.phrase_reverse = reverse;
        self.phrase_loop = loop_mode;
        self.phrase_speed = speed.clamp(0.5, 1.8);
        self.phrase_cursor = if reverse {
            (self.phrase_len - 1) as f64
        } else {
            0.0
        };
        self.phrase_playing = true;
    }

    pub fn stop_phrase(&mut self) {
        self.phrase_recording = false;
        self.phrase_playing = false;
    }

    pub fn load_phrase_samples_for_test(&mut self, samples: &[f32]) {
        self.phrase_buf.clear();
        let n = samples.len().min(MAX_PHRASE_SAMPLES);
        self.phrase_buf.extend_from_slice(&samples[..n]);
        self.phrase_len = n;
        self.phrase_recording = false;
    }

    #[inline(always)]
    fn next_noise(&mut self) -> f64 {
        self.noise_seed = self
            .noise_seed
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        ((self.noise_seed >> 9) as f64 / (1u32 << 22) as f64) - 1.0
    }

    #[inline(always)]
    fn read_pitch_linear(&self, delay: f64) -> f64 {
        let d = delay.clamp(1.0, (PITCH_BUF_LEN - 4) as f64);
        let id = d.floor() as usize;
        let frac = d - (id as f64);
        let i0 = (self.pitch_write + PITCH_BUF_LEN - id) & (PITCH_BUF_LEN - 1);
        let i1 = (self.pitch_write + PITCH_BUF_LEN - id - 1) & (PITCH_BUF_LEN - 1);
        self.pitch_buf[i0] * (1.0 - frac) + self.pitch_buf[i1] * frac
    }

    fn next_soundpad_sample(&mut self) -> f64 {
        let mut s = 0.0_f64;

        if let Some(mut fx) = self.active_fx.take() {
            if fx.age < fx.len {
                let t = fx.age as f64 / self.sr;
                let progress = fx.age as f64 / fx.len.max(1) as f64;
                s += match fx.fx {
                    SoundpadFx::VineBoom => {
                        let f = 140.0 * (-4.5 * t).exp() + 34.0;
                        let env = (-2.6 * t).exp() * (t * 140.0).min(1.0);
                        let sub = (TAU * f * t).sin() + 0.35 * (TAU * 2.0 * f * t).tanh();
                        let punch = (0.3 * self.next_noise()) * (-35.0 * t).exp();
                        (sub * env * 0.85 + punch).tanh() * 0.85
                    }
                    SoundpadFx::Rimshot => {
                        // Ba-dum-tss!
                        let hit1 = if t < 0.14 {
                            (TAU * 195.0 * (-14.0 * t).exp() * t).sin() * (-18.0 * t).exp()
                        } else {
                            0.0
                        };
                        let hit2 = if t >= 0.14 && t < 0.34 {
                            let tt = t - 0.14;
                            (TAU * 155.0 * (-10.0 * tt).exp() * tt).sin() * (-14.0 * tt).exp()
                        } else {
                            0.0
                        };
                        let tss = if t >= 0.34 {
                            let tt = t - 0.34;
                            self.next_noise() * (-5.2 * tt).exp() * 0.72
                        } else {
                            0.0
                        };
                        (hit1 + hit2 + tss) * 0.78
                    }
                    SoundpadFx::Airhorn => {
                        let gate = if (t > 0.18 && t < 0.22) || (t > 0.38 && t < 0.42) {
                            0.12
                        } else {
                            1.0
                        };
                        let env = (1.0 - progress).powf(0.45) * (t * 90.0).min(1.0) * gate;
                        let s1 = (TAU * 466.16 * t).sin() + 0.55 * (TAU * 932.32 * t).sin();
                        let s2 = (TAU * 587.33 * t).sin() + 0.45 * (TAU * 1174.6 * t).sin();
                        ((s1 + s2) * 0.55).tanh() * env * 0.72
                    }
                    SoundpadFx::RadioSquelch => {
                        let tone = if t < 0.08 {
                            (TAU * 1350.0 * t).sin() * 0.45
                        } else {
                            0.0
                        };
                        let noise = if t >= 0.06 {
                            self.next_noise() * (-11.0 * (t - 0.06)).exp() * 0.52
                        } else {
                            0.0
                        };
                        tone + noise
                    }
                    SoundpadFx::UfoLaser => {
                        let f = 1800.0 * (-4.0 * t).exp() + 240.0 + 180.0 * (TAU * 14.0 * t).sin();
                        let env = (1.0 - progress) * (t * 100.0).min(1.0);
                        (TAU * f * t).sin() * env * 0.65
                    }
                    SoundpadFx::CustomWav => 0.0,
                };
                fx.age += 1;
                if fx.age < fx.len {
                    self.active_fx = Some(fx);
                }
            }
        }

        if self.custom_wav_playing {
            if self.custom_wav_pos < self.custom_wav.len() {
                s += self.custom_wav[self.custom_wav_pos] as f64;
                self.custom_wav_pos += 1;
            } else {
                self.custom_wav_playing = false;
                self.custom_wav_pos = 0;
            }
        }

        s * (self.params.soundpad_volume as f64 / 100.0)
    }

    pub fn process_block(
        &mut self,
        in_mono: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) -> MicDspTelemetry {
        let frames = in_mono.len().min(out_l.len()).min(out_r.len());
        if frames == 0 {
            return self.telemetry();
        }

        let p = self.params;
        let preamp_lin = 10.0_f64.powf(p.preamp_db as f64 / 20.0);
        let ceiling = 10.0_f64.powf((p.limiter_ceiling_db as f64).clamp(-12.0, -0.05) / 20.0);
        let gate_thresh_lin = 10.0_f64.powf(p.gate_threshold_db as f64 / 20.0);
        let pitch_active = p.pitch_semitones.abs() >= 0.05;
        let pitch_ratio = if pitch_active {
            2.0_f64.powf(p.pitch_semitones as f64 / 12.0)
        } else {
            1.0
        };
        let pitch_delta = 1.0 - pitch_ratio;

        self.in_peak *= 0.82;
        self.out_peak *= 0.82;

        let echo_delay_samples =
            ((p.echo_time_ms as f64 * 0.001 * self.sr).round() as usize).clamp(64, ECHO_BUF_LEN - 4);
        let echo_fb = (p.echo_feedback as f64 / 100.0).clamp(0.0, 0.88);
        let echo_mix = (p.echo_mix as f64 / 100.0).clamp(0.0, 0.80);

        for i in 0..frames {
            let raw = in_mono[i] as f64;
            let raw_clean = if raw.is_finite() { raw.clamp(-8.0, 8.0) } else { 0.0 };
            self.in_peak = self.in_peak.max(raw_clean.abs() as f32);

            // Stage 1: Rumble Cut + Smart Noise Gate (+ Auto Roger Beep on phrase end)
            let mut x = self.hp_filter.process(raw_clean);
            if p.mic_mute != 0 {
                x = 0.0;
                self.gate_gain = 0.0;
                self.gate_hold_left = 0;
            } else if p.gate_enabled != 0 {
                let abs_x = x.abs();
                let c = if abs_x > self.gate_env {
                    self.gate_atk_c
                } else {
                    self.gate_rel_c
                };
                self.gate_env = c * self.gate_env + (1.0 - c) * abs_x;
                let raw_above = if self.gate_was_open {
                    self.gate_env >= gate_thresh_lin * 0.60
                } else {
                    self.gate_env >= gate_thresh_lin
                };
                if raw_above {
                    self.gate_hold_left = (0.140 * self.sr) as usize;
                } else if self.gate_hold_left > 0 {
                    self.gate_hold_left -= 1;
                }
                let open_now = raw_above || self.gate_hold_left > 0;

                if open_now {
                    self.gate_open_samples += 1;
                    self.gate_was_open = true;
                } else if self.gate_was_open {
                    if p.roger_beep_auto != 0 && self.gate_open_samples > (0.16 * self.sr) as usize {
                        self.roger_total = (0.20 * self.sr).round() as usize;
                        self.roger_samples_left = self.roger_total;
                    }
                    self.gate_was_open = false;
                    self.gate_open_samples = 0;
                }

                let target_g = if open_now { 1.0 } else { 0.0 };
                let gc = if target_g > self.gate_gain {
                    self.gate_gain_atk_c
                } else {
                    self.gate_gain_rel_c
                };
                self.gate_gain = gc * self.gate_gain + (1.0 - gc) * target_g;
                x *= self.gate_gain;
            } else {
                self.gate_was_open = x.abs() > 0.002;
                self.gate_gain = 1.0;
                self.gate_hold_left = 0;
            }

            // Capture raw gated voice into 6s Phrase Recorder if recording
            if self.phrase_recording && p.mic_mute == 0 {
                if self.phrase_buf.len() < MAX_PHRASE_SAMPLES {
                    self.phrase_buf.push(x as f32);
                    self.phrase_len = self.phrase_buf.len();
                } else {
                    self.stop_phrase_record();
                }
            }

            // Stage 2: Preamp up to +40 dB (100x!) + Warmth/Presence EQ + Broadcast Compressor
            x *= preamp_lin;
            if p.warmth_db.abs() > 0.05 {
                x = self.warmth_filter.process(x);
            }
            if p.presence_db.abs() > 0.05 {
                x = self.presence_filter.process(x);
            }

            if p.comp_enabled != 0 && p.comp_amount > 0.5 {
                let ax = x.abs();
                let cc = if ax > self.comp_env {
                    self.comp_atk_c
                } else {
                    self.comp_rel_c
                };
                self.comp_env = cc * self.comp_env + (1.0 - cc) * ax;
                let amt = p.comp_amount as f64 / 100.0;
                let thresh = 0.14;
                if self.comp_env > thresh {
                    let over = self.comp_env / thresh;
                    let gain = over.powf(-0.62 * amt);
                    x *= gain;
                }
                // Gentle auto makeup when comp is active
                x *= 1.0 + amt * 0.45;
            }

            if p.boost_style == 1 {
                // Meme/Megaphone Overdrive: loud punchy saturation before radio/ceiling
                x = (x * 2.2 + 0.35 * x * x.abs()).tanh() * 0.95;
            }

            // Stage 3: Low-Latency Pitch Shifter + Sub-Octave + Robot + Radio + Crush/Vibrato
            if pitch_active {
                self.pitch_buf[self.pitch_write] = x;
                let d0 = self.pitch_phase * PITCH_GRAIN_SIZE;
                let p1 = (self.pitch_phase + 0.5).fract();
                let d1 = p1 * PITCH_GRAIN_SIZE;
                let w0 = 0.5 * (1.0 - (TAU * self.pitch_phase).cos());
                let w1 = 1.0 - w0;
                let s0 = self.read_pitch_linear(d0 + 2.0);
                let s1 = self.read_pitch_linear(d1 + 2.0);
                x = s0 * w0 + s1 * w1;
                self.pitch_phase = (self.pitch_phase + pitch_delta / PITCH_GRAIN_SIZE).rem_euclid(1.0);
                self.pitch_write = (self.pitch_write + 1) & (PITCH_BUF_LEN - 1);
            }

            if p.sub_octave_mix > 0.5 {
                if self.sub_zero_prev < 0.0 && x >= 0.0 {
                    self.sub_flip = -self.sub_flip;
                }
                self.sub_zero_prev = x;
                self.sub_env = 0.995 * self.sub_env + 0.005 * x.abs();
                let sub = self.sub_lp.process(self.sub_flip * self.sub_env * 1.45);
                x += sub * (p.sub_octave_mix as f64 / 100.0);
            }

            if p.vibrato_depth > 0.5 {
                self.vib_buf[self.vib_pos] = x;
                let mod_d = 12.0
                    + (p.vibrato_depth as f64 / 100.0)
                        * 75.0
                        * (1.0 + (self.vibrato_phase).sin());
                let id = mod_d.floor() as usize;
                let frac = mod_d - id as f64;
                let i0 = (self.vib_pos + 1024 - id) & 1023;
                let i1 = (self.vib_pos + 1024 - id - 1) & 1023;
                x = self.vib_buf[i0] * (1.0 - frac) + self.vib_buf[i1] * frac;
                self.vibrato_phase = (self.vibrato_phase + TAU * p.vibrato_rate_hz as f64 / self.sr) % TAU;
                self.vib_pos = (self.vib_pos + 1) & 1023;
            }

            if p.robot_enabled != 0 {
                let carrier = (self.robot_phase).sin();
                let ring = x * carrier * 1.45;
                x = x * 0.25 + ring * 0.75;
                self.robot_phase = (self.robot_phase + TAU * p.robot_freq_hz as f64 / self.sr) % TAU;
            }

            if p.radio_mode > 0 {
                x = self.radio_lp.process(self.radio_bp.process(self.radio_hp.process(x)));
                x = (x * 1.85).tanh() * 0.85;
            }

            if p.bitcrush_amount > 1.0 {
                let amt = p.bitcrush_amount as f64 / 100.0;
                let hold_step = 1 + (amt * 14.0).round() as u32;
                let levels = (128.0 * (1.0 - amt * 0.92)).max(4.0);
                self.crush_counter += 1;
                if self.crush_counter >= hold_step {
                    self.crush_counter = 0;
                    self.crush_hold = (x * levels).round() / levels;
                }
                x = self.crush_hold;
            }

            // Stage 4a: Live Real-Time Reverse Grain
            if p.live_reverse_enabled != 0 {
                self.rev_buf[self.rev_write] = x;
                let g_len = self.rev_grain_samples.max(2048);
                let idx_in_grain = self.rev_read_pos % g_len;
                let block_end = (self.rev_write + REV_BUF_LEN - idx_in_grain) & (REV_BUF_LEN - 1);
                let rev_idx = (block_end + REV_BUF_LEN - idx_in_grain) & (REV_BUF_LEN - 1);
                let fade_edge = (0.010 * self.sr) as usize;
                let win = if idx_in_grain < fade_edge {
                    0.5 * (1.0 - (PI * idx_in_grain as f64 / fade_edge.max(1) as f64).cos())
                } else if g_len - idx_in_grain < fade_edge {
                    0.5 * (1.0 - (PI * (g_len - idx_in_grain) as f64 / fade_edge.max(1) as f64).cos())
                } else {
                    1.0
                };
                let rev_sample = self.rev_buf[rev_idx] * win;
                let rmix = p.live_reverse_mix as f64 / 100.0;
                x = x * (1.0 - rmix) + rev_sample * rmix;
                self.rev_write = (self.rev_write + 1) & (REV_BUF_LEN - 1);
                self.rev_read_pos = (self.rev_read_pos + 1) % g_len;
            }

            // Stage 4b: Phrase Reverse Parrot playback mixed or replacing dry mic
            if self.phrase_playing && self.phrase_len > 1 {
                let idx = (self.phrase_cursor as isize).clamp(0, (self.phrase_len - 1) as isize) as usize;
                let next_idx = (idx + 1).min(self.phrase_len - 1);
                let frac = (self.phrase_cursor - idx as f64).clamp(0.0, 1.0);
                let ps = self.phrase_buf[idx] as f64 * (1.0 - frac) + self.phrase_buf[next_idx] as f64 * frac;
                x = ps * 1.15 + x * 0.25;
                if self.phrase_reverse {
                    self.phrase_cursor -= self.phrase_speed;
                    if self.phrase_cursor <= 0.0 {
                        if self.phrase_loop {
                            self.phrase_cursor = (self.phrase_len - 1) as f64;
                        } else {
                            self.phrase_playing = false;
                        }
                    }
                } else {
                    self.phrase_cursor += self.phrase_speed;
                    if self.phrase_cursor >= (self.phrase_len - 1) as f64 {
                        if self.phrase_loop {
                            self.phrase_cursor = 0.0;
                        } else {
                            self.phrase_playing = false;
                        }
                    }
                }
            }

            // Stage 4c: Stereo Ping-Pong Echo & Hadamard Reverb
            let mut l = x;
            let mut r = x;
            if p.echo_enabled != 0 && echo_mix > 0.005 {
                let ridx = (self.echo_pos + ECHO_BUF_LEN - echo_delay_samples) & (ECHO_BUF_LEN - 1);
                let dl = self.echo_l[ridx];
                let dr = self.echo_r[ridx];
                self.echo_damp_l = 0.65 * dl + 0.35 * self.echo_damp_l;
                self.echo_damp_r = 0.65 * dr + 0.35 * self.echo_damp_r;
                if p.echo_ping_pong != 0 {
                    self.echo_l[self.echo_pos] = x + self.echo_damp_r * echo_fb;
                    self.echo_r[self.echo_pos] = self.echo_damp_l * echo_fb;
                } else {
                    self.echo_l[self.echo_pos] = x + self.echo_damp_l * echo_fb;
                    self.echo_r[self.echo_pos] = x + self.echo_damp_r * echo_fb;
                }
                l += self.echo_damp_l * echo_mix;
                r += self.echo_damp_r * echo_mix;
                self.echo_pos = (self.echo_pos + 1) & (ECHO_BUF_LEN - 1);
            }

            if p.reverb_enabled != 0 && p.reverb_mix > 0.5 {
                let mut d = [0.0_f64; 4];
                for ch in 0..4 {
                    let pos = self.fdn_pos[ch];
                    let lp = 0.68 * self.fdn_buf[ch][pos] + 0.32 * self.fdn_damp[ch];
                    self.fdn_damp[ch] = if lp.abs() < 1e-24 { 0.0 } else { lp };
                    d[ch] = lp * 0.66;
                }
                let h0 = 0.5 * (d[0] + d[1] + d[2] + d[3]);
                let h1 = 0.5 * (d[0] - d[1] + d[2] - d[3]);
                let h2 = 0.5 * (d[0] + d[1] - d[2] - d[3]);
                let h3 = 0.5 * (d[0] - d[1] - d[2] + d[3]);
                let next = [
                    h0 + l * 0.5,
                    h1 + r * 0.5,
                    h2 + (l - r) * 0.35,
                    h3 + (l + r) * 0.35,
                ];
                for ch in 0..4 {
                    let pos = self.fdn_pos[ch];
                    self.fdn_buf[ch][pos] = next[ch];
                    self.fdn_pos[ch] = (pos + 1) % self.fdn_len[ch];
                }
                let rmix = (p.reverb_mix as f64 / 100.0).clamp(0.0, 0.70);
                l += (d[0] + d[2]) * 0.42 * rmix;
                r += (d[1] - d[2]) * 0.42 * rmix;
            }

            // Stage 5: Roger Beep tail + Censorship Bleep (1000 Hz) + Soundpad + Safety Brickwall Ceiling
            if self.roger_samples_left > 0 {
                let age = self.roger_total - self.roger_samples_left;
                let t = age as f64 / self.sr;
                let roger = if t < 0.06 {
                    (TAU * 1420.0 * t).sin() * 0.36
                } else {
                    self.next_noise() * (-18.0 * (t - 0.06)).exp() * 0.32
                };
                l += roger;
                r += roger;
                self.roger_samples_left -= 1;
            }

            let target_bleep = if self.bleep_active { 1.0 } else { 0.0 };
            self.bleep_env = 0.92 * self.bleep_env + 0.08 * target_bleep;
            if self.bleep_env > 1e-4 {
                let bleep_tone = (self.bleep_phase).sin() * 0.45 * self.bleep_env;
                self.bleep_phase = (self.bleep_phase + TAU * 1000.0 / self.sr) % TAU;
                l = l * (1.0 - self.bleep_env) + bleep_tone;
                r = r * (1.0 - self.bleep_env) + bleep_tone;
            }

            let pad = self.next_soundpad_sample();
            l += pad;
            r += pad;

            // Zero-latency soft-attack brickwall limiter enforcing |out| <= ceiling even at +40 dB!
            let pk = l.abs().max(r.abs());
            let tg = if pk > ceiling { ceiling / pk } else { 1.0 };
            if tg < self.lim_gain {
                self.lim_gain = tg;
            } else {
                self.lim_gain = self.lim_rel_c * self.lim_gain + (1.0 - self.lim_rel_c) * tg;
            }
            l *= self.lim_gain;
            r *= self.lim_gain;
            if l.abs() > ceiling {
                l = l.signum() * ceiling;
            }
            if r.abs() > ceiling {
                r = r.signum() * ceiling;
            }

            self.out_peak = self.out_peak.max(l.abs().max(r.abs()) as f32);
            out_l[i] = l as f32;
            out_r[i] = r as f32;
        }

        self.limiter_gr_db = (20.0 * self.lim_gain.max(1e-6).log10()) as f32;
        self.telemetry()
    }

    pub fn telemetry(&self) -> MicDspTelemetry {
        MicDspTelemetry {
            in_peak_db: (20.0 * self.in_peak.max(1e-5)).log10().clamp(-90.0, 6.0),
            out_peak_db: (20.0 * self.out_peak.max(1e-5)).log10().clamp(-90.0, 6.0),
            gate_open: self.gate_was_open,
            limiter_gr_db: self.limiter_gr_db,
            phrase_recording: self.phrase_recording,
            phrase_playing: self.phrase_playing,
            phrase_duration_ms: ((self.phrase_len as f64 / self.sr) * 1000.0).round() as u32,
            algo_latency_ms: if self.params.pitch_semitones.abs() >= 0.05 {
                13.3
            } else {
                0.0
            },
        }
    }
}
