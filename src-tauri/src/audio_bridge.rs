use eqlazer_common::shm::ShmHandle;
use eqlazer_common::{DspParams, DEVICES_CONFIG_PATH, SHM_DIR};
use eqlazer_dsp::dsp::MasteringEngine;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{Interface, BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
    SetupDiDestroyDeviceInfoList, SetupDiSetDeviceRegistryPropertyW,
    UpdateDriverForPlugAndPlayDevicesW, DICD_GENERATE_ID, DIF_REGISTERDEVICE, INSTALLFLAG_FORCE,
    SPDRP_HARDWAREID, SP_DEVINFO_DATA,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, IAudioCaptureClient, IAudioClient,
    IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, ERole, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

const SAMPLE_RATE: u32 = 48000;
const CHANNELS: u16 = 2;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const BRIDGE_CONFIG_PATH: &str = r"C:\Users\Public\Eqlazer\bridge_config.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BridgeConfig {
    pub output_device_id: String,
    pub output_device_name: String,
    pub swap_lr: bool,
}

impl Default for BridgeConfig {
    fn default() -> Self {
        Self {
            output_device_id: String::new(),
            output_device_name: "EDIFIER Halo 2.0".to_string(),
            swap_lr: true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct PlaybackEndpoint {
    pub id: String,
    pub guid: String,
    pub friendly_name: String,
    pub device_desc: String,
    pub display_name: String,
    pub is_default: bool,
    pub is_virtual: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BridgeStatus {
    pub vcable_installed: bool,
    pub vcable_is_default_output: bool,
    pub bridge_running: bool,
    pub virtual_device_id: String,
    pub virtual_device_name: String,
    pub output_device_id: String,
    pub output_device_name: String,
    pub swap_lr: bool,
    pub physical_devices: Vec<PlaybackEndpoint>,
    pub current_sweep_hz: u32,
    pub last_error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum TestMode {
    None = 0,
    Left = 1,
    Right = 2,
    Center = 3,
    OutOfPhase = 4,
    Sweep30To250 = 5,
}

pub struct TestSignalState {
    mode: AtomicU32,
    generation: AtomicU64,
    current_sweep_hz: AtomicU32,
}

impl TestSignalState {
    pub fn new() -> Self {
        Self {
            mode: AtomicU32::new(0),
            generation: AtomicU64::new(0),
            current_sweep_hz: AtomicU32::new(0),
        }
    }

    pub fn trigger(&self, mode: TestMode) {
        self.mode.store(mode as u32, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        if mode == TestMode::None {
            self.current_sweep_hz.store(0, Ordering::Relaxed);
        }
    }

    pub fn sweep_hz(&self) -> u32 {
        self.current_sweep_hz.load(Ordering::Relaxed)
    }
}

struct TestSynthRunner {
    last_gen: u64,
    mode: TestMode,
    sample_pos: usize,
    phase1: f64,
    phase2: f64,
}

impl TestSynthRunner {
    fn new() -> Self {
        Self {
            last_gen: 0,
            mode: TestMode::None,
            sample_pos: 0,
            phase1: 0.0,
            phase2: 0.0,
        }
    }

    fn mix_into(&mut self, state: &TestSignalState, buf_l: &mut [f32], buf_r: &mut [f32]) {
        let gen = state.generation.load(Ordering::Acquire);
        if gen != self.last_gen {
            self.last_gen = gen;
            self.mode = match state.mode.load(Ordering::Acquire) {
                1 => TestMode::Left,
                2 => TestMode::Right,
                3 => TestMode::Center,
                4 => TestMode::OutOfPhase,
                5 => TestMode::Sweep30To250,
                _ => TestMode::None,
            };
            self.sample_pos = 0;
            self.phase1 = 0.0;
            self.phase2 = 0.0;
        }
        if self.mode == TestMode::None {
            return;
        }

        let sr = SAMPLE_RATE as f64;
        let two_pi = std::f64::consts::TAU;

        for i in 0..buf_l.len() {
            let t = self.sample_pos as f64 / sr;
            let (sl, sr_sample) = match self.mode {
                TestMode::None => (0.0, 0.0),
                TestMode::Left | TestMode::Right | TestMode::Center | TestMode::OutOfPhase => {
                    let dur = 1.25;
                    if t >= dur {
                        self.mode = TestMode::None;
                        state.mode.store(0, Ordering::Relaxed);
                        (0.0, 0.0)
                    } else {
                        let env = if t < 0.02 {
                            t / 0.02
                        } else {
                            ((dur - t) / dur).powf(0.75)
                        };
                        let (f1, f2) = match self.mode {
                            TestMode::Left => (329.63, 659.25),
                            TestMode::Right => (440.0, 880.0),
                            _ => (392.0, 587.33),
                        };
                        self.phase1 = (self.phase1 + two_pi * f1 / sr) % two_pi;
                        self.phase2 = (self.phase2 + two_pi * f2 / sr) % two_pi;
                        let sig = (0.6 * self.phase1.sin() + 0.4 * self.phase2.sin()) * 0.28 * env;
                        match self.mode {
                            TestMode::Left => (sig, 0.0),
                            TestMode::Right => (0.0, sig),
                            TestMode::Center => (sig, sig),
                            TestMode::OutOfPhase => (sig, -sig),
                            _ => (0.0, 0.0),
                        }
                    }
                }
                TestMode::Sweep30To250 => {
                    let dur = 8.0;
                    if t >= dur {
                        self.mode = TestMode::None;
                        state.mode.store(0, Ordering::Relaxed);
                        state.current_sweep_hz.store(0, Ordering::Relaxed);
                        (0.0, 0.0)
                    } else {
                        let freq = 30.0 * (250.0_f64 / 30.0).powf(t / dur);
                        state
                            .current_sweep_hz
                            .store(freq.round() as u32, Ordering::Relaxed);
                        self.phase1 = (self.phase1 + two_pi * freq / sr) % two_pi;
                        let env = (t / 0.1).min(1.0) * ((dur - t) / 0.15).min(1.0);
                        let sig = self.phase1.sin() * 0.28 * env;
                        (sig, sig)
                    }
                }
            };
            buf_l[i] += sl as f32;
            buf_r[i] += sr_sample as f32;
            self.sample_pos += 1;
        }
    }
}

pub(crate) fn read_registry_device_names_branch(branch: &str) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let path = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\{branch}");
    let Ok(rk) = hklm.open_subkey_with_flags(&path, KEY_READ) else {
        return map;
    };
    for sub in rk.enum_keys().flatten() {
        if let Ok(dk) = rk.open_subkey_with_flags(&sub, KEY_READ) {
            if let Ok(pk) = dk.open_subkey_with_flags("Properties", KEY_READ) {
                let friendly: String = pk
                    .get_value("{a45c254e-df1c-4efd-8020-67d146a850e0},2")
                    .unwrap_or_else(|_| "Динамики".to_string());
                let desc: String = pk
                    .get_value("{b3f8fa53-0004-438e-9003-51a46e139bfc},6")
                    .unwrap_or_else(|_| sub.clone());
                map.insert(sub.to_lowercase(), (friendly, desc));
            }
        }
    }
    map
}

fn read_registry_device_names() -> HashMap<String, (String, String)> {
    read_registry_device_names_branch("Render")
}

/// Finds the active VB-Audio Virtual Cable capture pin (`CABLE Output`) directly
/// without ever altering Windows' default microphone (`eCapture` default).
fn find_virtual_capture_endpoint_id() -> Option<String> {
    let reg_names = read_registry_device_names_branch("Capture");
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let res = (|| -> Option<String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let col = enumerator
                .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                .ok()?;
            let count = col.GetCount().ok()?;
            for i in 0..count {
                let Ok(dev) = col.Item(i) else { continue };
                let Ok(pwstr) = dev.GetId() else { continue };
                let id = pwstr.to_string().unwrap_or_default();
                CoTaskMemFree(Some(pwstr.as_ptr() as *const _));
                if id.is_empty() {
                    continue;
                }
                let guid_part = id.rsplit('.').next().unwrap_or(&id).to_lowercase();
                let (friendly, desc) = reg_names
                    .get(&guid_part)
                    .cloned()
                    .unwrap_or_else(|| ("Capture".to_string(), id.clone()));
                let combo = format!("{} {}", friendly, desc).to_lowercase();
                if !combo.contains("hi-fi")
                    && (combo.contains("cable output") || combo.contains("vb-audio"))
                {
                    return Some(id);
                }
            }
            None
        })();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

fn is_virtual_name(friendly: &str, desc: &str) -> bool {
    let combo = format!("{} {}", friendly, desc).to_lowercase();
    combo.contains("vb-audio")
        || combo.contains("cable in")
        || combo.contains("hi-fi cable")
        || combo.contains("eqlazer virtual")
}

fn find_preferred_virtual(endpoints: &[PlaybackEndpoint]) -> Option<&PlaybackEndpoint> {
    endpoints
        .iter()
        .find(|e| {
            let n = e.friendly_name.to_lowercase();
            let d = e.device_desc.to_lowercase();
            e.is_virtual && !n.contains("hi-fi") && !d.contains("hi-fi") && n.contains("cable input")
        })
        .or_else(|| {
            endpoints.iter().find(|e| {
                let n = e.friendly_name.to_lowercase();
                let d = e.device_desc.to_lowercase();
                e.is_virtual && !n.contains("hi-fi") && !d.contains("hi-fi") && !n.contains("16 ch")
            })
        })
        .or_else(|| {
            endpoints.iter().find(|e| {
                let d = format!("{} {}", e.friendly_name, e.device_desc).to_lowercase();
                e.is_virtual && !d.contains("hi-fi")
            })
        })
}

pub fn get_default_endpoint_id(flow: windows::Win32::Media::Audio::EDataFlow) -> Option<String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let res = (|| -> Option<String> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let dev = enumerator.GetDefaultAudioEndpoint(flow, eMultimedia).ok()?;
            let pwstr = dev.GetId().ok()?;
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const c_void));
            s
        })();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

pub fn enumerate_playback_endpoints() -> Vec<PlaybackEndpoint> {
    let names = read_registry_device_names();
    let default_id = get_default_endpoint_id(eRender).unwrap_or_default();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let mut list = Vec::new();
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            if let Ok(col) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                let count = col.GetCount().unwrap_or(0);
                for idx in 0..count {
                    if let Ok(dev) = col.Item(idx) {
                        if let Ok(pwstr) = dev.GetId() {
                            let id = pwstr.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(pwstr.0 as *const c_void));
                            let guid = id
                                .rfind('{')
                                .map(|p| id[p..].to_lowercase())
                                .unwrap_or_else(|| id.to_lowercase());
                            let (friendly_name, device_desc) = names
                                .get(&guid)
                                .cloned()
                                .unwrap_or_else(|| ("Динамики".to_string(), guid.clone()));
                            let display_name = format!("{} ({})", friendly_name, device_desc);
                            let is_default = id.eq_ignore_ascii_case(&default_id);
                            let is_virtual = is_virtual_name(&friendly_name, &device_desc);
                            list.push(PlaybackEndpoint {
                                id,
                                guid,
                                friendly_name,
                                device_desc,
                                display_name,
                                is_default,
                                is_virtual,
                            });
                        }
                    }
                }
            }
        }
        if did_init {
            CoUninitialize();
        }
        list.sort_by(|a, b| {
            b.device_desc
                .to_lowercase()
                .contains("edifier")
                .cmp(&a.device_desc.to_lowercase().contains("edifier"))
                .then_with(|| b.is_default.cmp(&a.is_default))
                .then_with(|| a.display_name.cmp(&b.display_name))
        });
        list
    }
}

pub fn set_default_audio_endpoint(device_id: &str) -> Result<(), String> {
    if device_id.is_empty() {
        return Err("Empty audio endpoint ID".into());
    }
    // PolicyConfigClient CLSID & IPolicyConfig IID (Windows 10/11 AudioSes.dll)
    let clsid_policy = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    let iid_policy = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    let wide_id: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let res = (|| -> Result<(), String> {
            let unk: windows::core::IUnknown =
                CoCreateInstance(&clsid_policy, None, CLSCTX_ALL)
                    .map_err(|e| format!("PolicyConfigClient CoCreateInstance failed: {e}"))?;
            let mut policy_ptr: *mut c_void = std::ptr::null_mut();
            unk.query(&iid_policy, &mut policy_ptr)
                .ok()
                .map_err(|e| format!("QueryInterface IPolicyConfig failed: {e}"))?;
            if policy_ptr.is_null() {
                return Err("IPolicyConfig pointer is null".into());
            }

            let vtbl = *(policy_ptr as *const *const usize);
            let release: extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl.add(2));
            let set_default: extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT =
                std::mem::transmute(*vtbl.add(13));

            for role in [eConsole, eMultimedia, eCommunications] {
                let hr_set = set_default(policy_ptr, PCWSTR(wide_id.as_ptr()), role);
                if hr_set.is_err() {
                    release(policy_ptr);
                    return Err(format!("SetDefaultEndpoint failed: {:?}", hr_set));
                }
            }
            release(policy_ptr);
            Ok(())
        })();
        if did_init {
            CoUninitialize();
        }
        res
    }
}

pub fn load_bridge_config() -> BridgeConfig {
    if let Ok(raw) = fs::read_to_string(BRIDGE_CONFIG_PATH) {
        if let Ok(cfg) = serde_json::from_str::<BridgeConfig>(&raw) {
            return cfg;
        }
    }
    // Migrate swap_lr from legacy devices_config.json if present
    let mut cfg = BridgeConfig::default();
    if let Ok(raw_old) = fs::read_to_string(DEVICES_CONFIG_PATH) {
        if let Ok(rules) = serde_json::from_str::<Vec<eqlazer_common::DeviceRoutingRule>>(&raw_old)
        {
            if let Some(ed) = rules
                .iter()
                .find(|r| r.device_name.to_lowercase().contains("edifier"))
            {
                cfg.swap_lr = ed.swap_lr;
            }
        }
    }
    let _ = save_bridge_config(&cfg);
    cfg
}

pub fn save_bridge_config(cfg: &BridgeConfig) -> Result<(), String> {
    if !Path::new(SHM_DIR).exists() {
        let _ = fs::create_dir_all(SHM_DIR);
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize bridge config: {e}"))?;
    fs::write(BRIDGE_CONFIG_PATH, json)
        .map_err(|e| format!("Failed to write {}: {e}", BRIDGE_CONFIG_PATH))
}

pub fn locate_vcable_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("driver").join("vbcable"));
            candidates.push(dir.join("vbcable"));
            candidates.push(dir.join("..").join("driver").join("vbcable"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("driver").join("vbcable"));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(profile).join("Downloads");
        candidates.push(dl.join("VBCABLE_Driver_Pack45"));
        candidates.push(dl.join("VBCABLE_Driver_Pack43"));
        candidates.push(dl.join("vbcable"));
    }
    candidates
        .into_iter()
        .find(|d| d.join("vbMmeCable64_win10.inf").exists())
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn run_elevated_install_vcable() -> Result<(), String> {
    let dir = locate_vcable_dir()
        .ok_or_else(|| "Не найдена папка драйвера driver\\vbcable".to_string())?;
    let inf_path = dir.join("vbMmeCable64_win10.inf");
    if !inf_path.exists() {
        return Err(format!("Не найден INF файл {}", inf_path.display()));
    }

    // Install silently via SetupAPI + UpdateDriverForPlugAndPlayDevicesW (identical to VBCABLE_Setup_x64.exe without GUI dialog)
    let media_guid = GUID::from_u128(0x4d36e96c_e325_11ce_bfc1_08002be10318);
    let wide_class = to_wide_null("MEDIA");
    let wide_desc = to_wide_null("VB-Audio Virtual Cable");
    let wide_hwid_single = to_wide_null("VBAudioVACWDM");
    let mut hwid_multi: Vec<u16> = "VBAudioVACWDM".encode_utf16().collect();
    hwid_multi.push(0);
    hwid_multi.push(0);
    let hwid_bytes = unsafe {
        std::slice::from_raw_parts(hwid_multi.as_ptr() as *const u8, hwid_multi.len() * 2)
    };
    let wide_inf = to_wide_null(&inf_path.to_string_lossy());

    let setup_res: Result<(), String> = unsafe {
        let dev_info = SetupDiCreateDeviceInfoList(Some(&media_guid), None)
            .map_err(|e| format!("SetupDiCreateDeviceInfoList failed: {e}"))?;

        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };

        let create_res = SetupDiCreateDeviceInfoW(
            dev_info,
            PCWSTR(wide_class.as_ptr()),
            &media_guid,
            PCWSTR(wide_desc.as_ptr()),
            None,
            DICD_GENERATE_ID,
            Some(&mut dev_data),
        );
        if let Err(e) = create_res {
            let _ = SetupDiDestroyDeviceInfoList(dev_info);
            return Err(format!("SetupDiCreateDeviceInfoW failed: {e}"));
        }

        if let Err(e) = SetupDiSetDeviceRegistryPropertyW(
            dev_info,
            &mut dev_data,
            SPDRP_HARDWAREID,
            Some(hwid_bytes),
        ) {
            let _ = SetupDiDestroyDeviceInfoList(dev_info);
            return Err(format!("SetupDiSetDeviceRegistryPropertyW failed: {e}"));
        }

        if let Err(e) = SetupDiCallClassInstaller(DIF_REGISTERDEVICE, dev_info, Some(&mut dev_data)) {
            let _ = SetupDiDestroyDeviceInfoList(dev_info);
            return Err(format!("SetupDiCallClassInstaller failed: {e}"));
        }
        let _ = SetupDiDestroyDeviceInfoList(dev_info);

        let mut reboot_req = BOOL(0);
        UpdateDriverForPlugAndPlayDevicesW(
            None,
            PCWSTR(wide_hwid_single.as_ptr()),
            PCWSTR(wide_inf.as_ptr()),
            INSTALLFLAG_FORCE,
            Some(&mut reboot_req),
        )
        .map_err(|e| format!("UpdateDriverForPlugAndPlayDevicesW failed: {e}"))?;

        Ok(())
    };

    if let Err(err) = setup_res {
        // Fallback to official installer GUI if SetupAPI call returned an error
        let setup = dir.join("VBCABLE_Setup_x64.exe");
        if setup.exists() {
            let _ = Command::new(&setup).current_dir(&dir).status();
            return Ok(());
        }
        return Err(err);
    }

    Ok(())
}

pub struct AudioBridgeController {
    shm: Arc<ShmHandle>,
    test_state: Arc<TestSignalState>,
    swap_lr: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    restart_gen: Arc<AtomicU64>,
    config: Mutex<BridgeConfig>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl AudioBridgeController {
    pub fn start(shm: Arc<ShmHandle>) -> Arc<Self> {
        let mut cfg = load_bridge_config();
        let endpoints = enumerate_playback_endpoints();
        let physical: Vec<&PlaybackEndpoint> =
            endpoints.iter().filter(|e| !e.is_virtual).collect();

        if cfg.output_device_id.is_empty()
            || !physical.iter().any(|e| e.id == cfg.output_device_id)
        {
            if let Some(target) = physical
                .iter()
                .find(|e| e.device_desc.to_lowercase().contains("edifier"))
                .or_else(|| physical.iter().find(|e| e.is_default))
                .or_else(|| physical.first())
            {
                cfg.output_device_id = target.id.clone();
                cfg.output_device_name = target.display_name.clone();
                let _ = save_bridge_config(&cfg);
            }
        }

        // If Virtual Speaker (VB-CABLE) is already installed, auto-route Windows default playback to it
        if let Some(virt) = find_preferred_virtual(&endpoints) {
            if !virt.is_default && !cfg.output_device_id.is_empty() {
                let _ = set_default_audio_endpoint(&virt.id);
            }
        }

        let ctrl = Arc::new(Self {
            shm,
            test_state: Arc::new(TestSignalState::new()),
            swap_lr: Arc::new(AtomicBool::new(cfg.swap_lr)),
            running: Arc::new(AtomicBool::new(false)),
            restart_gen: Arc::new(AtomicU64::new(1)),
            config: Mutex::new(cfg),
            last_error: Arc::new(Mutex::new(None)),
        });

        let c = ctrl.clone();
        thread::Builder::new()
            .name("eqlazer-wasapi-bridge".into())
            .spawn(move || c.audio_loop())
            .expect("Failed to spawn WASAPI audio bridge thread");

        ctrl
    }

    pub fn trigger_test(&self, mode: TestMode) {
        self.test_state.trigger(mode);
    }

    pub fn set_routing(&self, output_device_id: String, swap_lr: bool) -> Result<BridgeStatus, String> {
        let endpoints = enumerate_playback_endpoints();
        let found = endpoints
            .iter()
            .find(|e| e.id == output_device_id && !e.is_virtual)
            .ok_or_else(|| "Выбранный динамик недоступен".to_string())?;

        self.swap_lr.store(swap_lr, Ordering::SeqCst);
        let needs_restart = {
            let mut cfg = self.config.lock().unwrap();
            let changed = cfg.output_device_id != found.id;
            cfg.output_device_id = found.id.clone();
            cfg.output_device_name = found.display_name.clone();
            cfg.swap_lr = swap_lr;
            save_bridge_config(&cfg)?;
            changed
        };
        if needs_restart {
            self.restart_gen.fetch_add(1, Ordering::SeqCst);
        }
        Ok(self.status())
    }

    pub fn activate_virtual_default(&self) -> Result<BridgeStatus, String> {
        let endpoints = enumerate_playback_endpoints();
        let virt = find_preferred_virtual(&endpoints)
            .ok_or_else(|| "Виртуальный динамик ещё не установлен".to_string())?;
        set_default_audio_endpoint(&virt.id)?;
        self.restart_gen.fetch_add(1, Ordering::SeqCst);
        Ok(self.status())
    }

    pub fn install_and_activate_vcable(&self) -> Result<BridgeStatus, String> {
        let _vcable_dir = locate_vcable_dir().ok_or_else(|| {
            "Папка драйвера VB-CABLE не найдена. Скачайте бесплатный архив VBCABLE_Driver_Pack с официального сайта vb-audio.com/Cable/, распакуйте и запустите VBCABLE_Setup_x64.exe от имени администратора (либо положите папку driver\\vbcable рядом с программой)."
                .to_string()
        })?;
        let orig_mic = get_default_endpoint_id(eCapture);

        let log_path = r"C:\Users\Public\Eqlazer\vcable_install.log";
        let _ = fs::remove_file(log_path);

        let exe = std::env::current_exe()
            .map_err(|e| format!("Cannot locate exe: {e}"))?;
        let exe_s = exe.to_string_lossy().replace('\'', "''");

        // Single flag argument without spaces so Start-Process never splits paths with spaces
        let ps_cmd = format!(
            "$p = Start-Process -FilePath '{}' -ArgumentList '--elevated-install-vcable' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            exe_s
        );
        let status = Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
            .status()
            .map_err(|e| format!("Не удалось запустить установку драйвера: {e}"))?;

        let log_text = fs::read_to_string(log_path).unwrap_or_default();
        if !status.success() {
            return Err(if !log_text.trim().is_empty() {
                format!("Ошибка установки драйвера: {}", log_text.trim())
            } else {
                "Отменено пользователем в окне UAC".to_string()
            });
        }

        // Wait up to 8s for CABLE Input endpoint to enumerate
        let mut found_virt = None;
        for _ in 0..25 {
            let eps = enumerate_playback_endpoints();
            if let Some(v) = find_preferred_virtual(&eps).cloned() {
                found_virt = Some(v);
                break;
            }
            thread::sleep(Duration::from_millis(320));
        }

        // Restore original default capture microphone
        if let Some(mic_id) = orig_mic {
            let _ = set_default_audio_endpoint(&mic_id);
        }

        let virt = found_virt.ok_or_else(|| {
            "Драйвер установлен, но устройство VB-Audio CABLE ещё не появилось. Перезагрузите ПК или нажмите ещё раз.".to_string()
        })?;

        set_default_audio_endpoint(&virt.id)?;
        self.restart_gen.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(350));
        Ok(self.status())
    }

    pub fn restore_physical_default(&self) {
        let cfg = self.config.lock().unwrap().clone();
        if !cfg.output_device_id.is_empty() {
            let _ = set_default_audio_endpoint(&cfg.output_device_id);
        } else if let Some(ed) = enumerate_playback_endpoints()
            .into_iter()
            .find(|e| !e.is_virtual && e.device_desc.to_lowercase().contains("edifier"))
        {
            let _ = set_default_audio_endpoint(&ed.id);
        }
    }

    pub fn status(&self) -> BridgeStatus {
        let endpoints = enumerate_playback_endpoints();
        let virt = find_preferred_virtual(&endpoints);
        let physical: Vec<PlaybackEndpoint> =
            endpoints.iter().filter(|e| !e.is_virtual).cloned().collect();
        let cfg = self.config.lock().unwrap().clone();
        let err = self.last_error.lock().unwrap().clone();

        BridgeStatus {
            vcable_installed: virt.is_some(),
            vcable_is_default_output: virt.map(|v| v.is_default).unwrap_or(false),
            bridge_running: self.running.load(Ordering::Relaxed),
            virtual_device_id: virt.map(|v| v.id.clone()).unwrap_or_default(),
            virtual_device_name: virt
                .map(|v| v.display_name.clone())
                .unwrap_or_else(|| "Не установлен".to_string()),
            output_device_id: cfg.output_device_id,
            output_device_name: cfg.output_device_name,
            swap_lr: self.swap_lr.load(Ordering::Relaxed),
            physical_devices: physical,
            current_sweep_hz: self.test_state.sweep_hz(),
            last_error: err,
        }
    }

    fn audio_loop(&self) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);

            let mut engine = MasteringEngine::new(SAMPLE_RATE as f64);
            engine.apply_params(self.shm.layout().read_params());

            loop {
                let gen_at_start = self.restart_gen.load(Ordering::Acquire);
                let out_id = self.config.lock().unwrap().output_device_id.clone();

                if out_id.is_empty() {
                    self.running.store(false, Ordering::Relaxed);
                    *self.last_error.lock().unwrap() =
                        Some("Не найден активный выходной динамик".to_string());
                    thread::sleep(Duration::from_millis(800));
                    continue;
                }

                let eps = enumerate_playback_endpoints();
                let virt_render_id = find_preferred_virtual(&eps)
                    .filter(|e| e.id != out_id)
                    .map(|e| e.id.clone());
                let virt_cap_id = find_virtual_capture_endpoint_id();

                match self.run_session(
                    &mut engine,
                    &out_id,
                    virt_render_id.as_deref(),
                    virt_cap_id.as_deref(),
                    gen_at_start,
                ) {
                    Ok(()) => {}
                    Err(e) => {
                        self.running.store(false, Ordering::Relaxed);
                        *self.last_error.lock().unwrap() = Some(e);
                        thread::sleep(Duration::from_millis(600));
                    }
                }
            }
        }
    }

    unsafe fn run_session(
        &self,
        engine: &mut MasteringEngine,
        out_id: &str,
        virt_render_id: Option<&str>,
        virt_cap_id: Option<&str>,
        gen_at_start: u64,
    ) -> Result<(), String> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("IMMDeviceEnumerator failed: {e}"))?;

        let out_wide: Vec<u16> = out_id.encode_utf16().chain(std::iter::once(0)).collect();
        let out_dev: IMMDevice = enumerator
            .GetDevice(PCWSTR(out_wide.as_ptr()))
            .map_err(|e| format!("Не удалось открыть выходной динамик: {e}"))?;

        let out_client: IAudioClient = out_dev
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Out IAudioClient activate failed: {e}"))?;

        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: CHANNELS,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * (CHANNELS as u32) * 4,
            nBlockAlign: CHANNELS * 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };

        let out_flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        out_client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, out_flags, 300_000, 0, &fmt, None)
            .map_err(|e| format!("Out Initialize failed: {e}"))?;

        let out_buf_frames = out_client
            .GetBufferSize()
            .map_err(|e| format!("Out GetBufferSize failed: {e}"))? as usize;
        let out_render: IAudioRenderClient = out_client
            .GetService()
            .map_err(|e| format!("Out GetService(IAudioRenderClient) failed: {e}"))?;

        let out_vol: Option<IAudioEndpointVolume> = out_dev.Activate(CLSCTX_ALL, None).ok();

        // Capture directly from VB-CABLE's eCapture pin (`CABLE Output`), because
        // loopback on VB-CABLE's WaveRT eRender endpoint returns digital silence.
        struct LoopbackHandle {
            cap_client: IAudioClient,
            cap_service: IAudioCaptureClient,
            virt_vol: Option<IAudioEndpointVolume>,
        }

        let loopback = if let Some(cid) = virt_cap_id {
            let c_wide: Vec<u16> = cid.encode_utf16().chain(std::iter::once(0)).collect();
            if let Ok(c_dev) = enumerator.GetDevice(PCWSTR(c_wide.as_ptr())) {
                // Keep CABLE Output capture gain at 100% unmuted so system audio arrives cleanly.
                if let Ok(cap_vol) = c_dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let _ = cap_vol.SetMute(false, std::ptr::null());
                    let _ = cap_vol.SetMasterVolumeLevelScalar(1.0, std::ptr::null());
                }

                let cap_client: IAudioClient = c_dev
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("Cable Output Activate failed: {e}"))?;
                let cap_flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
                cap_client
                    .Initialize(AUDCLNT_SHAREMODE_SHARED, cap_flags, 300_000, 0, &fmt, None)
                    .map_err(|e| format!("Cable Output Init failed: {e}"))?;
                let cap_service: IAudioCaptureClient = cap_client
                    .GetService()
                    .map_err(|e| format!("Cable Output CaptureClient failed: {e}"))?;

                let virt_vol: Option<IAudioEndpointVolume> = virt_render_id.and_then(|vid| {
                    let v_wide: Vec<u16> = vid.encode_utf16().chain(std::iter::once(0)).collect();
                    enumerator
                        .GetDevice(PCWSTR(v_wide.as_ptr()))
                        .ok()
                        .and_then(|v_dev| v_dev.Activate(CLSCTX_ALL, None).ok())
                });

                cap_client
                    .Start()
                    .map_err(|e| format!("Cable Output Start failed: {e}"))?;

                Some(LoopbackHandle {
                    cap_client,
                    cap_service,
                    virt_vol,
                })
            } else {
                None
            }
        } else {
            None
        };

        out_client
            .Start()
            .map_err(|e| format!("Out Start failed: {e}"))?;

        self.running.store(true, Ordering::Relaxed);
        *self.last_error.lock().unwrap() = None;

        let mut ring_l: VecDeque<f32> = VecDeque::with_capacity(4096);
        let mut ring_r: VecDeque<f32> = VecDeque::with_capacity(4096);
        let mut scratch_in_l: Vec<f32> = vec![0.0; 2048];
        let mut scratch_in_r: Vec<f32> = vec![0.0; 2048];
        let mut scratch_out_l: Vec<f32> = vec![0.0; 2048];
        let mut scratch_out_r: Vec<f32> = vec![0.0; 2048];
        let mut test_runner = TestSynthRunner::new();

        let target_out_fill = (SAMPLE_RATE as usize * 20 / 1000).min(out_buf_frames.saturating_sub(64));
        const SILENCE_ECO_THRESHOLD: usize = (SAMPLE_RATE as usize * 600) / 1000;
        let mut silent_frames: usize = SILENCE_ECO_THRESHOLD;
        let mut last_vol_check = Instant::now();
        let mut last_virt_vol = -1.0_f32;
        let mut last_virt_mute = false;
        let mut last_virt_scan = Instant::now();

        loop {
            if self.restart_gen.load(Ordering::Acquire) != gen_at_start {
                break;
            }

            // Periodically check if VB-CABLE was newly installed while bridge was running in test-only mode
            if loopback.is_none() && last_virt_scan.elapsed() >= Duration::from_secs(2) {
                last_virt_scan = Instant::now();
                if find_virtual_capture_endpoint_id().is_some() {
                    break;
                }
            }

            if let Some(ref lb) = loopback {
                // Drain captured packets from CABLE Output (eCapture)
                loop {
                    let pkt_len = match lb.cap_service.GetNextPacketSize() {
                        Ok(n) => n,
                        Err(e) => return Err(format!("Loopback packet error: {e}")),
                    };
                    if pkt_len == 0 {
                        break;
                    }
                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut frames_avail: u32 = 0;
                    let mut flags: u32 = 0;
                    if lb
                        .cap_service
                        .GetBuffer(&mut data_ptr, &mut frames_avail, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let n = frames_avail as usize;
                    if n > 0 {
                        let is_silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                        if is_silent || data_ptr.is_null() {
                            for _ in 0..n {
                                ring_l.push_back(0.0);
                                ring_r.push_back(0.0);
                            }
                        } else {
                            let floats = std::slice::from_raw_parts(data_ptr as *const f32, n * 2);
                            for c in floats.chunks_exact(2) {
                                ring_l.push_back(c[0]);
                                ring_r.push_back(c[1]);
                            }
                        }
                    }
                    let _ = lb.cap_service.ReleaseBuffer(frames_avail);
                }

                // Cap ring latency at 36 ms to prevent clock-drift buildup
                let max_ring = (SAMPLE_RATE as usize * 36) / 1000;
                while ring_l.len() > max_ring {
                    ring_l.pop_front();
                    ring_r.pop_front();
                }

                // Mirror Windows Volume/Mute from Virtual Speaker to Physical EDIFIER Halo 2.0
                if last_vol_check.elapsed() >= Duration::from_millis(250) {
                    last_vol_check = Instant::now();
                    if let (Some(vv), Some(ov)) = (&lb.virt_vol, &out_vol) {
                        if let (Ok(v_scalar), Ok(v_mute)) =
                            (vv.GetMasterVolumeLevelScalar(), vv.GetMute())
                        {
                            let v_m = v_mute.as_bool();
                            if (v_scalar - last_virt_vol).abs() > 0.005 || v_m != last_virt_mute {
                                last_virt_vol = v_scalar;
                                last_virt_mute = v_m;
                                let _ = ov.SetMasterVolumeLevelScalar(v_scalar, std::ptr::null());
                                let _ = ov.SetMute(v_m, std::ptr::null());
                            }
                        }
                    }
                }
            }

            // Feed physical output
            let pad = out_client
                .GetCurrentPadding()
                .map_err(|e| format!("Out GetCurrentPadding failed: {e}"))? as usize;
            let to_write = target_out_fill.saturating_sub(pad);
            if to_write > 0 {
                let chunk = to_write.min(scratch_in_l.len());
                for i in 0..chunk {
                    scratch_in_l[i] = ring_l.pop_front().unwrap_or(0.0);
                    scratch_in_r[i] = ring_r.pop_front().unwrap_or(0.0);
                }

                // Built-in test signals injected pre-swap & pre-DSP so user hears exact routing + EQ!
                test_runner.mix_into(
                    &self.test_state,
                    &mut scratch_in_l[..chunk],
                    &mut scratch_in_r[..chunk],
                );

                let block_has_signal = scratch_in_l[..chunk]
                    .iter()
                    .zip(&scratch_in_r[..chunk])
                    .any(|(&l, &r)| l.abs() > 1e-6 || r.abs() > 1e-6);

                if block_has_signal {
                    silent_frames = 0;
                } else {
                    silent_frames = silent_frames.saturating_add(chunk);
                }

                if silent_frames >= SILENCE_ECO_THRESHOLD {
                    // Eco Silent Mode: zero CPU DSP work and emit silent WASAPI buffer flag
                    let out_ptr = out_render
                        .GetBuffer(chunk as u32)
                        .map_err(|e| format!("Out GetBuffer failed: {e}"))?;
                    std::ptr::write_bytes(out_ptr, 0, chunk * 8);
                    out_render
                        .ReleaseBuffer(chunk as u32, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)
                        .map_err(|e| format!("Out ReleaseBuffer failed: {e}"))?;

                    let layout = self.shm.layout();
                    layout.in_peak_l_bits.store(0, Ordering::Relaxed);
                    layout.in_peak_r_bits.store(0, Ordering::Relaxed);
                    layout.out_peak_l_bits.store(0, Ordering::Relaxed);
                    layout.out_peak_r_bits.store(0, Ordering::Relaxed);
                    layout.lufs_short_bits.store((-70.0_f32).to_bits(), Ordering::Relaxed);
                    layout.gr_low_db_bits.store(0, Ordering::Relaxed);
                    layout.gr_mid_db_bits.store(0, Ordering::Relaxed);
                    layout.gr_high_db_bits.store(0, Ordering::Relaxed);
                    layout.gr_limiter_db_bits.store(0, Ordering::Relaxed);
                    layout.dsp_heartbeat.fetch_add(1, Ordering::Release);
                } else {
                    // Instant Left <-> Right speaker orientation swap in RAM (0 ms, no Equalizer APO!)
                    if self.swap_lr.load(Ordering::Relaxed) {
                        scratch_in_l[..chunk].swap_with_slice(&mut scratch_in_r[..chunk]);
                    }

                    engine.process_block(
                        &scratch_in_l[..chunk],
                        &scratch_in_r[..chunk],
                        &mut scratch_out_l[..chunk],
                        &mut scratch_out_r[..chunk],
                        Some(self.shm.layout()),
                    );

                    let out_ptr = out_render
                        .GetBuffer(chunk as u32)
                        .map_err(|e| format!("Out GetBuffer failed: {e}"))?;
                    let out_slice = std::slice::from_raw_parts_mut(out_ptr as *mut f32, chunk * 2);
                    for i in 0..chunk {
                        out_slice[i * 2] = scratch_out_l[i];
                        out_slice[i * 2 + 1] = scratch_out_r[i];
                    }
                    out_render
                        .ReleaseBuffer(chunk as u32, 0)
                        .map_err(|e| format!("Out ReleaseBuffer failed: {e}"))?;
                }
            }

            thread::sleep(Duration::from_millis(
                if silent_frames >= SILENCE_ECO_THRESHOLD { 12 } else { 5 },
            ));
        }

        let _ = out_client.Stop();
        if let Some(lb) = loopback {
            let _ = lb.cap_client.Stop();
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn _keep_types_used(_p: DspParams) {}
