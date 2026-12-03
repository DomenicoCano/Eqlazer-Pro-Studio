use crate::{DspParams, EqBandParams, StudioPreset, EQ_BAND_COUNT};

fn make_bands(specs: &[(u32, u32, u32, f32, f32, f32); EQ_BAND_COUNT]) -> [EqBandParams; EQ_BAND_COUNT] {
    let mut out = [EqBandParams::default(); EQ_BAND_COUNT];
    for (i, &(enabled, filter_type, placement, freq_hz, gain_db, q)) in specs.iter().enumerate() {
        out[i] = EqBandParams {
            enabled,
            filter_type,
            placement,
            freq_hz,
            gain_db,
            q,
        };
    }
    out
}

pub fn edifier_halo_sweet_spot() -> StudioPreset {
    let mut p = DspParams::neutral_flat();
    p.macro_sub_punch = 58.0;
    p.macro_clarity_air = 54.0;
    p.macro_space_3d = 46.0;
    p.macro_warmth = 38.0;
    p.macro_glue = 42.0;

    p.subsonic_enabled = 1;
    p.subsonic_cut_hz = 34.0;

    // 12-band precision curve for EDIFIER Halo 2.0 desktop monitors:
    // Tightens desk bounce (~165 Hz), adds rich mid-bass weight, clear vocal presence, and silky air
    p.bands = make_bands(&[
        (1, 1, 0, 52.0, 2.8, 0.72),    // Deep LowShelf warmth
        (1, 0, 0, 88.0, 1.8, 1.15),    // Punchy kick body
        (1, 0, 0, 168.0, -2.2, 2.20),  // Desk surface de-mud
        (1, 0, 1, 340.0, 0.9, 1.00),   // Mid-channel vocal chest
        (1, 0, 0, 720.0, -0.6, 1.30),  // Boxiness cleanup
        (1, 0, 1, 1650.0, 1.1, 1.10),  // Center vocal articulation
        (1, 0, 0, 3100.0, 1.6, 1.25),  // Presence detail
        (1, 0, 2, 5400.0, 1.8, 0.90),  // Side-only stereo shimmer
        (1, 0, 0, 7600.0, -0.7, 2.40), // Subtle sibilance polish
        (1, 2, 0, 10800.0, 2.4, 0.72), // Silky tweeter air
        (1, 0, 2, 14200.0, 1.5, 0.85), // Ultra-wide spatial sparkle
        (0, 6, 0, 1000.0, 0.0, 0.71),  // Optional Tilt EQ
    ]);

    p.sub_enabled = 1;
    p.sub_mode = 0; // MaxxBass 2.0 Monitors
    p.sub_drive = 48.0;
    p.sub_freq_hz = 64.0;
    p.bass_mono_enabled = 1;
    p.bass_mono_freq_hz = 135.0;

    p.transient_enabled = 1;
    p.transient_attack = 24.0;
    p.transient_sustain = 8.0;

    p.exciter_enabled = 1;
    p.exciter_warmth = 34.0;
    p.exciter_air = 44.0;
    p.exciter_deharsh = 62.0;

    p.spatial_enabled = 1;
    p.stereo_width = 134.0;
    p.width_low_crossover_hz = 145.0;
    p.haas_depth = 28.0;
    p.reverb_enabled = 1;
    p.reverb_preset = 0; // Nearfield Studio
    p.reverb_mix = 7.5;
    p.reverb_size = 0.42;
    p.reverb_damp = 0.52;

    p.loudness_enabled = 1;
    p.loudness_amount = 30.0;
    p.comp_enabled = 1;
    p.comp_glue_amount = 38.0;
    p.comp_upward_amount = 28.0;
    p.limiter_enabled = 1;
    p.limiter_ceiling_db = -0.1;

    StudioPreset {
        id: "edifier-halo-juicy".to_string(),
        name: "EDIFIER Halo 2.0 — Максимум Сочности".to_string(),
        description: "Фирменная настройка под 2.0 мониторы: глубокий психоакустический бас, вырез гула стола, широкая 3D-сцена и кристальные верха.".to_string(),
        category: "Мониторы 2.0".to_string(),
        builtin: true,
        params: p,
    }
}

pub fn builtin_presets() -> Vec<StudioPreset> {
    let juicy = edifier_halo_sweet_spot();

    // 2. Crystal Studio Reference
    let mut crystal = DspParams::neutral_flat();
    crystal.macro_sub_punch = 28.0;
    crystal.macro_clarity_air = 62.0;
    crystal.macro_space_3d = 22.0;
    crystal.macro_warmth = 16.0;
    crystal.macro_glue = 24.0;
    crystal.subsonic_cut_hz = 32.0;
    crystal.bands = make_bands(&[
        (1, 1, 0, 48.0, 1.2, 0.71),
        (1, 0, 0, 165.0, -2.8, 2.40),
        (1, 0, 0, 420.0, -0.8, 1.40),
        (1, 0, 1, 1900.0, 1.0, 1.20),
        (1, 0, 0, 3800.0, 1.4, 1.10),
        (1, 2, 0, 11500.0, 1.9, 0.71),
        (0, 0, 0, 650.0, 0.0, 1.0),
        (0, 0, 0, 1200.0, 0.0, 1.0),
        (0, 0, 0, 2400.0, 0.0, 1.0),
        (0, 0, 0, 6500.0, 0.0, 1.0),
        (0, 0, 0, 14500.0, 0.0, 1.0),
        (0, 6, 0, 1000.0, 0.0, 0.71),
    ]);
    crystal.sub_enabled = 1;
    crystal.sub_drive = 22.0;
    crystal.transient_enabled = 1;
    crystal.transient_attack = 18.0;
    crystal.transient_sustain = -6.0;
    crystal.exciter_enabled = 1;
    crystal.exciter_warmth = 12.0;
    crystal.exciter_air = 36.0;
    crystal.spatial_enabled = 1;
    crystal.stereo_width = 112.0;
    crystal.haas_depth = 12.0;
    crystal.comp_enabled = 1;
    crystal.comp_glue_amount = 20.0;
    crystal.comp_upward_amount = 14.0;

    // 3. Club Deep Bass & Punch
    let mut club = juicy.params;
    club.macro_sub_punch = 86.0;
    club.macro_clarity_air = 60.0;
    club.macro_space_3d = 52.0;
    club.macro_warmth = 48.0;
    club.macro_glue = 58.0;
    club.subsonic_cut_hz = 36.0;
    club.bands[0].gain_db = 4.5;
    club.bands[1].gain_db = 3.2;
    club.bands[2].gain_db = -2.6;
    club.bands[9].gain_db = 3.1;
    club.sub_enabled = 1;
    club.sub_drive = 76.0;
    club.sub_freq_hz = 60.0;
    club.transient_enabled = 1;
    club.transient_attack = 44.0;
    club.transient_sustain = 12.0;
    club.exciter_warmth = 46.0;
    club.exciter_air = 52.0;
    club.spatial_enabled = 1;
    club.stereo_width = 144.0;
    club.comp_glue_amount = 56.0;
    club.comp_upward_amount = 36.0;
    club.comp_low_gain_db = 1.5;

    // 4. IMAX 3D Cinema & Dialogue
    let mut cinema = juicy.params;
    cinema.macro_sub_punch = 72.0;
    cinema.macro_clarity_air = 58.0;
    cinema.macro_space_3d = 82.0;
    cinema.macro_warmth = 32.0;
    cinema.macro_glue = 62.0;
    cinema.bands[5].gain_db = 2.5; // Clear Mid dialogue
    cinema.bands[6].gain_db = 2.0;
    cinema.sub_drive = 62.0;
    cinema.spatial_enabled = 1;
    cinema.stereo_width = 175.0;
    cinema.haas_depth = 52.0;
    cinema.reverb_enabled = 1;
    cinema.reverb_preset = 2; // IMAX 3D
    cinema.reverb_mix = 14.0;
    cinema.reverb_size = 0.72;
    cinema.comp_enabled = 1;
    cinema.comp_glue_amount = 54.0;
    cinema.comp_upward_amount = 48.0; // Pulls quiet whispers up, tames loud explosions

    // 5. Gaming Radar (Footsteps & Imaging)
    let mut gaming = DspParams::neutral_flat();
    gaming.macro_sub_punch = 30.0;
    gaming.macro_clarity_air = 78.0;
    gaming.macro_space_3d = 68.0;
    gaming.macro_warmth = 10.0;
    gaming.macro_glue = 52.0;
    gaming.subsonic_cut_hz = 40.0;
    gaming.bands = make_bands(&[
        (1, 0, 0, 80.0, -1.5, 1.0),
        (1, 0, 0, 170.0, -3.5, 1.8),  // Clear out explosion mud
        (1, 0, 0, 420.0, -1.0, 1.2),
        (1, 0, 0, 2200.0, 3.2, 1.1),  // Footstep click
        (1, 0, 2, 4600.0, 3.8, 1.0),  // Side spatial cues
        (1, 2, 0, 8500.0, 2.8, 0.8),
        (0, 0, 0, 1000.0, 0.0, 1.0),
        (0, 0, 0, 1500.0, 0.0, 1.0),
        (0, 0, 0, 3200.0, 0.0, 1.0),
        (0, 0, 0, 6400.0, 0.0, 1.0),
        (0, 0, 0, 12000.0, 0.0, 1.0),
        (0, 6, 0, 1000.0, 0.0, 0.71),
    ]);
    gaming.transient_enabled = 1;
    gaming.transient_attack = 48.0;
    gaming.transient_sustain = -24.0; // Tight, dry, hyper-fast localization
    gaming.spatial_enabled = 1;
    gaming.stereo_width = 160.0;
    gaming.haas_depth = 20.0;
    gaming.reverb_enabled = 0;
    gaming.comp_enabled = 1;
    gaming.comp_glue_amount = 38.0;
    gaming.comp_upward_amount = 54.0; // Hear quiet distant footsteps

    // 6. Warm Vinyl & Night Lounge
    let mut night = juicy.params;
    night.macro_sub_punch = 50.0;
    night.macro_clarity_air = 36.0;
    night.macro_space_3d = 48.0;
    night.macro_warmth = 76.0;
    night.macro_glue = 46.0;
    night.bands[8].gain_db = -1.6;
    night.bands[9].gain_db = 1.4;
    night.exciter_warmth = 68.0;
    night.exciter_air = 26.0;
    night.exciter_deharsh = 80.0;
    night.transient_attack = 10.0;
    night.transient_sustain = 22.0;
    night.reverb_enabled = 1;
    night.reverb_preset = 1; // Vinyl Lounge
    night.reverb_mix = 11.0;
    night.loudness_enabled = 1;
    night.loudness_amount = 68.0; // Night Fletcher-Munson contour

    // 7. Pure Neutral Reference (Bypass-like clean calibration)
    let flat = DspParams::neutral_flat();

    vec![
        juicy,
        StudioPreset {
            id: "crystal-studio".to_string(),
            name: "Кристальная Студия (Детальность + Анти-гул)".to_string(),
            description: "Максимально точная разборчивость инструментов, убранный резонанс стола и деликатная микродинамика.".to_string(),
            category: "Студия".to_string(),
            builtin: true,
            params: crystal,
        },
        StudioPreset {
            id: "club-bass-punch".to_string(),
            name: "Глубокий Бас & Панч (EDM / Phonk / Rap)".to_string(),
            description: "Плотный грудной суб-бас, жёсткая атака ударных, ламповый драйв и широкий стерео-размах.".to_string(),
            category: "Драйв и Бас".to_string(),
            builtin: true,
            params: club,
        },
        StudioPreset {
            id: "imax-cinema-3d".to_string(),
            name: "Кинотеатр IMAX 3D (Широкая сцена + Диалоги)".to_string(),
            description: "Голографический зал вокруг стола, вытянутые шёпоты и чёткие голоса в центре при контролируемых взрывах.".to_string(),
            category: "Кино".to_string(),
            builtin: true,
            params: cinema,
        },
        StudioPreset {
            id: "gaming-radar".to_string(),
            name: "Игровой Радар (Шаги и Позиционирование)".to_string(),
            description: "Быстрая атака, ослабление бубнящего гула взрывов и усиление тихих шагов и направлений.".to_string(),
            category: "Игры".to_string(),
            builtin: true,
            params: gaming,
        },
        StudioPreset {
            id: "warm-vinyl-night".to_string(),
            name: "Тёплый Винил & Ночной Лаунж".to_string(),
            description: "Ламповое насыщение, уютная комната и ночная тонкомпенсация ISO 226 для сочного звука на малой громкости.".to_string(),
            category: "Вечер / Лаунж".to_string(),
            builtin: true,
            params: night,
        },
        StudioPreset {
            id: "pure-reference-flat".to_string(),
            name: "Чистый Референс (Flat + Защита 32 Гц)".to_string(),
            description: "Линейная АЧХ с активным лимитером и защитой диффузоров от инфра-гула — идеальная база для ручной настройки.".to_string(),
            category: "База".to_string(),
            builtin: true,
            params: flat,
        },
    ]
}
