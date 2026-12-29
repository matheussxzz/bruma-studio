import type { ChapterMarker, Edl, Segment, Track } from "../../ipc/types";
import { clipEnd, frameTime, moveClip, splitClip, trimClip, withDuration } from "./clipEdits.ts";
import { clipEnvelope, ease, reshape, withClipEnvelope } from "./envelope.ts";

/** Intervalo de tempo. Sem `tracks`, vale para todas as faixas. */
export interface TimeRange { start: number; end: number; tracks?: string[] }
type Timed = { time_sec: number };

const EDGE = .016;
const sorted = (segments: Segment[]) => segments.sort((a, b) => a.timeline_start_sec - b.timeline_start_sec);
const inScope = (range: TimeRange, track: Track) => !range.tracks || range.tracks.includes(track.id);

/** O pedaço do clipe dentro de [from, to]. Som pontual pode acabar antes, mas não começar no meio. */
export function slice(clip: Segment, from: number, to: number, rate: number): Segment | null {
  const start = clip.timeline_start_sec, end = clipEnd(clip);
  if (end <= from + EDGE || start >= to - EDGE) return null;
  let piece = clip;
  if (from - start >= EDGE) {
    if (clip.remix_mode === "OneShot_Event") return null;
    piece = splitClip(piece, from, rate)[1];
  }
  if (end - to < EDGE) return piece;
  return clip.remix_mode === "OneShot_Event" ? { ...piece, timeline_end_sec: to } : splitClip(piece, to, rate)[0];
}

const mix = (a: unknown, b: unknown, u: number): unknown => typeof a === "number" && typeof b === "number" ? a + (b - a) * u
  : Array.isArray(a) && Array.isArray(b) ? a.map((x, i) => mix(x, b[i], u))
  : a && b && typeof a === "object" ? Object.fromEntries(Object.entries(a).map(([k, x]) => [k, mix(x, (b as Record<string, unknown>)[k], u)])) : a;
function sample<T extends Timed>(points: T[], t: number): T {
  const next = points.findIndex(p => p.time_sec > t);
  const a = points[next < 0 ? points.length - 1 : Math.max(0, next - 1)], b = points[next < 0 ? points.length - 1 : next];
  const u = b.time_sec > a.time_sec ? ease((t - a.time_sec) / (b.time_sec - a.time_sec), (a as { linear?: boolean }).linear) : 0;
  return { ...(mix(a, b, t < a.time_sec ? 0 : u) as T), time_sec: t };
}

/** Tira [a, b] de uma curva e puxa o resto, sem mudar o valor nas bordas. */
function closeLane<T extends Timed>(points: T[] | undefined, a: number, b: number): T[] | undefined {
  if (!points?.length || points[points.length - 1].time_sec <= a) return points;
  return [...points.filter(p => p.time_sec < a), ...(a > 0 ? [sample(points, a)] : []),
    { ...sample(points, b), time_sec: a + (a > 0 ? .001 : 0) },
    ...points.filter(p => p.time_sec > b + .001).map(p => ({ ...p, time_sec: p.time_sec - (b - a) }))];
}
/** Abre `length` segundos em `at`, segurando o valor durante o espaço novo. */
function openLane<T extends Timed>(points: T[] | undefined, at: number, length: number): T[] | undefined {
  if (!points?.length || points[points.length - 1].time_sec < at) return points;
  const here = sample(points, at);
  return [...points.filter(p => p.time_sec < at), here, { ...here, time_sec: at + length },
    ...points.filter(p => p.time_sec > at).map(p => ({ ...p, time_sec: p.time_sec + length }))];
}
type Lane = <T extends Timed>(points: T[] | undefined) => T[] | undefined;
/** Toda curva com tempo absoluto da faixa. Esquecer uma aqui desalinha som e automação. */
function mapLanes(track: Track, lane: Lane): Track {
  const dsp = track.dsp_chain;
  return { ...track, gain_automation: lane(track.gain_automation),
    dsp_chain: dsp && { ...dsp, pan_automation: lane(dsp.pan_automation), distance_automation: lane(dsp.distance_automation),
      tone_automation: lane(dsp.tone_automation), scene_automation: lane(dsp.scene_automation) } };
}

function closeMarks(marks: ChapterMarker[], a: number, b: number, acts: boolean): ChapterMarker[] {
  const inside = marks.filter(m => m.time_sec > a && m.time_sec < b), after = marks.filter(m => m.time_sec >= b);
  const before = marks.filter(m => m.time_sec <= a);
  // O ato que continua depois do corte passa a começar nele; os que sumiram inteiros saem.
  const survivor = acts && after[0]?.time_sec !== b ? inside.at(-1) : undefined;
  const kept = survivor && before.at(-1)?.time_sec === a ? before.slice(0, -1) : before;
  return [...kept, ...(survivor ? [{ ...survivor, time_sec: a }] : []), ...after.map(m => ({ ...m, time_sec: m.time_sec - (b - a) }))];
}

const finish = (edl: Edl) => ({ edl: withDuration(edl, edl.total_duration_sec),
  cut: edl.tracks.flatMap(t => t.segments).filter(s => clipEnd(s) > edl.total_duration_sec + EDGE).length });

/** Apaga o intervalo. Com `ripple`, o que vem depois anda para fechar o espaço. */
export function deleteRange(edl: Edl, range: TimeRange, ripple = false): Edl {
  const a = frameTime(range.start, edl.sample_rate), b = frameTime(range.end, edl.sample_rate), gap = b - a;
  if (gap < EDGE) return edl;
  const lane: Lane = points => closeLane(points, a, b), all = ripple && !range.tracks;
  return {
    ...edl,
    tracks: edl.tracks.map(track => {
      if (!inScope(range, track)) return track;
      const segments = sorted(track.segments.flatMap(clip => {
        const left = slice(clip, 0, a, edl.sample_rate), right = slice(clip, b, Infinity, edl.sample_rate);
        return [...(left ? [left] : []), ...(right ? [ripple ? moveClip(right, right.timeline_start_sec - gap) : right] : [])];
      }));
      return ripple ? mapLanes({ ...track, segments }, lane) : { ...track, segments };
    }),
    // Atos, marcadores e curva da mixagem só andam quando a sessão inteira anda.
    ...(all && { chapter_markers: closeMarks(edl.chapter_markers, a, b, true), master_automation: lane(edl.master_automation ?? undefined),
      ...(edl.user_markers && { user_markers: closeMarks(edl.user_markers, a, b, false) }) }),
  };
}

/** Abre silêncio em `at`. `cut` conta os clipes que passaram do fim da sessão. */
export function insertSilence(edl: Edl, start: number, seconds: number, tracks?: string[]): { edl: Edl; cut: number } {
  const at = frameTime(start, edl.sample_rate), length = frameTime(seconds, edl.sample_rate);
  const lane: Lane = points => openLane(points, at, length);
  const push = (marks: ChapterMarker[]) => marks.map(m => m.time_sec >= at && m.time_sec > 0 ? { ...m, time_sec: m.time_sec + length } : m)
    .filter(m => m.time_sec < edl.total_duration_sec);
  const inside = (points?: Timed[]) => points?.filter(p => p.time_sec <= edl.total_duration_sec);
  const next: Edl = {
    ...edl,
    tracks: edl.tracks.map(track => !inScope({ start, end: start, tracks }, track) ? track : mapLanes({ ...track, segments: sorted(track.segments.flatMap(clip => {
      if (clip.timeline_start_sec >= at - EDGE) return [moveClip(clip, clip.timeline_start_sec + length)];
      // Um trovão que já começou termina de tocar; o resto se divide.
      if (clip.remix_mode === "OneShot_Event") return [clip];
      const right = slice(clip, at, Infinity, edl.sample_rate), left = slice(clip, 0, at, edl.sample_rate);
      return [...(left ? [left] : []), ...(right ? [moveClip(right, right.timeline_start_sec + length)] : [])];
    })) }, lane)),
    ...(!tracks && { chapter_markers: push(edl.chapter_markers), master_automation: inside(lane(edl.master_automation ?? undefined)) as Edl["master_automation"],
      ...(edl.user_markers && { user_markers: push(edl.user_markers) }) }),
  };
  return finish(next);
}

const reshapeRange = (edl: Edl, range: TimeRange, change: (v: number, u: number) => number): Edl => ({ ...edl, tracks: edl.tracks.map(track => !inScope(range, track) ? track
  : { ...track, segments: track.segments.map(clip => clipEnd(clip) <= range.start || clip.timeline_start_sec >= range.end ? clip
    : withClipEnvelope(clip, "volume", reshape(clipEnvelope(clip, "volume"), range.start, range.end, change))) }) });
export const gainRange = (edl: Edl, range: TimeRange, db: number) => reshapeRange(edl, range, v => v + db);
/** Fade desenhado no volume dos clipes, somado à curva que já existe. */
export const fadeRange = (edl: Edl, range: TimeRange, entering: boolean) =>
  reshapeRange(edl, range, (v, u) => v - 60 * (entering ? 1 - u : u));

/** Apaga clipes e puxa os seguintes da mesma camada, mantendo a emenda com o anterior. */
export function rippleDelete(edl: Edl, ids: string[]): Edl {
  return { ...edl, tracks: edl.tracks.map(track => {
    if (!track.segments.some(s => ids.includes(s.segment_id))) return track;
    const kept: Segment[] = [];
    let shift = 0;
    const order = sorted([...track.segments]);
    order.forEach((clip, i) => {
      if (!ids.includes(clip.segment_id)) { kept.push(shift ? moveClip(clip, frameTime(clip.timeline_start_sec - shift, edl.sample_rate)) : clip); return; }
      const next = order[i + 1];
      shift += next ? Math.min(clipEnd(clip), next.timeline_start_sec) - clip.timeline_start_sec : 0;
    });
    return { ...track, segments: kept };
  }) };
}

/** Apara a borda e leva junto os clipes seguintes da camada. */
export function rippleTrim(edl: Edl, ids: string[], edge: "left" | "right", delta: number): { edl: Edl; cut: number } {
  const shift = edge === "right" ? delta : -delta;
  return finish({ ...edl, tracks: edl.tracks.map(track => {
    let moved = 0;
    if (!track.segments.some(s => ids.includes(s.segment_id))) return track;
    return { ...track, segments: sorted([...track.segments]).map(clip => {
      const before = moved, mine = ids.includes(clip.segment_id);
      let next = mine ? trimClip(clip, edge, delta) : clip;
      if (mine) moved += shift;
      // Aparando a esquerda, o clipe continua começando onde estava.
      const offset = before + (mine && edge === "left" ? shift : 0);
      if (offset) next = moveClip(next, frameTime(Math.max(0, next.timeline_start_sec + offset), edl.sample_rate));
      return next;
    }) };
  }) });
}

/** Alvo de encaixe mais próximo de `t` dentro da tolerância, em segundos. */
export function snapTime(t: number, targets: number[], tolerance: number): number {
  let best = t, distance = tolerance;
  for (const target of targets) { const d = Math.abs(target - t); if (d < distance) { distance = d; best = target; } }
  return best;
}
/** Bordas dos clipes, atos, marcadores, agulha e grade perto de `t`. */
export function snapTargets(edl: Edl, t: number, step: number, playhead: number, skip: string[] = []): number[] {
  return [0, edl.total_duration_sec, playhead, Math.floor(t / step) * step, Math.ceil(t / step) * step,
    ...edl.chapter_markers.map(m => m.time_sec), ...(edl.user_markers ?? []).map(m => m.time_sec),
    ...edl.tracks.flatMap(track => track.segments.flatMap(s => skip.includes(s.segment_id) ? [] : [s.timeline_start_sec, clipEnd(s)]))];
}

export function moveTrack(edl: Edl, from: number, to: number): Edl {
  const track = edl.tracks[from];
  return !track || from === to ? edl : { ...edl, tracks: edl.tracks.toSpliced(from, 1).toSpliced(to, 0, track) };
}

export type RandomRepeat = { minSec: number; maxSec: number; copies: number; gainDb: number; pan: number };
/** Espalha cópias com intervalo sorteado entre o mínimo e o máximo, variando volume e lado. */
export function repeatRandom(edl: Edl, trackId: string, clipId: string, options: RandomRepeat, random = Math.random): { edl: Edl; ids: string[] } {
  const track = edl.tracks.find(t => t.id === trackId), clip = track?.segments.find(s => s.segment_id === clipId);
  if (!track || !clip) throw new Error("O clipe não está mais na camada.");
  const { minSec, maxSec, copies } = options;
  if (!(minSec >= 0) || !(maxSec >= minSec)) throw new Error("O intervalo máximo precisa ser maior que o mínimo.");
  const length = clipEnd(clip) - clip.timeline_start_sec, around = (n: number) => (random() * 2 - 1) * n;
  if (minSec + length < 1) throw new Error("Use um intervalo mínimo maior.");
  const added: Segment[] = [];
  let start = clip.timeline_start_sec;
  while (added.length < copies) {
    start = frameTime(start + length + minSec + random() * (maxSec - minSec), edl.sample_rate);
    if (start > edl.total_duration_sec - Math.min(length, 5)) break;
    if (added.length >= 400) throw new Error("Seriam mais de 400 cópias. Use um intervalo maior.");
    let copy: Segment = { ...moveClip(clip, start), segment_id: `seg_${crypto.randomUUID().replaceAll("-", "")}` };
    const db = around(options.gainDb), side = around(options.pan);
    if (db) copy = withClipEnvelope(copy, "volume", (clipEnvelope(copy, "volume").length ? clipEnvelope(copy, "volume") : [{ t: start, v: 0 }]).map(p => ({ ...p, v: Math.max(-60, Math.min(12, p.v + db)) })));
    if (side) copy = withClipEnvelope(copy, "pan", (clipEnvelope(copy, "pan").length ? clipEnvelope(copy, "pan") : [{ t: start, v: 0 }]).map(p => ({ ...p, v: Math.max(-1, Math.min(1, p.v + side)) })));
    added.push(copy);
  }
  if (!added.length) throw new Error("Não há espaço depois do clipe para outra cópia.");
  return { ids: added.map(s => s.segment_id), edl: withDuration({ ...edl, tracks: edl.tracks.map(t => t === track ? { ...t, segments: sorted([...t.segments, ...added]) } : t) }, edl.total_duration_sec) };
}

export type Mark = { kind: "act" | "mark"; index: number; time: number; label: string; end?: number };
export function marksOf(edl: Edl): Mark[] {
  return [
    ...edl.chapter_markers.map((m, index, all): Mark => ({ kind: "act", index, time: m.time_sec, label: m.label, end: all[index + 1]?.time_sec ?? edl.total_duration_sec })),
    ...(edl.user_markers ?? []).map((m, index): Mark => ({ kind: "mark", index, time: m.time_sec, label: m.label })),
  ].sort((a, b) => a.time - b.time);
}
const field = (kind: Mark["kind"]) => kind === "act" ? "chapter_markers" as const : "user_markers" as const;
const listOf = (edl: Edl, kind: Mark["kind"]) => edl[field(kind)] ?? [];
const withMarks = (edl: Edl, kind: Mark["kind"], list: ChapterMarker[]): Edl => ({ ...edl, [field(kind)]: [...list].sort((a, b) => a.time_sec - b.time_sec) });
export function addMark(edl: Edl, time: number, label?: string): Edl {
  const list = listOf(edl, "mark"), at = Math.max(0, Math.min(edl.total_duration_sec, time));
  if (list.some(m => Math.abs(m.time_sec - at) < .01)) throw new Error("Já existe um marcador neste ponto.");
  let n = list.length + 1;
  while (!label && list.some(m => m.label === `Marcador ${n}`)) n++;
  return withMarks(edl, "mark", [...list, { time_sec: at, label: label ?? `Marcador ${n}`, highlight_audition: false }]);
}
/** O primeiro ato fica no começo do vídeo: os capítulos precisam partir do zero. */
export const fixedMark = (mark: Pick<Mark, "kind" | "index">) => mark.kind === "act" && mark.index === 0;
export function changeMark(edl: Edl, mark: Pick<Mark, "kind" | "index">, change: { time?: number; label?: string }): Edl {
  const list = listOf(edl, mark.kind), old = list[mark.index];
  if (!old) return edl;
  const time = change.time === undefined || fixedMark(mark) ? old.time_sec : Math.max(0, Math.min(edl.total_duration_sec - .01, change.time));
  if (time !== old.time_sec && list.some((m, i) => i !== mark.index && Math.abs(m.time_sec - time) < .01)) throw new Error("Já existe outro neste ponto.");
  return withMarks(edl, mark.kind, list.with(mark.index, { ...old, time_sec: time, label: change.label?.trim() || old.label }));
}
export function deleteMark(edl: Edl, mark: Pick<Mark, "kind" | "index">): Edl {
  if (fixedMark(mark) && edl.chapter_markers.length > 1) throw new Error("O primeiro ato marca o começo do vídeo. Renomeie-o ou apague os outros.");
  return withMarks(edl, mark.kind, listOf(edl, mark.kind).toSpliced(mark.index, 1));
}
/** Troca o nome com o vizinho: a ordem muda e os tempos ficam. */
export function swapMark(edl: Edl, mark: Pick<Mark, "kind" | "index">, step: 1 | -1): Edl {
  const list = listOf(edl, mark.kind), a = list[mark.index], b = list[mark.index + step];
  return a && b ? withMarks(edl, mark.kind, list.with(mark.index, { ...a, label: b.label }).with(mark.index + step, { ...b, label: a.label })) : edl;
}
export function nextMark(edl: Edl, from: number, step: 1 | -1): number {
  const times = marksOf(edl).map(m => m.time);
  return step > 0 ? times.find(t => t > from + .05) ?? edl.total_duration_sec : times.findLast(t => t < from - .05) ?? 0;
}
