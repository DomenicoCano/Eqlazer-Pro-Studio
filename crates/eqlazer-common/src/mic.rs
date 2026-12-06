use serde::{Deserialize, Serialize};

pub const MIC_CONFIG_PATH: &str = r"C:\Users\Public\Eqlazer\mic_config.json";
pub const MIC_PRESETS_PATH: &str = r"C:\Users\Public\Eqlazer\mic_presets.json";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MicParams {
    pub mic_enabled: u32,
    pub mic_mute: u32,
    pub preamp_db: f32,           // -20.0 .. +40.0 dB
    pub boost_style: u32,         // 0 = Clean Limiter Boost, 1 = Meme/Megaphone Overdrive
    pub limiter_ceiling_db: f32,  // -12.0 .. -0.1 dBFS
    pub highpass_hz: f32,         // 20.0 .. 250.0 Hz
    pub gate_enabled: u32,
    pub gate_threshold_db: f32,   // -80.0 .. -15.0 dBFS
    pub warmth_db: f32,           // -12.0 .. +12.0 dB @ 125 Hz
    pub presence_db: f32,         // -12.0 .. +12.0 dB @ 3400 Hz
    pub comp_enabled: u32,
    pub comp_amount: f32,         // 0.0 .. 100.0
    pub pitch_semitones: f32,     // -12.0 .. +12.0
    pub sub_octave_mix: f32,      // 0.0 .. 100.0
    pub robot_enabled: u32,
    pub robot_freq_hz: f32,       // 30.0 .. 350.0 Hz
    pub radio_mode: u32,          // 0=Off, 1=Walkie-Talkie, 2=Megaphone, 3=Old Phone
    pub roger_beep_auto: u32,     // 0/1: PTT beep + squelch tail on gate close
    pub bitcrush_amount: f32,     // 0.0 .. 100.0
    pub vibrato_depth: f32,       // 0.0 .. 100.0
    pub vibrato_rate_hz: f32,     // 2.0 .. 12.0 Hz
    pub echo_enabled: u32,
    pub echo_time_ms: f32,        // 40.0 .. 900.0 ms
    pub echo_feedback: f32,       // 0.0 .. 88.0 %
    pub echo_mix: f32,            // 0.0 .. 80.0 %
    pub echo_ping_pong: u32,
    pub reverb_enabled: u32,
    pub reverb_mix: f32,          // 0.0 .. 70.0 %
    pub reverb_size: f32,         // 0.2 .. 1.0
    pub live_reverse_enabled: u32,
    pub live_reverse_grain_ms: f32, // 120.0 .. 600.0 ms
    pub live_reverse_mix: f32,    // 0.0 .. 100.0 %
    pub soundpad_volume: f32,     // 0.0 .. 150.0 %
}

impl Default for MicParams {
    fn default() -> Self {
        Self {
            mic_enabled: 0,
            mic_mute: 0,
            preamp_db: 4.0,
            boost_style: 0,
            limiter_ceiling_db: -0.3,
            highpass_hz: 80.0,
            gate_enabled: 1,
            gate_threshold_db: -50.0,
            warmth_db: 3.0,
            presence_db: 2.5,
            comp_enabled: 1,
            comp_amount: 55.0,
            pitch_semitones: 0.0,
            sub_octave_mix: 0.0,
            robot_enabled: 0,
            robot_freq_hz: 75.0,
            radio_mode: 0,
            roger_beep_auto: 0,
            bitcrush_amount: 0.0,
            vibrato_depth: 0.0,
            vibrato_rate_hz: 5.5,
            echo_enabled: 0,
            echo_time_ms: 260.0,
            echo_feedback: 38.0,
            echo_mix: 25.0,
            echo_ping_pong: 1,
            reverb_enabled: 0,
            reverb_mix: 20.0,
            reverb_size: 0.55,
            live_reverse_enabled: 0,
            live_reverse_grain_ms: 280.0,
            live_reverse_mix: 100.0,
            soundpad_volume: 85.0,
        }
    }
}

impl MicParams {
    pub fn sanitized(mut self) -> Self {
        self.mic_enabled = u32::from(self.mic_enabled != 0);
        self.mic_mute = u32::from(self.mic_mute != 0);
        self.preamp_db = self.preamp_db.clamp(-20.0, 40.0);
        self.boost_style = self.boost_style.min(1);
        self.limiter_ceiling_db = self.limiter_ceiling_db.clamp(-12.0, -0.1);
        self.highpass_hz = self.highpass_hz.clamp(20.0, 250.0);
        self.gate_enabled = u32::from(self.gate_enabled != 0);
        self.gate_threshold_db = self.gate_threshold_db.clamp(-80.0, -15.0);
        self.warmth_db = self.warmth_db.clamp(-12.0, 12.0);
        self.presence_db = self.presence_db.clamp(-12.0, 12.0);
        self.comp_enabled = u32::from(self.comp_enabled != 0);
        self.comp_amount = self.comp_amount.clamp(0.0, 100.0);
        self.pitch_semitones = self.pitch_semitones.clamp(-12.0, 12.0);
        self.sub_octave_mix = self.sub_octave_mix.clamp(0.0, 100.0);
        self.robot_enabled = u32::from(self.robot_enabled != 0);
        self.robot_freq_hz = self.robot_freq_hz.clamp(30.0, 350.0);
        self.radio_mode = self.radio_mode.min(3);
        self.roger_beep_auto = u32::from(self.roger_beep_auto != 0);
        self.bitcrush_amount = self.bitcrush_amount.clamp(0.0, 100.0);
        self.vibrato_depth = self.vibrato_depth.clamp(0.0, 100.0);
        self.vibrato_rate_hz = self.vibrato_rate_hz.clamp(2.0, 12.0);
        self.echo_enabled = u32::from(self.echo_enabled != 0);
        self.echo_time_ms = self.echo_time_ms.clamp(40.0, 900.0);
        self.echo_feedback = self.echo_feedback.clamp(0.0, 88.0);
        self.echo_mix = self.echo_mix.clamp(0.0, 80.0);
        self.echo_ping_pong = u32::from(self.echo_ping_pong != 0);
        self.reverb_enabled = u32::from(self.reverb_enabled != 0);
        self.reverb_mix = self.reverb_mix.clamp(0.0, 70.0);
        self.reverb_size = self.reverb_size.clamp(0.2, 1.0);
        self.live_reverse_enabled = u32::from(self.live_reverse_enabled != 0);
        self.live_reverse_grain_ms = self.live_reverse_grain_ms.clamp(120.0, 600.0);
        self.live_reverse_mix = self.live_reverse_mix.clamp(0.0, 100.0);
        self.soundpad_volume = self.soundpad_volume.clamp(0.0, 150.0);
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MicPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub badge: String,
    pub builtin: bool,
    pub params: MicParams,
}

pub fn builtin_mic_presets() -> Vec<MicPreset> {
    let base = MicParams::default();
    vec![
        MicPreset {
            id: "radio-host".into(),
            name: "🎙️ Чистый Радио-Диктор".into(),
            description: "Плотный бархатный голос, чистая речь без шумов и гула стола".into(),
            badge: "Стриминг / Звонки".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 4.0,
                gate_enabled: 1,
                gate_threshold_db: -50.0,
                warmth_db: 3.5,
                presence_db: 3.0,
                comp_enabled: 1,
                comp_amount: 55.0,
                ..base
            },
        },
        MicPreset {
            id: "ultra-boost-40".into(),
            name: "📢 Ультра-Буст +40 дБ".into(),
            description: "Максимально громкий микрофон (+40 дБ) с чистым brickwall-лимитером без хрипа".into(),
            badge: "+40 дБ Чисто".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 40.0,
                boost_style: 0,
                limiter_ceiling_db: -0.2,
                gate_enabled: 1,
                gate_threshold_db: -45.0,
                warmth_db: 1.5,
                presence_db: 2.0,
                comp_enabled: 1,
                comp_amount: 75.0,
                ..base
            },
        },
        MicPreset {
            id: "meme-earrape".into(),
            name: "🔥 Мегафон-Разрыв +40 дБ".into(),
            description: "Сочный мем-перегруз и мегафонный кранч на +38 дБ с шумодавом в паузах".into(),
            badge: "Мем / Тролль".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 38.0,
                boost_style: 1,
                limiter_ceiling_db: -0.3,
                gate_enabled: 1,
                gate_threshold_db: -44.0,
                radio_mode: 2,
                comp_enabled: 1,
                comp_amount: 85.0,
                ..base
            },
        },
        MicPreset {
            id: "walkie-commander".into(),
            name: "📻 Командир по Рации".into(),
            description: "Тактический голос с авто «Пшш-кликом» (Roger Beep) после каждой фразы".into(),
            badge: "Рация + Пшш".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 10.0,
                gate_enabled: 1,
                gate_threshold_db: -46.0,
                radio_mode: 1,
                roger_beep_auto: 1,
                comp_enabled: 1,
                comp_amount: 70.0,
                ..base
            },
        },
        MicPreset {
            id: "chipmunk".into(),
            name: "🐿️ Бурундук (+7 полутонов)".into(),
            description: "Высокий мультяшный голос с минимальной задержкой".into(),
            badge: "Голос +7".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 5.0,
                pitch_semitones: 7.0,
                presence_db: 3.0,
                comp_enabled: 1,
                comp_amount: 45.0,
                ..base
            },
        },
        MicPreset {
            id: "abyss-demon".into(),
            name: "👹 Демон из Бездны".into(),
            description: "Глубокий бас (-6 полутонов), суб-октава и эхо пещеры".into(),
            badge: "Голос -6 + Эхо".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 7.0,
                pitch_semitones: -6.0,
                sub_octave_mix: 45.0,
                warmth_db: 5.0,
                echo_enabled: 1,
                echo_time_ms: 210.0,
                echo_feedback: 34.0,
                echo_mix: 22.0,
                reverb_enabled: 1,
                reverb_mix: 35.0,
                reverb_size: 0.78,
                ..base
            },
        },
        MicPreset {
            id: "cyborg".into(),
            name: "🤖 Киборг-Терминатор".into(),
            description: "Металлический кольцевой модулятор и 8-бит цифровая текстура".into(),
            badge: "Робот".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 6.0,
                robot_enabled: 1,
                robot_freq_hz: 68.0,
                bitcrush_amount: 18.0,
                reverb_enabled: 1,
                reverb_mix: 16.0,
                ..base
            },
        },
        MicPreset {
            id: "reverse-ghost".into(),
            name: "🌀 Призрак (Живой Реверс)".into(),
            description: "Разворачивает слоги задом наперёд прямо во время речи + космическое эхо".into(),
            badge: "Реверс 24/7".into(),
            builtin: true,
            params: MicParams {
                preamp_db: 6.0,
                live_reverse_enabled: 1,
                live_reverse_grain_ms: 320.0,
                live_reverse_mix: 85.0,
                echo_enabled: 1,
                echo_time_ms: 310.0,
                echo_feedback: 42.0,
                echo_mix: 32.0,
                reverb_enabled: 1,
                reverb_mix: 38.0,
                reverb_size: 0.85,
                ..base
            },
        },
    ]
}
