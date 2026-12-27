import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { mockApi } from "./mock";
import type {
  LibraryDone,
  LibraryProgress,
  LibraryStatus,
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
  ExportProgress,
  ImageAnalysis,
  ImportAmbientWavResult,
  IntensityLevel,
  NativePlaybackState,
  BrumaAmbientProjectPayload,
  PreviewResult,
  ProjectInfo,
  ProjectState,
  Provider,
  ScanProgress,
  ScanSummary,
  ScenePlan,
  SensationId,
  Settings,
  TrackOverview, AmbientArrangementPayload } from "./types";

export const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function toAssetSrc(localPath: string | null | undefined): string | null {
  if (!localPath) return null;
  if (!isTauri()) return localPath;
  return convertFileSrc(localPath);
}

/** Converte ArrayBuffer -> base64 em blocos seguros (sem estouro de pilha para WAVs grandes). */
export function arrayBufferToBase64(buffer: ArrayBuffer): string {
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

export const api = {
  getSettings: (): Promise<Settings> =>
    isTauri() ? invoke("get_settings") : mockApi.get_settings(),

  updateSettings: (args: {
    exportsDir?: string | null;
    cacheMaxMb?: number | null;
    audioOutputDevice?: string | null; exclusivePreview?:boolean;
  }): Promise<Settings> =>
    isTauri()
      ? invoke("update_settings", {
          exportsDir: args.exportsDir ?? null,
          cacheMaxMb: args.cacheMaxMb ?? null,
          audioOutputDevice: args.audioOutputDevice ?? null, exclusivePreview:args.exclusivePreview??null,
        })
      : mockApi.update_settings(args),

  setVaultRoots: (roots: string[]): Promise<Settings> =>
    isTauri() ? invoke("set_vault_roots", { roots }) : mockApi.set_vault_roots(roots),

  setProvider: (provider: Provider): Promise<Settings> =>
    isTauri() ? invoke("set_provider", { provider }) : mockApi.set_provider(provider),

  listAudioDevices: (): Promise<AudioDeviceInfo[]> =>
    isTauri() ? invoke("list_audio_devices") : mockApi.list_audio_devices(),

  getCacheStats: (): Promise<CacheStats> =>
    isTauri() ? invoke("get_cache_stats") : mockApi.get_cache_stats(),

  clearCache: (): Promise<CacheStats> =>
    isTauri() ? invoke("clear_cache") : mockApi.clear_cache(),

  scanVault: (): Promise<ScanSummary> =>
    isTauri() ? invoke("scan_vault") : mockApi.scan_vault(),

  getCategories: (): Promise<CategoryStat[]> =>
    isTauri() ? invoke("get_categories") : mockApi.get_categories(),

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
  }): Promise<ProjectInfo> =>
    isTauri()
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
          designerPlan: args.designerPlan ?? null,
        })
      : mockApi.create_project(args),

  listProjects: (): Promise<ProjectInfo[]> =>
    isTauri() ? invoke("list_projects") : mockApi.list_projects(),

  openProject: (slug: string): Promise<ProjectState> =>
    isTauri() ? invoke("open_project", { slug }) : mockApi.open_project(slug),

  getProjectState: (): Promise<ProjectState | null> =>
    isTauri() ? invoke("get_project_state") : mockApi.get_project_state(),

  extendLayer: (edl: Edl, trackId: string, target: number): Promise<Edl> =>
    invoke("extend_layer", { edl, trackId, target }),

  saveEdl: (edl: Edl): Promise<ProjectState> =>
    isTauri() ? invoke("save_edl", { edl }) : mockApi.save_edl(edl),

  nativeUpdateEdl: (edl: Edl): Promise<void> =>
    isTauri() ? invoke("native_update_edl", { edl }) : mockApi.native_update_edl(edl),

  mergeTrackClips: (trackId: string, segmentIds: string[], expectedVersion: number): Promise<[ProjectState, string]> =>
    isTauri() ? invoke("merge_track_clips", { trackId, segmentIds, expectedVersion })
      : Promise.reject("A mesclagem de áudio está disponível no aplicativo para Windows."),

  redoEdl: (): Promise<ProjectState> =>
    isTauri() ? invoke("redo_edl") : mockApi.undo_edl(),
  undoEdl: (): Promise<ProjectState> =>
    isTauri() ? invoke("undo_edl") : mockApi.undo_edl(),

  getTrackOverviews: (points: number): Promise<TrackOverview[]> =>
    isTauri() ? invoke("get_track_overviews", { points }) : mockApi.get_track_overviews(points),

  getClipPeaks: (args: {
    clipId: string;
    startSec: number;
    endSec: number;
    buckets: number;
  }): Promise<number[]> =>
    isTauri() ? invoke("get_clip_peaks", args) : mockApi.get_clip_peaks(args),

  translateClipNames: (filenames: string[]): Promise<Record<string, string>> =>
    isTauri() ? invoke("translate_clip_names", { filenames }) : Promise.resolve({}),

  previewRender: (startSec: number, durationSec: number): Promise<PreviewResult> =>
    isTauri()
      ? invoke("preview_render", { startSec, durationSec })
      : mockApi.preview_render(startSec, durationSec),

  nativePlay: (startSec: number, miniOutput?: string | null): Promise<PreviewResult> =>
    isTauri() ? invoke("native_play", { startSec, miniOutput:miniOutput ?? null }) : mockApi.native_play(startSec),

  nativeStop: (): Promise<void> =>
    isTauri() ? invoke("native_stop") : mockApi.native_stop(),

  nativeSeek: (positionSec: number): Promise<boolean> =>
    isTauri() ? invoke("native_seek", { positionSec }) : Promise.resolve(false),

  nativeVolume: (volume: number): Promise<void> =>
    isTauri() ? invoke("native_volume", { volume }) : Promise.resolve(),

  nativePrepare: (startSec: number): Promise<void> =>
    isTauri() ? invoke("native_prepare", { startSec }) : Promise.resolve(),

  nativePosition: (): Promise<NativePlaybackState> =>
    isTauri() ? invoke("native_position") : mockApi.native_position(),

  analyzeImage: (args: { imagePath: string | null; title: string }): Promise<ImageAnalysis> =>
    isTauri() ? invoke("analyze_image", args) : mockApi.analyze_image(args),

  analyzeSceneBrief: (args: {
    imagePath?: string | null;
    title?: string | null;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
  }): Promise<ScenePlan> =>
    isTauri()
      ? invoke("analyze_scene_brief", {
          imagePath: args.imagePath ?? null,
          title: args.title ?? null,
          description: args.description ?? null,
          sensation: args.sensation ?? null,
          intensity: args.intensity ?? null,
        })
      : mockApi.analyze_scene_brief(args),

  estimateExport: (opts: ExportOptions): Promise<ExportEstimate> =>
    isTauri() ? invoke("estimate_export", { opts }) : mockApi.estimate_export(opts),

  startExport: (opts: ExportOptions): Promise<void> =>
    isTauri() ? invoke("start_export", { opts }) : mockApi.start_export(),

  cancelExport: (): Promise<void> =>
    isTauri() ? invoke("cancel_export") : mockApi.cancel_export(),

  getAiStatus: (): Promise<AiStatus> =>
    isTauri() ? invoke("get_ai_status") : mockApi.get_ai_status(),

  registerAntigravityMcp: (): Promise<AiStatus> =>
    isTauri() ? invoke("register_antigravity_mcp") : mockApi.register_antigravity_mcp(),

  cancelComposition: (projectId:string):Promise<string|null> => invoke("cancel_composition",{projectId}),
  startAiSession: (): Promise<AiSessionStart> =>
    isTauri() ? invoke("start_ai_session") : mockApi.start_ai_session(),

  /** v5: compõe já com o motor interno (quando o cérebro escolhido é um host MCP). */
  composeInternal: (): Promise<void> =>
    isTauri() ? invoke("compose_internal") : Promise.resolve(),

  sendChatMessage: (text: string): Promise<void> =>
    isTauri() ? invoke("send_chat_message", { text }) : mockApi.send_chat_message(text),

  stopAiSession: (): Promise<void> =>
    isTauri() ? invoke("stop_ai_session") : mockApi.stop_ai_session(),

  // ---------- v4 ----------
  listAiModels: (): Promise<AiModels> =>
    isTauri() ? invoke("list_ai_models") : mockApi.list_ai_models(),

  setAgentModel: (role: string, model: string): Promise<AiModels> =>
    isTauri() ? invoke("set_agent_model", { role, model }) : mockApi.set_agent_model(role, model),

  /** Prévia em segundos: título e narrativa só a partir da imagem (o mapa vem depois). */
  previewLayers: (args: { title: string; description: string; durationSec: number }): Promise<ScenePreview> =>
    isTauri() ? invoke("designer_preview_layers", args) : mockApi.preview_layers(args),

  describeImageQuick: (args: { imagePath: string; notes?: string; previousTitle?: string }): Promise<{ title: string; text: string }> =>
    isTauri() ? invoke("describe_image_quick", args) : Promise.reject(new Error("Prévia só no app.")),

  describeImageSound: (args: { planner?:string; imagePath: string; title?: string; notes?: string; visual?: { durationSec: number; previousTitle: string; recordings: string[]; priorities?: import("../components/intake/rainScoreModel").Priorities } }): Promise<SoundDescription> =>
    isTauri()
      ? invoke("describe_image_sound", {
          imagePath: args.imagePath,
          title: args.title ?? null,
          notes: args.notes ?? null,
          visual: args.visual ?? null,
          planner: args.planner ?? null,
        })
      : mockApi.describe_image_sound(args),

  listStudioAgents: (): Promise<[string, string][]> =>
    isTauri() ? invoke("list_studio_agents") : mockApi.list_studio_agents(),

  runStudioAgent: (role: string): Promise<string> =>
    isTauri() ? invoke("run_studio_agent", { role }) : mockApi.run_studio_agent(role),

  newVariation: (): Promise<ProjectInfo> =>
    isTauri() ? invoke("new_variation") : mockApi.new_variation(),

  setProjectLoop: (seconds: number | null): Promise<ProjectInfo> =>
    isTauri() ? invoke("set_project_loop", { seconds }) : mockApi.set_project_loop(seconds),

  addRequestedLayer: (name: string, description: string): Promise<string> =>
    isTauri() ? invoke("add_requested_layer", { name, description }) : mockApi.add_requested_layer(name, description),

  /** Gravações do acervo que servem de base para a superfície escolhida. */
  surfaceRecordings: (surface: string): Promise<SurfaceRecording[]> =>
    isTauri() ? invoke("surface_recordings", { surface }) : mockApi.surface_recordings(surface),
  /** Ideias de camadas novas para o projeto aberto, fora as já vistas. */
  suggestLayers: (seen: string[], useAi: boolean): Promise<{ source: string; items: LayerSuggestion[] }> =>
    isTauri() ? invoke("suggest_layers", { seen, useAi }) : mockApi.suggest_layers(seen, useAi),
  addSuggestedLayer: (suggestion: LayerSuggestion): Promise<string> =>
    isTauri() ? invoke("add_suggested_layer", { suggestion }) : mockApi.add_requested_layer(suggestion.name, suggestion.why),

  /** v5: prévia da imagem como data URL (funciona com imagens de qualquer pasta). */
  /** Vídeo de até 15 s: um quadro para a capa e a grade de quadros que a IA lê. */
  prepareVideo: (path: string): Promise<{ cover: string; sheet: string; seconds: number; note: string }> =>
    isTauri() ? invoke("prepare_video", { path }) : Promise.reject(new Error("A análise de vídeo só funciona no app.")),
  loadImagePreview: (path: string): Promise<string> =>
    isTauri() ? invoke("load_image_preview", { path }) : Promise.resolve(path),

  setHeadphoneMode: (enabled: boolean): Promise<void> =>
    isTauri() ? invoke("set_headphone_mode", { enabled }) : mockApi.set_headphone_mode(enabled),

  openPath: (path: string): Promise<void> =>
    isTauri() ? invoke("open_path", { path }) : mockApi.open_path(),

  // ---------- v5.1: acervo local e pacotes ----------
  libraryStatus: (): Promise<LibraryStatus> =>
    isTauri()
      ? invoke("library_status")
      : Promise.resolve({
          roots: ["D:\\Meu Drive\\MEU NEGÓCIO\\CANAIS\\EDIÇÃO\\SFX\\pond5"],
          cloud_roots: ["D:\\Meu Drive\\MEU NEGÓCIO\\CANAIS\\EDIÇÃO\\SFX\\pond5"],
          local_default: "C:\\…\\audion-studio-ai-v5\\acervo",
          local_exists: false,
          busy: false,
        }),
  copyLibraryToLocal: (dest: string | null): Promise<void> =>
    isTauri() ? invoke("copy_library_to_local", { dest }) : Promise.resolve(),
  cancelLibraryJob: (): Promise<void> => (isTauri() ? invoke("cancel_library_job") : Promise.resolve()),
  exportLibraryPack: (since: string | null, outFile: string): Promise<void> =>
    isTauri() ? invoke("export_library_pack", { since, outFile }) : Promise.resolve(),
  importLibraryPack: (pack: string): Promise<void> =>
    isTauri() ? invoke("import_library_pack", { pack }) : Promise.resolve(),
  onLibraryProgress: (cb: (p: LibraryProgress) => void): Promise<UnlistenFn> =>
    isTauri() ? listen<LibraryProgress>("library-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),
  onLibraryDone: (cb: (d: LibraryDone) => void): Promise<UnlistenFn> =>
    isTauri() ? listen<LibraryDone>("library-done", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onScanProgress: (cb: (p: ScanProgress) => void): Promise<UnlistenFn> =>
    isTauri() ? listen<ScanProgress>("scan-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onProjectUpdated: (cb: () => void): Promise<UnlistenFn> =>
    isTauri() ? listen("project-updated", () => cb()) : Promise.resolve(() => {}),

  onOpenRequest: (cb: () => void): Promise<UnlistenFn> =>
    isTauri() ? listen("abrir-projeto", () => cb()) : Promise.resolve(() => {}),
  takeOpenRequest: (): Promise<string | null> =>
    isTauri() ? invoke("take_open_request") : Promise.resolve(null),

  onExportProgress: (cb: (p: ExportProgress) => void): Promise<UnlistenFn> =>
    isTauri() ? listen<ExportProgress>("export-progress", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  onExportDone: (cb: (d: ExportDone) => void): Promise<UnlistenFn> =>
    isTauri() ? listen<ExportDone>("export-done", (e) => cb(e.payload)) : Promise.resolve(() => {}),

  importAmbientWavToLayer: (args: {
    wavBuffer?: ArrayBuffer;
    wavBase64?: string;
    layerName: string;
    durationSec?: number | null;
    rainProjectDir?: string | null;
  }): Promise<ImportAmbientWavResult> => {
    const wavBase64 = args.wavBase64 ?? (args.wavBuffer ? arrayBufferToBase64(args.wavBuffer) : "");
    const payload = {
      wavBase64,
      layerName: args.layerName,
      durationSec: args.durationSec ?? null,
      rainProjectDir: args.rainProjectDir ?? null,
    };
    return isTauri()
      ? invoke<ImportAmbientWavResult>("import_ambient_wav_to_layer", payload)
      : mockApi.import_ambient_wav_to_layer(payload);
  },

  listLibrary: (): Promise<{ clip_id: string; filename: string; category: string; duration_sec: number }[]> =>
    isTauri() ? invoke("list_library") : Promise.resolve([]),
  /** Põe a gravação numa camada (ou numa nova, com `trackId` nulo). Devolve [projeto, camada, clipe]. */
  placeLibraryClip: (clipId: string, trackId: string | null, startSec: number): Promise<[unknown, string, string]> =>
    invoke("place_library_clip", { clipId, trackId, startSec }),
  /** Até 30 s da gravação a partir de `startSec`, como WAV em base64. */
  libraryPreview: (clipId: string, startSec = 0): Promise<string> => invoke("library_preview", { clipId, startSec }),
  exportProjectArrangementForAmbient: (): Promise<AmbientArrangementPayload | null> =>
    isTauri() ? invoke<AmbientArrangementPayload | null>("export_project_arrangement_for_ambient") : Promise.resolve(null),
  exportProjectTracksForAmbient: (previewSec = 32): Promise<BrumaAmbientProjectPayload> =>
    isTauri()
      ? invoke<BrumaAmbientProjectPayload>("export_project_tracks_for_ambient", { previewSec })
      : mockApi.export_project_tracks_for_ambient(previewSec),
};
