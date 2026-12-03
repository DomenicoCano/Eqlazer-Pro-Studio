import React from "react";
import { DspParams } from "../types";
import { RotaryKnob } from "./RotaryKnob";

interface MacroSweetenerBarProps {
  params: DspParams;
  onUpdate: (next: DspParams) => void;
}

export const MacroSweetenerBar: React.FC<MacroSweetenerBarProps> = ({ params, onUpdate }) => {
  const setMacro = (
    key: "macro_sub_punch" | "macro_clarity_air" | "macro_space_3d" | "macro_warmth" | "macro_glue",
    val: number
  ) => {
    const next = { ...params, [key]: val };
    const bands = next.bands.map((b) => ({ ...b }));

    if (key === "macro_sub_punch") {
      next.sub_enabled = val > 1 ? 1 : 0;
      next.sub_drive = Math.round(val * 0.86);
      next.transient_enabled = 1;
      next.transient_attack = Math.round((val - 15) * 0.55);
      bands[0].gain_db = Number(((val / 100) * 4.5).toFixed(1));
      bands[1].gain_db = Number(((val / 100) * 2.8).toFixed(1));
    } else if (key === "macro_clarity_air") {
      next.exciter_enabled = 1;
      next.exciter_air = Math.round(val * 0.85);
      bands[6].gain_db = Number(((val / 100) * 2.6).toFixed(1));
      bands[9].gain_db = Number(((val / 100) * 3.8).toFixed(1));
    } else if (key === "macro_space_3d") {
      next.spatial_enabled = val > 1 ? 1 : 0;
      next.stereo_width = Math.round(100 + val * 0.85);
      next.haas_depth = Math.round(val * 0.65);
      next.reverb_enabled = val > 12 ? 1 : 0;
      next.reverb_mix = Number((val * 0.16).toFixed(1));
    } else if (key === "macro_warmth") {
      next.exciter_enabled = 1;
      next.exciter_warmth = Math.round(val * 0.9);
      bands[3].gain_db = Number(((val / 100) * 2.0).toFixed(1));
    } else if (key === "macro_glue") {
      next.comp_enabled = val > 1 ? 1 : 0;
      next.comp_glue_amount = Math.round(val * 0.9);
      next.comp_upward_amount = Math.round(val * 0.7);
    }

    next.bands = bands;
    onUpdate(next);
  };

  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 16,
        padding: "10px 18px",
        background: "linear-gradient(135deg, rgba(15,23,42,0.92), rgba(10,15,28,0.96))",
        border: "1px solid rgba(56,189,248,0.18)",
        borderRadius: 14,
        boxShadow: "inset 0 1px 0 rgba(255,255,255,0.05)",
      }}
    >
      <div style={{ maxWidth: 210 }}>
        <div
          style={{
            fontSize: 11,
            fontWeight: 700,
            letterSpacing: "0.08em",
            textTransform: "uppercase",
            color: "#38bdf8",
          }}
        >
          Сочность в 1 клик
        </div>
        <div style={{ fontSize: 11, color: "#94a3b8", marginTop: 3, lineHeight: 1.35 }}>
          Умные макро-ручки управляют сразу всей цепочкой под 2.0 мониторы. Тяните вверх/вниз.
        </div>
      </div>

      <div style={{ display: "flex", flex: 1, justifyContent: "space-around", gap: 8 }}>
        <RotaryKnob
          label="Глубокий Бас"
          sublabel="MaxxBass + Панч"
          value={params.macro_sub_punch}
          color="#f43f5e"
          onChange={(v) => setMacro("macro_sub_punch", v)}
        />
        <RotaryKnob
          label="Чёткость и Воздух"
          sublabel="Детали + Бриллианс"
          value={params.macro_clarity_air}
          color="#22d3ee"
          onChange={(v) => setMacro("macro_clarity_air", v)}
        />
        <RotaryKnob
          label="3D Пространство"
          sublabel="Ширина + Глубина"
          value={params.macro_space_3d}
          color="#a855f7"
          onChange={(v) => setMacro("macro_space_3d", v)}
        />
        <RotaryKnob
          label="Ламповая Теплота"
          sublabel="Аналоговое тело"
          value={params.macro_warmth}
          color="#f59e0b"
          onChange={(v) => setMacro("macro_warmth", v)}
        />
        <RotaryKnob
          label="Плотность (Glue)"
          sublabel="3-Band Мастеринг"
          value={params.macro_glue}
          color="#10b981"
          onChange={(v) => setMacro("macro_glue", v)}
        />
      </div>
    </div>
  );
};
