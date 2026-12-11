import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import type { DspChain, Edl, ImportAmbientWavResult, Segment, Track } from "../../ipc/types";
import {
  isAmbientWasmTab,
  useStudio,
  type AmbientWasmTab,
  type BrumaLeftTab,
} from "../../stores/studioStore";
import { RightDock } from "../ai-dock/RightDock";
import { AmbientTownStudio } from "../ambient/AmbientTownStudio";
import { XYPad } from "./RainControls";
import { EditControlBar } from "./EditControlBar";
import "./pvEdit.css";
import "../ambient/ambientTheme.css";
import { clamp, clock } from "./rainScoreModel";

const PLUVORA_TABS: { id: BrumaLeftTab; label: string }[] = [
  { id: "manual", label: "Manual" },
  { id: "diretor", label: "Diretor" },
  { id: "equipe", label: "Equipe" },
  { id: "relatorio", label: "Relatório" },
];

const WASM_TABS: { id: AmbientWasmTab; label: string; desc: string }[] = [
  { id: "samples", label: "Samples", desc: "Explore e pinte amostras orgânicas e loops na grade de 161 módulos WASM." },
  { id: "presets", label: "Presets", desc: "Carregue presets prontos de ambiência e personalize camadas ao vivo." },
  { id: "chains", label: "Chains", desc: "Combine cadeias de processamento e síntese generativa em tempo real." },
  { id: "effects", label: "Effects", desc: "Ajuste reverbs, delays, filtros e modulações diretamente nos módulos WASM." },
  { id: "visuals", label: "Visuals", desc: "Visualize a paisagem sonora ao vivo enquanto compõe seu loop ambiente." },
];

function distanceAt(points: NonNullable<DspChain["distance_automation"]>, time: number) {
  const next = points.findIndex(point => point.time_sec > time);
  if (next === 0) return points[0].distance;
  if (next < 0) return points.at(-1)?.distance ?? 0;
  const a = points[next - 1];
  const b = points[next];
  const w = (time - a.time_sec) / (b.time_sec - a.time_sec);
  return a.distance + (b.distance - a.distance) * .5 * (1 - Math.cos(Math.PI * w));
}

function IntervalAutomation({ segment, chain, onApply, onSeek }: {
  segment: Segment; chain: DspChain;
  onApply: (gain?: [number, number], distance?: [number, number]) => void;
  onSeek: (time: number) => void;
}) {
  const start = segment.timeline_start_sec;
  const end = segment.timeline_end_sec;
  const gain = segment.automation_points ?? [];
  const distance = chain.distance_automation ?? [];
  const [firstGain, setFirstGain] = useState(() => (gain[0]?.gain_db ?? 0).toFixed(1));
  const [lastGain, setLastGain] = useState(() => (gain.at(-1)?.gain_db ?? 0).toFixed(1));
  const [firstDistance, setFirstDistance] = useState(() => Math.round(100 * distanceAt(distance, start)).toString());
  const [lastDistance, setLastDistance] = useState(() => Math.round(100 * distanceAt(distance, end)).toString());
  return <details className="rain-interval-automation">
    <summary>Automação do intervalo · {clock(start)}–{clock(end)}</summary>
    {chain.tone_automation?.length ? <p className="rain-listen-note">Curva tonal do Designer ativa nesta faixa.</p> : null}
    <form onSubmit={event => {
      event.preventDefault();
      const gainChanged = Number(firstGain) !== Number((gain[0]?.gain_db ?? 0).toFixed(1))
        || Number(lastGain) !== Number((gain.at(-1)?.gain_db ?? 0).toFixed(1));
      const distanceChanged = Number(firstDistance) !== Math.round(100 * distanceAt(distance, start))
        || Number(lastDistance) !== Math.round(100 * distanceAt(distance, end));
      onApply(gainChanged ? [Number(firstGain), Number(lastGain)] : undefined,
        distanceChanged ? [Number(firstDistance) / 100, Number(lastDistance) / 100] : undefined);
    }}>
      <label>Ganho inicial (dB)<input type="number" min={-24} max={18} step={0.1} required value={firstGain} onChange={event => setFirstGain(event.target.value)} /></label>
      <label>Ganho final (dB)<input type="number" min={-24} max={18} step={0.1} required value={lastGain} onChange={event => setLastGain(event.target.value)} /></label>
      <label>Distância inicial (%)<input type="number" min={0} max={100} required value={firstDistance} onChange={event => setFirstDistance(event.target.value)} /></label>
      <label>Distância final (%)<input type="number" min={0} max={100} required value={lastDistance} onChange={event => setLastDistance(event.target.value)} /></label>
      <div><button type="button" onClick={() => onSeek(start)}>Ir ao início</button> <button type="submit">Aplicar automação</button></div>
    </form>
  </details>;
}

export type RainPlayback = {
  seekAndPlay: (seconds: number) => void;
  /** Arrastar a agulha ou a barra de progresso: toca e segue a posição. */
  scrub: (seconds: number, phase: "start" | "move" | "end") => void;
  stop: () => void;
  toggle: () => void;
};

const bands = [
  { label: "Mass", frequency: "low_hz", gain: "low_db", range: [50, 360], initial: 140 },
  { label: "Strength", frequency: "mid_hz", gain: "mid_db", range: [400, 4000], initial: 1200 },
  { label: "Presence", frequency: "high_hz", gain: "high_db", range: [4500, 16000], initial: 7500 },
] as const;

type Theme = "system" | "light" | "dark";

export function RainMixWorkspace({ playback, theme, title, ready, onHome, onBackToScene, onTheme, rainProjectDir, onAfterAmbientImport }: {
  playback: RainPlayback; theme: string; title?: string; ready: boolean;
  onHome?: () => void; onBackToScene: () => void; onTheme: (theme: Theme) => void;
  rainProjectDir?: string | null;
  onAfterAmbientImport?: (result: ImportAmbientWavResult) => Promise<void> | void;
}) {
  const {
    project, selectedTrackId, selectedSegmentId, selectItem, selectTrack, composing,
    leftTab, lastWasmTab, setLeftTab,
    setPlayhead, setExportOpen, undoEdl, redoEdl, newVariation, liveUpdateEdl, commitEdl, setHeadphoneMode,
    recentProjects, openProjectBySlug, variationBusy, setProjectLoop, addRequestedLayer,
  } = useStudio();
  const isWasmMode = isAmbientWasmTab(leftTab);
  // 7.3.1: as abas Samples…Visuals saíram da coluna; uma aba dessas guardada volta para o Diretor.
  useEffect(() => { if (isWasmMode) setLeftTab("diretor"); }, [isWasmMode, setLeftTab]);
  const [importNotice, setImportNotice] = useState<string | null>(null);
  // 7.3: Manual/Diretor/Equipe dentro do painel Samples do Ambient Town, e tela cheia do estúdio
  const [atPanel, setAtPanel] = useState<{ left: number; top: number; width: number; height: number } | null>(null);
  const [studioFull, setStudioFull] = useState(false);
  useEffect(() => {
    if (!studioFull) return;
    const onKey = (event: KeyboardEvent) => { if (event.key === "Escape") setStudioFull(false); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [studioFull]);
  const [error, setError] = useState("");
  const [drawerTab, setDrawerTab] = useState<"Chuva" | "Espectro" | "Automação">("Chuva");
  const [openingVersion, setOpeningVersion] = useState(false);
  const [savingLoop, setSavingLoop] = useState(false);
  const [layerOpen, setLayerOpen] = useState(false);
  const [layerBusy, setLayerBusy] = useState(false);
  const [layerName, setLayerName] = useState("");
  const [layerDescription, setLayerDescription] = useState("");
  const [layerError, setLayerError] = useState("");
  const layerDialog = useRef<HTMLDialogElement>(null);
  useLayoutEffect(() => {
    const dialog = layerDialog.current;
    if (layerOpen && dialog && !dialog.open) dialog.showModal();
    if (!layerOpen && dialog?.open) dialog.close();
  }, [layerOpen]);
  const auditionEnd = useRef<number | null>(null);
  const stop = playback.stop;
  useEffect(() => useStudio.subscribe((state, previous) => {
    if (state.project?.info.project_id !== previous.project?.info.project_id) auditionEnd.current = null;
    if (auditionEnd.current !== null && state.isPlaying && state.playheadSec >= auditionEnd.current) {
      auditionEnd.current = null;
      stop();
    }
  }), [stop]);
  const edl = project?.edl;
  const track = edl?.tracks.find(item => item.id === selectedTrackId) ?? edl?.tracks[0];
  const segment = track?.segments.find(item => item.segment_id === selectedSegmentId) ?? track?.segments[0];
  const dsp = track?.dsp_chain ?? {};
  const sourceName = (clipId: string) => project?.clips[clipId]?.filename ?? clipId;
  const distanceAtStart = dsp.distance_automation?.[0]?.distance ?? 0;
  const group = project?.info.variation_group ?? project?.info.project_id;
  const versions = [...new Map([...recentProjects, ...(project ? [project.info] : [])]
    .filter(item => (item.variation_group ?? item.project_id) === group)
    .map(item => [item.project_id, item])).values()]
    .sort((a, b) => (a.variation_number ?? 1) - (b.variation_number ?? 1));
  const seek = (time: number) => {
    const current = useStudio.getState();
    const next = clamp(time, 0, Math.max(0, (current.project?.edl?.total_duration_sec ?? 0) - .01));
    if (current.isPlaying) playback.seekAndPlay(next);
    else { if (current.isBufferingPreview) stop(); setPlayhead(next); }
  };
  const playAt = (time: number) => {
    auditionEnd.current = null;
    playback.seekAndPlay(time);
  };

  function execute(action: Promise<void>) {
    setError("");
    void action.catch(cause => setError(String(cause)));
  }

  function editTrack(change: (track: Track) => Track, commit: boolean) {
    const current = useStudio.getState().project?.edl;
    if (!current || !track || current.project_id !== edl?.project_id) return;
    const next: Edl = { ...current, tracks: current.tracks.map(item => item.id === track.id ? change(item) : item) };
    if (commit) execute(commitEdl(next));
    else liveUpdateEdl(next);
  }

  function editDsp(patch: (chain: DspChain) => DspChain, commit: boolean) {
    editTrack(item => ({ ...item, dsp_chain: { ...patch(item.dsp_chain ?? {}), bypass_all: false } }), commit);
  }

  async function switchVersion(slug: string) {
    setError("");
    setLayerOpen(false);
    setLayerName("");
    setLayerDescription("");
    setOpeningVersion(true);
    stop();
    try { await openProjectBySlug(slug); }
    catch (cause) { setError(String(cause)); }
    finally { setOpeningVersion(false); }
  }

  async function submitLayer() {
    setLayerError("");
    setLayerBusy(true);
    try {
      await addRequestedLayer(layerName.trim(), layerDescription.trim());
      setLayerName("");
      setLayerDescription("");
      setLayerOpen(false);
    } catch (cause) { setLayerError(String(cause)); }
    finally { setLayerBusy(false); }
  }

  const hasTimeline = Boolean(edl && track);

  const editTexture = ([width, level]: [number, number], commit: boolean) => editTrack(item => ({
    ...item,
    gain_db: -48 + 54 * level,
    dsp_chain: { ...item.dsp_chain, stereo_width: width * 2, stereo_enabled: true, bypass_all: false },
  }), commit);

  const editPerspective = ([ambience, distance]: [number, number], commit: boolean) => editDsp(chain => ({
    ...chain,
    reverb_mix: ambience,
    reverb_enabled: ambience > .002,
    distance_offset: distance - (chain.distance_automation?.[0]?.distance ?? 0),
    spatial_enabled: true,
  }), commit);

  const applyAutomation = (newGain?: [number, number], newDistance?: [number, number]) => {
    if (!edl || !segment || (!newGain && !newDistance)) return;
    const { timeline_start_sec: start, timeline_end_sec: end } = segment;
    editTrack(item => {
      const points = item.dsp_chain?.distance_automation ?? [];
      const before = start - Math.min(2, start);
      const after = Math.min(edl.total_duration_sec, end + 2);
      return {
        ...item,
        segments: newGain ? item.segments.map(clip => clip.segment_id === segment.segment_id ? {
          ...clip, automation_points: [{ time_sec: start, gain_db: newGain[0] }, { time_sec: end, gain_db: newGain[1] }],
        } : clip) : item.segments,
        dsp_chain: newDistance ? {
          ...item.dsp_chain, spatial_enabled: true, bypass_all: false,
          distance_automation: [
            ...points.filter(point => point.time_sec < before),
            ...(before < start ? [{ time_sec: before, distance: distanceAt(points, before) }] : []),
            { time_sec: start, distance: newDistance[0] },
            { time_sec: end, distance: newDistance[1] },
            ...(after > end ? [{ time_sec: after, distance: distanceAt(points, after) }] : []),
            ...points.filter(point => point.time_sec > after),
          ],
        } : item.dsp_chain,
      };
    }, true);
  };

  const setBand = (band: typeof bands[number], [tone, amount]: [number, number], commit: boolean) => {
    const { frequency, gain, range: [min, max] } = band;
    editDsp(chain => ({
      ...chain, eq_enabled: true,
      eq_3band: { ...chain.eq_3band, [frequency]: Math.round(min * (max / min) ** tone), [gain]: 12 * amount - 6 },
    }), commit);
  };
  const bandValue = (band: typeof bands[number]): [number, number] => {
    const hz = dsp.eq_3band?.[band.frequency] ?? band.initial;
    const db = dsp.eq_3band?.[band.gain] ?? 0;
    const [min, max] = band.range;
    return [clamp(Math.log(hz / min) / Math.log(max / min)), clamp((db + 6) / 12)];
  };
  const dbText = (db: number) => (db > 0 ? "+" : db < 0 ? "−" : "") + Math.abs(db).toFixed(1) + " dB";
  const busyAll = composing || variationBusy || openingVersion || layerBusy;
  const versionButtons = versions.map(version => <button key={version.project_id} type="button"
    aria-pressed={version.project_id === project?.info.project_id}
    disabled={openingVersion || layerBusy || savingLoop}
    onClick={() => { if (version.project_id !== project?.info.project_id) void switchVersion(version.slug); }}>
    Versão {version.variation_number ?? 1}
  </button>);
  const editor = track && edl ? (
          <section className="pv-drawer" aria-label="Edição da camada">
            <div className="pv-drawer-head">
              <div className="pv-seg" role="tablist" aria-label="Edição">
                {(["Chuva", "Espectro", "Automação"] as const).map(name => <button key={name} type="button" role="tab"
                  aria-selected={drawerTab === name} onClick={() => setDrawerTab(name)}>{name}</button>)}
              </div>
            </div>
            <div className="pv-drawer-body">
              {drawerTab === "Chuva" && <div className="pv-rain">
                <div className="pv-pads">
                  <XYPad title="Textura (XY)" x="Largura" y="Nível" value={[(dsp.stereo_width ?? 1) / 2, clamp((track.gain_db + 48) / 54)]}
                    onChange={pair => editTexture(pair, false)} onCommit={pair => editTexture(pair, true)} />
                  <XYPad title="Perspectiva (XY)" x="Ambiência" y="Distância" value={[dsp.reverb_mix ?? 0, clamp(distanceAtStart + (dsp.distance_offset ?? 0))]}
                    onChange={pair => editPerspective(pair, false)} onCommit={pair => editPerspective(pair, true)} />
                </div>
                <div className="pv-faders">
                  {bands.map(band => {
                    const value = bandValue(band);
                    const db = dsp.eq_3band?.[band.gain] ?? 0;
                    const commit = (event: { currentTarget: HTMLInputElement }) => setBand(band, [value[0], (+event.currentTarget.value + 6) / 12], true);
                    return <label key={band.label} className="pv-fader">
                      <strong>{band.label}</strong>
                      <output className="pv-mono">{dbText(db)}</output>
                      <span className="pv-fader-track">
                        <input type="range" min={-6} max={6} step={.1} value={db} aria-label={`${band.label} · ganho`}
                          style={{ "--pv-fill": `${(db + 6) / 12 * 100}%` } as CSSProperties}
                          onChange={event => setBand(band, [value[0], (+event.target.value + 6) / 12], false)}
                          onPointerUp={commit} onKeyUp={commit} onDoubleClick={() => setBand(band, [value[0], .5], true)} />
                      </span>
                    </label>;
                  })}
                </div>
              </div>}
              {drawerTab === "Espectro" && <div className="pv-spectrum">
                {bands.map(band => {
                  const hz = dsp.eq_3band?.[band.frequency] ?? band.initial;
                  const db = dsp.eq_3band?.[band.gain] ?? 0;
                  return <XYPad key={band.label} title={band.label} x="Frequência" y="Ganho" readout={hz + " Hz · " + dbText(db)}
                    value={bandValue(band)} onChange={pair => setBand(band, pair, false)} onCommit={pair => setBand(band, pair, true)} />;
                })}
              </div>}
              {drawerTab === "Automação" && (segment ? <IntervalAutomation key={edl.project_id + ":" + segment.segment_id + ":" + project?.edl_version}
                segment={segment} chain={dsp} onSeek={seek} onApply={applyAutomation} />
                : <p className="rain-listen-note">Selecione um clipe para automatizar.</p>)}
            </div>
          </section>
  ) : null;

  const currentVersion = versions.find(version => version.project_id === project?.info.project_id)?.variation_number ?? 1;
  const barTitle = hasTimeline ? (title || project?.info.title || "Projeto") : (title || "Ambient Studio v1.0.0");
  const barSubtitle = hasTimeline && edl
    ? `Versão ${currentVersion} · ${clock(edl.total_duration_sec)}`
    : isWasmMode
      ? "161 Módulos WASM"
      : "Nenhum projeto aberto";

  const activeWasmMeta = WASM_TABS.find((t) => t.id === (isWasmMode ? leftTab : lastWasmTab)) ?? WASM_TABS[0];

  const recordingHeader = hasTimeline && track && segment ? (
    <div className="pv-recording">
      <select value={segment.segment_id} aria-label="Gravação selecionada" title={sourceName(segment.source_clip_id)} onChange={event => {
        const clip = track.segments.find(item => item.segment_id === event.target.value);
        if (!clip) return;
        selectItem(track.id, clip.segment_id);
        if (useStudio.getState().isPlaying) playback.seekAndPlay(clip.timeline_start_sec);
        else setPlayhead(clip.timeline_start_sec);
      }}>
        {track.segments.map(clip => <option key={clip.segment_id} value={clip.segment_id}>
          {clock(clip.timeline_start_sec)} · {sourceName(clip.source_clip_id)}
        </option>)}
      </select>
      <small>{clock(segment.timeline_end_sec - segment.timeline_start_sec)}
        {segment.remix_mode === "SourceLoop" && ` · Loop ${clock(segment.source_start_sec)}–${clock(segment.source_end_sec)}`}
        {segment.remix_mode === "Texture_Weave" && ` · Remontagem de ${clock(segment.source_start_sec)}–${clock(segment.source_end_sec)}`}
      </small>
    </div>
  ) : undefined;

  const handleAfterImport = async (result: ImportAmbientWavResult) => {
    await onAfterAmbientImport?.(result);
    if (result.ok) {
      setImportNotice(result.message || `Camada "${result.layerName}" salva no projeto Bruma 10h.`);
    }
  };

  return <div
    className={"pv-edit pv-v7-studio is-ambient-mode" + (!hasTimeline ? " pv-empty" : "") + (studioFull ? " is-studio-full" : "")}
  >
    <EditControlBar title={barTitle} subtitle={barSubtitle}
      total={edl?.total_duration_sec ?? 0} busy={!ready || composing} hasProject={hasTimeline}
      onHome={onHome}
      onToggle={() => { auditionEnd.current = null; playback.toggle(); }}
      onSeek={seconds => { auditionEnd.current = null; seek(seconds); }}
      onExport={() => setExportOpen(true)} onUndo={() => execute(undoEdl())} onRedo={() => execute(redoEdl())}
      theme={theme as "system" | "light" | "dark"} onTheme={onTheme} onBackToScene={onBackToScene}
      onVariation={() => { stop(); execute(newVariation()); }} variationLabel={variationBusy ? "Gerando variação…" : "Gerar variação"}
      variationDisabled={busyAll || !hasTimeline} headphone={!!edl?.headphone_binaural} onHeadphone={() => execute(setHeadphoneMode(!edl?.headphone_binaural))}
      chapters={edl?.chapter_markers ?? []} loop={project?.info.loop_tail_seconds ?? 0} loopDisabled={savingLoop || openingVersion || !hasTimeline}
      onLoop={seconds => { setSavingLoop(true); execute(setProjectLoop(seconds || null).finally(() => setSavingLoop(false))); }}
      versions={versionButtons} />
    {error && <p className="rain-mix-error pv-error" role="alert">{error}</p>}
    <div className="pv-v7-body">
      <aside className="pv-v7-sidebar" aria-label="Painel Unificado Bruma v1.0.0">
        <div className="pv-v7-tabs">
          <div className="pv-v7-tab-group">
            <span className="pv-v7-group-label"><span>Bruma 10h</span><em>Nativo</em></span>
            <div className="pv-v7-tab-row is-pluvora" role="tablist" aria-label="Abas nativas do Bruma">
              {PLUVORA_TABS.map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  aria-selected={leftTab === tab.id}
                  className={"pv-v7-tab" + (leftTab === tab.id ? " is-active" : "")}
                  onClick={() => setLeftTab(tab.id)}
                >
                  {tab.label}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="pv-v7-sidebar-body">
          {!isWasmMode ? (
            <RightDock
              embeddedInSidebar
              onJumpAndPlay={playAt} onAuditionJoin={(start, end) => { auditionEnd.current = end; playback.seekAndPlay(start); }}
              editor={editor}
              header={recordingHeader}
            />
          ) : (
            <div className="pv-v7-wasm-panel">
              <div className="pv-v7-wasm-card">
                <div className="pv-v7-wasm-card-head">
                  <strong>{activeWasmMeta.label}</strong>
                  <span className="pv-v7-wasm-pill">161 WASM</span>
                </div>
                <p>{activeWasmMeta.desc}</p>
                <p>Use <strong>Enviar para Faixa do Bruma</strong> na barra superior do estúdio para salvar novos loops diretamente no projeto 10h.</p>
                <button
                  type="button"
                  className="pv-v7-wasm-back"
                  onClick={() => setLeftTab("manual")}
                >
                  Ajustar DSP em Manual
                </button>
              </div>

              {edl && edl.tracks.length > 0 && (
                <div className="pv-v7-wasm-card">
                  <div className="pv-v7-wasm-card-head">
                    <strong>Faixas do Projeto</strong>
                    <span className="pv-v7-wasm-pill">{edl.tracks.length} faixas</span>
                  </div>
                  <div className="pv-v7-wasm-tracks">
                    {edl.tracks.map((trk, idx) => (
                      <button
                        key={trk.id}
                        type="button"
                        className={"pv-v7-wasm-track-row" + (trk.id === selectedTrackId ? " is-selected" : "")}
                        onClick={() => {
                          selectTrack(trk.id);
                          setLeftTab("manual");
                        }}
                      >
                        <span className="pv-v7-wasm-track-num">{String(idx + 1).padStart(2, "0")}</span>
                        <span className="pv-v7-wasm-track-name" title={trk.name}>{trk.name}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
              {hasTimeline && (
                <button
                  type="button"
                  className="pv-v7-wasm-back"
                  disabled={busyAll || (edl?.tracks.length ?? 0) >= 16}
                  onClick={() => { setLayerError(""); setLayerOpen(true); }}
                >
                  + Nova camada IA (Bruma)
                </button>
              )}
            </div>
          )}
        </div>
      </aside>

      <div className="pv-v7-main">
        {importNotice && (
          <div className="pv-v7-import-banner" role="status">
            <span>{importNotice}</span>
            <button type="button" aria-label="Fechar aviso" onClick={() => setImportNotice(null)}>×</button>
          </div>
        )}
        <AmbientTownStudio
          active
          activeBrowserTab={isWasmMode ? leftTab : undefined}
          onStopNativePlayback={playback.stop}
          onNativePlay={atSec => playback.seekAndPlay(atSec)}
          onNewLayer={() => { setLayerError(""); setLayerOpen(true); }}
          onTogglePlay={() => { auditionEnd.current = null; playback.toggle(); }}
          busyText={composing ? "Criando o áudio do projeto…" : layerBusy ? "Montando a nova camada…" : variationBusy ? "Gerando nova variação…" : ""}
          onSeek={atSec => { if (useStudio.getState().isPlaying) playback.seekAndPlay(atSec); else setPlayhead(atSec); }}
          rainProjectDir={rainProjectDir}
          onAfterImport={handleAfterImport}
          fullScreen={studioFull}
          onFullScreen={setStudioFull}
          onBrumaPanel={(tab, rect) => { if (tab) setLeftTab(tab); setAtPanel(tab ? rect : null); }}
        />
        {atPanel && (
          <div className="pv-at-panel" role="region" aria-label="Painel do Bruma"
            style={{ left: atPanel.left, top: atPanel.top, width: atPanel.width, height: atPanel.height }}>
            <RightDock embeddedInSidebar onJumpAndPlay={playAt} onAuditionJoin={(start, end) => { auditionEnd.current = end; playback.seekAndPlay(start); }} editor={editor} header={recordingHeader} />
          </div>
        )}
      </div>
    </div>
    <dialog ref={layerDialog} className="rain-mix-layer-dialog" aria-labelledby="rain-layer-title"
      onKeyDown={event => event.stopPropagation()}
      onCancel={event => { event.preventDefault(); if (!layerBusy) setLayerOpen(false); }}>
      <form className="rain-mix-layer-form" onSubmit={event => { event.preventDefault(); if (!layerBusy) void submitLayer(); }}>
        <h3 id="rain-layer-title">Criar nova camada</h3>
        <label>Nome da camada <input required maxLength={80} value={layerName} placeholder="Ex.: Som de natureza"
          disabled={layerBusy} onChange={event => setLayerName(event.target.value)} /></label>
        <label>Descrição do áudio <textarea required maxLength={1200} rows={4} value={layerDescription}
          placeholder="Ex.: Som de natureza suave nos últimos 30 minutos" disabled={layerBusy}
          onChange={event => setLayerDescription(event.target.value)} /></label>
        {layerError && <p className="rain-mix-error" role="alert">{layerError}</p>}
        <div>
          <button type="button" disabled={layerBusy} onClick={() => setLayerOpen(false)}>Cancelar</button>
          <button type="submit" className="rain-primary" disabled={layerBusy || !layerName.trim() || !layerDescription.trim()}>
            {layerBusy ? "Montando camada…" : "Gerar camada"}
          </button>
        </div>
      </form>
    </dialog>
  </div>;
}
