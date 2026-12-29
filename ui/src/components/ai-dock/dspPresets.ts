import type { DspChain, Edl } from "../../ipc/types";

export interface DspPreset {
  id: string;
  label: string;
  patch: Partial<DspChain>;
}

// Tudo o que um preset controla. Ficam de fora o reparo de estalos e o movimento da narrativa
// (lado, distância, tom e cena), que pertencem à gravação e à composição.
const NEUTRAL: Partial<DspChain> = {
  bypass_all: false,
  eq_enabled: true,
  highpass_hz: 26,
  lowpass_hz: 19500,
  anti_hiss_air_shelf_db: 0,
  de_harsh_band_hz: 3600,
  de_harsh_cut_db: 0,
  downward_expander_enabled: false,
  eq_3band: { low_db: 0, mid_db: 0, high_db: 0 },
  occlusion_enabled: false,
  window_occlusion_pct: 0,
  reverb_enabled: false,
  reverb_mix: 0,
  reverb_pre_delay_ms: 18,
  reverb_room_size: 0.5,
  reverb_damping: 0.5,
  ir_preset: undefined,
  stereo_enabled: false,
  stereo_width: 1,
  warmth_enabled: false,
  tape_warmth_pct: 0,
  autopan_enabled: false,
  wind_autopan_depth: 0,
};

const preset = (id: string, label: string, patch: Partial<DspChain>): DspPreset => ({ id, label, patch: { ...NEUTRAL, ...patch } });

export const DSP_PRESETS: DspPreset[] = [
  preset("puro", "Puro / Transparente", {}),
  preset("vidro", "Vidro Suave", {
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
  }),
  preset("vale", "Vale Espacial", {
    highpass_hz: 28,
    lowpass_hz: 18500,
    anti_hiss_air_shelf_db: -0.6,
    reverb_enabled: true,
    reverb_mix: 0.28,
    reverb_pre_delay_ms: 28,
    reverb_room_size: 0.72,
    reverb_damping: 0.42,
    stereo_enabled: true,
    stereo_width: 1.35,
  }),
  preset("calor", "Calor Analógico", {
    highpass_hz: 30,
    lowpass_hz: 14500,
    anti_hiss_air_shelf_db: -2.2,
    eq_3band: { low_db: 1.2, mid_db: 0, high_db: -0.8 },
    warmth_enabled: true,
    tape_warmth_pct: 36,
  }),
];

/** Mudança feita pela pessoa: além do valor, anota o parâmetro para "Limpar som" respeitar. */
export const touchDsp = (chain: DspChain | undefined, patch: Partial<DspChain>): DspChain =>
  ({ ...chain, ...patch, user_locked: [...new Set([...(chain?.user_locked ?? []), ...Object.keys(patch)])].sort() });

const decimal = (value: number) => value.toFixed(1).replace("-", "−").replace(".", ",");

/** Limpeza das faixas sem passar por cima do que a pessoa ajustou, com o que mudou em cada uma. */
export function cleanSound(edl: Edl): { edl: Edl; report: string; changed: boolean } {
  const next = structuredClone(edl);
  let changed = false;
  const lines = next.tracks.map(track => {
    const chain: DspChain = (track.dsp_chain ??= {});
    const done: string[] = [], kept: string[] = [];
    const set = (key: keyof DspChain, value: number | boolean, label: string) => {
      if (chain[key] === value) return;
      if (chain.user_locked?.includes(key)) { kept.push(label); return; }
      Object.assign(chain, { [key]: value });
      done.push(label);
    };
    const highpass = Math.max(chain.highpass_hz ?? 0, track.role === "base_ambience" ? 28 : 22);
    const air = Math.min(chain.anti_hiss_air_shelf_db ?? 0, -1.5), harsh = Math.min(chain.de_harsh_cut_db ?? 0, -1.2);
    set("bypass_all", false, "efeitos ligados");
    set("de_clicker_enabled", true, "tira estalos");
    set("highpass_hz", highpass, `corte de graves em ${highpass} Hz`);
    set("anti_hiss_air_shelf_db", air, `chiado ${decimal(air)} dB`);
    set("de_harsh_cut_db", harsh, `aspereza ${decimal(harsh)} dB`);
    if (chain.de_harsh_band_hz == null) chain.de_harsh_band_hz = 3600;
    changed ||= done.length > 0;
    return `${track.name}: ${done.join(", ") || "nada a mudar"}${kept.length ? ` · mantive seu ajuste (${kept.join(", ")})` : ""}`;
  });
  return { edl: changed ? next : edl, report: lines.join("\n"), changed };
}
