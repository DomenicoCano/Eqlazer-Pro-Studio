export interface EqBandParams {
  enabled: number;
  filter_type: number; // 0=Bell, 1=LowShelf, 2=HighShelf, 3=HighPass, 4=LowPass, 5=Notch, 6=Tilt
  placement: number;   // 0=Stereo, 1=Mid, 2=Side
  freq_hz: number;
  gain_db: number;
  q: number;
}

export interface DspParams {
  master_enabled: number;
  loudness_match_bypass: number;
  preamp_db: number;
  balance: number;
  delay_left_ms: number;
  delay_right_ms: number;
  phase_invert_l: number;
  phase_invert_r: number;
  monitor_mode: number;
  subsonic_cut_hz: number;
  subsonic_enabled: number;

  macro_sub_punch: number;
  macro_clarity_air: number;
  macro_space_3d: number;
  macro_warmth: number;
  macro_glue: number;

  eq_enabled: number;
  solo_band_index: number;
  bands: EqBandParams[];

  sub_enabled: number;
  sub_mode: number;
  sub_drive: number;
  sub_freq_hz: number;
  bass_mono_enabled: number;
  bass_mono_freq_hz: number;

  transient_enabled: number;
  transient_attack: number;
  transient_sustain: number;

  exciter_enabled: number;
  exciter_warmth: number;
  exciter_air: number;
  exciter_deharsh: number;

  spatial_enabled: number;
  stereo_width: number;
  width_low_crossover_hz: number;
  haas_depth: number;
  reverb_enabled: number;
  reverb_preset: number;
  reverb_mix: number;
  reverb_size: number;
  reverb_damp: number;

  loudness_enabled: number;
  loudness_amount: number;
  comp_enabled: number;
  comp_glue_amount: number;
  comp_upward_amount: number;
  comp_low_gain_db: number;
  comp_mid_gain_db: number;
  comp_high_gain_db: number;
  limiter_enabled: number;
  limiter_ceiling_db: number;
}

export interface StudioPreset {
  id: string;
  name: string;
  description: string;
  category: string;
  builtin: boolean;
  params: DspParams;
}

export interface TelemetrySnapshot {
  dsp_heartbeat: number;
  sample_rate_hz: number;
  in_peak_l_db: number;
  in_peak_r_db: number;
  out_peak_l_db: number;
  out_peak_r_db: number;
  lufs_short: number;
  phase_corr: number;
  gr_low_db: number;
  gr_mid_db: number;
  gr_high_db: number;
  gr_limiter_db: number;
  pre_spectrum_db: number[];
  post_spectrum_db: number[];
  vectorscope: [number, number][];
}

export interface EqCurveResponse {
  freqs: number[];
  total_db: number[];
  mid_db: number[];
  side_db: number[];
}

export interface PlaybackEndpoint {
  id: string;
  guid: string;
  friendly_name: string;
  device_desc: string;
  display_name: string;
  is_default: boolean;
  is_virtual: boolean;
}

export interface BridgeStatus {
  vcable_installed: boolean;
  vcable_is_default_output: boolean;
  bridge_running: boolean;
  virtual_device_id: string;
  virtual_device_name: string;
  output_device_id: string;
  output_device_name: string;
  swap_lr: boolean;
  physical_devices: PlaybackEndpoint[];
  current_sweep_hz: number;
  last_error: string | null;
}

export interface AppAutoRule {
  process_name: string;
  preset_id: string;
  enabled: boolean;
}

export const FILTER_TYPE_LABELS = [
  "Колокол (Bell)",
  "Низкая полка (Low Shelf)",
  "Высокая полка (High Shelf)",
  "Срез низа (Low Cut)",
  "Срез верха (High Cut)",
  "Вырез (Notch)",
  "Наклон (Tilt)",
];

export const PLACEMENT_LABELS = ["Стерео", "Центр (Mid)", "Края (Side)"];

export const REVERB_PRESETS = [
  { id: 0, name: "Студия ближнего поля", desc: "Деликатный объём без мыла" },
  { id: 1, name: "Тёплый Винил-Лаунж", desc: "Мягкие деревянные отражения" },
  { id: 2, name: "Кинозал IMAX 3D", desc: "Широкая глубокая сцена" },
  { id: 3, name: "Концертный Холл", desc: "Большое живое пространство" },
];

export interface MicParams {
  mic_enabled: number;
  mic_mute: number;
  preamp_db: number;
  boost_style: number; // 0=Clean, 1=Overdrive
  limiter_ceiling_db: number;
  highpass_hz: number;
  gate_enabled: number;
  gate_threshold_db: number;
  warmth_db: number;
  presence_db: number;
  comp_enabled: number;
  comp_amount: number;
  pitch_semitones: number;
  sub_octave_mix: number;
  robot_enabled: number;
  robot_freq_hz: number;
  radio_mode: number; // 0=Off, 1=Walkie, 2=Megaphone, 3=Old Phone
  roger_beep_auto: number;
  bitcrush_amount: number;
  vibrato_depth: number;
  vibrato_rate_hz: number;
  echo_enabled: number;
  echo_time_ms: number;
  echo_feedback: number;
  echo_mix: number;
  echo_ping_pong: number;
  reverb_enabled: number;
  reverb_mix: number;
  reverb_size: number;
  live_reverse_enabled: number;
  live_reverse_grain_ms: number;
  live_reverse_mix: number;
  soundpad_volume: number;
}

export interface MicPreset {
  id: string;
  name: string;
  description: string;
  badge: string;
  builtin: boolean;
  params: MicParams;
}

export interface MicCaptureEndpoint {
  id: string;
  friendly_name: string;
  device_desc: string;
  display_name: string;
  is_default: boolean;
  is_virtual: boolean;
}

export interface MicStatus {
  hificable_installed: boolean;
  hificable_is_default_mic: boolean;
  bridge_running: boolean;
  mic_enabled: boolean;
  mic_mute: boolean;
  monitor_enabled: boolean;
  hotkeys_enabled: boolean;
  input_mic_id: string;
  input_mic_name: string;
  virtual_render_id: string;
  virtual_capture_id: string;
  virtual_mic_name: string;
  monitor_device_id: string;
  physical_mics: MicCaptureEndpoint[];
  total_latency_ms: number;
  custom_wav_name: string | null;
  last_error: string | null;
}

export interface MicTelemetrySnapshot {
  in_peak_db: number;
  out_peak_db: number;
  gate_open: boolean;
  limiter_gr_db: number;
  phrase_recording: boolean;
  phrase_playing: boolean;
  phrase_duration_ms: number;
  algo_latency_ms: number;
  total_latency_ms: number;
  bleep_active: boolean;
  mic_mute: boolean;
}
