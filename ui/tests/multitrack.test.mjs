import test from 'node:test'
import assert from 'node:assert/strict'
import { splitClip, moveClip, groupLimits, placeGroup, copyRange, clipEnd, withDuration, repeatClip, duplicateTrack, gainClip } from '../src/components/timeline/clipEdits.ts'

const clip = {
  segment_id: 'a', remix_mode: 'Direct',
  timeline_start_sec: 5, timeline_end_sec: 15,
  source_start_sec: 10, source_end_sec: 20,
  automation_points: [{ time_sec: 7, gain_db: -8 }]
}
const second = { ...moveClip(clip, 9), segment_id: 'b' }
const edl = {total_duration_sec: 30, tracks: [{segments:[clip]}, {segments:[second]}, {segments:[]}]}

test('Corte sem perda de amostra entre as duas partes', () => {
  const [a,b] = splitClip(clip, 8.000001, 48000)
  assert.equal(a.timeline_end_sec, 8)
  assert.equal(a.timeline_end_sec, b.timeline_start_sec)
  assert.equal(a.source_end_sec, 13)
  assert.equal(a.source_end_sec, b.source_start_sec)
  assert.notEqual(a.segment_id, b.segment_id)
  assert.equal(clipEnd(b),15)
})

test('Corte respeita o fim audível e uma margem de 16 ms', () => {
  const shorter = {...clip, source_end_sec: 13}
  for (const pos of [5.01, 7.99, 9]) assert.throws(()=>splitClip(shorter,pos,48000), /audível/)
})

test('Cortes seguidos em loop mantêm a posição do áudio original', () => {
  const right = splitClip({...clip,remix_mode:'Loop'},8,48000)[1]
  const last = splitClip(right,12,48000)[1]
  assert.equal(last.playback_trim.origin_id, clip.segment_id)
  assert.equal(last.playback_trim.offset_sec, 7)
  assert.equal(last.playback_trim.duration_sec, 10)
})

test('Mover acompanha automação sem alterar o histórico', () => {
  const shifted = moveClip(clip,6)
  assert.equal(shifted.automation_points[0].time_sec,8)
  assert.equal(shifted.automation_points[0].gain_db,-8)
  assert.equal(clip.automation_points[0].time_sec,7)
})

test('Duplicar duas faixas preserva distância e cria identificadores novos', () => {
  const {edl:out,ids} = placeGroup(edl,['a','b'],10,1,true)
  assert.deepEqual(out.tracks.map(t=>t.segments.length), [1,2,1])
  assert.equal(new Set([...ids,'a','b']).size,4)
  assert.equal(out.tracks[2].segments[0].timeline_start_sec-out.tracks[1].segments[1].timeline_start_sec,4)
  assert.equal(edl.tracks[2].segments.length,0)
})

test('Limites respeitam tanto a primeira como a última camada', () => {
  const {dtLo,dtHi,rowLo,rowHi}=groupLimits(edl,['a','b'])
  assert.equal(dtLo,-5)
  assert.equal(dtHi,11)
  assert.ok(rowLo===0)
  assert.equal(rowHi,1)
})

test('Copiar intervalo mantém as coordenadas na gravação', () => {
  const [part] = copyRange(edl.tracks[0],7,12,17,48000)
  assert.deepEqual([part.timeline_start_sec,part.timeline_end_sec,part.source_start_sec,part.source_end_sec],[17,22,12,17])
})

test('Reduzir a sessão corta o áudio no fim sem alterar o projeto de origem', () => {
  const short=withDuration(edl,8)
  assert.equal(short.tracks[1].segments.length,0)
  assert.equal(clipEnd(short.tracks[0].segments[0]),8)
  assert.equal(clipEnd(clip),15)
})

test('Copiar camada de ponta a ponta anda e é aparada no fim', () => {
  const full = {...clip, segment_id:'f', remix_mode:'SourceLoop', timeline_start_sec:0, timeline_end_sec:30, segment_seed:7}
  const session = {total_duration_sec:30, sample_rate:48000, tracks:[{id:'t',segments:[full]}]}
  assert.equal(groupLimits(session,['f']).dtHi,0)
  assert.equal(groupLimits(session,['f'],true).dtHi,29)
  const {edl:out,ids} = placeGroup(session,['f'],12,0,true)
  const copy = out.tracks[0].segments.find(s=>s.segment_id===ids[0])
  assert.deepEqual([copy.timeline_start_sec,copy.timeline_end_sec],[12,30])
  assert.equal(out.tracks[0].segments.length,2)
})

test('Repetir emenda sons contínuos, espaça eventos e para no fim', () => {
  const base = {total_duration_sec:100, sample_rate:48000}
  const loop = {...clip, segment_id:'l', remix_mode:'Texture_Weave', timeline_start_sec:0, timeline_end_sec:20, segment_seed:7}
  const three = repeatClip({...base,tracks:[{id:'t',segments:[loop]}]},'t','l',3)
  assert.deepEqual(three.edl.tracks[0].segments.map(s=>s.timeline_start_sec),[0,16,32,48])
  assert.equal(new Set(three.edl.tracks[0].segments.map(s=>s.segment_seed)).size,4)
  // Som recriado inteiro estica num clipe só; evento repete com silêncio.
  assert.deepEqual(repeatClip({...base,tracks:[{id:'t',segments:[loop]}]},'t','l',Infinity).edl.tracks[0].segments.map(s=>s.timeline_end_sec),[100])
  const hit = {...clip, segment_id:'h', remix_mode:'OneShot_Event', timeline_start_sec:0, timeline_end_sec:10, source_start_sec:0, source_end_sec:10}
  const hits = repeatClip({...base,tracks:[{id:'t',segments:[hit]}]},'t','h',Infinity,20).edl.tracks[0].segments
  assert.deepEqual(hits.map(s=>s.timeline_start_sec),[0,30,60,90])
  assert.throws(()=>repeatClip({...base,tracks:[{id:'t',segments:[{...loop,timeline_end_sec:100}]}]},'t','l',2),/Não há espaço/)
})

test('Duplicar camada cria ids novos e não vira segunda base', () => {
  const {edl:out,id} = duplicateTrack({total_duration_sec:30,sample_rate:48000,tracks:[{id:'trk_rain_base',name:'Chuva',role:'base_ambience',segments:[clip]}]},'trk_rain_base')
  assert.equal(out.tracks.length,2)
  assert.equal(out.tracks[1].id,id)
  assert.match(id,/^[a-z0-9_-]{2,40}$/)
  assert.equal(out.tracks[1].role,'secondary_texture')
  assert.notEqual(out.tracks[1].segments[0].segment_id,'a')
  assert.equal(gainClip(clip,2).automation_points[0].gain_db,-6)
})
