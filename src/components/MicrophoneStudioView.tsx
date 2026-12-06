import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  MicParams,
  MicPreset,
  MicStatus,
  MicTelemetrySnapshot,
  PlaybackEndpoint,
} from "../types";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  Flame,
  FolderOpen,
  Headphones,
  Keyboard,
  Mic,
  MicOff,
  Play,
  Radio,
  RotateCcw,
  Save,
  Sparkles,
  Square,
  Volume2,
  Waves,
  Zap,
} from "lucide-react";

interface MicrophoneStudioViewProps {
  micParams: MicParams;
  micStatus: MicStatus | null;
  micTelemetry: MicTelemetrySnapshot | null;
  micPresets: MicPreset[];
  selectedPresetId: string;
  physicalSpeakers: PlaybackEndpoint[];
  onUpdateParams: (next: MicParams) => void;
  onSelectPreset: (preset: MicPreset) => void;
  onPresetsUpdated: (next: MicPreset[], selectedId: string) => void;
  onStatusUpdated: (next: MicStatus) => void;
  onToast: (msg: string) => void;
}

const MicSlider: React.FC<{
  label: string;
  valueLabel: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  accent?: string;
  onChange: (v: number) => void;
}> = ({ label, valueLabel, value, min, max, step = 1, accent = "#22d3ee", onChange }) => (
  <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
    <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11 }}>
      <span style={{ color: "#cbd5e1", fontWeight: 600 }}>{label}</span>
      <span style={{ color: accent, fontWeight: 700 }}>{valueLabel}</span>
    </div>
    <input
      type="range"
      className="studio-slider"
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
    />
  </div>
);

const cardStyle: React.CSSProperties = {
  background: "rgba(15,23,42,0.78)",
  border: "1px solid rgba(148,163,184,0.16)",
  borderRadius: 13,
  padding: 12,
  display: "flex",
  flexDirection: "column",
  gap: 9,
};

const cardTitleStyle: React.CSSProperties = {
  fontSize: 12,
  fontWeight: 800,
  color: "#f8fafc",
  display: "flex",
  alignItems: "center",
  justifyContent: "space-between",
  gap: 8,
};

export const MicrophoneStudioView: React.FC<MicrophoneStudioViewProps> = ({
  micParams,
  micStatus,
  micTelemetry,
  micPresets,
  selectedPresetId,
  physicalSpeakers,
  onUpdateParams,
  onSelectPreset,
  onPresetsUpdated,
  onStatusUpdated,
  onToast,
}) => {
  const [installBusy, setInstallBusy] = useState(false);
  const [phraseSpeed, setPhraseSpeed] = useState(1.0);
  const [bleepHeld, setBleepHeld] = useState(false);

  const handleInstallVirtualMic = async () => {
    setInstallBusy(true);
    try {
      const next = await invoke<MicStatus>("install_virtual_mic_driver");
      onStatusUpdated(next);
      onUpdateParams({ ...micParams, mic_enabled: 1 });
      onToast("Виртуальный микрофон Hi-Fi Cable установлен и готов для Telegram!");
    } catch (e) {
      onToast(String(e));
    } finally {
      setInstallBusy(false);
    }
  };

  const handleSetRouting = async (patch: {
    input_mic_id?: string;
    monitor_device_id?: string;
    monitor_enabled?: boolean;
    hotkeys_enabled?: boolean;
  }) => {
    if (!micStatus) return;
    try {
      const next = await invoke<MicStatus>("set_mic_routing", {
        inputMicId: patch.input_mic_id ?? micStatus.input_mic_id,
        monitorDeviceId: patch.monitor_device_id ?? micStatus.monitor_device_id,
        monitorEnabled: patch.monitor_enabled ?? micStatus.monitor_enabled,
        hotkeysEnabled: patch.hotkeys_enabled ?? micStatus.hotkeys_enabled,
      });
      onStatusUpdated(next);
    } catch (e) {
      onToast(`Ошибка маршрутизации микрофона: ${String(e)}`);
    }
  };

  const handleDefaultMicToggle = async (makeVirtual: boolean) => {
    try {
      const next = await invoke<MicStatus>("set_virtual_mic_default_os", {
        makeVirtualDefault: makeVirtual,
      });
      onStatusUpdated(next);
      onToast(
        makeVirtual
          ? "Hi-Fi Cable Output выбран основным микрофоном Windows и для звонков Telegram!"
          : `Основной микрофон возвращён: ${micStatus?.input_mic_name ?? "физический"}`
      );
    } catch (e) {
      onToast(String(e));
    }
  };

  const handleSavePreset = async () => {
    const name = window.prompt("Название профиля голоса:", "Мой голос Telegram");
    if (!name || !name.trim()) return;
    const id = `mic-custom-${Date.now()}`;
    const list = await invoke<MicPreset[]>("save_mic_preset_cmd", {
      preset: {
        id,
        name: name.trim(),
        description: "Пользовательский голосовой пресет",
        badge: "Мой профиль",
        builtin: false,
        params: micParams,
      },
    });
    onPresetsUpdated(list, id);
    onToast(`Голосовой профиль «${name.trim()}» сохранён`);
  };

  const handlePickWav = async () => {
    try {
      const fname = await invoke<string | null>("pick_and_load_mic_wav");
      if (fname) {
        const st = await invoke<MicStatus>("get_mic_status");
        onStatusUpdated(st);
        onToast(`Загружен звук: ${fname}`);
      }
    } catch (e) {
      onToast(String(e));
    }
  };

  const setBleep = (active: boolean) => {
    setBleepHeld(active);
    void invoke("set_mic_bleep", { active });
  };

  const inDb = micTelemetry?.in_peak_db ?? -90;
  const outDb = micTelemetry?.out_peak_db ?? -90;
  const inPct = Math.max(0, Math.min(100, ((inDb + 60) / 60) * 100));
  const outPct = Math.max(0, Math.min(100, ((outDb + 60) / 60) * 100));
  const latencyMs = micTelemetry?.total_latency_ms ?? micStatus?.total_latency_ms ?? 0;

  return (
    <div style={{ display: "flex", gap: 10, flex: 1, minHeight: 0 }}>
      {/* Left Main Studio Area */}
      <div
        className="studio-scroll"
        style={{
          flex: 1,
          minWidth: 0,
          overflowY: "auto",
          display: "flex",
          flexDirection: "column",
          gap: 10,
        }}
      >
        {/* Top Connection & Telegram Routing Strip */}
        <div
          style={{
            ...cardStyle,
            background: micStatus?.hificable_installed
              ? "linear-gradient(135deg, rgba(16,185,129,0.12), rgba(15,23,42,0.9))"
              : "linear-gradient(135deg, rgba(245,158,11,0.16), rgba(15,23,42,0.92))",
            border: micStatus?.hificable_installed
              ? "1px solid rgba(16,185,129,0.42)"
              : "1px solid rgba(245,158,11,0.55)",
          }}
        >
          <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 800, color: "#f8fafc", display: "flex", alignItems: "center", gap: 7 }}>
                {micStatus?.hificable_installed ? (
                  <CheckCircle2 size={16} color="#34d399" />
                ) : (
                  <AlertTriangle size={16} color="#fbbf24" />
                )}
                <span>
                  Микрофон для Telegram и Игр: {micStatus?.input_mic_name || "Физический микрофон"} → Eqlazer Голос → {micStatus?.virtual_mic_name || "Hi-Fi Cable Output"}
                </span>
              </div>
              <div style={{ fontSize: 11, color: "#94a3b8", marginTop: 2 }}>
                Отдельный виртуальный канал (`Hi-Fi Cable Output`) — музыка и системные звуки не пролезут в микрофон Telegram.
                {micStatus?.bridge_running && (
                  <span style={{ color: "#6ee7b7", fontWeight: 700, marginLeft: 8 }}>
                    ⚡ Задержка обработки: {latencyMs.toFixed(1)} мс
                  </span>
                )}
              </div>
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              {!micStatus?.hificable_installed ? (
                <button
                  disabled={installBusy}
                  onClick={() => void handleInstallVirtualMic()}
                  style={{
                    padding: "8px 14px",
                    borderRadius: 9,
                    border: "1px solid rgba(245,158,11,0.85)",
                    background: "rgba(245,158,11,0.24)",
                    color: "#fde68a",
                    fontSize: 11,
                    fontWeight: 800,
                    cursor: installBusy ? "wait" : "pointer",
                    display: "flex",
                    alignItems: "center",
                    gap: 6,
                  }}
                >
                  <Download size={14} />
                  {installBusy
                    ? "Скачиваю и устанавливаю Hi-Fi Cable..."
                    : "⚡ Установить Виртуальный Микрофон (Hi-Fi Cable) в 1 клик"}
                </button>
              ) : (
                <>
                  <button
                    onClick={() =>
                      onUpdateParams({
                        ...micParams,
                        mic_enabled: micParams.mic_enabled ? 0 : 1,
                      })
                    }
                    style={{
                      padding: "7px 13px",
                      borderRadius: 9,
                      border: micParams.mic_enabled
                        ? "1px solid rgba(16,185,129,0.75)"
                        : "1px solid rgba(148,163,184,0.3)",
                      background: micParams.mic_enabled
                        ? "rgba(16,185,129,0.24)"
                        : "rgba(30,41,59,0.85)",
                      color: micParams.mic_enabled ? "#6ee7b7" : "#cbd5e1",
                      fontSize: 11,
                      fontWeight: 800,
                      cursor: "pointer",
                      display: "flex",
                      alignItems: "center",
                      gap: 5,
                    }}
                  >
                    <Mic size={14} />
                    {micParams.mic_enabled ? "ЭФИР ВКЛ (Работает)" : "ЭФИР ВЫКЛ (0% CPU)"}
                  </button>

                  <button
                    onClick={() =>
                      void handleDefaultMicToggle(!micStatus.hificable_is_default_mic)
                    }
                    title="В настройках Telegram можно выбрать Hi-Fi Cable Output вручную или сделать его основным микрофоном в Windows в 1 клик"
                    style={{
                      padding: "7px 12px",
                      borderRadius: 9,
                      border: micStatus.hificable_is_default_mic
                        ? "1px solid rgba(34,211,238,0.65)"
                        : "1px solid rgba(148,163,184,0.3)",
                      background: micStatus.hificable_is_default_mic
                        ? "rgba(34,211,238,0.2)"
                        : "rgba(30,41,59,0.8)",
                      color: micStatus.hificable_is_default_mic ? "#67e8f9" : "#e2e8f0",
                      fontSize: 11,
                      fontWeight: 700,
                      cursor: "pointer",
                      display: "flex",
                      alignItems: "center",
                      gap: 5,
                    }}
                  >
                    <Zap size={13} />
                    {micStatus.hificable_is_default_mic
                      ? "Основной в Windows: Hi-Fi Cable ✓ (вернуть)"
                      : "Сделать основным в Windows / Telegram"}
                  </button>
                </>
              )}
            </div>
          </div>

          {/* Device Pickers + Monitor + Hotkeys Row */}
          <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 10, paddingTop: 4, borderTop: "1px solid rgba(148,163,184,0.12)" }}>
            <label style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 11, color: "#cbd5e1" }}>
              <span>Вход (Микрофон):</span>
              <select
                value={micStatus?.input_mic_id ?? ""}
                onChange={(e) => void handleSetRouting({ input_mic_id: e.target.value })}
                style={selectStyle}
              >
                {(micStatus?.physical_mics ?? []).map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.display_name}
                  </option>
                ))}
              </select>
            </label>

            <button
              onClick={() =>
                onUpdateParams({ ...micParams, mic_mute: micParams.mic_mute ? 0 : 1 })
              }
              style={{
                padding: "5px 10px",
                borderRadius: 8,
                border: micParams.mic_mute
                  ? "1px solid rgba(244,63,94,0.8)"
                  : "1px solid rgba(148,163,184,0.25)",
                background: micParams.mic_mute ? "rgba(244,63,94,0.24)" : "rgba(15,23,42,0.8)",
                color: micParams.mic_mute ? "#fda4af" : "#cbd5e1",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 5,
              }}
            >
              {micParams.mic_mute ? <MicOff size={13} /> : <Mic size={13} />}
              {micParams.mic_mute ? "Микрофон ЗАМУЧЕН" : "Мут"}
            </button>

            <button
              onClick={() =>
                void handleSetRouting({ monitor_enabled: !(micStatus?.monitor_enabled ?? false) })
              }
              title="Позволяет слышать свой изменённый голос в колонках/наушниках для настройки (перед звонком лучше выключить)"
              style={{
                padding: "5px 10px",
                borderRadius: 8,
                border: micStatus?.monitor_enabled
                  ? "1px solid rgba(34,211,238,0.65)"
                  : "1px solid rgba(148,163,184,0.25)",
                background: micStatus?.monitor_enabled
                  ? "rgba(34,211,238,0.18)"
                  : "rgba(15,23,42,0.8)",
                color: micStatus?.monitor_enabled ? "#67e8f9" : "#cbd5e1",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 5,
              }}
            >
              <Headphones size={13} />
              {micStatus?.monitor_enabled ? "🎧 Слушать себя: ВКЛ" : "🎧 Слушать себя"}
            </button>

            {micStatus?.monitor_enabled && physicalSpeakers.length > 0 && (
              <select
                value={micStatus.monitor_device_id}
                onChange={(e) => void handleSetRouting({ monitor_device_id: e.target.value })}
                style={selectStyle}
              >
                {physicalSpeakers.map((s) => (
                  <option key={s.id} value={s.id}>
                    Монитор: {s.display_name}
                  </option>
                ))}
              </select>
            )}

            <button
              onClick={() =>
                void handleSetRouting({ hotkeys_enabled: !(micStatus?.hotkeys_enabled ?? false) })
              }
              title="Alt+M = Мут микрофона, Зажать Alt+B = Цензура ПИИП, Alt+R = Записать/Реверс фразы"
              style={{
                padding: "5px 10px",
                borderRadius: 8,
                border: micStatus?.hotkeys_enabled
                  ? "1px solid rgba(168,85,247,0.7)"
                  : "1px solid rgba(148,163,184,0.25)",
                background: micStatus?.hotkeys_enabled
                  ? "rgba(168,85,247,0.2)"
                  : "rgba(15,23,42,0.8)",
                color: micStatus?.hotkeys_enabled ? "#e9d5ff" : "#94a3b8",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
                display: "flex",
                alignItems: "center",
                gap: 5,
              }}
            >
              <Keyboard size={13} />
              {micStatus?.hotkeys_enabled
                ? "Хоткеи ВКЛ (Alt+M / B / R)"
                : "Глобальные хоткеи: ВЫКЛ"}
            </button>

            {micStatus?.last_error && (
              <span style={{ fontSize: 11, color: "#fda4af" }}>{micStatus.last_error}</span>
            )}
          </div>
        </div>

        {/* One-Click Voice Presets Strip */}
        <div style={{ ...cardStyle, padding: "9px 12px" }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <span style={{ fontSize: 11, fontWeight: 800, color: "#94a3b8" }}>
              🎭 БЫСТРЫЕ ГОЛОСОВЫЕ ПРОФИЛИ ДЛЯ TELEGRAM:
            </span>
            <button
              onClick={() => void handleSavePreset()}
              style={{
                padding: "4px 10px",
                borderRadius: 8,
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
              <Save size={12} /> Сохранить свой голос
            </button>
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
            {micPresets.map((pr) => {
              const active = pr.id === selectedPresetId;
              return (
                <button
                  key={pr.id}
                  title={pr.description}
                  onClick={() => onSelectPreset(pr)}
                  style={{
                    padding: "6px 11px",
                    borderRadius: 9,
                    border: active
                      ? "1px solid rgba(34,211,238,0.8)"
                      : "1px solid rgba(148,163,184,0.2)",
                    background: active
                      ? "linear-gradient(135deg, rgba(6,182,212,0.28), rgba(168,85,247,0.2))"
                      : "rgba(9,13,22,0.85)",
                    color: active ? "#f8fafc" : "#cbd5e1",
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  {pr.name}
                </button>
              );
            })}
          </div>
        </div>

        {/* 2x2 Grid of Audio Processing & Fun FX */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
          {/* Card 1: +40 dB Extreme Boost & Clean Studio Chain */}
          <div style={cardStyle}>
            <div style={cardTitleStyle}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Flame size={15} color="#f97316" /> Усиление до +40 дБ и Шумодав
              </span>
              <span
                style={{
                  fontSize: 11,
                  color: micParams.preamp_db > 18 ? "#fb7185" : "#22d3ee",
                  fontWeight: 800,
                }}
              >
                {micParams.preamp_db > 0 ? `+${micParams.preamp_db.toFixed(1)}` : micParams.preamp_db.toFixed(1)} дБ
              </span>
            </div>

            <MicSlider
              label="Предусиление (Preamp Boost до +40 дБ)"
              valueLabel={`${micParams.preamp_db >= 0 ? "+" : ""}${micParams.preamp_db.toFixed(1)} дБ`}
              value={micParams.preamp_db}
              min={-20}
              max={40}
              step={0.5}
              accent={micParams.preamp_db > 20 ? "#f43f5e" : "#22d3ee"}
              onChange={(v) => onUpdateParams({ ...micParams, preamp_db: v })}
            />

            <div style={{ display: "flex", gap: 6 }}>
              {[
                { id: 0, label: "✨ Чистый громкий буст" },
                { id: 1, label: "💥 Мем-перегруз (Overdrive)" },
              ].map((m) => (
                <button
                  key={m.id}
                  onClick={() => onUpdateParams({ ...micParams, boost_style: m.id })}
                  style={{
                    flex: 1,
                    padding: "6px 8px",
                    borderRadius: 8,
                    border:
                      micParams.boost_style === m.id
                        ? "1px solid #f97316"
                        : "1px solid rgba(148,163,184,0.2)",
                    background:
                      micParams.boost_style === m.id
                        ? "rgba(249,115,22,0.2)"
                        : "rgba(9,13,22,0.8)",
                    color: "#f8fafc",
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  {m.label}
                </button>
              ))}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <MicSlider
                label="Порог шумодава (Gate)"
                valueLabel={
                  micParams.gate_enabled
                    ? `${Math.round(micParams.gate_threshold_db)} дБ`
                    : "ВЫКЛ"
                }
                value={micParams.gate_threshold_db}
                min={-80}
                max={-15}
                accent="#34d399"
                onChange={(v) =>
                  onUpdateParams({ ...micParams, gate_enabled: 1, gate_threshold_db: v })
                }
              />
              <MicSlider
                label="Потолок лимитера"
                valueLabel={`${micParams.limiter_ceiling_db.toFixed(1)} дБ`}
                value={micParams.limiter_ceiling_db}
                min={-12}
                max={-0.1}
                step={0.1}
                accent="#fb7185"
                onChange={(v) => onUpdateParams({ ...micParams, limiter_ceiling_db: v })}
              />
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
              <MicSlider
                label="Теплота (125 Гц)"
                valueLabel={`${micParams.warmth_db >= 0 ? "+" : ""}${micParams.warmth_db.toFixed(1)} дБ`}
                value={micParams.warmth_db}
                min={-12}
                max={12}
                step={0.5}
                onChange={(v) => onUpdateParams({ ...micParams, warmth_db: v })}
              />
              <MicSlider
                label="Чёткость (3.4 кГц)"
                valueLabel={`${micParams.presence_db >= 0 ? "+" : ""}${micParams.presence_db.toFixed(1)} дБ`}
                value={micParams.presence_db}
                min={-12}
                max={12}
                step={0.5}
                onChange={(v) => onUpdateParams({ ...micParams, presence_db: v })}
              />
              <MicSlider
                label="Компрессор"
                valueLabel={micParams.comp_enabled ? `${Math.round(micParams.comp_amount)}%` : "ВЫКЛ"}
                value={micParams.comp_amount}
                min={0}
                max={100}
                onChange={(v) =>
                  onUpdateParams({
                    ...micParams,
                    comp_enabled: v > 0 ? 1 : 0,
                    comp_amount: v,
                  })
                }
              />
            </div>

            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 11, color: "#94a3b8" }}>
              <label style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={micParams.gate_enabled !== 0}
                  onChange={(e) =>
                    onUpdateParams({ ...micParams, gate_enabled: e.target.checked ? 1 : 0 })
                  }
                  style={{ accentColor: "#34d399" }}
                />
                Шумодав в паузах (убирает вентиляторы на +40 дБ)
              </label>
              <span>Срез гула: {Math.round(micParams.highpass_hz)} Гц</span>
            </div>
          </div>

          {/* Card 2: Voice Changer, Robot & Walkie-Talkie */}
          <div style={cardStyle}>
            <div style={cardTitleStyle}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Sparkles size={15} color="#a855f7" /> Смена Голоса, Робот и Рация
              </span>
              <button
                onClick={() =>
                  onUpdateParams({
                    ...micParams,
                    pitch_semitones: 0,
                    sub_octave_mix: 0,
                    robot_enabled: 0,
                    radio_mode: 0,
                    bitcrush_amount: 0,
                    vibrato_depth: 0,
                  })
                }
                style={{
                  padding: "3px 8px",
                  borderRadius: 6,
                  border: "1px solid rgba(148,163,184,0.25)",
                  background: "rgba(15,23,42,0.8)",
                  color: "#cbd5e1",
                  fontSize: 10,
                  cursor: "pointer",
                }}
              >
                Сбросить голос
              </button>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <MicSlider
                label="Высота тона (Pitch)"
                valueLabel={
                  Math.abs(micParams.pitch_semitones) < 0.05
                    ? "Обычный (0 мс)"
                    : `${micParams.pitch_semitones > 0 ? "+" : ""}${micParams.pitch_semitones.toFixed(1)} ст`
                }
                value={micParams.pitch_semitones}
                min={-12}
                max={12}
                step={0.5}
                accent="#a855f7"
                onChange={(v) => onUpdateParams({ ...micParams, pitch_semitones: v })}
              />
              <MicSlider
                label="Демон Суб-октава"
                valueLabel={`${Math.round(micParams.sub_octave_mix)}%`}
                value={micParams.sub_octave_mix}
                min={0}
                max={100}
                accent="#f43f5e"
                onChange={(v) => onUpdateParams({ ...micParams, sub_octave_mix: v })}
              />
            </div>

            <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
              <span style={{ fontSize: 11, color: "#94a3b8", fontWeight: 600 }}>Режим тембра:</span>
              {[
                { id: 0, lbl: "Чистый" },
                { id: 1, lbl: "📻 Рация" },
                { id: 2, lbl: "📣 Мегафон" },
                { id: 3, lbl: "☎ Старый телефон" },
              ].map((r) => (
                <button
                  key={r.id}
                  onClick={() => onUpdateParams({ ...micParams, radio_mode: r.id })}
                  style={{
                    padding: "5px 9px",
                    borderRadius: 7,
                    border:
                      micParams.radio_mode === r.id
                        ? "1px solid #38bdf8"
                        : "1px solid rgba(148,163,184,0.2)",
                    background:
                      micParams.radio_mode === r.id
                        ? "rgba(56,189,248,0.22)"
                        : "rgba(9,13,22,0.8)",
                    color: "#f8fafc",
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  {r.lbl}
                </button>
              ))}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <label style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 11, color: "#cbd5e1", cursor: "pointer" }}>
                  <span>🤖 Робот-киборг</span>
                  <input
                    type="checkbox"
                    checked={micParams.robot_enabled !== 0}
                    onChange={(e) =>
                      onUpdateParams({ ...micParams, robot_enabled: e.target.checked ? 1 : 0 })
                    }
                    style={{ accentColor: "#22d3ee" }}
                  />
                </label>
                <MicSlider
                  label="Частота металла"
                  valueLabel={`${Math.round(micParams.robot_freq_hz)} Гц`}
                  value={micParams.robot_freq_hz}
                  min={30}
                  max={300}
                  onChange={(v) =>
                    onUpdateParams({ ...micParams, robot_enabled: 1, robot_freq_hz: v })
                  }
                />
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <MicSlider
                  label="8-Бит (Bitcrusher)"
                  valueLabel={`${Math.round(micParams.bitcrush_amount)}%`}
                  value={micParams.bitcrush_amount}
                  min={0}
                  max={100}
                  accent="#fbbf24"
                  onChange={(v) => onUpdateParams({ ...micParams, bitcrush_amount: v })}
                />
                <MicSlider
                  label="Вибрато пришельца"
                  valueLabel={`${Math.round(micParams.vibrato_depth)}%`}
                  value={micParams.vibrato_depth}
                  min={0}
                  max={100}
                  accent="#e879f9"
                  onChange={(v) => onUpdateParams({ ...micParams, vibrato_depth: v })}
                />
              </div>
            </div>

            <label style={{ display: "flex", alignItems: "center", gap: 7, fontSize: 11, color: "#cbd5e1", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={micParams.roger_beep_auto !== 0}
                onChange={(e) =>
                  onUpdateParams({ ...micParams, roger_beep_auto: e.target.checked ? 1 : 0 })
                }
                style={{ accentColor: "#38bdf8" }}
              />
              <Radio size={13} color="#38bdf8" />
              <span>Авто «Пшш-клик» (Roger Beep) рации в конце каждой фразы</span>
            </label>
          </div>

          {/* Card 3: Echo, Hall Reverb & Dual Reverse Engine */}
          <div style={cardStyle}>
            <div style={cardTitleStyle}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <RotateCcw size={15} color="#22d3ee" /> Реверс (2 режима), Эхо и Зал
              </span>
              <label style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 11, color: "#67e8f9", cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={micParams.live_reverse_enabled !== 0}
                  onChange={(e) =>
                    onUpdateParams({
                      ...micParams,
                      live_reverse_enabled: e.target.checked ? 1 : 0,
                    })
                  }
                  style={{ accentColor: "#22d3ee" }}
                />
                Живой Реверс в реальном времени
              </label>
            </div>

            {/* Phrase Reverse Parrot Recorder */}
            <div
              style={{
                padding: 8,
                borderRadius: 9,
                background: "rgba(9,13,22,0.88)",
                border: micTelemetry?.phrase_recording
                  ? "1px solid rgba(244,63,94,0.8)"
                  : "1px solid rgba(34,211,238,0.28)",
                display: "flex",
                flexDirection: "column",
                gap: 7,
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 11 }}>
                <span style={{ fontWeight: 700, color: "#f8fafc" }}>
                  ⏪ Фразовый Реверс-Попугай (до 6 сек)
                </span>
                <span style={{ color: micTelemetry?.phrase_recording ? "#fb7185" : "#94a3b8" }}>
                  {micTelemetry?.phrase_recording
                    ? `ЗАПИСЬ... ${(micTelemetry.phrase_duration_ms / 1000).toFixed(1)}с`
                    : micTelemetry && micTelemetry.phrase_duration_ms > 0
                    ? `В памяти: ${(micTelemetry.phrase_duration_ms / 1000).toFixed(1)}с`
                    : "Нажмите «Записать» и скажите фразу"}
                </span>
              </div>

              <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                {!micTelemetry?.phrase_recording ? (
                  <button
                    onClick={() =>
                      void invoke("mic_phrase_action", { action: "record_start", speed: phraseSpeed })
                    }
                    style={{ ...padBtnStyle, borderColor: "rgba(244,63,94,0.7)", color: "#fda4af" }}
                  >
                    ⏺ Записать
                  </button>
                ) : (
                  <button
                    onClick={() =>
                      void invoke("mic_phrase_action", { action: "record_stop", speed: phraseSpeed })
                    }
                    style={{ ...padBtnStyle, background: "rgba(244,63,94,0.3)", borderColor: "#f43f5e", color: "#fff" }}
                  >
                    ⏹ Стоп записи
                  </button>
                )}

                <button
                  onClick={() =>
                    void invoke("mic_phrase_action", { action: "play_reverse", speed: phraseSpeed })
                  }
                  style={{ ...padBtnStyle, borderColor: "rgba(34,211,238,0.7)", color: "#67e8f9" }}
                >
                  ⏪ В эфир ЗАДОМ НАПЕРЁД
                </button>
                <button
                  onClick={() =>
                    void invoke("mic_phrase_action", { action: "play_forward", speed: phraseSpeed })
                  }
                  style={padBtnStyle}
                >
                  ▶ Обычный повтор
                </button>
                <button
                  onClick={() =>
                    void invoke("mic_phrase_action", { action: "loop_reverse", speed: phraseSpeed })
                  }
                  style={padBtnStyle}
                >
                  🔁 Луп реверс
                </button>
                <button
                  onClick={() =>
                    void invoke("mic_phrase_action", { action: "stop", speed: phraseSpeed })
                  }
                  style={padBtnStyle}
                >
                  <Square size={11} />
                </button>
              </div>

              <MicSlider
                label="Скорость повтора фразы"
                valueLabel={`${phraseSpeed.toFixed(2)}x`}
                value={phraseSpeed}
                min={0.6}
                max={1.6}
                step={0.05}
                onChange={setPhraseSpeed}
              />
            </div>

            {micParams.live_reverse_enabled !== 0 && (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                <MicSlider
                  label="Длина разворота (Живой реверс)"
                  valueLabel={`${Math.round(micParams.live_reverse_grain_ms)} мс`}
                  value={micParams.live_reverse_grain_ms}
                  min={120}
                  max={600}
                  onChange={(v) => onUpdateParams({ ...micParams, live_reverse_grain_ms: v })}
                />
                <MicSlider
                  label="Подмес живого реверса"
                  valueLabel={`${Math.round(micParams.live_reverse_mix)}%`}
                  value={micParams.live_reverse_mix}
                  min={0}
                  max={100}
                  onChange={(v) => onUpdateParams({ ...micParams, live_reverse_mix: v })}
                />
              </div>
            )}

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
              <MicSlider
                label="Эхо (Mix)"
                valueLabel={micParams.echo_enabled ? `${Math.round(micParams.echo_mix)}%` : "ВЫКЛ"}
                value={micParams.echo_mix}
                min={0}
                max={80}
                onChange={(v) =>
                  onUpdateParams({ ...micParams, echo_enabled: v > 0 ? 1 : 0, echo_mix: v })
                }
              />
              <MicSlider
                label="Задержка Эхо"
                valueLabel={`${Math.round(micParams.echo_time_ms)} мс`}
                value={micParams.echo_time_ms}
                min={40}
                max={900}
                onChange={(v) =>
                  onUpdateParams({ ...micParams, echo_enabled: 1, echo_time_ms: v })
                }
              />
              <MicSlider
                label="Хвост (Feedback)"
                valueLabel={`${Math.round(micParams.echo_feedback)}%`}
                value={micParams.echo_feedback}
                min={0}
                max={88}
                onChange={(v) =>
                  onUpdateParams({ ...micParams, echo_enabled: 1, echo_feedback: v })
                }
              />
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              <MicSlider
                label="Реверберация (Пещера / Зал)"
                valueLabel={micParams.reverb_enabled ? `${Math.round(micParams.reverb_mix)}%` : "ВЫКЛ"}
                value={micParams.reverb_mix}
                min={0}
                max={70}
                onChange={(v) =>
                  onUpdateParams({ ...micParams, reverb_enabled: v > 0 ? 1 : 0, reverb_mix: v })
                }
              />
              <MicSlider
                label="Размер зала"
                valueLabel={`${Math.round(micParams.reverb_size * 100)}%`}
                value={micParams.reverb_size}
                min={0.2}
                max={1.0}
                step={0.02}
                onChange={(v) =>
                  onUpdateParams({ ...micParams, reverb_enabled: 1, reverb_size: v })
                }
              />
            </div>
          </div>

          {/* Card 4: Censorship Bleep & Soundpad */}
          <div style={cardStyle}>
            <div style={cardTitleStyle}>
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Volume2 size={15} color="#eab308" /> Цензура «ПИИП» и Саундпад в Telegram
              </span>
            </div>

            <button
              onPointerDown={() => setBleep(true)}
              onPointerUp={() => setBleep(false)}
              onPointerLeave={() => bleepHeld && setBleep(false)}
              onPointerCancel={() => setBleep(false)}
              style={{
                padding: "13px 14px",
                borderRadius: 11,
                border: bleepHeld
                  ? "2px solid #f43f5e"
                  : "1px solid rgba(244,63,94,0.65)",
                background: bleepHeld
                  ? "linear-gradient(135deg, rgba(244,63,94,0.45), rgba(234,179,8,0.35))"
                  : "linear-gradient(135deg, rgba(244,63,94,0.18), rgba(15,23,42,0.9))",
                color: "#fff",
                fontSize: 13,
                fontWeight: 800,
                cursor: "pointer",
                userSelect: "none",
              }}
            >
              {bleepHeld
                ? "🔊 ИДЁТ ПИИП 1000 ГЦ (ГОЛОС ЗАГЛУШЕН)!"
                : "🤬 ЗАЖМИ МЫШКОЙ — ЦЕНЗУРА «ПИИП» (1000 Гц)"}
            </button>

            <div style={{ fontSize: 11, color: "#94a3b8", fontWeight: 700 }}>
              Встроенные звуки прямо в микрофон (работают без сторонних файлов):
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 7 }}>
              {[
                { id: "boom", label: "💥 Мега-Бум" },
                { id: "rimshot", label: "🥁 Ба-дум-тсс!" },
                { id: "airhorn", label: "📯 Горн (Airhorn)" },
                { id: "squelch", label: "📻 Пшш Рации" },
                { id: "ufo", label: "🛸 НЛО Лазер" },
                { id: "stop", label: "⏹ Стоп звука" },
              ].map((fx) => (
                <button
                  key={fx.id}
                  onClick={() => void invoke("trigger_mic_soundpad", { fxName: fx.id })}
                  style={{
                    padding: "8px 8px",
                    borderRadius: 8,
                    border: "1px solid rgba(56,189,248,0.3)",
                    background: "rgba(30,41,59,0.8)",
                    color: "#f8fafc",
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  {fx.label}
                </button>
              ))}
            </div>

            <div
              style={{
                padding: 9,
                borderRadius: 9,
                background: "rgba(9,13,22,0.85)",
                border: "1px solid rgba(148,163,184,0.16)",
                display: "flex",
                flexDirection: "column",
                gap: 7,
              }}
            >
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                <button
                  onClick={() => void handlePickWav()}
                  style={{ ...padBtnStyle, borderColor: "rgba(168,85,247,0.55)", color: "#e9d5ff" }}
                >
                  <FolderOpen size={13} /> Выбрать свой .WAV
                </button>
                <span style={{ fontSize: 11, color: "#94a3b8", flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {micStatus?.custom_wav_name || "Файл не выбран"}
                </span>
                <button
                  disabled={!micStatus?.custom_wav_name}
                  onClick={() => void invoke("trigger_mic_soundpad", { fxName: "custom" })}
                  style={{
                    ...padBtnStyle,
                    opacity: micStatus?.custom_wav_name ? 1 : 0.45,
                    borderColor: "rgba(16,185,129,0.6)",
                    color: "#6ee7b7",
                  }}
                >
                  <Play size={12} /> В эфир
                </button>
              </div>
              <MicSlider
                label="Громкость Саундпада в микрофоне"
                valueLabel={`${Math.round(micParams.soundpad_volume)}%`}
                value={micParams.soundpad_volume}
                min={0}
                max={150}
                onChange={(v) => onUpdateParams({ ...micParams, soundpad_volume: v })}
              />
            </div>
          </div>
        </div>
      </div>

      {/* Right Mic Telemetry Sidebar */}
      <aside
        style={{
          width: 245,
          flexShrink: 0,
          background: "#090d16",
          border: "1px solid rgba(148,163,184,0.16)",
          borderRadius: 14,
          padding: 12,
          display: "flex",
          flexDirection: "column",
          gap: 12,
        }}
      >
        <div style={{ fontSize: 12, fontWeight: 800, color: "#f8fafc", display: "flex", alignItems: "center", gap: 6 }}>
          <Waves size={15} color="#22d3ee" /> УРОВЕНЬ И ЗАДЕРЖКА
        </div>

        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: micStatus?.bridge_running ? "rgba(16,185,129,0.12)" : "rgba(15,23,42,0.8)",
            border: micStatus?.bridge_running
              ? "1px solid rgba(16,185,129,0.4)"
              : "1px solid rgba(148,163,184,0.16)",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <span style={{ fontSize: 10, color: "#94a3b8" }}>Общая задержка до Telegram:</span>
          <strong style={{ fontSize: 20, color: latencyMs < 15 ? "#34d399" : "#fbbf24" }}>
            {micStatus?.bridge_running ? `${latencyMs.toFixed(1)} мс` : "Ожидание"}
          </strong>
          <span style={{ fontSize: 10, color: "#64748b" }}>
            Event-driven WASAPI Pro Audio
          </span>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "#cbd5e1", marginBottom: 4 }}>
              <span>Вход микрофона</span>
              <strong>{inDb <= -60 ? "-∞" : `${inDb.toFixed(1)} dB`}</strong>
            </div>
            <div style={{ height: 8, borderRadius: 99, background: "#0f172a", overflow: "hidden" }}>
              <div style={{ width: `${inPct}%`, height: "100%", background: "#64748b", transition: "width 50ms linear" }} />
            </div>
          </div>

          <div>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "#cbd5e1", marginBottom: 4 }}>
              <span>Выход в Telegram (Hi-Fi)</span>
              <strong style={{ color: outDb > -1.0 ? "#fb7185" : "#22d3ee" }}>
                {outDb <= -60 ? "-∞" : `${outDb.toFixed(1)} dB`}
              </strong>
            </div>
            <div style={{ height: 8, borderRadius: 99, background: "#0f172a", overflow: "hidden" }}>
              <div
                style={{
                  width: `${outPct}%`,
                  height: "100%",
                  background: outDb > -1.0 ? "#f43f5e" : "#22d3ee",
                  transition: "width 50ms linear",
                }}
              />
            </div>
          </div>
        </div>

        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: "rgba(15,23,42,0.8)",
            border: "1px solid rgba(148,163,184,0.14)",
            display: "flex",
            flexDirection: "column",
            gap: 6,
            fontSize: 11,
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            <span style={{ color: "#94a3b8" }}>Шумодав (Gate):</span>
            <strong style={{ color: micTelemetry?.gate_open ? "#34d399" : "#64748b" }}>
              {micParams.gate_enabled === 0
                ? "ВЫКЛ"
                : micTelemetry?.gate_open
                ? "● ОТКРЫТ (Голос)"
                : "○ ТИШИНА"}
            </strong>
          </div>
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            <span style={{ color: "#94a3b8" }}>Лимитер (GR):</span>
            <strong style={{ color: (micTelemetry?.limiter_gr_db ?? 0) < -1.0 ? "#fb7185" : "#34d399" }}>
              {(micTelemetry?.limiter_gr_db ?? 0).toFixed(1)} дБ
            </strong>
          </div>
          <div style={{ display: "flex", justifyContent: "space-between" }}>
            <span style={{ color: "#94a3b8" }}>Подача в Telegram:</span>
            <strong style={{ color: micParams.mic_mute ? "#fb7185" : "#6ee7b7" }}>
              {micParams.mic_mute ? "ЗАМУЧЕН" : "В ЭФИРЕ"}
            </strong>
          </div>
        </div>

        <div style={{ marginTop: "auto", padding: 10, borderRadius: 10, background: "rgba(8,145,178,0.1)", border: "1px solid rgba(34,211,238,0.22)", fontSize: 10, color: "#cbd5e1", lineHeight: 1.45 }}>
          <strong>Подсказка для Telegram:</strong>
          <br />
          Настройки → Звук и видео → Устройство ввода → выберите <b>«Hi-Fi Cable Output (VB-Audio Hi-Fi Cable)»</b>.
        </div>
      </aside>
    </div>
  );
};

const selectStyle: React.CSSProperties = {
  background: "#0f172a",
  color: "#f8fafc",
  border: "1px solid rgba(56,189,248,0.35)",
  borderRadius: 8,
  padding: "4px 8px",
  fontSize: 11,
  fontWeight: 600,
  maxWidth: 260,
};

const padBtnStyle: React.CSSProperties = {
  padding: "6px 9px",
  borderRadius: 8,
  border: "1px solid rgba(148,163,184,0.28)",
  background: "rgba(30,41,59,0.85)",
  color: "#e2e8f0",
  fontSize: 11,
  fontWeight: 700,
  cursor: "pointer",
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
};
