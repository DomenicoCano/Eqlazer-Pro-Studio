import React, { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AppAutoRule,
  BridgeStatus,
  DspParams,
  EqCurveResponse,
  MicParams,
  MicPreset,
  MicStatus,
  MicTelemetrySnapshot,
  StudioPreset,
  TelemetrySnapshot,
} from "./types";
import { MacroSweetenerBar } from "./components/MacroSweetenerBar";
import { SpectrumEqCanvas } from "./components/SpectrumEqCanvas";
import { MetersSidebar } from "./components/MetersSidebar";
import { StudioModulesRack } from "./components/StudioModulesRack";
import { MicrophoneStudioView } from "./components/MicrophoneStudioView";
import {
  AlertTriangle,
  AudioWaveform,
  CheckCircle2,
  Mic,
  Minimize2,
  Power,
  Rocket,
  Save,
  Speaker,
} from "lucide-react";

export const App: React.FC = () => {
  const [appMode, setAppMode] = useState<"speakers" | "mic">("speakers");
  const [params, setParams] = useState<DspParams | null>(null);
  const [presets, setPresets] = useState<StudioPreset[]>([]);
  const [selectedPresetId, setSelectedPresetId] = useState<string>("edifier-halo-juicy");
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);
  const [eqCurve, setEqCurve] = useState<EqCurveResponse | null>(null);
  const [bridge, setBridge] = useState<BridgeStatus | null>(null);
  const [appRules, setAppRules] = useState<AppAutoRule[]>([]);
  const [autoProfileEnabled, setAutoProfileEnabled] = useState(false);
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [micParams, setMicParams] = useState<MicParams | null>(null);
  const [micPresets, setMicPresets] = useState<MicPreset[]>([]);
  const [selectedMicPresetId, setSelectedMicPresetId] = useState<string>("radio-host");
  const [micStatus, setMicStatus] = useState<MicStatus | null>(null);
  const [micTelemetry, setMicTelemetry] = useState<MicTelemetrySnapshot | null>(null);
  const [pageHidden, setPageHidden] = useState<boolean>(() => document.hidden);
  const [activeTab, setActiveTab] = useState<
    "devices" | "bass_clarity" | "space" | "dynamics" | "autorules"
  >("devices");
  const [forceGraphic, setForceGraphic] = useState<boolean | undefined>(undefined);
  const [installBusy, setInstallBusy] = useState(false);
  const [statusToast, setStatusToast] = useState<string | null>(null);
  const [demoMode, setDemoMode] = useState(false);

  const pushToast = (msg: string) => {
    setStatusToast(msg);
    window.setTimeout(() => setStatusToast(null), 3500);
  };

  useEffect(() => {
    (async () => {
      try {
        const [p, pr, b, rules, autoStart, autoProf, mp, mpr, mst] = await Promise.all([
          invoke<DspParams>("get_dsp_params"),
          invoke<StudioPreset[]>("get_presets"),
          invoke<BridgeStatus>("get_bridge_status"),
          invoke<AppAutoRule[]>("get_app_rules_cmd"),
          invoke<boolean>("get_autostart_enabled"),
          invoke<boolean>("get_auto_profile_enabled"),
          invoke<MicParams>("get_mic_params"),
          invoke<MicPreset[]>("get_mic_presets"),
          invoke<MicStatus>("get_mic_status"),
        ]);
        setParams(p);
        setPresets(pr);
        setBridge(b);
        setAppRules(rules);
        setAutostartEnabled(autoStart);
        setAutoProfileEnabled(autoProf);
        setMicParams(mp);
        setMicPresets(mpr);
        setMicStatus(mst);
        if (b.vcable_installed && b.vcable_is_default_output) {
          setActiveTab("bass_clarity");
        }
      } catch (err) {
        console.error("Init error:", err);
      }
    })();

    const onVisChange = () => setPageHidden(document.hidden);
    document.addEventListener("visibilitychange", onVisChange);

    const unlistenAutostart = listen<boolean>("autostart-changed", (ev) => {
      setAutostartEnabled(ev.payload);
    });
    const unlistenMicMute = listen<boolean>("mic-mute-changed", (ev) => {
      setMicParams((prev) => (prev ? { ...prev, mic_mute: ev.payload ? 1 : 0 } : prev));
    });
    const unlistenPreset = listen<StudioPreset>("auto-preset-changed", (ev) => {
      setParams(ev.payload.params);
      setSelectedPresetId(ev.payload.id);
      pushToast(`Авто-профиль: ${ev.payload.name}`);
    });
    const unlistenDemo = listen<string>("demo-view", (ev) => {
      if (ev.payload === "eq_bass") {
        setActiveTab("bass_clarity");
        setForceGraphic(false);
      } else if (ev.payload === "routing") {
        setActiveTab("devices");
        setForceGraphic(false);
      } else if (ev.payload === "space_graphic") {
        setActiveTab("space");
        setForceGraphic(true);
      } else if (ev.payload === "mic_studio") {
        setDemoMode(true);
        setAppMode("mic");
        setMicStatus({
          hificable_installed: true,
          hificable_is_default_mic: false,
          bridge_running: true,
          mic_enabled: true,
          mic_mute: false,
          monitor_enabled: false,
          hotkeys_enabled: true,
          input_mic_id: "demo-mic",
          input_mic_name: "USB Студийный Микрофон (пример)",
          virtual_render_id: "demo-vren",
          virtual_capture_id: "demo-vcap",
          virtual_mic_name: "Hi-Fi Cable Output (VB-Audio Hi-Fi Cable)",
          monitor_device_id: "",
          physical_mics: [
            {
              id: "demo-mic",
              friendly_name: "USB Студийный Микрофон",
              device_desc: "пример",
              display_name: "USB Студийный Микрофон (пример)",
              is_default: false,
              is_virtual: false,
            },
          ],
          total_latency_ms: 19.8,
          custom_wav_name: null,
          last_error: null,
        });
        setMicTelemetry({
          in_peak_db: -11.4,
          out_peak_db: -4.2,
          gate_open: true,
          limiter_gr_db: 1.8,
          phrase_recording: false,
          phrase_playing: false,
          phrase_duration_ms: 2450,
          algo_latency_ms: 0.0,
          total_latency_ms: 19.8,
          bleep_active: false,
          mic_mute: false,
        });
      }
    });

    return () => {
      document.removeEventListener("visibilitychange", onVisChange);
      void unlistenAutostart.then((fn) => fn());
      void unlistenMicMute.then((fn) => fn());
      void unlistenPreset.then((fn) => fn());
      void unlistenDemo.then((fn) => fn());
    };
  }, []);

  const updateParams = useCallback((next: DspParams) => {
    setParams(next);
    void invoke<DspParams>("set_dsp_params", { params: next });
  }, []);

  const updateMicParams = useCallback((next: MicParams) => {
    setMicParams(next);
    void invoke<MicParams>("set_mic_params", { params: next });
  }, []);

  useEffect(() => {
    if (!params) return;
    void invoke<EqCurveResponse>("get_eq_curve", {
      params,
      sampleRateHz: telemetry?.sample_rate_hz || 48000,
    }).then(setEqCurve);
  }, [params, telemetry?.sample_rate_hz]);

  // Adaptive Eco Telemetry Loop: pauses completely when minimized, 20 FPS on audio, 4 FPS in silence
  useEffect(() => {
    if (pageHidden || appMode !== "speakers") return;
    let alive = true;
    let timerId = 0;
    let settledSilence = false;

    const tick = async () => {
      if (!alive) return;
      let delayMs = 250;
      try {
        const snap = await invoke<TelemetrySnapshot>("get_realtime_telemetry");
        if (!alive) return;
        const hasAudio =
          snap.in_peak_l_db > -82 ||
          snap.in_peak_r_db > -82 ||
          snap.out_peak_l_db > -82 ||
          snap.out_peak_r_db > -82;
        const allFlat =
          !hasAudio &&
          snap.post_spectrum_db.every((v) => v <= -88.5) &&
          snap.pre_spectrum_db.every((v) => v <= -88.5);

        if (hasAudio || !allFlat) {
          settledSilence = false;
          setTelemetry(snap);
          delayMs = hasAudio ? 50 : 90;
        } else if (!settledSilence) {
          settledSilence = true;
          setTelemetry(snap);
          delayMs = 250;
        } else {
          delayMs = 250;
        }
      } catch {
        delayMs = 500;
      }
      if (alive) {
        timerId = window.setTimeout(tick, delayMs);
      }
    };

    timerId = window.setTimeout(tick, 30);
    return () => {
      alive = false;
      window.clearTimeout(timerId);
    };
  }, [pageHidden, appMode]);

  useEffect(() => {
    if (pageHidden || appMode !== "mic" || demoMode) return;
    let alive = true;
    const pollTel = window.setInterval(async () => {
      if (!alive) return;
      try {
        const t = await invoke<MicTelemetrySnapshot>("get_mic_telemetry");
        if (alive) setMicTelemetry(t);
      } catch {
        // ignore
      }
    }, 55);
    const pollSt = window.setInterval(async () => {
      if (!alive) return;
      try {
        const st = await invoke<MicStatus>("get_mic_status");
        if (alive) setMicStatus(st);
      } catch {
        // ignore
      }
    }, 2500);
    return () => {
      alive = false;
      window.clearInterval(pollTel);
      window.clearInterval(pollSt);
    };
  }, [pageHidden, appMode, demoMode]);

  // Only poll COM/registry device status when Devices tab is open or sweep test is running
  useEffect(() => {
    if (pageHidden) return;
    const sweepActive = (bridge?.current_sweep_hz ?? 0) > 0;
    if (activeTab !== "devices" && !sweepActive) return;

    const intervalMs = sweepActive ? 120 : 3000;
    const id = window.setInterval(async () => {
      try {
        const b = await invoke<BridgeStatus>("get_bridge_status");
        setBridge(b);
      } catch {
        // ignore
      }
    }, intervalMs);
    return () => window.clearInterval(id);
  }, [pageHidden, activeTab, bridge?.current_sweep_hz]);

  const handleToggleAutostart = async (enabled: boolean) => {
    try {
      const actual = await invoke<boolean>("set_autostart_enabled_cmd", { enabled });
      setAutostartEnabled(actual);
      pushToast(
        actual
          ? "Автозапуск с Windows включён (тихий старт в трее, 0% GPU)"
          : "Автозапуск с Windows отключён"
      );
    } catch (e) {
      pushToast(`Ошибка автозапуска: ${String(e)}`);
    }
  };

  const handlePresetChange = (id: string) => {
    const found = presets.find((p) => p.id === id);
    if (!found) return;
    setSelectedPresetId(id);
    updateParams(found.params);
    pushToast(`Применён пресет: ${found.name}`);
  };

  const handleSaveCustomPreset = async () => {
    if (!params) return;
    const name = window.prompt("Название вашего нового пресета:", "Мой звук EDIFIER Halo 2.0");
    if (!name || !name.trim()) return;
    const id = `custom-${Date.now()}`;
    const nextList = await invoke<StudioPreset[]>("save_preset", {
      preset: {
        id,
        name: name.trim(),
        description: "Пользовательский профиль",
        category: "Мои пресеты",
        builtin: false,
        params,
      },
    });
    setPresets(nextList);
    setSelectedPresetId(id);
    pushToast(`Пресет «${name.trim()}» сохранён`);
  };

  const handleSetRouting = async (outputDeviceId: string, swapLr: boolean) => {
    try {
      const next = await invoke<BridgeStatus>("set_bridge_routing", {
        outputDeviceId,
        swapLr,
      });
      setBridge(next);
      pushToast(
        `${next.output_device_name}: ${swapLr ? "Стерео развёрнуто L↔R" : "Обычное стерео"}`
      );
    } catch (e) {
      pushToast(`Ошибка маршрутизации: ${String(e)}`);
    }
  };

  const handleInstallVirtualSpeaker = async () => {
    setInstallBusy(true);
    try {
      const next = await invoke<BridgeStatus>("install_and_activate_virtual_speaker");
      setBridge(next);
      pushToast("Виртуальный динамик установлен и подключён к вашим мониторам!");
    } catch (e) {
      pushToast(`${String(e)}`);
    } finally {
      setInstallBusy(false);
    }
  };

  const handleActivateVirtualDefault = async () => {
    try {
      const next = await invoke<BridgeStatus>("activate_virtual_speaker_default");
      setBridge(next);
      pushToast("Перехват системного звука включён!");
    } catch (e) {
      pushToast(`${String(e)}`);
    }
  };

  if (!params) {
    return (
      <div
        style={{
          display: "flex",
          height: "100%",
          alignItems: "center",
          justifyContent: "center",
          color: "#94a3b8",
        }}
      >
        Загрузка звукового ядра Eqlazer Pro Studio...
      </div>
    );
  }

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        height: "100vh",
        padding: 12,
        gap: 10,
        background:
          "radial-gradient(circle at 18% 0%, rgba(14,116,144,0.16), transparent 45%), #07090f",
      }}
    >
      {/* Top Header */}
      <header
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 12,
          padding: "8px 14px",
          background: "rgba(15,23,42,0.88)",
          border: "1px solid rgba(148,163,184,0.16)",
          borderRadius: 13,
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
          <div
            style={{
              width: 34,
              height: 34,
              borderRadius: 10,
              background: "linear-gradient(135deg, #06b6d4, #a855f7)",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              boxShadow: "0 0 14px rgba(34,211,238,0.4)",
            }}
          >
            <AudioWaveform size={20} color="#05070c" />
          </div>
          <div>
            <div
              style={{
                fontSize: 15,
                fontWeight: 800,
                letterSpacing: "-0.01em",
                color: "#f8fafc",
              }}
            >
              EQLAZER PRO STUDIO
            </div>
            <div
              style={{
                fontSize: 11,
                color: "#94a3b8",
                display: "flex",
                alignItems: "center",
                gap: 6,
              }}
            >
              <Speaker size={12} color="#22d3ee" />
              <span>Выход: {bridge?.output_device_name || "EDIFIER Halo 2.0"}</span>
              {bridge?.swap_lr && (
                <span style={{ color: "#67e8f9", fontWeight: 600 }}>• Стерео L↔R: ВКЛ</span>
              )}
            </div>
          </div>

          {/* Primary Studio Switcher: Speakers Mastering <-> Microphone Voice FX */}
          <div
            style={{
              display: "flex",
              gap: 4,
              padding: 3,
              borderRadius: 11,
              background: "rgba(9,13,22,0.85)",
              border: "1px solid rgba(148,163,184,0.18)",
              marginLeft: 6,
            }}
          >
            <button
              onClick={() => setAppMode("speakers")}
              style={{
                padding: "5px 11px",
                borderRadius: 8,
                border: "none",
                background:
                  appMode === "speakers"
                    ? "linear-gradient(135deg, rgba(6,182,212,0.28), rgba(59,130,246,0.22))"
                    : "transparent",
                color: appMode === "speakers" ? "#f8fafc" : "#94a3b8",
                fontSize: 11,
                fontWeight: 800,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 5,
              }}
            >
              <Speaker size={13} /> Динамики
            </button>
            <button
              onClick={() => setAppMode("mic")}
              style={{
                padding: "5px 11px",
                borderRadius: 8,
                border: "none",
                background:
                  appMode === "mic"
                    ? "linear-gradient(135deg, rgba(168,85,247,0.32), rgba(244,63,94,0.22))"
                    : "transparent",
                color: appMode === "mic" ? "#f8fafc" : "#94a3b8",
                fontSize: 11,
                fontWeight: 800,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 5,
              }}
            >
              <Mic size={13} color={micStatus?.bridge_running ? "#34d399" : undefined} />
              Микрофон (Telegram)
            </button>
          </div>
        </div>

        {/* Live Virtual Speaker Status + Controls */}
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          {!bridge?.vcable_installed ? (
            <button
              disabled={installBusy}
              onClick={handleInstallVirtualSpeaker}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 7,
                padding: "6px 12px",
                borderRadius: 99,
                border: "1px solid rgba(245,158,11,0.8)",
                background: "rgba(245,158,11,0.22)",
                color: "#fde68a",
                fontSize: 11,
                fontWeight: 700,
                cursor: installBusy ? "wait" : "pointer",
              }}
            >
              <AlertTriangle size={14} />
              {installBusy
                ? "Устанавливаю драйвер..."
                : "⚡ Установить Виртуальный Динамик в 1 клик"}
            </button>
          ) : !bridge.vcable_is_default_output ? (
            <button
              onClick={handleActivateVirtualDefault}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 7,
                padding: "6px 12px",
                borderRadius: 99,
                border: "1px solid rgba(245,158,11,0.8)",
                background: "rgba(245,158,11,0.22)",
                color: "#fde68a",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
              }}
            >
              <AlertTriangle size={14} />
              Включить перехват звука (сделать Виртуальный Динамик основным)
            </button>
          ) : (
            <button
              onClick={() => setActiveTab("devices")}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "6px 12px",
                borderRadius: 99,
                border: bridge.bridge_running
                  ? "1px solid rgba(16,185,129,0.5)"
                  : "1px solid rgba(56,189,248,0.4)",
                background: bridge.bridge_running
                  ? "rgba(16,185,129,0.16)"
                  : "rgba(15,23,42,0.8)",
                color: bridge.bridge_running ? "#6ee7b7" : "#7dd3fc",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
              }}
            >
              <CheckCircle2 size={14} />
              {bridge.bridge_running
                ? "ВИРТУАЛЬНЫЙ ДИНАМИК АКТИВЕН • 48 kHz"
                : "Запуск аудио-моста..."}
            </button>
          )}

          {/* Preset Bar */}
          <select
            value={selectedPresetId}
            onChange={(e) => handlePresetChange(e.target.value)}
            style={{
              background: "#0f172a",
              color: "#f8fafc",
              border: "1px solid rgba(56,189,248,0.32)",
              borderRadius: 9,
              padding: "6px 10px",
              fontSize: 12,
              fontWeight: 600,
              maxWidth: 250,
            }}
          >
            {presets.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>

          <button
            onClick={handleSaveCustomPreset}
            title="Сохранить текущие настройки как свой пресет"
            style={{
              padding: "6px 10px",
              borderRadius: 9,
              border: "1px solid rgba(148,163,184,0.28)",
              background: "rgba(30,41,59,0.8)",
              color: "#e2e8f0",
              fontSize: 11,
              fontWeight: 600,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Save size={13} /> Сохранить
          </button>

          <button
            onClick={() => void handleToggleAutostart(!autostartEnabled)}
            title="Запускать Eqlazer Pro Studio автоматически при старте ПК (тихо в трее, без нагрузки)"
            style={{
              padding: "6px 10px",
              borderRadius: 9,
              border: autostartEnabled
                ? "1px solid rgba(16,185,129,0.55)"
                : "1px solid rgba(148,163,184,0.25)",
              background: autostartEnabled
                ? "rgba(16,185,129,0.18)"
                : "rgba(30,41,59,0.8)",
              color: autostartEnabled ? "#6ee7b7" : "#cbd5e1",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Rocket size={13} /> Автозапуск: {autostartEnabled ? "ВКЛ" : "ВЫКЛ"}
          </button>

          <button
            onClick={() => void invoke("minimize_to_tray")}
            title="Выгрузить окно интерфейса из памяти (0% GPU, ~20 МБ ОЗУ). Обработка звука продолжится в трее."
            style={{
              padding: "6px 10px",
              borderRadius: 9,
              border: "1px solid rgba(56,189,248,0.4)",
              background: "rgba(56,189,248,0.14)",
              color: "#7dd3fc",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Minimize2 size={13} /> В трей
          </button>

          <button
            onClick={() => void invoke("quit_and_restore_audio")}
            title="Полностью закрыть программу и вернуть звук Windows напрямую на EDIFIER Halo 2.0"
            style={{
              padding: "6px 10px",
              borderRadius: 9,
              border: "1px solid rgba(244,63,94,0.4)",
              background: "rgba(244,63,94,0.14)",
              color: "#fda4af",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Power size={13} /> Выход
          </button>
        </div>
      </header>

      {/* Main Content Area: Speakers Mastering OR Microphone Studio */}
      {appMode === "mic" && micParams ? (
        <MicrophoneStudioView
          micParams={micParams}
          micStatus={micStatus}
          micTelemetry={micTelemetry}
          micPresets={micPresets}
          selectedPresetId={selectedMicPresetId}
          physicalSpeakers={bridge?.physical_devices ?? []}
          onUpdateParams={updateMicParams}
          onSelectPreset={(pr) => {
            setSelectedMicPresetId(pr.id);
            updateMicParams({
              ...pr.params,
              mic_enabled: micParams.mic_enabled,
              mic_mute: micParams.mic_mute,
            });
            pushToast(`Голос: ${pr.name}`);
          }}
          onPresetsUpdated={(list, selId) => {
            setMicPresets(list);
            setSelectedMicPresetId(selId);
          }}
          onStatusUpdated={setMicStatus}
          onToast={pushToast}
        />
      ) : (
        <div style={{ display: "flex", gap: 10, flex: 1, minHeight: 0 }}>
          <div
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 10,
              flex: 1,
              minWidth: 0,
              overflowY: "auto",
            }}
            className="studio-scroll"
          >
            <MacroSweetenerBar params={params} onUpdate={updateParams} />
            <SpectrumEqCanvas
              params={params}
              telemetry={telemetry}
              eqCurve={eqCurve}
              onUpdate={updateParams}
              forceGraphicMode={forceGraphic}
            />
            <StudioModulesRack
              activeTab={activeTab}
              onTabChange={setActiveTab}
              params={params}
              presets={presets}
              appRules={appRules}
              autoProfileEnabled={autoProfileEnabled}
              autostartEnabled={autostartEnabled}
              bridge={bridge}
              installBusy={installBusy}
              onUpdateParams={updateParams}
              onSetRouting={handleSetRouting}
              onInstallVirtualSpeaker={handleInstallVirtualSpeaker}
              onActivateVirtualDefault={handleActivateVirtualDefault}
              onTriggerTest={(mode) => void invoke("trigger_test_signal", { mode })}
              onSaveAppRules={(rules) => {
                setAppRules(rules);
                void invoke("save_app_rules_cmd", { rules });
              }}
              onToggleAutoProfile={(enabled) => {
                setAutoProfileEnabled(enabled);
                void invoke("set_auto_profile_enabled", { enabled });
              }}
              onToggleAutostart={(enabled) => void handleToggleAutostart(enabled)}
            />
          </div>

          <MetersSidebar params={params} telemetry={telemetry} onUpdate={updateParams} />
        </div>
      )}

      {statusToast && (
        <div
          style={{
            position: "fixed",
            bottom: 18,
            left: "50%",
            transform: "translateX(-50%)",
            padding: "8px 16px",
            borderRadius: 10,
            background: "rgba(15,23,42,0.96)",
            border: "1px solid rgba(34,211,238,0.5)",
            color: "#e0f2fe",
            fontSize: 12,
            fontWeight: 600,
            boxShadow: "0 10px 30px rgba(0,0,0,0.5)",
            zIndex: 50,
          }}
        >
          {statusToast}
        </div>
      )}
    </div>
  );
};
