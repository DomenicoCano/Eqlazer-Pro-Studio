import React, { useEffect, useRef, useState } from "react";
import {
  DspParams,
  EqBandParams,
  EqCurveResponse,
  FILTER_TYPE_LABELS,
  PLACEMENT_LABELS,
  TelemetrySnapshot,
} from "../types";
import { Headphones, Sliders, Activity } from "lucide-react";

interface SpectrumEqCanvasProps {
  params: DspParams;
  telemetry: TelemetrySnapshot | null;
  eqCurve: EqCurveResponse | null;
  onUpdate: (next: DspParams) => void;
  forceGraphicMode?: boolean;
}

const MIN_FREQ = 20;
const MAX_FREQ = 20000;
const DB_RANGE = 18; // -18 .. +18 dB for EQ curve
const SPEC_MIN_DB = -90;
const SPEC_MAX_DB = 0;

const GRAPHIC_15_BANDS = [25, 40, 63, 100, 160, 250, 400, 630, 1000, 1600, 2500, 4000, 6300, 10000, 16000];

const BAND_COLORS = [
  "#f43f5e",
  "#fb7185",
  "#f59e0b",
  "#fbbf24",
  "#a3e635",
  "#34d399",
  "#2dd4bf",
  "#22d3ee",
  "#38bdf8",
  "#818cf8",
  "#a855f7",
  "#e879f9",
];

function freqToX(freq: number, width: number): number {
  const t = Math.log10(Math.max(MIN_FREQ, Math.min(MAX_FREQ, freq)) / MIN_FREQ) / Math.log10(MAX_FREQ / MIN_FREQ);
  return t * width;
}

function xToFreq(x: number, width: number): number {
  const t = Math.max(0, Math.min(1, x / Math.max(1, width)));
  return MIN_FREQ * Math.pow(MAX_FREQ / MIN_FREQ, t);
}

function gainToY(db: number, height: number): number {
  const t = (DB_RANGE - Math.max(-DB_RANGE, Math.min(DB_RANGE, db))) / (2 * DB_RANGE);
  return t * height;
}

function yToGain(y: number, height: number): number {
  const t = Math.max(0, Math.min(1, y / Math.max(1, height)));
  return DB_RANGE - t * (2 * DB_RANGE);
}

function specDbToY(db: number, height: number): number {
  const clamped = Math.max(SPEC_MIN_DB, Math.min(SPEC_MAX_DB, db));
  const t = (SPEC_MAX_DB - clamped) / (SPEC_MAX_DB - SPEC_MIN_DB);
  return t * height;
}

export const SpectrumEqCanvas: React.FC<SpectrumEqCanvasProps> = ({
  params,
  telemetry,
  eqCurve,
  onUpdate,
  forceGraphicMode,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [selectedBand, setSelectedBand] = useState<number>(2); // Desk de-mud band selected initially
  const [draggingBand, setDraggingBand] = useState<number | null>(null);
  const [graphicMode, setGraphicMode] = useState<boolean>(false);
  const peakHoldRef = useRef<number[]>([]);

  useEffect(() => {
    if (forceGraphicMode !== undefined) {
      setGraphicMode(forceGraphicMode);
    }
  }, [forceGraphicMode]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container || graphicMode) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = container.getBoundingClientRect();
    const w = Math.max(300, Math.floor(rect.width));
    const h = Math.max(200, Math.floor(rect.height));
    if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
    }

    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.save();
    ctx.scale(dpr, dpr);

    // Background
    const bgGrad = ctx.createLinearGradient(0, 0, 0, h);
    bgGrad.addColorStop(0, "#090d16");
    bgGrad.addColorStop(1, "#05070c");
    ctx.fillStyle = bgGrad;
    ctx.fillRect(0, 0, w, h);

    // Frequency & dB grid
    const gridFreqs = [30, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 16000];
    ctx.lineWidth = 1;
    ctx.font = "10px Inter, Segoe UI, sans-serif";
    ctx.textBaseline = "bottom";

    for (const gf of gridFreqs) {
      const gx = Math.round(freqToX(gf, w)) + 0.5;
      ctx.strokeStyle = gf === 100 || gf === 1000 || gf === 10000 ? "rgba(148,163,184,0.16)" : "rgba(148,163,184,0.07)";
      ctx.beginPath();
      ctx.moveTo(gx, 0);
      ctx.lineTo(gx, h);
      ctx.stroke();
      ctx.fillStyle = "rgba(148,163,184,0.55)";
      const lbl = gf >= 1000 ? `${gf / 1000}k` : `${gf}`;
      ctx.fillText(lbl, gx + 4, h - 4);
    }

    for (const db of [-12, -6, 0, 6, 12]) {
      const gy = Math.round(gainToY(db, h)) + 0.5;
      ctx.strokeStyle = db === 0 ? "rgba(148,163,184,0.28)" : "rgba(148,163,184,0.08)";
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(w, gy);
      ctx.stroke();
      ctx.fillStyle = "rgba(148,163,184,0.5)";
      ctx.fillText(`${db > 0 ? "+" : ""}${db} dB`, 6, gy - 2);
    }

    // Dual Real-Time Spectrum: Pre-DSP (outline) & Post-DSP (glowing fill)
    if (telemetry && telemetry.post_spectrum_db.length > 4) {
      const bins = telemetry.post_spectrum_db.length;
      if (peakHoldRef.current.length !== bins) {
        peakHoldRef.current = [...telemetry.post_spectrum_db];
      }

      // Pre-DSP outline
      ctx.beginPath();
      for (let i = 0; i < bins; i++) {
        const t = i / (bins - 1);
        const f = 20 * Math.pow(1000, t);
        const x = freqToX(f, w);
        const y = specDbToY(telemetry.pre_spectrum_db[i], h);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = "rgba(148, 163, 184, 0.32)";
      ctx.lineWidth = 1.25;
      ctx.stroke();

      // Post-DSP filled spectrum
      ctx.beginPath();
      ctx.moveTo(0, h);
      for (let i = 0; i < bins; i++) {
        const t = i / (bins - 1);
        const f = 20 * Math.pow(1000, t);
        const x = freqToX(f, w);
        const val = telemetry.post_spectrum_db[i];
        peakHoldRef.current[i] = Math.max(val, peakHoldRef.current[i] - 0.35);
        const y = specDbToY(val, h);
        ctx.lineTo(x, y);
      }
      ctx.lineTo(w, h);
      ctx.closePath();

      const specGrad = ctx.createLinearGradient(0, 0, w, 0);
      specGrad.addColorStop(0, "rgba(244, 63, 94, 0.24)");
      specGrad.addColorStop(0.45, "rgba(34, 211, 238, 0.26)");
      specGrad.addColorStop(1, "rgba(168, 85, 247, 0.26)");
      ctx.fillStyle = specGrad;
      ctx.fill();

      // Peak hold line
      ctx.beginPath();
      for (let i = 0; i < bins; i++) {
        const t = i / (bins - 1);
        const f = 20 * Math.pow(1000, t);
        const x = freqToX(f, w);
        const y = specDbToY(peakHoldRef.current[i], h);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = "rgba(56, 189, 248, 0.45)";
      ctx.lineWidth = 1;
      ctx.stroke();
    }

    // Composite EQ Curve
    if (eqCurve && eqCurve.freqs.length > 2) {
      const n = eqCurve.freqs.length;

      // Side curve (dashed purple) if any Side band exists
      const hasSide = params.bands.some((b) => b.enabled !== 0 && b.placement === 2 && Math.abs(b.gain_db) > 0.1);
      if (hasSide) {
        ctx.beginPath();
        for (let i = 0; i < n; i++) {
          const x = freqToX(eqCurve.freqs[i], w);
          const y = gainToY(eqCurve.side_db[i], h);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.setLineDash([4, 4]);
        ctx.strokeStyle = "rgba(168, 85, 247, 0.65)";
        ctx.lineWidth = 1.5;
        ctx.stroke();
        ctx.setLineDash([]);
      }

      // Main EQ Curve + shaded fill to 0 dB line
      const zeroY = gainToY(0, h);
      ctx.beginPath();
      ctx.moveTo(freqToX(eqCurve.freqs[0], w), zeroY);
      for (let i = 0; i < n; i++) {
        ctx.lineTo(freqToX(eqCurve.freqs[i], w), gainToY(eqCurve.total_db[i], h));
      }
      ctx.lineTo(freqToX(eqCurve.freqs[n - 1], w), zeroY);
      ctx.closePath();
      ctx.fillStyle = params.master_enabled ? "rgba(34, 211, 238, 0.12)" : "rgba(100,116,139,0.08)";
      ctx.fill();

      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const x = freqToX(eqCurve.freqs[i], w);
        const y = gainToY(eqCurve.total_db[i], h);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      if (params.master_enabled) {
        ctx.strokeStyle = "rgba(34,211,238,0.18)";
        ctx.lineWidth = 7;
        ctx.stroke();
      }
      ctx.strokeStyle = params.master_enabled ? "#22d3ee" : "#64748b";
      ctx.lineWidth = 2.5;
      ctx.stroke();
    }

    // 12 Interactive Nodes
    params.bands.forEach((b, idx) => {
      const bx = freqToX(b.freq_hz, w);
      const by = gainToY(b.filter_type === 3 || b.filter_type === 4 ? 0 : b.gain_db, h);
      const active = b.enabled !== 0 && params.eq_enabled !== 0;
      const isSel = idx === selectedBand;
      const col = BAND_COLORS[idx % BAND_COLORS.length];

      if (isSel) {
        ctx.beginPath();
        ctx.arc(bx, by, 14, 0, Math.PI * 2);
        ctx.fillStyle = `${col}33`;
        ctx.fill();
      }

      ctx.beginPath();
      ctx.arc(bx, by, isSel ? 9 : 7, 0, Math.PI * 2);
      ctx.fillStyle = active ? col : "#334155";
      ctx.fill();
      ctx.lineWidth = isSel ? 2.5 : 1.5;
      ctx.strokeStyle = isSel ? "#ffffff" : "#090d16";
      ctx.stroke();

      ctx.fillStyle = active ? "#05070c" : "#cbd5e1";
      ctx.font = "bold 9px Inter, sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(String(idx + 1), bx, by + 0.5);
      ctx.textAlign = "left";
    });

    ctx.restore();
  }, [params, telemetry, eqCurve, selectedBand, graphicMode]);

  const updateBand = (idx: number, patch: Partial<EqBandParams>) => {
    const bands = params.bands.map((b, i) => (i === idx ? { ...b, ...patch } : b));
    onUpdate({ ...params, bands });
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;

    let bestIdx = -1;
    let bestDist = 26;
    params.bands.forEach((b, idx) => {
      const bx = freqToX(b.freq_hz, rect.width);
      const by = gainToY(b.filter_type === 3 || b.filter_type === 4 ? 0 : b.gain_db, rect.height);
      const d = Math.hypot(px - bx, py - by);
      if (d < bestDist) {
        bestDist = d;
        bestIdx = idx;
      }
    });

    if (bestIdx >= 0) {
      setSelectedBand(bestIdx);
      setDraggingBand(bestIdx);
      canvas.setPointerCapture(e.pointerId);
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (draggingBand === null || !canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;
    const freq = Math.round(xToFreq(px, rect.width));
    const gain = Math.round(yToGain(py, rect.height) * 10) / 10;
    updateBand(draggingBand, {
      enabled: 1,
      freq_hz: Math.max(20, Math.min(20000, freq)),
      gain_db: Math.max(-18, Math.min(18, gain)),
    });
  };

  const handlePointerUp = () => {
    setDraggingBand(null);
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    e.preventDefault();
    const b = params.bands[selectedBand];
    const factor = e.deltaY < 0 ? 1.12 : 0.89;
    const nextQ = Math.max(0.25, Math.min(14, Math.round(b.q * factor * 100) / 100));
    updateBand(selectedBand, { q: nextQ });
  };

  const handleDoubleClick = () => {
    const b = params.bands[selectedBand];
    updateBand(selectedBand, { gain_db: 0, enabled: b.enabled ? 1 : 1 });
  };

  // Map 15-band graphic sliders onto nearest bands or adjust bands directly
  const getGraphicBandGain = (targetFreq: number): number => {
    let best = params.bands[0];
    let bestRatio = 999;
    for (const b of params.bands) {
      const r = Math.abs(Math.log2(b.freq_hz / targetFreq));
      if (r < bestRatio) {
        bestRatio = r;
        best = b;
      }
    }
    return bestRatio < 0.45 ? best.gain_db : 0;
  };

  const setGraphicBandGain = (targetFreq: number, gainDb: number) => {
    let bestIdx = 0;
    let bestRatio = 999;
    params.bands.forEach((b, i) => {
      const r = Math.abs(Math.log2(b.freq_hz / targetFreq));
      if (r < bestRatio) {
        bestRatio = r;
        bestIdx = i;
      }
    });
    updateBand(bestIdx, { enabled: 1, filter_type: 0, freq_hz: targetFreq, gain_db: gainDb, q: 1.4 });
  };

  const cur = params.bands[selectedBand];

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 8,
        background: "#090d16",
        border: "1px solid rgba(148,163,184,0.16)",
        borderRadius: 14,
        padding: 10,
        flex: 1,
        minHeight: 270,
      }}
    >
      {/* Top toolbar of EQ canvas */}
      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <span style={{ fontSize: 12, fontWeight: 700, color: "#f1f5f9", display: "flex", alignItems: "center", gap: 6 }}>
            <Activity size={15} color="#22d3ee" />
            {graphicMode ? "15-полосный Графический Эквалайзер" : "12-полосный Pro Параметрический EQ + Спектр «До / После»"}
          </span>
          <span style={{ fontSize: 11, color: "#64748b" }}>
            Серый контур — ДО • Цвет — ПОСЛЕ • Колесо мыши на точке = ширина Q
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <button
            onClick={() => setGraphicMode(!graphicMode)}
            style={{
              padding: "4px 10px",
              borderRadius: 8,
              border: "1px solid rgba(56,189,248,0.3)",
              background: graphicMode ? "rgba(56,189,248,0.18)" : "rgba(15,23,42,0.8)",
              color: "#e2e8f0",
              fontSize: 11,
              fontWeight: 600,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Sliders size={13} />
            {graphicMode ? "Параметрический вид" : "Графический 15-band"}
          </button>

          <button
            onClick={() => onUpdate({ ...params, eq_enabled: params.eq_enabled ? 0 : 1 })}
            style={{
              padding: "4px 10px",
              borderRadius: 8,
              border: "1px solid rgba(148,163,184,0.25)",
              background: params.eq_enabled ? "rgba(16,185,129,0.18)" : "rgba(239,68,68,0.16)",
              color: params.eq_enabled ? "#6ee7b7" : "#fca5a5",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            {params.eq_enabled ? "EQ ВКЛ" : "EQ ВЫКЛ"}
          </button>
        </div>
      </div>

      {/* Main Canvas or 15-Band Graphic View */}
      {!graphicMode ? (
        <div ref={containerRef} style={{ position: "relative", flex: 1, minHeight: 190, borderRadius: 10, overflow: "hidden" }}>
          <canvas
            ref={canvasRef}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onWheel={handleWheel}
            onDoubleClick={handleDoubleClick}
            style={{ width: "100%", height: "100%", display: "block", cursor: draggingBand !== null ? "grabbing" : "crosshair" }}
          />
        </div>
      ) : (
        <div
          style={{
            flex: 1,
            minHeight: 190,
            display: "grid",
            gridTemplateColumns: `repeat(${GRAPHIC_15_BANDS.length}, minmax(0, 1fr))`,
            gap: 6,
            alignItems: "center",
            padding: "8px 10px",
            background: "#05070c",
            borderRadius: 10,
          }}
        >
          {GRAPHIC_15_BANDS.map((f) => {
            const g = getGraphicBandGain(f);
            return (
              <div key={f} style={{ display: "flex", flexDirection: "column", alignItems: "center", height: "100%", justifyContent: "space-between" }}>
                <span style={{ fontSize: 10, color: g > 0.1 ? "#22d3ee" : g < -0.1 ? "#f43f5e" : "#64748b", fontWeight: 600 }}>
                  {g > 0 ? `+${g.toFixed(1)}` : g.toFixed(1)}
                </span>
                <input
                  type="range"
                  min={-15}
                  max={15}
                  step={0.2}
                  value={g}
                  onChange={(e) => setGraphicBandGain(f, Number(e.target.value))}
                  style={{
                    writingMode: "vertical-lr" as React.CSSProperties["writingMode"],
                    direction: "rtl",
                    height: 128,
                    accentColor: "#22d3ee",
                    cursor: "pointer",
                  }}
                />
                <span style={{ fontSize: 10, color: "#94a3b8" }}>{f >= 1000 ? `${f / 1000}k` : f}</span>
              </div>
            );
          })}
        </div>
      )}

      {/* Selected Band Inspector Strip */}
      <div
        style={{
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 10,
          padding: "7px 10px",
          borderRadius: 10,
          background: "rgba(15,23,42,0.85)",
          border: "1px solid rgba(148,163,184,0.12)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <span
            style={{
              width: 22,
              height: 22,
              borderRadius: "50%",
              background: BAND_COLORS[selectedBand % BAND_COLORS.length],
              color: "#05070c",
              fontWeight: 800,
              fontSize: 11,
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            {selectedBand + 1}
          </span>

          <button
            onClick={() => updateBand(selectedBand, { enabled: cur.enabled ? 0 : 1 })}
            style={{
              padding: "3px 8px",
              borderRadius: 6,
              border: "1px solid rgba(148,163,184,0.25)",
              background: cur.enabled ? "rgba(34,211,238,0.18)" : "rgba(51,65,85,0.4)",
              color: cur.enabled ? "#67e8f9" : "#94a3b8",
              fontSize: 11,
              fontWeight: 600,
              cursor: "pointer",
            }}
          >
            {cur.enabled ? "Вкл" : "Выкл"}
          </button>

          <select
            value={cur.filter_type}
            onChange={(e) => updateBand(selectedBand, { filter_type: Number(e.target.value) })}
            style={{
              background: "#0f172a",
              color: "#e2e8f0",
              border: "1px solid rgba(148,163,184,0.25)",
              borderRadius: 6,
              padding: "3px 6px",
              fontSize: 11,
            }}
          >
            {FILTER_TYPE_LABELS.map((lbl, i) => (
              <option key={lbl} value={i}>
                {lbl}
              </option>
            ))}
          </select>

          <select
            value={cur.placement}
            onChange={(e) => updateBand(selectedBand, { placement: Number(e.target.value) })}
            style={{
              background: "#0f172a",
              color: "#e2e8f0",
              border: "1px solid rgba(148,163,184,0.25)",
              borderRadius: 6,
              padding: "3px 6px",
              fontSize: 11,
            }}
          >
            {PLACEMENT_LABELS.map((lbl, i) => (
              <option key={lbl} value={i}>
                {lbl}
              </option>
            ))}
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 12, fontSize: 11 }}>
          <label style={{ display: "flex", alignItems: "center", gap: 5, color: "#cbd5e1" }}>
            Частота:
            <strong style={{ color: "#22d3ee", minWidth: 52 }}>{Math.round(cur.freq_hz)} Гц</strong>
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 5, color: "#cbd5e1" }}>
            Усиление:
            <strong style={{ color: cur.gain_db >= 0 ? "#34d399" : "#fb7185", minWidth: 50 }}>
              {cur.gain_db > 0 ? "+" : ""}
              {cur.gain_db.toFixed(1)} дБ
            </strong>
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 5, color: "#cbd5e1" }}>
            Q:
            <input
              type="range"
              min={0.25}
              max={10}
              step={0.05}
              value={cur.q}
              onChange={(e) => updateBand(selectedBand, { q: Number(e.target.value) })}
              style={{ width: 68, accentColor: "#22d3ee" }}
            />
            <span style={{ minWidth: 30 }}>{cur.q.toFixed(2)}</span>
          </label>

          <button
            onClick={() =>
              onUpdate({
                ...params,
                solo_band_index: params.solo_band_index === selectedBand ? -1 : selectedBand,
              })
            }
            title="Временно изолировать только эту частоту, чтобы найти гул стола или резкий резонанс"
            style={{
              padding: "4px 10px",
              borderRadius: 7,
              border: "1px solid rgba(250,204,21,0.45)",
              background:
                params.solo_band_index === selectedBand
                  ? "rgba(250,204,21,0.28)"
                  : "rgba(30,41,59,0.8)",
              color: params.solo_band_index === selectedBand ? "#fde047" : "#cbd5e1",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 5,
            }}
          >
            <Headphones size={13} />
            {params.solo_band_index === selectedBand ? "SOLO АКТИВНО" : "Прослушать частоту"}
          </button>
        </div>
      </div>
    </div>
  );
};
