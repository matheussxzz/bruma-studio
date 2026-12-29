import type { Edl, Segment, Track } from "../../ipc/types";

/** O mesmo limite de `edl.rs`. */
export const MAX_TRACKS = 24;

export const clipLength = (clip: Segment) => clip.timeline_end_sec - clip.timeline_start_sec;
export const clipEnd = (clip: Segment) => clip.remix_mode === "OneShot_Event" || clip.remix_mode === "Direct"
  ? Math.min(clip.timeline_end_sec, clip.timeline_start_sec + Math.max(0, clip.source_end_sec - clip.source_start_sec - (clip.playback_trim?.offset_sec ?? 0)))
  : clip.timeline_end_sec;
export const frameTime = (second: number, rate: number) => Math.round(second * rate) / rate;

export function moveClip(clip: Segment, start: number): Segment {
  const delta = start - clip.timeline_start_sec;
  const pan_points = clip.edit?.pan_points?.map(point => ({ ...point, time_sec: Math.max(0, point.time_sec + delta) }));
  return {
    ...clip,
    ...(pan_points && { edit: { ...clip.edit, pan_points } }),
    timeline_start_sec: start,
    timeline_end_sec: clip.timeline_end_sec + delta,
    automation_points: clip.automation_points?.map(point => ({ ...point, time_sec: Math.max(0, point.time_sec + delta) })),
  };
}

/** Rampas manuais nunca passam do tamanho do clipe (o motor recusaria a timeline). */
function fitFades(clip: Segment): Segment {
  const { fade_in_sec = 0, fade_out_sec = 0 } = clip.edit ?? {}, sum = fade_in_sec + fade_out_sec, length = clipLength(clip);
  if (sum <= length) return clip;
  return { ...clip, edit: { ...clip.edit, fade_in_sec: fade_in_sec * length / sum, fade_out_sec: fade_out_sec * length / sum } };
}
/** O corte cria uma borda nova: rampa e emenda ficam só na metade a que pertencem. */
function splitEdit(clip: Segment): [Pick<Segment, "edit">, Pick<Segment, "edit">] {
  if (!clip.edit) return [{}, {}];
  const { fade_in_sec, fade_in_curve, join_curve, join_sec, fade_out_sec, fade_out_curve, pan_points } = clip.edit;
  return [{ edit: { fade_in_sec, fade_in_curve, join_curve, join_sec, pan_points } }, { edit: { fade_out_sec, fade_out_curve, pan_points } }];
}

export function placeClip(edl: Edl, track: Track, clip: Segment, start: number, snap: number): number {
  const length = clipLength(clip);
  let bestDistance = snap;
  let position = start;
  if (clip.remix_mode !== "OneShot_Event") {
    for (const other of track.segments) {
      if (other.segment_id === clip.segment_id || other.remix_mode === "OneShot_Event") continue;
      const available = Math.min(length, clipLength(other));
      const overlap = available >= 1800 ? Math.min(1800, available * 0.5) : Math.min(4, available * 0.4);
      const leftGap = start - other.timeline_end_sec;
      if (leftGap >= -0.025 && Math.abs(leftGap) < bestDistance) {
        position = other.timeline_end_sec - overlap;
        bestDistance = Math.abs(leftGap);
      }
      const rightGap = other.timeline_start_sec - (start + length);
      if (rightGap >= -0.025 && Math.abs(rightGap) < bestDistance) {
        position = other.timeline_start_sec - length + overlap;
        bestDistance = Math.abs(rightGap);
      }
    }
  }
  return frameTime(Math.max(0, Math.min(edl.total_duration_sec - length, position)), edl.sample_rate);
}

type Join = { outgoingId: string; incomingId: string; start: number; end: number };

function contiguousClip(a: Segment, b: Segment) {
  if (a.source_clip_id !== b.source_clip_id || Math.abs(clipEnd(a) - b.timeline_start_sec) >= 1e-6) return false;
  if (a.remix_mode === "Direct" && b.remix_mode === "Direct") {
    return Math.abs(a.source_end_sec - b.source_start_sec) < 1e-6;
  }
  const left = a.playback_trim;
  const right = b.playback_trim;
  return !!left && !!right && left.origin_id === right.origin_id
    && Math.abs(clipLength(a) + left.offset_sec - right.offset_sec) < 1e-6;
}

export function continuousJoins(segments: Segment[]): Join[] {
  const order = [...segments].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec);
  const joins: Join[] = [];
  let a: Segment | undefined;
  for (const b of order) {
    if (!a) { a = b; continue; }
    const start = b.timeline_start_sec;
    const region = { outgoingId: a.segment_id, incomingId: b.segment_id, start };
    if (contiguousClip(a, b)) { a = b; continue; }
    const intersect = Math.min(clipEnd(a), clipEnd(b));
    const requested = (b.transition_in_crossfade_ms ?? b.crossfade_ms) / 1000;
    const sharedSpan = Math.min(clipLength(a), clipLength(b));
    const long = (mode: string) => mode === "SourceLoop" || mode === "Texture_Weave";
    const manual = b.edit?.join_sec;
    if (manual && clipEnd(b) > clipEnd(a) && intersect - start >= -0.001) {
      const pointed = a.remix_mode === "OneShot_Event" || a.remix_mode === "Direct";
      const length = Math.min(manual, pointed ? intersect - start : Math.max(intersect - start, sharedSpan * .5));
      if (length > .01) { joins.push({ ...region, end: start + length }); a = b; continue; }
    }
    if (long(a.remix_mode) && long(b.remix_mode) && sharedSpan >= 1800
      && clipEnd(b) > clipEnd(a) && intersect - start >= -0.001 && intersect - start <= 6.001) {
      joins.push({ ...region, end: start + Math.min((requested >= 180 && requested <= 900 ? requested : Math.max(900, Math.min(1800, requested))), sharedSpan * 0.5) });
    } else if (intersect - start > 1e-6) {
      if (clipEnd(b) < clipEnd(a) - 1e-6) {
        const width = Math.min(5, (intersect - start) * 0.5);
        joins.push({ ...region, end: start + width }, {
          outgoingId: b.segment_id, incomingId: a.segment_id, start: intersect - width, end: intersect,
        });
        continue;
      }
      joins.push({ ...region, end: intersect });
    } else if (a.remix_mode !== "Direct" && b.remix_mode !== "Direct"
      && a.remix_mode !== "OneShot_Event" && b.remix_mode !== "OneShot_Event"
      && Math.abs(start - a.timeline_end_sec) <= 0.001) {

      const length = Math.min(Math.max(3, Math.min(6, requested)), Math.min(clipLength(a), clipLength(b)) * 0.4);
      if (length > 0.01) joins.push({ ...region, end: start + length });
    }
    a = b;
  }
  return joins;
}

export function linearClipFades(segments: Segment[], joins: Join[], duration: number) {
  const incoming = new Set(joins.map(join => join.incomingId));
  const outgoing = new Set(joins.map(join => join.outgoingId));
  const ordered = [...segments].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec);
  const result = new Map<string, { start: number; end: number; fadeIn: number; fadeOut: number }>();
  for (let first = 0; first < ordered.length;) {
    let last = first;
    while (last + 1 < ordered.length && (contiguousClip(ordered[last], ordered[last + 1])
      || (clipEnd(ordered[last + 1]) > clipEnd(ordered[last])
        && joins.some(join => join.outgoingId === ordered[last].segment_id && join.incomingId === ordered[last + 1].segment_id)))) last += 1;
    const start = ordered[first].timeline_start_sec;
    const end = clipEnd(ordered[last]);
    const cap = Math.max(0, end - start) * 0.25;
    const short = ordered[first].remix_mode === "OneShot_Event";
    const fadeIn = start <= 1e-6 || ordered[first].edit?.fade_in_sec !== undefined || incoming.has(ordered[first].segment_id) ? 0 : short ? Math.min(cap, 0.35) : end - start >= 900 ? 900 : Math.min(cap, 3);
    const fadeOut = end >= duration - 1e-6 || ordered[last].edit?.fade_out_sec !== undefined || outgoing.has(ordered[last].segment_id) ? 0 : Math.min(cap, short ? 2 : 5);
    for (let i = first; i <= last; i++) {
      result.set(ordered[i].segment_id, { start, end, fadeIn, fadeOut });
    }
    first = last + 1;
  }
  return result;
}

export function splitClip(clip: Segment, position: number, sampleRate: number): [Segment, Segment] {
  const offset = frameTime(position - clip.timeline_start_sec, sampleRate);
  if (offset < .016 || clipEnd(clip) - clip.timeline_start_sec - offset < .016) {
    throw new Error("Posicione o cursor dentro da parte audível do clipe.");
  }
  const time = clip.timeline_start_sec + offset;
  const id = `seg_${crypto.randomUUID().replaceAll("-", "")}`;
  const [before, after] = splitEdit(clip);
  if (clip.remix_mode === "Direct") {
    const source = clip.source_start_sec + offset;
    return [
      fitFades({ ...clip, ...before, timeline_end_sec: time, source_end_sec: source }),
      fitFades({ ...clip, ...after, segment_id: id, timeline_start_sec: time, source_start_sec: source }),
    ];
  }
  const origin = clip.playback_trim ?? {
    origin_id: clip.segment_id, offset_sec: 0, duration_sec: clipLength(clip),
  };
  return [
    fitFades({ ...clip, ...before, timeline_end_sec: time, playback_trim: origin }),
    fitFades({ ...clip, ...after, segment_id: id, timeline_start_sec: time,
      playback_trim: { ...origin, offset_sec: origin.offset_sec + offset } }),
  ];
}

/** Cópia do trecho [start, end] da faixa colada em `to` (Alt + arrastar, 6.11.35). Peças novas, ids novos. */
export function copyRange(track: Track, start: number, end: number, to: number, sampleRate: number): Segment[] {
  const shift = frameTime(to - start, sampleRate);
  return track.segments.flatMap(seg => {
    if (clipEnd(seg) <= start + .016 || seg.timeline_start_sec >= end - .016) return [];
    let piece = seg;
    if (start - piece.timeline_start_sec >= .016) {
      if (piece.remix_mode === "OneShot_Event") return [];
      piece = splitClip(piece, start, sampleRate)[1];
    }
    if (clipEnd(piece) - end >= .016) {
      if (piece.remix_mode === "OneShot_Event") return [];
      piece = splitClip(piece, end, sampleRate)[0];
    }
    return [{ ...moveClip(piece, piece.timeline_start_sec + shift), segment_id: `seg_${crypto.randomUUID().replaceAll("-", "")}` }];
  });
}

const MIN_CLIP = .016;

/** Quanto a borda pode andar (segundos, [mín, máx]) sem passar do áudio de origem nem da sessão (6.11.36). */
export function trimLimits(clip: Segment, edge: "left" | "right", fileSec: number | undefined, totalSec: number): [number, number] {
  if (clip.remix_mode === "OneShot_Event") return [0, 0];
  const len = clipLength(clip);
  const trim = clip.playback_trim;
  if (edge === "left") {
    const back = clip.remix_mode === "Direct" ? clip.source_start_sec : trim ? trim.offset_sec : Infinity;
    return [-Math.min(back, clip.timeline_start_sec), len - MIN_CLIP];
  }
  const ahead = clip.remix_mode === "Direct"
    ? (fileSec === undefined ? 0 : fileSec - clip.source_end_sec)
    : trim ? trim.duration_sec - trim.offset_sec - len : Infinity;
  return [-(len - MIN_CLIP), Math.max(0, Math.min(ahead, totalSec - clip.timeline_end_sec))];
}

/** Move uma borda do clipe por `delta` segundos mantendo o som no lugar (aparar como no Audition). */
export function trimClip(clip: Segment, edge: "left" | "right", delta: number): Segment {
  return fitFades(cutEdge(clip, edge, delta));
}
function cutEdge(clip: Segment, edge: "left" | "right", delta: number): Segment {
  if (!delta || clip.remix_mode === "OneShot_Event") return clip;
  if (edge === "right") {
    return clip.remix_mode === "Direct"
      ? { ...clip, timeline_end_sec: clip.timeline_end_sec + delta, source_end_sec: clip.source_end_sec + delta }
      : { ...clip, timeline_end_sec: clip.timeline_end_sec + delta };
  }
  const start = clip.timeline_start_sec + delta;
  if (clip.remix_mode === "Direct") return { ...clip, timeline_start_sec: start, source_start_sec: clip.source_start_sec + delta };
  // Som recriado: guarda a origem para que aparar a esquerda não desloque o que se ouve.
  const origin = clip.playback_trim ?? (delta > 0 ? { origin_id: clip.segment_id, offset_sec: 0, duration_sec: clipLength(clip) } : undefined);
  return origin
    ? { ...clip, timeline_start_sec: start, playback_trim: { ...origin, offset_sec: origin.offset_sec + delta } }
    : { ...clip, timeline_start_sec: start };
}

/** Nova duração final da sessão: corta o que passar do fim (6.11.36). */
export function withDuration(edl: Edl, seconds: number): Edl {
  const total = Math.max(1, Math.round(seconds));
  return {
    ...edl,
    total_duration_sec: total,
    tracks: edl.tracks.map(track => ({
      ...track,
      dsp_chain: track.dsp_chain?.tone_automation || track.dsp_chain?.scene_automation
        ? { ...track.dsp_chain, tone_automation: track.dsp_chain.tone_automation?.filter(point => point.time_sec <= total),
          scene_automation: track.dsp_chain.scene_automation?.filter(point => point.time_sec <= total) }
        : track.dsp_chain,
      segments: track.segments.filter(seg => seg.timeline_start_sec < total - MIN_CLIP).map(seg => {
        if (seg.timeline_end_sec <= total) return seg;
        if (seg.remix_mode === "OneShot_Event") return fitFades({ ...seg, timeline_end_sec: total });
        return trimClip(seg, "right", total - seg.timeline_end_sec);
      }),
    })),
  };
}

/** Fim do último som da sessão, para "ajustar ao fim dos clipes". */
export const contentEnd = (edl: Edl) => Math.max(1, ...edl.tracks.flatMap(track => track.segments.map(clipEnd)));

const newSegmentId = () => `seg_${crypto.randomUUID().replaceAll("-", "")}`;

/** Cópia com id novo. Som recriado ganha outro sorteio: repetir a chuva não repete as mesmas gotas. */
const freshClip = (clip: Segment, n: number): Segment => ({
  ...clip, segment_id: newSegmentId(),
  ...(clip.segment_seed == null || clip.playback_trim || clip.remix_mode === "OneShot_Event" || clip.remix_mode === "Direct" ? {} : { segment_seed: clip.segment_seed % 1e9 + n }),
});

const spread = (clip: Segment) => clip.remix_mode === "OneShot_Event" ? 0 : Math.min(4, clipLength(clip) * .4);

/** Copia o clipe para depois dele na mesma camada, sem cobrir ninguém: no próximo espaço livre ou,
 *  com `ripple`, logo em seguida, empurrando os clipes seguintes. `cut` conta os que passaram do fim. */
export function duplicateClip(edl: Edl, trackId: string, clipId: string, ripple: boolean): { edl: Edl; id: string; cut: number } {
  const track = edl.tracks.find(item => item.id === trackId);
  const clip = track?.segments.find(seg => seg.segment_id === clipId);
  if (!track || !clip) throw new Error("O clipe não está mais na camada.");
  const total = edl.total_duration_sec, length = clipEnd(clip) - clip.timeline_start_sec;
  let start = clipEnd(clip) - spread(clip);
  let others = track.segments.filter(seg => seg !== clip);
  if (ripple) {
    const next = others.filter(seg => seg.timeline_start_sec > clip.timeline_start_sec + MIN_CLIP);
    const first = Math.min(...next.map(seg => seg.timeline_start_sec));
    const shift = frameTime(Math.max(0, start + length - spread(clip) - first), edl.sample_rate);
    others = others.map(seg => next.includes(seg) ? moveClip(seg, seg.timeline_start_sec + shift) : seg);
  } else {
    for (const seg of [...others].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec)) {
      if (start < clipEnd(seg) - 1e-6 && start + length > seg.timeline_start_sec + 1e-6) start = clipEnd(seg);
    }
  }
  start = frameTime(start, edl.sample_rate);
  // Menos que isso no fim da sessão não seria uma cópia audível.
  if (start > total - Math.min(length, 5)) {
    throw new Error(ripple ? "O clipe já chega ao fim da sessão. Aumente a duração para caber a cópia."
      : "Não há espaço livre depois deste clipe na camada.");
  }
  const copy = freshClip(moveClip(clip, start), 1);
  const cut = [...others, copy].filter(seg => clipEnd(seg) > total + MIN_CLIP).length;
  return { id: copy.segment_id, cut, edl: withDuration({ ...edl, tracks: edl.tracks.map(item => item === track
    ? { ...track, segments: [clip, ...others, copy].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) } : item) }, total) };
}

/** Quantos clipes ficam cobertos pelos de `ids` além de um cruzamento normal de emenda. */
export function coveredClips(edl: Edl, ids: string[]): number {
  return edl.tracks.reduce((sum, track) => {
    const placed = track.segments.filter(seg => ids.includes(seg.segment_id));
    return sum + track.segments.filter(seg => !ids.includes(seg.segment_id) && placed.some(own => {
      const shared = Math.min(clipEnd(seg), clipEnd(own)) - Math.max(seg.timeline_start_sec, own.timeline_start_sec);
      const available = Math.min(clipLength(seg), clipLength(own));
      return shared > (available >= 1800 ? 1800 : Math.max(spread(seg), spread(own))) + .05;
    })).length;
  }, 0);
}

const MAX_COPIES = 400;

/** Repete o clipe na mesma camada `copies` vezes, ou até o fim da sessão (`Infinity`).
 *  `gapSec` é o silêncio entre as cópias; sem ele, sons contínuos se emendam com crossfade. */
export function repeatClip(edl: Edl, trackId: string, clipId: string, copies: number, gapSec = 0): { edl: Edl; ids: string[] } {
  const clip = edl.tracks.find(track => track.id === trackId)?.segments.find(seg => seg.segment_id === clipId);
  if (!clip) throw new Error("O clipe não está mais na camada.");
  const total = edl.total_duration_sec;
  const put = (segments: Segment[]) => withDuration({ ...edl, tracks: edl.tracks.map(track => track.id === trackId
    ? { ...track, segments: segments.sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) } : track) }, total);
  const others = edl.tracks.find(track => track.id === trackId)!.segments;
  // Som recriado e inteiro cobre qualquer duração sozinho: estica em vez de empilhar cópias.
  if (copies === Infinity && !gapSec && clip.timeline_end_sec < total && trimLimits(clip, "right", undefined, total)[1] === total - clip.timeline_end_sec) {
    return { edl: put(others.map(seg => seg === clip ? trimClip(clip, "right", total - clip.timeline_end_sec) : seg)), ids: [clip.segment_id] };
  }
  const length = clipEnd(clip) - clip.timeline_start_sec;
  const step = gapSec > 0 ? length + gapSec : clip.remix_mode === "OneShot_Event" ? length : length - Math.min(4, length * .4);
  const added: Segment[] = [];
  for (let n = 1; n <= copies; n++) {
    const start = frameTime(clip.timeline_start_sec + step * n, edl.sample_rate);
    // A emenda come 4 s: menos que isso no fim não seria uma cópia audível.
    if (start >= total - (gapSec > 0 || clip.remix_mode === "OneShot_Event" ? 1 : 5)) break;
    if (n > MAX_COPIES) throw new Error(`Seriam mais de ${MAX_COPIES} cópias. Use um intervalo maior ou um clipe mais longo.`);
    added.push(freshClip(moveClip(clip, start), n));
  }
  if (!added.length) throw new Error("Não há espaço depois do clipe para outra cópia.");
  return { edl: put([...others, ...added]), ids: added.map(seg => seg.segment_id) };
}

/** Camada nova com os mesmos clipes, logo abaixo da original. */
export function duplicateTrack(edl: Edl, trackId: string): { edl: Edl; id: string } {
  if (edl.tracks.length >= MAX_TRACKS) throw new Error(`O projeto já tem ${MAX_TRACKS} camadas.`);
  const index = edl.tracks.findIndex(track => track.id === trackId);
  if (index < 0) throw new Error("A camada não existe mais.");
  const source = edl.tracks[index];
  const id = `trk_copy_${crypto.randomUUID().replaceAll("-", "").slice(0, 16)}`;
  const copy: Track = { ...structuredClone(source), id, name: `${source.name.slice(0, 72)} (cópia)`,
    role: source.role === "base_ambience" ? "secondary_texture" : source.role, segments: source.segments.map((seg, n) => freshClip(seg, n + 1)) };
  return { edl: { ...edl, tracks: edl.tracks.toSpliced(index + 1, 0, copy) }, id };
}

/** Sobe ou desce só este clipe, mantendo o desenho de volume que ele já tem. */
export const gainClip = (clip: Segment, db: number): Segment => ({ ...clip,
  automation_points: (clip.automation_points?.length ? clip.automation_points : [{ time_sec: clip.timeline_start_sec, gain_db: 0 }])
    .map(point => ({ ...point, gain_db: Math.max(-60, Math.min(12, point.gain_db + db)) })) });

/** Move ou copia clipes `dt` segundos e `dRow` camadas (Alt+arrastar, 6.11.38).
 *  Sobreposições na mesma camada viram crossfade automático (continuousJoins / mixer). */
export function placeGroup(edl: Edl, ids: string[], dt: number, dRow: number, copy: boolean): { edl: Edl; ids: string[] } {
  const last = edl.tracks.length - 1;
  const landed: Segment[][] = edl.tracks.map(() => []);
  const out: string[] = [];
  const tracks = edl.tracks.map((track, i) => ({
    ...track,
    segments: track.segments.filter(seg => {
      if (!ids.includes(seg.segment_id)) return true;
      const id = copy ? newSegmentId() : seg.segment_id;
      out.push(id);
      landed[Math.max(0, Math.min(last, i + dRow))].push({ ...moveClip(seg, seg.timeline_start_sec + dt), segment_id: id });
      return copy;
    }),
  }));
  return {
    // Uma cópia pode passar do fim: o que sobra é aparado.
    edl: withDuration({ ...edl, tracks: tracks.map((track, i) => ({ ...track, segments: [...track.segments, ...landed[i]].sort((a, b) => a.timeline_start_sec - b.timeline_start_sec) })) }, edl.total_duration_sec),
    ids: out,
  };
}

/** Limites de deslocamento para o grupo não sair da timeline nem das camadas. Uma cópia só precisa
 *  começar dentro da sessão: uma camada de ponta a ponta não teria para onde ir. */
export function groupLimits(edl: Edl, ids: string[], copying = false) {
  let first = Infinity, end = 0, rowLo = Infinity, rowHi = -Infinity;
  edl.tracks.forEach((track, i) => track.segments.forEach(seg => {
    if (!ids.includes(seg.segment_id)) return;
    first = Math.min(first, seg.timeline_start_sec); end = Math.max(end, seg.timeline_end_sec);
    rowLo = Math.min(rowLo, i); rowHi = Math.max(rowHi, i);
  }));
  return { dtLo: -first, dtHi: copying ? Math.max(0, edl.total_duration_sec - first - 1) : edl.total_duration_sec - end, rowLo: -rowLo, rowHi: edl.tracks.length - 1 - rowHi, first };
}
