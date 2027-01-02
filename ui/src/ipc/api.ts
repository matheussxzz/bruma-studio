import { convertFileSrc } from "@tauri-apps/api/core";
import { invoke } from "./invoke";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { mockApi } from "./mock";
import type {
  LibraryDone,
  LibraryProgress,
  LibraryStatus,
  AiModels,
  ScenePreview,
  SurfaceRecording,
  ClipDiagnosis,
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
  ExportProgress,
  IntensityLevel,
  NativePlaybackState,
  PreviewResult,
  OriginalityReport,
  ProjectInfo,
  ProjectState,
  Provider,
  ScanProgress,
  ScanSummary,
  ScenePlan,
  SensationId,
  Settings,
  TrackOverview } from "./types";

/** Fora do app só existe a demonstração do `npm run dev`: a versão final não leva os dados dela. */
const native = !import.meta.env.DEV || "__TAURI_INTERNALS__" in window;
export const isTauri = (): boolean => native;

export function toAssetSrc(localPath: string | null | undefined): string | null {
  if (!localPath) return null;
  if (!native) return localPath;
  return convertFileSrc(localPath);
}

/** Converte base64 padrão (ou data URL base64) -> ArrayBuffer limpo para transferência postMessage. */
export function base64ToArrayBuffer(b64: string): ArrayBuffer {
  const comma = b64.indexOf(",");
  const clean = (comma >= 0 ? b64.slice(comma + 1) : b64).replace(/\s+/g, "");
  const binary = atob(clean);
  const len = binary.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes.buffer;
}

/** A pessoa pediu para esperar a IA da direção do som antes de montar. */
const waitAi = () => localStorage.getItem("bruma.waitAi") === "true";

export const api = {
  getSettings: (): Promise<Settings> =>
    native ? invoke("get_settings") : mockApi.get_settings(),

  updateSettings: (args: {
    exportsDir?: string | null;
    cacheMaxMb?: number | null;
    audioOutputDevice?: string | null; exclusivePreview?:boolean;
  }): Promise<Settings> =>
    native
      ? invoke("update_settings", {
          exportsDir: args.exportsDir ?? null,
          cacheMaxMb: args.cacheMaxMb ?? null,
          audioOutputDevice: args.audioOutputDevice ?? null, exclusivePreview:args.exclusivePreview??null,
        })
      : mockApi.update_settings(args),

  setVaultRoots: (roots: string[]): Promise<Settings> =>
    native ? invoke("set_vault_roots", { roots }) : mockApi.set_vault_roots(roots),

  setProvider: (provider: Provider): Promise<Settings> =>
    native ? invoke("set_provider", { provider }) : mockApi.set_provider(provider),

  listAudioDevices: (): Promise<AudioDeviceInfo[]> =>
    native ? invoke("list_audio_devices") : mockApi.list_audio_devices(),

  /** Espaços do reverb: `[id, nome]`. */
  listIrs: (): Promise<[string, string][]> => native ? invoke("list_irs") : Promise.resolve([]),

  getCacheStats: (): Promise<CacheStats> =>
    native ? invoke("get_cache_stats") : mockApi.get_cache_stats(),

  clearCache: (): Promise<CacheStats> =>
    native ? invoke("clear_cache") : mockApi.clear_cache(),

  scanVault: (): Promise<ScanSummary> =>
    native ? invoke("scan_vault") : mockApi.scan_vault(),

  getCategories: (): Promise<CategoryStat[]> =>
    native ? invoke("get_categories") : mockApi.get_categories(),

  createProject: (args: {
    directorSession?: boolean;
    title: string;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
    imagePath: string | null;
    durationSec: number;
    stylePreset?: string | null;
    loopTailSeconds?: number | null;
    designerPlan?: import("../components/intake/rainScoreModel").DesignerPlan;
    /** Pasta escolhida no pop-up; vazio = Dados-v1. */
    location?: string | null;
    /** Onde ficam o áudio exportado e as gravações usadas; vazio = pasta dos Ajustes. */
    exportDir?: string | null;
  }): Promise<ProjectInfo> =>
    native
      ? invoke("create_project", {
          directorSession: args.directorSession ?? false,
          title: args.title,
          description: args.description ?? null,
          sensation: args.sensation ?? null,
          intensity: args.intensity ?? null,
          imagePath: args.imagePath,
          durationSec: args.durationSec,
          stylePreset: args.stylePreset ?? args.sensation ?? null,
          loopTailSeconds: args.loopTailSeconds ?? null,
          location: args.location ?? null,
          exportDir: args.exportDir ?? null,
          designerPlan: args.designerPlan ?? null,
        })
      : mockApi.create_project(args),

  listProjects: (): Promise<ProjectInfo[]> =>
    native ? invoke("list_projects") : mockApi.list_projects(),

  openProject: (slug: string): Promise<ProjectState> =>
    native ? invoke("open_project", { slug }) : mockApi.open_project(slug),

  getProjectState: (): Promise<ProjectState | null> =>
    native ? invoke("get_project_state") : mockApi.get_project_state(),

  extendLayer: (edl: Edl, trackId: string, target: number): Promise<Edl> =>
    invoke("extend_layer", { edl, trackId, target }),

  saveEdl: (edl: Edl): Promise<ProjectState> =>
    native ? invoke("save_edl", { edl }) : mockApi.save_edl(edl),

  nativeUpdateEdl: (edl: Edl): Promise<void> =>
    native ? invoke("native_update_edl", { edl }) : mockApi.native_update_edl(edl),

  mergeTrackClips: (trackId: string, segmentIds: string[], expectedVersion: number): Promise<[ProjectState, string]> =>
    native ? invoke("merge_track_clips", { trackId, segmentIds, expectedVersion })
      : Promise.reject("A mesclagem de áudio está disponível no aplicativo para Windows."),

  redoEdl: (): Promise<ProjectState> =>
    native ? invoke("redo_edl") : mockApi.undo_edl(),
  undoEdl: (): Promise<ProjectState> =>
    native ? invoke("undo_edl") : mockApi.undo_edl(),

  getTrackOverviews: (points: number): Promise<TrackOverview[]> =>
    native ? invoke("get_track_overviews", { points }) : mockApi.get_track_overviews(points),

  translateClipNames: (filenames: string[]): Promise<Record<string, string>> =>
    native ? invoke("translate_clip_names", { filenames }) : Promise.resolve({}),

  previewRender: (startSec: number, durationSec: number): Promise<PreviewResult> =>
    native
      ? invoke("preview_render", { startSec, durationSec })
      : mockApi.preview_render(startSec, durationSec),

  nativePlay: (startSec: number, miniOutput?: string | null): Promise<PreviewResult> =>
    native ? invoke("native_play", { startSec, miniOutput:miniOutput ?? null }) : mockApi.native_play(startSec),

  nativeStop: (): Promise<void> =>
    native ? invoke("native_stop") : mockApi.native_stop(),

  nativeSeek: (positionSec: number): Promise<boolean> =>
    native ? invoke("native_seek", { positionSec }) : Promise.resolve(false),

  nativeSpan: (span: { start: number; end: number; repeat: boolean } | null): Promise<void> =>
    native ? invoke("native_span", { startSec: span?.start ?? null, endSec: span?.end ?? null, repeat: !!span?.repeat }) : Promise.resolve(),

  nativeVolume: (volume: number): Promise<void> =>
    native ? invoke("native_volume", { volume }) : Promise.resolve(),

  nativePrepare: (startSec: number): Promise<void> =>
    native ? invoke("native_prepare", { startSec }) : Promise.resolve(),

  nativePosition: (): Promise<NativePlaybackState> =>
    native ? invoke("native_position") : mockApi.native_position(),

  analyzeSceneBrief: (args: {
    imagePath?: string | null;
    title?: string | null;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
  }): Promise<ScenePlan> =>
    native
      ? invoke("analyze_scene_brief", {
          imagePath: args.imagePath ?? null,
          title: args.title ?? null,
          description: args.description ?? null,
          sensation: args.sensation ?? null,
          intensity: args.intensity ?? null,
        })
      : mockApi.analyze_scene_brief(args),

  estimateExport: (opts: ExportOptions): Promise<ExportEstimate> =>
    native ? invoke("estimate_export", { opts }) : mockApi.estimate_export(opts),

  checkExportOriginality: (): Promise<OriginalityReport> =>
    native ? invoke("check_export_originality") : mockApi.check_export_originality(),

  startExport: (opts: ExportOptions, confirmRepeats: boolean): Promise<void> =>
    native ? invoke("start_export", { opts, confirmRepeats }) : mockApi.start_export(),

  getAiStatus: (): Promise<AiStatus> =>
    native ? invoke("get_ai_status") : mockApi.get_ai_status(),

  registerAntigravityMcp: (): Promise<AiStatus> =>
    native ? invoke("register_antigravity_mcp") : mockApi.register_antigravity_mcp(),

  cancelComposition: (projectId:string):Promise<string|null> => invoke("cancel_composition",{projectId}),
  startAiSession: (): Promise<AiSessionStart> =>
    native ? invoke("start_ai_session", { waitAi: waitAi() }) : mockApi.start_ai_session(),

  /** v5: compõe já com o motor interno (quando o cérebro escolhido é um host MCP). */
  composeInternal: (): Promise<void> =>
    native ? invoke("compose_internal") : Promise.resolve(),

  sendChatMessage: (text: string): Promise<void> =>
    native ? invoke("send_chat_message", { text }) : mockApi.send_chat_message(text),

  // ---------- v4 ----------
  listAiModels: (): Promise<AiModels> =>
    native ? invoke("list_ai_models") : mockApi.list_ai_models(),

  setAgentModel: (role: string, model: string): Promise<AiModels> =>
    native ? invoke("set_agent_model", { role, model }) : mockApi.set_agent_model(role, model),

  /** Prévia em segundos: título e narrativa só a partir da imagem (o mapa vem depois). */
  previewLayers: (args: { title: string; description: string; durationSec: number }): Promise<ScenePreview> =>
    native ? invoke("designer_preview_layers", args) : mockApi.preview_layers(args),

  describeImageSound: (args: { planner?:string; imagePath: string; title?: string; notes?: string; visual?: { durationSec: number; previousTitle: string; recordings: string[]; priorities?: import("../components/intake/rainScoreModel").Priorities } }): Promise<SoundDescription> =>
    native
      ? invoke("describe_image_sound", {
          imagePath: args.imagePath,
          title: args.title ?? null,
          notes: args.notes ?? null,
          visual: args.visual ?? null,
          planner: args.planner ?? null,
        })
      : mockApi.describe_image_sound(args),

  runStudioAgent: (role: string): Promise<string> =>
    native ? invoke("run_studio_agent", { role }) : mockApi.run_studio_agent(role),

  newVariation: (avoidRepeats: boolean, keepManual: boolean): Promise<ProjectInfo> =>
    native ? invoke("new_variation", { avoidRepeats, keepManual, waitAi: waitAi() }) : mockApi.new_variation(),

  setProjectLoop: (seconds: number | null): Promise<ProjectInfo> =>
    native ? invoke("set_project_loop", { seconds }) : mockApi.set_project_loop(seconds),

  addRequestedLayer: (name: string, description: string): Promise<string> =>
    native ? invoke("add_requested_layer", { name, description }) : mockApi.add_requested_layer(name, description),

  /** Gravações do acervo que servem de base para a superfície escolhida. */
  /** `library`: fora de um projeto, a contagem vale para o canal escolhido. */
  diagnoseClip: (clipId: string, library: boolean): Promise<ClipDiagnosis> =>
    native ? invoke("diagnose_clip", { clipId, library }) : mockApi.diagnose_clip(clipId),
  surfaceRecordings: (surface: string): Promise<SurfaceRecording[]> =>
    native ? invoke("surface_recordings", { surface }) : mockApi.surface_recordings(surface),
  /** Ideias de camadas novas para o projeto aberto, fora as já vistas. */
  suggestLayers: (seen: string[], useAi: boolean): Promise<{ source: string; items: LayerSuggestion[] }> =>
    native ? invoke("suggest_layers", { seen, useAi }) : mockApi.suggest_layers(seen, useAi),
  addSuggestedLayer: (suggestion: LayerSuggestion): Promise<string> =>
    native ? invoke("add_suggested_layer", { suggestion }) : mockApi.add_requested_layer(suggestion.name, suggestion.why),

  /** v5: prévia da imagem como data URL (funciona com imagens de qualquer pasta). */
  /** Vídeo de até 15 s: um quadro para a capa e a grade de quadros que a IA lê. */
  prepareVideo: (path: string): Promise<{ cover: string; sheet: string; seconds: number; note: string }> =>
    native ? invoke("prepare_video", { path }) : Promise.reject(new Error("A análise de vídeo só funciona no app.")),
  projectCover: (path: string): Promise<string> =>
    native ? invoke<string>("project_cover", { path }).catch(() => api.loadImagePreview(path)) : Promise.resolve(path),

  loadImagePreview: (path: string): Promise<string> =>
    native ? invoke("load_image_preview", { path }) : Promise.resolve(path),

  setHeadphoneMode: (enabled: boolean): Promise<void> =>
    native ? invoke("set_headphone_mode", { enabled }) : mockApi.set_headphone_mode(enabled),

  openPath: (path: string): Promise<void> =>
    native ? invoke("open_path", { path }) : mockApi.open_path(),

  // ---------- v5.1: acervo local e pacotes ----------
  libraryStatus: (): Promise<LibraryStatus> =>
    native
      ? invoke("library_status")
      : Promise.resolve({
          roots: ["D:\\Acervo"],
          cloud_roots: ["D:\\Acervo"],
          local_default: "C:\\…\\audion-studio-ai-v5\\acervo",
          local_exists: false,
          busy: false,
        }),
  copyLibraryToLocal: (dest: string | null): Promise<void> =>
    native ? invoke("copy_library_to_local", { dest }) : Promise.resolve(),
  cancelLibraryJob: (): Promise<void> => (native ? invoke("cancel_library_job") : Promise.resolve()),
  exportLibraryPack: (since: string | null, outFile: string): Promise<void> =>
    native ? invoke("export_library_pack", { since, outFile }) : Promise.resolve(),
  importLibraryPack: (pack: string): Promise<void> =>
    native ? invoke("import_library_pack", { pack }) : Promise.resolve(),
  onLibraryProgress: (cb: (p: LibraryProgress) => void): Promise<UnlistenFn> =>
    native ? listen<LibraryProgress>("library-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),
  onLibraryDone: (cb: (d: LibraryDone) => void): Promise<UnlistenFn> =>
    native ? listen<LibraryDone>("library-done", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onScanProgress: (cb: (p: ScanProgress) => void): Promise<UnlistenFn> =>
    native ? listen<ScanProgress>("scan-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onProjectUpdated: (cb: () => void): Promise<UnlistenFn> =>
    native ? listen("project-updated", () => cb()) : Promise.resolve(() => {}),

  onOpenRequest: (cb: () => void): Promise<UnlistenFn> =>
    native ? listen("abrir-projeto", () => cb()) : Promise.resolve(() => {}),
  takeOpenRequest: (): Promise<string | null> =>
    native ? invoke("take_open_request") : Promise.resolve(null),

  onExportProgress: (cb: (p: ExportProgress) => void): Promise<UnlistenFn> =>
    native ? listen<ExportProgress>("export-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onExportDone: (cb: (d: ExportDone) => void): Promise<UnlistenFn> =>
    native ? listen<ExportDone>("export-done", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  listLibrary: (): Promise<{ clip_id: string; /** Caminho dentro do acervo, com barras normais. */ file: string; filename: string; category: string; duration_sec: number }[]> =>
    native ? invoke("list_library") : Promise.resolve([]),
  /** Até 30 s da gravação a partir de `startSec`, como WAV em base64. */
  libraryPreview: (clipId: string, startSec = 0): Promise<string> => invoke("library_preview", { clipId, startSec }),
};
