import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useStudio } from "../../stores/studioStore";
import type { DspChain, Edl, Segment, Track } from "../../ipc/types";
import { AppleSlider } from "../apple/AppleSlider";
import { TimelineTrackScroll } from "./TimelineTrackScroll";
import { clipEnd, clipLength, contentEnd, continuousJoins, copyRange, frameTime, groupLimits, linearClipFades, moveClip, placeClip, placeGroup, splitClip, trimClip, trimLimits, withDuration } from "./clipEdits";

import { trackAccent } from "./trackPalette";
import { localClipLabel } from "./clipNames";
import { TrackContextMenu, type TrackMenuAt } from "./TrackContextMenu";
import { api } from "../../ipc/api";
import "./timeline.css";

const LANE_H = 138;
const RULER_H = 28;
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

/** Relógio como o do Audition: 0:03.098 ou 1:02:03.098. */
function fmtClock(sec: number): string {
  const ms = Math.max(0, Math.round(sec * 1000));
  const h = Math.floor(ms / 3600000), m = Math.floor(ms / 60000) % 60, s = Math.floor(ms / 1000) % 60;
  const tail = `${String(s).padStart(2, "0")}.${String(ms % 1000).padStart(3, "0")}`;
  return h ? `${h}:${String(m).padStart(2, "0")}:${tail}` : `${m}:${tail}`;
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

function evalAutomationGainFactor(seg: Segment, timelineSec: number): number {
  const pts = seg.automation_points;
  if (!pts || pts.length === 0) return 1;
  if (timelineSec <= pts[0].time_sec) {
    return Math.max(0.35, Math.min(1.35, Math.pow(10, pts[0].gain_db / 28)));
  }
  const last = pts[pts.length - 1];
  if (timelineSec >= last.time_sec) {
    return Math.max(0.35, Math.min(1.35, Math.pow(10, last.gain_db / 28)));
  }
  for (let i = 0; i < pts.length - 1; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    if (timelineSec >= a.time_sec && timelineSec <= b.time_sec) {
      const span = Math.max(0.001, b.time_sec - a.time_sec);
      const frac = (timelineSec - a.time_sec) / span;
      const db = a.gain_db + (b.gain_db - a.gain_db) * frac;
      return Math.max(0.35, Math.min(1.35, Math.pow(10, db / 28)));
    }
  }
  return 1;
}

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
  onAuditionJoin?: (start: number, end: number) => void;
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
    liveUpdateEdl,
    commitEdl,
    mergeTrackClips,
    sendChat,
    setDockTab,
  } = useStudio();
  const [menu, setMenu] = useState<TrackMenuAt | null>(null);
  const deleteTrack = (track: Track) => {
    if (!edl || track.role === "base_ambience" || !window.confirm(`Excluir a camada "${track.name}" deste projeto?`)) return;
    commitEdl({ ...edl, tracks: edl.tracks.filter(tr => tr.id !== track.id) }).catch(() => {});
  };
  const openMenu = (event: React.MouseEvent, track: Track | undefined) => {
    event.preventDefault();
    if (track && edl) setMenu({ x: event.clientX, y: event.clientY, track, number: edl.tracks.indexOf(track) + 1 });
  };

  const edl = project?.edl ?? null;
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
  const [moving, setMoving] = useState<{ track: string; clip: string; start: number }>();
  const [mergeBusy, setMergeBusy] = useState(false);
  const [clipMessage, setClipMessage] = useState<{ text: string; error: boolean }>();
  const dragRef = useRef<{ project: string; track: string; clip: string; anchor: number; left: number; start?: number } | null>(null);
  // Seleção retangular em várias faixas (6.11.36), Alt + arrastar copia e bordas aparam os clipes.
  const [sel, setSel] = useState<{ tracks: string[]; start: number; end: number; clips: string[] } | null>(null);
  const [copyTo, setCopyTo] = useState<number | null>(null);
  const [marquee, setMarquee] = useState<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  const [hoverMove, setHoverMove] = useState<"move" | "trim" | null>(null);
  const boxRef = useRef<{ x: number; y: number; anchor: number; copy: boolean; moved?: boolean } | null>(null);
  const [trim, setTrim] = useState<{ edge: "left" | "right"; ids: string[]; delta: number } | null>(null);
  const trimRef = useRef<{ edge: "left" | "right"; ids: string[]; x: number; lo: number; hi: number; delta: number; moved?: boolean } | null>(null);
  // Alt+arrastar um clipe: copia para a mesma camada ou outra; Ctrl+C / Ctrl+V entre camadas (6.11.38).
  const [group, setGroup] = useState<{ ids: string[]; dt: number; dRow: number; copy: boolean } | null>(null);
  const groupRef = useRef<{ ids: string[]; x: number; row: number; lim: ReturnType<typeof groupLimits>; dt: number; dRow: number; moved?: boolean } | null>(null);
  const clipboardRef = useRef<{ row: number; seg: Segment }[]>([]);
  const [timecodeDraft, setTimecodeDraft] = useState<string | null>(null);
  const [durationOpen, setDurationOpen] = useState<{ left: number; top: number } | false>(false);
  const movedRef = useRef(false);
  const selectedTrack = edl?.tracks.find(track => track.id === selectedTrackId);
  const selectedClip = selectedTrack?.segments.find(clip => clip.segment_id === selectedSegmentId);
  const keys = chosen?.project === edl?.project_id && chosen?.track === selectedTrackId
    ? chosen?.keys.filter(key => selectedTrack?.segments.some(clip => clip.segment_id === key)) ?? [] : [];
  const baseEdl = edl && group ? placeGroup(edl, group.ids, group.dt, group.dRow, group.copy).edl : edl;
  const drawingEdl = baseEdl && (moving || trim) ? {
    ...baseEdl, tracks: baseEdl.tracks.map(track => ({
      ...track, segments: track.segments.map(clip => moving && track.id === moving.track && clip.segment_id === moving.clip
        ? moveClip(clip, moving.start)
        : trim?.ids.includes(clip.segment_id) ? trimClip(clip, trim.edge, trim.delta) : clip),
    })),
  } : baseEdl;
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
  const minLaneHeight = compact ? 48 : 92;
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
    ctx.fillStyle = "#161a18";
    ctx.fillRect(0, 0, rect.width, rect.height);

    const tracks = drawingEdl?.tracks ?? [];
    const laneH = tracks.length > 0 ? (rect.height - 8) / tracks.length : rect.height;

    tracks.forEach((t, ti) => {
      const ov = overviews.find((o) => o.track_id === t.id);
      const col = trackAccent(ti);
      ctx.fillStyle = col;
      ctx.globalAlpha = t.mute ? 0.18 : 0.68;
      const yBase = 4 + ti * laneH;
      if (ov && ov.points.length > 0) {
        const step = rect.width / ov.points.length;
        for (let i = 0; i < ov.points.length; i += 2) {
          const h = Math.max(1.5, ov.points[i] * (laneH - 2));
          ctx.fillRect(i * step, yBase + (laneH - h) * 0.5, Math.max(1.5, step * 1.8), h);
        }
      } else {
        t.segments.forEach((seg) => {
          const x0 = (seg.timeline_start_sec / totalSec) * rect.width;
          const x1 = (seg.timeline_end_sec / totalSec) * rect.width;
          ctx.fillRect(x0, yBase + 2, Math.max(2, x1 - x0), Math.max(2, laneH - 4));
        });
      }
      if (ti > 0) {
        ctx.globalAlpha = 0.55;
        ctx.fillStyle = "#2a312f";
        ctx.fillRect(0, yBase, rect.width, 0.5);
      }
    });

    // Janela do Viewport + alças laterais de redimensionamento
    ctx.globalAlpha = 1;
    const vx0 = (viewStartSec / totalSec) * rect.width;
    const vx1 = (viewEndSec / totalSec) * rect.width;
    const vw = Math.max(14, vx1 - vx0);

    roundRectPath(ctx, vx0, 2, vw, rect.height - 4, 4);
    ctx.fillStyle = "rgba(127, 208, 189, 0.16)";
    ctx.fill();
    ctx.strokeStyle = "#7fd0bd";
    ctx.lineWidth = 1.4;
    ctx.stroke();

    // Grips esquerdo e direito
    ctx.fillStyle = "#96e2cf";
    roundRectPath(ctx, vx0 + 1, 6, 3, rect.height - 12, 1.5);
    ctx.fill();
    roundRectPath(ctx, vx0 + vw - 4, 6, 3, rect.height - 12, 1.5);
    ctx.fill();

    // Playhead no minimap
    const px = (playheadSec / totalSec) * rect.width;
    ctx.strokeStyle = "#f0f4f2";
    ctx.lineWidth = 1.25;
    ctx.beginPath();
    ctx.moveTo(px, 0);
    ctx.lineTo(px, rect.height);
    ctx.stroke();
  }, [edl, overviews, viewStartSec, viewEndSec, playheadSec, totalSec, drawingSize, theme]);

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
      .find(step => step >= span / Math.max(2, rect.width / 88)) ?? 7200;

    ctx.fillStyle = laneBg;
    ctx.fillRect(0, RULER_H, rect.width, Math.max(0, rect.height - RULER_H));

    const scrollTop = laneViewport.top;
    const tracks = drawingEdl?.tracks ?? [];

    // 1. Fundos de faixa + grade vertical alinhada à régua (estética Ambient Town)
    tracks.forEach((trk, ti) => {
      const lh = laneHeights[ti] ?? laneHeight;
      const yTop = laneTops[ti] - scrollTop;
      if (yTop + lh <= RULER_H || yTop >= rect.height) return;
      const stroke = trackAccent(ti);
      ctx.fillStyle = ti % 2 === 1 ? laneBgAlt : laneBg;
      ctx.fillRect(0, yTop, rect.width, lh);
      ctx.fillStyle = trk.id === selectedTrackId ? "rgba(127, 208, 189, 0.045)" : stroke + "0A";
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
        const inset = Math.max(3, Math.min(6, lh * .08));
        const clipY = yTop + inset;
        const clipH = lh - 2 * inset;
        const headerH = clipH >= 48 ? 21 : 0; // faixa do nome, sem fundo próprio
        const boxed = !!sel?.clips.includes(seg.segment_id);
        const isSel = boxed || seg.segment_id === selectedSegmentId || (trk.id === selectedTrackId && keys.includes(seg.segment_id));

        // 1. Corpo arredondado (5 px) com clipping interno + filete superior de cor
        ctx.save();
        roundRectPath(ctx, x0, clipY, w, clipH, 4);
        ctx.fillStyle = "#0c1017";
        ctx.fill();
        ctx.fillStyle = col.fill;
        ctx.fill();
        ctx.clip();

        ctx.fillStyle = col.stroke;
        ctx.globalAlpha = trk.mute ? 0.35 : 0.85;
        ctx.fillRect(x0, clipY, w, 2);
        ctx.globalAlpha = 1;

        // 3. Waveform contínua 1px anti-aliased baseada em clip.peaks reais
        const clip = project?.clips?.[seg.source_clip_id];
        const peaks = clip?.peaks && clip.peaks.length > 0 ? clip.peaks : null;
        const clipDur = clip?.duration_sec ?? Math.max(1, seg.source_end_sec);
        const channels = clip?.stereo && clipH>=78 ? clip.stereo : [peaks]
        const height=(clipH-headerH)/channels.length
        if(headerH){ctx.fillStyle='#0003';ctx.fillRect(x0,clipY,w,headerH)}
        const dtPerPx=span/Math.max(1,rect.width)
        channels.forEach((envelope,channel)=>{
          const mid=clipY+headerH+(channel+.5)*height
          ctx.fillStyle='#ffffff33'
          ctx.fillRect(x0,Math.floor(mid),w,1)
          ctx.fillStyle=stroke
          ctx.globalAlpha=trk.mute?.32:.93
          for(let px=Math.ceil(x0);px<x1;px++){
            const sec=viewStartSec+(px+.5)*dtPerPx
            const peak=envelope ? sampleClipPeak(envelope,clipDur,seg,sec,dtPerPx) :
                ov?.points[Math.floor(sec/totalSec*ov.points.length)]??0
            const h=Math.max(.35,Math.min(1,Math.pow(waveDisplay(peak*evalAutomationGainFactor(seg,sec)),3))*(height/2-2))
            ctx.fillRect(px,mid-h,1,2*h)
          }
          ctx.globalAlpha=1
          if(channels.length===2&&w>85){
            ctx.fillStyle='#0c111bce';ctx.fillRect(x0+3,mid-7,13,14)
            ctx.fillStyle='#f2f8ff';ctx.font='10px Segoe UI';ctx.fillText(channel?'R':'L',x0+7,mid+3)
          }
        })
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

        // 5. Curva de automação luminosa
        if (seg.automation_points && seg.automation_points.length >= 2) {
          ctx.strokeStyle = "#f9dc75";
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          seg.automation_points.forEach((pt, pi) => {
            const px = toX(pt.time_sec);
            const normDb = Math.max(0, Math.min(1, (pt.gain_db + 18) / 22));
            const py = clipY + clipH - 8 - normDb * (clipH - headerH - 14);
            if (pi === 0) ctx.moveTo(px, py);
            else ctx.lineTo(px, py);
          });
          ctx.stroke();
        }

        // 6. Texto e badge no cabeçalho translúcido
        const fxBadges = getTrackFxBadges(trk.dsp_chain);
        if (w > 64 && headerH) {
          const clipName = clip ? (ptNames[clip.filename] ?? localClipLabel(clip.filename)) : seg.source_clip_id;
          const label =
            seg.remix_mode === "OneShot_Event"
              ? `${clipName}`
              : `${clipName} · [${fmtMmSs(seg.source_start_sec)}–${fmtMmSs(seg.source_end_sec)}]`;
          ctx.fillStyle = "rgba(235, 243, 240, 0.92)";
          ctx.font = "500 11px 'Jost', 'SF Pro Text', 'Inter', 'Segoe UI Variable', sans-serif";
          const maxLabelW = w - (w > 220 && fxBadges.length > 0 ? 110 : 14);
          const maxChars = Math.max(6, Math.floor(maxLabelW / 6.2));
          ctx.fillText(label.slice(0, maxChars), x0 + 8, clipY + 14);

          if (w > 220 && fxBadges.length > 0) {
            const fxLabel = fxBadges.slice(0, 2).join(" · ");
            ctx.font = "600 9.5px 'JetBrains Mono', 'SF Mono', Consolas, monospace";
            const badgeW = ctx.measureText(fxLabel).width + 10;
            if (badgeW < w * 0.45) {
              const bxRight = x0 + w - badgeW - 6;
              roundRectPath(ctx, bxRight, clipY + 4, badgeW, 13, 3);
              ctx.fillStyle = "rgba(16, 20, 18, 0.78)";
              ctx.fill();
              ctx.fillStyle = "#7fd0bd";
              ctx.fillText(fxLabel, bxRight + 5, clipY + 13.5);
            }
          }
        }
        ctx.restore();

        // Borda nítida arredondada
        roundRectPath(ctx, x0 + .5, clipY + .5, w - 1, clipH - 1, 5);
        // Clipe pego pela seleção retangular: fica claro e com borda branca, como no Audition.
        if (boxed) { ctx.fillStyle = "rgba(127, 208, 189, 0.16)"; ctx.fill(); }
        ctx.strokeStyle = boxed ? "#FFFFFF" : isSel ? "#7fd0bd" : col.border;
        ctx.lineWidth = isSel ? 1.5 : 1;
        ctx.stroke();

      });

      // Emenda: área da transição bem sutil e um losango no meio da faixa.
      for (const join of joins) {
        if (join.end < viewStartSec || join.start > viewEndSec) continue;
        const x = toX(join.start);
        const width = toX(join.end) - x;
        const inset = Math.max(3, Math.min(6, lh * .08));
        ctx.fillStyle = col.stroke;
        ctx.globalAlpha = 0.14;
        ctx.fillRect(x, yTop + inset, Math.max(1, width), lh - 2 * inset);
        ctx.globalAlpha = 1;
        const cx = x + Math.max(0, width) / 2;
        const cy = yTop + lh / 2;
        const r = Math.max(3.5, Math.min(5.5, lh * .07));
        const selected = trk.segments.some(seg => seg.segment_id === selectedSegmentId && (seg.segment_id === join.incomingId || seg.segment_id === join.outgoingId));
        ctx.beginPath();
        ctx.moveTo(cx, cy - r); ctx.lineTo(cx + r, cy); ctx.lineTo(cx, cy + r); ctx.lineTo(cx - r, cy); ctx.closePath();
        ctx.fillStyle = selected ? "#7fd0bd" : rulerBg;
        ctx.fill();
        ctx.strokeStyle = selected ? "#FFFFFF" : col.stroke;
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }

      if (sel?.tracks.includes(trk.id)) {
        if (copyTo !== null) {
          const c0 = toX(copyTo), c1 = toX(copyTo + sel.end - sel.start);
          ctx.fillStyle = "rgba(127, 208, 189, 0.20)";
          ctx.fillRect(c0, yTop, c1 - c0, lh);
          ctx.setLineDash([4, 3]);
          ctx.strokeStyle = "#7fd0bd";
          ctx.strokeRect(c0 + .5, yTop + 1.5, Math.max(1, c1 - c0 - 1), lh - 3);
          ctx.setLineDash([]);
        }
      }
    });

    // A régua é pintada por último para ficar fixa sobre as faixas durante a rolagem.
    ctx.fillStyle = rulerBg;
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
      if (x + 30 < rect.width) ctx.fillText(span <= 600 ? fmtMmSs(t) : fmtRuler(t), x + 4, 16);
      // Subdivisão intermediária sutil
      const midX = Math.round(toX(t + stepSec * 0.5)) + 0.5;
      if (midX > 0 && midX < rect.width) {
        ctx.moveTo(midX, 23);
        ctx.lineTo(midX, RULER_H);
      }
    }
    ctx.stroke();
  }, [drawingEdl, edl, overviews, viewStartSec, viewEndSec, selectedSegmentId, selectedTrackId, chosen, project?.clips, totalSec, compact, laneHeight, laneScale, sel, copyTo, laneViewport, drawingSize, theme]);

  function clipAt(clientX: number, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || !edl || clientY - rect.top < RULER_H) return null;
    const time = secFromClientX(clientX);
    const y = clientY - rect.top + laneViewport.top;
    const track = edl.tracks[laneTops.findIndex((top, i) => i < laneHeights.length && y >= top && y < laneTops[i + 1])];
    if (!track) return null;
    const clip = track.segments.filter(s => time >= s.timeline_start_sec && time <= s.timeline_end_sec)
      .sort((a, b) => b.timeline_start_sec - a.timeline_start_sec)[0];
    return { track, clip, time };
  }

  /** Faixa do nome no topo do clipe: arrastar ali move o clipe; no resto do corpo seleciona um trecho. */
  function inMoveZone(track: Track, clientY: number) {
    const rect = canvasRef.current?.getBoundingClientRect();
    const index = edl?.tracks.indexOf(track) ?? -1;
    if (!rect || index < 0) return false;
    const lh = laneHeights[index];
    const inset = Math.max(3, Math.min(6, lh * .08));
    const y = clientY - rect.top + laneViewport.top - laneTops[index];
    return y < inset + Math.max(16, (lh - 2 * inset) * .3);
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
    const current = useStudio.getState().project?.edl;
    if (!current || current.project_id !== edl?.project_id) return;
    const track = current.tracks.find(item => item.id === trackId);
    if (!track) return;
    setClipMessage(undefined);
    try {
      const next = update(track, current).sort((a, b) => a.timeline_start_sec - b.timeline_start_sec);
      void commitEdl({ ...current, tracks: current.tracks.map(item => item.id === trackId
        ? { ...item, segments: next } : item) }).catch(cause => setClipMessage({ text: String(cause), error: true }));
    } catch (cause) {
      setClipMessage({ text: cause instanceof Error ? cause.message : String(cause), error: true });
    }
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
      const clip = track.segments.find(item => item.segment_id === selectedClip.segment_id && contains(item))
        ?? track.segments.find(contains);
      if (!clip) throw new Error("Posicione o cursor dentro de um clipe da faixa selecionada.");
      const [left, right] = splitClip(clip, playheadSec, current.sample_rate);
      selectItem(track.id, right.segment_id);
      return track.segments.flatMap(item => item.segment_id === clip.segment_id ? [left, right] : [item]);
    });
  }

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.altKey || mergeBusy || !edl) return;
      const target = event.target;
      if (target instanceof HTMLElement && (target.isContentEditable || target.closest("input,textarea,select,[role=textbox]"))) return;
      const state = useStudio.getState();
      if (state.settingsOpen || state.exportOpen) return;
      const modifier = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();
      if (key === "escape") { setSel(null); setDurationOpen(false); return; }
      if ((key === "delete" || key === "backspace") && !modifier) {
        // Apaga os clipes selecionados (retângulo ou clique), um passo de desfazer.
        const ids = sel?.clips.length ? sel.clips : keys.length ? keys : selectedSegmentId ? [selectedSegmentId] : [];
        if (!ids.length) return;
        event.preventDefault();
        editTracks(track => track.segments.some(seg => ids.includes(seg.segment_id))
          ? track.segments.filter(seg => !ids.includes(seg.segment_id)) : null);
        setSel(null);
        setChosen(undefined);
        return;
      }
      if (modifier && (key === "c" || key === "x") && !event.repeat) {
        // Copia os clipes selecionados (retângulo ou clique); Ctrl+X também tira da timeline.
        const ids = sel?.clips.length ? sel.clips : keys.length ? keys : selectedSegmentId ? [selectedSegmentId] : [];
        if (!ids.length) return;
        event.preventDefault();
        clipboardRef.current = edl.tracks.flatMap((track, row) => track.segments.filter(seg => ids.includes(seg.segment_id)).map(seg => ({ row, seg })));
        setClipMessage({ text: `${ids.length} clipe(s) copiado(s). Escolha a camada, posicione o cursor e Ctrl+V.`, error: false });
        if (key === "x") { editTracks(track => track.segments.some(seg => ids.includes(seg.segment_id)) ? track.segments.filter(seg => !ids.includes(seg.segment_id)) : null); setSel(null); }
        return;
      }
      if (modifier && key === "v" && !event.repeat && clipboardRef.current.length) {
        // Cola no cursor, a partir da camada escolhida; várias camadas mantêm a distância entre elas.
        event.preventDefault();
        const items = clipboardRef.current;
        const first = Math.min(...items.map(item => item.seg.timeline_start_sec));
        const end = Math.max(...items.map(item => item.seg.timeline_end_sec));
        const top = Math.min(...items.map(item => item.row));
        const chosenRow = edl.tracks.findIndex(track => track.id === selectedTrackId);
        const dRow = (chosenRow < 0 ? top : chosenRow) - top;
        const dt = frameTime(Math.max(0, Math.min(edl.total_duration_sec - (end - first), playheadSec)) - first, edl.sample_rate);
        const pasted = items.map(item => ({ row: Math.max(0, Math.min(edl.tracks.length - 1, item.row + dRow)),
          seg: { ...moveClip(item.seg, item.seg.timeline_start_sec + dt), segment_id: `seg_${crypto.randomUUID().replaceAll("-", "")}` } }));
        editTracks((track, current) => {
          const row = current.tracks.indexOf(track);
          const mine = pasted.filter(item => item.row === row).map(item => item.seg);
          return mine.length ? [...track.segments, ...mine] : null;
        });
        setSel(null);
        return;
      }
      if (modifier && key === "z" && !event.repeat) {
        event.preventDefault();
        const action = event.shiftKey ? state.redoEdl : state.undoEdl;
        void action().catch(cause => setClipMessage({ text: String(cause), error: true }));
      } else if (modifier && key === "k" && !event.shiftKey && !event.repeat && selectedClip) {
        event.preventDefault();
        splitSelection();
      } else if (!modifier && (key === "+" || key === "=" || key === "-" || key === "−")) {
        event.preventDefault();
        zoom(key === "-" || key === "−" ? 2 : .5);
      }
    };
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  });

  function duplicateSelection() {
    if (!selectedTrack || selectedClip?.remix_mode !== "Direct") return;
    editClips(selectedTrack.id, (track, current) => {
      const length = clipLength(selectedClip);
      const start = playheadSec > selectedClip.timeline_start_sec + .016
        ? playheadSec : selectedClip.timeline_end_sec - Math.min(4, length * .4);
      if (start + length > current.total_duration_sec + 1 / current.sample_rate) {
        throw new Error("Posicione o cursor onde o clipe duplicado caiba na sessão.");
      }
      const copied = {
        ...moveClip(selectedClip, frameTime(start, current.sample_rate)),
        segment_id: `seg_${crypto.randomUUID().replaceAll("-", "")}`,
      };
      selectItem(track.id, copied.segment_id);
      return [...track.segments, copied];
    });
  }

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const canvas = e.currentTarget;
    const y = e.clientY - canvas.getBoundingClientRect().top;
    if (y <= RULER_H) {
      e.preventDefault();
      canvas.setPointerCapture(e.pointerId);
      scrubbingRef.current = true;
      didScrubRef.current = true;
      setIsScrubbing(true);
      setPlayhead(secFromClientX(e.clientX));
      onScrub?.(secFromClientX(e.clientX), "start");
      return;
    }
    didScrubRef.current = false;
    movedRef.current = false;
    if (mergeBusy || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const edge = !e.altKey && edl ? edgeAt(e.clientX, e.clientY) : null;
    if (edge && edl) {
      // Borda de um clipe da seleção: todos os selecionados aparam juntos, como no Audition.
      const group = sel?.clips.includes(edge.seg.segment_id) ? sel.clips : [edge.seg.segment_id];
      const segs = edl.tracks.flatMap(track => track.segments).filter(seg => group.includes(seg.segment_id) && seg.remix_mode !== "OneShot_Event");
      let lo = -Infinity, hi = Infinity;
      for (const seg of segs) {
        const [a, b] = trimLimits(seg, edge.edge, project?.clips?.[seg.source_clip_id]?.duration_sec, totalSec);
        lo = Math.max(lo, a); hi = Math.min(hi, b);
      }
      trimRef.current = { edge: edge.edge, ids: segs.map(seg => seg.segment_id), x: e.clientX, lo, hi, delta: 0 };
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    const hit = clipAt(e.clientX, e.clientY);
    if (!hit || !edl) return;
    if (e.altKey && hit.clip) {
      // Alt sobre um clipe: copia ele (ou todos os selecionados, se ele estiver na seleção).
      const ids = sel?.clips.includes(hit.clip.segment_id) ? sel.clips : [hit.clip.segment_id];
      groupRef.current = { ids, x: e.clientX, row: edl.tracks.indexOf(hit.track), lim: groupLimits(edl, ids), dt: 0, dRow: 0 };
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    const inSel = !!sel?.tracks.includes(hit.track.id) && hit.time >= sel.start && hit.time <= sel.end;
    if (e.altKey || !hit.clip || !inMoveZone(hit.track, e.clientY)) {
      if (e.altKey && !inSel) return;
      boxRef.current = { x: e.clientX, y: e.clientY, anchor: hit.time, copy: e.altKey };
      canvas.setPointerCapture(e.pointerId);
      return;
    }
    dragRef.current = { project: edl.project_id, track: hit.track.id, clip: hit.clip.segment_id,
      anchor: e.clientX, left: hit.clip.timeline_start_sec };
    canvas.setPointerCapture(e.pointerId);
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    setHoverRuler(e.clientY - rect.top <= RULER_H);
    if (scrubbingRef.current) {
      setPlayhead(secFromClientX(e.clientX));
      onScrub?.(secFromClientX(e.clientX), "move");
      return;
    }
    const tr = trimRef.current;
    if (tr) {
      const dx = e.clientX - tr.x;
      if (!tr.moved && Math.abs(dx) < 3) return;
      tr.moved = true;
      const secondsPerPixel = (viewEndSec - viewStartSec) / Math.max(1, rect.width);
      tr.delta = frameTime(Math.max(tr.lo, Math.min(tr.hi, dx * secondsPerPixel)), edl?.sample_rate ?? 48000);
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
      const single = gr.ids.length === 1 && edl.tracks.flatMap(t => t.segments).find(seg => seg.segment_id === gr.ids[0]);
      const target = edl.tracks[edl.tracks.findIndex(t => t.segments.some(seg => seg.segment_id === gr.ids[0])) + gr.dRow];
      if (single && target) {
        // Um clipe só: encaixa nas bordas do vizinho com sobreposição, que vira crossfade automático.
        const snap = Math.max(.025, Math.min(4, secondsPerPixel * 8));
        dt = placeClip(edl, target, { ...single, segment_id: "_copy" }, single.timeline_start_sec + dt, snap) - single.timeline_start_sec;
      }
      gr.dt = frameTime(dt, edl.sample_rate);
      if (pointerFrame.current === null) {
        pointerFrame.current = requestAnimationFrame(() => {
          pointerFrame.current = null;
          const latest = groupRef.current;
          if (latest) setGroup({ ids: latest.ids, dt: latest.dt, dRow: latest.dRow, copy: true });
        });
      }
      return;
    }
    const box = boxRef.current;
    if (box) {
      if (!box.moved && Math.hypot(e.clientX - box.x, e.clientY - box.y) < 4) return;
      box.moved = true;
      if (box.copy && sel) {
        const time = secFromClientX(e.clientX);
        setCopyTo(Math.max(0, Math.min(totalSec - (sel.end - sel.start), sel.start + time - box.anchor)));
      } else if (!box.copy) {
        setMarquee({ x0: box.x - rect.left, y0: box.y - rect.top, x1: e.clientX - rect.left, y1: e.clientY - rect.top });
      }
      return;
    }
    if (!scrubbingRef.current && !dragRef.current) {
      if (edgeAt(e.clientX, e.clientY)) setHoverMove("trim");
      else {
        const hit = clipAt(e.clientX, e.clientY);
        setHoverMove(hit?.clip && inMoveZone(hit.track, e.clientY) ? "move" : null);
      }
    }
    const drag = dragRef.current;
    const dx = e.clientX - (drag?.anchor ?? e.clientX);
    if (!drag || !edl || drag.project !== edl.project_id || (drag.start === undefined && Math.abs(dx) < 4)) return;
    const track = edl.tracks.find(item => item.id === drag.track);
    const clip = track?.segments.find(item => item.segment_id === drag.clip);
    if (!track || !clip) return;
    const secondsPerPixel = (viewEndSec - viewStartSec) / Math.max(1, rect.width);
    const snap = Math.max(.025, Math.min(4, secondsPerPixel * 8));
    drag.start = placeClip(edl, track, clip, drag.left + dx * secondsPerPixel, snap);
    if (pointerFrame.current === null) {
      pointerFrame.current = requestAnimationFrame(() => {
        pointerFrame.current = null;
        const latest = dragRef.current;
        if (latest?.start !== undefined) setMoving({ track: latest.track, clip: latest.clip, start: latest.start });
      });
    }
  };

  const handleCanvasPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const gr = groupRef.current;
    if (gr) {
      groupRef.current = null;
      setGroup(null);
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      if (!gr.moved || e.type === "pointercancel") return;
      movedRef.current = true;
      const current = useStudio.getState().project?.edl;
      if (!current || current.project_id !== edl?.project_id) return;
      const placed = placeGroup(current, gr.ids, gr.dt, gr.dRow, true);
      void commitEdl(placed.edl).catch(cause => setClipMessage({ text: String(cause), error: true }));
      setSel(null);
      const to = placed.edl.tracks.find(track => track.segments.some(seg => seg.segment_id === placed.ids[0]));
      if (to) { setChosen({ project: current.project_id, track: to.id, keys: placed.ids.filter(id => to.segments.some(seg => seg.segment_id === id)) }); selectItem(to.id, placed.ids[0]); }
      return;
    }
    const tr = trimRef.current;
    if (tr) {
      trimRef.current = null;
      if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
      setTrim(null);
      if (!tr.moved) return;
      movedRef.current = true;
      if (e.type !== "pointercancel" && tr.delta) {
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
      const to = copyTo;
      setCopyTo(null);
      const area = marquee;
      setMarquee(null);
      if (!box.moved || e.type === "pointercancel") return;
      movedRef.current = true;
      if (box.copy) {
        if (sel && to !== null) {
          const { start, end, tracks } = sel;
          editTracks((track, current) => tracks.includes(track.id)
            ? [...track.segments, ...copyRange(track, start, end, to, current.sample_rate)] : null);
          setSel({ tracks, start: to, end: to + end - start, clips: [] });
        }
        return;
      }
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
          if (tracks.length === 1) {
            setChosen({ project: edl.project_id, track: tracks[0].id, keys: clips });
            if (clips[0]) selectItem(tracks[0].id, clips[0]);
          }
        }
      }
      return;
    }
    const drag = dragRef.current;
    dragRef.current = null;
    setMoving(undefined);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    if (drag?.start !== undefined) {
      movedRef.current = true;
      if (e.type === "pointercancel" || drag.project !== edl?.project_id) return;
      const start = drag.start;
      selectItem(drag.track, drag.clip);
      setChosen({ project: drag.project, track: drag.track, keys: [drag.clip] });
      editClips(drag.track, track => track.segments.map(clip =>
        clip.segment_id === drag.clip ? moveClip(clip, start) : clip));
      return;
    }
    if (!scrubbingRef.current) return;
    scrubbingRef.current = false;
    setIsScrubbing(false);
    if (e.type !== "pointercancel") {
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
    setSel(null);
    const hit = clipAt(e.clientX, e.clientY);
    if (!hit) return;
    const id = hit.clip?.segment_id;
    let next = id ? [id] : [];
    if (id && (e.ctrlKey || e.metaKey || e.shiftKey) && hit.track.id === selectedTrackId) {
      const previous = keys.length ? keys : selectedSegmentId ? [selectedSegmentId] : [];
      next = previous.includes(id) ? previous.filter(key => key !== id) : [...previous, id];
    }
    setChosen({ project: edl.project_id, track: hit.track.id, keys: next });
    selectItem(hit.track.id, id ?? hit.track.segments[0]?.segment_id ?? null);
    setPlayhead(hit.time);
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

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const span = viewEndSec - viewStartSec;
    const factor = e.deltaY > 0 ? 1.25 : 0.78;
    const newSpan = Math.max(minSpan, Math.min(totalSec, span * factor));
    const center = Math.max(viewStartSec, Math.min(viewEndSec, playheadSec || (viewStartSec + viewEndSec) / 2));
    const ns = Math.max(0, Math.min(totalSec - newSpan, center - newSpan * 0.5));
    setViewport(ns, ns + newSpan);
  };

  const applyTrackUpdate = (trackId: string, fn: (t: Track) => Track, commit: boolean) => {
    if (!edl) return;
    const next: Edl = {
      ...edl,
      tracks: edl.tracks.map((t) => (t.id === trackId ? fn(t) : t)),
    };
    if (commit) {
      commitEdl(next).catch(() => {});
    } else {
      liveUpdateEdl(next);
    }
  };

  const zoomOutAll = () => setViewport(0, totalSec);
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
    return { left: `clamp(132px, ${center * 100}%, calc(100% - 132px))`, top: Math.max(RULER_H + 2, top - 34), transform: "translateX(-50%)" };
  })();

  return (
    <div className={"timeline-area at-timeline" + (compact ? " timeline-compact" : "")}>
      <div className="timeline-navigation">
        <input className="timeline-timecode mono" aria-label="Tempo do cursor (h:mm:ss.mmm). Digite um tempo e Enter para ir até ele."
          title="Tempo do cursor. Clique, digite um tempo (ex.: 1:03.098) e Enter."
          value={timecodeDraft ?? fmtClock(playheadSec)}
          onFocus={event => { setTimecodeDraft(fmtClock(playheadSec)); event.target.select(); }}
          onMouseUp={event => { if (event.currentTarget.selectionStart === event.currentTarget.selectionEnd && timecodeDraft === fmtClock(playheadSec)) { event.preventDefault(); event.currentTarget.select(); } }}
          onChange={event => setTimecodeDraft(event.target.value)}
          onBlur={() => setTimecodeDraft(null)}
          onKeyDown={event => {
            if (event.key === "Escape") { setTimecodeDraft(null); event.currentTarget.blur(); return; }
            if (event.key !== "Enter") return;
            const parts = (timecodeDraft ?? "").replace(",", ".").split(":").map(Number);
            if (parts.length <= 3 && parts.every(n => Number.isFinite(n) && n >= 0)) {
              const sec = Math.max(0, Math.min(totalSec, parts.reduce((total, n) => total * 60 + n, 0)));
              setPlayhead(sec);
              // Tocando: o som pula junto. Pausado: só o cursor anda, como no Audition.
              if (useStudio.getState().isPlaying) onScrub?.(sec, "end");
            }
            setTimecodeDraft(null);
            event.currentTarget.blur();
          }} />
        <div className="minimap-wrap">
          <canvas
            ref={minimapRef}
            onPointerDown={handleMinimapPointerDown}
            onPointerMove={handleMinimapPointerMove}
            onPointerUp={handleMinimapPointerUp}
            onPointerCancel={handleMinimapPointerUp}
            style={{ width: "100%", height: "100%", display: "block", cursor: miniCursor, touchAction: "none" }}
            title="Arraste a janela, redimensione pelas bordas ou dê duplo-clique para ver tudo"
          />
        </div>
        <div className="timeline-zoom-controls" role="group" aria-label="Zoom horizontal da timeline">
          <button type="button" onClick={() => zoom(.5)} disabled={viewSpan <= minSpan + .001}
            aria-label="Ampliar zoom horizontal" title="Ampliar zoom horizontal">+</button>
          <output className="timeline-visible-span" title="Duração visível na régua">{fmtHms(viewSpan)}</output>
          <button type="button" onClick={() => zoom(2)} disabled={viewSpan >= totalSec - .001}
            aria-label="Diminuir zoom horizontal" title="Diminuir zoom horizontal">−</button>
          <button type="button" onClick={zoomOutAll} disabled={viewSpan >= totalSec - .001}>Ver tudo</button>
          <span className="timeline-duration">
            <button type="button" aria-expanded={!!durationOpen} title="Duração final do áudio exportado"
              onClick={event => {
                const r = event.currentTarget.getBoundingClientRect();
                setDurationOpen(open => open ? false : { left: Math.max(8, r.right - 250), top: r.bottom + 6 });
              }}>Duração {fmtHms(totalSec)}</button>
            {durationOpen && edl && <form className="pv-ctx timeline-duration-pop" style={durationOpen} onSubmit={event => {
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
            </form>}
          </span>
        </div>
      </div>

      <TimelineTrackScroll
        laneHeight={laneHeight} baseLaneHeight={baseLaneHeight} minLaneHeight={lowestLaneHeight} maxLaneHeight={maxLaneHeight}
        trackCount={trackCount} laneWeights={laneScales} trackColors={(edl?.tracks ?? []).map((_, index) => trackAccent(index))} rulerHeight={RULER_H} compact={compact} expanded={expanded || fitTracks} onLaneHeight={setLaneHeight}
        onViewport={onLaneViewport}
      >
        <div className="track-headers" style={{ height: trackContentHeight }}>
          <div
            className="timeline-track-ruler"
            style={{
              height: RULER_H,
            }}
          >
            <span className="tl-ruler-left">
              <span>Camadas</span>
              <span className="tl-ruler-count">{String(trackCount).padStart(2, "0")}</span>
            </span>
            <span className="timeline-lane-size" role="group" aria-label="Altura das camadas">
              <button type="button" title="Camadas mais baixas" aria-label="Camadas mais baixas" disabled={laneHeight <= lowestLaneHeight} onClick={() => resizeLanes(-16)}>−</button>
              <button type="button" title="Mostrar todas as camadas" onClick={() => setLaneHeight(fitLaneHeight)}>Ajustar</button>
              <button type="button" title="Camadas mais altas" aria-label="Camadas mais altas" disabled={laneHeight >= maxLaneHeight} onClick={() => resizeLanes(16)}>+</button>
            </span>
            {onAddLayer && <button className="timeline-add-layer" type="button"
              aria-label="Criar nova camada" title="Criar nova camada" aria-haspopup="dialog"
              disabled={addLayerDisabled} onClick={onAddLayer}>+</button>}
          </div>
          {(edl?.tracks ?? []).map((t, ti) => {
            const col = trackAccent(ti);
            const sel = t.id === selectedTrackId;
            const fxBadges = getTrackFxBadges(t.dsp_chain);
            const numLabel = String(ti + 1).padStart(2, "0");
            const lh = laneHeights[ti];
            return (
              <div
                key={t.id}
                className={`track-header ${sel ? "selected" : ""}${t.mute ? " is-muted" : ""}${lh < 44 ? " track-header-tight" : ""}`}
                style={{ height: lh }}
                onContextMenu={e => openMenu(e, t)}
                onClick={() => { setChosen(undefined); selectItem(t.id, t.segments[0]?.segment_id ?? null); }}
              >
                <div className="track-color-bar" style={{ background: col }} />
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
                <div className="pv-th-top">
                  <span
                    className="pv-th-num mono"
                    style={{ color: col, borderColor: `${col}66` }}
                    title={`Faixa ${numLabel}: use este número com o Diretor`}
                  >
                    {numLabel}
                  </span>
                  <span className="pv-th-name" title={`Faixa ${numLabel} · ${t.name}`}>{t.name}</span>
                  <span className="pv-th-db mono">{t.gain_db > 0 ? "+" : t.gain_db < 0 ? "−" : ""}{Math.abs(t.gain_db).toFixed(1)} dB</span>
                </div>
                <div className="pv-th-row">
                  <button type="button" className={`ms-btn ${t.mute ? "mute-on" : ""}`} aria-pressed={!!t.mute} title="Mutar faixa"
                    onClick={(e) => { e.stopPropagation(); applyTrackUpdate(t.id, (tr) => ({ ...tr, mute: !tr.mute }), true); }}>M</button>
                  <button type="button" className={`ms-btn ${t.solo ? "solo-on" : ""}`} aria-pressed={!!t.solo} title="Solar faixa"
                    onClick={(e) => { e.stopPropagation(); applyTrackUpdate(t.id, (tr) => ({ ...tr, solo: !tr.solo }), true); }}>S</button>
                  <AppleSlider
                    compact
                    ariaLabel={`Ganho da faixa ${t.name}`}
                    min={-48}
                    max={12}
                    step={0.5}
                    defaultValue={0}
                    accentColor={col}
                    value={t.gain_db}
                    formatValue={(v) => `${v >= 0 ? `+${v.toFixed(1)}` : v.toFixed(1)} dB`}
                    onChange={(val) => applyTrackUpdate(t.id, (tr) => ({ ...tr, gain_db: val }), false)}
                    onCommit={(val) => applyTrackUpdate(t.id, (tr) => ({ ...tr, gain_db: val }), true)}
                  />
                  {t.role !== "base_ambience" && <button type="button" className="ms-btn pv-th-del"
                    onClick={(e) => { e.stopPropagation(); deleteTrack(t); }}
                    aria-label={`Excluir a camada ${t.name}`} title="Excluir camada">×</button>}
                </div>

                {lh >= 68 && (
                  <div className="pv-th-meta">
                    <span className="pv-th-clips">
                      {t.segments.length} {t.segments.length === 1 ? "clipe" : "clipes"}
                    </span>
                    <span>Pan {t.pan === 0 ? "C" : t.pan < 0 ? `L${Math.round(-t.pan * 100)}` : `R${Math.round(t.pan * 100)}`}</span>
                  </div>
                )}

                {lh >= 92 && fxBadges.length > 0 && (
                  <div className="pv-th-fx-row">
                    {fxBadges.slice(0, 3).map((fx) => (
                      <span key={fx} className="fx-pill">
                        {fx}
                      </span>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>

        <div className="canvas-pane" style={{ height: trackContentHeight }}>
          <div className="timeline-canvas-view" style={{ height: Math.min(laneViewport.height || RULER_H, trackContentHeight) }}>
          <canvas
            ref={canvasRef}
            aria-label="Clipes e formas de onda da timeline"
            title="Arraste pela faixa do nome para mover o clipe e pelas bordas para encurtar ou esticar. Arraste no corpo para selecionar com o retângulo, em uma ou várias faixas; Alt + arrastar a seleção cria uma cópia."
            onPointerDown={handleCanvasPointerDown}
            onPointerMove={handleCanvasPointerMove}
            onPointerUp={handleCanvasPointerUp}
            onPointerCancel={handleCanvasPointerUp}
            onPointerLeave={() => setHoverRuler(false)}
            onClick={handleCanvasClick}
            onContextMenu={e => openMenu(e, clipAt(e.clientX, e.clientY)?.track)}
            onWheel={handleWheel}
            style={{
              width: "100%",
              height: "100%",
              display: "block",
              cursor: moving ? "grabbing" : copyTo !== null || group ? "copy" : trim || hoverMove === "trim" ? "col-resize" : isScrubbing || hoverRuler ? "ew-resize" : hoverMove === "move" ? "grab" : "text",
              touchAction: "none",
            }}
          />
          {(() => {
            // Retângulo pontilhado da seleção: segue o arrasto e depois fica sobre as faixas escolhidas.
            let box: { left: number; top: number; width: number; height: number } | null = null;
            if (marquee) {
              box = { left: Math.min(marquee.x0, marquee.x1), top: Math.max(RULER_H, Math.min(marquee.y0, marquee.y1)),
                width: Math.abs(marquee.x1 - marquee.x0), height: Math.abs(marquee.y1 - marquee.y0) };
            }
            return box && box.width > 1 && box.height > 1 ? <div className="timeline-marquee" aria-hidden="true" style={box} /> : null;
          })()}
          <div className="timeline-clip-actions pv-float" role="toolbar" aria-label="Edição de clipes" style={floatStyle}>
        {selectedClip && <button type="button" disabled={mergeBusy} onClick={splitSelection} title="Ctrl+K">Cortar</button>}
        {onAuditionJoin && selectedTrack && continuousJoins(selectedTrack.segments).length > 0 && <button type="button" onClick={() => {
          const joins = continuousJoins(selectedTrack.segments);
          const related = selectedClip ? joins.filter(join => join.incomingId === selectedClip.segment_id || join.outgoingId === selectedClip.segment_id) : [];
          const nearest = (related.length ? related : joins).reduce((a, b) => Math.abs(a.start - playheadSec) <= Math.abs(b.start - playheadSec) ? a : b);
          onAuditionJoin(Math.max(0, nearest.start - 3), Math.min(totalSec, nearest.end + 3));
        }}>Ouvir emenda</button>}
        <button type="button" disabled={mergeBusy || (selectedTrack?.segments.length ?? 0) < 2} onClick={() => void mergeSelection()}
          title="Selecione clipes na mesma faixa com Ctrl + clique, ou mescle a faixa inteira.">
          {mergeBusy ? "Mesclando…" : keys.length > 1 ? `Mesclar ${keys.length} clipes` : "Mesclar faixa"}
        </button>
        {selectedClip?.remix_mode === "Direct" && <>

          <button type="button" disabled={mergeBusy} onClick={duplicateSelection}>Duplicar clipe</button>
        </>}
        {clipMessage && <span role={clipMessage.error ? "alert" : "status"}>{clipMessage.text}</span>}
        {mergeBusy && <span role="status">Gravando o áudio da seleção.</span>}
      </div>
          {playheadRatio >= 0 && playheadRatio <= 1 && <div className="timeline-playhead" aria-hidden="true"
            style={{ left: `${playheadRatio * 100}%` }}>
            {isScrubbing && <span className={playheadRatio > 0.86 ? "timeline-playhead-time-left" : ""}>{fmtHms(playheadSec)}</span>}
          </div>}
          </div>
        </div>
      </TimelineTrackScroll>
      {menu && <TrackContextMenu at={menu} totalHours={Math.max(0.5, Math.round(totalSec / 1800) / 2)} onClose={() => setMenu(null)}
        onDelete={deleteTrack} onAsk={text => { setDockTab("chat"); void sendChat(text); }} />}
    </div>
  );
}
