import React, { useEffect, useRef } from "react";
import { DspParams, TelemetrySnapshot } from "../types";

interface MetersSidebarProps {
  params: DspParams;
  telemetry: TelemetrySnapshot | null;
  onUpdate: (next: DspParams) => void;
}

const MeterBar: React.FC<{ label: string; db: number; color?: string }> = ({
  label,
  db,
  color = "#22d3ee",
}) => {
  const pct = Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
      <div style={{ display: "flex", justifyContent: "space-between", fontSize: 10, color: "#94a3b8" }}>
        <span>{label}</span>
        <span style={{ color: db > -0.5 ? "#fb7185" : "#e2e8f0", fontWeight: 600 }}>
          {db <= -60 ? "-∞" : `${db.toFixed(1)} dB`}
        </span>
      </div>
      <div style={{ height: 6, borderRadius: 99, background: "#0f172a", overflow: "hidden" }}>
        <div
          style={{
            width: `${pct}%`,
            height: "100%",
            borderRadius: 99,
            background: db > -1.0 ? "#f43f5e" : color,
            transition: "width 60ms linear",
          }}
        />
      </div>
    </div>
  );
};

export const MetersSidebar: React.FC<MetersSidebarProps> = ({ params, telemetry, onUpdate }) => {
  const vecCanvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = vecCanvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    const cx = w / 2;
    const cy = h / 2;
    const rad = w * 0.43;

    ctx.fillStyle = "#060911";
    ctx.fillRect(0, 0, w, h);

    // Radar rings & L/R axes
    ctx.strokeStyle = "rgba(148,163,184,0.16)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.arc(cx, cy, rad, 0, Math.PI * 2);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(cx, cy, rad * 0.5, 0, Math.PI * 2);
    ctx.stroke();

    ctx.beginPath();
    ctx.moveTo(cx - rad * 0.72, cy - rad * 0.72);
    ctx.lineTo(cx + rad * 0.72, cy + rad * 0.72);
    ctx.moveTo(cx + rad * 0.72, cy - rad * 0.72);
    ctx.lineTo(cx - rad * 0.72, cy + rad * 0.72);
    ctx.stroke();

    ctx.fillStyle = "rgba(148,163,184,0.55)";
    ctx.font = "bold 9px Inter, sans-serif";
    ctx.fillText("L", cx - rad * 0.85, cy - rad * 0.72);
    ctx.fillText("R", cx + rad * 0.72, cy - rad * 0.72);
    ctx.fillText("M", cx - 4, 12);

    if (telemetry && telemetry.vectorscope.length > 1) {
      ctx.beginPath();
      telemetry.vectorscope.forEach(([sx, sy], i) => {
        const px = cx + sx * rad * 0.95;
        const py = cy - sy * rad * 0.95;
        if (i === 0) ctx.moveTo(px, py);
        else ctx.lineTo(px, py);
      });
      ctx.strokeStyle = params.master_enabled ? "rgba(34,211,238,0.8)" : "rgba(148,163,184,0.5)";
      ctx.lineWidth = 1.4;
      ctx.stroke();
    }
  }, [telemetry, params.master_enabled]);

  const corr = telemetry?.phase_corr ?? 1.0;
  const corrPct = ((corr + 1) / 2) * 100;

  return (
    <aside
      style={{
        width: 245,
        flexShrink: 0,
        display: "flex",
        flexDirection: "column",
        gap: 10,
        background: "#090d16",
        border: "1px solid rgba(148,163,184,0.16)",
        borderRadius: 14,
        padding: 12,
      }}
    >
      {/* Big A/B Compare Button */}
      <button
        onClick={() => onUpdate({ ...params, master_enabled: params.master_enabled ? 0 : 1 })}
        style={{
          padding: "11px 12px",
          borderRadius: 12,
          border: params.master_enabled
            ? "1px solid rgba(34,211,238,0.55)"
            : "1px solid rgba(244,63,94,0.55)",
          background: params.master_enabled
            ? "linear-gradient(135deg, rgba(8,145,178,0.32), rgba(16,185,129,0.22))"
            : "rgba(244,63,94,0.14)",
          color: "#f8fafc",
          fontWeight: 800,
          fontSize: 12,
          cursor: "pointer",
          boxShadow: params.master_enabled ? "0 0 18px rgba(34,211,238,0.18)" : "none",
        }}
      >
        {params.master_enabled ? "● ПОСЛЕ (Eqlazer ВКЛ)" : "○ ДО (Чистый звук)"}
      </button>

      <label
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          fontSize: 11,
          color: "#cbd5e1",
          cursor: "pointer",
          padding: "4px 6px",
          background: "rgba(15,23,42,0.7)",
          borderRadius: 8,
        }}
      >
        <span>Равная громкость A/B</span>
        <input
          type="checkbox"
          checked={params.loudness_match_bypass !== 0}
          onChange={(e) =>
            onUpdate({ ...params, loudness_match_bypass: e.target.checked ? 1 : 0 })
          }
          style={{ accentColor: "#22d3ee" }}
        />
      </label>

      {/* Stereo Vectorscope */}
      <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 6 }}>
        <div style={{ fontSize: 11, fontWeight: 700, color: "#94a3b8", width: "100%" }}>
          Стерео-Векторскоп 2.0
        </div>
        <canvas
          ref={vecCanvasRef}
          width={205}
          height={145}
          style={{
            borderRadius: 10,
            border: "1px solid rgba(148,163,184,0.14)",
          }}
        />
        <div style={{ width: "100%", display: "flex", flexDirection: "column", gap: 3 }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 10, color: "#94a3b8" }}>
            <span>Фаза (-1..+1)</span>
            <span style={{ color: corr < 0 ? "#fb7185" : "#34d399", fontWeight: 700 }}>
              {corr.toFixed(2)}
            </span>
          </div>
          <div style={{ position: "relative", height: 6, borderRadius: 99, background: "#0f172a" }}>
            <div
              style={{
                position: "absolute",
                left: "50%",
                top: 0,
                bottom: 0,
                width: 1,
                background: "rgba(255,255,255,0.3)",
              }}
            />
            <div
              style={{
                position: "absolute",
                left: `${Math.max(4, Math.min(96, corrPct))}%`,
                top: -2,
                width: 8,
                height: 10,
                transform: "translateX(-50%)",
                borderRadius: 3,
                background: corr < 0 ? "#fb7185" : "#34d399",
              }}
            />
          </div>
        </div>
      </div>

      {/* Levels */}
      <div style={{ display: "flex", flexDirection: "column", gap: 7, marginTop: 2 }}>
        <MeterBar label="Вход L" db={telemetry?.in_peak_l_db ?? -60} color="#64748b" />
        <MeterBar label="Вход R" db={telemetry?.in_peak_r_db ?? -60} color="#64748b" />
        <MeterBar label="Выход L (Монитор)" db={telemetry?.out_peak_l_db ?? -60} color="#22d3ee" />
        <MeterBar label="Выход R (Монитор)" db={telemetry?.out_peak_r_db ?? -60} color="#a855f7" />
      </div>

      {/* Loudness + Gain Reduction */}
      <div
        style={{
          marginTop: "auto",
          padding: 9,
          borderRadius: 10,
          background: "rgba(15,23,42,0.8)",
          border: "1px solid rgba(148,163,184,0.12)",
          display: "flex",
          flexDirection: "column",
          gap: 6,
          fontSize: 11,
        }}
      >
        <div style={{ display: "flex", justifyContent: "space-between" }}>
          <span style={{ color: "#94a3b8" }}>Громкость LUFS:</span>
          <strong style={{ color: "#38bdf8" }}>
            {(telemetry?.lufs_short ?? -60).toFixed(1)} LUFS
          </strong>
        </div>
        <div style={{ display: "flex", justifyContent: "space-between" }}>
          <span style={{ color: "#94a3b8" }}>Лимитер (GR):</span>
          <strong style={{ color: (telemetry?.gr_limiter_db ?? 0) < -0.5 ? "#fb7185" : "#10b981" }}>
            {(telemetry?.gr_limiter_db ?? 0).toFixed(1)} дБ
          </strong>
        </div>
        <div style={{ display: "flex", justifyContent: "space-between", fontSize: 10, color: "#94a3b8" }}>
          <span>Компр. Н/С/В:</span>
          <span>
            {(telemetry?.gr_low_db ?? 0).toFixed(1)} / {(telemetry?.gr_mid_db ?? 0).toFixed(1)} /{" "}
            {(telemetry?.gr_high_db ?? 0).toFixed(1)}
          </span>
        </div>
      </div>
    </aside>
  );
};
