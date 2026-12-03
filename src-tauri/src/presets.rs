use eqlazer_common::{
    presets::builtin_presets, AppAutoRule, StudioPreset, APP_RULES_PATH, USER_PRESETS_PATH,
};
use std::fs;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, MAX_PATH};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn load_all_presets() -> Vec<StudioPreset> {
    let mut all = builtin_presets();
    if let Ok(raw) = fs::read_to_string(USER_PRESETS_PATH) {
        if let Ok(custom) = serde_json::from_str::<Vec<StudioPreset>>(&raw) {
            all.extend(custom);
        }
    }
    all
}

pub fn save_user_preset(mut preset: StudioPreset) -> Result<Vec<StudioPreset>, String> {
    preset.builtin = false;
    let mut custom: Vec<StudioPreset> = fs::read_to_string(USER_PRESETS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    if let Some(slot) = custom.iter_mut().find(|p| p.id == preset.id) {
        *slot = preset;
    } else {
        custom.push(preset);
    }

    let json = serde_json::to_string_pretty(&custom)
        .map_err(|e| format!("Serialize preset failed: {e}"))?;
    fs::write(USER_PRESETS_PATH, json)
        .map_err(|e| format!("Write preset failed: {e}"))?;
    Ok(load_all_presets())
}

pub fn delete_user_preset(preset_id: &str) -> Result<Vec<StudioPreset>, String> {
    let mut custom: Vec<StudioPreset> = fs::read_to_string(USER_PRESETS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    custom.retain(|p| p.id != preset_id);
    let json = serde_json::to_string_pretty(&custom)
        .map_err(|e| format!("Serialize preset failed: {e}"))?;
    fs::write(USER_PRESETS_PATH, json)
        .map_err(|e| format!("Write preset failed: {e}"))?;
    Ok(load_all_presets())
}

pub fn load_app_rules() -> Vec<AppAutoRule> {
    if let Ok(raw) = fs::read_to_string(APP_RULES_PATH) {
        if let Ok(rules) = serde_json::from_str::<Vec<AppAutoRule>>(&raw) {
            return rules;
        }
    }
    vec![
        AppAutoRule {
            process_name: "vlc.exe".to_string(),
            preset_id: "imax-cinema-3d".to_string(),
            enabled: false,
        },
        AppAutoRule {
            process_name: "mpc-hc64.exe".to_string(),
            preset_id: "imax-cinema-3d".to_string(),
            enabled: false,
        },
        AppAutoRule {
            process_name: "cs2.exe".to_string(),
            preset_id: "gaming-radar".to_string(),
            enabled: false,
        },
    ]
}

pub fn save_app_rules(rules: &[AppAutoRule]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(rules)
        .map_err(|e| format!("Serialize app rules failed: {e}"))?;
    fs::write(APP_RULES_PATH, json)
        .map_err(|e| format!("Write app rules failed: {e}"))
}

pub fn get_foreground_process_name() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle.is_null() {
            return None;
        }
        let mut buf = [0u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc_handle);
        if ok == 0 || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
    }
}
