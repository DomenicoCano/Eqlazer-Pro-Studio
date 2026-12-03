import React, { useRef } from "react";

interface RotaryKnobProps {
  label: string;
  sublabel?: string;
  value: number;
  min?: number;
  max?: number;
  unit?: string;
  color?: string;
  onChange: (val: number) => void;
  size?: number;
}

export const RotaryKnob: React.FC<RotaryKnobProps> = ({
  label,
  sublabel,
  value,
  min = 0,
  max = 100,
  unit = "%",
  color = "#22d3ee",
  onChange,
  size = 64,
}) => {
  const dragRef = useRef<{ startY: number; startVal: number } | null>(null);
  const clamped = Math.max(min, Math.min(max, value));
  const norm = (clamped - min) / (max - min || 1);
  const startAngle = -135;
  const endAngle = 135;
  const angle = startAngle + norm * (endAngle - startAngle);

  const cx = size / 2;
  const cy = size / 2;
  const r = size * 0.39;

  const polarToCartesian = (deg: number) => {
    const rad = ((deg - 90) * Math.PI) / 180;
    return {
      x: cx + r * Math.cos(rad),
      y: cy + r * Math.sin(rad),
    };
  };

  const describeArc = (a0: number, a1: number) => {
    const p0 = polarToCartesian(a0);
    const p1 = polarToCartesian(a1);
    const largeArc = a1 - a0 <= 180 ? "0" : "1";
    return `M ${p0.x} ${p0.y} A ${r} ${r} 0 ${largeArc} 1 ${p1.x} ${p1.y}`;
  };

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = { startY: e.clientY, startVal: clamped };
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragRef.current) return;
    const dy = dragRef.current.startY - e.clientY;
    const range = max - min;
    const next = Math.max(min, Math.min(max, dragRef.current.startVal + (dy / 140) * range));
    onChange(Math.round(next * 10) / 10);
  };

  const onPointerUp = () => {
    dragRef.current = null;
  };

  const onWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    const step = (max - min) / 40;
    const next = Math.max(min, Math.min(max, clamped + (e.deltaY < 0 ? step : -step)));
    onChange(Math.round(next * 10) / 10);
  };

  const indicatorEnd = polarToCartesian(angle);

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        gap: 4,
        minWidth: 112,
      }}
    >
      <div
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onWheel={onWheel}
        onDoubleClick={() => onChange(min < 0 && max > 0 ? 0 : Math.round((min + max) * 0.5))}
        title="Тяните вверх/вниз или крутите колесо мыши • Двойной клик для сброса"
        style={{
          width: size,
          height: size,
          cursor: "ns-resize",
          position: "relative",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <svg width={size} height={size} style={{ overflow: "visible" }}>
          <path
            d={describeArc(startAngle, endAngle)}
            fill="none"
            stroke="rgba(148,163,184,0.18)"
            strokeWidth={4.5}
            strokeLinecap="round"
          />
          {norm > 0.005 && (
            <path
              d={describeArc(startAngle, angle)}
              fill="none"
              stroke={color}
              strokeWidth={4.5}
              strokeLinecap="round"
              style={{ filter: `drop-shadow(0 0 6px ${color}88)` }}
            />
          )}
          <circle
            cx={cx}
            cy={cy}
            r={r * 0.72}
            fill="#0f172a"
            stroke="rgba(255,255,255,0.1)"
            strokeWidth={1.5}
          />
          <line
            x1={cx}
            y1={cy}
            x2={cx + (indicatorEnd.x - cx) * 0.64}
            y2={cy + (indicatorEnd.y - cy) * 0.64}
            stroke={color}
            strokeWidth={2.5}
            strokeLinecap="round"
          />
        </svg>
        <span
          style={{
            position: "absolute",
            bottom: -2,
            fontSize: 10,
            fontWeight: 700,
            color: "#e2e8f0",
            background: "rgba(15,23,42,0.92)",
            padding: "1px 5px",
            borderRadius: 6,
            border: "1px solid rgba(148,163,184,0.2)",
          }}
        >
          {Math.round(clamped)}
          {unit}
        </span>
      </div>
      <div style={{ textAlign: "center", lineHeight: 1.15 }}>
        <div style={{ fontSize: 12, fontWeight: 600, color: "#f1f5f9" }}>{label}</div>
        {sublabel && <div style={{ fontSize: 10, color: "#94a3b8" }}>{sublabel}</div>}
      </div>
    </div>
  );
};
