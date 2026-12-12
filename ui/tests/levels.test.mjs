import test from 'node:test'
import assert from 'node:assert/strict'
import { gainLabel, gainPercent, parseGain } from '../src/components/timeline/levels.ts'

test('o ganho manual aceita vírgula, ponto e o limite superior de +12 dB', () => {
  for (const [text, value] of [['+12',12],['-48',-48],[' 8,5 ',8.5],['-.5',-.5],['-7.55',-7.6],['0',0]]) {
    assert.equal(parseGain(text), value)
    assert.equal(parseGain(gainLabel(value)), value)
  }
  assert.equal(gainLabel(-0.001), '0.0')
})

test('entradas inválidas não substituem o valor da faixa por zero ou pelo limite', () => {
  for (const text of ['','  ','+','-', '1.5,2','1e1','10dB','12,01','-48.01','NaN','Infinity']) {
    assert.equal(parseGain(text), undefined)
  }
})

test('o mixer e a timeline usam a mesma escala e permitem subir além de +6 dB', () => {
  assert.deepEqual([-48,-18,0,6,12].map(gainPercent), [0,50,80,90,100])
  for (let i=-480; i<=120; i++) assert.equal(parseGain(gainLabel(i/10)), i/10)
})
