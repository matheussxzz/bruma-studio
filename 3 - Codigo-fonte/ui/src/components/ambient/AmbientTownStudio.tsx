import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, base64ToArrayBuffer } from "../../ipc/api";
import type { Edl, ImportAmbientWavResult, Segment } from "../../ipc/types";
import { useStudio, type AmbientWasmTab } from "../../stores/studioStore";
import "./AmbientTownStudio.css";
import { clipLength, moveClip } from "../timeline/clipEdits";

export const AMBIENT_CHANNEL = "pluvora-ambient";
export const NATIVE_PLAY_START_EVENT = "pluvora:native-play-start";
export const AMBIENT_STOP_EVENT = "pluvora:ambient-stop";

export function notifyNativePlayStart() {
  window.dispatchEvent(new Event(NATIVE_PLAY_START_EVENT));
}

export function stopAmbientTown() {
  window.dispatchEvent(new Event(AMBIENT_STOP_EVENT));
}

interface AmbientBridgeMessage {
  channel: typeof AMBIENT_CHANNEL;
  type:
    | "ready"
    | "playback"
    | "export-progress"
    | "export-result"
    | "project-loaded"
    | "pluvora-track-selected"
    | "pluvora-track-mix"
    | string;
  payload?: Record<string, unknown>;
}

interface ToastState {
  kind: "success" | "error" | "info";
  message: string;
  detail?: string;
}

/** Assinatura de tudo que muda o desenho do campo (não muda com volume, pan, mudo e solo). */
function arrangementSig(projectId: string, edl: Edl): string {
  return `${projectId}::${edl.total_duration_sec}::` + edl.tracks.map(t => `${t.id}:${t.name}:` + t.segments.map(seg =>
    `${seg.segment_id}@${seg.timeline_start_sec.toFixed(2)}-${seg.timeline_end_sec.toFixed(2)}/${seg.source_clip_id}:${seg.source_start_sec.toFixed(2)}:${(seg.automation_points ?? []).map(p => p.gain_db.toFixed(1)).join(",")}`).join(";")).join("|");
}

type SegmentEdit =
  | { kind: "update"; trackId: string; segmentId: string; startSec: number; durationSec: number; gainDb: number }
  | { kind: "split"; trackId: string; segmentId: string; newSegmentId: string; atSec: number }
  | { kind: "remove"; trackId: string; segmentId: string }
  | { kind: "copy"; trackId: string; segmentId: string; newSegmentId: string; startSec: number };

const shiftAutomation = (seg: Segment, dt: number, ddb: number) =>
  seg.automation_points?.map(p => ({ time_sec: p.time_sec + dt, gain_db: p.gain_db + ddb }));

/** Aplica no projeto real as edições feitas nas pinceladas do campo (segundos reais). */
// Cortes antes de tudo: a mesma leva traz o clipe já encurtado ("update"), e cortado depois disso
// o ponto de corte cairia fora dele e o pedaço da direita se perderia.
const EDIT_ORDER: Record<SegmentEdit["kind"], number> = { split: 0, copy: 1, update: 2, remove: 3 };

function applySegmentEdits(edl: Edl, edits: SegmentEdit[], lastGain: Map<string, number>): Edl {
  const ordered = [...edits].sort((a, b) => EDIT_ORDER[a.kind] - EDIT_ORDER[b.kind]);
  const tracks = edl.tracks.map(track => {
    let segments = track.segments;
    for (const edit of ordered) {
      if (edit.trackId !== track.id) continue;
      if (edit.kind === "remove") { segments = segments.filter(seg => seg.segment_id !== edit.segmentId); continue; }
      if (edit.kind === "copy") {
        // Duplicate / Ctrl+arrastar do campo: o mesmo clipe noutro lugar, dentro da duração do projeto.
        const src = segments.find(seg => seg.segment_id === edit.segmentId);
        if (!src) continue;
        const start = Math.max(0, Math.min(edl.total_duration_sec - clipLength(src), edit.startSec));
        segments = [...segments, { ...moveClip(src, start), segment_id: edit.newSegmentId }]
          .sort((a, b) => a.timeline_start_sec - b.timeline_start_sec);
        lastGain.set(edit.newSegmentId, lastGain.get(src.segment_id) ?? 0);
        continue;
      }
      if (edit.kind === "split") {
        segments = segments.flatMap(seg => {
          if (seg.segment_id !== edit.segmentId || edit.atSec <= seg.timeline_start_sec + .05 || edit.atSec >= seg.timeline_end_sec - .05) return [seg];
          const cut = edit.atSec - seg.timeline_start_sec;
          const direct = seg.remix_mode === "Direct";
          const left: Segment = { ...seg, timeline_end_sec: edit.atSec,
            source_end_sec: direct ? seg.source_start_sec + cut : seg.source_end_sec,
            automation_points: seg.automation_points?.filter(p => p.time_sec <= edit.atSec) };
          const right: Segment = { ...seg, segment_id: edit.newSegmentId, timeline_start_sec: edit.atSec,
            source_start_sec: direct ? seg.source_start_sec + cut : seg.source_start_sec,
            automation_points: seg.automation_points?.filter(p => p.time_sec >= edit.atSec) };
          lastGain.set(edit.newSegmentId, lastGain.get(seg.segment_id) ?? 0);
          return [left, right];
        });
        continue;
      }
      segments = segments.map(seg => {
        if (seg.segment_id !== edit.segmentId) return seg;
        const t0 = seg.timeline_start_sec, t1 = seg.timeline_end_sec;
        const s1 = Math.max(0, edit.startSec), e1 = Math.min(edl.total_duration_sec, edit.startSec + edit.durationSec);
        const ddb = edit.gainDb - (lastGain.get(seg.segment_id) ?? 0);
        lastGain.set(seg.segment_id, edit.gainDb);
        const direct = seg.remix_mode === "Direct";
        let next: Segment = seg;
        if (Math.abs((e1 - s1) - (t1 - t0)) < .05) {
          // moveu: tudo anda junto, inclusive a automação de volume
          next = { ...seg, timeline_start_sec: s1, timeline_end_sec: s1 + (t1 - t0), automation_points: shiftAutomation(seg, s1 - t0, 0) };
        } else if (Math.abs(e1 - t1) < .05) {
          // aparou a ponta esquerda: a gravação começa mais adiante
          next = { ...seg, timeline_start_sec: s1, source_start_sec: direct ? seg.source_start_sec + (s1 - t0) : seg.source_start_sec };
        } else {
          next = { ...seg, timeline_start_sec: s1, timeline_end_sec: e1,
            source_end_sec: direct ? seg.source_start_sec + (e1 - s1) : seg.source_end_sec };
        }
        if (Math.abs(ddb) > .05) {
          next = { ...next, automation_points: next.automation_points?.length ? shiftAutomation(next, 0, ddb)
            : [{ time_sec: next.timeline_start_sec, gain_db: ddb }, { time_sec: next.timeline_end_sec, gain_db: ddb }] };
        }
        return next;
      });
    }
    // Clipes em ordem de início (um clipe arrastado para depois de outro troca de lugar na lista).
    return segments === track.segments ? track
      : { ...track, segments: [...segments].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) };
  });
  return { ...edl, tracks };
}

export interface AmbientTownStudioProps {
  /** 7.2: o play e o clique na régua do campo tocam e posicionam pelo motor do Bruma. */
  onNativePlay?: (atSec: number) => void;
  /** Mic do Ambient Town = "Nova camada": descrever um som e o Diretor escolhe as gravações. */
  onNewLayer?: () => void;
  /** Espaço dentro do campo: toca/pausa pelo motor do Bruma. */
  onTogglePlay?: () => void;
  /** Texto do aviso no campo enquanto o Bruma cria o áudio (vazio = nada em andamento). */
  busyText?: string;
  /** Linha PLUVORA do painel Samples: aba escolhida e o retângulo (na página) onde o painel aparece. */
  onBrumaPanel?: (tab: "manual" | "diretor" | "equipe" | null, rect: { left: number; top: number; width: number; height: number } | null) => void;
  /** Tela cheia do estúdio (só o Ambient Town). */
  fullScreen?: boolean;
  onFullScreen?: (on: boolean) => void;
  onSeek?: (atSec: number) => void;
  active?: boolean;
  activeBrowserTab?: AmbientWasmTab;
  onStopNativePlayback: () => void;
  onOpenTimeline?: () => void;
  rainProjectDir?: string | null;
  onAfterImport?: (result: ImportAmbientWavResult) => Promise<void> | void;
}

function formatExportStage(stage: string): string {
  switch (stage.toLowerCase()) {
    case "preparing":
    case "starting":
      return "Preparando motor de áudio…";
    case "loading":
    case "waiting-sounds":
      return "Carregando instrumentos do Ambient Town…";
    case "rendering":
      return "Renderizando loop WAV…";
    case "collecting":
      return "Coletando áudio WAV…";
    case "transferring":
      return "Transferindo WAV para o Bruma…";
    default:
      return stage;
  }
}

function formatSec(seconds: number | null): string {
  if (seconds === null || !Number.isFinite(seconds) || seconds <= 0) return "";
  const total = Math.round(seconds);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function AmbientTownStudio({
  active = true,
  activeBrowserTab,
  onStopNativePlayback,
  rainProjectDir,
  onAfterImport,
  onNativePlay,
  onSeek,
  onNewLayer,
  onTogglePlay,
  busyText = "",
  onBrumaPanel,
  fullScreen = false,
  onFullScreen,
}: AmbientTownStudioProps) {
  const onBrumaPanelRef = useRef(onBrumaPanel);
  onBrumaPanelRef.current = onBrumaPanel;
  const onFullScreenRef = useRef(onFullScreen);
  onFullScreenRef.current = onFullScreen;
  const onNewLayerRef = useRef(onNewLayer);
  onNewLayerRef.current = onNewLayer;
  const onNativePlayRef = useRef(onNativePlay);
  onNativePlayRef.current = onNativePlay;
  const onTogglePlayRef = useRef(onTogglePlay);
  onTogglePlayRef.current = onTogglePlay;
  const loadingFieldRef = useRef(false);
  const onSeekRef = useRef(onSeek);
  onSeekRef.current = onSeek;
  const lastStrokeGainRef = useRef(new Map<string, number>());
  const acervoAudioRef = useRef<HTMLAudioElement | null>(null);
  const iframeRef = useRef<HTMLIFrameElement>(null);
  const project = useStudio((state) => state.project);
  const refreshProject = useStudio((state) => state.refreshProject);
  const setAmbientPlaying = useStudio((state) => state.setAmbientPlaying);
  const selectTrack = useStudio((state) => state.selectTrack);
  const selectedTrackId = useStudio((state) => state.selectedTrackId);
  const liveUpdateEdl = useStudio((state) => state.liveUpdateEdl);
  const commitEdl = useStudio((state) => state.commitEdl);

  const [ready, setReady] = useState(false);
  const [pieceName, setPieceName] = useState("Ambient Town");
  const [durationSec, setDurationSec] = useState<number | null>(null);
  const [trackCount, setTrackCount] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  // 7.3: o campo fica como o Ambient Town original; a coluna FAIXAS só aparece pelo botão.
  const [showTrackHeaders, setShowTrackHeaders] = useState(false);
  const [syncingProject, setSyncingProject] = useState(false);

  const [exporting, setExporting] = useState(false);
  const [exportStage, setExportStage] = useState("");
  const [exportProgress, setExportProgress] = useState<number | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);

  const showTrackHeadersRef = useRef(showTrackHeaders);
  showTrackHeadersRef.current = showTrackHeaders;

  const pieceNameRef = useRef(pieceName);
  pieceNameRef.current = pieceName;

  const durationSecRef = useRef(durationSec);
  durationSecRef.current = durationSec;

  const rainProjectDirRef = useRef(rainProjectDir);
  rainProjectDirRef.current = rainProjectDir;

  const onStopNativePlaybackRef = useRef(onStopNativePlayback);
  onStopNativePlaybackRef.current = onStopNativePlayback;

  const onAfterImportRef = useRef(onAfterImport);
  onAfterImportRef.current = onAfterImport;

  const activeBrowserTabRef = useRef(activeBrowserTab);
  activeBrowserTabRef.current = activeBrowserTab;

  const pendingRequestIdRef = useRef<string | null>(null);
  const exportTimeoutRef = useRef<number | null>(null);
  const lastLoadedStructureSigRef = useRef<string>("");
  const loadedProjectIdRef = useRef<string>("");
  const syncJobSeqRef = useRef<number>(0);
  const suppressOutboundMixUntilRef = useRef<number>(0);
  const lastOutboundMixSigRef = useRef<string>("");
  const mixCommitTimerRef = useRef<number | null>(null);

  // Structural signature changes only when project or track list/clips change (not gain/pan/mute/solo)
  const structureSig = useMemo(() => {
    const edl = project?.edl;
    if (!project || !edl || edl.tracks.length === 0) return "";
    return arrangementSig(project.info.project_id, edl);
  }, [project]);
  // Versão salva no disco: o campo lê o arranjo do disco, então só recarrega quando ela muda.
  const savedKey = project ? `${project.info.project_id}:${project.edl_version}` : "";
  const loadedSavedKeyRef = useRef("");

  // Mix signature changes whenever gain/pan/mute/solo changes on any track
  const mixSig = useMemo(() => {
    const edl = project?.edl;
    if (!project || !edl || edl.tracks.length === 0) return "";
    return edl.tracks
      .map(
        (t) =>
          `${t.id}:${t.gain_db.toFixed(2)}:${t.pan.toFixed(2)}:${t.mute ? 1 : 0}:${t.solo ? 1 : 0}`
      )
      .join("|");
  }, [project]);

  const postToIframe = useCallback(
    (
      message: { type: string; payload?: Record<string, unknown> },
      transfer?: Transferable[]
    ) => {
      const win = iframeRef.current?.contentWindow;
      if (!win) return;
      const targetOrigin =
        window.location.origin && window.location.origin !== "null"
          ? window.location.origin
          : "*";
      const envelope = { channel: AMBIENT_CHANNEL, ...message };
      try {
        if (transfer && transfer.length > 0) {
          win.postMessage(envelope, targetOrigin, transfer);
        } else {
          win.postMessage(envelope, targetOrigin);
        }
      } catch {
        if (transfer && transfer.length > 0) {
          win.postMessage(envelope, "*", transfer);
        } else {
          win.postMessage(envelope, "*");
        }
      }
    },
    []
  );

  const clearExportTimer = useCallback(() => {
    if (exportTimeoutRef.current !== null) {
      window.clearTimeout(exportTimeoutRef.current);
      exportTimeoutRef.current = null;
    }
  }, []);

  /** Inactivity timeout (180s) refreshed on every export-progress update, with a 420s ceiling on start. */
  const armExportTimer = useCallback(
    (requestId: string, timeoutMs = 180_000) => {
      clearExportTimer();
      exportTimeoutRef.current = window.setTimeout(() => {
        if (pendingRequestIdRef.current === requestId) {
          pendingRequestIdRef.current = null;
          setExporting(false);
          setExportStage("");
          setExportProgress(null);
          setToast({
            kind: "error",
            message: "Tempo esgotado aguardando o WAV do Ambient Town.",
          });
        }
      }, timeoutMs);
    },
    [clearExportTimer]
  );

  // Mutual playback stop: Bruma native WASAPI -> stop Ambient Town
  useEffect(() => {
    const stopIframe = () => {
      postToIframe({ type: "stop" });
      setPlaying(false);
      setAmbientPlaying(false);
    };

    const unsub = useStudio.subscribe((state, prev) => {
      if (
        (state.isPlaying && !prev.isPlaying) ||
        (state.isBufferingPreview && !prev.isBufferingPreview)
      ) {
        stopIframe();
      }
    });

    window.addEventListener(NATIVE_PLAY_START_EVENT, stopIframe);
    window.addEventListener(AMBIENT_STOP_EVENT, stopIframe);
    return () => {
      unsub();
      window.removeEventListener(NATIVE_PLAY_START_EVENT, stopIframe);
      window.removeEventListener(AMBIENT_STOP_EVENT, stopIframe);
    };
  }, [postToIframe, setAmbientPlaying]);

  // Sync Ambient Town's left browser tab whenever the unified v7 left sidebar selects a WASM tab
  useEffect(() => {
    if (!activeBrowserTab) return;
    postToIframe({
      type: "select-browser-tab",
      payload: { tab: activeBrowserTab },
    });
  }, [activeBrowserTab, postToIframe]);

  // Auto-load Bruma project tracks directly into Estúdio WASM once ready and whenever project structure changes
  useEffect(() => {
    if (!ready) return;
    if (!structureSig) {
      // Sem projeto: o Ambient Town volta a ser um estúdio próprio, com som e botões originais.
      if (lastLoadedStructureSigRef.current) {
        lastLoadedStructureSigRef.current = "";
        loadedProjectIdRef.current = "";
        postToIframe({ type: "release-pluvora" });
      }
      return;
    }
    if (lastLoadedStructureSigRef.current === structureSig) { loadedSavedKeyRef.current = savedKey; return; }
    // Edição ainda salvando (commitEdl mostra antes de gravar): o disco tem a versão anterior.
    // Espera a versão nova; senão o campo recarregaria sem a mudança e não recarregaria depois.
    if (lastLoadedStructureSigRef.current && savedKey === loadedSavedKeyRef.current) return;
    loadedSavedKeyRef.current = savedKey;

    const jobSeq = ++syncJobSeqRef.current;
    lastLoadedStructureSigRef.current = structureSig;
    setSyncingProject(true);
    loadingFieldRef.current = true;
    postToIframe({ type: "pluvora-loading", payload: { on: true } });

    void api
      .exportProjectArrangementForAmbient()
      .then((payload) => {
        if (syncJobSeqRef.current !== jobSeq) return;
        if (!payload || payload.tracks.length === 0) {
          setSyncingProject(false);
          loadingFieldRef.current = false;
          postToIframe({ type: "pluvora-loading", payload: { on: false } });
          return;
        }
        const transferables: Transferable[] = [];
        const tracks = payload.tracks.map(({ wavBase64, ...track }) => {
          const wavBuffer = base64ToArrayBuffer(wavBase64);
          transferables.push(wavBuffer);
          return { ...track, wavBuffer };
        });
        lastStrokeGainRef.current = new Map();
        loadedProjectIdRef.current = payload.projectId;
        setPieceName(payload.projectName || "Projeto Bruma");
        setDurationSec(payload.totalSec);
        setTrackCount(tracks.length);
        postToIframe({ type: "load-pluvora-arrangement", payload: { ...payload, tracks } }, transferables);
      })
      .catch((cause) => {
        if (syncJobSeqRef.current !== jobSeq) return;
        lastLoadedStructureSigRef.current = "";
        setSyncingProject(false);
        loadingFieldRef.current = false;
        postToIframe({ type: "pluvora-loading", payload: { on: false } });
        setToast({
          kind: "error",
          message: `Falha ao carregar faixas do Bruma no Estúdio WASM: ${String(cause)}`,
        });
      });
  }, [ready, structureSig, savedKey, postToIframe]);

  useEffect(() => {
    if (ready) postToIframe({ type: "pluvora-full", payload: { on: fullScreen } });
  }, [ready, fullScreen, postToIframe]);

  // A faixa escolhida no Bruma fica marcada no campo (cabeçalho e todas as pinceladas dela).
  useEffect(() => {
    if (ready) postToIframe({ type: "pluvora-select-track", payload: { trackId: selectedTrackId ?? null } });
  }, [ready, selectedTrackId, postToIframe]);

  // Enquanto o Bruma cria o áudio, o campo mostra o aviso (e não o convite vazio do Ambient Town).
  useEffect(() => {
    if (!ready) return;
    if (busyText) postToIframe({ type: "pluvora-loading", payload: { on: true, text: busyText } });
    else if (!loadingFieldRef.current) postToIframe({ type: "pluvora-loading", payload: { on: false } });
  }, [ready, busyText, postToIframe]);

  // Outbound mix sync: MANUAL / DIRETOR / EQUIPE -> Estúdio WASM (no WAV re-import!)
  useEffect(() => {
    if (!ready || !mixSig || !project?.edl) return;
    if (loadedProjectIdRef.current !== project.info.project_id) return;
    if (Date.now() < suppressOutboundMixUntilRef.current) {
      lastOutboundMixSigRef.current = mixSig;
      return;
    }
    if (lastOutboundMixSigRef.current === mixSig) return;
    lastOutboundMixSigRef.current = mixSig;

    postToIframe({
      type: "sync-pluvora-mix",
      payload: {
        tracks: project.edl.tracks.map((t) => ({
          trackId: t.id,
          gainDb: t.gain_db,
          pan: t.pan,
          muted: Boolean(t.mute),
          solo: Boolean(t.solo),
        })),
      },
    });
  }, [ready, mixSig, project, postToIframe]);

  const projectInField = Boolean(structureSig);

  // Cursor do Bruma -> campo (até 10 vezes por segundo).
  useEffect(() => {
    if (!ready) return;
    let last = -1;
    let sentAt = 0;
    return useStudio.subscribe(state => {
      const t = state.playheadSec;
      const now = performance.now();
      if (Math.abs(t - last) < .01 || now - sentAt < 100) return;
      last = t; sentAt = now;
      postToIframe({ type: "pluvora-playhead", payload: { atSec: t } });
    });
  }, [ready, postToIframe]);

  // Listen to bridge messages from the Ambient Town iframe
  useEffect(() => {
    const handleMessage = (event: MessageEvent) => {
      const raw = event.data as AmbientBridgeMessage | null | undefined;
      if (!raw || typeof raw !== "object" || raw.channel !== AMBIENT_CHANNEL) return;
      const win = iframeRef.current?.contentWindow;
      if (!win || event.source !== win) return; // só o estúdio embutido fala por este canal

      const payload = (raw.payload ?? {}) as Record<string, unknown>;

      if (raw.type === "ready") {
        setReady(true);
        if (typeof payload.pieceName === "string" && payload.pieceName.trim() && !loadedProjectIdRef.current) {
          setPieceName(payload.pieceName.trim());
        }
        if (typeof payload.durationSec === "number" && Number.isFinite(payload.durationSec) && !loadedProjectIdRef.current) {
          setDurationSec(payload.durationSec);
        }
        if (typeof payload.trackCount === "number" && Number.isFinite(payload.trackCount) && !loadedProjectIdRef.current) {
          setTrackCount(payload.trackCount);
        }
        postToIframe({
          type: "set-track-headers",
          payload: { visible: showTrackHeadersRef.current },
        });
        if (activeBrowserTabRef.current) {
          postToIframe({
            type: "select-browser-tab",
            payload: { tab: activeBrowserTabRef.current },
          });
        }
        return;
      }

      if (raw.type === "project-loaded") {
        setSyncingProject(false);
        loadingFieldRef.current = false;
        if (payload.ok === false) {
          setToast({
            kind: "error",
            message:
              typeof payload.error === "string" && payload.error.trim()
                ? payload.error.trim()
                : "Falha ao carregar projeto Bruma no Estúdio WASM.",
          });
        } else {
          if (typeof payload.trackCount === "number" && Number.isFinite(payload.trackCount)) {
            setTrackCount(payload.trackCount);
          }
        }
        return;
      }

      if (raw.type === "pluvora-note" && typeof payload.message === "string") {
        setToast({ kind: "info", message: payload.message });
        return;
      }

      if (raw.type === "pluvora-action") {
        const action = payload.action;
        if (action === "novo-pincel") onNewLayerRef.current?.();
        else if (action === "exportar") useStudio.getState().setExportOpen(true);
        else if (action === "diretor" || action === "equipe" || action === "relatorio") useStudio.getState().setLeftTab(action);
        return;
      }

      if (raw.type === "acervo-list") {
        void api.listLibrary().then(items => postToIframe({ type: "acervo-items", payload: { items } }))
          .catch(cause => setToast({ kind: "error", message: `Acervo indisponível: ${String(cause)}` }));
        return;
      }

      if (raw.type === "acervo-preview" && typeof payload.clipId === "string") {
        void api.libraryPreview(payload.clipId).then(b64 => {
          acervoAudioRef.current?.pause();
          acervoAudioRef.current = new Audio(`data:audio/wav;base64,${b64}`);
          void acervoAudioRef.current.play();
        }).catch(cause => setToast({ kind: "error", message: String(cause) }));
        return;
      }

      if (raw.type === "acervo-place" && typeof payload.clipId === "string") {
        acervoAudioRef.current?.pause();
        const st = useStudio.getState();
        const at = typeof payload.atSec === "number" ? payload.atSec : st.playheadSec;
        const trackId = typeof payload.trackId === "string" ? payload.trackId : st.selectedTrackId ?? null;
        void api.placeLibraryClip(payload.clipId, trackId, at).then(() => refreshProject())
          .catch(cause => setToast({ kind: "error", message: String(cause) }));
        return;
      }

      if (raw.type === "pluvora-panel") {
        const tab = payload.tab === "manual" || payload.tab === "diretor" || payload.tab === "equipe" ? payload.tab : null;
        const r = payload.rect as { left: number; top: number; width: number; height: number } | null;
        const f = iframeRef.current?.getBoundingClientRect();
        onBrumaPanelRef.current?.(tab, tab && r && f ? { left: f.left + r.left, top: f.top + r.top, width: r.width, height: r.height } : null);
        return;
      }

      if (raw.type === "request-exit-full") {
        onFullScreenRef.current?.(false);
        return;
      }

      if (raw.type === "request-toggle-play") {
        onTogglePlayRef.current?.();
        return;
      }

      if (raw.type === "request-native-play" && typeof payload.atSec === "number") {
        onNativePlayRef.current?.(payload.atSec);
        return;
      }

      if (raw.type === "request-seek" && typeof payload.atSec === "number") {
        if (Math.abs(useStudio.getState().playheadSec - payload.atSec) > .5) onSeekRef.current?.(payload.atSec);
        return;
      }

      if (raw.type === "pluvora-segment-edits" && Array.isArray(payload.edits)) {
        const st = useStudio.getState();
        const edl = st.project?.edl;
        if (!edl || !st.project) return;
        const next = applySegmentEdits(edl, payload.edits as SegmentEdit[], lastStrokeGainRef.current);
        // O campo já mostra a edição: não recarrega o arranjo por causa dela.
        lastLoadedStructureSigRef.current = arrangementSig(st.project.info.project_id, next);
        void commitEdl(next).catch(cause => setToast({ kind: "error", message: `Não consegui salvar a edição: ${String(cause)}` }));
        return;
      }

      if (raw.type === "pluvora-clip-selected") {
        const { trackId, segmentId } = payload;
        const track = useStudio.getState().project?.edl?.tracks.find(t => t.id === trackId);
        if (track && typeof segmentId === "string" && track.segments.some(seg => seg.segment_id === segmentId)) {
          useStudio.getState().selectItem(track.id, segmentId);
        }
        return;
      }

      if (raw.type === "pluvora-track-selected") {
        const trackId = typeof payload.trackId === "string" ? payload.trackId : null;
        if (trackId) {
          selectTrack(trackId);
        }
        return;
      }

      if (raw.type === "pluvora-track-mix") {
        const trackId = typeof payload.trackId === "string" ? payload.trackId : null;
        const currentEdl = useStudio.getState().project?.edl;
        if (!trackId || !currentEdl) return;

        const target = currentEdl.tracks.find((t) => t.id === trackId);
        if (!target) return;

        const nextGain =
          typeof payload.gainDb === "number" && Number.isFinite(payload.gainDb)
            ? Math.max(-48, Math.min(6, payload.gainDb)) // o projeto aceita até +6 dB (o fader do Ambient Town vai a +6,02)
            : target.gain_db;
        const nextMuted = typeof payload.muted === "boolean" ? payload.muted : Boolean(target.mute);
        const nextSolo = typeof payload.solo === "boolean" ? payload.solo : Boolean(target.solo);

        if (
          Math.abs(nextGain - target.gain_db) < 0.05 &&
          nextMuted === Boolean(target.mute) &&
          nextSolo === Boolean(target.solo)
        ) {
          return;
        }

        suppressOutboundMixUntilRef.current = Date.now() + 400;
        const nextEdl: Edl = {
          ...currentEdl,
          tracks: currentEdl.tracks.map((t) =>
            t.id === trackId
              ? { ...t, gain_db: nextGain, mute: nextMuted, solo: nextSolo }
              : t
          ),
        };
        liveUpdateEdl(nextEdl);

        if (mixCommitTimerRef.current !== null) {
          window.clearTimeout(mixCommitTimerRef.current);
        }
        mixCommitTimerRef.current = window.setTimeout(() => {
          mixCommitTimerRef.current = null;
          const latestEdl = useStudio.getState().project?.edl;
          if (latestEdl && latestEdl.project_id === nextEdl.project_id) {
            suppressOutboundMixUntilRef.current = Date.now() + 400;
            void commitEdl(latestEdl).catch(() => {});
          }
        }, 250);
        return;
      }

      if (raw.type === "playback") {
        const isPlaying = Boolean(payload.playing);
        setPlaying(isPlaying);
        setAmbientPlaying(isPlaying);
        if (isPlaying) {
          onStopNativePlaybackRef.current();
          void api.nativeStop().catch(() => {});
        }
        return;
      }

      if (raw.type === "export-progress") {
        if (pendingRequestIdRef.current) {
          armExportTimer(pendingRequestIdRef.current, 180_000);
        }
        if (typeof payload.stage === "string" && payload.stage.trim()) {
          setExportStage(formatExportStage(payload.stage.trim()));
        }
        if (typeof payload.progress === "number" && Number.isFinite(payload.progress)) {
          const normalized = payload.progress > 1 ? payload.progress / 100 : payload.progress;
          setExportProgress(Math.max(0, Math.min(1, normalized)));
        }
        return;
      }

      if (raw.type === "export-result") {
        const reqId = typeof payload.requestId === "string" ? payload.requestId : null;
        if (pendingRequestIdRef.current && reqId && reqId !== pendingRequestIdRef.current) {
          return;
        }
        clearExportTimer();
        pendingRequestIdRef.current = null;

        if (!payload.ok) {
          setExporting(false);
          setExportStage("");
          setExportProgress(null);
          setToast({
            kind: "error",
            message:
              typeof payload.error === "string" && payload.error.trim()
                ? payload.error.trim()
                : "Falha ao renderizar o áudio WAV no Ambient Town.",
          });
          return;
        }

        const rawBuf = payload.wavBuffer;
        let wavBuffer: ArrayBuffer | null = null;
        if (rawBuf instanceof ArrayBuffer) {
          wavBuffer = rawBuf;
        } else if (ArrayBuffer.isView(rawBuf)) {
          wavBuffer = rawBuf.buffer.slice(
            rawBuf.byteOffset,
            rawBuf.byteOffset + rawBuf.byteLength
          ) as ArrayBuffer;
        }

        if (!wavBuffer || wavBuffer.byteLength === 0) {
          setExporting(false);
          setExportStage("");
          setExportProgress(null);
          setToast({
            kind: "error",
            message: "O WAV exportado pelo Ambient Town veio vazio.",
          });
          return;
        }

        const layerName =
          (typeof payload.name === "string" && payload.name.trim()) ||
          pieceNameRef.current ||
          "Ambient Town";
        const exportedDuration =
          typeof payload.durationSec === "number" && Number.isFinite(payload.durationSec)
            ? payload.durationSec
            : durationSecRef.current;

        setExportStage("Enviando WAV para o Bruma…");
        setExportProgress(0.92);

        void api
          .importAmbientWavToLayer({
            wavBuffer,
            layerName,
            durationSec: exportedDuration,
            rainProjectDir: rainProjectDirRef.current ?? null,
          })
          .then(async (result) => {
            if (!result.ok) {
              setToast({
                kind: "error",
                message: result.message || "Falha ao importar camada no Bruma.",
              });
              return;
            }
            await refreshProject().catch(() => {});
            await onAfterImportRef.current?.(result);

            const st = useStudio.getState();
            if (result.attachedMode === "edl" && st.project?.edl) {
              const tracks = st.project.edl.tracks;
              const targetTrack =
                typeof result.trackIndex === "number" && tracks[result.trackIndex]
                  ? tracks[result.trackIndex]
                  : tracks[tracks.length - 1];
              if (targetTrack) {
                st.selectItem(targetTrack.id, targetTrack.segments[0]?.segment_id ?? null);
              }
            }

            setToast({
              kind: "success",
              message:
                result.message ||
                `Camada "${result.layerName}" salva no projeto Bruma 10h.`,
              detail: result.savedPath,
            });
          })
          .catch((cause) => {
            setToast({
              kind: "error",
              message: `Erro ao importar WAV no Bruma: ${String(cause)}`,
            });
          })
          .finally(() => {
            setExporting(false);
            setExportStage("");
            setExportProgress(null);
          });
      }
    };

    window.addEventListener("message", handleMessage);
    return () => {
      window.removeEventListener("message", handleMessage);
    };
  }, [
    armExportTimer,
    clearExportTimer,
    commitEdl,
    liveUpdateEdl,
    postToIframe,
    refreshProject,
    selectTrack,
    setAmbientPlaying,
  ]);

  useEffect(() => {
    return () => {
      clearExportTimer();
      if (mixCommitTimerRef.current !== null) {
        window.clearTimeout(mixCommitTimerRef.current);
      }
      setAmbientPlaying(false);
    };
  }, [clearExportTimer, setAmbientPlaying]);

  const toggleTrackHeaders = () => {
    const next = !showTrackHeaders;
    setShowTrackHeaders(next);
    postToIframe({ type: "set-track-headers", payload: { visible: next } });
  };

  const requestExportWav = () => {
    if (!ready || exporting) return;
    const requestId = `amb_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
    pendingRequestIdRef.current = requestId;
    setToast(null);
    setExporting(true);
    setExportStage("Renderizando WAV no Ambient Town…");
    setExportProgress(0.08);

    armExportTimer(requestId, 420_000);

    postToIframe({
      type: "request-export-wav",
      payload: {
        requestId,
        name: pieceName || "Ambient Town",
      },
    });
  };

  const durationLabel = formatSec(durationSec);
  const statusTone =
    exporting || syncingProject ? "busy" : playing ? "playing" : ready ? "ready" : "loading";
  const statusText = exporting
    ? exportStage || "Renderizando WAV…"
    : syncingProject
      ? "Sincronizando faixas do Bruma…"
      : !ready
        ? "Carregando Estúdio WASM…"
        : playing
          ? "Reproduzindo"
          : "Pronto";

  return (
    <section
      className={"at-studio" + (active ? " is-active" : " is-hidden")}
      aria-label="Estúdio WASM — Ambient Town"
      aria-hidden={!active}
    >
      {fullScreen && (
        <button type="button" className="at-full-exit" onClick={() => onFullScreen?.(false)} title="Sair da tela cheia (Esc)">
          Sair da tela cheia
        </button>
      )}
      <div className="at-bridge-bar">
        <div className="at-bridge-left">
          <span className={"at-status-badge is-" + statusTone} role="status">
            <i className="at-status-dot" aria-hidden="true" />
            <strong>Estúdio WASM v1.0.0</strong>
            <span className="at-status-sep" aria-hidden="true">
              ·
            </span>
            <span className="at-status-piece" title={pieceName}>{pieceName}</span>
            <span className="at-status-sep" aria-hidden="true">
              ·
            </span>
            <span>{statusText}</span>
          </span>

          {ready && (trackCount !== null || durationLabel) && (
            <span className="at-meta-pill">
              {trackCount !== null && `${trackCount} ${trackCount === 1 ? "faixa" : "faixas"}`}
              {trackCount !== null && durationLabel && " · "}
              {durationLabel}
            </span>
          )}
        </div>

        <div className="at-bridge-actions">
          <button
            type="button"
            className="at-btn at-btn-icon"
            onClick={() => onFullScreen?.(true)}
            title="Tela cheia do estúdio: só o Ambient Town (Esc volta)"
            aria-label="Tela cheia do estúdio"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
            </svg>
          </button>
          <button
            type="button"
            className={"at-btn at-btn-toggle" + (showTrackHeaders ? " is-on" : "")}
            aria-pressed={showTrackHeaders}
            disabled={!ready}
            onClick={toggleTrackHeaders}
            title="Mostrar ou ocultar numeração e nomes de faixas estilo Adobe Audition"
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M4 6h16M4 12h16M4 18h10" />
            </svg>
            Faixas Audition
          </button>

          <button
            type="button"
            className="at-btn at-btn-send"
            disabled={!ready || exporting || syncingProject}
            aria-busy={exporting}
            // 7.2: com o projeto no campo, o Ambient Town só desenha (prévias de ruído); exportar é pelo motor do Bruma.
            onClick={projectInField ? () => useStudio.getState().setExportOpen(true) : requestExportWav}
            title={projectInField ? "Exporta o projeto inteiro pelo motor do Bruma (efeitos e LUFS)" : "Renderiza o áudio do Estúdio WASM em WAV e adiciona como faixa permanente no projeto Bruma 10h"}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M12 3v12" />
              <path d="m7 10 5 5 5-5" />
              <path d="M5 20h14" />
            </svg>
            {exporting ? "Enviando…" : projectInField ? "Exportar pelo Bruma" : "Enviar para Faixa do Bruma"}
          </button>
        </div>
      </div>

      {exporting && (
        <div className="at-progress-strip" role="status" aria-live="polite">
          <span>{exportStage || "Renderizando áudio WAV…"}</span>
          <div className="at-progress-track">
            <div
              className={
                "at-progress-fill" + (exportProgress === null ? " is-indeterminate" : "")
              }
              style={
                exportProgress !== null
                  ? { width: `${Math.round(exportProgress * 100)}%` }
                  : undefined
              }
            />
          </div>
          {exportProgress !== null && (
            <span className="at-mono">{Math.round(exportProgress * 100)}%</span>
          )}
        </div>
      )}

      {toast && (
        <div className={"at-toast is-" + toast.kind} role={toast.kind === "error" ? "alert" : "status"}>
          <div className="at-toast-copy">
            <strong>{toast.message}</strong>
            {toast.detail && <small title={toast.detail}>{toast.detail}</small>}
          </div>
          <div className="at-toast-actions">
            <button
              type="button"
              className="at-toast-close"
              aria-label="Fechar aviso"
              onClick={() => setToast(null)}
            >
              ×
            </button>
          </div>
        </div>
      )}

      <div className="at-iframe-wrap">
        <iframe
          ref={iframeRef}
          className="at-iframe"
          src="./ambient-town/index.html"
          title="Ambient Town — Sintetizador e Arranjador"
          allow="autoplay"
        />
      </div>
    </section>
  );
}
