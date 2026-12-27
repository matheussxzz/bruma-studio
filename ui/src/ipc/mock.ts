import type {
  AiModels,
  ScenePreview,
  SurfaceRecording,
  LayerSuggestion,
  SoundDescription,
  AiSessionStart,
  AiStatus,
  AudioDeviceInfo,
  CacheStats,
  CategoryStat,
  Edl,
  ExportDone,
  ExportEstimate,
  ExportOptions,
  ImageAnalysis,
  ImportAmbientWavResult,
  IntensityLevel,
  NativePlaybackState,
  BrumaAmbientProjectPayload,
  PreviewResult,
  ProjectInfo,
  ProjectState,
  Provider,
  ScanSummary,
  ScenePlan,
  SensationId,
  Settings,
  TrackOverview,
} from "./types";

function encodeMockWavBase64(kind: "rain" | "heavy" | "wind" | "thunder", durationSec: number, sampleRate: number, seed: number): string {
  const numChannels = 2;
  const bitsPerSample = 16;
  const numSamples = Math.max(sampleRate, Math.round(durationSec * sampleRate));
  const dataBytes = numSamples * numChannels * 2;
  const buffer = new ArrayBuffer(44 + dataBytes);
  const view = new DataView(buffer);

  const writeAscii = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i += 1) {
      view.setUint8(offset + i, text.charCodeAt(i));
    }
  };

  writeAscii(0, "RIFF");
  view.setUint32(4, 36 + dataBytes, true);
  writeAscii(8, "WAVE");
  writeAscii(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, numChannels, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * numChannels * (bitsPerSample / 8), true);
  view.setUint16(32, numChannels * (bitsPerSample / 8), true);
  view.setUint16(34, bitsPerSample, true);
  writeAscii(36, "data");
  view.setUint32(40, dataBytes, true);

  // Deterministic LCG PRNG + simple 1-pole lowpass per channel for soft ambient audio & realistic waveform
  let sL = (seed * 1664525 + 1013904223) >>> 0;
  let sR = ((seed + 97) * 1664525 + 1013904223) >>> 0;
  const nextL = () => {
    sL = (Math.imul(sL, 1664525) + 1013904223) >>> 0;
    return (sL / 0x80000000) - 1;
  };
  const nextR = () => {
    sR = (Math.imul(sR, 1664525) + 1013904223) >>> 0;
    return (sR / 0x80000000) - 1;
  };

  let lpL = 0;
  let lpR = 0;
  const alpha = kind === "thunder" ? 0.018 : kind === "wind" ? 0.045 : kind === "heavy" ? 0.22 : 0.14;
  const gain = kind === "thunder" ? 0.42 : kind === "wind" ? 0.28 : kind === "heavy" ? 0.24 : 0.20;
  let offset = 44;

  for (let i = 0; i < numSamples; i += 1) {
    const t = i / numSamples;
    // Smooth loop edge fade (40ms) so stems loop cleanly
    const fadeSamples = Math.min(numSamples / 10, Math.round(sampleRate * 0.04));
    const edgeEnv = i < fadeSamples ? i / fadeSamples : i > numSamples - fadeSamples ? (numSamples - i) / fadeSamples : 1;

    let env = 1;
    if (kind === "thunder") {
      const burst = Math.exp(-Math.pow((t - 0.35) * 6.5, 2)) + 0.65 * Math.exp(-Math.pow((t - 0.72) * 5.2, 2));
      env = 0.06 + 0.94 * burst;
    } else if (kind === "wind") {
      env = 0.45 + 0.45 * Math.sin(t * Math.PI * 2 * 1.5);
    } else if (kind === "heavy") {
      env = 0.78 + 0.2 * Math.sin(t * Math.PI * 4);
    } else {
      env = 0.84 + 0.12 * Math.sin(t * Math.PI * 2);
    }

    lpL += alpha * (nextL() - lpL);
    lpR += alpha * (nextR() - lpR);

    const outL = Math.max(-1, Math.min(1, lpL * gain * env * edgeEnv));
    const outR = Math.max(-1, Math.min(1, lpR * gain * env * edgeEnv));
    view.setInt16(offset, Math.round(outL * 32767), true);
    view.setInt16(offset + 2, Math.round(outR * 32767), true);
    offset += 4;
  }

  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    let chunk = "";
    for (let j = 0; j < slice.length; j += 1) {
      chunk += String.fromCharCode(slice[j]);
    }
    parts.push(chunk);
  }
  return btoa(parts.join(""));
}

function makeMockPeaks(kind: "rain" | "heavy" | "wind" | "thunder", count = 240): number[] {
  return Array.from({ length: count }, (_, i) => {
    const t = i / count;
    if (kind === "thunder") {
      if (t < 0.08) return 0.14 + (t / 0.08) * 0.79;
      if (t < 0.35) return Math.max(0.18, 0.92 * Math.exp(-(t - 0.08) * 3.8) + 0.11 * Math.sin(i * 1.4));
      return Math.max(0.06, 0.36 * Math.exp(-(t - 0.35) * 4.5) + 0.05 * Math.abs(Math.sin(i * 0.8)));
    }
    if (kind === "wind") {
      return Math.min(0.92, Math.max(0.14, 0.42 + 0.34 * Math.sin(t * Math.PI * 3.2) + 0.12 * Math.sin(i * 0.43)));
    }
    if (kind === "heavy") {
      return Math.min(0.95, Math.max(0.28, 0.58 + 0.2 * Math.sin(i * 0.65) + 0.11 * Math.cos(i * 1.5)));
    }
    return Math.min(0.86, Math.max(0.2, 0.45 + 0.16 * Math.sin(i * 0.5) + 0.09 * Math.cos(i * 1.3)));
  });
}

let mockPlaybackState = {
  is_playing: false,
  start_sec: 0,
  started_ms: 0,
};

let mockSettings: Settings = {
  vault_roots: ["D:\\Meu Drive\\MEU NEGÓCIO\\CANAIS\\EDIÇÃO\\SFX\\pond5"],
  data_dir: "C:\\Users\\MATHEUS\\Documents\\AudionStudio",
  exports_dir: "C:\\Users\\MATHEUS\\Documents\\AudionStudio\\Exports",
  provider: "antigravity",
  cache_max_mb: 6144,
  audio_output_device: null,
};

let mockCacheStats: CacheStats = {
  proxy_bytes: 318_767_104,
  peaks_bytes: 1_920_000,
  total_bytes: 320_687_104,
  proxy_count: 14,
  max_bytes: 6144 * 1024 * 1024,
};

const mockAudioDevices: AudioDeviceInfo[] = [
  { name: "Alto-falantes (Realtek(R) Audio)", is_default: true, sample_rate: 48000, channels: 2 },
  { name: "Fones Reference DAC (USB Audio 2.0)", is_default: false, sample_rate: 48000, channels: 2 },
  { name: "Focusrite Scarlett 2i2 USB", is_default: false, sample_rate: 48000, channels: 2 },
];

const sampleCategories: CategoryStat[] = [
  { category: "janela", count: 28, total_duration_sec: 2140 },
  { category: "chuva forte", count: 64, total_duration_sec: 5420 },
  { category: "trovoadas", count: 52, total_duration_sec: 1410 },
  { category: "vento", count: 29, total_duration_sec: 1980 },
  { category: "floresta", count: 41, total_duration_sec: 3250 },
  { category: "chuva fraca normal", count: 48, total_duration_sec: 4100 },
];

function buildMockScenePlan(args: {
  imagePath?: string | null;
  title?: string | null;
  description?: string | null;
  sensation?: SensationId | null;
  intensity?: IntensityLevel | null;
}): ScenePlan {
  const raw = `${args.title ?? ""} ${args.description ?? ""} ${args.imagePath ?? ""}`;
  const t = raw.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");

  const negatesIndoor =
    t.includes("ao ar livre") ||
    t.includes("ar livre") ||
    t.includes("sem janela") ||
    t.includes("sem abafar") ||
    t.includes("externo") ||
    t.includes("aberto");

  const hasWindowKeyword =
    t.includes("janela") ||
    t.includes("window") ||
    t.includes("vidro") ||
    t.includes("quarto") ||
    t.includes("sala") ||
    t.includes("interior");

  const hasShelteredKeyword =
    t.includes("cabana") ||
    t.includes("cabin") ||
    t.includes("telhado") ||
    t.includes("roof") ||
    t.includes("barraca") ||
    t.includes("tent") ||
    t.includes("carro");

  const environment_mode: "outdoor" | "indoor" | "sheltered" = negatesIndoor
    ? "outdoor"
    : hasWindowKeyword
    ? "indoor"
    : hasShelteredKeyword
    ? "sheltered"
    : "outdoor";

  const excluded: string[] = [];
  if (/sem\s+(trovao|trovoes|trovoada)/.test(t)) excluded.push("Trovões");
  if (/sem\s+vento/.test(t)) excluded.push("Vento");
  if (/sem\s+(lareira|fogo)/.test(t)) excluded.push("Lareira");
  if (/sem\s+grilo/.test(t)) excluded.push("Grilos");
  if (/sem\s+floresta/.test(t)) excluded.push("Floresta");
  if (/sem\s+chuva\s+forte/.test(t)) excluded.push("Chuva Forte");
  if (/sem\s+(abafar|janela|vidro)/.test(t)) excluded.push("Oclusão de Vidro");

  const included: string[] = [];
  if (t.includes("chuva") || t.includes("rain") || included.length === 0) included.push("Chuva Contínua");
  if (!excluded.includes("Oclusão de Vidro") && environment_mode === "indoor") included.push("Gotas no Vidro");
  if ((t.includes("floresta") || t.includes("mata") || t.includes("forest")) && !excluded.includes("Floresta")) {
    included.push("Floresta & Folhagem");
  }
  if ((t.includes("vento") || t.includes("wind")) && !excluded.includes("Vento")) included.push("Vento nas Copas");
  if ((t.includes("lareira") || t.includes("fogo") || t.includes("fire")) && !excluded.includes("Lareira")) {
    included.push("Lareira Aconchegante");
  }
  if ((t.includes("trovao") || t.includes("trovoes") || t.includes("tempest")) && !excluded.includes("Trovões")) {
    included.push("Trovões Distantes");
  }
  if (t.includes("riacho") || t.includes("agua") || t.includes("rio")) included.push("Riacho Suave");

  const hasStorm = (t.includes("tempest") || t.includes("trova")) && !excluded.includes("Trovões");
  const hasFocus = t.includes("foco") || t.includes("estudo") || t.includes("trabalho");
  const hasMedit = t.includes("medit") || t.includes("zen") || t.includes("respir");
  const hasCalm = t.includes("acalm") || t.includes("ansied");
  const hasRelax = t.includes("relax") || t.includes("tarde");

  const suggested_sensation: SensationId =
    args.sensation ??
    (hasStorm
      ? "tempestade"
      : hasFocus
      ? "foco"
      : hasMedit
      ? "meditar"
      : hasCalm
      ? "acalmar"
      : hasRelax
      ? "relaxar"
      : "dormir_profundo");

  const suggested_occlusion_pct =
    environment_mode === "outdoor" ? 0 : environment_mode === "sheltered" ? 24 : 42;
  const suggested_reverb_mix =
    environment_mode === "outdoor" ? 0.16 : environment_mode === "sheltered" ? 0.14 : 0.12;

  const cues: string[] = [];
  if (environment_mode === "outdoor") cues.push("Ambiente Aberto (Pass-Through)");
  else if (environment_mode === "indoor") cues.push("Ambiente Fechado (Vidro)");
  else cues.push("Abrigo / Cabana");
  if (t.includes("floresta") || t.includes("mata")) cues.push("Floresta Densa");
  if (t.includes("noite") || t.includes("dormir") || suggested_sensation === "dormir_profundo") {
    cues.push("Clima Noturno Profundo");
  }
  if (t.includes("lareira")) cues.push("Calor de Lareira");
  if (hasStorm) cues.push("Tempestade Dinâmica");

  const intensityLabel = args.intensity ?? "equilibrada";
  const acoustic_summary =
    environment_mode === "outdoor"
      ? `Cenário aberto (Pass-Through, 0% oclusão de vidro) para sensação ${suggested_sensation.replace("_", " ")} em intensidade ${intensityLabel}. Espectro 100% natural sem abafamento artificial.`
      : environment_mode === "indoor"
      ? `Cenário interno com vidro (~${suggested_occlusion_pct}% oclusão suave) e reverb espacial (${Math.round(suggested_reverb_mix * 100)}%) mantendo respiração orgânica.`
      : `Cenário abrigado (${suggested_occlusion_pct}% atenuação natural de teto/lona) com camadas balanceadas sem fadiga auditiva.`;

  const act_blueprint =
    suggested_sensation === "dormir_profundo"
      ? [
          "Ato 1 (0h–45m): Indução suave ao sono com crossfades longos (3.2s)",
          "Ato 2 (45m–4h): Base contínua aveludada 1/f sem sobressaltos",
          "Ato 3 (4h–7h): Densidade estável e micro-textura profunda",
          "Ato 4 (7h–10h): Declive gradual e retorno sereno",
        ]
      : [
          "Ato 1 (0h–2h30): Estabelecimento natural do ambiente",
          "Ato 2 (2h30–5h30): Evolução orgânica 1/f das texturas secundárias",
          "Ato 3 (5h30–8h): Pico atmosférico equilibrado",
          "Ato 4 (8h–10h): Fechamento contínuo sem emendas",
        ];

  return {
    environment_mode,
    included_elements: included,
    excluded_elements: excluded,
    suggested_sensation,
    suggested_preset: suggested_sensation,
    suggested_occlusion_pct,
    suggested_reverb_mix,
    act_blueprint,
    visual_cues: cues,
    acoustic_summary,
    warmth_score: t.includes("lareira") ? 0.86 : 0.56,
    brightness_score: t.includes("noite") || t.includes("dormir") ? 0.24 : 0.48,
    forest_score: t.includes("floresta") || t.includes("mata") ? 0.84 : 0.42,
  };
}

const sampleScenePlan = buildMockScenePlan({
  title: "Som de Chuva na Janela com Vista para a Floresta (10 Horas)",
  description: "Chuva batendo suavemente na janela com vista para a floresta à noite, vento leve nas árvores e trovões bem distantes para dormir profundo.",
  sensation: "dormir_profundo",
  intensity: "equilibrada",
});

const sampleEdl: Edl = {
  schema_version: "4.0.0",
  headphone_binaural: null,
  creative_brief: {
    seed: 849201744,
    variation: 0,
    novelty_score: 0.31,
    micro_event_kinds: ["goteira", "passaro", "madeira"],
    micro_events_per_hour: 2.6,
    drift_depth_db: 1.4,
    spatial_paths: [
      { layer: "heavy", waypoints: [[0, -0.42, 0.1], [0.38, -0.1, 0.32], [1, 0.36, 0.55]], story: "A chuva densa começa à esquerda e termina à direita, afastando-se aos poucos" },
      { layer: "wind", waypoints: [[0, 0.5, 0.4], [0.6, -0.2, 0.2], [1, 0.1, 0.45]], story: "O vento começa à direita e termina no centro, vai e volta de longe" },
    ],
  },
  project_id: "550e8400-e29b-41d4-a716-446655440042",
  uniqueness_seed: 849201744,
  total_duration_sec: 36000,
  sample_rate: 48000,
  target_lufs: -18.5,
  true_peak_max_dbtp: -1.2,
  sensation: "dormir_profundo",
  tracks: [
    {
      id: "trk_rain_base",
      name: "Chuva na Janela (Base)",
      role: "base_ambience",
      color_token: "rain_blue",
      gain_db: -1.5,
      pan: 0,
      mute: false,
      solo: false,
      dsp_chain: {
        bypass_all: false,
        eq_enabled: true,
        highpass_hz: 32,
        lowpass_hz: 16500,
        anti_hiss_air_shelf_db: -1.4,
        downward_expander_enabled: false,
        eq_3band: { low_db: 0.4, mid_db: 0, high_db: -0.6 },
        occlusion_enabled: true,
        window_occlusion_pct: 42,
        reverb_enabled: true,
        reverb_mix: 0.14,
        reverb_pre_delay_ms: 18,
        reverb_room_size: 0.45,
        reverb_damping: 0.55,
        stereo_enabled: false,
        stereo_width: 1.0,
        warmth_enabled: false,
        tape_warmth_pct: 16,
        autopan_enabled: false,
        de_clicker_enabled: false,
      },
      segments: [
        {
          segment_id: "seg_base_01",
          source_clip_id: "clip_9f8a21c4b703d1e2",
          source_start_sec: 0,
          source_end_sec: 48,
          timeline_start_sec: 0,
          timeline_end_sec: 14400,
          remix_mode: "Audition_Seamless_Remix",
          sub_slice_range_sec: [22, 46],
          crossfade_ms: 2400,
          transition_in_crossfade_ms: 2800,
          crossfade_curve: "equal_power",
          segment_seed: 1104,
          slack_variation_pct: 65,
          automation_points: [
            { time_sec: 0, gain_db: -4.5 },
            { time_sec: 2700, gain_db: -0.5 },
            { time_sec: 9500, gain_db: 0.4 },
            { time_sec: 14400, gain_db: -0.5 },
          ],
        },
        {
          segment_id: "seg_base_02",
          source_clip_id: "clip_9f8a21c4b703d1e2",
          source_start_sec: 40,
          source_end_sec: 98,
          timeline_start_sec: 14400,
          timeline_end_sec: 25200,
          remix_mode: "SubSlice_Shuffle",
          sub_slice_range_sec: [24, 54],
          crossfade_ms: 2600,
          transition_in_crossfade_ms: 2200,
          crossfade_curve: "equal_power",
          segment_seed: 2208,
          slack_variation_pct: 72,
          automation_points: [
            { time_sec: 14400, gain_db: -0.5 },
            { time_sec: 19800, gain_db: 1.2 },
            { time_sec: 25200, gain_db: -0.2 },
          ],
        },
        {
          segment_id: "seg_base_03",
          source_clip_id: "clip_9f8a21c4b703d1e2",
          source_start_sec: 90,
          source_end_sec: 138,
          timeline_start_sec: 25200,
          timeline_end_sec: 36000,
          remix_mode: "Audition_Seamless_Remix",
          sub_slice_range_sec: [22, 45],
          crossfade_ms: 2400,
          transition_in_crossfade_ms: 2200,
          crossfade_curve: "equal_power",
          segment_seed: 3301,
          slack_variation_pct: 60,
          automation_points: [
            { time_sec: 25200, gain_db: -0.2 },
            { time_sec: 30600, gain_db: -1.4 },
            { time_sec: 36000, gain_db: -4.0 },
          ],
        },
      ],
    },
    {
      id: "trk_heavy_rain",
      name: "Chuva na Floresta (Textura)",
      role: "secondary_texture",
      color_token: "heavy_rain_indigo",
      gain_db: -5.5,
      pan: 0,
      mute: false,
      solo: false,
      dsp_chain: {
        bypass_all: false,
        eq_enabled: true,
        highpass_hz: 45,
        lowpass_hz: 15000,
        anti_hiss_air_shelf_db: -1.8,
        occlusion_enabled: true,
        window_occlusion_pct: 48,
        stereo_enabled: true,
        stereo_width: 1.32,
        reverb_enabled: false,
        warmth_enabled: false,
        autopan_enabled: false,
      },
      segments: [
        {
          segment_id: "seg_heavy_01",
          source_clip_id: "clip_4a72c8109d32f510",
          source_start_sec: 0,
          source_end_sec: 55,
          timeline_start_sec: 0,
          timeline_end_sec: 19800,
          remix_mode: "SubSlice_Shuffle",
          sub_slice_range_sec: [24, 52],
          crossfade_ms: 2200,
          transition_in_crossfade_ms: 2600,
          crossfade_curve: "equal_power",
          segment_seed: 4410,
          slack_variation_pct: 75,
          automation_points: [
            { time_sec: 0, gain_db: -8 },
            { time_sec: 9000, gain_db: -2 },
            { time_sec: 16200, gain_db: 1.2 },
            { time_sec: 19800, gain_db: 0 },
          ],
        },
        {
          segment_id: "seg_heavy_02",
          source_clip_id: "clip_4a72c8109d32f510",
          source_start_sec: 36,
          source_end_sec: 90,
          timeline_start_sec: 19800,
          timeline_end_sec: 36000,
          remix_mode: "Audition_Seamless_Remix",
          sub_slice_range_sec: [22, 50],
          crossfade_ms: 2400,
          transition_in_crossfade_ms: 2200,
          crossfade_curve: "equal_power",
          segment_seed: 4411,
          slack_variation_pct: 68,
          automation_points: [
            { time_sec: 19800, gain_db: 0 },
            { time_sec: 26000, gain_db: -3.5 },
            { time_sec: 36000, gain_db: -7.5 },
          ],
        },
      ],
    },
    {
      id: "trk_wind",
      name: "Ventania nas Copas",
      role: "secondary_texture",
      color_token: "wind_teal",
      gain_db: -8.0,
      pan: 0.06,
      mute: false,
      solo: false,
      dsp_chain: {
        bypass_all: false,
        eq_enabled: true,
        highpass_hz: 40,
        lowpass_hz: 12000,
        autopan_enabled: true,
        wind_autopan_hz: 0.08,
        wind_autopan_depth: 0.6,
        reverb_enabled: true,
        reverb_mix: 0.2,
        reverb_pre_delay_ms: 24,
        reverb_room_size: 0.65,
        reverb_damping: 0.5,
      },
      segments: [
        {
          segment_id: "seg_wind_01",
          source_clip_id: "clip_71cc90b211a84e01",
          source_start_sec: 0,
          source_end_sec: 48,
          timeline_start_sec: 14400,
          timeline_end_sec: 18720,
          remix_mode: "Audition_Seamless_Remix",
          sub_slice_range_sec: [20, 46],
          crossfade_ms: 2800,
          transition_in_crossfade_ms: 3200,
          crossfade_curve: "equal_power",
          segment_seed: 5510,
          slack_variation_pct: 55,
          automation_points: [
            { time_sec: 14400, gain_db: -18 },
            { time_sec: 15350, gain_db: -1.5 },
            { time_sec: 16800, gain_db: 0.8 },
            { time_sec: 18720, gain_db: -20 },
          ],
        },
      ],
    },
    {
      id: "trk_thunder",
      name: "Trovões Distantes",
      role: "event_drama",
      color_token: "thunder_amber",
      gain_db: -5.0,
      pan: -0.15,
      mute: false,
      solo: false,
      dsp_chain: {
        bypass_all: false,
        eq_enabled: true,
        highpass_hz: 24,
        lowpass_hz: 2800,
        downward_expander_enabled: true,
        reverb_enabled: true,
        reverb_mix: 0.28,
        reverb_pre_delay_ms: 32,
        reverb_room_size: 0.78,
      },
      segments: Array.from({ length: 10 }, (_, i) => {
        const start = 2200 + i * 3150;
        return {
          segment_id: `seg_thunder_${i + 1}`,
          source_clip_id: "clip_b81d04f92004ca77",
          source_start_sec: 0,
          source_end_sec: 22,
          timeline_start_sec: start,
          timeline_end_sec: start + 22,
          remix_mode: "OneShot_Event" as const,
          crossfade_ms: 650,
          transition_in_crossfade_ms: 500,
          crossfade_curve: "s_curve" as const,
        };
      }),
    },
  ],
  chapter_markers: [
    { time_sec: 12, label: "Início (Indução)", highlight_audition: true },
    { time_sec: 14392, label: "4h Transição", highlight_audition: true },
    { time_sec: 16200, label: "4h30 Ventania", highlight_audition: true },
    { time_sec: 25192, label: "7h Parte Final", highlight_audition: true },
    { time_sec: 35975, label: "Emenda Final", highlight_audition: true },
  ],
};

let mockProject: ProjectState = {
  info: {
    project_id: sampleEdl.project_id,
    slug: "chuva-na-janela-floresta-10h",
    title: "Som de Chuva na Janela com Vista para a Floresta (10 Horas)",
    description:
      "Chuva batendo suavemente na janela com vista para a floresta à noite, vento leve nas árvores e trovões bem distantes para dormir profundo.",
    sensation: "dormir_profundo",
    intensity: "equilibrada",
    scene_plan: sampleScenePlan,
    bundle_path: "C:\\Users\\MATHEUS\\Documents\\AudionStudio\\projects\\chuva-na-janela-floresta-10h.audionproj",
    image_path: null,
    duration_sec: 36000,
    style_preset: "dormir_profundo",
    uniqueness_seed: 849201744,
    created_at: new Date().toISOString(),
  },
  edl: sampleEdl,
  edl_version: 1,
  chat: [
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "revisor",
      stage: "review",
      message: "Revisei 14 vídeos anteriores (Chuva no Telhado de Zinco, Tempestade na Cabana, Garoa na Varanda). 6 gravações aparecem em 2+ vídeos e terão prioridade baixa.",
      progress_pct: 6,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "diretor_criativo",
      stage: "ideation",
      message: "Direção v4 (seed #849201744, novidade 0.31): indução suave nos primeiros 40 min, chuva contínua na janela e trovões distantes controlados.",
      progress_pct: 20,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "curador",
      stage: "curation",
      message: "Varredura completa das zonas limpas nos arquivos reais (sem corte em 120s): chuva na janela, textura de floresta, vento e trovões sem estalos.",
      progress_pct: 45,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "remix_engineer",
      stage: "remix",
      message: "Macro-blocos (22–54s) fatiados com curva 1/f Voss-McCartney, pitch neutro 1.0 e crossfades longos Equal-Power.",
      progress_pct: 75,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "espacializador",
      stage: "spatial",
      message: "Narrativa espacial: a chuva densa começa à esquerda e termina à direita, afastando-se aos poucos; o vento começa à direita e termina no centro.",
      progress_pct: 48,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "microeventos",
      stage: "events",
      message: "19 microeventos raros espalhados sem padrão: Goteira, Pássaro ao longe, Madeira estalando.",
      progress_pct: 52,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "auditor_originalidade",
      stage: "originality",
      message: "Aprovado: reuso máximo de trechos 12%, distância criativa 0.31.",
      progress_pct: 60,
    },
    {
      ts: new Date().toISOString(),
      kind: "agent",
      agent_role: "auditor_qa",
      stage: "qa",
      message: "Auditoria concluída: -18.5 LUFS, True Peak -1.2 dBTP, fase +0.86.",
      progress_pct: 100,
    },
  ],
  report: {
    summary_md:
      "### Relatório de Edição v3 — Chuva na Janela com Vista para a Floresta\n\n- **Modo de Ambiente:** Fechado (Vidro · 42% oclusão suave)\n- **Sensação:** Dormir Profundo (-18.5 LUFS)\n- **Camada Base:** macro-janelas limpas de 22–54s com variação aperiodica 1/f.\n- **QA Anti-Chiado:** True Peak real -1.2 dBTP, correlação estéreo +0.86.",
    layers_breakdown: [
      {
        track_id: "trk_rain_base",
        track_name: "Chuva na Janela (Base)",
        clip_id: "clip_9f8a21c4b703d1e2",
        filename: "073765186-light-rain-window.wav",
        slices: [
          { source: "00:00–00:48", timeline: "00:00:00 → 04:00:00", jump_to_sec: 0 },
          { source: "00:40–01:38", timeline: "04:00:00 → 07:00:00", jump_to_sec: 14400 },
          { source: "01:30–02:18", timeline: "07:00:00 → 10:00:00", jump_to_sec: 25200 },
        ],
        notes: "Macro-blocos remixados sem repetição mecânica",
      },
      {
        track_id: "trk_wind",
        track_name: "Ventania nas Copas",
        clip_id: "clip_71cc90b211a84e01",
        filename: "vento_floresta_04.wav",
        slices: [{ source: "00:00–00:48", timeline: "04:00:00 → 05:12:00", jump_to_sec: 14400 }],
        notes: "Entrada em curva de sino às 4h",
      },
    ],
    qa_badge: {
      integrated_lufs: -18.5,
      true_peak_dbtp: -1.2,
      noise_floor_dbfs: -68.2,
      hiss_ratio_db: -10.4,
      phase_correlation: 0.86,
      seam_max_delta_db: 0.4,
      approved: true,
    },
    audition_bookmarks: sampleEdl.chapter_markers.map((m) => ({ label: m.label, time_sec: m.time_sec })),
    originality: {
      max_source_reuse_pct: 12,
      closest_video: "Chuva no Telhado de Zinco (10 Horas)",
      creative_distance: 0.31,
      approved: true,
      notes: ["Aprovado: reuso máximo de trechos 12%, distância criativa 0.31."],
    },
    creative_notes: [
      "Seed #849201744 (take 1). A EDL salva no projeto reproduz este vídeo exatamente; \"Nova variação\" cria outro inédito.",
      "Novidade em relação aos vídeos anteriores: 0.31.",
      "A chuva densa começa à esquerda e termina à direita, afastando-se aos poucos",
      "Microeventos (19): Goteira, Pássaro ao longe, Madeira estalando.",
      "Movimento lento: inclinação espectral de até 1.4 dB em ciclos de 10–40 min.",
    ],
  },
  clips: {
    clip_9f8a21c4b703d1e2: {
      clip_id: "clip_9f8a21c4b703d1e2",
      filename: "073765186-light-rain-window.wav",
      category: "janela",
      duration_sec: 180,
      sample_rate: 48000,
      channels: 2,
      peaks: makeMockPeaks("rain"),
    },
    clip_4a72c8109d32f510: {
      clip_id: "clip_4a72c8109d32f510",
      filename: "049674435-heavy-rainstorm.wav",
      category: "chuva forte",
      duration_sec: 160,
      sample_rate: 48000,
      channels: 2,
      peaks: makeMockPeaks("heavy"),
    },
    clip_71cc90b211a84e01: {
      clip_id: "clip_71cc90b211a84e01",
      filename: "vento_floresta_04.wav",
      category: "vento",
      duration_sec: 95,
      sample_rate: 48000,
      channels: 2,
      peaks: makeMockPeaks("wind"),
    },
    clip_b81d04f92004ca77: {
      clip_id: "clip_b81d04f92004ca77",
      filename: "288099409-storm-thunder.wav",
      category: "trovoadas",
      duration_sec: 22,
      sample_rate: 48000,
      channels: 2,
      peaks: makeMockPeaks("thunder"),
    },
  },
};

let mockModels: AiModels = {
  claude_available: true,
  models: [
    { id: "studio-builtin", label: "Motor interno (Diretor + Revisor do estúdio)", runtime: "builtin", note: "Sorteia 16 direções e escolhe a mais diferente dos vídeos anteriores. Não usa IA externa.", vision: false, provider: "interno" },
    { id: "claude-opus-5-5", label: "Claude Opus 5.5", runtime: "claude_cli", note: "Mais capaz; melhor para pedidos complexos.", vision: true, provider: "claude" },
    { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5", runtime: "claude_cli", note: "Equilíbrio entre qualidade e velocidade (padrão).", vision: true, provider: "claude" },
    { id: "claude-haiku-5-5", label: "Claude Haiku 5.5", runtime: "claude_cli", note: "Mais rápido e econômico.", vision: true, provider: "claude" },
    { id: "claude-fable-5-2", label: "Claude Fable 5.2", runtime: "claude_cli", note: "Modelo Fable da Anthropic.", vision: true, provider: "claude" },
    { id: "gpt-6.2-sol", label: "GPT-6.2-Sol", runtime: "codex_cli", note: "Fast, go-to model for coding and everyday work.", vision: true, provider: "codex" },
    { id: "gpt-6.2-astra", label: "GPT-6.2-Astra", runtime: "codex_cli", note: "", vision: true, provider: "codex" },
    { id: "gemini-cli-default", label: "Gemini (modelo padrão do Gemini CLI)", runtime: "gemini_cli", note: "Usa o modelo que o Gemini CLI escolher.", vision: true, provider: "gemini" },
    { id: "mcp-antigravity", label: "Antigravity", runtime: "mcp_host", note: "Peça pelo chat do Antigravity; o modelo é o escolhido lá.", vision: false, provider: "mcp" },
    { id: "mcp-codex-app", label: "Codex (app)", runtime: "mcp_host", note: "Peça pelo app do Codex; o modelo é o escolhido lá.", vision: false, provider: "mcp" },
  ],
  providers: [
    { id: "interno", label: "Motor interno do estúdio", available: true },
    { id: "claude", label: "Claude Code", available: true },
    { id: "codex", label: "Codex", available: true },
    { id: "gemini", label: "Gemini / Antigravity", available: true },
    { id: "mcp", label: "Só via MCP (a IA roda no Antigravity, Codex ou Claude Code)", available: true },
  ],
  roles: [
    { role: "diretor", label: "Cérebro da criação", model: "studio-builtin", provider: "interno" },
    { role: "chat", label: "Assistente do chat", model: "claude-sonnet-5-5", provider: "claude" },
    { role: "descritor_imagem", label: "Descritor da imagem", model: "claude-sonnet-5-5", provider: "claude" },
  ],
};

const mockVersions = new Map<string, ProjectState>();

export const mockApi = {
  surface_recordings: async (surface: string): Promise<SurfaceRecording[]> => ["rain-" + surface + "-metal-loop-03.wav", "gentle-rain-" + surface + "-night-long-recording-stereo.wav"]
    .map((filename, i) => ({ clip_id: filename, file: surface + "/" + filename, filename, category: surface, duration_sec: 45 + i * 400, used_in: i })),
  suggest_layers: async (seen: string[], useAi: boolean): Promise<{ source: string; items: LayerSuggestion[] }> => ({ source: useAi ? "IA de demonstração" : "Bruma", items: [
    { clip_id: "poca", filename: "rain-puddle-07.wav", name: "Gotas na poça", why: "Dá chão à cena: a água que já caiu também soa.", used_in: 0, per_hour: 0, level_db: -9, pan: -.3 },
    { clip_id: "trovao", filename: "distant-thunder.wav", name: "Trovão distante", why: "Poucos por hora, bem longe: dá tamanho à tempestade.", used_in: 2, per_hour: 1.5, level_db: -6, pan: 0 },
  ].filter(item => !seen.includes(item.clip_id)) }),
  preview_layers: async (args: { title?: string; description: string }): Promise<ScenePreview> => ({
    surface: args.description.match(/^Superfície da chuva: (\w+)/m)?.[1] ?? (/telhado/i.test(args.title ?? "") ? "telhado" : null),
    included: ["chuva_suave", "trovao"], excluded: ["vento"],
    layer_map: /\d\d:\d\d:\d\d a /.test(args.description) ? { camadas: [
      { som: "a chuva fina bate no vidro lateral, à direita", tipo: "cama", distancia: "perto", inicio: "00:00:00", fim: "10:00:00" },
      { som: "a água cai nas folhas das coníferas", tipo: "cama", distancia: "longe", inicio: "02:00:00", fim: "08:00:00" },
      { som: "um trovão distante passa", tipo: "evento", distancia: "longe", inicio: "04:00:00", fim: "10:00:00" },
    ] } : null,
  }),
  get_settings: async (): Promise<Settings> => mockSettings,
  update_settings: async (args: {
    exportsDir?: string | null;
    cacheMaxMb?: number | null;
    audioOutputDevice?: string | null;
  }): Promise<Settings> => {
    const nextDevice =
      args.audioOutputDevice === undefined
        ? mockSettings.audio_output_device
        : args.audioOutputDevice === "" || args.audioOutputDevice === null
        ? null
        : args.audioOutputDevice;
    const nextCacheMb = args.cacheMaxMb ?? mockSettings.cache_max_mb ?? 6144;
    mockSettings = {
      ...mockSettings,
      exports_dir: args.exportsDir || mockSettings.exports_dir,
      cache_max_mb: nextCacheMb,
      audio_output_device: nextDevice,
    };
    mockCacheStats = { ...mockCacheStats, max_bytes: nextCacheMb * 1024 * 1024 };
    return mockSettings;
  },
  set_vault_roots: async (roots: string[]): Promise<Settings> => {
    mockSettings = { ...mockSettings, vault_roots: roots };
    return mockSettings;
  },
  set_provider: async (provider: Provider): Promise<Settings> => {
    mockSettings = { ...mockSettings, provider };
    return mockSettings;
  },
  list_audio_devices: async (): Promise<AudioDeviceInfo[]> => mockAudioDevices,
  get_cache_stats: async (): Promise<CacheStats> => mockCacheStats,
  clear_cache: async (): Promise<CacheStats> => {
    mockCacheStats = {
      ...mockCacheStats,
      proxy_bytes: 0,
      proxy_count: 0,
      total_bytes: mockCacheStats.peaks_bytes,
    };
    return mockCacheStats;
  },
  scan_vault: async (): Promise<ScanSummary> => ({
    total_files: 438,
    indexed: 438,
    new_files: 0,
    skipped: 438,
    categories: sampleCategories,
  }),
  get_categories: async (): Promise<CategoryStat[]> => sampleCategories,
  create_project: async (args: {
    title: string;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
    imagePath: string | null;
    durationSec: number;
    stylePreset?: string | null;
    loopTailSeconds?: number | null;
  }): Promise<ProjectInfo> => {
    const plan = buildMockScenePlan({
      imagePath: args.imagePath,
      title: args.title,
      description: args.description,
      sensation: args.sensation,
      intensity: args.intensity,
    });
    const sensation = args.sensation ?? plan.suggested_sensation;
    const intensity = args.intensity ?? "equilibrada";
    const nextEdl = structuredClone(sampleEdl);
    nextEdl.total_duration_sec = args.durationSec;
    nextEdl.sensation = sensation;
    if (plan.environment_mode === "outdoor") {
      nextEdl.tracks = nextEdl.tracks.map((trk) => ({
        ...trk,
        dsp_chain: {
          ...trk.dsp_chain,
          occlusion_enabled: false,
          window_occlusion_pct: 0,
        },
      }));
    }
    if (plan.excluded_elements.includes("Trovões")) {
      nextEdl.tracks = nextEdl.tracks.filter((trk) => trk.id !== "trk_thunder");
    }
    if (plan.excluded_elements.includes("Vento")) {
      nextEdl.tracks = nextEdl.tracks.filter((trk) => trk.id !== "trk_wind");
    }

    mockProject = {
      ...mockProject,
      edl: nextEdl,
      edl_version: 1,
      info: {
        ...mockProject.info,
        title: args.title,
        description: args.description ?? undefined,
        sensation,
        intensity,
        scene_plan: plan,
        image_path: args.imagePath,
        duration_sec: args.durationSec,
        loop_tail_seconds: args.loopTailSeconds ?? undefined,
        style_preset: args.stylePreset ?? sensation,
        uniqueness_seed: Math.floor(Math.random() * 900_000_000) + 1000,
      },
    };
    return mockProject.info;
  },
  list_projects: async (): Promise<ProjectInfo[]> => [mockProject.info, ...[...mockVersions.values()]
    .filter(item => item.info.slug !== mockProject.info.slug).map(item => item.info)],
  open_project: async (slug: string): Promise<ProjectState> => {
    if (slug === mockProject.info.slug) return mockProject;
    const item = mockVersions.get(slug);
    if (item) {
      mockVersions.set(mockProject.info.slug, mockProject);
      mockProject = item;
    }
    return mockProject;
  },
  get_project_state: async (): Promise<ProjectState | null> => mockProject,
  save_edl: async (edl: Edl): Promise<ProjectState> => {
    mockProject = { ...mockProject, edl, edl_version: mockProject.edl_version + 1 };
    return mockProject;
  },
  native_update_edl: async (edl: Edl): Promise<void> => {
    mockProject = { ...mockProject, edl };
  },
  undo_edl: async (): Promise<ProjectState> => mockProject,
  get_track_overviews: async (points: number): Promise<TrackOverview[]> =>
    (mockProject.edl?.tracks ?? []).map((t, ti) => ({
      track_id: t.id,
      points: Array.from({ length: points }, (_, i) => {
        const phase = (i / points) * 20 + ti;
        return 0.35 + 0.45 * Math.abs(Math.sin(phase));
      }),
    })),
  get_clip_peaks: async (_args: { clipId: string; startSec: number; endSec: number; buckets: number }): Promise<number[]> =>
    Array.from({ length: _args.buckets }, (_, i) => 0.25 + 0.6 * Math.abs(Math.sin(i * 0.4))),
  preview_render: async (startSec: number, durationSec: number): Promise<PreviewResult> => ({
    path: "",
    start_sec: startSec,
    duration_sec: durationSec,
    integrated_lufs: mockProject.edl?.target_lufs ?? -18.5,
    true_peak_dbtp: -1.2,
  }),
  native_play: async (startSec: number): Promise<PreviewResult> => {
    mockPlaybackState = {
      is_playing: true,
      start_sec: startSec,
      started_ms: Date.now(),
    };
    return {
      path: "",
      start_sec: startSec,
      duration_sec: mockProject.edl?.total_duration_sec ?? 36000,
      integrated_lufs: mockProject.edl?.target_lufs ?? -18.5,
      true_peak_dbtp: -1.2,
    };
  },
  native_stop: async (): Promise<void> => {
    mockPlaybackState.is_playing = false;
  },
  native_position: async (): Promise<NativePlaybackState> => {
    if (!mockPlaybackState.is_playing) {
      return {
        is_playing: false,
        position_sec: mockPlaybackState.start_sec,
        peak_l: 0,
        peak_r: 0,
        rms_l: 0,
        rms_r: 0,
        momentary_lufs: -60,
      };
    }
    const now = Date.now();
    const elapsed = (now - mockPlaybackState.started_ms) / 1000;
    const total = mockProject.edl?.total_duration_sec ?? 36000;
    const pos = Math.min(total, mockPlaybackState.start_sec + elapsed);
    const activeBypass = mockProject.edl?.tracks.some((t) => !t.mute && !t.dsp_chain?.bypass_all);
    const modL = 0.22 + 0.14 * Math.sin(now * 0.0065) + 0.08 * Math.cos(now * 0.017);
    const modR = 0.21 + 0.14 * Math.cos(now * 0.0058) + 0.08 * Math.sin(now * 0.015);
    const peak_l = Math.min(0.88, Math.max(0.08, modL * (activeBypass ? 1.15 : 1.0)));
    const peak_r = Math.min(0.88, Math.max(0.08, modR * (activeBypass ? 1.15 : 1.0)));
    const rms_l = peak_l * 0.62;
    const rms_r = peak_r * 0.62;
    const targetLufs = mockProject.edl?.target_lufs ?? -18.5;
    return {
      is_playing: pos < total,
      position_sec: pos,
      peak_l,
      peak_r,
      rms_l,
      rms_r,
      momentary_lufs: targetLufs + Math.sin(now * 0.002) * 1.1,
    };
  },
  analyze_image: async (args: { imagePath: string | null; title: string }): Promise<ImageAnalysis> => {
    const plan = buildMockScenePlan({ imagePath: args.imagePath, title: args.title });
    return {
      visual_cues: plan.visual_cues,
      acoustic_summary: plan.acoustic_summary,
      suggested_preset: plan.suggested_preset,
      suggested_reverb_mix: plan.suggested_reverb_mix,
      suggested_occlusion_pct: plan.suggested_occlusion_pct,
      warmth_score: plan.warmth_score,
      brightness_score: plan.brightness_score,
      forest_score: plan.forest_score,
    };
  },
  analyze_scene_brief: async (args: {
    imagePath?: string | null;
    title?: string | null;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
  }): Promise<ScenePlan> => buildMockScenePlan(args),
  estimate_export: async (opts: ExportOptions): Promise<ExportEstimate> => {
    const dur = mockProject.edl?.total_duration_sec ?? 36000;
    const wav = opts.wav ? dur * opts.sample_rate * 2 * (opts.bit_depth === 24 ? 3 : 2) : 0;
    const mp3 = opts.mp3 ? dur * 40000 : 0;
    const m4a = opts.m4a ? dur * 40000 : 0;
    const total = wav + mp3 + m4a;
    return {
      wav_bytes: wav,
      mp3_bytes: mp3,
      m4a_bytes: m4a,
      free_bytes: 380e9,
      required_bytes: Math.max(total * 1.15, total + 5e9),
      ok: true,
      output_dir: mockSettings.exports_dir,
    };
  },
  start_export: async (): Promise<void> => {},
  cancel_export: async (): Promise<void> => {},
  get_ai_status: async (): Promise<AiStatus> => ({
    provider: mockSettings.provider,
    claude_available: true,
    antigravity_mcp_registered: true,
    claude_code_mcp_registered: true,
    codex_mcp_registered: true,
    mcp_binary_path: "target\\release\\audion-studio-mcp.exe",
    session_running: false,
  }),
  register_antigravity_mcp: async (): Promise<AiStatus> => ({
    provider: mockSettings.provider,
    claude_available: true,
    antigravity_mcp_registered: true,
    claude_code_mcp_registered: true,
    codex_mcp_registered: true,
    mcp_binary_path: "target\\release\\audion-studio-mcp.exe",
    session_running: false,
  }),
  start_ai_session: async (): Promise<AiSessionStart> => ({ mode: "spawned", prompt: "" }),
  send_chat_message: async (text: string): Promise<void> => {
    const norm = text.toLowerCase();
    if (norm.includes("remover") && norm.includes("trov") && mockProject.edl && mockProject.edl.tracks.length > 1) {
      mockProject.edl = {
        ...mockProject.edl,
        tracks: mockProject.edl.tracks.filter((t) => t.id !== "trk_thunder"),
      };
      mockProject.edl_version += 1;
    }
    mockProject.chat = [
      ...mockProject.chat,
      { ts: new Date().toISOString(), kind: "user", agent_role: "user", stage: "chat", message: text },
      {
        ts: new Date().toISOString(),
        kind: "agent",
        agent_role: "remix_engineer",
        stage: "remix",
        message: `Comando composto executado: "${text}" (modo preview navegador).`,
        diff_summary: "EDL v3 atualizada · DSP e camadas sincronizados",
        preview_jump_sec: 14400,
      },
    ];
  },
  stop_ai_session: async (): Promise<void> => {},
  list_ai_models: async (): Promise<AiModels> => mockModels,
  set_agent_model: async (role: string, model: string): Promise<AiModels> => {
    const provider = mockModels.models.find((m) => m.id === model)?.provider ?? "claude";
    mockModels = { ...mockModels, roles: mockModels.roles.map((r) => (r.role === role ? { ...r, model, provider } : r)) };
    return mockModels;
  },
  describe_image_sound: async (args: { imagePath: string; title?: string; notes?: string }): Promise<SoundDescription> => {
    await new Promise((r) => setTimeout(r, 700));
    return {
      text:
        "O ouvinte está dentro de uma cabana de madeira, de frente para uma janela grande com vista para a mata escura. " +
        "A chuva cai fina e constante no vidro e engrossa no telhado de zinco, com gotas pesadas escorrendo pela calha. " +
        "Ao fundo, a floresta respira com folhas molhadas e grilos baixos nas primeiras horas. Incluir vento leve nas copas, " +
        "trovões muito distantes e raros e uma goteira ocasional dentro da cabana. Sem trovões próximos, sem pássaros antes do amanhecer. " +
        "A chuva começa mais à esquerda e se espalha pelo telhado; depois de 6 horas perde força e os primeiros pássaros aparecem ao longe. " +
        `Sensação: dormir profundo.${args.notes ? " " + args.notes : ""}`,
      title: "Som de Chuva na Cabana de Madeira com Vista para a Mata (10 Horas para Dormir)",
      source: "claude",
      model: mockModels.roles.find((r) => r.role === "descritor_imagem")?.model ?? "claude-sonnet-5-5",
      warning: null,
    };
  },
  list_studio_agents: async (): Promise<[string, string][]> => [
    ["revisor", "Revisor: resume os vídeos anteriores e o que não repetir"],
    ["espacializador", "Espacializador: cria uma nova narrativa de movimento no espaço"],
    ["microeventos", "Microeventos: sorteia novos eventos raros (goteiras, madeira, pássaros...)"],
    ["movimento_lento", "Movimento lento: novo drift espectral de 10–40 min"],
    ["auditor_originalidade", "Auditor de originalidade: mede repetição contra vídeos anteriores"],
  ],
  run_studio_agent: async (role: string): Promise<string> => {
    const msg =
      role === "microeventos"
        ? "22 microeventos novos: Madeira estalando, Sino de vento, Carro na pista molhada."
        : role === "espacializador"
          ? "Nova narrativa espacial: a ambiência começa no centro e termina à esquerda, chegando mais perto com o tempo."
          : role === "revisor"
            ? "Revisei 14 vídeos anteriores. Microeventos mais usados: goteira (6x), passaro (5x)."
            : role === "movimento_lento"
              ? "Novo movimento lento: até 1.9 dB em ciclos de 10–40 min."
              : "Aprovado: reuso máximo de trechos 12%, distância criativa 0.31.";
    mockProject.chat = [
      ...mockProject.chat,
      { ts: new Date().toISOString(), kind: "agent", agent_role: role, stage: "agent", message: msg, progress_pct: 100 },
    ];
    mockProject.edl_version += 1;
    return msg;
  },
  new_variation: async (): Promise<ProjectInfo> => {
    const seed = Math.floor(Math.random() * 4_000_000_000);
    const project = structuredClone(mockProject);
    const group = project.info.variation_group ?? project.info.project_id;
    const number = Math.max(1, ...[...mockVersions.values(), mockProject].filter(item =>
      (item.info.variation_group ?? item.info.project_id) === group).map(item => item.info.variation_number ?? 1)) + 1;
    project.info = { ...project.info, project_id: crypto.randomUUID(), variation_group: group,
      variation_number: number, slug: `mock-${group}-v${number}`, uniqueness_seed: seed };
    if (project.edl) project.edl = { ...project.edl, project_id: project.info.project_id, uniqueness_seed: seed };
    mockVersions.set(project.info.slug, project);
    return project.info;
  },
  set_project_loop: async (seconds: number | null): Promise<ProjectInfo> => {
    mockProject = { ...mockProject, info: { ...mockProject.info, loop_tail_seconds: seconds ?? undefined } };
    return mockProject.info;
  },
  add_requested_layer: async (name: string, description: string): Promise<string> => {
    if (!mockProject.edl || !name.trim() || !description.trim()) throw new Error("Preencha o nome e a descrição.");
    const id = "trk_mock_" + crypto.randomUUID();
    const sample = mockProject.edl.tracks.find(track => track.segments.length > 0);
    if (!sample) throw new Error("O acervo de demonstração está vazio.");
    const track = { ...sample, id, name, role: "secondary_texture" as const,
      segments: sample.segments.map((seg, index) => ({ ...seg, segment_id: id + index })) };
    mockProject = { ...mockProject, edl_version: mockProject.edl_version + 1,
      edl: { ...mockProject.edl, tracks: [...mockProject.edl.tracks, track] } };
    return id;
  },
  set_headphone_mode: async (enabled: boolean): Promise<void> => {
    if (mockProject.edl) mockProject.edl = { ...mockProject.edl, headphone_binaural: enabled ? true : null };
  },
  open_path: async (): Promise<void> => {},
  import_ambient_wav_to_layer: async (args: {
    wavBase64: string;
    layerName: string;
    durationSec?: number | null;
    rainProjectDir?: string | null;
  }): Promise<ImportAmbientWavResult> => {
    const cleanName = (args.layerName || "Ambient Town").trim() || "Ambient Town";
    const slug = cleanName
      .toLowerCase()
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_|_$/g, "") || "ambient_town";
    const stamp = Date.now();
    const filename = `${slug}_${stamp}.wav`;
    const duration = Math.max(1, Number(args.durationSec) || 60);

    if (args.rainProjectDir) {
      const base = args.rainProjectDir.replace(/[\\/]+$/, "");
      return {
        ok: true,
        savedPath: `${base}\\ambient-imports\\${filename}`,
        layerName: cleanName,
        attachedMode: "rain",
        trackIndex: 0,
        message: `Camada "${cleanName}" importada para o projeto de chuva.`,
      };
    }

    if (mockProject.edl) {
      const clipId = `clip_ambient_${stamp}`;
      const trackId = `trk_ambient_${stamp}`;
      const trackIndex = mockProject.edl.tracks.length;
      const totalDuration = mockProject.edl.total_duration_sec || duration;
      const newTrack = {
        id: trackId,
        name: cleanName,
        role: "secondary_texture" as const,
        color_token: "nature_sage" as const,
        gain_db: -4.0,
        pan: 0,
        mute: false,
        solo: false,
        dsp_chain: {
          bypass_all: false,
          eq_enabled: false,
          reverb_enabled: false,
          occlusion_enabled: false,
          stereo_enabled: false,
        },
        segments: [
          {
            segment_id: `seg_ambient_${stamp}`,
            source_clip_id: clipId,
            source_start_sec: 0,
            source_end_sec: duration,
            timeline_start_sec: 0,
            timeline_end_sec: totalDuration,
            remix_mode: "SourceLoop" as const,
            crossfade_ms: 1500,
            transition_in_crossfade_ms: 1200,
            crossfade_curve: "equal_power" as const,
          },
        ],
      };
      mockProject = {
        ...mockProject,
        edl_version: mockProject.edl_version + 1,
        edl: {
          ...mockProject.edl,
          tracks: [...mockProject.edl.tracks, newTrack],
        },
        clips: {
          ...mockProject.clips,
          [clipId]: {
            clip_id: clipId,
            filename,
            category: "ambient-town",
            duration_sec: duration,
            sample_rate: 48000,
            channels: 2,
            peaks: makeMockPeaks("wind"),
          },
        },
      };
      return {
        ok: true,
        savedPath: `${mockProject.info.bundle_path}\\imports\\${filename}`,
        layerName: cleanName,
        attachedMode: "edl",
        trackIndex,
        message: `Camada "${cleanName}" adicionada à Timeline Bruma (faixa ${String(trackIndex + 1).padStart(2, "0")}).`,
      };
    }

    return {
      ok: true,
      savedPath: `${mockSettings.data_dir}\\AmbientTown\\${filename}`,
      layerName: cleanName,
      attachedMode: "library",
      message: `WAV "${cleanName}" salvo na biblioteca AmbientTown.`,
    };
  },
  export_project_tracks_for_ambient: async (previewSec = 32): Promise<BrumaAmbientProjectPayload> => {
    const edl = mockProject.edl;
    if (!edl || edl.tracks.length === 0) {
      return {
        projectId: mockProject.info.project_id,
        projectName: mockProject.info.title,
        durationSec: 0,
        tracks: [],
      };
    }
    // Keep mock browser stems crisp & lightweight (8s @ 22050Hz stereo 16-bit PCM)
    const stemSec = Math.max(8, Math.min(16, Math.round(previewSec > 0 ? Math.min(previewSec, 8) : 8)));
    const sampleRate = 22050;
    const tracks = edl.tracks.map((track, index) => {
      const lower = track.name.toLowerCase();
      const kind: "rain" | "heavy" | "wind" | "thunder" =
        lower.includes("trov") || track.role === "event_drama"
          ? "thunder"
          : lower.includes("vent")
            ? "wind"
            : lower.includes("floresta") || lower.includes("forte")
              ? "heavy"
              : "rain";
      return {
        trackId: track.id,
        index,
        name: track.name,
        gainDb: track.gain_db,
        pan: track.pan,
        muted: Boolean(track.mute),
        solo: Boolean(track.solo),
        durationSec: stemSec,
        sampleRate,
        wavBase64: encodeMockWavBase64(kind, stemSec, sampleRate, 1001 + index * 37),
      };
    });
    return {
      projectId: mockProject.info.project_id,
      projectName: mockProject.info.title,
      durationSec: stemSec,
      tracks,
    };
  },
  mockExportDone: (): ExportDone => ({
    files: [],
    integrated_lufs: -18.5,
    true_peak_dbtp: -1.2,
    elapsed_sec: 1.0,
    chapters_txt_path: "C:\\Users\\MATHEUS\\Documents\\AudionStudio\\Exports\\chuva-na-janela_capitulos_youtube.txt",
    chapters_text: "00:00:00 Início\n03:59:52 4h Transição\n04:30:00 4h30 Ventania\n06:59:52 7h Parte Final\n09:59:35 Emenda Final",
  }),
};
