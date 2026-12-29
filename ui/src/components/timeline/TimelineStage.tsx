import { toast, clearToastErrors } from "../../Toasts";
import { isTyping } from "../../deskKeys";
import { plural } from "../../text";
import { duplicateWithNotice } from "./duplicate";
import {TrackGain,TrackPan} from './TrackLevels'
import {useShallow} from "zustand/react/shallow"
import {createPortal} from "react-dom"
import { useMemo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { edlRevision, useStudio } from "../../stores/studioStore";
import type { DspChain, Edl, Segment, Track } from "../../ipc/types";
import { P } from "./multipista"
import "./multipista.css"
function Glyph({name}:{name:string}){return <svg className="ic" viewBox="0 0 24 24" aria-hidden="true">{P[name]?.map((d,i)=><path key={i} d={d}/>)}</svg>}
import { TimelineTrackScroll } from "./TimelineTrackScroll";
import { fmtClock, parseClock } from "./clock";
import { addPoint, clipEnvelope, clipGain, fadeGain, levelOf, movePoint, moveSection, rampGain, readEnvelope, removePoint, toggleCurve, trackEnvelope, valueAt, valueOf, writeEnvelope, type EnvelopeTarget, type Point } from "./envelope";
import { addMark, changeMark, deleteMark, deleteRange, fadeRange, gainRange, insertSilence, marksOf, moveTrack, nextMark, repeatRandom, rippleDelete, rippleTrim, slice, snapTargets, snapTime, swapMark, type Mark, type RandomRepeat } from "./timeRange";
import { MarkersPanel, RangeBar, ToolStrip } from "./TimelineTools";
import { setTools, useTools } from "./tools";
import { actionFor } from "../../shortcuts";
import { clipEnd, clipLength, contentEnd, continuousJoins, copyRange, coveredClips, duplicateTrack, frameTime, gainClip, groupLimits, linearClipFades, placeClip, placeGroup, repeatClip, splitClip, trimClip, trimLimits, withDuration } from "./clipEdits";

import { trackAccent } from "./trackPalette";
import { meanderDb } from "./meander";
import { ClipBadge } from "../ClipBadge";
import { localClipLabel } from "./clipNames";
import { TrackContextMenu, type TrackMenuAt } from "./TrackContextMenu";
import { api } from "../../ipc/api";
import "./timeline.css";

const LANE_H = 70;
const RULER_H = 54;
const MIN_VIEW_SPAN = 5;

function fmtMmSs(sec: number): string {
  const s = Math.max(0, Math.round(sec));
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

function fmtRuler(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return m === 0 ? `${h}h` : `${h}h${String(m).padStart(2, "0")}`;
}

function fmtHms(sec: number): string {
  const s = Math.max(0, Math.floor(sec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
) {
  const radius = Math.max(0, Math.min(r, w * 0.5, h * 0.5));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
  ctx.lineTo(x + radius, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
  ctx.lineTo(x, y + radius);
  ctx.quadraticCurveTo(x, y, x + radius, y);
  ctx.closePath();
}

/** Leva o ganho do clipe a `db` mantendo o desenho do volume. */
const setGain = (clip: Segment, db: number) => gainClip(clip, Math.max(-60, Math.min(12, db)) - clipGain(clip));

function getTrackFxBadges(dsp?: DspChain): string[] {
  if (!dsp) return [];
  if (dsp.bypass_all) return ["A/B Bypass"];
  const badges: string[] = [];
  const occOn = dsp.occlusion_enabled ?? (dsp.window_occlusion_pct ?? 0) > 0.5;
  if (occOn && (dsp.window_occlusion_pct ?? 0) > 0.5) badges.push("Vidro");
  const revOn = dsp.reverb_enabled ?? (dsp.reverb_mix ?? 0) > 0.005;
  if (revOn && (dsp.reverb_mix ?? 0) > 0.005) badges.push("Reverb");
  const panOn = dsp.autopan_enabled ?? (dsp.wind_autopan_depth ?? 0) > 0.005;
  if (panOn && (dsp.wind_autopan_depth ?? 0) > 0.005) badges.push("Auto-Pan");
  const warmOn = dsp.warmth_enabled ?? (dsp.tape_warmth_pct ?? 0) > 0.5;
  if (warmOn && (dsp.tape_warmth_pct ?? 0) > 0.5) badges.push("Warmth");
  const stOn = dsp.stereo_enabled ?? (dsp.stereo_width != null && Math.abs(dsp.stereo_width - 1) > 0.05);
  if (stOn && dsp.stereo_width != null && Math.abs(dsp.stereo_width - 1) > 0.05) badges.push("Estéreo");
  if (dsp.de_clicker_enabled) badges.push("De-Click");
  return badges;
}

/** Volume da curva na altura da onda, comprimido para caber na faixa. */
const waveFactor = (db: number) => Math.max(0.35, Math.min(1.35, Math.pow(10, db / 28)));

// Onda em escala de dB (como no Audition): gravação baixa continua visível em vez de virar linha reta.
const WAVE_FLOOR_DB = 54;
export function waveDisplay(linear: number): number {
  if (!(linear > 0)) return 0;
  return Math.max(0, Math.min(1, 1 + 20 * Math.log10(linear) / WAVE_FLOOR_DB));
}

function sampleClipPeak(
  peaks: number[],
  clipDurationSec: number,
  seg: Segment,
  timelineSec: number,
  dtPerPx: number
): number {
  const safeClipDur = Math.max(0.1, clipDurationSec);
  const s0 = Math.max(0, seg.source_start_sec);
  const s1 = Math.max(s0 + 0.1, seg.source_end_sec);
  const sliceDur = s1 - s0;
  const maxIdx = peaks.length - 1;

  const sampleAtSourceSec = (srcSec: number) => {
    const norm = Math.max(0, Math.min(1, srcSec / safeClipDur));
    const fIdx = norm * maxIdx;
    const i0 = Math.floor(fIdx);
    const i1 = Math.min(maxIdx, i0 + 1);
    const frac = fIdx - i0;
    return peaks[i0] * (1 - frac) + peaks[i1] * frac;
  };

  const mapTimelineToSource = (tSec: number) => {
    const rel = Math.max(0, tSec - seg.timeline_start_sec + (seg.playback_trim?.offset_sec ?? 0));
    if (seg.remix_mode === "OneShot_Event" || seg.remix_mode === "Direct") {
      return s0 + Math.min(sliceDur, rel);
    }
    const period = seg.remix_mode === "SourceLoop"
      ? sliceDur - Math.min(sliceDur * .4, Math.max(3, Math.min(6, seg.crossfade_ms / 1000)))
      : sliceDur;
    return s0 + (rel % period);
  };

  const bucketDur = safeClipDur / Math.max(1, peaks.length);
  if (dtPerPx <= bucketDur * 1.5) {
    return sampleAtSourceSec(mapTimelineToSource(timelineSec));
  }

  const subSamples = 4;
  let maxVal = 0;
  let sumVal = 0;
  for (let k = 0; k < subSamples; k++) {
    const t = timelineSec + (k / subSamples) * Math.min(dtPerPx, sliceDur * 0.95);
    const v = sampleAtSourceSec(mapTimelineToSource(t));
    if (v > maxVal) maxVal = v;
    sumVal += v;
  }
  return maxVal * 0.62 + (sumVal / subSamples) * 0.38;
}

type MinimapDragMode = "pan" | "resize-left" | "resize-right" | null;

interface Props {
  onSeekPlay: (sec: number) => void;
  /** Arrastar na régua com som (como no Audition). Sem ele, a régua só move a agulha. */
  onScrub?: (sec: number, phase: "start" | "move" | "end") => void;
  compact?: boolean;
  theme?: string;
  onAuditionJoin?: (start: number, end: number, repeat?: boolean) => void;
  expanded?: boolean;
  fitTracks?: boolean;
  onAddLayer?: () => void;
  addLayerDisabled?: boolean;
}

export function TimelineStage({ onSeekPlay, onScrub, compact = false, expanded = false, fitTracks = false, theme, onAuditionJoin, onAddLayer, addLayerDisabled }: Props) {

  const {
    project,
    overviews,
    selectedTrackId,
    selectedSegmentId,
    viewStartSec: storedStart,
    viewEndSec: storedEnd,
    playheadSec,
    selectItem,
    setViewport,
    setPlayhead,
    commitEdl,
    mergeTrackClips,
    sendChat,
    setDockTab,
  } = useStudio(useShallow(st=>({
    project:st.project,
    overviews:st.overviews,
    selectedTrackId:st.selectedTrackId,
    selectedSegmentId:st.selectedSegmentId,
    viewStartSec:st.viewStartSec,
    viewEndSec:st.viewEndSec,
    playheadSec:st.playheadSec,
    selectItem:st.selectItem,
    setViewport:st.setViewport,
    setPlayhead:st.setPlayhead,
    commitEdl:st.commitEdl,
    mergeTrackClips:st.mergeTrackClips,
    sendChat:st.sendChat,
    setDockTab:st.setDockTab
  })));
  const [act,setAct]=useState<{i:number;t:number;label:string;kind?:Mark["kind"]}>()
  const [menu, setMenu] = useState<TrackMenuAt | null>(null);
  const deleteTrack = (track: Track) => {
    if (!edl || track.role === "base_ambience" || !window.confirm(`Excluir a camada "${track.name}" deste projeto?`)) return;
    commitEdl({ ...edl, tracks: edl.tracks.filter(tr => tr.id !== track.id) }).catch(() => {});
  };
  const openMenu = (event: React.MouseEvent, track: Track | undefined, clip?: Segment, time?: number) => {
    event.preventDefault();
    if(track&&edl){setChosen(clip&&{project:edl.project_id,track:track.id,keys:[clip.segment_id]});setSel(null);selectItem(track.id,clip?.segment_id??null)}
    if (track && edl) setMenu({ x: event.clientX, y: event.clientY, track, number: edl.tracks.indexOf(track) + 1, clip, time,
      join: time === undefined ? undefined : continuousJoins(track.segments).find(j => time >= j.start && time <= j.end) });
  };

  const edl = project?.edl ?? null;
  const tools = useTools();
  useEffect(() => { setTools({ range: null, loop: false, envelope: null }); }, []);
  /** Prévia de um arrasto que muda a timeline (envelope, rampa, ganho, emenda). Só o fim entra no histórico. */
  const [draft, setDraft] = useState<Edl | null>(null);
  const gesture = useRef<{ x: number; y: number; moved?: boolean; move: (e: React.PointerEvent) => void; drop: (cancelled: boolean) => void } | null>(null);
  const draftRef = useRef<Edl | null>(null);
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null);
  const [rowDrag, setRowDrag] = useState<{ from: number; to: number; y: number; moved?: boolean } | null>(null);
  const [markDrag, setMarkDrag] = useState<{ key: string; time: number } | null>(null);
  const markMoved = useRef(false);
  const [ptNames, setPtNames] = useState<Record<string, string>>({});
  const filenames = [...new Set(Object.values(project?.clips ?? {}).map(clip => clip.filename))].sort().join("|");
  useEffect(() => {
    if (!filenames) return;
    let alive = true;
    api.translateClipNames(filenames.split("|")).then(names => { if (alive) setPtNames(old => ({ ...old, ...names })); }).catch(() => {});
    return () => { alive = false; };
  }, [filenames]);
  const [chosen, setChosen] = useState<{ project: string; track: string; keys: string[] }>();
  const pointerFrame = useRef<number | null>(null);
  useEffect(() => () => {
    if (pointerFrame.current !== null) cancelAnimationFrame(pointerFrame.current);
  }, []);
  const [mergeBusy, setMergeBusy] = useState(false);
  const setClipMessage = (message?: { text: string; error: boolean }) => message ? toast(message.text, message) : clearToastErrors();
  // Seleção retangular em várias faixas (6.11.36), Alt + arrastar copia e bordas aparam os clipes.
  const [sel, setSel] = useState<{ tracks: string[]; start: number; end: number; clips: string[] } | null>(null);
  const [marquee, setMarquee] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const [hoverMove, setHoverMove] = useState<"move" | "trim" | "line" | null>(null);
  /** Emenda sob o ponteiro. Ao sair ela fica com `on: false`, para o destaque sumir aos poucos. */
  const [hoverJoin, setHoverJoin] = useState<{ track: string; start: number; end: number; on: boolean }>();
  const [heard, setHeard] = useState(0);
  const boxRef = useRef<{ x: number; y: number; moved?: boolean } | null>(null);
  const [trim, setTrim] = useState<{ edge: "left" | "right"; ids: string[]; delta: number } | null>(null);
  const trimRef = useRef<{ edge: "left" | "right"; ids: string[]; x: number; lo: number; hi: number; delta: number; ripple: boolean; moved?: boolean } | null>(null);
  // Alt+arrastar um clipe: copia para a mesma camada ou outra; Ctrl+C / Ctrl+V entre camadas (6.11.38).
  const [group, setGroup] = useState<{ draft: Edl; ids: string[]; dt: number; dRow: number; copy: boolean } | null>(null);
  const groupRef = useRef<{ original: Edl; draft: Edl; copy:boolean; ids: string[]; x: number; row: number; lim: ReturnType<typeof groupLimits>; dt: number; dRow: number; moved?: boolean } | null>(null);
  const clipboardRef = useRef<{ row: number; seg: Segment }[]>([]);
  /** Início do intervalo copiado: colar mantém o silêncio antes do primeiro som. */
  const clipboardStart = useRef<number | undefined>(undefined);
  const [timecodeDraft, setTimecodeDraft] = useState<string | null>(null);
  const [durationOpen, setDurationOpen] = useState<{ left: number; top: number } | false>(false);
  const movedRef = useRef(false);
  const selectedTrack = edl?.tracks.find(track => track.id === selectedTrackId);
  const selectedClip = selectedTrack?.segments.find(clip => clip.segment_id === selectedSegmentId);
  const keys = chosen?.project === edl?.project_id && chosen?.track === selectedTrackId
    ? chosen?.keys.filter(key => selectedTrack?.segments.some(clip => clip.segment_id === key)) ?? [] : [];
  const baseEdl = useMemo(()=>group ? placeGroup(group.draft, group.ids, group.dt, group.dRow, false).edl : edl,[group,edl]);
  const drawingEdl = draft ?? (baseEdl && trim ? {
    ...baseEdl, tracks: baseEdl.tracks.map(track => ({
      ...track, segments: track.segments.map(clip => trim.ids.includes(clip.segment_id) ? trimClip(clip, trim.edge, trim.delta) : clip),
    })),
  } : baseEdl);
  const totalSec = edl?.total_duration_sec ?? project?.info.duration_sec ?? 36000;
  const minSpan = Math.min(MIN_VIEW_SPAN, totalSec);
  const viewSpan = Math.min(totalSec, Math.max(minSpan, storedEnd - storedStart));
  const viewStartSec = Math.max(0, Math.min(totalSec - viewSpan, storedStart));
  const viewEndSec = viewStartSec + viewSpan;
  const minimapRef = useRef<HTMLCanvasElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [drawingSize, setDrawingSize] = useState(0);
  const [laneViewport, setLaneViewport] = useState({ height: 0, top: 0 });
  const onLaneViewport = useCallback((next: { height: number; top: number }) => {
    setLaneViewport(old => old.height === next.height && old.top === next.top ? old : next);
  }, []);
  const roomyTimeline = window.innerWidth >= 1550 && window.innerHeight >= 920;
  const trackCount = edl?.tracks.length ?? 0;
  const minLaneHeight = compact ? 48 : 74;
  const normalLaneHeight = compact ? (roomyTimeline ? 112 : 100) : LANE_H;
  const baseLaneHeight = fitTracks && trackCount > 0 && laneViewport.height > RULER_H
    ? Math.max(minLaneHeight, Math.min(normalLaneHeight, Math.floor((laneViewport.height - RULER_H) / trackCount)))
    : normalLaneHeight;
  const [customLaneHeight, setLaneHeight] = useState<number | null>(null);
  const laneArea = Math.max(0, laneViewport.height - RULER_H);
  // "Ver todas" cabe mesmo com muitas camadas: abaixo do mínimo normal o cabeçalho mostra só o nome.
  const fitLaneHeight = trackCount > 0 && laneArea > 0 ? Math.max(22, Math.floor(laneArea / trackCount)) : baseLaneHeight;
  const lowestLaneHeight = Math.min(minLaneHeight, fitLaneHeight);
  // Até uma camada ocupar a área toda, como o zoom vertical do Audition.
  const maxLaneHeight = Math.max(baseLaneHeight, fitLaneHeight, laneArea, 220);
  const laneHeight = Math.min(maxLaneHeight, customLaneHeight ?? baseLaneHeight);
  const resizeLanes = (step: number) => setLaneHeight(Math.max(lowestLaneHeight, Math.min(maxLaneHeight, laneHeight + step)));
  // Altura de cada camada (6.11.35): fator sobre a altura geral, guardado por id da camada.
  const [laneScale, setLaneScale] = useState<Record<string, number>>(() => {
    try { return JSON.parse(localStorage.getItem("pluvora.laneScale") ?? "{}"); } catch { return {}; }
  });
  useEffect(() => { localStorage.setItem("pluvora.laneScale", JSON.stringify(laneScale)); }, [laneScale]);
  const laneKey = (id: string) => `${edl?.project_id}:${id}`;
  const laneScales = (edl?.tracks ?? []).map(t => laneScale[laneKey(t.id)] ?? 1);
  const laneHeights = laneScales.map(scale => Math.max(22, Math.round(laneHeight * scale)));
  const laneTops = laneHeights.reduce<number[]>((tops, h, i) => [...tops, tops[i] + h], [RULER_H]);
  const trackContentHeight = laneTops[laneHeights.length];
  const laneResize = useRef<{ id: string; y: number; h: number } | null>(null);

  useEffect(() => {
    const observer = new ResizeObserver(() => setDrawingSize(size => size + 1));
    if (canvasRef.current) observer.observe(canvasRef.current);
    if (minimapRef.current) observer.observe(minimapRef.current);
    const scheme = window.matchMedia("(prefers-color-scheme: light)");
    const redraw = () => setDrawingSize(size => size + 1);
    scheme.addEventListener("change", redraw);
    window.addEventListener("resize", redraw);
    return () => {
      observer.disconnect();
      scheme.removeEventListener("change", redraw);
      window.removeEventListener("resize", redraw);
    };
  }, []);

  const scrubbingRef = useRef(false);
  const didScrubRef = useRef(false);
  const [isScrubbing, setIsScrubbing] = useState(false);
  const [hoverRuler, setHoverRuler] = useState(false);

  // Interactive Minimap Pointer Events State
  const miniModeRef = useRef<MinimapDragMode>(null);
  const miniOriginRef = useRef({
    clientX: 0,
    startSec: 0,
    endSec: 0,
    grabOffsetSec: 0,
  });
  const [miniCursor, setMiniCursor] = useState<"grab" | "grabbing" | "ew-resize" | "pointer">("pointer");

  const secFromClientX = useCallback(
    (clientX: number): number => {
      const cvs = canvasRef.current;
      if (!cvs) return playheadSec;
      const rect = cvs.getBoundingClientRect();
      const x = Math.max(0, Math.min(rect.width, clientX - rect.left));
      const span = viewEndSec - viewStartSec;
      return Math.max(0, Math.min(totalSec, viewStartSec + (x / Math.max(1, rect.width)) * span));
    },
    [playheadSec, totalSec, viewEndSec, viewStartSec]
  );

  // Desenha Minimap Interativo 10h
  useEffect(() => {
    const cvs = minimapRef.current;
    if (!cvs) return;
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 10) return;
    const dpr = window.devicePixelRatio || 1;
    cvs.width = Math.floor(rect.width * dpr);
    cvs.height = Math.floor(rect.height * dpr);
    const ctx = cvs.getContext("2d");
    if (!ctx) return;
    ctx.scale(dpr, dpr);
    ctx.clearRect(0, 0, rect.width, rect.height);
    ctx.fillStyle = document.documentElement.dataset.mode==="light"?"#d8e4f1":"#101c2d";
    ctx.fillRect(0, 0, rect.width, rect.height);

    const tracks = drawingEdl?.tracks ?? [];
    const laneH = tracks.length > 0 ? (rect.height - 8) / tracks.length : rect.height;

    tracks.forEach((t, ti) => {

      const col = trackAccent(ti);
      ctx.fillStyle = col;
      ctx.globalAlpha = t.mute || (tracks.some(x=>x.solo)&&!t.solo) ? 0.12 : 0.78;
      const yBase = 4 + ti * laneH;
      for(const seg of t.segments){
        const x=seg.timeline_start_sec/totalSec*rect.width
        ctx.fillRect(x,yBase,Math.max(2,(clipEnd(seg)-seg.timeline_start_sec)/totalSec*rect.width),Math.max(1,laneH-.8))
      }
    });

    // Janela do Viewport + alças laterais de redimensionamento
    ctx.globalAlpha = 1;
    const vx0 = (viewStartSec / totalSec) * rect.width;
    const vx1 = (viewEndSec / totalSec) * rect.width;
    const vw = Math.max(14, vx1 - vx0);

    roundRectPath(ctx, vx0, 2, vw, rect.height - 4, 4);
    ctx.fillStyle = "rgba(255,255,255,0.09)";
    ctx.fill();
    ctx.strokeStyle = "#ffffff70";
    ctx.lineWidth = 1.4;
    ctx.stroke();

    // Grips esquerdo e direito
    ctx.fillStyle = "#96e2cf";
    roundRectPath(ctx, vx0 + 1, 6, 3, rect.height - 12, 1.5);
    ctx.fill();
    roundRectPath(ctx, vx0 + vw - 4, 6, 3, rect.height - 12, 1.5);
    ctx.fill();

  }, [edl, overviews, viewStartSec, viewEndSec, totalSec, drawingSize, theme]);

  // Desenha somente as faixas entre as bordas visíveis do painel.
  useLayoutEffect(() => {
    const cvs = canvasRef.current;
    if (!cvs) return;
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 10) return;
    const dpr = window.devicePixelRatio || 1;
    const width = Math.floor(rect.width * dpr);
    const height = Math.floor(rect.height * dpr);
    if (cvs.width !== width) cvs.width = width;
    if (cvs.height !== height) cvs.height = height;
    const ctx = cvs.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);

    const span = viewEndSec - viewStartSec;
    const toX = (sec: number) => ((sec - viewStartSec) / span) * rect.width;

    const style = getComputedStyle(cvs);
    const color = (token: string, fallback: string) => style.getPropertyValue(token).trim() || fallback;
    const laneBg = color("--timeline-lane", "#202424");
    const laneBgAlt = color("--timeline-lane-alt", "#1c201f");
    const gridColor = color("--timeline-grid", "#2a312f");
    const rulerBg = color("--timeline-ruler", "#1b1f1d");
    const labelColor = color("--timeline-label", "#9aa8a4");
    const stepSec = [1, 2, 5, 10, 15, 30, 60, 120, 300, 900, 1800, 3600, 7200]
      .find(step => step >= span / Math.max(2, rect.width / 69)) ?? 7200;

    ctx.fillStyle = laneBg;
    ctx.fillRect(0, RULER_H, rect.width, Math.max(0, rect.height - RULER_H));

    const curves = theme === "light" ? ["#7a5200", "#00607a", "#123c66", "#8a1f6b"] : ["#f9dc75", "#7fe3ff", "#ffffff", "#ff9ad5"];
    const scrollTop = laneViewport.top;
    const tracks = drawingEdl?.tracks ?? [];
    const anySolo = tracks.some(t=>t.solo);

    // 1. Fundos de faixa + grade vertical alinhada à régua (estética Ambient Town)
    tracks.forEach((trk, ti) => {
      const lh = laneHeights[ti] ?? laneHeight;
      const yTop = laneTops[ti] - scrollTop;
      if (yTop + lh <= RULER_H || yTop >= rect.height) return;
      const stroke = trackAccent(ti);
      ctx.fillStyle = ti % 2 === 1 ? laneBgAlt : laneBg;
      ctx.fillRect(0, yTop, rect.width, lh);
      ctx.fillStyle = trk.id === selectedTrackId ? stroke+"0c" : "#0000";
      ctx.fillRect(0, yTop, rect.width, lh);
    });

    // Grade vertical de tempo atrás dos clipes
    ctx.strokeStyle = gridColor;
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let t = Math.ceil(viewStartSec / stepSec) * stepSec; t <= viewEndSec; t += stepSec) {
      const gx = Math.round(toX(t)) + 0.5;
      ctx.moveTo(gx, RULER_H);
      ctx.lineTo(gx, rect.height);
    }
    ctx.stroke();

    tracks.forEach((trk, ti) => {
      const lh = laneHeights[ti] ?? laneHeight;
      const yTop = laneTops[ti] - scrollTop;
      if (yTop + lh <= RULER_H || yTop >= rect.height) return;
      const stroke = trackAccent(ti);
      const col = { stroke, fill: stroke + "26", border: stroke + "A8" };

      ctx.strokeStyle = gridColor;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, Math.round(yTop + lh) - 0.5);
      ctx.lineTo(rect.width, Math.round(yTop + lh) - 0.5);
      ctx.stroke();

      const ov = overviews.find((o) => o.track_id === trk.id);

      const joins = continuousJoins(trk.segments);
      const fades = linearClipFades(trk.segments, joins, totalSec);
      trk.segments.forEach((seg) => {
        if (clipEnd(seg) <= viewStartSec || seg.timeline_start_sec >= viewEndSec) return;
        const x0 = Math.max(0, toX(seg.timeline_start_sec));
        const x1 = Math.min(rect.width, toX(clipEnd(seg)));
        const w = Math.max(6, x1 - x0);
        const inset = 6;
        const clipY = yTop + inset;
        const clipH = lh - 2 * inset;
        const headerH = clipH >= 48 ? 14 : 0; // faixa do nome, sem fundo próprio
        const boxed = !!group?.ids.includes(seg.segment_id);
        const isSel = !trk.mute && (!anySolo || trk.solo) && (boxed || (!sel && (seg.segment_id === selectedSegmentId || (trk.id === selectedTrackId && keys.includes(seg.segment_id)))));

        ctx.save()
        ctx.beginPath()
        ctx.roundRect(x0,clipY,Math.max(1,w-1),clipH,Math.max(0,Math.min(10,w/3,clipH/3)))
        ctx.clip()
        ctx.strokeStyle=stroke+"bf";ctx.lineWidth=2;ctx.stroke();ctx.fillStyle=stroke+"28"
        ctx.fillRect(x0,clipY,w,clipH)
        if(isSel){ctx.fillStyle=stroke+'45';ctx.fillRect(x0,clipY,w,clipH)}
        const clip=project?.clips?.[seg.source_clip_id]
        const clipDur=clip?.duration_sec??Math.max(1,seg.source_end_sec)
        const channels=clip?.stereo ? clip.stereo : [clip?.peaks]
        const dtPerPx=span/Math.max(1,rect.width)
        ctx.globalAlpha=1

        ctx.fillStyle=theme==="light"?["#128135","#8530bc","#ae7100","#0075ad","#b21b56","#508200","#0659aa"][ti%7]:stroke
        ctx.globalAlpha=isSel?1:.94
        const center=clipY+clipH*.54
        const loudness=clipEnvelope(seg,"volume")
        for(let px=x0;px<x1;px+=2){
          const sec=viewStartSec+(px+1)*dtPerPx
          let peak=0
          for(const env of channels)peak=Math.max(peak,env?.length?sampleClipPeak(env,clipDur,seg,sec,2*dtPerPx):ov?.points[Math.floor(sec/totalSec*ov.points.length)]??0)
          const h=Math.max(.5,clipH*.36*Math.pow(waveDisplay(peak*waveFactor(valueAt(loudness,sec))),2.2))
          ctx.fillRect(Math.round(px),center-h,1,h*2)
        }
        ctx.globalAlpha=1
        const fade = fades.get(seg.segment_id);
        if (fade) {
          const top = clipY + headerH;
          const bottom = clipY + clipH - 3;
          for (const [start, end, entering] of [
            [fade.start, fade.start + fade.fadeIn, true],
            [fade.end - fade.fadeOut, fade.end, false],
          ] as const) {
            const left = Math.max(start, seg.timeline_start_sec, viewStartSec);
            const right = Math.min(end, clipEnd(seg), viewEndSec);
            if (right <= left || toX(right) - toX(left) < 2) continue;
            const y = (t: number) => top + (bottom - top) * (entering ? (end - t) : (t - start)) / (end - start);
            ctx.strokeStyle = "rgba(230, 239, 236, 0.78)";
            ctx.lineWidth = 1.3;
            ctx.beginPath();
            ctx.moveTo(toX(left), y(left));
            ctx.lineTo(toX(right), y(right));
            ctx.stroke();
          }
        }

        // Rampas ajustadas à mão, com a curva que o motor usa.
        for (const [length, bend, entering] of [[seg.edit?.fade_in_sec, seg.edit?.fade_in_curve, true], [seg.edit?.fade_out_sec, seg.edit?.fade_out_curve, false]] as const) {
          if (!length) continue;
          const top = clipY + headerH, bottom = clipY + clipH - 3;
          ctx.strokeStyle = curves[2]; ctx.lineWidth = 1.6; ctx.beginPath();
          for (let i = 0; i <= 24; i++) {
            const u = i / 24;
            ctx.lineTo(toX(entering ? seg.timeline_start_sec + u * length : clipEnd(seg) - u * length), bottom - (bottom - top) * rampGain(u, bend));
          }
          ctx.stroke();
        }

        // 5. Curvas sobre o clipe: volume (cheia), distância (tracejada, perto = alto) e respiração orgânica (onda).
        const curve = (level: (sec: number) => number, colour: string, dash: number[] = [], strong = isSel) => {
          ctx.strokeStyle = colour;
          ctx.globalAlpha = strong ? 1 : 0.5;
          ctx.lineWidth = strong ? 1.6 : 1.2;
          ctx.setLineDash(dash);
          ctx.beginPath();
          for (let px = x0; px <= x1 + 3; px += 3) ctx.lineTo(px, clipY + clipH - 8 - Math.max(0, Math.min(1, level(viewStartSec + px * dtPerPx))) * (clipH - headerH - 14));
          ctx.stroke();
          ctx.setLineDash([]);
          ctx.globalAlpha = 1;
        };
        const mode = tools.envelope;
        const shaped = (kind: "volume" | "pan") => mode?.scope === "clip" && mode.kind === kind;
        const oneSelected = isSel && !mode && keys.length <= 1 && lh >= 48;
        if (loudness.length || shaped("volume") || oneSelected) curve(sec => levelOf("volume", valueAt(loudness, sec)), curves[0], [], isSel || shaped("volume"));
        const side = clipEnvelope(seg, "pan");
        if (side.length || shaped("pan")) curve(sec => levelOf("pan", valueAt(side, sec)), curves[3], [], isSel || shaped("pan"));
        const far = trk.dsp_chain?.distance_automation?.map(p => ({ t: p.time_sec, v: 1 - p.distance }));
        if (far && far.length > 1) curve(sec => valueAt(far, sec), curves[1], [5, 4]);
        if (oneSelected && w > 24) {
          // Puxador do ganho: arraste a linha do volume para cima ou para baixo.
          const mid = (x0 + x1) / 2, y = clipY + clipH - 8 - levelOf("volume", valueAt(loudness, viewStartSec + mid * dtPerPx)) * (clipH - headerH - 14);
          ctx.fillStyle = curves[0]; ctx.beginPath(); ctx.roundRect(mid - 11, y - 3, 22, 6, 3); ctx.fill();
        }
        if (trk.meander && edl) {
          curve(sec => 0.5 + meanderDb(edl.project_id, trk.id, sec) / 6, curves[2]);
        }

        if(headerH && w>30){
          const name=clip?(ptNames[clip.filename]??localClipLabel(clip.filename)):trk.name
          const label=name+' '+(edl?.sample_rate??48000)+' '+(trk.segments.indexOf(seg)+1)
          ctx.font="600 10px Segoe UI"
          const cap=label.slice(0,Math.max(2,Math.floor((w-12)/5.2)))
          ctx.fillStyle='#050b13a6';ctx.beginPath();ctx.roundRect(x0+5,clipY+3,Math.min(w-9,ctx.measureText(cap).width+9),13,4);ctx.fill()
          ctx.fillStyle='#fff';ctx.fillText(cap,x0+9,clipY+13,w-16)
          if(isSel&&w>40){const grip=fadeGrips(seg,fades);for(const x of [Math.min(x1-20,Math.max(x0+9,toX(grip.in)-4)),Math.max(x0+20,Math.min(x1-18,toX(grip.out)-4))]){ctx.fillStyle=stroke;ctx.fillRect(x,clipY+15,8,8);ctx.strokeStyle='#fff';ctx.strokeRect(x,clipY+15,8,8)}}
        }
        if(isSel){ctx.strokeStyle=stroke;ctx.lineWidth=2;ctx.strokeRect(x0+1,clipY+1,w-2,clipH-2)}
        ctx.restore()
      });

      // Emenda: área da transição bem sutil e um losango no meio da faixa.
      for (const join of joins) {
        if (join.end < viewStartSec || join.start > viewEndSec) continue;
        const x = toX(join.start);
        const width = toX(join.end) - x;
        const inset = 6;
        ctx.fillStyle = col.stroke;
        ctx.globalAlpha = 0.05;
        ctx.fillRect(x, yTop + inset, Math.max(1, width), lh - 2 * inset);
        ctx.globalAlpha = 1;
        const cx = x + Math.max(0, width) / 2;
        const cy = yTop + lh / 2;
        const r = Math.max(3.5, Math.min(5.5, lh * .07));
        const selected = trk.segments.some(seg => seg.segment_id === selectedSegmentId && (seg.segment_id === join.incomingId || seg.segment_id === join.outgoingId));
        ctx.beginPath();
        const left=cx-Math.max(5,width/2), right=cx+Math.max(5,width/2);
        const half=width<12?5:lh/2-inset-2;
        const shape=trk.segments.find(seg=>seg.segment_id===join.incomingId)?.edit?.join_curve;
        for(const entering of [false,true])for(let i=0;i<=20;i++){
          const px=left+(right-left)*i/20, py=cy+half-2*half*fadeGain(shape,i/20,entering);
          if(i)ctx.lineTo(px,py);else ctx.moveTo(px,py);
        }
        ctx.strokeStyle=selected?"white":"#ffffff9c";
        ctx.lineWidth=1;
        ctx.stroke();
        if(!selected||width<30)continue;
        ctx.beginPath();
        ctx.moveTo(cx, cy - r); ctx.lineTo(cx + r, cy); ctx.lineTo(cx, cy + r); ctx.lineTo(cx - r, cy); ctx.closePath();
        ctx.fillStyle = selected ? stroke : rulerBg;
        ctx.fill();
        ctx.strokeStyle = selected ? "#FFFFFF" : col.stroke;
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }

      // Envelope em edição: linha da faixa inteira e os pontos, por cima dos clipes.
      const mode = tools.envelope;
      const lane = trackEnvelope(trk, mode?.scope === "track" ? mode.kind : "volume");
      if (mode?.scope === "track" || lane.length) {
        const kind = mode?.scope === "track" ? mode.kind : "volume";
        ctx.strokeStyle = curves[kind === "pan" ? 3 : 0]; ctx.globalAlpha = mode?.scope === "track" ? 1 : .55; ctx.lineWidth = 2;
        ctx.beginPath();
        for (let px = 0; px <= rect.width + 3; px += 3) ctx.lineTo(px, envelopeY(yTop, lh, levelOf(kind, valueAt(lane, viewStartSec + px * span / rect.width))));
        ctx.stroke(); ctx.globalAlpha = 1;
      }
      if (mode) for (const points of mode.scope === "track" ? [lane] : trk.segments.filter(seg => clipEnd(seg) > viewStartSec && seg.timeline_start_sec < viewEndSec).map(seg => clipEnvelope(seg, mode.kind)))
        for (const point of points) {
          if (point.t < viewStartSec || point.t > viewEndSec) continue;
          const px = toX(point.t), py = envelopeY(yTop, lh, levelOf(mode.kind, point.v));
          ctx.fillStyle = curves[mode.kind === "pan" ? 3 : 0]; ctx.strokeStyle = laneBg; ctx.lineWidth = 1.5;
          ctx.beginPath(); if (point.linear) ctx.rect(px - 4, py - 4, 8, 8); else ctx.arc(px, py, 4.5, 0, Math.PI * 2);
          ctx.fill(); ctx.stroke();
        }

      if (sel?.tracks.includes(trk.id)) {
        const left = toX(sel.start), w = toX(sel.end)-left;
        ctx.fillStyle = stroke+"5a";
        ctx.fillRect(left,yTop,w,lh);
        ctx.strokeStyle = stroke;
        ctx.strokeRect(left+.5,yTop+1,Math.max(1,w-1),lh-2);
      }
      // Attenuate the finished row, including labels, overlaps and selection.
      if(trk.mute || (anySolo&&!trk.solo)){
        ctx.save()
        ctx.globalCompositeOperation="destination-out"
        ctx.fillStyle="rgba(0,0,0,.78)"
        ctx.fillRect(0,yTop,rect.width,lh)
        ctx.restore()
      }
    });

    const bottom = laneTops[tracks.length]-scrollTop;
    ctx.fillStyle=laneBg;ctx.fillRect(0,bottom,rect.width,Math.max(0,rect.height-bottom))
    // A régua é pintada por último para ficar fixa sobre as faixas durante a rolagem.
    ctx.clearRect(0,0,rect.width,RULER_H);ctx.fillStyle = rulerBg;
    ctx.fillRect(0, 0, rect.width, RULER_H);
    ctx.fillStyle = labelColor;
    ctx.strokeStyle = gridColor;
    ctx.lineWidth = 1;
    ctx.font = "500 10.5px 'JetBrains Mono', 'SF Mono', Consolas, monospace";
    ctx.beginPath();
    ctx.moveTo(0, RULER_H - 0.5);
    ctx.lineTo(rect.width, RULER_H - 0.5);
    for (let t = Math.ceil(viewStartSec / stepSec) * stepSec; t <= viewEndSec; t += stepSec) {
      const x = Math.round(toX(t)) + 0.5;
      ctx.moveTo(x, 19);
      ctx.lineTo(x, RULER_H);
      if (x + 30 < rect.width) ctx.fillText(t===0?"0:00":span <= 600 ? fmtMmSs(t) : t%3600===0?(t/3600)+":00:00":fmtRuler(t), x + 4, 14);
      // Subdivisão intermediária sutil
      const midX = Math.round(toX(t + stepSec * 0.5)) + 0.5;
      if (midX > 0 && midX < rect.width) {
        ctx.moveTo(midX, 23);
        ctx.lineTo(midX, RULER_H);
      }
    }
    ctx.stroke();
  }, [drawingEdl, edl, overviews, viewStartSec, viewEndSec, selectedSegmentId, selectedTrackId, chosen, project?.clips, totalSec, compact, laneHeight, laneScale, sel, group, laneViewport, drawingSize, theme, tools.envelope]);

  /** Altura de um nível (0 a 1) na faixa: a mesma conta para desenhar e para o ponteiro. */
  function envelopeY(top: number, lh: number, level: number) {
    const head = lh - 12 >= 48 ? 14 : 0;
    return top + lh - 14 - level * (lh - 12 - head - 14);
  }
  const levelAt = (row: number, clientY: number) => {
    const lh = laneHeights[row], zero = envelopeY(laneTops[row], lh, 0), one = envelopeY(laneTops[row], lh, 1);
    return (zero - (clientY - canvasRef.current!.getBoundingClientRect().top + laneViewport.top)) / Math.max(1, zero - one);
  };
  const pxPerSec = () => (canvasRef.current?.clientWidth ?? 1) / Math.max(1e-9, viewSpan);
  /** Onde acabam a rampa de entrada e começa a de saída: as manuais ou as automáticas. */
  function fadeGrips(seg: Segment, fades: ReturnType<typeof linearClipFades>) {
    const auto = fades.get(seg.segment_id), start = seg.timeline_start_sec, end = clipEnd(seg);
    const lengthIn = seg.edit?.fade_in_sec ?? (auto?.start === start ? auto.fadeIn : 0), lengthOut = seg.edit?.fade_out_sec ?? (auto?.end === end ? auto.fadeOut : 0);
    return { in: start + lengthIn, out: end - lengthOut, lengthIn, lengthOut };
  }

  /** Ponto ou linha do envelope em edição, até 8 px do ponteiro. */
  function envelopeAt(clientX: number, clientY: number) {
    const mode = tools.envelope, hit = mode && clipAt(clientX, clientY);
    if (!mode || !hit || !edl || (mode.scope === "clip" && !hit.clip)) return null;
    const target: EnvelopeTarget = { track: hit.track.id, kind: mode.kind, ...(mode.scope === "clip" && { clip: hit.clip.segment_id }) };
    const row = edl.tracks.indexOf(hit.track), points = readEnvelope(edl, target), rect = canvasRef.current!.getBoundingClientRect();
    const y = clientY - rect.top + laneViewport.top, scale = pxPerSec();
    const lineY = (v: number) => envelopeY(laneTops[row], laneHeights[row], levelOf(mode.kind, v));
    let index = -1, best = 9;
    points.forEach((p, i) => { const d = Math.hypot((p.t - hit.time) * scale, lineY(p.v) - y); if (d < best) { best = d; index = i; } });
    const value = valueAt(points, hit.time);
    return index >= 0 || Math.abs(lineY(value) - y) < 8 ? { target, row, points, index, time: hit.time, value } : null;
  }
  const valueText = (kind: "volume" | "pan", v: number) => kind === "volume" ? `${v >= 0 ? "+" : "−"}${Math.abs(v).toFixed(1).replace(".", ",")} dB`
    : Math.abs(v) < .005 ? "Centro" : `${Math.round(Math.abs(v) * 100)}% ${v < 0 ? "esquerda" : "direita"}`;

  function preview(next: Edl | null) {
    draftRef.current = next;
    if (pointerFrame.current === null) pointerFrame.current = requestAnimationFrame(() => { pointerFrame.current = null; setDraft(draftRef.current); });
  }
  /** Começa um arrasto com prévia. `change` recebe o ponteiro e devolve a timeline nova. */
  function dragDraft(e: React.PointerEvent<HTMLCanvasElement>, change: (e: React.PointerEvent) => { edl: Edl; text: string }, now?: Edl) {
    const project = edl?.project_id, revision = edlRevision();
    draftRef.current = now ?? null;
    if (now) setDraft(now);
    movedRef.current = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    gesture.current = { x: e.clientX, y: e.clientY,
      move: ev => { const next = change(ev), rect = canvasRef.current!.getBoundingClientRect(); preview(next.edl); setTip({ x: ev.clientX - rect.left, y: ev.clientY - rect.top, text: next.text }); },
      drop: cancelled => {
        const next = draftRef.current;
        draftRef.current = null; setTip(null);
        if (pointerFrame.current !== null) { cancelAnimationFrame(pointerFrame.current); pointerFrame.current = null; }
        // A prévia sai junto com a gravação: sem piscar a versão antiga.
        const now = useStudio.getState().project?.edl;
        if (next && now && !cancelled) {
          if (now.project_id === project && edlRevision() === revision) commit({ ...now, tracks: next.tracks });
          else setClipMessage({ error: true, text: "A timeline mudou durante o arrasto. Repita o ajuste." });
        }
        setDraft(null);
      } };
  }
  function commit(next: Edl) {
    setClipMessage(undefined);
    void commitEdl(next).catch(cause => setClipMessage({ error: true, text: String(cause) }));
  }
  const tryEdit = (run: (current: Edl) => Edl) => {
    const current = useStudio.getState().project?.edl;
    if (current) try { commit(run(current)); } catch (cause) { setClipMessage({ error: true, text: cause instanceof Error ? cause.message : String(cause) }); }
  };
  const editClip = (id: string, change: (clip: Segment) => Segment, from: Edl) =>
    ({ ...from, tracks: from.tracks.map(track => track.segments.some(s => s.segment_id === id) ? { ...track, segments: track.segments.map(s => s.segment_id === id ? change(s) : s) } : track) });

  /** Encaixe no ponto mais próximo, se estiver ligado. Alt solto não interfere. */
  function snapped(t: number, skip: string[] = []) {
    if (!tools.snap || !edl) return t;
    const step = [1, 2, 5, 10, 15, 30, 60, 120, 300, 900, 1800, 3600, 7200].find(n => n >= viewSpan / Math.max(2, (canvasRef.current?.clientWidth ?? 1) / 69)) ?? 7200;
    return snapTime(t, snapTargets(edl, t, step, playheadSec, skip), tools.tolerance / pxPerSec());
  }

  /** Puxadores do clipe selecionado: rampas, linha de ganho e fim da emenda. */
  function gripAt(clientX: number, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect(), hit = clipAt(clientX, clientY);
    if (!rect || !hit?.clip || !edl || tools.envelope) return null;
    const row = edl.tracks.indexOf(hit.track), lh = laneHeights[row], x = clientX - rect.left, y = clientY - rect.top + laneViewport.top - laneTops[row];
    const toX = (t: number) => (t - viewStartSec) * pxPerSec(), clip = hit.clip;
    if (lh >= 60 && clip.segment_id === selectedSegmentId && keys.length <= 1 && !sel) {
      const x0 = Math.max(0, toX(clip.timeline_start_sec)), x1 = Math.min(rect.width, toX(clipEnd(clip)));
      if (x1 - x0 > 40) {
        const grip = fadeGrips(clip, linearClipFades(hit.track.segments, continuousJoins(hit.track.segments), totalSec));
        const left = Math.min(x1 - 20, Math.max(x0 + 9, toX(grip.in) - 4)) + 4, right = Math.max(x0 + 20, Math.min(x1 - 18, toX(grip.out) - 4)) + 4;
        if (Math.abs(y - 25) < 8 && Math.abs(x - left) < 9) return { kind: "fadeIn" as const, clip, row, grip };
        if (Math.abs(y - 25) < 8 && Math.abs(x - right) < 9) return { kind: "fadeOut" as const, clip, row, grip };
      }
      const line = envelopeY(0, lh, levelOf("volume", valueAt(clipEnvelope(clip, "volume"), hit.time)));
      if (Math.abs(y - line) < 5) return { kind: "gain" as const, clip, row };
    }
    // Metade de baixo: o fim da emenda. Em cima, a mesma linha é a borda do clipe que sai.
    const join = y > lh / 2 && continuousJoins(hit.track.segments).find(j => Math.abs(toX(j.end) - x) < 6 && toX(j.end) - toX(j.start) >= 14);
    const incoming = join && hit.track.segments.find(s => s.segment_id === join.incomingId);
    return join && incoming && join.start === incoming.timeline_start_sec ? { kind: "join" as const, clip: incoming, row, join } : null;
  }

  function beginGrip(e: React.PointerEvent<HTMLCanvasElement>, grip: NonNullable<ReturnType<typeof gripAt>>) {
    const from = edl!, x = e.clientX, y = e.clientY, scale = pxPerSec(), id = grip.clip.segment_id;
    if (grip.kind === "gain") {
      const start = levelAt(grip.row, y), before = clipGain(grip.clip);
      const at = valueAt(clipEnvelope(grip.clip, "volume"), secFromClientX(x));
      dragDraft(e, ev => {
        const db = Math.round((valueOf("volume", levelOf("volume", at) + levelAt(grip.row, ev.clientY) - start) - at) * 10) / 10;
        return { edl: editClip(id, clip => setGain(clip, before + db), from), text: "Ganho do clipe " + valueText("volume", Math.max(-60, Math.min(12, before + db))) };
      });
    } else if (grip.kind === "join") {
      dragDraft(e, ev => {
        const seconds = Math.max(.05, Math.min(1800, grip.join.end - grip.join.start + (ev.clientX - x) / scale));
        const next = editClip(id, clip => ({ ...clip, edit: { ...clip.edit, join_sec: seconds } }), from);
        const now = continuousJoins(next.tracks[grip.row].segments).find(j => j.incomingId === id);
        return { edl: next, text: "Emenda de " + fmtClock(now ? now.end - now.start : seconds) };
      });
    } else {
      const entering = grip.kind === "fadeIn", { grip: g, clip } = grip, room = clipEnd(clip) - clip.timeline_start_sec;
      const bend = (entering ? clip.edit?.fade_in_curve : clip.edit?.fade_out_curve) ?? 0, other = (entering ? clip.edit?.fade_out_sec : clip.edit?.fade_in_sec) ?? 0;
      dragDraft(e, ev => {
        const seconds = Math.max(0, Math.min(room - other, (entering ? g.lengthIn : g.lengthOut) + (ev.clientX - x) * (entering ? 1 : -1) / scale));
        const curve = Math.max(-1, Math.min(1, bend + (Math.abs(ev.clientY - y) < 6 ? 0 : (ev.clientY - y) / 60)));
        const edit = entering ? { fade_in_sec: seconds, fade_in_curve: curve } : { fade_out_sec: seconds, fade_out_curve: curve };
        return { edl: editClip(id, c => ({ ...c, edit: { ...c.edit, ...edit } }), from),
          text: `Fade ${entering ? "in" : "out"} de ${fmtClock(seconds)} · ${Math.abs(curve) < .05 ? "reto" : curve > 0 ? "começa devagar" : "começa rápido"}` };
      });
    }
  }

  function beginEnvelope(e: React.PointerEvent<HTMLCanvasElement>, hit: NonNullable<ReturnType<typeof envelopeAt>>) {
    const from = edl!, { target, row, kind } = { ...hit, kind: hit.target.kind };
    const write = (points: Point[]) => writeEnvelope(from, target, points);
    if (hit.index >= 0 && e.altKey) { movedRef.current = true; commit(write(removePoint(hit.points, hit.index))); return; }
    if (e.altKey) return;
    if (hit.index < 0 && e.shiftKey && hit.points.length) {
      const start = levelAt(row, e.clientY);
      dragDraft(e, ev => {
        const v = valueOf(kind, levelOf(kind, hit.value) + (levelAt(row, ev.clientY) - start));
        return { edl: write(moveSection(hit.points, kind, hit.time, v - hit.value)), text: valueText(kind, v) };
      });
      return;
    }
    const { points, index } = hit.index >= 0 ? hit : addPoint(hit.points, kind, hit.time, hit.value);
    const clip = target.clip && from.tracks[row].segments.find(s => s.segment_id === target.clip);
    dragDraft(e, ev => {
      const next = movePoint(points, kind, index, secFromClientX(ev.clientX), Math.round(valueOf(kind, levelAt(row, ev.clientY)) * 100) / 100, clip ? clipEnd(clip) : totalSec);
      return { edl: write(next), text: `${valueText(kind, next[index].v)} · ${fmtClock(next[index].t)}` };
    }, hit.index < 0 ? write(points) : undefined);
  }

  /** Arrasta um intervalo de tempo: na régua vale para tudo; sobre as faixas, para as que o ponteiro cobrir. */
  function beginRange(e: React.PointerEvent<HTMLCanvasElement>, rows: boolean) {
    const from = snapped(secFromClientX(e.clientX)), row = rows ? rowAt(e.clientY) : -1;
    const old = tools.range;
    movedRef.current = false;
    e.currentTarget.setPointerCapture(e.pointerId);
    gesture.current = { x: e.clientX, y: e.clientY,
      move: ev => {
        const to = snapped(secFromClientX(ev.clientX)), last = rows ? rowAt(ev.clientY) : -1;
        const picked = edl!.tracks.slice(Math.min(row, last), Math.max(row, last) + 1).map(t => t.id);
        movedRef.current = true;
        if (Math.abs(to - from) < .05) return;
        setSel(null);
        setTools({ range: { start: Math.min(from, to), end: Math.max(from, to), tracks: rows && picked.length < trackCount ? picked : undefined } });
      },
      drop: cancelled => {
        if (cancelled) { setTools({ range: old }); return; }
        if (gesture.current?.moved || rows) return;
        // Clique simples na régua: só leva a agulha.
        didScrubRef.current = true;
        goTo(from);
      } };
  }
  const rowAt = (clientY: number) => {
    const y = clientY - canvasRef.current!.getBoundingClientRect().top + laneViewport.top, row = laneTops.findIndex((top, i) => i < trackCount && y >= top && y < laneTops[i + 1]);
    return row < 0 ? y < laneTops[0] ? 0 : trackCount - 1 : row;
  };
  const goTo = (sec: number) => { setPlayhead(sec); if (useStudio.getState().isPlaying) onScrub?.(sec, "end"); };

  const overflow = (cut: number) => { if (cut) toast(`${plural(cut, "clipe passou", "clipes passaram")} do fim da sessão e ${cut === 1 ? "foi cortado" : "foram cortados"}. Ctrl+Z desfaz.`, { ms: 8000 }); };
  function removeRange(ripple: boolean) {
    const range = tools.range;
    if (!range) return;
    tryEdit(current => deleteRange(current, range, ripple));
    if (ripple) { goTo(range.start); toast(range.tracks ? "Trecho apagado. As faixas escolhidas andaram para trás." : "Trecho apagado. Tudo o que vinha depois andou; sobrou espaço no fim da sessão."); }
    setTools({ range: null, loop: false }); setChosen(undefined); selectItem(selectedTrackId, null);
  }
  function copyRangeClips() {
    const range = tools.range;
    if (!edl || !range) return;
    clipboardRef.current = edl.tracks.flatMap((track, row) => range.tracks && !range.tracks.includes(track.id) ? []
      : track.segments.flatMap(clip => { const seg = slice(clip, range.start, range.end, edl.sample_rate); return seg ? [{ row, seg }] : []; }));
    clipboardStart.current = range.start;
    setClipMessage(clipboardRef.current.length ? { error: false, text: `Intervalo de ${fmtClock(range.end - range.start)} copiado. Posicione a agulha e cole.` } : { error: true, text: "Não há som neste intervalo." });
  }
  const markAt = (time: number) => tryEdit(current => addMark(current, time));
  const dropMark = (mark: Mark) => tryEdit(current => deleteMark(current, mark));
  const editMark = (mark: Mark, change: { time?: number; label?: string }) => tryEdit(current => changeMark(current, mark, change));
  /** Arrastar um ato ou marcador na régua; o clique e o duplo clique continuam valendo. */
  const markGrip = (mark: Mark) => {
    const key = mark.kind + mark.index;
    return {
      onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
        if (e.button !== 0) return;
        markMoved.current = false;
        if (mark.kind === "act" && mark.index === 0) return;
        const x = e.clientX, el = e.currentTarget;
        el.setPointerCapture(e.pointerId);
        let time = mark.time;
        const move = (ev: PointerEvent) => {
          if (!markMoved.current && Math.abs(ev.clientX - x) < 4) return;
          markMoved.current = true;
          time = Math.max(0, snapped(mark.time + (ev.clientX - x) / pxPerSec()));
          setMarkDrag({ key, time });
        };
        const end = (ev: PointerEvent) => {
          el.removeEventListener("pointermove", move); el.removeEventListener("pointerup", end); el.removeEventListener("pointercancel", end);
          setMarkDrag(null);
          if (markMoved.current && ev.type === "pointerup") editMark(mark, { time });
        };
        el.addEventListener("pointermove", move); el.addEventListener("pointerup", end); el.addEventListener("pointercancel", end);
      },
      onClick: () => { if (!markMoved.current) goTo(mark.time); },
      onDoubleClick: () => setAct({ i: mark.index, t: mark.time, label: mark.label, kind: mark.kind }),
      onKeyDown: (e: React.KeyboardEvent) => {
        if (e.key === "Enter") setAct({ i: mark.index, t: mark.time, label: mark.label, kind: mark.kind });
        if (e.key === "Delete") { e.stopPropagation(); dropMark(mark); }
      },
    };
  };

  function clipAt(clientX: number, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || !edl || clientY - rect.top < RULER_H) return null;
    const time = secFromClientX(clientX);
    const y = clientY - rect.top + laneViewport.top;
    const track = edl.tracks[laneTops.findIndex((top, i) => i < laneHeights.length && y >= top && y < laneTops[i + 1])];
    if (!track) return null;
    // Um trovão ocupa 1 pixel numa sessão de 10 h: sem clipe sob o ponteiro, vale o mais próximo até 5 px.
    const reach = 5 * (viewEndSec - viewStartSec) / Math.max(1, rect.width);
    const away = (s: Segment) => Math.max(0, s.timeline_start_sec - time, time - s.timeline_end_sec);
    const clip = track.segments.filter(s => away(s) <= reach)
      .sort((a, b) => away(a) - away(b) || b.timeline_start_sec - a.timeline_start_sec)[0];
    return { track, clip, time };
  }

  /** Borda de clipe a até 7 px do ponteiro: arrastar ali apara o clipe. */
  function edgeAt(clientX: number, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || !edl || clientY - rect.top < RULER_H) return null;
    const y = clientY - rect.top + laneViewport.top;
    const track = edl.tracks[laneTops.findIndex((top, i) => i < laneHeights.length && y >= top && y < laneTops[i + 1])];
    if (!track) return null;
    const x = clientX - rect.left;
    const px = (t: number) => (t - viewStartSec) / Math.max(1e-9, viewEndSec - viewStartSec) * rect.width;
    let best: { seg: Segment; edge: "left" | "right" } | null = null;
    let dist = 7;
    for (const seg of track.segments) {
      if (seg.remix_mode === "OneShot_Event") continue;
      for (const [edge, t] of [["left", seg.timeline_start_sec], ["right", seg.timeline_end_sec]] as const) {
        const d = Math.abs(px(t) - x);
        if (d < dist) { dist = d; best = { seg, edge }; }
      }
    }
    return best;
  }

  /** Uma edição em várias faixas vira um só passo de desfazer. */
  function editTracks(update: (track: Track, current: Edl) => Segment[] | null) {
    const current = useStudio.getState().project?.edl;
    if (!current || current.project_id !== edl?.project_id) return;
    setClipMessage(undefined);
    try {
      const tracks = current.tracks.map(track => {
        const next = update(track, current);
        return next ? { ...track, segments: next.sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) } : track;
      });
      void commitEdl({ ...current, tracks }).catch(cause => setClipMessage({ text: String(cause), error: true }));
    } catch (cause) {
      setClipMessage({ text: cause instanceof Error ? cause.message : String(cause), error: true });
    }
  }

  function setDuration(seconds: number) {
    const current = useStudio.getState().project?.edl;
    if (!current || !(seconds >= 1)) return;
    setDurationOpen(false);
    setSel(null);
    void commitEdl(withDuration(current, seconds)).catch(cause => setClipMessage({ text: String(cause), error: true }));
  }

  function editClips(trackId: string, update: (track: Track, current: Edl) => Segment[]) {
    editTracks((track,current)=>track.id===trackId?update(track,current):null);
  }

  function clearSelection(){
    setTools({range:null});setSel(null);setChosen(undefined);selectItem(selectedTrackId,null)
  }
  function selectClip(track:string,id:string){
    if(!edl)return
    setSel(null);setChosen({project:edl.project_id,track,keys:[id]});selectItem(track,id)
  }
  function nudge(seconds:number){
    if(!edl||!keys.length)return
    const limits=groupLimits(edl,keys)
    const delta=frameTime(Math.max(limits.dtLo,Math.min(limits.dtHi,seconds)),edl.sample_rate)
    if(!delta)return
    const next=placeGroup(edl,keys,delta,0,false).edl
    void commitEdl(next).catch(cause=>setClipMessage({error:true,text:String(cause)}))
    setSel(null)
  }

  async function mergeSelection() {
    if (!selectedTrack || mergeBusy || !edl) return;
    setClipMessage(undefined);
    setMergeBusy(true);
    try {
      const merged = await mergeTrackClips(selectedTrack.id, keys.length > 1 ? keys : []);
      setChosen({ project: edl.project_id, track: selectedTrack.id, keys: [merged] });
      setClipMessage({ text: "Clipe mesclado em WAV de 32 bits.", error: false });
    } catch (cause) {
      setClipMessage({ text: String(cause), error: true });
    } finally {
      setMergeBusy(false);
    }
  }

  function splitSelection() {
    if (!selectedTrack || !selectedClip) return;
    editClips(selectedTrack.id, (track, current) => {
      const contains = (item: Segment) => playheadSec > item.timeline_start_sec && playheadSec < clipEnd(item);
      const clip = track.segments.find(item => item.segment_id === selectedClip.segment_id && contains(item));
      if (!clip) throw new Error("Posicione o cursor dentro do clipe selecionado.");
      const [left, right] = splitClip(clip, playheadSec, current.sample_rate);
      selectClip(track.id,right.segment_id);
      return track.segments.flatMap(item => item.segment_id === clip.segment_id ? [left, right] : [item]);
    });
  }

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (event.defaultPrevented || mergeBusy || !edl || document.querySelector('dialog[open],.encoder,.pv-ctx,[popover]:popover-open')) return;
      const target = event.target;
      if (isTyping(target)) return;
      const state = useStudio.getState();
      if (state.settingsOpen || state.exportOpen || state.variationBusy) return;
      const action = actionFor(event);
      if (!action) return;
      const ids = sel?.clips ?? keys, repeats = action.startsWith("zoom");
      const run: Partial<Record<typeof action, () => void>> = {
        deselect: () => { clearSelection(); setDurationOpen(false); setClipMessage(undefined); },
        nudgeLeft: () => keys.length ? nudge(-1) : goTo(nextMark(edl, state.playheadSec, -1)), nudgeRight: () => keys.length ? nudge(1) : goTo(nextMark(edl, state.playheadSec, 1)),
        nudgeLeftFine: () => nudge(-.1), nudgeRightFine: () => nudge(.1),
        delete: () => { if (tools.range) removeRange(tools.ripple); else if (ids.length) removeClips(ids, tools.ripple); },
        rippleDelete: () => { if (tools.range) removeRange(true); else if (ids.length) removeClips(ids, true); },
        copy: () => { if (tools.range) copyRangeClips(); else if (ids.length) copyClips(ids); },
        cut: () => { if (tools.range) { copyRangeClips(); removeRange(tools.ripple); } else if (ids.length) { copyClips(ids); removeClips(ids, tools.ripple); } },
        paste: () => { if (clipboardRef.current.length) pasteClips(state.playheadSec, clipboardStart.current === undefined ? selectedTrackId : null); },
        duplicate: duplicateSelection, split: splitSelection,
        undo: () => void state.undoEdl().catch(cause => setClipMessage({ text: String(cause), error: true })),
        redo: () => void state.redoEdl().catch(cause => setClipMessage({ text: String(cause), error: true })),
        selectAll: () => { setTools({ range: null }); setChosen(undefined); setSel({ tracks: edl.tracks.map(t => t.id), start: 0, end: totalSec, clips: edl.tracks.flatMap(t => t.segments.map(s => s.segment_id)) }); },
        marker: () => markAt(state.playheadSec),
        tool: () => setTools({ tool: tools.tool === "move" ? "time" : "move" }),
        snap: () => { setTools({ snap: !tools.snap }); toast(tools.snap ? "Encaixe desligado." : "Encaixe ligado."); },
        zoomIn: () => zoom(.5), zoomOut: () => zoom(2),
      };
      if (!run[action]) return;
      event.preventDefault();
      if (!event.repeat || repeats) run[action]!();
    };
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  });

  /** Copia os clipes (retângulo, clique ou menu) para colar depois. */
  function copyClips(ids: string[]) {
    if (!edl) return;
    clipboardStart.current = undefined;
    clipboardRef.current = edl.tracks.flatMap((track, row) => track.segments.filter(seg => ids.includes(seg.segment_id)).map(seg => ({ row, seg })));
    setClipMessage({ text: `${plural(ids.length, "clipe copiado", "clipes copiados")}. Escolha a camada, posicione o cursor e Ctrl+V.`, error: false });
  }

  function removeClips(ids: string[], ripple = false) {
    tryEdit(current => ripple ? rippleDelete(current, ids) : { ...current, tracks: current.tracks.map(track => ({ ...track, segments: track.segments.filter(seg => !ids.includes(seg.segment_id)) })) });
    clearSelection();
  }

  /** Cola em `at`, a partir da camada escolhida; várias camadas mantêm a distância entre elas. */
  function pasteClips(at: number, trackId: string | null) {
    const items = clipboardRef.current;
    if (!edl || !items.length) return;
    const first = clipboardStart.current ?? Math.min(...items.map(item => item.seg.timeline_start_sec));
    const top = Math.min(...items.map(item => item.row)), bottom = Math.max(...items.map(item => item.row));
    if (bottom - top >= edl.tracks.length) { setClipMessage({ error: true, text: "A seleção não cabe na sessão." }); return; }
    const chosenRow = edl.tracks.findIndex(track => track.id === trackId);
    const dRow = Math.max(-top, Math.min(edl.tracks.length - 1 - bottom, (chosenRow < 0 ? top : chosenRow) - top));
    const dt = frameTime(Math.max(0, Math.min(edl.total_duration_sec - 1, at)) - first, edl.sample_rate);
    // A sessão pode ter mudado depois do Ctrl+C: a colagem usa os clipes guardados.
    const source: Edl = { ...edl, tracks: edl.tracks.map((track, row) => ({ ...track, segments: items.filter(item => item.row === row).map(item => item.seg) })) };
    const placed = placeGroup(source, items.map(item => item.seg.segment_id), dt, dRow, false).edl;
    const pasted = placed.tracks.map(track => track.segments.map(seg => ({ ...seg, segment_id: `seg_${crypto.randomUUID().replaceAll("-", "")}` })));
    commitCopy({ ...edl, tracks: edl.tracks.map((track, row) => pasted[row].length
      ? { ...track, segments: [...track.segments, ...pasted[row]].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) } : track) },
      pasted.flat().map(seg => seg.segment_id));
  }

  /** Salva uma edição que criou clipes e deixa as cópias selecionadas. */
  function commitCopy(next: Edl, ids: string[]) {
    setClipMessage(undefined);
    void commitEdl(next).catch(cause => setClipMessage({ text: String(cause), error: true }));
    setSel(null);
    const covered = coveredClips(next, ids);
    if (covered) toast(`Atenção: ficou por cima de ${plural(covered, "clipe", "clipes")} na camada. Ctrl+Z desfaz.`, { ms: 8000 });
    const track = next.tracks.find(track => track.segments.some(seg => ids.includes(seg.segment_id)));
    if (!track) return;
    const mine = track.segments.map(seg => seg.segment_id).filter(id => ids.includes(id));
    setChosen({ project: next.project_id, track: track.id, keys: mine });
    selectItem(track.id, mine[0]);
  }

  function repeatSelection(trackId: string, clipId: string, copies: number, gapSec: number) {
    const current = useStudio.getState().project?.edl;
    if (!current) return;
    const { edl: next, ids } = repeatClip(current, trackId, clipId, copies, gapSec);
    commitCopy(next, ids);
    setClipMessage({ text: ids[0] === clipId ? "Clipe estendido até o fim da sessão." : `${ids.length} ${ids.length === 1 ? "cópia adicionada" : "cópias adicionadas"} na camada.`, error: false });
  }

  function repeatAtRandom(trackId: string, clipId: string, options: RandomRepeat) {
    const current = useStudio.getState().project?.edl;
    if (!current) return;
    const { edl: next, ids } = repeatRandom(current, trackId, clipId, options);
    commitCopy(next, ids);
    setClipMessage({ text: `${ids.length} ${ids.length === 1 ? "cópia espalhada" : "cópias espalhadas"} na camada.`, error: false });
  }

  function duplicateLayer(track: Track) {
    try {
      const current = useStudio.getState().project?.edl;
      if (!current) return;
      const { edl: next, id } = duplicateTrack(current, track.id);
      void commitEdl(next).catch(cause => setClipMessage({ text: String(cause), error: true }));
      selectItem(id, null);
    } catch (cause) { setClipMessage({ text: cause instanceof Error ? cause.message : String(cause), error: true }); }
  }

  function duplicateSelection() {
    if (selectedTrack && selectedClip) duplicateWithNotice(selectedTrack.id, selectedClip.segment_id, commitCopy);
  }

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const canvas = e.currentTarget;
    const y = e.clientY - canvas.getBoundingClientRect().top;
    const bounds=canvas.getBoundingClientRect()
    const needle=bounds.left+playheadRatio*bounds.width
    areaRef.current?.focus({ preventScroll: true });
    if (y <= RULER_H && Math.abs(e.clientX-needle)>=8) {
      e.preventDefault();
      if (edl) beginRange(e, false);
      return;
    }
    const line = y > RULER_H && !mergeBusy ? envelopeAt(e.clientX, e.clientY) : null;
    if (line) { beginEnvelope(e, line); return; }
    if (y <= RULER_H || (!e.altKey && !e.ctrlKey && !e.shiftKey && tools.tool==="move" && Math.abs(e.clientX-needle)<3 && !clipAt(e.clientX,e.clientY)?.clip)) {
      e.preventDefault();
      canvas.setPointerCapture(e.pointerId);
      scrubbingRef.current = true;
      didScrubRef.current = true;
      setIsScrubbing(true);
      const pos=secFromClientX(e.clientX);
      if(onScrub)onScrub(pos,"start");else setPlayhead(pos);
      return;
    }
    didScrubRef.current = false;
    movedRef.current = false;
    if (mergeBusy || !edl) return;
    if (tools.tool === "time" && !e.altKey) { beginRange(e, true); return; }
    if (e.ctrlKey || e.metaKey) { boxRef.current = { x: e.clientX, y: e.clientY }; canvas.setPointerCapture(e.pointerId); return; }
    const under = e.altKey ? null : gripAt(e.clientX, e.clientY);
    const edge = e.altKey || (under?.kind === "join" && !e.shiftKey) ? null : edgeAt(e.clientX, e.clientY);
    if (e.shiftKey && !edge) return;
    const grip = edge ? null : under;
    if (grip) { beginGrip(e, grip); return; }
    if (edge && edl) {
      // Borda de um clipe da seleção: todos os selecionados aparam juntos, como no Audition.
      const group = sel?.clips.includes(edge.seg.segment_id) ? sel.clips : [edge.seg.segment_id];
      const segs = edl.tracks.flatMap(track => track.segments).filter(seg => group.includes(seg.segment_id) && seg.remix_mode !== "OneShot_Event");
      let lo = -Infinity, hi = Infinity;
      for (const seg of segs) {
        const [a, b] = trimLimits(seg, edge.edge, project?.clips?.[seg.source_clip_id]?.duration_sec, totalSec);
        lo = Math.max(lo, a); hi = Math.min(hi, b);
      }
      trimRef.current = { edge: edge.edge, ids: segs.map(seg => seg.segment_id), x: e.clientX, lo, hi, delta: 0, ripple: e.shiftKey || tools.ripple };
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    const hit = clipAt(e.clientX, e.clientY);
    if (!hit || !edl) return;
    const inSel = sel?.tracks.includes(hit.track.id) && hit.time >= sel.start && hit.time <= sel.end;
    if ((e.altKey && (inSel || hit.clip)) || hit.clip) {
      // Prepare copies once. Only the final drop enters the project's undo history.
      let draft = edl;
      let ids = hit.clip && sel?.clips.includes(hit.clip.segment_id) ? sel.clips : hit.clip && keys.includes(hit.clip.segment_id) ? keys : hit.clip ? [hit.clip.segment_id] : [];
      if (e.altKey && inSel && sel) {
        ids = [];
        draft = {...edl, tracks:edl.tracks.map(track=>{
          if (!sel.tracks.includes(track.id)) return track;
          const pieces=copyRange(track,sel.start,sel.end,sel.start,edl.sample_rate);
          ids.push(...pieces.map(c=>c.segment_id));
          return {...track,segments:[...track.segments,...pieces]};
        })};
      } else if (e.altKey) {
        const cloned=placeGroup(edl,ids,0,0,true);
        draft=cloned.edl;
        ids=cloned.ids;
      }
      if (!ids.length) return;
      groupRef.current = {original:edl,draft,copy:e.altKey,ids,x:e.clientX,row:edl.tracks.indexOf(hit.track),lim:groupLimits(draft,ids,e.altKey),dt:0,dRow:0};
    } else {
      if(e.altKey)return;
      boxRef.current = {x:e.clientX,y:e.clientY};
    }
    canvas.setPointerCapture(e.pointerId);
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    setHoverRuler(e.clientY - rect.top <= RULER_H);
    const own = gesture.current;
    if (own) {
      if (!own.moved && Math.hypot(e.clientX - own.x, e.clientY - own.y) < 3) return;
      own.moved = true;
      own.move(e);
      return;
    }
    if (scrubbingRef.current) {
      const t=secFromClientX(e.clientX);
      if(onScrub)onScrub(t,"move");else setPlayhead(t);
      return;
    }
    const tr = trimRef.current;
    if (tr) {
      const dx = e.clientX - tr.x;
      if (!tr.moved && Math.abs(dx) < 3) return;
      tr.moved = true;
      const secondsPerPixel = (viewEndSec - viewStartSec) / Math.max(1, rect.width);
      const first = edl?.tracks.flatMap(t => t.segments).find(seg => seg.segment_id === tr.ids[0]);
      const at = first ? tr.edge === "left" ? first.timeline_start_sec : first.timeline_end_sec : 0;
      tr.delta = frameTime(Math.max(tr.lo, Math.min(tr.hi, snapped(at + dx * secondsPerPixel, tr.ids) - at)), edl?.sample_rate ?? 48000);
      if (pointerFrame.current === null) {
        pointerFrame.current = requestAnimationFrame(() => {
          pointerFrame.current = null;
          const latest = trimRef.current;
          if (latest) setTrim({ edge: latest.edge, ids: latest.ids, delta: latest.delta });
        });
      }
      return;
    }
    const gr = groupRef.current;
    if (gr && edl) {
      const dx = e.clientX - gr.x;
      const hit = clipAt(e.clientX, Math.max(rect.top + RULER_H + 1, e.clientY));
      const row = hit ? edl.tracks.indexOf(hit.track) : gr.row;
      if (!gr.moved && Math.abs(dx) < 4 && row === gr.row) return;
      gr.moved = true;
      const secondsPerPixel = (viewEndSec - viewStartSec) / Math.max(1, rect.width);
      gr.dRow = Math.max(gr.lim.rowLo, Math.min(gr.lim.rowHi, row - gr.row));
      let dt = Math.max(gr.lim.dtLo, Math.min(gr.lim.dtHi, dx * secondsPerPixel));
      const single = gr.ids.length === 1 && gr.draft.tracks[gr.row].segments.find(seg=>seg.segment_id===gr.ids[0]);
      const target=edl.tracks[gr.row+gr.dRow];
      if (single && target && !gr.copy) {
        const snap=tools.snap?Math.max(.025,Math.min(4,secondsPerPixel*4)):0;
        dt=placeClip(edl,target,single,single.timeline_start_sec+dt,snap)-single.timeline_start_sec;
      }
      if (tools.snap && Math.abs(dt - dx * secondsPerPixel) < 1 / edl.sample_rate + 1e-6) {
        const moving = gr.draft.tracks.flatMap(t => t.segments).filter(seg => gr.ids.includes(seg.segment_id));
        const start = Math.min(...moving.map(seg => seg.timeline_start_sec)) + dt, end = Math.max(...moving.map(clipEnd)) + dt;
        const a = snapped(start, gr.ids) - start, b = snapped(end, gr.ids) - end;
        dt = Math.max(gr.lim.dtLo, Math.min(gr.lim.dtHi, dt + (a && (!b || Math.abs(a) <= Math.abs(b)) ? a : b)));
      }
      gr.dt = frameTime(dt, edl.sample_rate);
      if (pointerFrame.current === null) {
        pointerFrame.current = requestAnimationFrame(() => {
          pointerFrame.current = null;
          const latest = groupRef.current;
          if (latest) setGroup({ draft:latest.draft,ids:latest.ids,dt:latest.dt,dRow:latest.dRow,copy:latest.copy });
        });
      }
      return;
    }
    const box = boxRef.current;
    if (box) {
      if (!box.moved && Math.hypot(e.clientX - box.x, e.clientY - box.y) < 4) return;
      box.moved = true;
      {
        setMarquee({ x0: box.x - rect.left, y0: box.y - rect.top, x1: e.clientX - rect.left, y1: e.clientY - rect.top });
      }
      return;
    }
    const line = envelopeAt(e.clientX, e.clientY), under = line ? null : gripAt(e.clientX, e.clientY), edge = line || under?.kind === "join" ? null : edgeAt(e.clientX,e.clientY), grip = edge ? null : under;
    setHoverMove(line || grip?.kind === "gain" ? "line" : edge || grip ? "trim" : null);
    const over = clipAt(e.clientX, e.clientY);
    // Clipe curto não mostra o nome: ele aparece ao lado do ponteiro.
    const short = over?.clip && clipLength(over.clip) * pxPerSec() < 90 ? over.clip : null, file = short && project?.clips?.[short.source_clip_id]?.filename;
    const text = line ? valueText(line.target.kind, line.index >= 0 ? line.points[line.index].v : line.value)
      : short ? `${file ? ptNames[file] ?? localClipLabel(file) : over!.track.name} · ${fmtClock(clipEnd(short) - short.timeline_start_sec)} · ${valueText("volume", clipGain(short))}` : "";
    setTip(old => text ? { x: e.clientX - rect.left, y: e.clientY - rect.top, text } : old && null);
    const reach = 6 * viewSpan / Math.max(1, rect.width);
    const join = over && continuousJoins(over.track.segments).find(j => over.time >= j.start - reach && over.time <= j.end + reach);
    setHoverJoin(old => !join ? old?.on ? { ...old, on: false } : old
      : old?.on && old.track === over.track.id && old.start === join.start ? old : { track: over.track.id, start: join.start, end: join.end, on: true });
  };

  const handleCanvasPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const own = gesture.current;
    if (own) {
      own.drop(e.type === "pointercancel");
      gesture.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      return;
    }
    const gr = groupRef.current;
    if (gr) {
      groupRef.current = null;
      setGroup(null);
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      if (!gr.moved || e.type === "pointercancel") return;
      movedRef.current = true;
      const current = useStudio.getState().project?.edl;
      if (!current || current.project_id !== edl?.project_id) return;
      if (current !== gr.original) return;
      if (!gr.dRow && !gr.dt) {
        if (gr.copy) setClipMessage({ text: "Arraste a cópia para a direita ou para outra camada.", error: true });
        return;
      }
      const placed = placeGroup(gr.draft, gr.ids, gr.dt, gr.dRow, false);
      commitCopy(placed.edl, placed.ids);
      return;
    }
    const tr = trimRef.current;
    if (tr) {
      trimRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      setTrim(null);
      if (!tr.moved) return;
      movedRef.current = true;
      if (e.type !== "pointercancel" && tr.delta && tr.ripple) {
        tryEdit(current => { const next = rippleTrim(current, tr.ids, tr.edge, tr.delta); overflow(next.cut); return next.edl; });
        setSel(null);
      } else if (e.type !== "pointercancel" && tr.delta) {
        editTracks(track => track.segments.some(seg => tr.ids.includes(seg.segment_id))
          ? track.segments.map(seg => tr.ids.includes(seg.segment_id) ? trimClip(seg, tr.edge, tr.delta) : seg) : null);
        if (sel && tr.ids.every(id => sel.clips.includes(id))) {
          setSel({ ...sel, [tr.edge === "left" ? "start" : "end"]: (tr.edge === "left" ? sel.start : sel.end) + tr.delta });
        }
      }
      return;
    }
    const box = boxRef.current;
    if (box) {
      boxRef.current = null;
      const canvas = e.currentTarget;
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);

      const rectAtDrop=canvas.getBoundingClientRect();
      const area = {x0:box.x-rectAtDrop.left,y0:box.y-rectAtDrop.top,x1:e.clientX-rectAtDrop.left,y1:e.clientY-rectAtDrop.top};
      setMarquee(null);
      if (!box.moved || e.type === "pointercancel") return;
      movedRef.current = true;
      if (area && edl) {
        const rect = canvas.getBoundingClientRect();
        const top = Math.min(area.y0, area.y1) + laneViewport.top, bottom = Math.max(area.y0, area.y1) + laneViewport.top;
        const tracks = edl.tracks.filter((_, i) => laneTops[i] < bottom && laneTops[i + 1] > top);
        const start = Math.max(0, secFromClientX(rect.left + Math.min(area.x0, area.x1)));
        const end = Math.min(totalSec, secFromClientX(rect.left + Math.max(area.x0, area.x1)));
        const clips = tracks.flatMap(track => track.segments
          .filter(seg => seg.timeline_start_sec < end && clipEnd(seg) > start).map(seg => seg.segment_id));
        if (tracks.length && end > start) {
          setSel({ tracks: tracks.map(track => track.id), start, end, clips });
          if (tracks.length !== 1) { setChosen(undefined);selectItem(null,null) }
          if (tracks.length === 1) {
            setChosen({ project: edl.project_id, track: tracks[0].id, keys: clips });
            selectItem(tracks[0].id, clips[0]??null);
          }
        }
      }
      return;
    }
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    if (!scrubbingRef.current) return;
    scrubbingRef.current = false;
    setIsScrubbing(false);
    if (e.type === "pointercancel") onScrub?.(useStudio.getState().playheadSec,"end");
    else {
      const sec = secFromClientX(e.clientX);
      setPlayhead(sec);
      if (onScrub) onScrub(sec, "end");
      else onSeekPlay(sec);
    }
  };

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (didScrubRef.current || movedRef.current) {
      didScrubRef.current = false;
      movedRef.current = false;
      return;
    }
    if (!edl) return;
    setSel(null); setTools({ range: null });
    const hit = clipAt(e.clientX, e.clientY);
    if (!hit) return;
    const id = hit.clip?.segment_id;
    let next = id ? [id] : [];
    if (id && (e.ctrlKey || e.metaKey || e.shiftKey) && hit.track.id === selectedTrackId) {
      const previous = keys.length ? keys : selectedSegmentId ? [selectedSegmentId] : [];
      next = previous.includes(id) ? previous.filter(key => key !== id) : [...previous, id];
    }
    setChosen({ project: edl.project_id, track: hit.track.id, keys: next });
    selectItem(hit.track.id, next.at(-1) ?? null);
    setPlayhead(hit.time);
    if(useStudio.getState().isPlaying)onScrub?.(hit.time,"end");
  };
  // Pointer Events para Interactive Minimap (Pan + Alças Esquerda/Direita)
  const hitTestMinimap = (clientX: number): { mode: MinimapDragMode; pointerSec: number } => {
    const cvs = minimapRef.current;
    if (!cvs) return { mode: null, pointerSec: 0 };
    const rect = cvs.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, clientX - rect.left));
    const pointerSec = (x / Math.max(1, rect.width)) * totalSec;
    const vx0 = (viewStartSec / totalSec) * rect.width;
    const vx1 = (viewEndSec / totalSec) * rect.width;

    if (Math.abs(x - vx0) <= 8) return { mode: "resize-left", pointerSec };
    if (Math.abs(x - vx1) <= 8) return { mode: "resize-right", pointerSec };
    if (x > vx0 && x < vx1) return { mode: "pan", pointerSec };
    return { mode: "pan", pointerSec };
  };

  const handleMinimapPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const cvs = minimapRef.current;
    if (!cvs) return;
    if (e.detail >= 2) {
      setViewport(0, totalSec);
      return;
    }
    cvs.setPointerCapture(e.pointerId);
    const rect = cvs.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const pointerSec = (x / Math.max(1, rect.width)) * totalSec;
    const vx0 = (viewStartSec / totalSec) * rect.width;
    const vx1 = (viewEndSec / totalSec) * rect.width;

    let mode: MinimapDragMode = "pan";
    let startS = viewStartSec;
    let endS = viewEndSec;
    let grabOffsetSec = pointerSec - viewStartSec;

    if (Math.abs(x - vx0) <= 8) {
      mode = "resize-left";
      setMiniCursor("ew-resize");
    } else if (Math.abs(x - vx1) <= 8) {
      mode = "resize-right";
      setMiniCursor("ew-resize");
    } else if (x > vx0 && x < vx1) {
      mode = "pan";
      setMiniCursor("grabbing");
    } else {
      // Clicou fora da janela: centraliza imediatamente e permite arrastar
      const span = viewEndSec - viewStartSec;
      startS = Math.max(0, Math.min(totalSec - span, pointerSec - span * 0.5));
      endS = Math.min(totalSec, startS + span);
      grabOffsetSec = pointerSec - startS;
      setViewport(startS, endS);
      setPlayhead(Math.max(0, Math.min(totalSec, pointerSec)));
      if(useStudio.getState().isPlaying)onScrub?.(pointerSec,"end");
      setMiniCursor("grabbing");
    }

    miniModeRef.current = mode;
    miniOriginRef.current = {
      clientX: e.clientX,
      startSec: startS,
      endSec: endS,
      grabOffsetSec,
    };
  };

  const handleMinimapPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cvs = minimapRef.current;
    if (!cvs) return;
    const rect = cvs.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const pointerSec = (x / Math.max(1, rect.width)) * totalSec;

    if (!miniModeRef.current) {
      const hit = hitTestMinimap(e.clientX);
      if (hit.mode === "resize-left" || hit.mode === "resize-right") {
        setMiniCursor("ew-resize");
      } else {
        const vx0 = (viewStartSec / totalSec) * rect.width;
        const vx1 = (viewEndSec / totalSec) * rect.width;
        setMiniCursor(x > vx0 && x < vx1 ? "grab" : "pointer");
      }
      return;
    }

    const mode = miniModeRef.current;
    const orig = miniOriginRef.current;
    if (mode === "pan") {
      const span = orig.endSec - orig.startSec;
      const ns = Math.max(0, Math.min(totalSec - span, pointerSec - orig.grabOffsetSec));
      setViewport(ns, Math.min(totalSec, ns + span));
    } else if (mode === "resize-left") {
      const ns = Math.max(0, Math.min(orig.endSec - MIN_VIEW_SPAN, pointerSec));
      setViewport(ns, orig.endSec);
    } else if (mode === "resize-right") {
      const ne = Math.min(totalSec, Math.max(orig.startSec + MIN_VIEW_SPAN, pointerSec));
      setViewport(orig.startSec, ne);
    }
  };

  const handleMinimapPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!miniModeRef.current) return;
    miniModeRef.current = null;
    setMiniCursor("grab");
    try {
      if (minimapRef.current?.hasPointerCapture(e.pointerId)) {
        minimapRef.current.releasePointerCapture(e.pointerId);
      }
    } catch {
      // ignora
    }
  };

  const wheel = useRef((_: WheelEvent) => {});
  wheel.current = (e: WheelEvent) => {
    const width = canvasRef.current?.clientWidth;
    if (!width) return;
    if (!e.ctrlKey) {
      // Sobre os nomes das faixas, ou sem zoom, a roda continua rolando as camadas.
      const sideways = e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY);
      if (viewSpan >= totalSec - 1e-6 || (!sideways && (e.target as HTMLElement).closest(".track-headers"))) return;
      e.preventDefault();
      const delta = (Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY) * (e.deltaMode ? 16 : 1);
      const ns = Math.max(0, Math.min(totalSec - viewSpan, viewStartSec + delta * viewSpan / width));
      setViewport(ns, ns + viewSpan);
      return;
    }
    e.preventDefault();
    const span = viewEndSec - viewStartSec;
    const factor = e.deltaY > 0 ? 1.25 : 0.78;
    const newSpan = Math.max(minSpan, Math.min(totalSec, span * factor));
    const center = secFromClientX(e.clientX);
    const anchor = (center-viewStartSec)/Math.max(1,span);
    const ns = Math.max(0, Math.min(totalSec - newSpan, center - newSpan * anchor));
    setViewport(ns, ns + newSpan);
  };

  // `passive: false`: o React registra a roda como passiva e não deixaria segurar a rolagem.
  const areaRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const area = areaRef.current, listener = (e: WheelEvent) => wheel.current(e);
    area?.addEventListener("wheel", listener, { passive: false });
    return () => area?.removeEventListener("wheel", listener);
  }, []);
  // Desfazer e refazer trocam os clipes: nada da versão anterior pode continuar pintado.
  const historyRevision = useStudio(s => s.historyRevision);
  useEffect(() => {
    if (!historyRevision) return;
    groupRef.current = trimRef.current = boxRef.current = null;
    gesture.current = draftRef.current = null; setDraft(null); setTip(null);
    setSel(null); setMarquee(null); setGroup(null); setTrim(null); setHoverJoin(undefined);
    const now = useStudio.getState();
    if (now.project && now.selectedTrackId && now.selectedSegmentId) setChosen({ project: now.project.info.project_id, track: now.selectedTrackId, keys: [now.selectedSegmentId] });
    setDrawingSize(size => size + 1);
  }, [historyRevision]);

  const barDrag = useRef<number | null>(null);
  const moveBar = (e: React.PointerEvent<HTMLDivElement>) => {
    const rail = e.currentTarget.getBoundingClientRect();
    if (barDrag.current === null || !rail.width) return;
    const ns = Math.max(0, Math.min(totalSec - viewSpan, (e.clientX - rail.left) / rail.width * totalSec - barDrag.current));
    setViewport(ns, ns + viewSpan);
  };
  const [headWidth, setHeadWidth] = useState(() => Number(localStorage.getItem("bruma.trackHeadWidth")) || 0);
  useEffect(() => {
    // Na raiz do editor: a faixa da mixagem e a régua usam a mesma largura.
    const root = areaRef.current?.closest<HTMLElement>("#studio19");
    if (headWidth) root?.style.setProperty("--track-head-w", headWidth + "px");
    else root?.style.removeProperty("--track-head-w");
    localStorage.setItem("bruma.trackHeadWidth", String(headWidth));
  }, [headWidth]);

  const applyTrackUpdate = (trackId: string, fn: (t: Track) => Track) => {
    if (!edl) return;
    const next: Edl = {
      ...edl,
      tracks: edl.tracks.map((t) => (t.id === trackId ? fn(t) : t)),
    };
    void commitEdl(next).catch(cause=>setClipMessage({error:true,text:String(cause)}));
  };

  
  const playheadRatio = (playheadSec - viewStartSec) / Math.max(1, viewSpan);
  const zoom = (factor: number) => {
    const live = useStudio.getState();
    const span = Math.min(totalSec, Math.max(minSpan, live.viewEndSec - live.viewStartSec));
    const start = Math.max(0, Math.min(totalSec - span, live.viewStartSec));
    const nsSpan = Math.min(totalSec, Math.max(minSpan, span * factor));
    const anchor = live.playheadSec >= start && live.playheadSec <= start + span
      ? (live.playheadSec - start) / Math.max(1, span) : 0.5;
    const ns = Math.max(0, Math.min(totalSec - nsSpan, start + (span - nsSpan) * anchor));
    setViewport(ns, ns + nsSpan);
  };

  const floatRef = useRef<HTMLDivElement>(null);
  const [floatHalf, setFloatHalf] = useState(248);
  useLayoutEffect(() => {
    const width = floatRef.current?.offsetWidth;
    if (width) setFloatHalf(Math.ceil(width / 2) + 6);
  }, [keys.length, selectedClip?.segment_id, mergeBusy, drawingSize]);

  // Barra de clipe flutua sobre o clipe selecionado (como o menu de seleção do macOS); sem clipe visível, fica no canto.
  const floatStyle: React.CSSProperties = (() => {
    const index = selectedTrack ? (edl?.tracks ?? []).indexOf(selectedTrack) : -1;
    const span = viewEndSec - viewStartSec;
    if (!selectedClip || index < 0 || span <= 0) return { right: 12, top: RULER_H + 8 };
    const start = Math.max(viewStartSec, selectedClip.timeline_start_sec);
    const end = Math.min(viewEndSec, clipEnd(selectedClip));
    const top = laneTops[index] - laneViewport.top;
    if (end <= start || top < RULER_H - laneHeights[index] + 8 || top > (laneViewport.height || 0)) return { right: 12, top: RULER_H + 8 };
    const center = ((start + end) / 2 - viewStartSec) / span;
    return { left: `clamp(min(50%,${floatHalf}px), ${center * 100}%, max(50%,100% - ${floatHalf}px))`, top: top<RULER_H+44?Math.max(RULER_H+2,Math.min(laneViewport.height-45,top+laneHeights[index])):top-44, transform: "translateX(-50%)" };
  })();

  return (
    <div ref={areaRef} tabIndex={-1} className={"timeline-area at-timeline" + (compact ? " timeline-compact" : "")}>
      {act&&edl&&<dialog className="act18" ref={d=>{if(d&&!d.open)d.showModal()}} onCancel={()=>setAct(undefined)}><form onSubmit={e=>{
        e.preventDefault()
        const name=String(new FormData(e.currentTarget).get("act")).trim()
        if(!name)return
        if(act.i>=0){editMark({kind:act.kind??"act",index:act.i,time:act.t,label:act.label},{label:name});setAct(undefined);return}
        const chapter_markers=edl.chapter_markers.slice()
        const pos=Number(new FormData(e.currentTarget).get("position"))
        if(chapter_markers.some(m=>Math.abs(m.time_sec-pos)<.01)){window.alert("Já existe um ato neste ponto.");return}
        chapter_markers.push({time_sec:pos,label:name,highlight_audition:false})
        chapter_markers.sort((a,b)=>a.time_sec-b.time_sec)
        void commitEdl({...edl,chapter_markers}).catch(e=>setClipMessage({error:true,text:String(e)}))
        setAct(undefined)
      }}><h2>{act.i<0?'Novo ato':act.kind==='mark'?'Renomear marcador':'Renomear ato'} · {fmtHms(act.t)}</h2>{act.i<0&&<label>Posição em segundos<input name="position" type="number" min="0" max={totalSec-.01} step="any" defaultValue={act.t}/></label>}
 <input autoFocus required name="act" maxLength={72} defaultValue={act.label} aria-label="Nome do ato"/><button type="button" onClick={()=>setAct(undefined)}>Cancelar</button><button className="blue">Salvar</button></form></dialog>}
      <div className="overview-bar"><div className="overview-left">
        <input className="overview-tc tabular" aria-label="Tempo do cursor (h:mm:ss.mmm). Digite um tempo e Enter para ir até ele."
          title="Tempo do cursor. Clique, digite um tempo (ex.: 1:03.098) e Enter."
          value={timecodeDraft ?? fmtClock(playheadSec).padStart(12,"0")}
          onFocus={event => { setTimecodeDraft(fmtClock(playheadSec)); event.target.select(); }}
          onMouseUp={event => { if (event.currentTarget.selectionStart === event.currentTarget.selectionEnd && timecodeDraft === fmtClock(playheadSec)) { event.preventDefault(); event.currentTarget.select(); } }}
          onChange={event => setTimecodeDraft(event.target.value)}
          onBlur={() => setTimecodeDraft(null)}
          onKeyDown={event => {
            if (event.key === "Escape") { setTimecodeDraft(null); event.currentTarget.blur(); return; }
            if (event.key !== "Enter") return;
            event.preventDefault(); event.stopPropagation();
            const typed = parseClock(timecodeDraft ?? "");
            if (typed !== undefined) {
              const sec = Math.min(totalSec, typed);
              setPlayhead(sec);
              // Tocando: o som pula junto. Pausado: só o cursor anda, como no Audition.
              if (useStudio.getState().isPlaying) onScrub?.(sec, "end");
            }
            setTimecodeDraft(null);
            event.currentTarget.blur();
          }} />
        <div className="overview-left-meta"><span className="camadas-label">CAMADAS</span><button className="add-track-mini" disabled={addLayerDisabled} onClick={onAddLayer}>+ Nova</button></div></div><div className="overview-right"><div className="minimap-box"><i className="needle18" style={{transform:"translateX("+playheadSec*100/totalSec+"cqw)"}}/>
          <canvas
            ref={minimapRef}
            onPointerDown={handleMinimapPointerDown}
            onPointerMove={handleMinimapPointerMove}
            onPointerUp={handleMinimapPointerUp}
            onPointerCancel={handleMinimapPointerUp} onLostPointerCapture={handleMinimapPointerUp}
            style={{ width: "100%", height: "100%", display: "block", cursor: miniCursor, touchAction: "none" }}
            title="Arraste a janela, redimensione pelas bordas ou dê duplo-clique para ver tudo"
          />
        </div>
        <span className="timeline-duration">
            <button type="button" className="duration-pill tabular" aria-expanded={!!durationOpen} title="Duração final do áudio exportado"
              onClick={event => {
                const r = event.currentTarget.getBoundingClientRect();
                setDurationOpen(open => open ? false : { left: Math.max(8, r.right - 250), top: r.bottom + 6 });
              }}>Duração {fmtHms(totalSec)}</button>
            {durationOpen && edl && createPortal(<div className="rain-studio popup19" style={{display:"contents"}}><form className="pv-ctx timeline-duration-pop" style={durationOpen} onSubmit={event => {
              event.preventDefault();
              const text = String(new FormData(event.currentTarget).get("dur") ?? "");
              const parts = text.split(":").map(Number);
              if (parts.some(n => !Number.isFinite(n))) return;
              setDuration(parts.reduce((total, n) => total * 60 + n, 0));
            }} onKeyDown={event => { if (event.key === "Escape") setDurationOpen(false); }}>
              <label className="pv-ctx-title" htmlFor="pv-dur">Duração final (h:mm:ss)</label>
              <div className="pv-ctx-form">
                <input id="pv-dur" name="dur" defaultValue={fmtHms(totalSec)} autoFocus />
                <button type="submit">Aplicar</button>
                <button type="button" onClick={() => setDuration(Math.ceil(contentEnd(edl)))}
                  title="Termina onde acaba o último clipe">Ajustar ao fim dos clipes ({fmtHms(Math.ceil(contentEnd(edl)))})</button>
              </div>
            </form></div>,document.body)}
          </span>
        </div>
      </div>

      <ToolStrip canLoop={!!tools.range || !!selectedClip} />
      <TimelineTrackScroll
        laneHeight={laneHeight} baseLaneHeight={baseLaneHeight} minLaneHeight={lowestLaneHeight} maxLaneHeight={maxLaneHeight}
        trackCount={trackCount} laneWeights={laneScales} trackColors={(edl?.tracks ?? []).map((_, index) => trackAccent(index))} rulerHeight={RULER_H} compact={compact} expanded={expanded || fitTracks} onLaneHeight={setLaneHeight}
        onViewport={onLaneViewport}
      >
        <div className="track-headers" style={{ height: trackContentHeight }}>
          <div className="th-width" role="separator" aria-orientation="vertical" aria-label="Largura dos nomes das faixas"
            title="Arraste para alargar os nomes das faixas. Duplo clique volta ao normal."
            onDoubleClick={() => setHeadWidth(0)}
            onPointerDown={e => { if (e.button === 0) { e.preventDefault(); e.currentTarget.setPointerCapture(e.pointerId); } }}
            onPointerMove={e => {
              if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
              const left = e.currentTarget.parentElement!.getBoundingClientRect().left;
              setHeadWidth(Math.round(Math.max(200, Math.min(520, e.clientX - left))));
            }} />
          <div
            className="timeline-track-ruler au-toolrow"
            style={{
              height: RULER_H, paddingBottom:22,
            }}
          >
            <span className="au-acts-h acts-label">ATOS<button className="circle-xs" aria-label="Novo ato" title="Criar ato na agulha" onClick={()=>{
 const existing=edl?.chapter_markers??[]
 const at=existing.some(m=>Math.abs(m.time_sec-playheadSec)<.01)?(playheadSec+(existing.find(m=>m.time_sec>playheadSec+.01)?.time_sec??totalSec))/2:playheadSec
 setAct({i:-1,t:Math.min(totalSec-0.01,at),label:''})
}}>＋</button></span><span className="tl-ruler-left">
              <span>Camadas</span>
              <span className="tl-ruler-count">{String(trackCount).padStart(2, "0")}</span>
            </span>
            <span className="timeline-lane-size" role="group" aria-label="Altura das camadas">
              <button type="button" title="Camadas mais baixas" aria-label="Camadas mais baixas" disabled={laneHeight <= lowestLaneHeight} onClick={() => resizeLanes(-16)}>−</button>
              <button type="button" title="Mostrar todas as camadas" onClick={() => setLaneHeight(fitLaneHeight)}>Ajustar</button>
              <button type="button" title="Camadas mais altas" aria-label="Camadas mais altas" disabled={laneHeight >= maxLaneHeight} onClick={() => resizeLanes(16)}>+</button>
            </span>
          </div>
          {(edl?.tracks ?? []).map((t, ti) => {
            const col = trackAccent(ti);
            const sel = t.id === selectedTrackId;
            const dim = t.mute || (!t.solo && edl?.tracks.some(track=>track.solo))
            const fxBadges = getTrackFxBadges(t.dsp_chain);
            const numLabel = String(ti + 1).padStart(2, "0");
            const lh = laneHeights[ti];
            return (
              <div
                key={t.id}
                className={`track-header au-th ${sel ? "selected sel" : ""}${dim ? " quiet110" : t.solo ? " solo110":""}${lh < 44 ? " track-header-tight" : lh < 52 ? " track-header-small track-header-mini" : lh < 65 ? " track-header-small" : ""}`}
                style={{ height: lh-6,"--t-color":col } as React.CSSProperties}
                onContextMenu={e => openMenu(e, t)}
                onClick={e => { if((e.target as HTMLElement).closest("button,input"))return;setSel(null); setChosen(undefined); selectItem(t.id,null); }}
              >
                <div className="track-color-bar" />
                <div className="pv-th-resize" role="separator" aria-orientation="horizontal" aria-label={`Altura da faixa ${numLabel}`}
                  title="Arraste para mudar a altura desta faixa. Duplo clique volta ao normal."
                  onClick={e => e.stopPropagation()}
                  onDoubleClick={e => { e.stopPropagation(); setLaneScale(({ [laneKey(t.id)]: _, ...rest }) => rest); }}
                  onPointerDown={e => {
                    if (e.button !== 0) return;
                    e.preventDefault(); e.stopPropagation();
                    e.currentTarget.setPointerCapture(e.pointerId);
                    laneResize.current = { id: laneKey(t.id), y: e.clientY, h: lh };
                  }}
                  onPointerMove={e => {
                    const drag = laneResize.current;
                    if (!drag || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
                    const next = Math.max(22, Math.min(maxLaneHeight, drag.h + e.clientY - drag.y));
                    setLaneScale(old => ({ ...old, [drag.id]: next / laneHeight }));
                  }}
                  onLostPointerCapture={() => { laneResize.current = null; }} />
                <div className="th-top">
<div className="th-title-wrap" title="Arraste para mudar a ordem das faixas"
  onPointerDown={e=>{if(e.button===0){e.currentTarget.setPointerCapture(e.pointerId);setRowDrag({from:ti,to:ti,y:e.clientY})}}}
  onPointerMove={e=>{if(!rowDrag||!e.currentTarget.hasPointerCapture(e.pointerId)||(!rowDrag.moved&&Math.abs(e.clientY-rowDrag.y)<5))return;const to=rowAt(e.clientY);if(to!==rowDrag.to||!rowDrag.moved)setRowDrag({...rowDrag,to,moved:true})}}
  onLostPointerCapture={()=>setRowDrag(null)}
  onPointerUp={()=>{if(rowDrag?.moved&&rowDrag.to!==rowDrag.from)tryEdit(current=>moveTrack(current,rowDrag.from,rowDrag.to))}}><span className="th-num tabular">{numLabel}</span><span className="th-name" title={[t.name,...fxBadges].join(' · ')}>{t.name}</span><span className="th-count">{t.segments.length}</span></div>
<div className="th-actions">
<button className={'ms-btn'+(t.mute?' mute-on':'')} aria-pressed={!!t.mute} title="Mutar faixa" onClick={()=>applyTrackUpdate(t.id,tr=>({...tr,mute:!tr.mute}))}>M</button>
<button className={'ms-btn'+(t.solo?' solo-on':'')} aria-pressed={!!t.solo} title="Solar faixa" onClick={()=>applyTrackUpdate(t.id,tr=>({...tr,solo:!tr.solo}))}>S</button>
<button className={'ms-btn meander-btn'+(t.meander?' on':'')} aria-pressed={!!t.meander} aria-label="Respiração orgânica" title="Respiração orgânica (Meander): o volume deriva devagar, até ±1,5 dB, em ciclos de 6 a 18 min" onClick={()=>applyTrackUpdate(t.id,({meander,...tr})=>meander?tr:{...tr,meander:true})}>≈</button>
<button className="more-btn" title="Opções da faixa" onClick={e=>openMenu(e,t)}>⋯</button></div></div>
{lh>=44&&<div className="th-controls">
  <TrackGain track={t} onError={text=>setClipMessage({error:true,text})}/>
  <TrackPan track={t} onError={text=>setClipMessage({error:true,text})}/>
</div>}
              </div>
            );
          })}

          {rowDrag?.moved && rowDrag.to !== rowDrag.from && <i className="row-drop" aria-hidden="true" style={{ top: laneTops[rowDrag.to > rowDrag.from ? rowDrag.to + 1 : rowDrag.to] - 2 }} />}
        </div>


        <div className="canvas-pane" style={{ height: trackContentHeight }}>
          <div className="timeline-canvas-view" style={{ height: Math.min(laneViewport.height || RULER_H, trackContentHeight) }}>
          <canvas
            ref={canvasRef}
            aria-label="Clipes e formas de onda da timeline"
            onPointerDown={handleCanvasPointerDown}
            onPointerMove={handleCanvasPointerMove}
            onPointerUp={handleCanvasPointerUp}
            onPointerCancel={handleCanvasPointerUp}
            onLostPointerCapture={()=>{
              if(gesture.current){gesture.current.drop(true);gesture.current=null}
              groupRef.current=null;trimRef.current=null;boxRef.current=null
              setGroup(null);setTrim(null);setMarquee(null)
              if(scrubbingRef.current){scrubbingRef.current=false;setIsScrubbing(false);onScrub?.(useStudio.getState().playheadSec,"end")}
            }}
            onPointerLeave={() => { setHoverRuler(false); setTip(null); setHoverJoin(old => old && { ...old, on: false }); }}
            onClick={handleCanvasClick}
            onContextMenu={e => {
              const line = envelopeAt(e.clientX, e.clientY);
              if (line && line.index >= 0) { e.preventDefault(); tryEdit(current => writeEnvelope(current, line.target, toggleCurve(line.points, line.index))); toast(line.points[line.index].linear ? "Trecho suave a partir deste ponto." : "Trecho reto a partir deste ponto."); return; }
              const hit = clipAt(e.clientX, e.clientY);
              openMenu(e, hit?.track, hit?.clip, hit?.time);
            }}
            style={{
              width: "100%",
              height: "100%",
              display: "block",
              cursor: group?.copy ? "copy" : group ? "grabbing" : trim || hoverMove === "trim" ? "col-resize" : hoverMove === "line" ? "ns-resize" : isScrubbing ? "ew-resize" : hoverRuler || tools.tool === "time" ? "text" : "default",
              touchAction: "none",
            }}
          />
          {hoverJoin && (() => {
            const row = (edl?.tracks ?? []).findIndex(t => t.id === hoverJoin.track);
            return row >= 0 && laneTops[row] >= laneViewport.top + RULER_H - laneHeights[row] && <i className={"join-glow" + (hoverJoin.on ? " on" : "")} aria-hidden="true"
              style={{ left: `${(hoverJoin.start - viewStartSec) * 100 / viewSpan}%`, width: `${(hoverJoin.end - hoverJoin.start) * 100 / viewSpan}%`,
                top: laneTops[row] - laneViewport.top + 6, height: laneHeights[row] - 12 }} />;
          })()}
          <div className="au-acts" aria-label="Atos da sessão">
            {edl && marksOf(edl).map(mark => {
              const moving = markDrag?.key === mark.kind + mark.index, time = moving ? markDrag.time : mark.time;
              if (mark.kind === "mark") return null;
              const a = Math.max(viewStartSec, time), b = Math.min(viewEndSec, mark.end!);
              return b > a && <span className={mark.time <= playheadSec && mark.end! > playheadSec ? "current" : ""} key={mark.index} tabIndex={0} role="button"
                title={`${mark.label} · ${fmtClock(time)} · clique para ir, arraste para mudar o tempo, duplo clique para renomear, Del apaga`} {...markGrip(mark)}
                style={{ left: (a - viewStartSec) * 100 / viewSpan + "%", width: (b - a) * 100 / viewSpan + "%" }}>{mark.label}</span>;
            })}
          </div>
          <div className="tl-flags" aria-label="Marcadores">
            {edl && marksOf(edl).filter(mark => mark.kind === "mark").map(mark => {
              const time = markDrag?.key === mark.kind + mark.index ? markDrag.time : mark.time;
              return time >= viewStartSec && time <= viewEndSec && <span key={mark.index} tabIndex={0} role="button" {...markGrip(mark)}
                title={`${mark.label} · ${fmtClock(time)} · clique para ir, arraste para mover, duplo clique para renomear, Del apaga`}
                style={{ left: (time - viewStartSec) * 100 / viewSpan + "%" }}>◆ {mark.label}</span>;
            })}
          </div>
          {tools.range && edl && (() => {
            const { start, end, tracks } = tools.range, left = (Math.max(viewStartSec, start) - viewStartSec) * 100 / viewSpan, right = (Math.min(viewEndSec, end) - viewStartSec) * 100 / viewSpan;
            const rows = edl.tracks.flatMap((t, i) => !tracks || tracks.includes(t.id) ? [i] : []);
            return right > left && <div className="tl-span" aria-hidden="true" style={{ left: left + "%", width: right - left + "%" }}>
              <i style={{ top: 0, height: RULER_H }} />{rows.map(i => {
                const top = Math.max(RULER_H, laneTops[i] - laneViewport.top), bottom = laneTops[i + 1] - laneViewport.top;
                return bottom > top && <i key={i} style={{ top, height: bottom - top }} />;
              })}</div>;
          })()}
          {(() => {
            // Retângulo pontilhado da seleção: segue o arrasto e depois fica sobre as faixas escolhidas.
            let box: { left: number; top: number; width: number; height: number } | null = null;
            if (marquee) {
              box = { left: Math.min(marquee.x0, marquee.x1), top: Math.max(RULER_H, Math.min(marquee.y0, marquee.y1)),
                width: Math.abs(marquee.x1 - marquee.x0), height: Math.abs(marquee.y1 - marquee.y0) };
            }
            return box && box.width > 1 && box.height > 1 ? <div className="timeline-marquee" aria-hidden="true" style={{...box,background:"transparent",border:"1px dashed #fff"}} /> : null;
          })()}
          <div ref={floatRef} className="timeline-clip-actions pv-float" role="toolbar" aria-label="Edição de clipes" style={keys.length&&!group&&!trim&&!marquee&&!isScrubbing?floatStyle:{display:"none"}}>
        {selectedClip&&keys.length===1&&<>
          <button type="button" title="Enquadrar clipe na timeline" onClick={()=>{
            const margin=Math.max(2.5,clipLength(selectedClip)*.06)
            setViewport(Math.max(0,selectedClip.timeline_start_sec-margin),Math.min(totalSec,selectedClip.timeline_end_sec+margin))
          }}>{fmtClock(clipLength(selectedClip))}</button>
          <button disabled={mergeBusy} onClick={()=>nudge(-1)} title="Recuar 1 s · Alt + ←">−1 s</button>
          <button disabled={mergeBusy} onClick={()=>nudge(1)} title="Avançar 1 s · Alt + →">+1 s</button>
          <button type="button" disabled={mergeBusy} onClick={splitSelection} title="Dividir no cursor · Ctrl+K">Cortar</button>
        </>}
        {onAuditionJoin && selectedTrack && continuousJoins(selectedTrack.segments).length > 0 && [false, true].map(repeat => <button key={String(repeat)} type="button" className="join-listen" title={repeat ? "Repete de 3 s antes a 3 s depois da emenda, até você pausar" : "Toca de 3 s antes a 3 s depois da emenda mais próxima e para sozinho"} onClick={() => {
          setHeard(n => n + 1);
          const joins = continuousJoins(selectedTrack.segments);
          const related = selectedClip ? joins.filter(join => join.incomingId === selectedClip.segment_id || join.outgoingId === selectedClip.segment_id) : [];
          const nearest = (related.length ? related : joins).reduce((a, b) => Math.abs(a.start - playheadSec) <= Math.abs(b.start - playheadSec) ? a : b);
          onAuditionJoin(Math.max(0, nearest.start - 3), Math.min(totalSec, nearest.end + 3), repeat);
        }}>{!repeat && heard > 0 && <i key={heard} aria-hidden="true" />}{repeat ? "Emenda em loop" : "Ouvir emenda"}</button>)}
        <button type="button" disabled={mergeBusy || (selectedTrack?.segments.length ?? 0) < 2} onClick={() => void mergeSelection()}
          title="Selecione clipes na mesma faixa com Ctrl + clique, ou mescle a faixa inteira.">
          {mergeBusy ? "Mesclando…" : keys.length > 1 ? `Mesclar ${keys.length} clipes` : "Mesclar faixa"}
        </button>
        {selectedClip && keys.length===1 && <>

          <button type="button" disabled={mergeBusy} title={(tools.ripple ? "Copia logo depois e empurra os clipes seguintes" : "Copia para o próximo espaço livre da camada") + " · Ctrl+D"} onClick={duplicateSelection}>Duplicar</button>
          <button type="button" disabled={mergeBusy} title="Colocar mais deste som na camada" aria-haspopup="menu"
            onClick={e => { const r = e.currentTarget.getBoundingClientRect(); if (selectedTrack && edl) setMenu({ x: r.left, y: r.bottom + 6, track: selectedTrack, number: edl.tracks.indexOf(selectedTrack) + 1, clip: selectedClip, start: "repeat" }); }}>Repetir…</button>
        </>}
        <button onClick={clearSelection} aria-label="Desmarcar clipes" title="Desmarcar · Esc">×</button>
        {mergeBusy && <span role="status">Gravando o áudio da seleção.</span>}
      </div>
          {selectedClip && keys.length === 1 && !group && !trim && <div className="timeline-badge"><ClipBadge clipId={selectedClip.source_clip_id} /></div>}
          {tip && !group && !trim && <div className="tl-tip" role="status" style={{ left: `clamp(4px, ${tip.x + 14}px, calc(100% - 260px))`, top: Math.max(2, tip.y - 30) }}>{tip.text}</div>}
          {(group||trim)&&<div className="clip-delta">{group?.copy?'Copiar':group?'Mover':'Aparar'} · {(group?.dt??trim?.delta??0)<0?'−':'+'}{fmtClock(Math.abs(group?.dt??trim?.delta??0))}</div>}
          {playheadRatio >= 0 && playheadRatio <= 1 && <div className="timeline-playhead" aria-hidden="true"
            style={{ transform: `translateX(${playheadRatio * 100}cqw)` }}>
            {isScrubbing && <span className={playheadRatio > 0.86 ? "timeline-playhead-time-left" : ""}>{fmtHms(playheadSec)}</span>}
          </div>}
          </div>
        </div>
      </TimelineTrackScroll>
      {tools.range && edl && <RangeBar edl={edl} range={tools.range} trackId={selectedTrackId} onDelete={removeRange}
        onSilence={seconds => { const range = tools.range!; tryEdit(current => { const next = insertSilence(current, range.start, seconds, range.tracks); overflow(next.cut); return next.edl; }); }}
        onGain={db => { const range = tools.range!; tryEdit(current => gainRange(current, range, db)); toast(`${valueText("volume", db)} no intervalo.`); }}
        onFade={entering => { const range = tools.range!; tryEdit(current => fadeRange(current, range, entering)); toast(`Fade ${entering ? "in" : "out"} aplicado no intervalo.`); }} />}
      {tools.marks && edl && <MarkersPanel edl={edl} playhead={playheadSec} onAdd={() => markAt(playheadSec)} onGo={goTo} onDelete={dropMark} onChange={editMark}
        onSwap={(mark, step) => tryEdit(current => swapMark(current, mark, step))} />}
      <div className="timeline-hbar" role="scrollbar" aria-label="Rolar a timeline na horizontal" aria-orientation="horizontal"
        aria-valuemin={0} aria-valuemax={Math.round(totalSec - viewSpan)} aria-valuenow={Math.round(viewStartSec)}
        onPointerDown={e => {
          if (e.button !== 0) return;
          const rail = e.currentTarget.getBoundingClientRect();
          const at = (e.clientX - rail.left) / Math.max(1, rail.width) * totalSec;
          barDrag.current = at >= viewStartSec && at <= viewEndSec ? at - viewStartSec : viewSpan / 2;
          e.currentTarget.setPointerCapture(e.pointerId);
          moveBar(e);
        }}
        onPointerMove={moveBar} onLostPointerCapture={() => { barDrag.current = null; }}>
        <i style={{ left: `${viewStartSec * 100 / totalSec}%`, width: `${viewSpan * 100 / totalSec}%` }} />
      </div>
      {menu && createPortal(<div className="rain-studio popup19" style={{display:"contents"}}><TrackContextMenu at={menu} totalHours={totalSec / 3600}
        onExtend={async target => {
          const current = useStudio.getState().project?.edl;
          if (!current) throw new Error("Abra uma sessão.");
          const next = await api.extendLayer(current, menu.track.id, target);
          if (useStudio.getState().project?.edl !== current) throw new Error("A timeline mudou. Selecione a faixa novamente.");
          await commitEdl(next);
        }} onClose={() => setMenu(null)}
        canPaste={clipboardRef.current.length > 0}
        onClip={{ copy: ids => copyClips(ids), paste: at => pasteClips(at ?? playheadSec, menu.track.id), repeat: repeatSelection, scatter: repeatAtRandom, remove: removeClips,
          gain: (id, db) => tryEdit(current => editClip(id, clip => setGain(clip, db), current)),
          join: (id, change) => tryEdit(current => editClip(id, clip => ({ ...clip, edit: { ...clip.edit, ...change } }), current)) }}
        onDuplicateLayer={duplicateLayer}
        onDelete={deleteTrack} onAsk={text => { setDockTab("chat"); void sendChat(text); }} /></div>,document.body)}
    </div>
  );
}

export function MasterOutput(){
 const [level,change]=useState(100)
 const [mute,setMute]=useState(false)
 useEffect(()=>()=>{void api.nativeVolume(1).catch(()=>{})},[])
 function listen(value:number,silent:boolean){
   change(value);setMute(silent)
   void api.nativeVolume(silent?0:value/100).catch(()=>{})
 }
 return <div className="au-master-h">
   <div className="au-r1"><span className="nm"><Glyph name="arrow"/><em>Mixagem</em></span><button className={'au-b'+(mute?' on-m':'')} aria-pressed={mute} title="Silenciar monitoração" onClick={()=>listen(level,!mute)}>M</button></div>
   <div className="au-r2"><span className="bars"/><input aria-label="Volume de escuta" type="range" min="0" max="100" value={level} onChange={e=>listen(+e.target.value,false)}/><b>{level}%</b></div>
   <div className="au-r3">← <span className="au-in">Saída de áudio do Bruma</span></div>
 </div>
}

