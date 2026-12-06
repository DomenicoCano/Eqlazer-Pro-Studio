use crate::audio_bridge::{
    enumerate_playback_endpoints, get_default_endpoint_id, read_registry_device_names_branch,
    set_default_audio_endpoint,
};
use eqlazer_common::mic::{
    builtin_mic_presets, MicParams, MicPreset, MIC_CONFIG_PATH, MIC_PRESETS_PATH,
};
use eqlazer_common::SHM_DIR;
use eqlazer_dsp::mic_dsp::{MicDspEngine, MicDspTelemetry, SoundpadFx};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;
use windows::core::{w, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    eCapture, eRender, IAudioCaptureClient, IAudioClient, IAudioClient3, IAudioRenderClient,
    IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, GetCurrentThread,
    SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_TIME_CRITICAL,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TARGET_SR: u32 = 48_000;
const HIFI_DOWNLOAD_URL: &str =
    "https://download.vb-audio.com/Download_CABLE/HiFiCableAsioBridgeSetup_v1007.zip";
const HIFI_PUBLIC_DIR: &str = r"C:\Users\Public\Eqlazer\drivers\hificable";
const HIFI_INSTALL_LOG: &str = r"C:\Users\Public\Eqlazer\hificable_install.log";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MicCaptureEndpoint {
    pub id: String,
    pub friendly_name: String,
    pub device_desc: String,
    pub display_name: String,
    pub is_default: bool,
    pub is_virtual: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MicStatus {
    pub hificable_installed: bool,
    pub hificable_is_default_mic: bool,
    pub bridge_running: bool,
    pub mic_enabled: bool,
    pub mic_mute: bool,
    pub monitor_enabled: bool,
    pub hotkeys_enabled: bool,
    pub input_mic_id: String,
    pub input_mic_name: String,
    pub virtual_render_id: String,
    pub virtual_capture_id: String,
    pub virtual_mic_name: String,
    pub monitor_device_id: String,
    pub physical_mics: Vec<MicCaptureEndpoint>,
    pub total_latency_ms: f32,
    pub custom_wav_name: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MicTelemetrySnapshot {
    pub in_peak_db: f32,
    pub out_peak_db: f32,
    pub gate_open: bool,
    pub limiter_gr_db: f32,
    pub phrase_recording: bool,
    pub phrase_playing: bool,
    pub phrase_duration_ms: u32,
    pub algo_latency_ms: f32,
    pub total_latency_ms: f32,
    pub bleep_active: bool,
    pub mic_mute: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MicBridgeConfig {
    input_mic_id: String,
    input_mic_name: String,
    monitor_device_id: String,
    monitor_enabled: bool,
    hotkeys_enabled: bool,
    custom_wav_path: Option<String>,
    params: MicParams,
}

impl Default for MicBridgeConfig {
    fn default() -> Self {
        Self {
            input_mic_id: String::new(),
            input_mic_name: "Не найден".to_string(),
            monitor_device_id: String::new(),
            monitor_enabled: false,
            hotkeys_enabled: false,
            custom_wav_path: None,
            params: MicParams::default(),
        }
    }
}

fn load_mic_config() -> MicBridgeConfig {
    if let Ok(raw) = fs::read_to_string(MIC_CONFIG_PATH) {
        if let Ok(mut cfg) = serde_json::from_str::<MicBridgeConfig>(&raw) {
            cfg.params = cfg.params.sanitized();
            return cfg;
        }
    }
    MicBridgeConfig::default()
}

fn save_mic_config(cfg: &MicBridgeConfig) -> Result<(), String> {
    if !Path::new(SHM_DIR).exists() {
        let _ = fs::create_dir_all(SHM_DIR);
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize mic config: {e}"))?;
    fs::write(MIC_CONFIG_PATH, json)
        .map_err(|e| format!("Failed to write {}: {e}", MIC_CONFIG_PATH))
}

fn is_virtual_mic_name(friendly: &str, desc: &str) -> bool {
    let combo = format!("{} {}", friendly, desc).to_lowercase();
    combo.contains("vb-audio") || combo.contains("hi-fi cable") || combo.contains("cable ")
}

pub fn enumerate_capture_endpoints() -> Vec<MicCaptureEndpoint> {
    let names = read_registry_device_names_branch("Capture");
    let default_id = get_default_endpoint_id(eCapture).unwrap_or_default();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let mut list = Vec::new();
        if let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        {
            if let Ok(col) = enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) {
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
                                .unwrap_or_else(|| ("Микрофон".to_string(), guid.clone()));
                            let display_name = format!("{} ({})", friendly_name, device_desc);
                            let is_default = id.eq_ignore_ascii_case(&default_id);
                            let is_virtual = is_virtual_mic_name(&friendly_name, &device_desc);
                            list.push(MicCaptureEndpoint {
                                id,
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
            b.is_default
                .cmp(&a.is_default)
                .then_with(|| a.display_name.cmp(&b.display_name))
        });
        list
    }
}

fn find_hifi_virtual_pair() -> Option<(String, String, String, bool)> {
    let renders = enumerate_playback_endpoints();
    let captures = enumerate_capture_endpoints();

    let v_ren = renders
        .iter()
        .find(|e| {
            let combo = format!("{} {}", e.friendly_name, e.device_desc).to_lowercase();
            combo.contains("hi-fi") && !combo.contains("16 ch")
        })
        .or_else(|| {
            renders.iter().find(|e| {
                let combo = format!("{} {}", e.friendly_name, e.device_desc).to_lowercase();
                e.is_virtual && combo.contains("hi-fi")
            })
        })?;

    let v_cap = captures.iter().find(|e| {
        let combo = format!("{} {}", e.friendly_name, e.device_desc).to_lowercase();
        combo.contains("hi-fi")
    })?;

    Some((
        v_ren.id.clone(),
        v_cap.id.clone(),
        v_cap.display_name.clone(),
        v_cap.is_default,
    ))
}

pub fn locate_hificable_setup() -> Option<PathBuf> {
    let mut dirs = vec![PathBuf::from(HIFI_PUBLIC_DIR)];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            dirs.push(dir.join("driver").join("hificable"));
            dirs.push(dir.join("hificable"));
            dirs.push(dir.join("..").join("driver").join("hificable"));
        }
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(profile).join("Downloads");
        dirs.push(dl.clone());
        dirs.push(dl.join("HiFiCableAsioBridgeSetup_v1007"));
        dirs.push(dl.join("hificable"));
    }
    for d in dirs {
        let p = d.join("HiFiCableAsioBridgeSetup.exe");
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn download_hificable_setup() -> Result<PathBuf, String> {
    if let Some(existing) = locate_hificable_setup() {
        return Ok(existing);
    }
    fs::create_dir_all(HIFI_PUBLIC_DIR)
        .map_err(|e| format!("Не удалось создать папку драйвера: {e}"))?;
    let zip_path = Path::new(HIFI_PUBLIC_DIR).join("HiFiCableAsioBridgeSetup_v1007.zip");
    let dl_status = Command::new("curl.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-sL", "--fail", HIFI_DOWNLOAD_URL, "-o"])
        .arg(&zip_path)
        .status()
        .map_err(|e| format!("Не удалось запустить загрузку Hi-Fi Cable: {e}"))?;
    if !dl_status.success() || !zip_path.exists() {
        return Err("Не удалось скачать VB-Audio Hi-Fi Cable с vb-audio.com (проверьте интернет или скачайте вручную)".into());
    }
    let ps = format!(
        "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
        zip_path.display().to_string().replace('\'', "''"),
        HIFI_PUBLIC_DIR.replace('\'', "''")
    );
    let ext = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status()
        .map_err(|e| format!("Ошибка распаковки Hi-Fi Cable: {e}"))?;
    if !ext.success() {
        return Err("Не удалось распаковать архив Hi-Fi Cable".into());
    }
    locate_hificable_setup().ok_or_else(|| "В архиве не найден HiFiCableAsioBridgeSetup.exe".into())
}

pub fn run_elevated_install_hificable() -> Result<(), String> {
    let setup = locate_hificable_setup()
        .ok_or_else(|| "Не найден HiFiCableAsioBridgeSetup.exe".to_string())?;
    let parent = setup.parent().unwrap_or_else(|| Path::new(HIFI_PUBLIC_DIR));

    // Try VB-Audio silent install flags first (`-i -h`), fallback to official GUI if needed
    let _ = Command::new(&setup)
        .current_dir(parent)
        .args(["-i", "-h"])
        .status();

    for _ in 0..20 {
        if find_hifi_virtual_pair().is_some() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(350));
    }

    let status = Command::new(&setup)
        .current_dir(parent)
        .status()
        .map_err(|e| format!("Не удалось запустить установщик Hi-Fi Cable: {e}"))?;
    if !status.success() {
        return Err("Установка Hi-Fi Cable завершилась с ошибкой".into());
    }
    Ok(())
}

pub fn load_mic_presets() -> Vec<MicPreset> {
    let mut all = builtin_mic_presets();
    if let Ok(raw) = fs::read_to_string(MIC_PRESETS_PATH) {
        if let Ok(custom) = serde_json::from_str::<Vec<MicPreset>>(&raw) {
            all.extend(custom);
        }
    }
    all
}

pub fn save_mic_preset(mut preset: MicPreset) -> Result<Vec<MicPreset>, String> {
    preset.builtin = false;
    preset.params = preset.params.sanitized();
    let mut custom: Vec<MicPreset> = fs::read_to_string(MIC_PRESETS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(slot) = custom.iter_mut().find(|p| p.id == preset.id) {
        *slot = preset;
    } else {
        custom.push(preset);
    }
    let json = serde_json::to_string_pretty(&custom)
        .map_err(|e| format!("Serialize mic preset failed: {e}"))?;
    fs::write(MIC_PRESETS_PATH, json).map_err(|e| format!("Write mic preset failed: {e}"))?;
    Ok(load_mic_presets())
}

pub fn delete_mic_preset(preset_id: &str) -> Result<Vec<MicPreset>, String> {
    let mut custom: Vec<MicPreset> = fs::read_to_string(MIC_PRESETS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    custom.retain(|p| p.id != preset_id);
    let json = serde_json::to_string_pretty(&custom)
        .map_err(|e| format!("Serialize mic preset failed: {e}"))?;
    fs::write(MIC_PRESETS_PATH, json).map_err(|e| format!("Write mic preset failed: {e}"))?;
    Ok(load_mic_presets())
}

fn decode_wav_to_48k_mono(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = fs::read(path).map_err(|e| format!("Не удалось прочитать WAV файл: {e}"))?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("Поддерживаются только стандартные несжатые .wav файлы (RIFF/WAVE)".into());
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 48000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let sz = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + sz).min(bytes.len());
        if id == b"fmt " && sz >= 16 {
            audio_format = u16::from_le_bytes(bytes[body_start..body_start + 2].try_into().unwrap());
            channels = u16::from_le_bytes(bytes[body_start + 2..body_start + 4].try_into().unwrap())
                .max(1);
            sample_rate = u32::from_le_bytes(bytes[body_start + 4..body_start + 8].try_into().unwrap())
                .max(8000);
            bits_per_sample =
                u16::from_le_bytes(bytes[body_start + 14..body_start + 16].try_into().unwrap());
            if audio_format == 0xFFFE && sz >= 40 {
                audio_format =
                    u16::from_le_bytes(bytes[body_start + 24..body_start + 26].try_into().unwrap());
            }
        } else if id == b"data" {
            data_slice = Some(&bytes[body_start..body_end]);
        }
        pos = body_start + sz + (sz & 1);
    }

    let raw = data_slice.ok_or_else(|| "В WAV файле отсутствует блок audio data".to_string())?;
    let ch = channels as usize;
    let bps = (bits_per_sample / 8).max(1) as usize;
    let frame_bytes = ch * bps;
    let n_frames = raw.len() / frame_bytes;
    if n_frames == 0 {
        return Err("WAV файл пустой".into());
    }

    let mut mono = Vec::with_capacity(n_frames.min(48000 * 15));
    for f in 0..n_frames {
        let mut sum = 0.0_f32;
        for c in 0..ch {
            let off = f * frame_bytes + c * bps;
            let sample = match (audio_format, bits_per_sample) {
                (3, 32) => f32::from_le_bytes(raw[off..off + 4].try_into().unwrap()),
                (1, 16) => i16::from_le_bytes(raw[off..off + 2].try_into().unwrap()) as f32 / 32768.0,
                (1, 24) => {
                    let b0 = raw[off] as i32;
                    let b1 = raw[off + 1] as i32;
                    let b2 = (raw[off + 2] as i8) as i32;
                    ((b2 << 16) | (b1 << 8) | b0) as f32 / 8388608.0
                }
                (1, 32) => {
                    i32::from_le_bytes(raw[off..off + 4].try_into().unwrap()) as f32 / 2147483648.0
                }
                (1, 8) => (raw[off] as f32 - 128.0) / 128.0,
                _ => return Err(format!("Неподдерживаемый формат WAV: fmt={audio_format}, {bits_per_sample}-bit")),
            };
            sum += sample;
        }
        mono.push(sum / ch as f32);
    }

    if sample_rate == TARGET_SR {
        return Ok(mono);
    }

    let out_len = ((mono.len() as f64) * (TARGET_SR as f64 / sample_rate as f64)).round() as usize;
    let mut resampled = Vec::with_capacity(out_len.min(48000 * 20));
    let step = sample_rate as f64 / TARGET_SR as f64;
    for i in 0..out_len.min(48000 * 20) {
        let src_pos = i as f64 * step;
        let idx = (src_pos as usize).min(mono.len() - 1);
        let next = (idx + 1).min(mono.len() - 1);
        let frac = (src_pos - idx as f64) as f32;
        resampled.push(mono[idx] * (1.0 - frac) + mono[next] * frac);
    }
    Ok(resampled)
}

pub fn pick_wav_file_dialog() -> Option<String> {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct OpenFileNameW {
        lStructSize: u32,
        hwndOwner: usize,
        hInstance: usize,
        lpstrFilter: *const u16,
        lpstrCustomFilter: *mut u16,
        nMaxCustFilter: u32,
        nFilterIndex: u32,
        lpstrFile: *mut u16,
        nMaxFile: u32,
        lpstrFileTitle: *mut u16,
        nMaxFileTitle: u32,
        lpstrInitialDir: *const u16,
        lpstrTitle: *const u16,
        Flags: u32,
        nFileOffset: u16,
        nFileExtension: u16,
        lpstrDefExt: *const u16,
        lCustData: usize,
        lpfnHook: usize,
        lpTemplateName: *const u16,
        pvReserved: *mut c_void,
        dwReserved: u32,
        FlagsEx: u32,
    }

    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    let filter: Vec<u16> = "WAV Audio (*.wav)\0*.wav\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Выберите .wav звук для микрофона\0".encode_utf16().collect();
    let mut buf = vec![0u16; 1024];

    let mut ofn = OpenFileNameW {
        lStructSize: std::mem::size_of::<OpenFileNameW>() as u32,
        hwndOwner: 0,
        hInstance: 0,
        lpstrFilter: filter.as_ptr(),
        lpstrCustomFilter: std::ptr::null_mut(),
        nMaxCustFilter: 0,
        nFilterIndex: 1,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrFileTitle: std::ptr::null_mut(),
        nMaxFileTitle: 0,
        lpstrInitialDir: std::ptr::null(),
        lpstrTitle: title.as_ptr(),
        Flags: 0x0000_0800 | 0x0000_1000 | 0x0008_0000 | 0x0000_0008, // PATHMUSTEXIST | FILEMUSTEXIST | EXPLORER | NOCHANGEDIR
        nFileOffset: 0,
        nFileExtension: 0,
        lpstrDefExt: std::ptr::null(),
        lCustData: 0,
        lpfnHook: 0,
        lpTemplateName: std::ptr::null(),
        pvReserved: std::ptr::null_mut(),
        dwReserved: 0,
        FlagsEx: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

#[derive(Default)]
struct SharedMicRuntime {
    params: Mutex<MicParams>,
    param_gen: AtomicU64,
    bleep: AtomicBool,
    soundpad_cmd: AtomicI32, // >0 => trigger enum, -1 => stop
    phrase_cmd: AtomicI32,   // 1=rec_start, 2=rec_stop, 3=play_rev, 4=play_fwd, 5=loop_rev, 6=stop
    phrase_speed_bits: AtomicU32,
    pending_wav: Mutex<Option<Vec<f32>>>,
    telemetry: Mutex<MicDspTelemetry>,
    latency_bits: AtomicU32,
}

pub struct MicBridgeController {
    config: Mutex<MicBridgeConfig>,
    runtime: Arc<SharedMicRuntime>,
    running: AtomicBool,
    restart_gen: AtomicU64,
    wake_pair: Arc<(Mutex<bool>, Condvar)>,
    last_error: Mutex<Option<String>>,
}

impl MicBridgeController {
    pub fn start() -> Arc<Self> {
        let mut cfg = load_mic_config();
        let mics = enumerate_capture_endpoints();
        let phys: Vec<&MicCaptureEndpoint> = mics.iter().filter(|m| !m.is_virtual).collect();
        if cfg.input_mic_id.is_empty() || !phys.iter().any(|m| m.id == cfg.input_mic_id) {
            if let Some(m) = phys
                .iter()
                .find(|m| m.is_default)
                .or_else(|| phys.first())
            {
                cfg.input_mic_id = m.id.clone();
                cfg.input_mic_name = m.display_name.clone();
                let _ = save_mic_config(&cfg);
            }
        }

        let initial_wav = cfg
            .custom_wav_path
            .as_ref()
            .and_then(|p| decode_wav_to_48k_mono(Path::new(p)).ok());

        let rt = Arc::new(SharedMicRuntime {
            params: Mutex::new(cfg.params),
            param_gen: AtomicU64::new(1),
            bleep: AtomicBool::new(false),
            soundpad_cmd: AtomicI32::new(0),
            phrase_cmd: AtomicI32::new(0),
            phrase_speed_bits: AtomicU32::new(1.0_f32.to_bits()),
            pending_wav: Mutex::new(initial_wav),
            telemetry: Mutex::new(MicDspTelemetry::default()),
            latency_bits: AtomicU32::new(0.0_f32.to_bits()),
        });

        let ctrl = Arc::new(Self {
            config: Mutex::new(cfg),
            runtime: rt,
            running: AtomicBool::new(false),
            restart_gen: AtomicU64::new(1),
            wake_pair: Arc::new((Mutex::new(false), Condvar::new())),
            last_error: Mutex::new(None),
        });

        let c_audio = ctrl.clone();
        thread::Builder::new()
            .name("eqlazer-mic-bridge".into())
            .spawn(move || c_audio.mic_loop())
            .expect("Failed to spawn mic WASAPI bridge");

        let c_keys = ctrl.clone();
        thread::Builder::new()
            .name("eqlazer-mic-hotkeys".into())
            .spawn(move || c_keys.hotkey_loop())
            .expect("Failed to spawn mic hotkey watcher");

        ctrl
    }

    fn hotkey_loop(&self) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        const VK_MENU: i32 = 0x12; // Alt
        const VK_M: i32 = 0x4D;
        const VK_B: i32 = 0x42;
        const VK_R: i32 = 0x52;

        let mut prev_m = false;
        let mut prev_b = false;
        let mut prev_r = false;
        let mut rec_active = false;

        loop {
            let enabled = self.config.lock().unwrap().hotkeys_enabled;
            if !enabled {
                if prev_b {
                    self.runtime.bleep.store(false, Ordering::Relaxed);
                    prev_b = false;
                }
                thread::sleep(Duration::from_millis(350));
                continue;
            }

            unsafe {
                let alt = (GetAsyncKeyState(VK_MENU) as u16 & 0x8000) != 0;
                let m = alt && (GetAsyncKeyState(VK_M) as u16 & 0x8000) != 0;
                let b = alt && (GetAsyncKeyState(VK_B) as u16 & 0x8000) != 0;
                let r = alt && (GetAsyncKeyState(VK_R) as u16 & 0x8000) != 0;

                if m && !prev_m {
                    let _ = self.toggle_mute();
                }
                if b != prev_b {
                    self.runtime.bleep.store(b, Ordering::Relaxed);
                }
                if r && !prev_r {
                    if !rec_active {
                        self.phrase_action("record_start", 1.0);
                        rec_active = true;
                    } else {
                        self.phrase_action("play_reverse", 1.0);
                        rec_active = false;
                    }
                }
                prev_m = m;
                prev_b = b;
                prev_r = r;
            }
            thread::sleep(Duration::from_millis(30));
        }
    }

    pub fn params(&self) -> MicParams {
        *self.runtime.params.lock().unwrap()
    }

    pub fn set_params(&self, p: MicParams) -> MicParams {
        let clean = p.sanitized();
        let old_enabled = self.runtime.params.lock().unwrap().mic_enabled;
        *self.runtime.params.lock().unwrap() = clean;
        self.runtime.param_gen.fetch_add(1, Ordering::Release);

        {
            let mut cfg = self.config.lock().unwrap();
            cfg.params = clean;
            let _ = save_mic_config(&cfg);
        }

        if clean.mic_enabled != old_enabled {
            self.restart_gen.fetch_add(1, Ordering::SeqCst);
            let (lock, cvar) = &*self.wake_pair;
            *lock.lock().unwrap() = true;
            cvar.notify_all();
        }
        clean
    }

    pub fn toggle_mute(&self) -> bool {
        let mut p = self.params();
        p.mic_mute = if p.mic_mute != 0 { 0 } else { 1 };
        self.set_params(p).mic_mute != 0
    }

    pub fn set_bleep(&self, active: bool) {
        self.runtime.bleep.store(active, Ordering::Relaxed);
    }

    pub fn trigger_soundpad(&self, fx_name: &str) {
        let code = match fx_name {
            "boom" => SoundpadFx::VineBoom as i32,
            "rimshot" => SoundpadFx::Rimshot as i32,
            "airhorn" => SoundpadFx::Airhorn as i32,
            "squelch" => SoundpadFx::RadioSquelch as i32,
            "ufo" => SoundpadFx::UfoLaser as i32,
            "custom" => SoundpadFx::CustomWav as i32,
            _ => -1,
        };
        self.runtime.soundpad_cmd.store(code, Ordering::Release);
    }

    pub fn phrase_action(&self, action: &str, speed: f32) {
        self.runtime
            .phrase_speed_bits
            .store(speed.clamp(0.5, 1.8).to_bits(), Ordering::Relaxed);
        let code = match action {
            "record_start" => 1,
            "record_stop" => 2,
            "play_reverse" => 3,
            "play_forward" => 4,
            "loop_reverse" => 5,
            _ => 6,
        };
        self.runtime.phrase_cmd.store(code, Ordering::Release);
    }

    pub fn pick_and_load_wav(&self) -> Result<Option<String>, String> {
        let Some(path_str) = pick_wav_file_dialog() else {
            return Ok(None);
        };
        let path = Path::new(&path_str);
        let samples = decode_wav_to_48k_mono(path)?;
        *self.runtime.pending_wav.lock().unwrap() = Some(samples);
        {
            let mut cfg = self.config.lock().unwrap();
            cfg.custom_wav_path = Some(path_str.clone());
            let _ = save_mic_config(&cfg);
        }
        Ok(path.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()))
    }

    pub fn set_routing(
        &self,
        input_mic_id: String,
        monitor_device_id: String,
        monitor_enabled: bool,
        hotkeys_enabled: bool,
    ) -> Result<MicStatus, String> {
        let mics = enumerate_capture_endpoints();
        let found = mics
            .iter()
            .find(|m| m.id == input_mic_id && !m.is_virtual)
            .ok_or_else(|| "Выбранный микрофон не найден".to_string())?;

        {
            let mut cfg = self.config.lock().unwrap();
            cfg.input_mic_id = found.id.clone();
            cfg.input_mic_name = found.display_name.clone();
            cfg.monitor_device_id = monitor_device_id;
            cfg.monitor_enabled = monitor_enabled;
            cfg.hotkeys_enabled = hotkeys_enabled;
            save_mic_config(&cfg)?;
        }

        self.restart_gen.fetch_add(1, Ordering::SeqCst);
        let (lock, cvar) = &*self.wake_pair;
        *lock.lock().unwrap() = true;
        cvar.notify_all();
        Ok(self.status())
    }

    pub fn install_and_activate_hificable(&self) -> Result<MicStatus, String> {
        let _setup = download_hificable_setup()?;
        let orig_render = get_default_endpoint_id(eRender);
        let _ = fs::remove_file(HIFI_INSTALL_LOG);

        let exe = std::env::current_exe().map_err(|e| format!("Cannot locate exe: {e}"))?;
        let exe_s = exe.to_string_lossy().replace('\'', "''");
        let ps_cmd = format!(
            "$p = Start-Process -FilePath '{}' -ArgumentList '--elevated-install-hificable' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            exe_s
        );
        let status = Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
            .status()
            .map_err(|e| format!("Не удалось запустить установщик Hi-Fi Cable: {e}"))?;

        let log_text = fs::read_to_string(HIFI_INSTALL_LOG).unwrap_or_default();
        if !status.success() {
            return Err(if !log_text.trim().is_empty() {
                format!("Ошибка установки драйвера: {}", log_text.trim())
            } else {
                "Установка виртуального микрофона отменена (UAC)".into()
            });
        }

        let mut pair = None;
        for _ in 0..25 {
            if let Some(p) = find_hifi_virtual_pair() {
                pair = Some(p);
                break;
            }
            thread::sleep(Duration::from_millis(320));
        }

        // Preserve speaker VB-CABLE routing intact!
        if let Some(ren_id) = orig_render {
            let _ = set_default_audio_endpoint(&ren_id);
        }

        if let Some((ref v_ren_id, ref v_cap_id, _, _)) = pair {
            ensure_endpoint_format_sr(v_ren_id, TARGET_SR);
            ensure_endpoint_format_sr(v_cap_id, TARGET_SR);
        } else {
            return Err("Драйвер Hi-Fi Cable установлен, но устройства ещё не появились (при первом запуске может потребоваться перезагрузка ПК).".into());
        }

        let mut p = self.params();
        p.mic_enabled = 1;
        self.set_params(p);
        Ok(self.status())
    }

    pub fn set_virtual_mic_default_os(&self, make_virtual_default: bool) -> Result<MicStatus, String> {
        if make_virtual_default {
            let (_, v_cap_id, _, _) = find_hifi_virtual_pair()
                .ok_or_else(|| "Виртуальный микрофон (Hi-Fi Cable) не установлен".to_string())?;
            set_default_audio_endpoint(&v_cap_id)?;
        } else {
            let cfg = self.config.lock().unwrap().clone();
            if !cfg.input_mic_id.is_empty() {
                set_default_audio_endpoint(&cfg.input_mic_id)?;
            } else if let Some(m) = enumerate_capture_endpoints()
                .into_iter()
                .find(|m| !m.is_virtual)
            {
                set_default_audio_endpoint(&m.id)?;
            }
        }
        Ok(self.status())
    }

    pub fn telemetry(&self) -> MicTelemetrySnapshot {
        let t = *self.runtime.telemetry.lock().unwrap();
        let total = f32::from_bits(self.runtime.latency_bits.load(Ordering::Relaxed));
        let p = self.params();
        MicTelemetrySnapshot {
            in_peak_db: t.in_peak_db,
            out_peak_db: t.out_peak_db,
            gate_open: t.gate_open,
            limiter_gr_db: t.limiter_gr_db,
            phrase_recording: t.phrase_recording,
            phrase_playing: t.phrase_playing,
            phrase_duration_ms: t.phrase_duration_ms,
            algo_latency_ms: t.algo_latency_ms,
            total_latency_ms: if total > 0.1 {
                total + t.algo_latency_ms
            } else {
                t.algo_latency_ms
            },
            bleep_active: self.runtime.bleep.load(Ordering::Relaxed),
            mic_mute: p.mic_mute != 0,
        }
    }

    pub fn status(&self) -> MicStatus {
        let mics = enumerate_capture_endpoints();
        let physical_mics: Vec<MicCaptureEndpoint> =
            mics.into_iter().filter(|m| !m.is_virtual).collect();
        let pair = find_hifi_virtual_pair();
        let cfg = self.config.lock().unwrap().clone();
        let err = self.last_error.lock().unwrap().clone();
        let total = f32::from_bits(self.runtime.latency_bits.load(Ordering::Relaxed));
        let algo = self.runtime.telemetry.lock().unwrap().algo_latency_ms;

        MicStatus {
            hificable_installed: pair.is_some(),
            hificable_is_default_mic: pair.as_ref().map(|p| p.3).unwrap_or(false),
            bridge_running: self.running.load(Ordering::Relaxed),
            mic_enabled: cfg.params.mic_enabled != 0,
            mic_mute: cfg.params.mic_mute != 0,
            monitor_enabled: cfg.monitor_enabled,
            hotkeys_enabled: cfg.hotkeys_enabled,
            input_mic_id: cfg.input_mic_id,
            input_mic_name: cfg.input_mic_name,
            virtual_render_id: pair.as_ref().map(|p| p.0.clone()).unwrap_or_default(),
            virtual_capture_id: pair.as_ref().map(|p| p.1.clone()).unwrap_or_default(),
            virtual_mic_name: pair
                .map(|p| p.2)
                .unwrap_or_else(|| "Hi-Fi Cable не установлен".to_string()),
            monitor_device_id: cfg.monitor_device_id,
            physical_mics,
            total_latency_ms: total + algo,
            custom_wav_name: cfg
                .custom_wav_path
                .and_then(|s| Path::new(&s).file_name().and_then(|n| n.to_str()).map(String::from)),
            last_error: err,
        }
    }

    fn mic_loop(&self) {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut task_idx: u32 = 0;
            let _mmcss_handle = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task_idx).ok();
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);

            let mut engine = MicDspEngine::new(TARGET_SR as f64);

            loop {
                let p = *self.runtime.params.lock().unwrap();
                if p.mic_enabled == 0 {
                    self.running.store(false, Ordering::Relaxed);
                    self.runtime.latency_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                    let (lock, cvar) = &*self.wake_pair;
                    let mut flag = lock.lock().unwrap();
                    while !*flag && self.runtime.params.lock().unwrap().mic_enabled == 0 {
                        flag = cvar.wait(flag).unwrap();
                    }
                    *flag = false;
                    continue;
                }

                let gen_at_start = self.restart_gen.load(Ordering::Acquire);
                let cfg = self.config.lock().unwrap().clone();
                let v_pair = find_hifi_virtual_pair();
                if let Some((ref v_ren_id, ref v_cap_id, _, _)) = v_pair {
                    ensure_endpoint_format_sr(v_ren_id, TARGET_SR);
                    ensure_endpoint_format_sr(v_cap_id, TARGET_SR);
                }
                let v_ren_id = v_pair.map(|p| p.0);

                if cfg.input_mic_id.is_empty() {
                    self.running.store(false, Ordering::Relaxed);
                    *self.last_error.lock().unwrap() = Some("Физический микрофон не найден".into());
                    thread::sleep(Duration::from_millis(700));
                    continue;
                }

                let mon_id = if cfg.monitor_enabled {
                    if !cfg.monitor_device_id.is_empty() {
                        Some(cfg.monitor_device_id.clone())
                    } else {
                        enumerate_playback_endpoints()
                            .into_iter()
                            .find(|e| !e.is_virtual)
                            .map(|e| e.id)
                    }
                } else {
                    None
                };

                match self.run_mic_session(
                    &mut engine,
                    &cfg.input_mic_id,
                    v_ren_id.as_deref(),
                    mon_id.as_deref(),
                    gen_at_start,
                ) {
                    Ok(()) => {}
                    Err(e) => {
                        self.running.store(false, Ordering::Relaxed);
                        *self.last_error.lock().unwrap() = Some(e);
                        thread::sleep(Duration::from_millis(650));
                    }
                }
            }

            #[allow(unreachable_code)]
            if let Some(h) = _mmcss_handle {
                let _ = AvRevertMmThreadCharacteristics(h);
            }
        }
    }

    unsafe fn run_mic_session(
        &self,
        engine: &mut MicDspEngine,
        mic_id: &str,
        virt_render_id: Option<&str>,
        monitor_id: Option<&str>,
        gen_at_start: u64,
    ) -> Result<(), String> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("IMMDeviceEnumerator failed: {e}"))?;

        let session_sr = virt_render_id
            .and_then(|vid| query_endpoint_mix_sr(&enumerator, vid))
            .unwrap_or(TARGET_SR)
            .max(8000);
        engine.set_sample_rate(session_sr as f64);
        engine.apply_params(*self.runtime.params.lock().unwrap());

        let mic_w: Vec<u16> = mic_id.encode_utf16().chain(std::iter::once(0)).collect();
        let mic_dev: IMMDevice = enumerator
            .GetDevice(PCWSTR(mic_w.as_ptr()))
            .map_err(|e| format!("Не удалось открыть микрофон: {e}"))?;

        let mut cap_native_sr = session_sr;
        let mut cap_native_ch = 1u16;
        let mut cap_native_bits = 32u16;
        let mut cap_native_float = true;
        let mut cap_period_ms = 10.0_f32;

        // Use ultra-low-latency IAudioClient3 ONLY when mic mix format natively matches session_sr
        // (avoids unfiltered linear decimation when e.g. USB mic runs at 192 kHz vs 48 kHz Hi-Fi Cable).
        let cap_client: IAudioClient = {
            let ac3_res: windows::core::Result<IAudioClient3> = mic_dev.Activate(CLSCTX_ALL, None);
            let mut init_ok: Option<IAudioClient> = None;

            if let Ok(ac3) = ac3_res {
                if let Ok(mix_ptr) = ac3.GetMixFormat() {
                    if !mix_ptr.is_null() {
                        let wf = &*mix_ptr;
                        let is_float = detect_is_float(mix_ptr);
                        let direct_fmt_ok = wf.nSamplesPerSec == session_sr
                            && ((is_float && wf.wBitsPerSample == 32)
                                || (!is_float && (wf.wBitsPerSample == 16 || wf.wBitsPerSample == 24 || wf.wBitsPerSample == 32)));
                        if direct_fmt_ok {
                            cap_native_sr = wf.nSamplesPerSec.max(8000);
                            cap_native_ch = wf.nChannels.max(1);
                            cap_native_bits = wf.wBitsPerSample;
                            cap_native_float = is_float;

                            let mut def_p = 0u32;
                            let mut fund_p = 0u32;
                            let mut min_p = 0u32;
                            let mut max_p = 0u32;
                            if ac3.GetSharedModeEnginePeriod(
                                mix_ptr,
                                &mut def_p,
                                &mut fund_p,
                                &mut min_p,
                                &mut max_p,
                            )
                            .is_ok()
                            {
                                let chosen = if min_p > 0 { min_p } else { def_p };
                                if chosen > 0
                                    && ac3
                                        .InitializeSharedAudioStream(
                                            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                                            chosen,
                                            mix_ptr,
                                            None,
                                        )
                                        .is_ok()
                                {
                                    cap_period_ms = (chosen as f32 * 1000.0) / cap_native_sr as f32;
                                    if let Ok(base) = ac3.cast::<IAudioClient>() {
                                        init_ok = Some(base);
                                    }
                                }
                            }
                        }
                        CoTaskMemFree(Some(mix_ptr as *const c_void));
                    }
                }
            }

            if let Some(c) = init_ok {
                c
            } else {
                let c: IAudioClient = mic_dev
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("Mic Activate failed: {e}"))?;
                let fmt_target = WAVEFORMATEX {
                    wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                    nChannels: 1,
                    nSamplesPerSec: session_sr,
                    nAvgBytesPerSec: session_sr * 4,
                    nBlockAlign: 4,
                    wBitsPerSample: 32,
                    cbSize: 0,
                };
                cap_native_sr = session_sr;
                cap_native_ch = 1;
                cap_native_bits = 32;
                cap_native_float = true;
                let mut def_hns = 100_000_i64;
                let mut min_hns = 0_i64;
                if c.GetDevicePeriod(Some(&mut def_hns), Some(&mut min_hns)).is_ok() && def_hns > 0 {
                    cap_period_ms = def_hns as f32 / 10_000.0;
                } else {
                    cap_period_ms = 10.0;
                }
                c.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    0,
                    0,
                    &fmt_target,
                    None,
                )
                .map_err(|e| format!("Mic Event Init failed: {e}"))?;
                c
            }
        };

        let cap_event: HANDLE = CreateEventW(None, false, false, PCWSTR::null())
            .map_err(|e| format!("CreateEventW failed: {e}"))?;
        if let Err(e) = cap_client.SetEventHandle(cap_event) {
            let _ = CloseHandle(cap_event);
            return Err(format!("SetEventHandle failed: {e}"));
        }

        let cap_service: IAudioCaptureClient = match cap_client.GetService() {
            Ok(s) => s,
            Err(e) => {
                let _ = CloseHandle(cap_event);
                return Err(format!("Mic CaptureClient failed: {e}"));
            }
        };

        let out_fmt = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: session_sr,
            nAvgBytesPerSec: session_sr * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let out_flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        let virt_prefill = ((session_sr as usize) * 10) / 1000;
        let mon_prefill = ((session_sr as usize) * 8) / 1000;
        let recovery_cushion = ((session_sr as usize) * 8) / 1000;
        let max_ring = ((session_sr as usize) * 45) / 1000;
        let keep_ring = ((session_sr as usize) * 15) / 1000;

        let mut virt_out = virt_render_id
            .and_then(|vid| open_render_target(&enumerator, vid, &out_fmt, out_flags, virt_prefill).ok());
        let mut mon_out = monitor_id
            .filter(|mid| virt_render_id != Some(*mid))
            .and_then(|mid| open_render_target(&enumerator, mid, &out_fmt, out_flags, mon_prefill).ok());

        if let Err(e) = cap_client.Start() {
            let _ = CloseHandle(cap_event);
            return Err(format!("Mic Start failed: {e}"));
        }

        // Total hardware+buffer latency: capture period + 10.0 ms anti-underrun render cushion
        let total_ms = cap_period_ms + if virt_out.is_some() { 10.0 } else { 0.0 };
        self.runtime
            .latency_bits
            .store(total_ms.to_bits(), Ordering::Relaxed);
        self.running.store(true, Ordering::Relaxed);
        *self.last_error.lock().unwrap() = None;

        let mut last_param_gen = 0u64;
        let mut mono_in: Vec<f32> = Vec::with_capacity(2048);
        let mut resampled: Vec<f32> = Vec::with_capacity(2048);
        let mut out_l: Vec<f32> = vec![0.0; 4096];
        let mut out_r: Vec<f32> = vec![0.0; 4096];
        let mut v_ring_l: VecDeque<f32> = VecDeque::with_capacity(2048);
        let mut v_ring_r: VecDeque<f32> = VecDeque::with_capacity(2048);
        let mut m_ring_l: VecDeque<f32> = VecDeque::with_capacity(2048);
        let mut m_ring_r: VecDeque<f32> = VecDeque::with_capacity(2048);
        let mut rs_phase = 0.0_f64;
        let mut last_rs_sample = 0.0_f32;

        loop {
            if self.restart_gen.load(Ordering::Acquire) != gen_at_start {
                break;
            }
            let p_gen = self.runtime.param_gen.load(Ordering::Acquire);
            if p_gen != last_param_gen {
                let p = *self.runtime.params.lock().unwrap();
                if p.mic_enabled == 0 {
                    break;
                }
                engine.apply_params(p);
                last_param_gen = p_gen;
            }

            engine.set_bleep(self.runtime.bleep.load(Ordering::Relaxed));

            let scmd = self.runtime.soundpad_cmd.swap(0, Ordering::AcqRel);
            if scmd > 0 {
                let fx = match scmd {
                    1 => SoundpadFx::VineBoom,
                    2 => SoundpadFx::Rimshot,
                    3 => SoundpadFx::Airhorn,
                    4 => SoundpadFx::RadioSquelch,
                    5 => SoundpadFx::UfoLaser,
                    _ => SoundpadFx::CustomWav,
                };
                engine.trigger_soundpad(fx);
            } else if scmd < 0 {
                engine.stop_soundpad();
            }

            let pcmd = self.runtime.phrase_cmd.swap(0, Ordering::AcqRel);
            if pcmd != 0 {
                let spd = f32::from_bits(self.runtime.phrase_speed_bits.load(Ordering::Relaxed)) as f64;
                match pcmd {
                    1 => engine.start_phrase_record(),
                    2 => engine.stop_phrase_record(),
                    3 => engine.play_phrase(true, false, spd),
                    4 => engine.play_phrase(false, false, spd),
                    5 => engine.play_phrase(true, true, spd),
                    _ => engine.stop_phrase(),
                }
            }

            if let Ok(mut pending) = self.runtime.pending_wav.try_lock() {
                if let Some(wav) = pending.take() {
                    engine.load_custom_wav(wav);
                }
            }

            // Wait synchronously on hardware audio packet event (ultra-low jitter, zero polling)
            let _ = WaitForSingleObject(cap_event, 15);
            if self.restart_gen.load(Ordering::Acquire) != gen_at_start {
                break;
            }

            mono_in.clear();
            loop {
                let pkt = match cap_service.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(e) => {
                        let _ = cap_client.Stop();
                        let _ = CloseHandle(cap_event);
                        return Err(format!("Mic packet error: {e}"));
                    }
                };
                if pkt == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut frames_avail = 0u32;
                let mut flags = 0u32;
                if cap_service
                    .GetBuffer(&mut data_ptr, &mut frames_avail, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                let n = frames_avail as usize;
                if n > 0 {
                    let silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();
                    if silent {
                        mono_in.resize(mono_in.len() + n, 0.0);
                    } else {
                        decode_capture_frames_mono(
                            data_ptr,
                            n,
                            cap_native_ch as usize,
                            cap_native_bits,
                            cap_native_float,
                            &mut mono_in,
                        );
                    }
                }
                let _ = cap_service.ReleaseBuffer(frames_avail);
            }

            if mono_in.is_empty() {
                continue;
            }

            let src_slice: &[f32] = if cap_native_sr == session_sr {
                &mono_in
            } else {
                resampled.clear();
                let step = cap_native_sr as f64 / session_sr as f64;
                for &cur in &mono_in {
                    while rs_phase < 1.0 {
                        let f = rs_phase as f32;
                        resampled.push(last_rs_sample * (1.0 - f) + cur * f);
                        rs_phase += step;
                    }
                    rs_phase -= 1.0;
                    last_rs_sample = cur;
                }
                &resampled
            };

            let n_proc = src_slice.len();
            if n_proc > out_l.len() {
                out_l.resize(n_proc, 0.0);
                out_r.resize(n_proc, 0.0);
            }

            let tel = engine.process_block(src_slice, &mut out_l[..n_proc], &mut out_r[..n_proc]);
            if let Ok(mut slot) = self.runtime.telemetry.try_lock() {
                *slot = tel;
            }

            for i in 0..n_proc {
                v_ring_l.push_back(out_l[i]);
                v_ring_r.push_back(out_r[i]);
                if mon_out.is_some() {
                    m_ring_l.push_back(out_l[i]);
                    m_ring_r.push_back(out_r[i]);
                }
            }

            // Anti-drift safeguard only if accumulated clock slip exceeds ~45 ms (never truncate normal 10 ms packets)
            if v_ring_l.len() > max_ring {
                let drop_n = v_ring_l.len() - keep_ring;
                v_ring_l.drain(..drop_n);
                v_ring_r.drain(..drop_n);
            }
            if m_ring_l.len() > max_ring {
                let drop_n = m_ring_l.len() - keep_ring;
                m_ring_l.drain(..drop_n);
                m_ring_r.drain(..drop_n);
            }

            if let Some(ref mut vout) = virt_out {
                feed_render_target(vout, &mut v_ring_l, &mut v_ring_r, recovery_cushion);
            }
            if let Some(ref mut mout) = mon_out {
                feed_render_target(mout, &mut m_ring_l, &mut m_ring_r, recovery_cushion);
            }
        }

        let _ = cap_client.Stop();
        if let Some(v) = virt_out {
            let _ = v.client.Stop();
        }
        if let Some(m) = mon_out {
            let _ = m.client.Stop();
        }
        let _ = CloseHandle(cap_event);
        Ok(())
    }
}

unsafe fn detect_is_float(mix_ptr: *const WAVEFORMATEX) -> bool {
    let wf = &*mix_ptr;
    if wf.wFormatTag == 3 {
        return true;
    }
    if wf.wFormatTag == 1 {
        return false;
    }
    if wf.wFormatTag == 0xFFFE && wf.cbSize >= 22 {
        let base = mix_ptr as *const u8;
        let sub_data1 = u32::from_le_bytes(*(base.add(24) as *const [u8; 4]));
        return sub_data1 == 3;
    }
    wf.wBitsPerSample == 32
}

unsafe fn decode_capture_frames_mono(
    ptr: *const u8,
    frames: usize,
    ch: usize,
    bits: u16,
    is_float: bool,
    dst: &mut Vec<f32>,
) {
    match (is_float, bits) {
        (true, 32) => {
            let s = std::slice::from_raw_parts(ptr as *const f32, frames * ch);
            for frame in s.chunks_exact(ch) {
                let mut sum = 0.0_f32;
                for &v in frame {
                    sum += v;
                }
                dst.push(sum / ch as f32);
            }
        }
        (false, 16) => {
            let s = std::slice::from_raw_parts(ptr as *const i16, frames * ch);
            for frame in s.chunks_exact(ch) {
                let mut sum = 0.0_f32;
                for &v in frame {
                    sum += (v as f32) / 32768.0;
                }
                dst.push(sum / ch as f32);
            }
        }
        (false, 32) => {
            let s = std::slice::from_raw_parts(ptr as *const i32, frames * ch);
            for frame in s.chunks_exact(ch) {
                let mut sum = 0.0_f32;
                for &v in frame {
                    sum += (v as f32) / 2147483648.0;
                }
                dst.push(sum / ch as f32);
            }
        }
        (false, 24) => {
            for f in 0..frames {
                let mut sum = 0.0_f32;
                for c in 0..ch {
                    let off = (f * ch + c) * 3;
                    let b0 = *ptr.add(off) as i32;
                    let b1 = *ptr.add(off + 1) as i32;
                    let b2 = (*ptr.add(off + 2) as i8) as i32;
                    sum += ((b2 << 16) | (b1 << 8) | b0) as f32 / 8388608.0;
                }
                dst.push(sum / ch as f32);
            }
        }
        _ => dst.resize(dst.len() + frames, 0.0),
    }
}

unsafe fn query_endpoint_mix_sr(enumerator: &IMMDeviceEnumerator, id: &str) -> Option<u32> {
    let w_id: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    let dev = enumerator.GetDevice(PCWSTR(w_id.as_ptr())).ok()?;
    let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).ok()?;
    let mix_ptr = client.GetMixFormat().ok()?;
    if mix_ptr.is_null() {
        return None;
    }
    let sr = (*mix_ptr).nSamplesPerSec;
    CoTaskMemFree(Some(mix_ptr as *const c_void));
    (sr >= 8000).then_some(sr)
}

fn ensure_endpoint_format_sr(device_id: &str, target_sr: u32) {
    if device_id.is_empty() {
        return;
    }
    let clsid_policy = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    let iid_policy = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    let wide_id: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        if let Ok(unk) = CoCreateInstance::<_, windows::core::IUnknown>(&clsid_policy, None, CLSCTX_ALL) {
            let mut policy_ptr: *mut c_void = std::ptr::null_mut();
            if unk.query(&iid_policy, &mut policy_ptr).is_ok() && !policy_ptr.is_null() {
                let vtbl = *(policy_ptr as *const *const usize);
                let release: extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vtbl.add(2));
                let get_dev_fmt: extern "system" fn(
                    *mut c_void,
                    PCWSTR,
                    i32,
                    *mut *mut WAVEFORMATEX,
                ) -> HRESULT = std::mem::transmute(*vtbl.add(4));
                let set_dev_fmt: extern "system" fn(
                    *mut c_void,
                    PCWSTR,
                    *const WAVEFORMATEX,
                    *mut WAVEFORMATEX,
                ) -> HRESULT = std::mem::transmute(*vtbl.add(6));

                let mut fmt_ptr: *mut WAVEFORMATEX = std::ptr::null_mut();
                if get_dev_fmt(policy_ptr, PCWSTR(wide_id.as_ptr()), 0, &mut fmt_ptr).is_ok()
                    && !fmt_ptr.is_null()
                {
                    let wf = std::ptr::read_unaligned(fmt_ptr);
                    if wf.nSamplesPerSec != target_sr {
                        let total_bytes = (std::mem::size_of::<WAVEFORMATEX>()
                            + wf.cbSize as usize)
                            .clamp(18, 256);
                        let mut buf = vec![0u8; total_bytes];
                        std::ptr::copy_nonoverlapping(
                            fmt_ptr as *const u8,
                            buf.as_mut_ptr(),
                            total_bytes,
                        );
                        let patched_ptr = buf.as_mut_ptr() as *mut WAVEFORMATEX;
                        let mut patched = std::ptr::read_unaligned(patched_ptr);
                        patched.nSamplesPerSec = target_sr;
                        patched.nAvgBytesPerSec = target_sr * (patched.nBlockAlign as u32);
                        std::ptr::write_unaligned(patched_ptr, patched);
                        let _ = set_dev_fmt(
                            policy_ptr,
                            PCWSTR(wide_id.as_ptr()),
                            patched_ptr as *const WAVEFORMATEX,
                            std::ptr::null_mut(),
                        );
                    }
                    CoTaskMemFree(Some(fmt_ptr as *const c_void));
                }
                release(policy_ptr);
            }
        }
        if did_init {
            CoUninitialize();
        }
    }
}

struct RenderTarget {
    client: IAudioClient,
    render: IAudioRenderClient,
    buf_frames: usize,
}

unsafe fn open_render_target(
    enumerator: &IMMDeviceEnumerator,
    id: &str,
    out_fmt: &WAVEFORMATEX,
    out_flags: u32,
    prefill_frames: usize,
) -> Result<RenderTarget, String> {
    let w_id: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    let dev = enumerator
        .GetDevice(PCWSTR(w_id.as_ptr()))
        .map_err(|e| format!("Render GetDevice failed: {e}"))?;
    let client: IAudioClient = dev
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| format!("Render Activate failed: {e}"))?;
    if client
        .Initialize(AUDCLNT_SHAREMODE_SHARED, out_flags, 350_000, 0, out_fmt, None)
        .is_err()
    {
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, out_flags, 500_000, 0, out_fmt, None)
            .map_err(|e| format!("Render Initialize failed: {e}"))?;
    }
    let buf_frames = client.GetBufferSize().unwrap_or(1680) as usize;
    let render: IAudioRenderClient = client
        .GetService()
        .map_err(|e| format!("Render GetService failed: {e}"))?;
    let pre = prefill_frames.min(buf_frames / 2);
    if pre > 0 {
        if render.GetBuffer(pre as u32).is_ok() {
            let _ = render.ReleaseBuffer(pre as u32, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
        }
    }
    client.Start().map_err(|e| format!("Render Start failed: {e}"))?;
    Ok(RenderTarget {
        client,
        render,
        buf_frames,
    })
}

unsafe fn feed_render_target(
    rt: &mut RenderTarget,
    ring_l: &mut VecDeque<f32>,
    ring_r: &mut VecDeque<f32>,
    recovery_cushion: usize,
) {
    let Ok(pad) = rt.client.GetCurrentPadding() else {
        return;
    };
    let mut max_room = rt.buf_frames.saturating_sub(pad as usize);
    let avail = ring_l.len().min(ring_r.len());
    if avail == 0 || max_room == 0 {
        return;
    }

    // If scheduler jitter drained the render buffer to zero, restore a small silent cushion first
    // so subsequent 10 ms USB capture wakeups don't keep oscillating against empty buffer boundaries.
    if pad == 0 {
        let pre = recovery_cushion.min(max_room.saturating_sub(avail));
        if pre > 0 && rt.render.GetBuffer(pre as u32).is_ok() {
            let _ = rt.render.ReleaseBuffer(pre as u32, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32);
            max_room = max_room.saturating_sub(pre);
        }
    }

    let write_n = avail.min(max_room);
    if write_n == 0 {
        return;
    }
    if let Ok(ptr) = rt.render.GetBuffer(write_n as u32) {
        let out_slice = std::slice::from_raw_parts_mut(ptr as *mut f32, write_n * 2);
        for i in 0..write_n {
            out_slice[i * 2] = ring_l.pop_front().unwrap_or(0.0);
            out_slice[i * 2 + 1] = ring_r.pop_front().unwrap_or(0.0);
        }
        let _ = rt.render.ReleaseBuffer(write_n as u32, 0);
    }
}
