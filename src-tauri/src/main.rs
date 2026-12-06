#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analyzer;
mod audio_bridge;
mod autostart;
mod mic_bridge;
mod presets;

use analyzer::{compute_eq_curve, EqCurveResponse, SpectrumAnalyzer, TelemetrySnapshot};
use audio_bridge::{
    run_elevated_install_vcable, AudioBridgeController, BridgeStatus, TestMode,
};
use eqlazer_common::mic::{MicParams, MicPreset};
use eqlazer_common::{
    shm::ShmHandle, AppAutoRule, AppSettings, DspParams, StudioPreset, APP_SETTINGS_PATH,
};
use mic_bridge::{
    delete_mic_preset, load_mic_presets, run_elevated_install_hificable, save_mic_preset,
    MicBridgeController, MicStatus, MicTelemetrySnapshot,
};
use presets::{
    delete_user_preset, get_foreground_process_name, load_all_presets, load_app_rules,
    save_app_rules, save_user_preset,
};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder,
};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
};

static WINDOW_OPENING: AtomicBool = AtomicBool::new(false);

struct AppState {
    shm: Arc<ShmHandle>,
    bridge: Arc<AudioBridgeController>,
    mic: Arc<MicBridgeController>,
    analyzer: Mutex<SpectrumAnalyzer>,
    auto_profile_enabled: AtomicBool,
    last_auto_preset: Mutex<Option<String>>,
    quitting: AtomicBool,
    autostart_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
}

fn load_app_settings() -> AppSettings {
    fs::read_to_string(APP_SETTINGS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str::<AppSettings>(&s).ok())
        .unwrap_or_default()
}

fn save_app_settings(settings: &AppSettings) {
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(APP_SETTINGS_PATH, json);
    }
}

fn build_or_focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if WINDOW_OPENING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    let _res = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Eqlazer Pro Studio — Системный Мастеринг для EDIFIER Halo 2.0")
        .inner_size(1440.0, 900.0)
        .min_inner_size(1160.0, 740.0)
        .resizable(true)
        .center()
        .additional_browser_args("--disable-gpu --disable-gpu-compositing --renderer-process-limit=1")
        .build();

    WINDOW_OPENING.store(false, Ordering::SeqCst);
}

fn spawn_open_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    thread::spawn(move || {
        build_or_focus_main_window(&app);
    });
}

fn apply_auto_profile_tick(state: &AppState) -> Option<StudioPreset> {
    if !state.auto_profile_enabled.load(Ordering::Relaxed) {
        return None;
    }
    let proc_name = get_foreground_process_name()?;
    let rules = load_app_rules();
    let matched = rules
        .into_iter()
        .find(|r| r.enabled && r.process_name.eq_ignore_ascii_case(&proc_name))?;
    let mut last = state.last_auto_preset.lock().unwrap();
    if last.as_deref() == Some(&matched.preset_id) {
        return None;
    }
    let preset = load_all_presets()
        .into_iter()
        .find(|p| p.id == matched.preset_id)?;
    state.shm.layout().write_params(preset.params);
    *last = Some(preset.id.clone());
    Some(preset)
}

#[tauri::command]
fn get_dsp_params(state: State<AppState>) -> DspParams {
    state.shm.layout().read_params()
}

#[tauri::command]
fn set_dsp_params(state: State<AppState>, params: DspParams) -> DspParams {
    let clean = params.sanitized();
    state.shm.layout().write_params(clean);
    clean
}

#[tauri::command]
fn get_eq_curve(params: DspParams, sample_rate_hz: Option<f64>) -> EqCurveResponse {
    compute_eq_curve(&params, sample_rate_hz.unwrap_or(48000.0))
}

#[tauri::command]
fn get_realtime_telemetry(state: State<AppState>) -> TelemetrySnapshot {
    let mut analyzer = state.analyzer.lock().unwrap();
    analyzer.compute_telemetry(state.shm.layout())
}

#[tauri::command]
fn get_bridge_status(state: State<AppState>) -> BridgeStatus {
    state.bridge.status()
}

#[tauri::command]
fn set_bridge_routing(
    state: State<AppState>,
    output_device_id: String,
    swap_lr: bool,
) -> Result<BridgeStatus, String> {
    state.bridge.set_routing(output_device_id, swap_lr)
}

#[tauri::command]
fn install_and_activate_virtual_speaker(state: State<AppState>) -> Result<BridgeStatus, String> {
    state.bridge.install_and_activate_vcable()
}

#[tauri::command]
fn activate_virtual_speaker_default(state: State<AppState>) -> Result<BridgeStatus, String> {
    state.bridge.activate_virtual_default()
}

#[tauri::command]
fn trigger_test_signal(state: State<AppState>, mode: String) {
    let m = match mode.as_str() {
        "left" => TestMode::Left,
        "right" => TestMode::Right,
        "center" => TestMode::Center,
        "out_of_phase" => TestMode::OutOfPhase,
        "sweep" => TestMode::Sweep30To250,
        _ => TestMode::None,
    };
    state.bridge.trigger_test(m);
}

#[tauri::command]
fn get_autostart_enabled() -> bool {
    autostart::is_autostart_enabled()
}

#[tauri::command]
fn set_autostart_enabled_cmd(
    app: AppHandle,
    state: State<AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let actual = autostart::set_autostart_enabled(enabled)?;
    if let Some(ref item) = *state.autostart_item.lock().unwrap() {
        let _ = item.set_checked(actual);
    }
    let _ = app.emit("autostart-changed", actual);
    Ok(actual)
}

#[tauri::command]
fn minimize_to_tray(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(25));
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.destroy();
        }
    });
}

#[tauri::command]
fn quit_and_restore_audio(app: AppHandle, state: State<AppState>) {
    state.quitting.store(true, Ordering::SeqCst);
    state.bridge.restore_physical_default();
    if state.mic.status().hificable_is_default_mic {
        let _ = state.mic.set_virtual_mic_default_os(false);
    }
    app.exit(0);
}

#[tauri::command]
fn get_mic_status(state: State<AppState>) -> MicStatus {
    state.mic.status()
}

#[tauri::command]
fn get_mic_params(state: State<AppState>) -> MicParams {
    state.mic.params()
}

#[tauri::command]
fn set_mic_params(state: State<AppState>, params: MicParams) -> MicParams {
    state.mic.set_params(params)
}

#[tauri::command]
fn get_mic_telemetry(state: State<AppState>) -> MicTelemetrySnapshot {
    state.mic.telemetry()
}

#[tauri::command]
fn get_mic_presets() -> Vec<MicPreset> {
    load_mic_presets()
}

#[tauri::command]
fn save_mic_preset_cmd(preset: MicPreset) -> Result<Vec<MicPreset>, String> {
    save_mic_preset(preset)
}

#[tauri::command]
fn delete_mic_preset_cmd(preset_id: String) -> Result<Vec<MicPreset>, String> {
    delete_mic_preset(&preset_id)
}

#[tauri::command]
fn set_mic_routing(
    state: State<AppState>,
    input_mic_id: String,
    monitor_device_id: String,
    monitor_enabled: bool,
    hotkeys_enabled: bool,
) -> Result<MicStatus, String> {
    state
        .mic
        .set_routing(input_mic_id, monitor_device_id, monitor_enabled, hotkeys_enabled)
}

#[tauri::command]
fn install_virtual_mic_driver(state: State<AppState>) -> Result<MicStatus, String> {
    state.mic.install_and_activate_hificable()
}

#[tauri::command]
fn set_virtual_mic_default_os(
    state: State<AppState>,
    make_virtual_default: bool,
) -> Result<MicStatus, String> {
    state.mic.set_virtual_mic_default_os(make_virtual_default)
}

#[tauri::command]
fn set_mic_bleep(state: State<AppState>, active: bool) {
    state.mic.set_bleep(active);
}

#[tauri::command]
fn trigger_mic_soundpad(state: State<AppState>, fx_name: String) {
    state.mic.trigger_soundpad(&fx_name);
}

#[tauri::command]
fn pick_and_load_mic_wav(state: State<AppState>) -> Result<Option<String>, String> {
    state.mic.pick_and_load_wav()
}

#[tauri::command]
fn mic_phrase_action(state: State<AppState>, action: String, speed: f32) {
    state.mic.phrase_action(&action, speed);
}

#[tauri::command]
fn get_presets() -> Vec<StudioPreset> {
    load_all_presets()
}

#[tauri::command]
fn save_preset(preset: StudioPreset) -> Result<Vec<StudioPreset>, String> {
    save_user_preset(preset)
}

#[tauri::command]
fn delete_preset(preset_id: String) -> Result<Vec<StudioPreset>, String> {
    delete_user_preset(&preset_id)
}

#[tauri::command]
fn get_app_rules_cmd() -> Vec<AppAutoRule> {
    load_app_rules()
}

#[tauri::command]
fn save_app_rules_cmd(rules: Vec<AppAutoRule>) -> Result<(), String> {
    save_app_rules(&rules)
}

#[tauri::command]
fn get_auto_profile_enabled(state: State<AppState>) -> bool {
    state.auto_profile_enabled.load(Ordering::Relaxed)
}

#[tauri::command]
fn set_auto_profile_enabled(state: State<AppState>, enabled: bool) {
    state.auto_profile_enabled.store(enabled, Ordering::Relaxed);
    let mut settings = load_app_settings();
    settings.auto_profile_enabled = enabled;
    save_app_settings(&settings);
}

#[tauri::command]
fn poll_auto_profile(state: State<AppState>) -> Option<StudioPreset> {
    apply_auto_profile_tick(&state)
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1] == "--elevated-install-vcable" {
        match run_elevated_install_vcable() {
            Ok(()) => {
                let _ = std::fs::write(r"C:\Users\Public\Eqlazer\vcable_install.log", "OK");
                std::process::exit(0);
            }
            Err(e) => {
                let _ = std::fs::write(
                    r"C:\Users\Public\Eqlazer\vcable_install.log",
                    format!("ERR: {e}"),
                );
                std::process::exit(1);
            }
        }
    }
    if args.len() >= 2 && args[1] == "--elevated-install-hificable" {
        match run_elevated_install_hificable() {
            Ok(()) => {
                let _ = std::fs::write(r"C:\Users\Public\Eqlazer\hificable_install.log", "OK");
                std::process::exit(0);
            }
            Err(e) => {
                let _ = std::fs::write(
                    r"C:\Users\Public\Eqlazer\hificable_install.log",
                    format!("ERR: {e}"),
                );
                std::process::exit(1);
            }
        }
    }

    let start_minimized = args
        .iter()
        .any(|a| a == "--minimized" || a == "--autostart");

    // Single-instance guard so opening desktop shortcut reveals the running tray instance
    let mutex_name = to_wide_z(r"Local\EqlazerProStudioInstanceMutex");
    let event_name = to_wide_z(r"Local\EqlazerProStudioShowWindowEvent");
    let (_instance_mutex, show_event_usize) = unsafe {
        let mtx = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
        let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let ev = CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr());
        if already_exists {
            if !start_minimized && !ev.is_null() {
                SetEvent(ev);
            }
            std::process::exit(0);
        }
        (mtx as usize, ev as usize)
    };

    let settings = load_app_settings();
    let shm = Arc::new(ShmHandle::open_or_create(true).expect("Failed to open/create shared memory"));
    let bridge = AudioBridgeController::start(shm.clone());
    let mic = MicBridgeController::start();

    let app_state = AppState {
        shm,
        bridge,
        mic,
        analyzer: Mutex::new(SpectrumAnalyzer::new()),
        auto_profile_enabled: AtomicBool::new(settings.auto_profile_enabled),
        last_auto_preset: Mutex::new(None),
        quitting: AtomicBool::new(false),
        autostart_item: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(move |app| {
            autostart::sync_autostart_if_enabled();
            let autostart_checked = autostart::is_autostart_enabled();

            let show_item =
                MenuItem::with_id(app, "show", "Открыть Eqlazer Pro Studio", true, None::<&str>)?;
            let bypass_item = MenuItem::with_id(
                app,
                "toggle_bypass",
                "Вкл / Выкл обработку (A/B)",
                true,
                None::<&str>,
            )?;
            let mic_mute_item = MenuItem::with_id(
                app,
                "toggle_mic_mute",
                "Мут / Размут виртуального микрофона",
                true,
                None::<&str>,
            )?;
            let autostart_item = CheckMenuItem::with_id(
                app,
                "autostart",
                "Запускать вместе с Windows (тихо в трее)",
                true,
                autostart_checked,
                None::<&str>,
            )?;
            let quit_item = MenuItem::with_id(
                app,
                "quit",
                "Выход (вернуть звук напрямую на динамики)",
                true,
                None::<&str>,
            )?;

            {
                let st: State<AppState> = app.state();
                *st.autostart_item.lock().unwrap() = Some(autostart_item.clone());
            }

            let menu = Menu::with_items(
                app,
                &[
                    &show_item,
                    &bypass_item,
                    &mic_mute_item,
                    &autostart_item,
                    &quit_item,
                ],
            )?;

            if let Some(icon) = app.default_window_icon().cloned() {
                let _tray = TrayIconBuilder::new()
                    .icon(icon)
                    .tooltip("Eqlazer Pro Studio — Фоновый DSP (0% GPU)")
                    .menu(&menu)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            spawn_open_main_window(app.clone());
                        }
                        "toggle_bypass" => {
                            let st: State<AppState> = app.state();
                            let mut p = st.shm.layout().read_params();
                            p.master_enabled = if p.master_enabled != 0 { 0 } else { 1 };
                            st.shm.layout().write_params(p);
                        }
                        "toggle_mic_mute" => {
                            let st: State<AppState> = app.state();
                            let muted = st.mic.toggle_mute();
                            let _ = app.emit("mic-mute-changed", muted);
                        }
                        "autostart" => {
                            let st: State<AppState> = app.state();
                            let target = !autostart::is_autostart_enabled();
                            if let Ok(actual) = autostart::set_autostart_enabled(target) {
                                if let Some(ref item) = *st.autostart_item.lock().unwrap() {
                                    let _ = item.set_checked(actual);
                                }
                                let _ = app.emit("autostart-changed", actual);
                            }
                        }
                        "quit" => {
                            let st: State<AppState> = app.state();
                            st.quitting.store(true, Ordering::SeqCst);
                            st.bridge.restore_physical_default();
                            if st.mic.status().hificable_is_default_mic {
                                let _ = st.mic.set_virtual_mic_default_os(false);
                            }
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            spawn_open_main_window(tray.app_handle().clone());
                        }
                    })
                    .build(app)?;
            }

            // Native background auto-profile watcher (runs with zero WebView overhead)
            let app_auto = app.handle().clone();
            thread::Builder::new()
                .name("eqlazer-autoprofile".into())
                .spawn(move || loop {
                    thread::sleep(Duration::from_secs(2));
                    let st: State<AppState> = app_auto.state();
                    if st.quitting.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some(preset) = apply_auto_profile_tick(&st) {
                        if app_auto.get_webview_window("main").is_some() {
                            let _ = app_auto.emit("auto-preset-changed", preset);
                        }
                    }
                })
                .ok();

            // Wake-up listener for secondary instance clicks on desktop exe
            if show_event_usize != 0 {
                let app_wake = app.handle().clone();
                thread::Builder::new()
                    .name("eqlazer-wake-listener".into())
                    .spawn(move || unsafe {
                        let ev = show_event_usize as windows_sys::Win32::Foundation::HANDLE;
                        loop {
                            WaitForSingleObject(ev, INFINITE);
                            let st: State<AppState> = app_wake.state();
                            if st.quitting.load(Ordering::Relaxed) {
                                break;
                            }
                            spawn_open_main_window(app_wake.clone());
                        }
                    })
                    .ok();
            }

            if !start_minimized {
                build_or_focus_main_window(app.handle());
            }

            if std::env::var("EQLAZER_SCREENSHOT_TOUR").as_deref() == Ok("1") {
                let app_tour = app.handle().clone();
                thread::spawn(move || {
                    let st: State<AppState> = app_tour.state();
                    thread::sleep(Duration::from_millis(2400));
                    st.bridge.trigger_test(TestMode::Center);
                    let _ = app_tour.emit("demo-view", "eq_bass");

                    thread::sleep(Duration::from_millis(3600));
                    let _ = app_tour.emit("demo-view", "routing");

                    thread::sleep(Duration::from_millis(3500));
                    st.bridge.trigger_test(TestMode::Center);
                    let _ = app_tour.emit("demo-view", "space_graphic");

                    thread::sleep(Duration::from_millis(2500));
                    st.bridge.trigger_test(TestMode::None);
                });
            }
            if std::env::var("EQLAZER_SCREENSHOT_MIC").as_deref() == Ok("1") {
                let app_mic = app.handle().clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(2200));
                    let _ = app_mic.emit("demo-view", "mic_studio");
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dsp_params,
            set_dsp_params,
            get_eq_curve,
            get_realtime_telemetry,
            get_bridge_status,
            set_bridge_routing,
            install_and_activate_virtual_speaker,
            activate_virtual_speaker_default,
            trigger_test_signal,
            get_autostart_enabled,
            set_autostart_enabled_cmd,
            minimize_to_tray,
            quit_and_restore_audio,
            get_presets,
            save_preset,
            delete_preset,
            get_app_rules_cmd,
            save_app_rules_cmd,
            get_auto_profile_enabled,
            set_auto_profile_enabled,
            poll_auto_profile,
            get_mic_status,
            get_mic_params,
            set_mic_params,
            get_mic_telemetry,
            get_mic_presets,
            save_mic_preset_cmd,
            delete_mic_preset_cmd,
            set_mic_routing,
            install_virtual_mic_driver,
            set_virtual_mic_default_os,
            set_mic_bleep,
            trigger_mic_soundpad,
            pick_and_load_mic_wav,
            mic_phrase_action,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Eqlazer Pro Studio");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { code, api, .. } = event {
            let st: State<AppState> = app.state();
            if code.is_none() && !st.quitting.load(Ordering::SeqCst) {
                // Keep WASAPI bridge & tray alive after WebView2 window unloads
                api.prevent_exit();
            }
        }
    });
}
