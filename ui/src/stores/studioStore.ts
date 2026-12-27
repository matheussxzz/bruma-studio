import { listen } from "@tauri-apps/api/event"
import type { ChatMsg } from "../ipc/types"
import { create } from "zustand";
import { api, isTauri } from "../ipc/api";
import type {
  AiModels,
  AiStatus,
  AudioDeviceInfo,
  CacheStats,
  CategoryStat,
  Edl,
  ExportDone,
  ExportProgress,
  ImageAnalysis,
  IntensityLevel,
  ProjectInfo,
  ProjectState,
  Provider,
  ScanProgress,
  ScenePlan,
  SensationId,
  Settings,
  TrackOverview,
} from "../ipc/types";

export type Screen = "home" | "rain" | "intake" | "workspace";
export type EditorView = "ambient" | "timeline";
export type DockTab = "chat" | "team" | "report" | "inspector";
export type BrumaLeftTab = "manual" | "diretor" | "equipe" | "relatorio";
export type AmbientWasmTab = "samples" | "presets" | "chains" | "effects" | "visuals";
export type StudioLeftTab = BrumaLeftTab | AmbientWasmTab;

export function isAmbientWasmTab(tab: StudioLeftTab): tab is AmbientWasmTab {
  return (
    tab === "samples" ||
    tab === "presets" ||
    tab === "chains" ||
    tab === "effects" ||
    tab === "visuals"
  );
}

const LEFT_TAB_TO_DOCK: Record<BrumaLeftTab, DockTab> = {
  manual: "inspector",
  diretor: "chat",
  equipe: "team",
  relatorio: "report",
};

const DOCK_TO_LEFT_TAB: Record<DockTab, BrumaLeftTab> = {
  inspector: "manual",
  chat: "diretor",
  team: "equipe",
  report: "relatorio",
};

export interface LiveMeterState {
  peakL: number;
  peakR: number;
  rmsL: number;
  rmsR: number;
  momentaryLufs: number | null;
}

const EMPTY_METER: LiveMeterState = {
  peakL: 0,
  peakR: 0,
  rmsL: 0,
  rmsR: 0,
  momentaryLufs: null,
};

let edlEditSeq = 0;
let queuedPreview: Edl | undefined;
let previewFrame: number | undefined;
let sendingPreview: Promise<void> | undefined;

export function previewMix(edl: Edl) {
  if (useStudio.getState().isPlaying) scheduleAudioPreview(edl)
}

function scheduleAudioPreview(edl: Edl) {
  queuedPreview = edl;
  schedulePreviewFrame();
}

function schedulePreviewFrame() {
  if (previewFrame !== undefined || sendingPreview || !queuedPreview) return;
  previewFrame = requestAnimationFrame(() => {
    previewFrame = undefined;
    const next = queuedPreview;
    queuedPreview = undefined;
    const live = useStudio.getState();
    if (!next || !live.isPlaying || live.project?.info.project_id !== next.project_id) return;
    sendingPreview = api.nativeUpdateEdl(next).catch(() => {}).finally(() => {
      sendingPreview = undefined;
      schedulePreviewFrame();
    });
  });
}

function finishAudioPreview() {
  queuedPreview = undefined;
  if (previewFrame !== undefined) cancelAnimationFrame(previewFrame);
  previewFrame = undefined;
  return sendingPreview;
}

interface StudioStore {
  screen: Screen;
  editorView: EditorView;
  leftTab: StudioLeftTab;
  lastBrumaTab: BrumaLeftTab;
  lastWasmTab: AmbientWasmTab;
  ambientPlaying: boolean;
  dockTab: DockTab;
  exportOpen: boolean;
  settingsOpen: boolean;
  manualPrompt: string | null;
  timelineComposition: { projectId: string; waitingForMcp: boolean } | null;
  timelineCompositionError: string | null;
  chatWorkingProject: string | null;
  chatOutcome: { projectId: string; error: boolean; message: string } | null;

  settings: Settings | null;
  categories: CategoryStat[];
  recentProjects: ProjectInfo[];
  aiStatus: AiStatus | null;
  cacheStats: CacheStats | null;
  audioDevices: AudioDeviceInfo[];

  scanning: boolean;
  scanProgress: ScanProgress | null;
  imageAnalysis: ImageAnalysis | null;
  scenePlan: ScenePlan | null;

  project: ProjectState | null;
  overviews: TrackOverview[];
  selectedTrackId: string | null;
  selectedSegmentId: string | null;

  // Timeline viewport (segundos)
  viewStartSec: number;
  viewEndSec: number;

  // Player de audição em tempo real + medidores estéreo
  playheadSec: number;
  isPlaying: boolean;
  isBufferingPreview: boolean;
  previewLufs: number | null;
  previewTp: number | null;
  liveMeter: LiveMeterState;

  // Exportação
  exportProgress: ExportProgress | null;
  exportDone: ExportDone | null;
  exportError: string | null;
  composing: boolean;

  setScreen: (s: Screen) => void;
  setEditorView: (v: EditorView) => void;
  setLeftTab: (tab: StudioLeftTab) => void;
  setAmbientPlaying: (playing: boolean) => void;
  openAmbientStudio: () => void;
  setDockTab: (t: DockTab) => void;
  setExportOpen: (open: boolean) => void;
  settingsFocus?: "models" | "mcp" | "library";
  setSettingsOpen: (open: boolean, focus?: "models" | "mcp" | "library") => void;
  setManualPrompt: (p: string | null) => void;
  selectItem: (trackId: string | null, segmentId: string | null) => void;
  selectTrack: (trackId: string | null) => void;
  setViewport: (start: number, end: number) => void;
  setPlayhead: (sec: number) => void;
  setPlayingState: (playing: boolean, buffering?: boolean) => void;
  setPreviewMetrics: (lufs: number, tp: number) => void;
  setLiveMeter: (m: LiveMeterState) => void;
  resetLiveMeter: () => void;
  setScanProgress: (p: ScanProgress | null) => void;
  setImageAnalysis: (a: ImageAnalysis | null) => void;
  setScenePlan: (p: ScenePlan | null) => void;
  analyzeImage: (imagePath: string | null, title: string) => Promise<ImageAnalysis | null>;
  analyzeSceneBrief: (args: {
    imagePath?: string | null;
    title?: string | null;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
  }) => Promise<ScenePlan | null>;
  setExportProgress: (p: ExportProgress | null) => void;
  setExportDone: (d: ExportDone | null) => void;
  setExportError: (e: string | null) => void;

  bootstrap: () => Promise<void>;
  refreshVault: () => Promise<void>;
  setProvider: (p: Provider) => Promise<void>;
  setVaultRoots: (roots: string[]) => Promise<void>;
  updateSettings: (args: {
    exportsDir?: string | null;
    cacheMaxMb?: number | null;
    audioOutputDevice?: string | null; exclusivePreview?:boolean;
  }) => Promise<Settings>;
  loadAudioDevices: () => Promise<AudioDeviceInfo[]>;
  refreshCacheStats: () => Promise<CacheStats>;
  clearCache: () => Promise<CacheStats>;
  registerMcp: () => Promise<void>;
  openProjectBySlug: (slug: string) => Promise<void>;
  refreshProject: () => Promise<void>;
  createAndCompose: (args: {
    title: string;
    description?: string | null;
    sensation?: SensationId | null;
    intensity?: IntensityLevel | null;
    imagePath: string | null;
    durationSec: number;
    stylePreset?: string | null;
    loopTailSeconds?: number | null;
    designerPlan?: import("../components/intake/rainScoreModel").DesignerPlan;
    location?: string | null;
  }, options?: { openWhenReady: boolean; signal?:AbortSignal }) => Promise<void>;
  cancelComposition: (projectId:string) => Promise<string|null>;
  composeWithInternalEngine: () => Promise<void>;
  sendChat: (text: string) => Promise<void>;
  liveUpdateEdl: (edl: Edl) => void;
  commitEdl: (edl: Edl) => Promise<void>;
  mergeTrackClips: (trackId: string, segmentIds: string[]) => Promise<string>;
  saveEdl: (edl: Edl) => Promise<void>;
  undoEdl: () => Promise<void>;
  redoEdl: () => Promise<void>;

  // v4: modelos por agente, agentes independentes, variações e modo fone
  aiModels: AiModels | null;
  aiError: string;
  agentBusy: string | null;
  loadAiModels: () => Promise<void>;
  setAgentModel: (role: string, model: string) => Promise<void>;
  runAgent: (role: string) => Promise<string | null>;
  newVariation: () => Promise<void>;
  variationBusy: boolean;
  variationProgress: { title:string; start:number; finished?:boolean; chat?:ChatMsg[] } | null;
  setProjectLoop: (seconds: number | null) => Promise<void>;
  addRequestedLayer: (name: string, description: string) => Promise<void>;
  addSuggestedLayer: (suggestion: import("../ipc/types").LayerSuggestion) => Promise<void>;
  setHeadphoneMode: (enabled: boolean) => Promise<void>;
}

/** Cria a camada e a seleciona, se o projeto ainda for o mesmo. */
async function showNewLayer(create: () => Promise<string>) {
  const active = useStudio.getState().project?.info.project_id;
  const id = await create();
  if (useStudio.getState().project?.info.project_id !== active) return;
  await useStudio.getState().refreshProject();
  const track = useStudio.getState().project?.edl?.tracks.find(item => item.id === id);
  if (track) useStudio.getState().selectItem(id, track.segments[0]?.segment_id ?? null);
}

export const useStudio = create<StudioStore>((set, get) => ({
  screen: "home",
  editorView: "ambient",
  leftTab: "diretor",
  lastBrumaTab: "diretor",
  lastWasmTab: "samples",
  ambientPlaying: false,
  dockTab: "chat",
  exportOpen: false,
  settingsOpen: false,
  manualPrompt: null,
  timelineComposition: null,
  timelineCompositionError: null,
  chatWorkingProject: null,
  chatOutcome: null,

  settings: null,
  categories: [],
  recentProjects: [],
  aiStatus: null,
  cacheStats: null,
  audioDevices: [],

  scanning: false,
  scanProgress: null,
  imageAnalysis: null,
  scenePlan: null,

  project: null,
  overviews: [],
  selectedTrackId: null,
  selectedSegmentId: null,

  viewStartSec: 0,
  viewEndSec: 36000,

  playheadSec: 0,
  isPlaying: false,
  isBufferingPreview: false,
  previewLufs: null,
  previewTp: null,
  liveMeter: EMPTY_METER,

  exportProgress: null,
  exportDone: null,
  exportError: null,
  composing: false,

  setScreen: (screen) => set({ screen }),
  setEditorView: (editorView) =>
    set((s) => ({
      editorView,
      leftTab: editorView === "timeline" ? s.lastBrumaTab : s.leftTab,
    })),
  setLeftTab: (leftTab) =>
    set(() =>
      isAmbientWasmTab(leftTab)
        ? { leftTab, lastWasmTab: leftTab, editorView: "ambient" }
        : {
            leftTab,
            lastBrumaTab: leftTab,
            dockTab: LEFT_TAB_TO_DOCK[leftTab],
            editorView: "ambient",
          }
    ),
  setAmbientPlaying: (ambientPlaying) => set({ ambientPlaying }),
  openAmbientStudio: () =>
    set((s) => ({
      screen: "workspace",
      editorView: "ambient",
      leftTab: s.project?.edl ? s.lastWasmTab : "samples",
      lastWasmTab: s.project?.edl ? s.lastWasmTab : "samples",
    })),
  setDockTab: (dockTab) => {
    const mapped = DOCK_TO_LEFT_TAB[dockTab];
    set({ dockTab, leftTab: mapped, lastBrumaTab: mapped });
  },
  setExportOpen: (exportOpen) => set({ exportOpen }),
  setSettingsOpen: (settingsOpen, settingsFocus) => set({ settingsOpen, settingsFocus }),
  setManualPrompt: (manualPrompt) => set({ manualPrompt }),
  selectItem: (selectedTrackId, selectedSegmentId) => set({ selectedTrackId, selectedSegmentId }),
  selectTrack: (trackId) => {
    const track = trackId ? get().project?.edl?.tracks.find((t) => t.id === trackId) : null;
    set({
      selectedTrackId: trackId,
      selectedSegmentId: track?.segments[0]?.segment_id ?? null,
    });
  },
  setViewport: (viewStartSec, viewEndSec) => set({ viewStartSec, viewEndSec }),
  setPlayhead: (playheadSec) => set({ playheadSec }),
  setPlayingState: (isPlaying, isBufferingPreview) =>
    set((s) => ({
      isPlaying,
      isBufferingPreview: isBufferingPreview ?? s.isBufferingPreview,
      liveMeter: isPlaying ? s.liveMeter : EMPTY_METER,
    })),
  setPreviewMetrics: (previewLufs, previewTp) => set({ previewLufs, previewTp }),
  setLiveMeter: (liveMeter) => set({ liveMeter }),
  resetLiveMeter: () => set({ liveMeter: EMPTY_METER }),
  setScanProgress: (scanProgress) => set({ scanProgress }),
  setImageAnalysis: (imageAnalysis) => set({ imageAnalysis }),
  setScenePlan: (scenePlan) => set({ scenePlan }),

  analyzeImage: async (imagePath, title) => {
    const analysis = await api.analyzeImage({ imagePath, title });
    set({ imageAnalysis: analysis });
    return analysis;
  },

  analyzeSceneBrief: async (args) => {
    const plan = await api.analyzeSceneBrief(args);
    set({ scenePlan: plan });
    return plan;
  },

  setExportProgress: (exportProgress) => set({ exportProgress }),
  setExportDone: (exportDone) => set({ exportDone }),
  setExportError: (exportError) => set({ exportError }),

  bootstrap: async () => {
    const [settings, categories, recentProjects, aiStatus, cacheStats, audioDevices, aiModels] = await Promise.all([
      api.getSettings(),
      api.getCategories(),
      api.listProjects(),
      api.getAiStatus(),
      api.getCacheStats().catch(() => null),
      api.listAudioDevices().catch(() => []),
      api.listAiModels().catch(e => {set({aiError:String(e)});return get().aiModels}),
    ]);
    set({ settings, categories, recentProjects, aiStatus, cacheStats, audioDevices, aiModels });
  },

  refreshVault: async () => {
    set({ scanning: true, scanProgress: { done: 0, total: 1, current: "Iniciando..." } });
    try {
      const summary = await api.scanVault();
      set({ categories: summary.categories });
    } finally {
      set({ scanning: false, scanProgress: null });
    }
  },

  setProvider: async (provider) => {
    const settings = await api.setProvider(provider);
    const aiStatus = await api.getAiStatus();
    set({ settings, aiStatus });
  },

  setVaultRoots: async (roots) => {
    const settings = await api.setVaultRoots(roots);
    set({ settings });
    await get().refreshVault();
  },

  updateSettings: async (args) => {
    const settings = await api.updateSettings(args);
    const cacheStats = await api.getCacheStats().catch(() => get().cacheStats);
    set({ settings, cacheStats });
    return settings;
  },

  loadAudioDevices: async () => {
    const audioDevices = await api.listAudioDevices();
    set({ audioDevices });
    return audioDevices;
  },

  refreshCacheStats: async () => {
    const cacheStats = await api.getCacheStats();
    set({ cacheStats });
    return cacheStats;
  },

  clearCache: async () => {
    const cacheStats = await api.clearCache();
    set({ cacheStats });
    return cacheStats;
  },

  registerMcp: async () => {
    const aiStatus = await api.registerAntigravityMcp();
    set({ aiStatus });
  },

  aiModels: null,
  aiError: "",
  agentBusy: null,
  loadAiModels: async () => {
    try {set({ aiModels:await api.listAiModels(),aiError:"" })} catch(e){set({aiError:String(e)})}
  },
  setAgentModel: async (role, model) => {
    const aiModels = await api.setAgentModel(role, model);
    set({ aiModels });
  },
  runAgent: async (role) => {
    if (get().agentBusy) return null;
    set({ agentBusy: role });
    try {
      const out = await api.runStudioAgent(role);
      await get().refreshProject();
      return out;
    } finally {
      set({ agentBusy: null });
    }
  },
  newVariation: async () => {
    if (get().variationBusy) return;
    const origin = get().project?.info.project_id;
    const title = get().project?.info.title;
    if (!title) return;
    const start = Date.now();
    set({ variationBusy: true, variationProgress: { title, start } });
    let unlisten: (()=>void) | undefined;
    try {
      if (isTauri()) unlisten = await listen<ChatMsg[]>("variation-progress", ({payload}) => {
        if (get().variationProgress?.start === start) set({variationProgress:{title,start,chat:payload}});
      });
      const variant = await api.newVariation();
      if (get().project?.info.project_id === origin) {
        await get().openProjectBySlug(variant.slug);
        const progress=get().variationProgress;
        if (progress?.start===start) set({variationProgress:{...progress,finished:true}});
      }
      set({ recentProjects: await api.listProjects() });
    } catch (cause) {
      if (!String(cause).endsWith("Criação cancelada")) throw cause;
    } finally {
      unlisten?.();
      if(get().variationProgress?.finished){
        // Keep the completion animation visible while the editor mounts.
        window.setTimeout(()=>{
          if(get().variationProgress?.start===start) set({variationBusy:false,variationProgress:null});
        },950);
      } else set({variationBusy:false,variationProgress:null});
    }
  },
  variationProgress: null,
  variationBusy: false,
  setProjectLoop: async (seconds) => {
    const info = await api.setProjectLoop(seconds);
    set(state => ({
      project: state.project?.info.project_id === info.project_id ? { ...state.project, info } : state.project,
      recentProjects: state.recentProjects.map(item => item.project_id === info.project_id ? info : item),
    }));
  },
  addRequestedLayer: (name, description) => showNewLayer(() => api.addRequestedLayer(name, description)),
  addSuggestedLayer: suggestion => showNewLayer(() => api.addSuggestedLayer(suggestion)),
  setHeadphoneMode: async (enabled) => {
    await api.setHeadphoneMode(enabled);
    await get().refreshProject();
  },

  openProjectBySlug: async (slug) => {
    const state = await api.openProject(slug);
    const last = state.chat.at(-1);
    const failure = !state.edl && last?.stage === "error" ? last.message : null;
    const running = !state.edl && !failure && await api.getAiStatus().then(status => status.session_running, () => false);
    const dur = state.edl?.total_duration_sec ?? state.info.duration_sec;
    const overviews = state.edl ? await api.getTrackOverviews(900) : [];
    const firstTrack = state.edl?.tracks[0] ?? null;
    set({
      project: state,
      screen: "workspace",
      editorView: "ambient",
      leftTab: "diretor",
      lastBrumaTab: "diretor",
      dockTab: "chat",
      overviews,
      viewStartSec: 0,
      viewEndSec: dur,
      playheadSec: 0,
      selectedTrackId: firstTrack?.id ?? null,
      selectedSegmentId: firstTrack?.segments[0]?.segment_id ?? null,
      composing: running,
      timelineCompositionError: failure,
    });
  },

  refreshProject: async () => {
    const initialId = get().project?.info.project_id;
    const initialJob = get().timelineComposition?.projectId;
    const state = await api.getProjectState();
    if (!state) return;
    const overviews = state.edl ? await api.getTrackOverviews(900) : [];
    const cur = get();
    if (initialJob && cur.timelineComposition?.projectId!==initialJob) return;
    if (cur.project?.info.project_id !== initialId && cur.project?.info.project_id !== state.info.project_id) return;
    const firstTrack = state.edl?.tracks[0] ?? null;
    const dur = state.edl?.total_duration_sec ?? state.info.duration_sec;
    const pending = cur.timelineComposition;
    if (pending && pending.projectId !== state.info.project_id) return;
    if (cur.project?.info.project_id === state.info.project_id && cur.project.edl_version > state.edl_version) return;

    const selectedTrack = state.edl?.tracks.find(track => track.id === cur.selectedTrackId) ?? firstTrack;
    const selectedSegment = selectedTrack?.segments.find(segment => segment.segment_id === cur.selectedSegmentId)
      ?? selectedTrack?.segments[0];
    const lastMessage = state.chat.at(-1);
    const failure = (!state.edl || !!pending) && lastMessage?.stage === "error" ? lastMessage.message : null;
    const openTimeline = !!(pending && state.edl && state.report);
    const resetView = openTimeline || cur.project?.info.project_id !== state.info.project_id || (!cur.project?.edl && !!state.edl);
    set({
      project: state,
      overviews,
      composing: !state.edl && !failure && (!!pending || cur.composing),
      ...(state.edl && !failure ? {timelineCompositionError:null} : {}),
      viewStartSec: resetView ? 0 : cur.viewStartSec,
      viewEndSec: resetView ? dur : cur.viewEndSec,
      playheadSec: resetView ? 0 : cur.playheadSec,
      selectedTrackId: (resetView ? firstTrack : selectedTrack)?.id ?? null,
      selectedSegmentId: (resetView ? firstTrack?.segments[0] : selectedSegment)?.segment_id ?? null,
      ...(failure ? { timelineComposition: null, timelineCompositionError: failure } : {}),
      ...(openTimeline
        ? {
            screen: "workspace",
            editorView: "ambient",
            leftTab: "diretor" as StudioLeftTab,
            lastBrumaTab: "diretor" as BrumaLeftTab,
            dockTab: "chat" as DockTab,
            timelineComposition: null,
            manualPrompt: null,
          }
        : {}),
    });
  },

  createAndCompose: async (args, options) => {
    const openWhenReady = options?.openWhenReady ?? false;
    if (get().timelineComposition) return;
    set({ timelineCompositionError: null });
    const info = await api.createProject({...args,directorSession:openWhenReady});
    set({
      project: {
        info,
        edl: null,
        edl_version: 0,
        chat: [],
        report: null,
        clips: {},
      },
      overviews: [],
      screen: openWhenReady ? "rain" : "workspace",
      editorView: "ambient",
      leftTab: "diretor",
      lastBrumaTab: "diretor",
      dockTab: "chat",
      composing: true,
      viewStartSec: 0,
      viewEndSec: info.duration_sec,
      playheadSec: 0,
      selectedTrackId: null,
      selectedSegmentId: null,
      manualPrompt: null,
      timelineComposition: openWhenReady ? { projectId: info.project_id, waitingForMcp: false } : null,
    });
    try {
      if(options?.signal?.aborted)return;
      const res = await api.startAiSession();
      if (res.mode === "manual" && res.prompt) {
        const pending = get().timelineComposition;
        set({
          manualPrompt: res.prompt,
          timelineComposition: pending ? { ...pending, waitingForMcp: true } : null,
        });
      }
    } catch (error) {
      set({ composing: false, timelineComposition: null, timelineCompositionError:String(error) });
      throw error;
    }
    void api.listProjects().then(recentProjects => {
      if (get().project?.info.project_id===info.project_id) set({recentProjects})
    }).catch(() => {});
    if (openWhenReady) void get().refreshProject().catch(() => {});
  },

  cancelComposition: async projectId => {
    if(get().timelineComposition?.projectId!==projectId)throw new Error("A composição já terminou.")
    const warning=await api.cancelComposition(projectId)
    if(get().timelineComposition?.projectId!==projectId)return warning
    set(state=>({
      composing:false, timelineComposition:null, timelineCompositionError:null,
      manualPrompt:null, project:null, overviews:[],
      recentProjects:state.recentProjects.filter(item=>item.project_id!==projectId)
    }))
    return warning
  },

  composeWithInternalEngine: async () => {
    const pending = get().timelineComposition;
    const current = get().project;
    await api.composeInternal();
    if (current && get().project === current && !current.edl) {
      set({ composing: true, timelineCompositionError: null });
    }
    if (pending && get().timelineComposition === pending) {
      set({ timelineComposition: { ...pending, waitingForMcp: false } });
    }
    set({ manualPrompt: null });
  },

  sendChat: async (text) => {
    const projectId = get().project?.info.project_id;
    if (!projectId || get().chatWorkingProject) return;
    set({ chatWorkingProject: projectId, chatOutcome: null });
    try {
      await api.sendChatMessage(text);
      await get().refreshProject();
      set({ chatOutcome: { projectId, error: false, message: "Edição aplicada à timeline." } });
    } catch (cause) {
      await get().refreshProject().catch(() => {});
      set({ chatOutcome: { projectId, error: true, message: String(cause) } });
    } finally {
      set({ chatWorkingProject: null });
    }
  },

  // Hot-reload imediato em memória + WASAPI (<16 ms, zero escrita em disco)
  liveUpdateEdl: (edl) => {
    edlEditSeq += 1;
    set((s) => (s.project ? { project: { ...s.project, edl } } : s));
    if (get().isPlaying) scheduleAudioPreview(edl);
  },

  // Commit versionado em disco + histórico no pointerup ou clique discreto
  commitEdl: async (edl) => {
    const seq = ++edlEditSeq;
    set((s) => (s.project ? { project: { ...s.project, edl } } : s));
    let state: ProjectState;
    try {
      await finishAudioPreview();
      state = await api.saveEdl(edl);
    } catch (error) {
      if (seq === edlEditSeq && get().project?.info.project_id === edl.project_id) {
        await get().refreshProject().catch(() => {});
        const restored = get().project?.edl;
        if (restored?.project_id === edl.project_id) previewMix(restored);
      }
      throw error;
    }
    if (seq !== edlEditSeq || get().project?.info.project_id !== state.info.project_id) return;
    const overviews = state.edl ? await api.getTrackOverviews(900) : [];
    if (seq === edlEditSeq && get().project?.info.project_id === state.info.project_id) {
      set({ project: state, overviews });
    }
  },

  mergeTrackClips: async (trackId, segmentIds) => {
    const project = get().project;
    if (!project?.edl) throw new Error("Abra uma mixagem para mesclar clipes.");
    const [next, merged] = await api.mergeTrackClips(trackId, segmentIds, project.edl_version);
    if (get().project?.info.project_id === next.info.project_id) {
      const overviews = await api.getTrackOverviews(900);
      if (get().project?.info.project_id === next.info.project_id && get().project!.edl_version <= next.edl_version) {
        edlEditSeq += 1;
        set({ project: next, overviews, selectedTrackId: trackId, selectedSegmentId: merged });
      }
    }
    return merged;
  },

  saveEdl: async (edl) => {
    await get().commitEdl(edl);
  },

  undoEdl: () => restoreTimelineHistory(api.undoEdl),
  redoEdl: () => restoreTimelineHistory(api.redoEdl),
}));


let restoringTimeline = false;
async function restoreTimelineHistory(action: () => Promise<ProjectState>) {
  if (restoringTimeline) return;
  const projectId = useStudio.getState().project?.info.project_id;
  restoringTimeline = true;
  const edit = ++edlEditSeq;
  try {
    await finishAudioPreview();
    const project = await action();
    const overviews = project.edl ? await api.getTrackOverviews(900) : [];
    if (edit === edlEditSeq && projectId === useStudio.getState().project?.info.project_id) {
      useStudio.setState({ project, overviews });
    }
  } finally {
    restoringTimeline = false;
  }
}