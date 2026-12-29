import type { AutomationPoint, Edl, FadeCurve, PanPoint, Segment, Track } from "../../ipc/types";

/** Ponto de envelope: volume em dB ou pan de −1 a 1. */
export type Point = { t: number; v: number; linear?: boolean };
export type EnvelopeKind = "volume" | "pan";
/** Sem `clip`, o envelope é da faixa inteira. */
export type EnvelopeTarget = { track: string; clip?: string; kind: EnvelopeKind };

export const LIMITS: Record<EnvelopeKind, [number, number]> = { volume: [-60, 12], pan: [-1, 1] };

/** Os mesmos cálculos de `remix.rs`: a tela mostra o que se ouve. */
export const ease = (u: number, linear?: boolean) => {
  const x = Math.max(0, Math.min(1, u));
  return linear ? x : .5 * (1 - Math.cos(x * Math.PI));
};
export function valueAt(points: Point[], t: number, empty = 0): number {
  if (!points.length) return empty;
  if (t <= points[0].t) return points[0].v;
  let lo = 0, hi = points.length;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (points[mid].t < t) lo = mid + 1; else hi = mid; }
  const a = points[lo - 1], b = points[lo];
  return b ? a.v + (b.v - a.v) * ease((t - a.t) / Math.max(1e-6, b.t - a.t), a.linear) : a.v;
}
export function fadeGain(curve: FadeCurve | undefined, alpha: number, entering: boolean): number {
  const a = Math.max(0, Math.min(1, alpha)), t = entering ? a : 1 - a;
  if (curve === "linear") return t;
  if (curve === "s_curve") return t * t * (3 - 2 * t);
  if (curve === "logarithmic") return Math.log10(1 + 9 * t);
  return Math.sin(t * Math.PI / 2);
}
/** Rampa desenhada à mão: `bend` de −1 (começa rápido) a 1 (começa devagar). */
export const rampGain = (u: number, bend = 0) => Math.max(0, Math.min(1, u)) ** (4 ** bend);

// Altura na faixa. De −18 a +4 dB ocupa quase tudo, porque é onde o volume costuma variar.
const SCALE: [number, number][] = [[-60, 0], [-18, .15], [4, .88], [12, 1]];
export function levelOf(kind: EnvelopeKind, v: number): number {
  if (kind === "pan") return (1 - v) / 2; // esquerda em cima
  const i = Math.max(1, SCALE.findIndex(([db]) => v <= db)), [a, la] = SCALE[i - 1], [b, lb] = SCALE[i];
  return Math.max(0, Math.min(1, la + (lb - la) * (v - a) / (b - a)));
}
export function valueOf(kind: EnvelopeKind, level: number): number {
  const at = Math.max(0, Math.min(1, level));
  if (kind === "pan") return 1 - 2 * at;
  const i = Math.max(1, SCALE.findIndex(([, l]) => at <= l)), [a, la] = SCALE[i - 1], [b, lb] = SCALE[i];
  return a + (b - a) * (at - la) / (lb - la);
}

const fromGain = (points?: AutomationPoint[]): Point[] => (points ?? []).map(p => ({ t: p.time_sec, v: p.gain_db, ...(p.linear && { linear: true }) }));
const fromPan = (points?: PanPoint[]): Point[] => (points ?? []).map(p => ({ t: p.time_sec, v: p.pan, ...(p.linear && { linear: true }) }));
const toGain = (points: Point[]): AutomationPoint[] => points.map(({ t, v, linear }) => ({ time_sec: t, gain_db: v, ...(linear && { linear }) }));
const toPan = (points: Point[]): PanPoint[] => points.map(({ t, v, linear }) => ({ time_sec: t, pan: v, ...(linear && { linear }) }));

export const clipEnvelope = (clip: Segment, kind: EnvelopeKind) => kind === "volume" ? fromGain(clip.automation_points) : fromPan(clip.edit?.pan_points);
export const trackEnvelope = (track: Track, kind: EnvelopeKind) => kind === "volume" ? fromGain(track.gain_automation) : fromPan(track.dsp_chain?.pan_automation);

export function readEnvelope(edl: Edl, target: EnvelopeTarget): Point[] {
  const track = edl.tracks.find(t => t.id === target.track);
  if (!track) return [];
  if (!target.clip) return trackEnvelope(track, target.kind);
  const clip = track.segments.find(s => s.segment_id === target.clip);
  return clip ? clipEnvelope(clip, target.kind) : [];
}

export function withClipEnvelope(clip: Segment, kind: EnvelopeKind, points: Point[]): Segment {
  if (kind === "volume") return { ...clip, automation_points: points.length ? toGain(points) : undefined };
  return { ...clip, edit: { ...clip.edit, pan_points: points.length ? toPan(points) : undefined } };
}
export function writeEnvelope(edl: Edl, target: EnvelopeTarget, points: Point[]): Edl {
  return { ...edl, tracks: edl.tracks.map(track => {
    if (track.id !== target.track) return track;
    if (target.clip) return { ...track, segments: track.segments.map(s => s.segment_id === target.clip ? withClipEnvelope(s, target.kind, points) : s) };
    return target.kind === "volume" ? { ...track, gain_automation: points.length ? toGain(points) : undefined }
      : { ...track, dsp_chain: { ...track.dsp_chain, pan_automation: points.length ? toPan(points) : undefined } };
  }) };
}

const clamp = (kind: EnvelopeKind, v: number) => Math.max(LIMITS[kind][0], Math.min(LIMITS[kind][1], v));
const GAP = .001;

/** Ponto novo em `t`, com a mesma forma (reta ou suave) do trecho onde ele entra. */
export function addPoint(points: Point[], kind: EnvelopeKind, t: number, v: number): { points: Point[]; index: number } {
  const index = points.filter(p => p.t < t).length;
  const linear = points[Math.max(0, index - 1)]?.linear;
  return { index, points: points.toSpliced(index, 0, { t, v: clamp(kind, v), ...(linear && { linear }) }) };
}
/** Move um ponto sem deixá-lo passar dos vizinhos. */
export function movePoint(points: Point[], kind: EnvelopeKind, index: number, t: number, v: number, end = Infinity): Point[] {
  const lo = index ? points[index - 1].t + GAP : 0, hi = index < points.length - 1 ? points[index + 1].t - GAP : end;
  return points.with(index, { ...points[index], t: Math.max(lo, Math.min(Math.max(lo, hi), t)), v: clamp(kind, v) });
}
export const removePoint = (points: Point[], index: number) => points.toSpliced(index, 1);
/** Sobe ou desce o trecho entre dois pontos. Antes do primeiro ou depois do último, move só ele. */
export function moveSection(points: Point[], kind: EnvelopeKind, t: number, dv: number): Point[] {
  const next = points.findIndex(p => p.t > t), right = next < 0 ? points.length - 1 : next, left = next < 0 ? right : Math.max(0, right - 1);
  return points.map((p, i) => i === left || i === right ? { ...p, v: clamp(kind, p.v + dv) } : p);
}
export const toggleCurve = (points: Point[], index: number) => points.map((p, i): Point => i !== index ? p : p.linear ? { t: p.t, v: p.v } : { ...p, linear: true });

/** Ganho do clipe: o valor do primeiro ponto. Mudar o ganho desloca o desenho inteiro, sem perdê-lo. */
export const clipGain = (clip: Segment) => clip.automation_points?.[0]?.gain_db ?? 0;

/** Muda a curva só entre `a` e `b`; fora dali o valor continua o mesmo. */
export function reshape(points: Point[], a: number, b: number, change: (v: number, u: number) => number): Point[] {
  const at = (t: number) => change(valueAt(points, t), (t - a) / (b - a)), edge = Math.min(.01, (b - a) / 4);
  const fixed = (v: number) => clamp("volume", v), last = (t: number) => points.findLast(p => p.t <= t)?.linear;
  return [
    ...points.filter(p => p.t < a - edge),
    ...(a > edge ? [{ t: a - edge, v: valueAt(points, a - edge), linear: true }] : []),
    { t: a, v: fixed(at(a)), ...(last(a) && { linear: true }) },
    ...points.filter(p => p.t > a && p.t < b).map(p => ({ ...p, v: fixed(change(p.v, (p.t - a) / (b - a))) })),
    { t: b, v: fixed(at(b)), linear: true },
    { t: b + edge, v: valueAt(points, b + edge), ...(last(b) && { linear: true }) },
    ...points.filter(p => p.t > b + edge),
  ];
}
