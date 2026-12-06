pub mod mic;
pub mod presets;
pub mod shm;

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

pub const SHM_DIR: &str = r"C:\Users\Public\Eqlazer";
pub const SHM_FILE_PATH: &str = r"C:\Users\Public\Eqlazer\live_dsp.shm";
pub const DEVICES_CONFIG_PATH: &str = r"C:\Users\Public\Eqlazer\devices_config.json";
pub const USER_PRESETS_PATH: &str = r"C:\Users\Public\Eqlazer\presets.json";
pub const APP_RULES_PATH: &str = r"C:\Users\Public\Eqlazer\app_rules.json";
pub const APP_SETTINGS_PATH: &str = r"C:\Users\Public\Eqlazer\app_settings.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AppSettings {
    pub auto_profile_enabled: bool,
    pub selected_preset_id: Option<String>,
}

pub const SHM_MAGIC: u64 = 0x4551_4C5A_5052_4F31; // "EQLZPRO1"
pub const SHM_VERSION: u32 = 1;
pub const EQ_BAND_COUNT: usize = 12;
pub const RING_FRAMES: usize = 4096;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterType {
    Bell = 0,
    LowShelf = 1,
    HighShelf = 2,
    HighPass = 3,
    LowPass = 4,
    Notch = 5,
    Tilt = 6,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BandPlacement {
    Stereo = 0,
    Mid = 1,
    Side = 2,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EqBandParams {
    pub enabled: u32,
    /// 0=Bell, 1=LowShelf, 2=HighShelf, 3=HighPass, 4=LowPass, 5=Notch, 6=Tilt
    pub filter_type: u32,
    /// 0=Stereo, 1=Mid, 2=Side
    pub placement: u32,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

impl Default for EqBandParams {
    fn default() -> Self {
        Self {
            enabled: 1,
            filter_type: 0,
            placement: 0,
            freq_hz: 1000.0,
            gain_db: 0.0,
            q: 1.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DspParams {
    // Master & Monitor Calibration
    pub master_enabled: u32,
    pub loudness_match_bypass: u32,
    pub preamp_db: f32,
    pub balance: f32,          // -1.0 .. 1.0
    pub delay_left_ms: f32,    // 0.0 .. 5.0
    pub delay_right_ms: f32,   // 0.0 .. 5.0
    pub phase_invert_l: u32,
    pub phase_invert_r: u32,
    pub monitor_mode: u32,     // 0=Stereo, 1=MonoSum, 2=SideOnly
    pub subsonic_cut_hz: f32,  // 18.0 .. 60.0
    pub subsonic_enabled: u32,

    // 5 Macro Sweeteners (0.0 .. 100.0)
    pub macro_sub_punch: f32,
    pub macro_clarity_air: f32,
    pub macro_space_3d: f32,
    pub macro_warmth: f32,
    pub macro_glue: f32,

    // 12-band Pro Parametric EQ
    pub eq_enabled: u32,
    pub solo_band_index: i32, // -1 = off, 0..11 = solo bandpass
    pub bands: [EqBandParams; EQ_BAND_COUNT],

    // Psychoacoustic Sub-Bass Synthesizer
    pub sub_enabled: u32,
    pub sub_mode: u32,           // 0=MaxxBass 2.0 Monitors, 1=Deep Sub Octave
    pub sub_drive: f32,          // 0.0 .. 100.0
    pub sub_freq_hz: f32,        // 45.0 .. 95.0
    pub bass_mono_enabled: u32,
    pub bass_mono_freq_hz: f32,  // 60.0 .. 200.0

    // Transient Shaper
    pub transient_enabled: u32,
    pub transient_attack: f32,   // -100.0 .. 100.0
    pub transient_sustain: f32,  // -100.0 .. 100.0

    // Dual-Band Harmonic Exciter
    pub exciter_enabled: u32,
    pub exciter_warmth: f32,     // 0.0 .. 100.0
    pub exciter_air: f32,        // 0.0 .. 100.0
    pub exciter_deharsh: f32,    // 0.0 .. 100.0

    // 3D Space & Room Ambience
    pub spatial_enabled: u32,
    pub stereo_width: f32,           // 0.0 .. 250.0 (100 = neutral)
    pub width_low_crossover_hz: f32, // 120.0 .. 300.0
    pub haas_depth: f32,             // 0.0 .. 100.0
    pub reverb_enabled: u32,
    pub reverb_preset: u32,          // 0=Nearfield Studio, 1=Vinyl Lounge, 2=IMAX 3D, 3=Concert Hall
    pub reverb_mix: f32,             // 0.0 .. 45.0
    pub reverb_size: f32,            // 0.2 .. 1.0
    pub reverb_damp: f32,            // 0.1 .. 0.9

    // Dynamics & Loudness Contour
    pub loudness_enabled: u32,
    pub loudness_amount: f32,        // 0.0 .. 100.0
    pub comp_enabled: u32,
    pub comp_glue_amount: f32,       // 0.0 .. 100.0
    pub comp_upward_amount: f32,     // 0.0 .. 100.0
    pub comp_low_gain_db: f32,       // -6.0 .. 6.0
    pub comp_mid_gain_db: f32,       // -6.0 .. 6.0
    pub comp_high_gain_db: f32,      // -6.0 .. 6.0
    pub limiter_enabled: u32,
    pub limiter_ceiling_db: f32,     // -6.0 .. -0.05
}

impl Default for DspParams {
    fn default() -> Self {
        presets::edifier_halo_sweet_spot().params
    }
}

impl DspParams {
    pub fn neutral_flat() -> Self {
        let default_freqs = [
            32.0, 60.0, 110.0, 175.0, 320.0, 650.0, 1200.0, 2400.0, 4800.0, 8200.0, 12500.0, 16500.0,
        ];
        let mut bands = [EqBandParams::default(); EQ_BAND_COUNT];
        for (i, b) in bands.iter_mut().enumerate() {
            b.freq_hz = default_freqs[i];
            b.gain_db = 0.0;
            b.q = if i == 0 { 0.71 } else if i == 11 { 0.71 } else { 1.1 };
            b.filter_type = if i == 1 {
                1 // LowShelf
            } else if i == 10 {
                2 // HighShelf
            } else {
                0 // Bell
            };
        }
        Self {
            master_enabled: 1,
            loudness_match_bypass: 1,
            preamp_db: 0.0,
            balance: 0.0,
            delay_left_ms: 0.0,
            delay_right_ms: 0.0,
            phase_invert_l: 0,
            phase_invert_r: 0,
            monitor_mode: 0,
            subsonic_cut_hz: 32.0,
            subsonic_enabled: 1,

            macro_sub_punch: 0.0,
            macro_clarity_air: 0.0,
            macro_space_3d: 0.0,
            macro_warmth: 0.0,
            macro_glue: 0.0,

            eq_enabled: 1,
            solo_band_index: -1,
            bands,

            sub_enabled: 0,
            sub_mode: 0,
            sub_drive: 0.0,
            sub_freq_hz: 62.0,
            bass_mono_enabled: 1,
            bass_mono_freq_hz: 120.0,

            transient_enabled: 0,
            transient_attack: 0.0,
            transient_sustain: 0.0,

            exciter_enabled: 0,
            exciter_warmth: 0.0,
            exciter_air: 0.0,
            exciter_deharsh: 55.0,

            spatial_enabled: 0,
            stereo_width: 100.0,
            width_low_crossover_hz: 150.0,
            haas_depth: 0.0,
            reverb_enabled: 0,
            reverb_preset: 0,
            reverb_mix: 0.0,
            reverb_size: 0.45,
            reverb_damp: 0.45,

            loudness_enabled: 0,
            loudness_amount: 0.0,
            comp_enabled: 0,
            comp_glue_amount: 0.0,
            comp_upward_amount: 0.0,
            comp_low_gain_db: 0.0,
            comp_mid_gain_db: 0.0,
            comp_high_gain_db: 0.0,
            limiter_enabled: 1,
            limiter_ceiling_db: -0.1,
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.preamp_db = self.preamp_db.clamp(-24.0, 18.0);
        self.balance = self.balance.clamp(-1.0, 1.0);
        self.delay_left_ms = self.delay_left_ms.clamp(0.0, 5.0);
        self.delay_right_ms = self.delay_right_ms.clamp(0.0, 5.0);
        self.monitor_mode = self.monitor_mode.min(2);
        self.subsonic_cut_hz = self.subsonic_cut_hz.clamp(18.0, 60.0);

        self.macro_sub_punch = self.macro_sub_punch.clamp(0.0, 100.0);
        self.macro_clarity_air = self.macro_clarity_air.clamp(0.0, 100.0);
        self.macro_space_3d = self.macro_space_3d.clamp(0.0, 100.0);
        self.macro_warmth = self.macro_warmth.clamp(0.0, 100.0);
        self.macro_glue = self.macro_glue.clamp(0.0, 100.0);

        if self.solo_band_index < -1 || self.solo_band_index >= EQ_BAND_COUNT as i32 {
            self.solo_band_index = -1;
        }
        for b in &mut self.bands {
            b.filter_type = b.filter_type.min(6);
            b.placement = b.placement.min(2);
            b.freq_hz = b.freq_hz.clamp(20.0, 20000.0);
            b.gain_db = b.gain_db.clamp(-18.0, 18.0);
            b.q = b.q.clamp(0.2, 16.0);
        }

        self.sub_mode = self.sub_mode.min(1);
        self.sub_drive = self.sub_drive.clamp(0.0, 100.0);
        self.sub_freq_hz = self.sub_freq_hz.clamp(40.0, 110.0);
        self.bass_mono_freq_hz = self.bass_mono_freq_hz.clamp(50.0, 220.0);

        self.transient_attack = self.transient_attack.clamp(-100.0, 100.0);
        self.transient_sustain = self.transient_sustain.clamp(-100.0, 100.0);

        self.exciter_warmth = self.exciter_warmth.clamp(0.0, 100.0);
        self.exciter_air = self.exciter_air.clamp(0.0, 100.0);
        self.exciter_deharsh = self.exciter_deharsh.clamp(0.0, 100.0);

        self.stereo_width = self.stereo_width.clamp(0.0, 250.0);
        self.width_low_crossover_hz = self.width_low_crossover_hz.clamp(100.0, 320.0);
        self.haas_depth = self.haas_depth.clamp(0.0, 100.0);
        self.reverb_preset = self.reverb_preset.min(3);
        self.reverb_mix = self.reverb_mix.clamp(0.0, 45.0);
        self.reverb_size = self.reverb_size.clamp(0.2, 1.0);
        self.reverb_damp = self.reverb_damp.clamp(0.1, 0.9);

        self.loudness_amount = self.loudness_amount.clamp(0.0, 100.0);
        self.comp_glue_amount = self.comp_glue_amount.clamp(0.0, 100.0);
        self.comp_upward_amount = self.comp_upward_amount.clamp(0.0, 100.0);
        self.comp_low_gain_db = self.comp_low_gain_db.clamp(-6.0, 6.0);
        self.comp_mid_gain_db = self.comp_mid_gain_db.clamp(-6.0, 6.0);
        self.comp_high_gain_db = self.comp_high_gain_db.clamp(-6.0, 6.0);
        self.limiter_ceiling_db = self.limiter_ceiling_db.clamp(-6.0, -0.05);
        self
    }
}

#[repr(C, align(64))]
pub struct SharedMemoryLayout {
    pub magic: u64,
    pub version: u32,
    pub active_slot: AtomicU32, // 0 => params_a, 1 => params_b
    pub param_gen: AtomicU32,
    pub reserved_0: u32,
    pub params_a: DspParams,
    pub params_b: DspParams,

    // Real-time DSP telemetry (written by eqlazer_dsp.dll inside audiodg.exe)
    pub dsp_heartbeat: AtomicU32,
    pub sample_rate_hz: AtomicU32,
    pub block_size: AtomicU32,
    pub in_peak_l_bits: AtomicU32,
    pub in_peak_r_bits: AtomicU32,
    pub out_peak_l_bits: AtomicU32,
    pub out_peak_r_bits: AtomicU32,
    pub lufs_short_bits: AtomicU32,
    pub phase_corr_bits: AtomicU32,
    pub gr_low_db_bits: AtomicU32,
    pub gr_mid_db_bits: AtomicU32,
    pub gr_high_db_bits: AtomicU32,
    pub gr_limiter_db_bits: AtomicU32,

    // Lock-free SPSC-style ring buffer for Pre/Post spectrum and Vectorscope
    pub ring_write_pos: AtomicU32,
    pub pre_l: [f32; RING_FRAMES],
    pub pre_r: [f32; RING_FRAMES],
    pub post_l: [f32; RING_FRAMES],
    pub post_r: [f32; RING_FRAMES],
}

impl SharedMemoryLayout {
    pub fn write_params(&self, params: DspParams) {
        let params = params.sanitized();
        let cur = self.active_slot.load(Ordering::Acquire);
        let next = if cur == 0 { 1 } else { 0 };
        unsafe {
            let dst = if next == 0 {
                &self.params_a as *const DspParams as *mut DspParams
            } else {
                &self.params_b as *const DspParams as *mut DspParams
            };
            std::ptr::write_volatile(dst, params);
        }
        std::sync::atomic::fence(Ordering::Release);
        self.active_slot.store(next, Ordering::Release);
        self.param_gen.fetch_add(1, Ordering::Release);
    }

    pub fn read_params(&self) -> DspParams {
        let slot = self.active_slot.load(Ordering::Acquire);
        std::sync::atomic::fence(Ordering::Acquire);
        unsafe {
            let src = if slot == 0 {
                &self.params_a as *const DspParams
            } else {
                &self.params_b as *const DspParams
            };
            std::ptr::read_volatile(src).sanitized()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudioPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub builtin: bool,
    pub params: DspParams,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceRoutingRule {
    pub device_name: String,
    pub endpoint_guid: String,
    pub swap_lr: bool,
    pub enable_dsp: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppAutoRule {
    pub process_name: String,
    pub preset_id: String,
    pub enabled: bool,
}
