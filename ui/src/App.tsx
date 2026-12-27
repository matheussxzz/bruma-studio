import { DirectorProvider } from './DirectorStage'
import {Encoder} from "./Encoder"
import { lazy, Suspense, useCallback, useEffect, useRef,  } from "react";
import { api, isTauri, toAssetSrc } from "./ipc/api";
import { useStudio } from "./stores/studioStore";
import {useShallow} from "zustand/react/shallow";
import { Start } from "./Start";
const Desk=lazy(()=>import("./Desk"));
const ExportModal=lazy(()=>import("./components/export/ExportModal").then(m=>({default:m.ExportModal})));
import { SettingsModal } from "./components/apple/SettingsModal";

export function App() {
  const {
    screen,
    setScreen,
    manualPrompt,
    setManualPrompt,
    composeWithInternalEngine,
    bootstrap,
    refreshProject,
    setScanProgress,
    setExportProgress,
    setExportDone,
    setPlayhead,
    setPlayingState,
    setPreviewMetrics,
    setLiveMeter,
    resetLiveMeter,
    setDockTab,
    setExportOpen,
    setSettingsOpen,

  } = useStudio(useShallow(st=>({screen:st.screen,setScreen:st.setScreen,manualPrompt:st.manualPrompt,setManualPrompt:st.setManualPrompt,composeWithInternalEngine:st.composeWithInternalEngine,bootstrap:st.bootstrap,refreshProject:st.refreshProject,setScanProgress:st.setScanProgress,setExportProgress:st.setExportProgress,setExportDone:st.setExportDone,setPlayhead:st.setPlayhead,setPlayingState:st.setPlayingState,setPreviewMetrics:st.setPreviewMetrics,setLiveMeter:st.setLiveMeter,resetLiveMeter:st.resetLiveMeter,setDockTab:st.setDockTab,setExportOpen:st.setExportOpen,setSettingsOpen:st.setSettingsOpen})));

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const windowStartRef = useRef(0);
  const rafRef = useRef<number>(0);
  const pollIntervalRef = useRef<number | null>(null);
  const playSessionRef = useRef<number>(0);
  const usingNativeRef = useRef<boolean>(false);
  const pendingPosition = useRef<number | null>(null);
  const seekRevision = useRef(0);
  const scrubbingRef = useRef<boolean>(false);
  const lastSentPosition = useRef(-1);
  const lastScrubRef = useRef<number>(0);

  useEffect(() => {
    bootstrap();
    const unlisteners: Promise<() => void>[] = [
      api.onScanProgress((p) => setScanProgress(p)),
      api.onProjectUpdated(() => { void refreshProject().catch(() => {}); }),
      api.onExportProgress((p) => setExportProgress(p)),
      api.onExportDone((d) => setExportDone(d)),
    ];
    return () => {
      unlisteners.forEach((p) => p.then((fn) => fn()));
    };
  }, [bootstrap, refreshProject, setScanProgress, setExportProgress, setExportDone]);

  // Deixa o som do projeto pronto antes do play: ao abrir e depois de cada mudança.
  useEffect(() => {
    let timer: number | undefined;
    const unsubscribe = useStudio.subscribe((state, previous) => {
      if (state.project?.edl === previous.project?.edl || !state.project?.edl || state.isPlaying || state.isBufferingPreview) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => { void api.nativePrepare(useStudio.getState().playheadSec).catch(() => {}); }, 250);
    });
    return () => { window.clearTimeout(timer); unsubscribe(); };
  }, []);

  const stopTimersAndAudio = useCallback(() => {
    if (pollIntervalRef.current !== null) {
      window.clearInterval(pollIntervalRef.current);
      pollIntervalRef.current = null;
    }
    cancelAnimationFrame(rafRef.current);
    if (audioRef.current) {
      audioRef.current.onended = null;
      audioRef.current.pause();
      audioRef.current.src = "";
    }
  }, []);

  const stopPlayback = useCallback(() => {
    pendingPosition.current = null;
    playSessionRef.current += 1;
    stopTimersAndAudio();
    // Sempre: um play nativo ainda carregando também precisa ser cancelado.
    api.nativeStop().catch(() => {});
    usingNativeRef.current = false;
    resetLiveMeter();
    setPlayingState(false, false);
  }, [resetLiveMeter, setPlayingState, stopTimersAndAudio]);

  useEffect(() => {
    return () => {
      stopPlayback();
    };
  }, [stopPlayback]);

  // O modo agente pede para mostrar um projeto. Com um Novo projeto pela metade (tela inicial inerte), espera a pessoa terminar.
  useEffect(() => {
    let taking = false;
    const unlisten = api.onOpenRequest(() => {
      if (taking || document.querySelector(".home2[inert]")) return;
      taking = true;
      void api.takeOpenRequest()
        .then(async slug => { if (slug) { stopPlayback(); await useStudio.getState().openProjectBySlug(slug); } })
        .catch(() => {}).finally(() => { taking = false; });
    });
    return () => { void unlisten.then(fn => fn()); };
  }, [stopPlayback]);

  const playFrom = useCallback(
    async (startSec: number) => {
      const store = useStudio.getState();
      if (!store.project?.edl) return;
      const total = store.project.edl.total_duration_sec ?? 36000;
      const clampedStart = Math.max(0, Math.min(total, startSec));
      // Já tocando: pula sem reiniciar o som (resposta imediata, como no Audition).
      if (usingNativeRef.current && store.isPlaying) {
        setPlayhead(clampedStart);
        seekRevision.current++;
        const moved = await api.nativeSeek(clampedStart).catch(() => false);
        if (moved) return;
      }
      const audioWindow = audioRef.current;
      const offset = clampedStart - windowStartRef.current;
      if (!usingNativeRef.current && store.isPlaying && audioWindow && !audioWindow.paused && offset >= 0 && offset < audioWindow.duration) {
        audioWindow.currentTime = offset;
        setPlayhead(clampedStart);
        return;
      }
      pendingPosition.current = null;
      const session = ++playSessionRef.current;

      stopTimersAndAudio();
      
      setPlayhead(clampedStart);
      setPlayingState(false, true);

      try {
        const res = await api.nativePlay(clampedStart);
        // Sessão velha: quem a trocou (pausa ou novo play) já cuida do player nativo.
        // Parar aqui podia cancelar o play mais novo.
        if (playSessionRef.current !== session) return;
        usingNativeRef.current = true;
        const pending = pendingPosition.current;
        pendingPosition.current = null;
        if(pending !== null && pending !== clampedStart) void api.nativeSeek(pending).catch(()=>{});
        setPreviewMetrics(res.integrated_lufs, res.true_peak_dbtp);
        setPlayingState(true, false);

        const startedAt = performance.now();
        let polling = false;
        const syncNativePos = async () => {
          if (playSessionRef.current !== session || polling) return;
          polling = true;
          try {
            const revision = seekRevision.current;
            const pos = await api.nativePosition();
            if (revision !== seekRevision.current) return;
            if (playSessionRef.current !== session) return;
            if (!scrubbingRef.current) setPlayhead(pos.position_sec);
            setLiveMeter({
              peakL: pos.peak_l ?? 0,
              peakR: pos.peak_r ?? 0,
              rmsL: pos.rms_l ?? 0,
              rmsR: pos.rms_r ?? 0,
              momentaryLufs: pos.momentary_lufs ?? null,
            });
            if (
              !pos.is_playing &&
              (performance.now() - startedAt > 300 || pos.position_sec >= total - 0.5)
            ) {
              usingNativeRef.current = false;
              if (pollIntervalRef.current !== null) {
                window.clearInterval(pollIntervalRef.current);
                pollIntervalRef.current = null;
              }
              resetLiveMeter();
              setPlayingState(false, false);
            }
          } catch {
            // ignora falha transitória de polling
          } finally {
            polling = false;
          }
        };

        pollIntervalRef.current = window.setInterval(syncNativePos, 16);
        return;
      } catch {
        if (playSessionRef.current !== session) return;
        if (usingNativeRef.current) {
          api.nativeStop().catch(() => {});
          usingNativeRef.current = false;
        }
      }

      // Fallback para WAV temporário caso o stream nativo falhe
      try {
        const res = await api.previewRender(clampedStart, 45);
        if (playSessionRef.current !== session) return;
        setPreviewMetrics(res.integrated_lufs, res.true_peak_dbtp);
        windowStartRef.current = res.start_sec;

        if (!isTauri() || !res.path) {
          setPlayingState(true, false);
          const t0 = performance.now();
          const tick = () => {
            if (playSessionRef.current !== session || !useStudio.getState().isPlaying) return;
            setPlayhead(Math.min(total, clampedStart + (performance.now() - t0) / 1000));
            rafRef.current = requestAnimationFrame(tick);
          };
          rafRef.current = requestAnimationFrame(tick);
          return;
        }

        const audio = audioRef.current ?? new Audio();
        audioRef.current = audio;
        audio.src = `${toAssetSrc(res.path)}?v=${Date.now()}`;
        audio.onended = () => {
          if (playSessionRef.current !== session) return;
          const nextStart = windowStartRef.current + res.duration_sec;
          const curTotal = useStudio.getState().project?.edl?.total_duration_sec ?? 36000;
          if (nextStart < curTotal - 1) {
            playFrom(nextStart);
          } else {
            stopPlayback();
          }
        };
        await audio.play();
        if (playSessionRef.current !== session) {
          audio.pause();
          audio.src = "";
          return;
        }
        setPlayingState(true, false);

        const tick = () => {
          if (playSessionRef.current !== session || !audioRef.current || audioRef.current.paused) return;
          setPlayhead(windowStartRef.current + audioRef.current.currentTime);
          rafRef.current = requestAnimationFrame(tick);
        };
        rafRef.current = requestAnimationFrame(tick);
      } catch {
        if (playSessionRef.current === session) {
          setPlayingState(false, false);
        }
      }
    },
    [resetLiveMeter, setLiveMeter, setPlayhead, setPlayingState, setPreviewMetrics, stopPlayback, stopTimersAndAudio]
  );

  /** Arrastar a agulha: começa a tocar no primeiro toque e segue a mão, como no Audition. */
  const scrubTo = useCallback((sec: number, phase: "start" | "move" | "end") => {
    const wasDragging=scrubbingRef.current;
    scrubbingRef.current = phase !== "end";
    const st = useStudio.getState();
    setPlayhead(sec);
    if (st.isPlaying && usingNativeRef.current) {
      const now = performance.now();
      if(phase==="end" && wasDragging && sec===lastSentPosition.current && now-lastScrubRef.current<35)return;
      if (phase === "move" && now - lastScrubRef.current < 4) return;
      lastSentPosition.current=sec;
      lastScrubRef.current = now;
      seekRevision.current++;
      void api.nativeSeek(sec).then(moved => { if (!moved && phase === "end") void playFrom(sec); }).catch(() => {});
      return;
    }
    if(st.isBufferingPreview){pendingPosition.current=sec;return}
    if(phase!=="end" && st.isPlaying)return;
    void playFrom(sec);
  }, [playFrom, setPlayhead]);

  const togglePlay = useCallback(() => {
    const st = useStudio.getState();
    // Carregando conta como tocando: o segundo clique pausa em vez de abrir outro som.
    if (st.isPlaying || st.isBufferingPreview) {
      stopPlayback();
    } else {
      playFrom(st.playheadSec);
    }
  }, [playFrom, stopPlayback]);

  // Atalhos de teclado DAW + macOS (Ctrl+, para Ajustes em qualquer tela)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if(document.querySelector('.encoder,dialog[open],.compose-page,.pv-ctx'))return;
      if(useStudio.getState().exportOpen && document.querySelector('.shipping[data-busy=true]'))return;
      if((useStudio.getState().exportOpen||useStudio.getState().settingsOpen)&&e.key!=='Escape')return;
      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setSettingsOpen(!useStudio.getState().settingsOpen);
        return;
      }

      if (e.key === "Escape") {
        const st = useStudio.getState();
        if (st.settingsOpen) {
          setSettingsOpen(false);
          return;
        }
        if (st.exportOpen) {stopPlayback();
          setExportOpen(false);
          return;
        }
      }

      const tag = (e.target as HTMLElement)?.tagName;
      // Um controle deslizante com foco (ex.: Ganho da Pista) não pode roubar o Espaço do play/pause.
      const isRange = tag === "INPUT" && (e.target as HTMLInputElement).type === "range";
      if ((tag === "INPUT" && !isRange) || tag === "TEXTAREA" || tag === "SELECT") return;
      const st = useStudio.getState();
      if (st.screen !== "workspace") return;
      if (st.editorView === "ambient") {
        // Espaço também toca/pausa o projeto quando o foco está fora do campo.
        if (e.code === "Space" && st.project?.edl && !e.repeat) {
          e.preventDefault();
          togglePlay();
          return;
        }
        if (e.ctrlKey && e.key.toLowerCase() === "e" && st.project?.edl) {
          e.preventDefault();
          setExportOpen(true);
        }
        return;
      }

      if (e.code === "Space") {
        e.preventDefault();
        togglePlay();
      } else if (!isRange && e.code === "Home") {
        e.preventDefault();
        playFrom(0);
      } else if (e.ctrlKey && e.key.toLowerCase() === "e") {
        e.preventDefault();
        setExportOpen(true);
      } else if (e.ctrlKey && e.key === "1") {
        e.preventDefault();
        setDockTab("chat");
      } else if (e.ctrlKey && e.key === "2") {
        e.preventDefault();
        setDockTab("inspector");
      } else if (e.ctrlKey && e.key === "3") {
        e.preventDefault();
        setDockTab("report");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [togglePlay, playFrom, setExportOpen, setDockTab, setSettingsOpen]);

  return (
    <>
      <DirectorProvider toggle={togglePlay} stop={stopPlayback}>{screen!=="workspace"?<Start/>:<Suspense fallback={<p>Preparando estúdio…</p>}><Desk home={()=>{stopPlayback();setScreen("home")}} toggle={togglePlay} stop={stopPlayback} seek={playFrom} scrub={scrubTo}/><ExportModal onJumpAndPlay={playFrom} stop={stopPlayback}/></Suspense>}</DirectorProvider>
      <SettingsModal /><Encoder/>

      {manualPrompt && screen==="workspace" && (
        <div className="modal-backdrop">
          <div className="modal-card" style={{ maxWidth: 640 }}>
            <strong style={{ fontSize: 15, fontWeight: 500, display: "block", marginBottom: 6 }}>
              Cérebro da criação via MCP
            </strong>
            <p style={{ color: "var(--text-secondary)", marginBottom: 12, lineHeight: 1.5 }}>
              Você escolheu um host MCP (Antigravity, Codex ou Claude Code) para decidir este vídeo. Copie o pedido abaixo e cole
              no chat dele: ele vai ler o projeto, decidir a direção e montar o áudio pelo estúdio. A timeline aparece aqui quando
              ele terminar.
            </p>
            <textarea
              className="input mono"
              rows={9}
              readOnly
              value={manualPrompt}
              style={{ fontSize: 12, marginBottom: 12 }}
            />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button
                type="button"
                className="btn"
                onClick={async () => {
                  await composeWithInternalEngine().catch(() => {});
                }}
                title="Não usar o host MCP agora: compor com o motor interno"
              >
                Compor com o motor interno
              </button>
              <button
                type="button"
                className="btn"
                onClick={() => {
                  navigator.clipboard?.writeText(manualPrompt);
                }}
              >
                Copiar pedido
              </button>
              <button type="button" className="btn btn-primary" onClick={() => setManualPrompt(null)}>
                Fechar
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

export default App;

