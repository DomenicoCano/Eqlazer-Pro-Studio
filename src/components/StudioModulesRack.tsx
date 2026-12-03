import React, { useState } from "react";
import {
  AppAutoRule,
  BridgeStatus,
  DspParams,
  REVERB_PRESETS,
  StudioPreset,
} from "../types";
import { DeviceRoutingTab } from "./DeviceRoutingTab";
import { Flame, Sparkles, Box, Gauge, Speaker, Cpu } from "lucide-react";

interface StudioModulesRackProps {
  activeTab: "devices" | "bass_clarity" | "space" | "dynamics" | "autorules";
  onTabChange: (tab: "devices" | "bass_clarity" | "space" | "dynamics" | "autorules") => void;
  params: DspParams;
  presets: StudioPreset[];
  appRules: AppAutoRule[];
  autoProfileEnabled: boolean;
  autostartEnabled: boolean;
  bridge: BridgeStatus | null;
  installBusy: boolean;
  onUpdateParams: (next: DspParams) => void;
  onSetRouting: (outputDeviceId: string, swapLr: boolean) => void;
  onInstallVirtualSpeaker: () => void;
  onActivateVirtualDefault: () => void;
  onTriggerTest: (mode: "left" | "right" | "center" | "out_of_phase" | "sweep" | "stop") => void;
  onSaveAppRules: (rules: AppAutoRule[]) => void;
  onToggleAutoProfile: (enabled: boolean) => void;
  onToggleAutostart: (enabled: boolean) => void;
}

const SliderRow: React.FC<{
  label: string;
  valueLabel: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (v: number) => void;
  hint?: string;
}> = ({ label, valueLabel, value, min, max, step = 1, onChange, hint }) => (
  <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
    <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11 }}>
      <span style={{ color: "#cbd5e1", fontWeight: 600 }} title={hint}>
        {label}
      </span>
      <span style={{ color: "#22d3ee", fontWeight: 700 }}>{valueLabel}</span>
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

export const StudioModulesRack: React.FC<StudioModulesRackProps> = ({
  activeTab,
  onTabChange,
  params,
  presets,
  appRules,
  autoProfileEnabled,
  autostartEnabled,
  bridge,
  installBusy,
  onUpdateParams,
  onSetRouting,
  onInstallVirtualSpeaker,
  onActivateVirtualDefault,
  onTriggerTest,
  onSaveAppRules,
  onToggleAutoProfile,
  onToggleAutostart,
}) => {
  const [newProc, setNewProc] = useState("");
  const [newPresetId, setNewPresetId] = useState(presets[0]?.id ?? "edifier-halo-juicy");

  const tabs: { id: typeof activeTab; label: string; icon: React.ReactNode }[] = [
    { id: "devices", label: "Виртуальный Динамик и L↔R", icon: <Speaker size={14} /> },
    { id: "bass_clarity", label: "Суб-Бас, Эксайтер и Атака", icon: <Flame size={14} /> },
    { id: "space", label: "3D Сцена и Акустика", icon: <Box size={14} /> },
    { id: "dynamics", label: "Динамика, Тонкомпенсация и Лимитер", icon: <Gauge size={14} /> },
    { id: "autorules", label: "Авто-профили для игр и кино", icon: <Cpu size={14} /> },
  ];

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 10,
        background: "#090d16",
        border: "1px solid rgba(148,163,184,0.16)",
        borderRadius: 14,
        padding: 12,
      }}
    >
      {/* Tabs Header */}
      <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
        {tabs.map((t) => {
          const isAlert = t.id === "devices" && !(bridge?.vcable_is_default_output ?? false);
          const active = activeTab === t.id;
          return (
            <button
              key={t.id}
              onClick={() => onTabChange(t.id)}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "7px 12px",
                borderRadius: 9,
                border: isAlert
                  ? "1px solid rgba(245,158,11,0.75)"
                  : active
                  ? "1px solid rgba(34,211,238,0.5)"
                  : "1px solid rgba(148,163,184,0.15)",
                background: active
                  ? "linear-gradient(135deg, rgba(8,145,178,0.28), rgba(59,130,246,0.18))"
                  : isAlert
                  ? "rgba(245,158,11,0.16)"
                  : "rgba(15,23,42,0.75)",
                color: active ? "#f8fafc" : isAlert ? "#fde68a" : "#94a3b8",
                fontSize: 12,
                fontWeight: 700,
                cursor: "pointer",
              }}
            >
              {t.icon}
              {t.label}
            </button>
          );
        })}
      </div>

      {/* Tab Contents */}
      {activeTab === "devices" && (
        <DeviceRoutingTab
          bridge={bridge}
          params={params}
          installBusy={installBusy}
          autostartEnabled={autostartEnabled}
          onSetRouting={onSetRouting}
          onInstallVirtualSpeaker={onInstallVirtualSpeaker}
          onActivateVirtualDefault={onActivateVirtualDefault}
          onTriggerTest={onTriggerTest}
          onUpdateParams={onUpdateParams}
          onToggleAutostart={onToggleAutostart}
        />
      )}

      {activeTab === "bass_clarity" && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 12 }}>
          {/* Module 1: Psychoacoustic Sub-Bass */}
          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>Психоакустический Суб-Бас (2.0)</span>
              <input
                type="checkbox"
                checked={params.sub_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, sub_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#f43f5e" }}
              />
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              {[
                { id: 0, lbl: "2.0 Мониторы (MaxxBass)" },
                { id: 1, lbl: "Суб-октава" },
              ].map((m) => (
                <button
                  key={m.id}
                  onClick={() => onUpdateParams({ ...params, sub_mode: m.id })}
                  style={{
                    flex: 1,
                    padding: "5px 6px",
                    borderRadius: 7,
                    fontSize: 10,
                    fontWeight: 700,
                    cursor: "pointer",
                    border: params.sub_mode === m.id ? "1px solid #f43f5e" : "1px solid rgba(148,163,184,0.2)",
                    background: params.sub_mode === m.id ? "rgba(244,63,94,0.2)" : "#0f172a",
                    color: "#f1f5f9",
                  }}
                >
                  {m.lbl}
                </button>
              ))}
            </div>
            <SliderRow
              label="Глубина гармоник (Drive)"
              valueLabel={`${Math.round(params.sub_drive)}%`}
              value={params.sub_drive}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, sub_drive: v })}
            />
            <SliderRow
              label="Частота фундамента"
              valueLabel={`${Math.round(params.sub_freq_hz)} Гц`}
              value={params.sub_freq_hz}
              min={45}
              max={95}
              onChange={(v) => onUpdateParams({ ...params, sub_freq_hz: v })}
            />
            <SliderRow
              label="Защита диффузоров (Subsonic Cut)"
              valueLabel={params.subsonic_enabled ? `${Math.round(params.subsonic_cut_hz)} Гц` : "Выкл"}
              value={params.subsonic_cut_hz}
              min={20}
              max={55}
              onChange={(v) => onUpdateParams({ ...params, subsonic_enabled: 1, subsonic_cut_hz: v })}
            />
            <SliderRow
              label="Моно-фокус баса (ниже)"
              valueLabel={params.bass_mono_enabled ? `${Math.round(params.bass_mono_freq_hz)} Гц` : "Выкл"}
              value={params.bass_mono_freq_hz}
              min={60}
              max={200}
              onChange={(v) => onUpdateParams({ ...params, bass_mono_enabled: 1, bass_mono_freq_hz: v })}
            />
          </div>

          {/* Module 2: Transient Shaper */}
          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>Transient Shaper (Панч и Чёткость)</span>
              <input
                type="checkbox"
                checked={params.transient_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, transient_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#22d3ee" }}
              />
            </div>
            <p style={{ fontSize: 11, color: "#94a3b8", margin: 0, lineHeight: 1.4 }}>
              Выделяет атаки ударных, щипки струн и согласные голоса в реальном времени, делая подачу 2.0 мониторов быстрой и собранной.
            </p>
            <SliderRow
              label="Атака / Панч ударов"
              valueLabel={`${params.transient_attack > 0 ? "+" : ""}${Math.round(params.transient_attack)}%`}
              value={params.transient_attack}
              min={-100}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, transient_attack: v })}
            />
            <SliderRow
              label="Сустейн / Гулкость хвостов"
              valueLabel={`${params.transient_sustain > 0 ? "+" : ""}${Math.round(params.transient_sustain)}%`}
              value={params.transient_sustain}
              min={-100}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, transient_sustain: v })}
            />
          </div>

          {/* Module 3: Dual-Band Harmonic Exciter */}
          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span style={{ display: "flex", alignItems: "center", gap: 5 }}>
                <Sparkles size={14} color="#f59e0b" /> Эксайтер (Лампа + Воздух)
              </span>
              <input
                type="checkbox"
                checked={params.exciter_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, exciter_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#f59e0b" }}
              />
            </div>
            <SliderRow
              label="Ламповая теплота (НЧ/СЧ гармоники)"
              valueLabel={`${Math.round(params.exciter_warmth)}%`}
              value={params.exciter_warmth}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, exciter_warmth: v })}
            />
            <SliderRow
              label="Кристальный воздух (ВЧ 6–16 кГц)"
              valueLabel={`${Math.round(params.exciter_air)}%`}
              value={params.exciter_air}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, exciter_air: v })}
            />
            <SliderRow
              label="Умный De-Harsh (мягкие «С-Ц-Ш»)"
              valueLabel={`${Math.round(params.exciter_deharsh)}%`}
              value={params.exciter_deharsh}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, exciter_deharsh: v })}
            />
          </div>
        </div>
      )}

      {activeTab === "space" && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1.4fr", gap: 12 }}>
          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>3D Голографическая Сцена (Mid / Side)</span>
              <input
                type="checkbox"
                checked={params.spatial_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, spatial_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#a855f7" }}
              />
            </div>
            <SliderRow
              label="Ширина стереосцены (выше кроссовера)"
              valueLabel={`${Math.round(params.stereo_width)}%`}
              value={params.stereo_width}
              min={0}
              max={240}
              onChange={(v) => onUpdateParams({ ...params, stereo_width: v })}
            />
            <SliderRow
              label="Граница плотного моно-баса"
              valueLabel={`${Math.round(params.width_low_crossover_hz)} Гц`}
              value={params.width_low_crossover_hz}
              min={110}
              max={300}
              onChange={(v) => onUpdateParams({ ...params, width_low_crossover_hz: v })}
            />
            <SliderRow
              label="Глубина Хааса (отрыв звука от колонок)"
              valueLabel={`${Math.round(params.haas_depth)}%`}
              value={params.haas_depth}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, haas_depth: v })}
            />
          </div>

          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>Акустика Помещения (Студийный Hadamard FDN Reverb)</span>
              <input
                type="checkbox"
                checked={params.reverb_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, reverb_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#a855f7" }}
              />
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 7 }}>
              {REVERB_PRESETS.map((rp) => (
                <button
                  key={rp.id}
                  onClick={() => onUpdateParams({ ...params, reverb_enabled: 1, reverb_preset: rp.id })}
                  style={{
                    padding: "7px 8px",
                    borderRadius: 8,
                    textAlign: "left",
                    cursor: "pointer",
                    border:
                      params.reverb_preset === rp.id
                        ? "1px solid rgba(168,85,247,0.7)"
                        : "1px solid rgba(148,163,184,0.18)",
                    background:
                      params.reverb_preset === rp.id ? "rgba(168,85,247,0.22)" : "#0f172a",
                    color: "#f1f5f9",
                  }}
                >
                  <div style={{ fontSize: 11, fontWeight: 700 }}>{rp.name}</div>
                  <div style={{ fontSize: 10, color: "#94a3b8", marginTop: 2 }}>{rp.desc}</div>
                </button>
              ))}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10, marginTop: 4 }}>
              <SliderRow
                label="Уровень объёма (Mix)"
                valueLabel={`${params.reverb_mix.toFixed(1)}%`}
                value={params.reverb_mix}
                min={0}
                max={40}
                step={0.5}
                onChange={(v) => onUpdateParams({ ...params, reverb_mix: v })}
              />
              <SliderRow
                label="Размер зала"
                valueLabel={`${Math.round(params.reverb_size * 100)}%`}
                value={params.reverb_size}
                min={0.2}
                max={1.0}
                step={0.02}
                onChange={(v) => onUpdateParams({ ...params, reverb_size: v })}
              />
              <SliderRow
                label="Мягкость отражений"
                valueLabel={`${Math.round(params.reverb_damp * 100)}%`}
                value={params.reverb_damp}
                min={0.1}
                max={0.9}
                step={0.02}
                onChange={(v) => onUpdateParams({ ...params, reverb_damp: v })}
              />
            </div>
          </div>
        </div>
      )}

      {activeTab === "dynamics" && (
        <div style={{ display: "grid", gridTemplateColumns: "1.3fr 1fr", gap: 12 }}>
          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>3-полосный Мастеринг-Компрессор (Smart Glue + OTT Детали)</span>
              <input
                type="checkbox"
                checked={params.comp_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, comp_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#10b981" }}
              />
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <SliderRow
                label="Плотность склейки (Glue)"
                valueLabel={`${Math.round(params.comp_glue_amount)}%`}
                value={params.comp_glue_amount}
                min={0}
                max={100}
                onChange={(v) => onUpdateParams({ ...params, comp_glue_amount: v })}
              />
              <SliderRow
                label="Микродетали (Upward OTT)"
                valueLabel={`${Math.round(params.comp_upward_amount)}%`}
                value={params.comp_upward_amount}
                min={0}
                max={100}
                onChange={(v) => onUpdateParams({ ...params, comp_upward_amount: v })}
              />
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 10 }}>
              <SliderRow
                label="Баланс Низ"
                valueLabel={`${params.comp_low_gain_db > 0 ? "+" : ""}${params.comp_low_gain_db.toFixed(1)} дБ`}
                value={params.comp_low_gain_db}
                min={-6}
                max={6}
                step={0.2}
                onChange={(v) => onUpdateParams({ ...params, comp_low_gain_db: v })}
              />
              <SliderRow
                label="Баланс Середина"
                valueLabel={`${params.comp_mid_gain_db > 0 ? "+" : ""}${params.comp_mid_gain_db.toFixed(1)} дБ`}
                value={params.comp_mid_gain_db}
                min={-6}
                max={6}
                step={0.2}
                onChange={(v) => onUpdateParams({ ...params, comp_mid_gain_db: v })}
              />
              <SliderRow
                label="Баланс Верх"
                valueLabel={`${params.comp_high_gain_db > 0 ? "+" : ""}${params.comp_high_gain_db.toFixed(1)} дБ`}
                value={params.comp_high_gain_db}
                min={-6}
                max={6}
                step={0.2}
                onChange={(v) => onUpdateParams({ ...params, comp_high_gain_db: v })}
              />
            </div>
          </div>

          <div style={cardStyle}>
            <div style={cardHeadStyle}>
              <span>Ночная Тонкомпенсация ISO 226 & Лимитер</span>
              <input
                type="checkbox"
                checked={params.loudness_enabled !== 0}
                onChange={(e) => onUpdateParams({ ...params, loudness_enabled: e.target.checked ? 1 : 0 })}
                style={{ accentColor: "#22d3ee" }}
              />
            </div>
            <SliderRow
              label="Тонкомпенсация тихого звука (Fletcher-Munson)"
              valueLabel={`${Math.round(params.loudness_amount)}%`}
              value={params.loudness_amount}
              min={0}
              max={100}
              onChange={(v) => onUpdateParams({ ...params, loudness_amount: v })}
            />
            <SliderRow
              label="Входной Preamp"
              valueLabel={`${params.preamp_db > 0 ? "+" : ""}${params.preamp_db.toFixed(1)} дБ`}
              value={params.preamp_db}
              min={-18}
              max={12}
              step={0.2}
              onChange={(v) => onUpdateParams({ ...params, preamp_db: v })}
            />
            <SliderRow
              label="Brickwall Limiter (защита от перегруза и хрипа)"
              valueLabel={params.limiter_enabled ? `${params.limiter_ceiling_db.toFixed(2)} dBFS` : "Выкл"}
              value={params.limiter_ceiling_db}
              min={-3.0}
              max={-0.05}
              step={0.05}
              onChange={(v) => onUpdateParams({ ...params, limiter_enabled: 1, limiter_ceiling_db: v })}
            />
          </div>
        </div>
      )}

      {activeTab === "autorules" && (
        <div style={{ ...cardStyle, gap: 10 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <div>
              <div style={{ fontSize: 13, fontWeight: 700, color: "#f8fafc" }}>
                Автоматическое переключение пресета по активному окну
              </div>
              <div style={{ fontSize: 11, color: "#94a3b8" }}>
                Например: в плеере включится «Кинотеатр IMAX 3D», а в игре — «Игровой Радар».
              </div>
            </div>
            <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, fontWeight: 700, color: "#22d3ee", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={autoProfileEnabled}
                onChange={(e) => onToggleAutoProfile(e.target.checked)}
                style={{ accentColor: "#22d3ee" }}
              />
              Включить авто-переключение
            </label>
          </div>

          <div style={{ display: "flex", gap: 8 }}>
            <input
              type="text"
              placeholder="Имя процесса (например: spotify.exe или vlc.exe)"
              value={newProc}
              onChange={(e) => setNewProc(e.target.value)}
              style={{
                flex: 1,
                background: "#0f172a",
                border: "1px solid rgba(148,163,184,0.25)",
                borderRadius: 8,
                padding: "6px 10px",
                color: "#f8fafc",
                fontSize: 12,
              }}
            />
            <select
              value={newPresetId}
              onChange={(e) => setNewPresetId(e.target.value)}
              style={{
                background: "#0f172a",
                border: "1px solid rgba(148,163,184,0.25)",
                borderRadius: 8,
                padding: "6px 10px",
                color: "#f8fafc",
                fontSize: 12,
              }}
            >
              {presets.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            <button
              onClick={() => {
                const clean = newProc.trim();
                if (!clean) return;
                onSaveAppRules([
                  ...appRules.filter((r) => r.process_name.toLowerCase() !== clean.toLowerCase()),
                  { process_name: clean, preset_id: newPresetId, enabled: true },
                ]);
                setNewProc("");
              }}
              style={{
                padding: "6px 12px",
                borderRadius: 8,
                border: "1px solid rgba(34,211,238,0.45)",
                background: "rgba(34,211,238,0.18)",
                color: "#67e8f9",
                fontSize: 12,
                fontWeight: 700,
                cursor: "pointer",
              }}
            >
              + Добавить правило
            </button>
          </div>

          <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
            {appRules.map((r) => {
              const pName = presets.find((p) => p.id === r.preset_id)?.name ?? r.preset_id;
              return (
                <div
                  key={r.process_name}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    padding: "6px 10px",
                    borderRadius: 8,
                    background: "rgba(15,23,42,0.85)",
                    border: "1px solid rgba(148,163,184,0.18)",
                    fontSize: 11,
                  }}
                >
                  <input
                    type="checkbox"
                    checked={r.enabled}
                    onChange={(e) =>
                      onSaveAppRules(
                        appRules.map((x) =>
                          x.process_name === r.process_name ? { ...x, enabled: e.target.checked } : x
                        )
                      )
                    }
                  />
                  <strong style={{ color: "#f8fafc" }}>{r.process_name}</strong>
                  <span style={{ color: "#64748b" }}>→</span>
                  <span style={{ color: "#22d3ee" }}>{pName}</span>
                  <button
                    onClick={() => onSaveAppRules(appRules.filter((x) => x.process_name !== r.process_name))}
                    style={{
                      background: "transparent",
                      border: "none",
                      color: "#fb7185",
                      cursor: "pointer",
                      fontWeight: 700,
                    }}
                  >
                    ✕
                  </button>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
};

const cardStyle: React.CSSProperties = {
  display: "flex",
  flexDirection: "column",
  gap: 9,
  background: "rgba(15,23,42,0.65)",
  border: "1px solid rgba(148,163,184,0.14)",
  borderRadius: 12,
  padding: 12,
};

const cardHeadStyle: React.CSSProperties = {
  display: "flex",
  justifyContent: "space-between",
  alignItems: "center",
  fontSize: 12,
  fontWeight: 700,
  color: "#f8fafc",
};
