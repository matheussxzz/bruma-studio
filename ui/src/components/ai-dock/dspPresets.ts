import type { DspChain } from "../../ipc/types";

export interface DspPreset {
  id: string;
  label: string;
  patch: Partial<DspChain>;
}

export const DSP_PRESETS: DspPreset[] = [
  {
    id: "puro",
    label: "Puro / Transparente",
    patch: {
      bypass_all: false,
      eq_enabled: true,
      highpass_hz: 26,
      lowpass_hz: 19500,
      anti_hiss_air_shelf_db: 0,
      eq_3band: { low_db: 0, mid_db: 0, high_db: 0 },
      occlusion_enabled: false,
      window_occlusion_pct: 0,
      reverb_enabled: false,
      stereo_enabled: false,
      stereo_width: 1.0,
      warmth_enabled: false,
      tape_warmth_pct: 0,
      autopan_enabled: false,
    },
  },
  {
    id: "vidro",
    label: "Vidro Suave",
    patch: {
      bypass_all: false,
      eq_enabled: true,
      highpass_hz: 32,
      lowpass_hz: 16000,
      anti_hiss_air_shelf_db: -1.4,
      occlusion_enabled: true,
      window_occlusion_pct: 42,
      reverb_enabled: true,
      reverb_mix: 0.14,
      reverb_pre_delay_ms: 14,
      reverb_room_size: 0.45,
      reverb_damping: 0.55,
      warmth_enabled: false,
    },
  },
  {
    id: "vale",
    label: "Vale Espacial",
    patch: {
      bypass_all: false,
      eq_enabled: true,
      highpass_hz: 28,
      lowpass_hz: 18500,
      anti_hiss_air_shelf_db: -0.6,
      occlusion_enabled: false,
      window_occlusion_pct: 0,
      reverb_enabled: true,
      reverb_mix: 0.28,
      reverb_pre_delay_ms: 28,
      reverb_room_size: 0.72,
      reverb_damping: 0.42,
      stereo_enabled: true,
      stereo_width: 1.35,
    },
  },
  {
    id: "calor",
    label: "Calor Analógico",
    patch: {
      bypass_all: false,
      eq_enabled: true,
      highpass_hz: 30,
      lowpass_hz: 14500,
      anti_hiss_air_shelf_db: -2.2,
      eq_3band: { low_db: 1.2, mid_db: 0, high_db: -0.8 },
      occlusion_enabled: false,
      warmth_enabled: true,
      tape_warmth_pct: 36,
    },
  },
];
