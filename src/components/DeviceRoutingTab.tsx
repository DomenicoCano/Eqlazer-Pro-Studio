import React from "react";
import { BridgeStatus, DspParams } from "../types";
import {
  ArrowLeftRight,
  CheckCircle2,
  Download,
  Radio,
  Rocket,
  Speaker,
  Square,
  Volume2,
  Zap,
} from "lucide-react";

interface DeviceRoutingTabProps {
  bridge: BridgeStatus | null;
  params: DspParams;
  installBusy: boolean;
  autostartEnabled: boolean;
  onSetRouting: (outputDeviceId: string, swapLr: boolean) => void;
  onInstallVirtualSpeaker: () => void;
  onActivateVirtualDefault: () => void;
  onTriggerTest: (mode: "left" | "right" | "center" | "out_of_phase" | "sweep" | "stop") => void;
  onUpdateParams: (next: DspParams) => void;
  onToggleAutostart: (enabled: boolean) => void;
}

export const DeviceRoutingTab: React.FC<DeviceRoutingTabProps> = ({
  bridge,
  params,
  installBusy,
  autostartEnabled,
  onSetRouting,
  onInstallVirtualSpeaker,
  onActivateVirtualDefault,
  onTriggerTest,
  onUpdateParams,
  onToggleAutostart,
}) => {
  const sweepHz = bridge?.current_sweep_hz ?? 0;

  return (
    <div style={{ display: "grid", gridTemplateColumns: "1.35fr 1fr", gap: 14 }}>
      {/* Left: Virtual Speaker -> Physical 2.0 Monitors Routing */}
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          gap: 10,
          background: "rgba(15,23,42,0.65)",
          border: "1px solid rgba(148,163,184,0.14)",
          borderRadius: 12,
          padding: 12,
        }}
      >
        <div>
          <div style={{ fontSize: 13, fontWeight: 700, color: "#f8fafc" }}>
            Виртуальный Динамик → Ваши мониторы 2.0 (без Equalizer APO)
          </div>
          <div style={{ fontSize: 11, color: "#94a3b8", marginTop: 2 }}>
            Все звуки ПК приходят в Виртуальный Динамик, мгновенно проходят нашу обработку (разворот L↔R + эквалайзер + 3D) и идут прямо в выбранные колонки.
          </div>
        </div>

        {/* Step 1: Virtual Speaker Driver Box */}
        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: bridge?.vcable_is_default_output
              ? "rgba(16,185,129,0.12)"
              : "rgba(245,158,11,0.14)",
            border: bridge?.vcable_is_default_output
              ? "1px solid rgba(16,185,129,0.45)"
              : "1px solid rgba(245,158,11,0.55)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
          }}
        >
          <div>
            <div style={{ fontSize: 12, fontWeight: 700, color: "#f8fafc", display: "flex", alignItems: "center", gap: 6 }}>
              {bridge?.vcable_is_default_output ? (
                <>
                  <CheckCircle2 size={15} color="#34d399" />
                  Перехват всех звуков активен ({bridge.virtual_device_name})
                </>
              ) : bridge?.vcable_installed ? (
                <>Виртуальный динамик установлен, но не выбран по умолчанию в Windows</>
              ) : (
                <>Установите Виртуальный Динамик (VB-CABLE) для перехвата музыки, игр и браузера</>
              )}
            </div>
            <div style={{ fontSize: 10, color: "#94a3b8", marginTop: 2 }}>
              Громкость с клавиатуры и Windows автоматически синхронизируется с EDIFIER Halo 2.0.
            </div>
          </div>

          {!bridge?.vcable_installed ? (
            <button
              disabled={installBusy}
              onClick={onInstallVirtualSpeaker}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "8px 12px",
                borderRadius: 9,
                border: "1px solid rgba(245,158,11,0.8)",
                background: "rgba(245,158,11,0.24)",
                color: "#fde68a",
                fontSize: 11,
                fontWeight: 700,
                cursor: installBusy ? "wait" : "pointer",
                whiteSpace: "nowrap",
              }}
            >
              <Download size={14} />
              {installBusy ? "Устанавливаю..." : "⚡ Установить в 1 клик"}
            </button>
          ) : !bridge.vcable_is_default_output ? (
            <button
              onClick={onActivateVirtualDefault}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 6,
                padding: "8px 12px",
                borderRadius: 9,
                border: "1px solid rgba(34,211,238,0.7)",
                background: "rgba(34,211,238,0.22)",
                color: "#e0f2fe",
                fontSize: 11,
                fontWeight: 700,
                cursor: "pointer",
                whiteSpace: "nowrap",
              }}
            >
              <Zap size={14} /> Включить перехват
            </button>
          ) : null}
        </div>

        {/* Step 2: Select Physical Output Speaker + Instant L <-> R Swap */}
        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: "rgba(9,13,22,0.78)",
            border: "1px solid rgba(148,163,184,0.16)",
            display: "flex",
            flexDirection: "column",
            gap: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
            <label style={{ fontSize: 12, fontWeight: 700, color: "#e2e8f0", display: "flex", alignItems: "center", gap: 6 }}>
              <Speaker size={15} color="#22d3ee" /> Выводить звук на динамики:
            </label>
            <select
              value={bridge?.output_device_id ?? ""}
              onChange={(e) => onSetRouting(e.target.value, bridge?.swap_lr ?? true)}
              style={{
                flex: 1,
                maxWidth: 340,
                background: "#0f172a",
                color: "#f8fafc",
                border: "1px solid rgba(56,189,248,0.35)",
                borderRadius: 8,
                padding: "6px 10px",
                fontSize: 12,
                fontWeight: 600,
              }}
            >
              {(bridge?.physical_devices ?? []).map((d) => (
                <option key={d.id} value={d.id}>
                  {d.display_name}
                </option>
              ))}
            </select>
          </div>

          <button
            onClick={() =>
              bridge && onSetRouting(bridge.output_device_id, !bridge.swap_lr)
            }
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              gap: 8,
              padding: "9px 14px",
              borderRadius: 9,
              border: bridge?.swap_lr
                ? "1px solid rgba(34,211,238,0.65)"
                : "1px solid rgba(148,163,184,0.28)",
              background: bridge?.swap_lr
                ? "linear-gradient(135deg, rgba(8,145,178,0.28), rgba(34,211,238,0.16))"
                : "rgba(15,23,42,0.85)",
              color: bridge?.swap_lr ? "#67e8f9" : "#cbd5e1",
              fontSize: 12,
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            <ArrowLeftRight size={15} />
            {bridge?.swap_lr
              ? "Стерео развёрнуто: Левый ↔ Правый динамик (ВКЛ)"
              : "Поменять местами Левый ↔ Правый динамик (ВЫКЛ)"}
          </button>

          {bridge?.last_error && (
            <div style={{ fontSize: 11, color: "#fda4af" }}>
              Ошибка аудио-моста: {bridge.last_error}
            </div>
          )}
        </div>

        {/* Step 3: Windows Autostart Toggle (Eco Tray Mode, 0% GPU) */}
        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: autostartEnabled ? "rgba(16,185,129,0.10)" : "rgba(15,23,42,0.8)",
            border: autostartEnabled
              ? "1px solid rgba(16,185,129,0.4)"
              : "1px solid rgba(148,163,184,0.18)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
          }}
        >
          <div>
            <div style={{ fontSize: 12, fontWeight: 700, color: "#f8fafc", display: "flex", alignItems: "center", gap: 6 }}>
              <Rocket size={14} color={autostartEnabled ? "#34d399" : "#94a3b8"} />
              Запускать при старте Windows (тихо в трее)
            </div>
            <div style={{ fontSize: 10, color: "#94a3b8", marginTop: 2 }}>
              При включении ПК сразу запускается только звуковой движок (~20 МБ ОЗУ, 0% GPU, без всплывающего окна).
            </div>
          </div>

          <button
            onClick={() => onToggleAutostart(!autostartEnabled)}
            style={{
              padding: "7px 14px",
              borderRadius: 9,
              border: autostartEnabled
                ? "1px solid rgba(16,185,129,0.65)"
                : "1px solid rgba(148,163,184,0.3)",
              background: autostartEnabled
                ? "rgba(16,185,129,0.22)"
                : "rgba(30,41,59,0.85)",
              color: autostartEnabled ? "#6ee7b7" : "#cbd5e1",
              fontSize: 11,
              fontWeight: 800,
              cursor: "pointer",
              whiteSpace: "nowrap",
            }}
          >
            {autostartEnabled ? "ВКЛ • Активно" : "ВЫКЛ • Включить"}
          </button>
        </div>
      </div>

      {/* Right: Built-in Rust DSP Monitor Tests + Time Alignment */}
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          gap: 10,
          background: "rgba(15,23,42,0.65)",
          border: "1px solid rgba(148,163,184,0.14)",
          borderRadius: 12,
          padding: 12,
        }}
      >
        <div>
          <div style={{ fontSize: 13, fontWeight: 700, color: "#f8fafc", display: "flex", alignItems: "center", gap: 6 }}>
            <Radio size={15} color="#22d3ee" />
            Проверка мониторов 2.0 (прямо через DSP)
          </div>
          <div style={{ fontSize: 11, color: "#94a3b8", marginTop: 2 }}>
            Тест проходит через ваш разворот L↔R и эквалайзер напрямую в колонки — работает даже без драйвера.
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 7, marginTop: 8 }}>
            <button onClick={() => onTriggerTest("left")} style={testBtnStyle}>
              <Volume2 size={13} /> Левый край стола (L)
            </button>
            <button onClick={() => onTriggerTest("right")} style={testBtnStyle}>
              <Volume2 size={13} /> Правый край стола (R)
            </button>
            <button onClick={() => onTriggerTest("center")} style={testBtnStyle}>
              🎯 Фантомный Центр
            </button>
            <button onClick={() => onTriggerTest("out_of_phase")} style={testBtnStyle}>
              🔄 Тест Противофазы
            </button>
          </div>

          <div style={{ display: "flex", gap: 7, marginTop: 7 }}>
            <button
              onClick={() => onTriggerTest("sweep")}
              style={{ ...testBtnStyle, flex: 1, borderColor: "rgba(244,63,94,0.45)" }}
            >
              〰️ Свип поиска гула стола (30–250 Гц){sweepHz > 0 ? `: ${sweepHz} Гц` : ""}
            </button>
            <button
              onClick={() => onTriggerTest("stop")}
              style={{ ...testBtnStyle, width: 42, justifyContent: "center" }}
              title="Остановить тест"
            >
              <Square size={12} />
            </button>
          </div>
        </div>

        {/* Millimeter Time Alignment */}
        <div
          style={{
            padding: 10,
            borderRadius: 10,
            background: "rgba(9,13,22,0.8)",
            border: "1px solid rgba(148,163,184,0.12)",
            display: "flex",
            flexDirection: "column",
            gap: 8,
          }}
        >
          <div style={{ fontSize: 11, fontWeight: 700, color: "#cbd5e1" }}>
            Точная центровка посадки (Задержка до 0.01 мс / 3 мм)
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10, fontSize: 11 }}>
            <div>
              <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 3 }}>
                <span style={{ color: "#94a3b8" }}>Задержка L:</span>
                <span style={{ color: "#22d3ee" }}>
                  {params.delay_left_ms.toFixed(2)} мс ({Math.round(params.delay_left_ms * 34.3)} см)
                </span>
              </div>
              <input
                type="range"
                className="studio-slider"
                min={0}
                max={4.0}
                step={0.02}
                value={params.delay_left_ms}
                onChange={(e) => onUpdateParams({ ...params, delay_left_ms: Number(e.target.value) })}
              />
            </div>

            <div>
              <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 3 }}>
                <span style={{ color: "#94a3b8" }}>Задержка R:</span>
                <span style={{ color: "#a855f7" }}>
                  {params.delay_right_ms.toFixed(2)} мс ({Math.round(params.delay_right_ms * 34.3)} см)
                </span>
              </div>
              <input
                type="range"
                className="studio-slider"
                min={0}
                max={4.0}
                step={0.02}
                value={params.delay_right_ms}
                onChange={(e) => onUpdateParams({ ...params, delay_right_ms: Number(e.target.value) })}
              />
            </div>
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10, fontSize: 11 }}>
            <span style={{ color: "#94a3b8", whiteSpace: "nowrap" }}>Баланс L/R:</span>
            <input
              type="range"
              className="studio-slider"
              min={-0.6}
              max={0.6}
              step={0.02}
              value={params.balance}
              onChange={(e) => onUpdateParams({ ...params, balance: Number(e.target.value) })}
            />
            <span style={{ minWidth: 44, textAlign: "right", color: "#e2e8f0" }}>
              {params.balance === 0
                ? "Центр"
                : params.balance < 0
                ? `L ${Math.round(-params.balance * 100)}%`
                : `R ${Math.round(params.balance * 100)}%`}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};

const testBtnStyle: React.CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 5,
  padding: "6px 9px",
  borderRadius: 8,
  border: "1px solid rgba(56,189,248,0.28)",
  background: "rgba(30,41,59,0.75)",
  color: "#e2e8f0",
  fontSize: 11,
  fontWeight: 600,
  cursor: "pointer",
};
