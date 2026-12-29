import test from 'node:test'
import assert from 'node:assert/strict'
import { duplicateClip, coveredClips, placeGroup } from '../src/components/timeline/clipEdits.ts'

const clip = (id, start, end, mode = 'OneShot_Event') => ({ segment_id: id, source_clip_id: 'c', remix_mode: mode, crossfade_ms: 400,
  timeline_start_sec: start, timeline_end_sec: end, source_start_sec: 0, source_end_sec: end - start })
const edl = (...segments) => ({ total_duration_sec: 600, sample_rate: 48000, tracks: [{ id: 't', segments }] })
const spans = next => next.tracks[0].segments.map(s => [s.timeline_start_sec, s.timeline_end_sec])

test('duplicar usa o próximo espaço livre em que a cópia cabe', () => {
  // 20–25 é curto demais para 10 s; o primeiro espaço que serve começa em 40.
  const next = duplicateClip(edl(clip('a', 0, 10), clip('b', 10, 20), clip('c', 25, 40)), 't', 'a', false)
  assert.deepEqual(spans(next.edl), [[0, 10], [10, 20], [25, 40], [40, 50]])
  assert.equal(coveredClips(next.edl, [next.id]), 0)
})

test('empurrar abre espaço e conta o que passou do fim', () => {
  const next = duplicateClip(edl(clip('a', 0, 10), clip('b', 10, 20), clip('c', 595, 600)), 't', 'a', true)
  assert.deepEqual(spans(next.edl), [[0, 10], [10, 20], [20, 30]])
  assert.equal(next.cut, 1)
  assert.equal(coveredClips(next.edl, [next.id]), 0)
})

test('som contínuo se emenda com o original, sem cobrir o vizinho', () => {
  const next = duplicateClip(edl(clip('a', 0, 100, 'SourceLoop'), clip('b', 300, 400, 'SourceLoop')), 't', 'a', false)
  assert.deepEqual(spans(next.edl), [[0, 100], [96, 196], [300, 400]])
  assert.equal(coveredClips(next.edl, [next.id]), 0)
})

test('camada cheia recusa em vez de cobrir, e colar por cima é avisado', () => {
  const full = edl(clip('a', 0, 300), clip('b', 300, 600))
  assert.throws(() => duplicateClip(full, 't', 'a', false), /espaço livre/)
  const pasted = placeGroup(full, ['a'], 100, 0, true)
  assert.equal(coveredClips(pasted.edl, pasted.ids), 2)
})
