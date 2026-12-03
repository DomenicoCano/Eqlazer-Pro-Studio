use std::path::PathBuf;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const RUN_REG_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE_NAME: &str = "EqlazerProStudio";

fn preferred_autostart_exe_path() -> Result<PathBuf, String> {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let desktop_exe = PathBuf::from(profile)
            .join("Desktop")
            .join("Eqlazer Pro Studio.exe");
        if desktop_exe.exists() {
            return Ok(desktop_exe);
        }
    }
    std::env::current_exe().map_err(|e| format!("Не удалось определить путь к .exe: {e}"))
}

fn build_autostart_command() -> Result<String, String> {
    let exe_path = preferred_autostart_exe_path()?;
    Ok(format!("\"{}\" --minimized", exe_path.display()))
}

pub fn is_autostart_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run_key) = hkcu.open_subkey_with_flags(RUN_REG_PATH, KEY_READ) else {
        return false;
    };
    run_key
        .get_value::<String, _>(RUN_VALUE_NAME)
        .map(|val| !val.trim().is_empty())
        .unwrap_or(false)
}

pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (run_key, _) = hkcu
        .create_subkey_with_flags(RUN_REG_PATH, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("Не удалось открыть ветку автозагрузки реестра: {e}"))?;

    if enabled {
        let cmd = build_autostart_command()?;
        run_key
            .set_value(RUN_VALUE_NAME, &cmd)
            .map_err(|e| format!("Не удалось записать ключ автозагрузки: {e}"))?;
        Ok(true)
    } else {
        match run_key.delete_value(RUN_VALUE_NAME) {
            Ok(()) => Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("Не удалось удалить ключ автозагрузки: {e}")),
        }
    }
}

pub fn sync_autostart_if_enabled() {
    if !is_autostart_enabled() {
        return;
    }
    if let Ok(cmd) = build_autostart_command() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey_with_flags(RUN_REG_PATH, KEY_READ | KEY_WRITE) {
            let current: Result<String, _> = run_key.get_value(RUN_VALUE_NAME);
            if current.ok().as_deref() != Some(cmd.as_str()) {
                let _ = run_key.set_value(RUN_VALUE_NAME, &cmd);
            }
        }
    }
}
