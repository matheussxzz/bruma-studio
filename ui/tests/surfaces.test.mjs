import test from 'node:test'
import assert from 'node:assert/strict'
import { surfaceLine, titleIntensity } from '../src/components/intake/surfaces.ts'

test('A força escrita no título vence as palavras calmas da narrativa', () => {
  assert.equal(titleIntensity('Relaxe à janela com chuva forte no telhado de metal'), 'intensa')
  assert.equal(titleIntensity('Duerme con lluvia fuerte y constante'), 'intensa')
  assert.equal(titleIntensity('Chuva fraca e constante'), 'suave')
  assert.equal(titleIntensity('Chuva constante'), 'equilibrada')
  assert.equal(titleIntensity('Chuva miúda no vidro'), 'suave')
  assert.equal(titleIntensity('Conforto de uma noite'), undefined)
  assert.equal(surfaceLine('telhado'), 'Superfície da chuva: telhado')
  assert.equal(surfaceLine(), '')
})
