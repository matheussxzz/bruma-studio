import library from "../../../../config/partitura-acervo.v6.json";
import cabin from "../../../../config/partitura-cabana.v6.json";

export type XY = [number, number];
export type Tone = { mass: XY; strength: XY; presence: XY };
export type Key = {
  time_sec: number;
  rainfall: { density: number; intensity: number; wetness: number; distance: number };
  spectral: Tone;
  environment: { blend: number; drops: number };
};
export type Position = { width: number; pan: number };
export type Slot = "close" | "space" | "distant" | "thunder" | "ir";
export type Assets = {
  close_surface?: { file: string; mode: "hybrid_ir_plus_granular"; granular_mix: number };
  space_acoustics?: { ir_file?: string; ambient_stem: string };
  distant_bed?: { spectral_dna_source: string };
  rare_events?: { file: string; window_seconds: XY; max_occurrences: number; lowpass_hz: number; gain_db: number }[];
};
export type Scene = {
  project_title: string;
  duration_seconds: number;
  target_lufs: number;
  smart_gain?: boolean;
  engine?: "hybrid" | "procedural";
  selected_assets?: Assets;
  hybrid?: {
    seed?: number;
    close?: Position;
    space?: Position;
    distant?: Position;
    distant_spectral?: Tone | null;
    master?: { high_pass_hz: number; low_pass_hz: number; volume_db: number; slope_db_oct: number };
    ir_changes?: { at_seconds: number; slot: "close" | "space"; file: string }[];
  };
  automation_keyframes: Key[];
};
/** Onde um som obrigatório entra: a IA decide, superfície principal, camada contínua ou evento. */
export type PinRole = "auto" | "base" | "cama" | "evento";
/** Prioridades opcionais de um projeto: sons obrigatórios, pastas preferidas e, em `only`, os áudios escolhidos: com algum ali, só eles tocam. */
export type Priorities = { folders: string[]; pinned: { file: string; role: PinRole }[]; only?: string[] };
export const noPriorities: Priorities = { folders: [], pinned: [] };
export type DesignerPlan = { scene: Scene; act_names: string[]; locked_paths: string[]; layer_map?: unknown; priorities?: Priorities };

export const neutralTone: Tone = { mass: [0.5, 18 / 26], strength: [0.5, 18 / 24], presence: [0.5, 20 / 26] };
export const defaultMaster = { high_pass_hz: 24, low_pass_hz: 18000, volume_db: 0, slope_db_oct: 12 };
export const defaultPosition: Position = { width: 1, pan: 0 };
export const libraryScene = library as unknown as Scene;
export const proceduralScene = cabin as unknown as Scene;
export const actNames = ["Chegada", "Acúmulo", "Núcleo", "Calmaria"];
export const bands = { mass: "Mass", strength: "Strength", presence: "Presence" } as const;
export const clamp = (value: number, lower = 0, upper = 1) => Math.min(upper, Math.max(lower, value));
export const clock = (seconds: number) =>
  [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, Math.floor(seconds) % 60]
    .map((part) => String(part).padStart(2, "0")).join(":");

const presets: [string, number, number, number, number, number][] = [
  ["Cena inicial", .24, .26, .26, .43, -.2],
  ["Telhado e floresta ao anoitecer", .30, .40, .32, .42, -.18],
  ["Zinco sob chuva pesada", .66, .72, .60, .19, .16],
  ["Goteira da varanda", .13, .27, .72, .19, .22],
  ["Temporal distante", .71, .66, .82, .79, -.67],
  ["Cabana para dormir", .27, .27, .46, .55, .13],
  ["Copa fechada", .39, .32, .71, .52, -.54],
  ["Mata de madrugada", .24, .34, .66, .68, -.65],
  ["Garoa na janela", .17, .19, .20, .48, .37],
  ["Vento entre pinheiros", .34, .31, .48, .66, .23],
  ["Chuva na estrada", .44, .39, .54, .47, -.25],
  ["Dilúvio na mata", .79, .81, .85, .42, -.52],
  ["Telha depois da tempestade", .23, .29, .91, .24, .17],
  ["Poeira e primeiras gotas", .12, .24, .12, .30, -.15],
  ["Poças à meia-noite", .28, .44, .90, .28, -.18],
  ["Chuva fina de outono", .20, .18, .38, .50, -.36],
  ["Escuta sob a marquise", .51, .56, .54, .20, .59],
  ["Chuva atrás do vidro", .31, .34, .45, .68, .55],
  ["Faixa constante para foco", .48, .41, .52, .58, -.36],
  ["Gotas no abrigo", .18, .36, .60, .15, .31],
  ["Frente fria na serra", .57, .62, .49, .73, -.51],
  ["Névoa sobre a mata", .21, .17, .62, .82, -.64],
  ["Amanhecer de verão", .33, .42, .59, .34, -.26],
  ["Noite de chuva tropical", .60, .65, .80, .42, -.20],
  ["O fim do aguaceiro", .34, .44, .96, .37, .02],
  ["Garoa na floresta úmida", .22, .21, .85, .58, -.46],
];
export const presetNames = presets.map(([name]) => name);

export function factory(index: number, duration: number, files: { file: string; category: string }[]): Scene {
  const [project_title, density, intensity, wetness, distance, blend] = presets[index];
  const scene = resizeScene(libraryScene, duration);
  let preset: Scene = {
    ...scene, project_title,
    selected_assets: {
      ...scene.selected_assets,
      rare_events: index === 4 || index === 11 || index === 23 ? scene.selected_assets?.rare_events : [],
    },
    automation_keyframes: [.82, 1.28, 1.04, .59].map((level, i) => ({
      time_sec: duration * [0, .16, .38, .83][i],
      rainfall: { density: clamp(density * level), intensity: clamp(intensity * level), wetness: clamp(wetness + i * .08), distance },
      spectral: { mass: [.62, .58 + intensity * .22], strength: [.48, .5 + density * .25], presence: [.35, .34 + intensity * .14] },
      environment: { blend, drops: .53 + intensity * .26 },
    })),
  };
  const close = [8, 17].includes(index) ? /^janela$/i : [10, 16, 19].includes(index) ? /telhado|barraca/i : /^telhado$/i;
  const distant = [13, 14, 20].includes(index) ? /^agua$|^mar$/i : /floresta|natureza/i;
  const space = [6, 7, 15, 21, 22, 25].includes(index) ? /natureza|floresta/i : /^vento$/i;
  for (const [slot, pattern] of [["close", close], ["distant", distant], ["space", space]] as const) {
    const matches = files.filter(item => pattern.test(item.category) && !item.file.includes("(USADO)"));
    const item = matches[index % matches.length];
    if (item) preset = setSlot(preset, slot, item.file);
  }
  return preset;
}

export function resizeScene(scene: Scene, duration: number): Scene {
  const ratio = duration / scene.duration_seconds;
  return {
    ...scene, duration_seconds: duration,
    automation_keyframes: scene.automation_keyframes.map((key) => ({ ...key, time_sec: key.time_sec * ratio })),
    selected_assets: {
      ...scene.selected_assets,
      rare_events: scene.selected_assets?.rare_events?.map((event) => ({
        ...event, window_seconds: event.window_seconds.map((t) => t * ratio) as XY,
      })),
    },
    hybrid: scene.hybrid && {
      ...scene.hybrid,
      ir_changes: scene.hybrid.ir_changes?.map((change) => ({ ...change, at_seconds: change.at_seconds * ratio })),
    },
  };
}

export function slotFile(scene: Scene, slot: Slot): string {
  const a = scene.selected_assets;
  switch (slot) {
    case "close": return a?.close_surface?.file ?? "";
    case "space": return a?.space_acoustics?.ambient_stem ?? "";
    case "distant": return a?.distant_bed?.spectral_dna_source ?? "";
    case "thunder": return a?.rare_events?.[0]?.file ?? "";
    case "ir": return a?.space_acoustics?.ir_file ?? "";
  }
}

export function setSlot(scene: Scene, slot: Slot, file: string): Scene {
  const a = { ...scene.selected_assets };
  switch (slot) {
    case "close":
      a.close_surface = file ? { ...a.close_surface, file, mode: "hybrid_ir_plus_granular", granular_mix: a.close_surface?.granular_mix ?? .27 } : undefined;
      break;
    case "space":
      a.space_acoustics = file ? { ...a.space_acoustics, ambient_stem: file } : undefined;
      break;
    case "distant":
      a.distant_bed = file ? { spectral_dna_source: file } : undefined;
      break;
    case "ir":
      if (a.space_acoustics) a.space_acoustics = { ...a.space_acoustics, ir_file: file || undefined };
      break;
    case "thunder":
      a.rare_events = file ? [
        { window_seconds: [scene.duration_seconds * .09, scene.duration_seconds * .45], max_occurrences: 3, lowpass_hz: 440, gain_db: -15, ...a.rare_events?.[0], file },
        ...(a.rare_events?.slice(1) ?? []),
      ] : [];
      break;
  }
  return { ...scene, engine: "hybrid", selected_assets: a };
}
