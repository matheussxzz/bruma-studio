import test from 'node:test'
import assert from 'node:assert/strict'
import { clipEnd, continuousJoins, moveClip, splitClip, trimClip } from '../src/components/timeline/clipEdits.ts'
import * as T from '../src/components/timeline/timeRange.ts'
import * as V from '../src/components/timeline/envelope.ts'

const clip = (segment_id, start, end, more = {}) => ({ segment_id, source_clip_id: 'clip_' + segment_id, remix_mode: 'Texture_Weave',
  source_start_sec: 0, source_end_sec: 30, timeline_start_sec: start, timeline_end_sec: end, crossfade_ms: 3000, ...more })
const session = () => ({ total_duration_sec: 100, sample_rate: 48000, project_id: 'p',
  chapter_markers: [[0, 'Um'], [35, 'Dois'], [70, 'Três']].map(([time_sec, label]) => ({ time_sec, label, highlight_audition: false })),
  user_markers: [{ time_sec: 60, label: 'Aqui', highlight_audition: false }],
  master_automation: [{ time_sec: 0, gain_db: 0 }, { time_sec: 80, gain_db: -8 }],
  tracks: [
    { id: 'chuva', segments: [clip('a', 0, 100)], gain_automation: [{ time_sec: 50, gain_db: -3 }],
      dsp_chain: { pan_automation: [{ time_sec: 90, pan: 1 }], distance_automation: [{ time_sec: 90, distance: 1 }],
        tone_automation: [{ time_sec: 90, bands: [[.1, .2], [.3, .4], [.5, .6]] }], scene_automation: [{ time_sec: 90, occlusion_pct: 1, width: 1, distance: 0 }] } },
    { id: 'trovao', segments: [clip('t1', 10, 18, { remix_mode: 'OneShot_Event', source_end_sec: 8 }), clip('t2', 32, 40, { remix_mode: 'OneShot_Event', source_end_sec: 8 }), clip('t3', 60, 68, { remix_mode: 'OneShot_Event', source_end_sec: 8, automation_points: [{ time_sec: 61, gain_db: -4 }], edit: { pan_points: [{ time_sec: 61, pan: .5 }] } })] },
  ] })
const spans = track => track.segments.map(s => [s.timeline_start_sec, clipEnd(s)])

test('apagar um intervalo deixa o vazio, só nas faixas escolhidas', () => {
  const edl = session(), next = T.deleteRange(edl, { start: 30, end: 50 })
  assert.deepEqual(spans(next.tracks[0]), [[0, 30], [50, 100]])
  assert.deepEqual(spans(next.tracks[1]), [[10, 18], [60, 68]])
  assert.equal(next.chapter_markers, edl.chapter_markers)
  assert.equal(T.deleteRange(edl, { start: 30, end: 50, tracks: ['chuva'] }).tracks[1], edl.tracks[1])
  assert.deepEqual(spans(edl.tracks[0]), [[0, 100]], 'o original não muda')
})

test('apagar com ripple puxa todas as faixas, curvas, atos e marcadores juntos', () => {
  const next = T.deleteRange(session(), { start: 30, end: 50 }, true)
  assert.deepEqual(spans(next.tracks[0]), [[0, 30], [30, 80]])
  assert.deepEqual(spans(next.tracks[1]), [[10, 18], [40, 48]])
  assert.equal(next.tracks[1].segments[1].automation_points[0].time_sec, 41)
  assert.equal(next.tracks[1].segments[1].edit.pan_points[0].time_sec, 41)
  const dsp = next.tracks[0].dsp_chain
  for (const lane of ['pan_automation', 'distance_automation', 'tone_automation', 'scene_automation']) assert.equal(dsp[lane].at(-1).time_sec, 70, lane)
  assert.equal(next.master_automation.at(-1).time_sec, 60)
  assert.deepEqual(next.chapter_markers.map(m => [m.time_sec, m.label]), [[0, 'Um'], [30, 'Dois'], [50, 'Três']])
  assert.equal(next.user_markers[0].time_sec, 40)
  // O som recriado continua de onde estaria.
  assert.equal(next.tracks[0].segments[1].playback_trim.offset_sec, 50)
})

test('ripple só em algumas faixas não anda com atos nem com a mixagem', () => {
  const edl = session(), next = T.deleteRange(edl, { start: 30, end: 50, tracks: ['trovao'] }, true)
  assert.equal(next.tracks[0], edl.tracks[0])
  assert.equal(next.chapter_markers, edl.chapter_markers)
  assert.deepEqual(spans(next.tracks[1]), [[10, 18], [40, 48]])
})

test('inserir silêncio abre espaço em tudo e corta o que passa do fim', () => {
  const { edl, cut } = T.insertSilence(session(), 40, 10)
  assert.deepEqual(spans(edl.tracks[0]), [[0, 40], [50, 100]])
  assert.deepEqual(spans(edl.tracks[1]), [[10, 18], [32, 40], [70, 78]])
  assert.equal(cut, 1)
  assert.deepEqual(edl.chapter_markers.map(m => m.time_sec), [0, 35, 80])
  assert.equal(edl.tracks[0].dsp_chain.scene_automation.at(-1).time_sec, 100)
  assert.equal(edl.tracks[0].gain_automation.at(-1).time_sec, 60)
})

test('ganho e fade do intervalo não mexem fora dele', () => {
  const at = (edl, t) => V.valueAt(V.clipEnvelope(edl.tracks[0].segments[0], 'volume'), t)
  const louder = T.gainRange(session(), { start: 20, end: 40, tracks: ['chuva'] }, 5)
  assert.deepEqual([10, 21, 30, 39, 41, 90].map(t => at(louder, t)), [0, 5, 5, 5, 0, 0])
  const again = T.gainRange(louder, { start: 20, end: 40 }, -5)
  assert.ok([10, 21, 30, 39, 41].every(t => Math.abs(at(again, t)) < 1e-9))
  const fade = T.fadeRange(session(), { start: 20, end: 40 }, false)
  assert.deepEqual([19, 20, 30, 40, 41].map(t => Math.round(at(fade, t))), [0, 0, -30, -60, 0])
})

test('Shift + Delete fecha o buraco e mantém a emenda com o anterior', () => {
  const edl = { ...session(), tracks: [{ id: 'x', segments: [clip('a', 0, 20), clip('b', 16, 40), clip('c', 36, 60), clip('d', 70, 80)] }] }
  assert.deepEqual(spans(T.rippleDelete(edl, ['b']).tracks[0]), [[0, 20], [16, 40], [50, 60]])
  assert.deepEqual(spans(T.rippleDelete(edl, ['b', 'c']).tracks[0]), [[0, 20], [26, 36]])
})

test('ripple trim leva os clipes seguintes; a borda esquerda não sai do lugar', () => {
  const edl = { ...session(), tracks: [{ id: 'x', segments: [clip('a', 0, 20), clip('b', 20, 40), clip('c', 50, 60)] }] }
  assert.deepEqual(spans(T.rippleTrim(edl, ['b'], 'right', -5).edl.tracks[0]), [[0, 20], [20, 35], [45, 55]])
  const left = T.rippleTrim(edl, ['b'], 'left', 5).edl.tracks[0]
  assert.deepEqual(spans(left), [[0, 20], [20, 35], [45, 55]])
  assert.equal(left.segments[1].playback_trim.offset_sec, 5)
  assert.equal(T.rippleTrim(edl, ['a'], 'right', 50).cut, 1)
})

test('envelope: criar, mover, apagar e dobrar pontos em clipe e faixa', () => {
  const edl = session()
  for (const target of [{ track: 'chuva', clip: 'a', kind: 'volume' }, { track: 'chuva', clip: 'a', kind: 'pan' }, { track: 'chuva', kind: 'volume' }, { track: 'chuva', kind: 'pan' }]) {
    const [lo, hi] = V.LIMITS[target.kind], before = V.readEnvelope(edl, target)
    const added = V.addPoint(before, target.kind, 30, hi + 5)
    assert.equal(added.points[added.index].v, hi)
    const two = V.addPoint(added.points, target.kind, 40, lo)
    const moved = V.movePoint(two.points, target.kind, two.index, 5, 0)
    assert.ok(moved[two.index].t > 30, 'não passa do vizinho')
    const saved = V.writeEnvelope(edl, target, moved)
    assert.deepEqual(V.readEnvelope(saved, target), moved)
    assert.deepEqual(V.removePoint(V.removePoint(moved, two.index), added.index), before)
    assert.deepEqual(V.readEnvelope(edl, target), before, 'desfazer volta ao original')
  }
  const points = [{ t: 0, v: 0 }, { t: 10, v: -10 }, { t: 20, v: 0 }]
  assert.deepEqual(V.moveSection(points, 'volume', 5, 3).map(p => p.v), [3, -7, 0])
  assert.ok(Math.abs(V.valueAt(V.toggleCurve(points, 0), 2) + 2) < 1e-9, 'reta como no motor')
  assert.ok(Math.abs(V.valueAt(points, 12) + 9.045) < .01, 'suave como no motor')
  for (const db of [-60, -30, -6, 0, 4, 9, 12]) assert.ok(Math.abs(V.valueOf('volume', V.levelOf('volume', db)) - db) < 1e-9)
})

test('dividir e aparar mantêm rampas e emendas válidas', () => {
  const edited = clip('a', 0, 20, { edit: { fade_in_sec: 8, fade_out_sec: 8, join_sec: 5, join_curve: 'linear' } })
  const [left, right] = splitClip(edited, 5, 48000)
  assert.deepEqual([left.edit.fade_in_sec, left.edit.fade_out_sec, left.edit.join_sec], [5, 0, 5])
  assert.deepEqual([right.edit.fade_in_sec, right.edit.fade_out_sec, right.edit.join_sec], [undefined, 8, undefined])
  const short = trimClip(edited, 'right', -12).edit
  assert.ok(short.fade_in_sec + short.fade_out_sec <= 8 + 1e-9)
  assert.equal(moveClip(clip('p', 0, 9, { edit: { pan_points: [{ time_sec: 3, pan: 1 }] } }), 10).edit.pan_points[0].time_sec, 13)
})

test('a duração do crossfade escolhida à mão vale na tela como no motor', () => {
  const join = (a, b) => continuousJoins([a, b])[0]
  assert.equal(join(clip('a', 0, 20), clip('b', 20, 50, { edit: { join_sec: 8 } })).end, 28)
  assert.equal(join(clip('a', 0, 20), clip('b', 20, 50, { edit: { join_sec: 99 } })).end, 30)
})

test('marcadores e atos: criar, mover, renomear, reordenar, apagar e navegar', () => {
  let edl = T.addMark(session(), 20)
  assert.deepEqual(edl.user_markers.map(m => [m.time_sec, m.label]), [[20, 'Marcador 2'], [60, 'Aqui']])
  assert.throws(() => T.addMark(edl, 20), /Já existe/)
  edl = T.changeMark(edl, { kind: 'mark', index: 0 }, { time: 75, label: 'Fim' })
  assert.deepEqual(edl.user_markers.map(m => m.label), ['Aqui', 'Fim'])
  edl = T.swapMark(edl, { kind: 'mark', index: 0 }, 1)
  assert.deepEqual(edl.user_markers.map(m => [m.time_sec, m.label]), [[60, 'Fim'], [75, 'Aqui']])
  edl = T.deleteMark(edl, { kind: 'mark', index: 0 })
  assert.equal(edl.user_markers.length, 1)
  assert.equal(T.changeMark(edl, { kind: 'act', index: 0 }, { time: 9 }).chapter_markers[0].time_sec, 0)
  assert.throws(() => T.deleteMark(edl, { kind: 'act', index: 0 }), /começo/)
  assert.deepEqual([T.nextMark(edl, 0, 1), T.nextMark(edl, 72, 1), T.nextMark(edl, 80, 1), T.nextMark(edl, 72, -1)], [35, 75, 100, 70])
})

test('encaixe, ordem das faixas e repetição sorteada', () => {
  assert.equal(T.snapTime(17.6, T.snapTargets(session(), 17.6, 10, 3), 1), 18)
  assert.equal(T.snapTime(14, T.snapTargets(session(), 14, 10, 3), 1), 14)
  assert.deepEqual(T.moveTrack(session(), 0, 1).tracks.map(t => t.id), ['trovao', 'chuva'])
  const edl = { ...session(), total_duration_sec: 3600 }
  const { edl: next, ids } = T.repeatRandom(edl, 'trovao', 't1', { minSec: 120, maxSec: 420, copies: Infinity, gainDb: 3, pan: .4 })
  const copies = next.tracks[1].segments.filter(s => ids.includes(s.segment_id))
  assert.ok(copies.length > 5)
  copies.forEach((s, i) => {
    const gap = s.timeline_start_sec - clipEnd(i ? copies[i - 1] : edl.tracks[1].segments[0])
    assert.ok(gap >= 119.9 && gap <= 420.1, String(gap))
    assert.ok(Math.abs(V.clipGain(s)) <= 3 && Math.abs(s.edit.pan_points[0].pan) <= .4)
  })
  assert.throws(() => T.repeatRandom(edl, 'trovao', 't1', { minSec: 9, maxSec: 3, copies: 2, gainDb: 0, pan: 0 }), /máximo/)
})
