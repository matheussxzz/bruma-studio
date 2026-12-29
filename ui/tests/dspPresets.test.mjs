import test from 'node:test'
import assert from 'node:assert/strict'
import { DSP_PRESETS, touchDsp, cleanSound } from '../src/components/ai-dock/dspPresets.ts'
import { verdictLabel, isBlocked } from '../src/originality.ts'

test('o preset dá o mesmo som, venha de onde vier', () => {
  for (const last of DSP_PRESETS) for (const first of DSP_PRESETS)
    assert.deepEqual(touchDsp(touchDsp({ ir_preset: 'x' }, first.patch), last.patch), touchDsp({}, last.patch), first.id + ' → ' + last.id)
  assert.equal(touchDsp({ warmth_enabled: true }, DSP_PRESETS[1].patch).warmth_enabled, false)
})

test('limpar respeita o que a pessoa ajustou e conta o que fez', () => {
  const edl = { tracks: [
    { id: 'a', name: 'Chuva', role: 'base_ambience', dsp_chain: touchDsp({}, { highpass_hz: 20 }) },
    { id: 'b', name: 'Vento', role: 'secondary_texture' },
  ] }
  const clean = cleanSound(edl)
  assert.equal(clean.edl.tracks[0].dsp_chain.highpass_hz, 20)
  assert.equal(clean.edl.tracks[1].dsp_chain.highpass_hz, 22)
  assert.match(clean.report, /Chuva: .*mantive seu ajuste \(corte de graves em 28 Hz\)\nVento: efeitos ligados/)
  assert.equal(cleanSound(clean.edl).changed, false)
  assert.equal(edl.tracks[1].dsp_chain, undefined)
})

test('sem histórico publicado não aparece como aprovada', () => {
  assert.equal(verdictLabel({ approved: true, verdict: 'sem_historico' }), 'Sem histórico publicado para comparar')
  assert.equal(verdictLabel({ approved: true, verdict: 'alerta', blocks: false }), 'Alerta')
  assert.equal(isBlocked({ approved: false }), true)
  assert.equal(isBlocked({ approved: false, blocks: false }), false)
})
