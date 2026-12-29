import test from 'node:test'
import assert from 'node:assert/strict'
import { plural, panLabel } from '../src/text.ts'

test('plural em português', () => {
  assert.deepEqual([0, 1, 10].map(n => plural(n, 'categoria', 'categorias')), ['0 categorias', '1 categoria', '10 categorias'])
})
test('panorama igual no Mixer, na timeline e no Inspetor', () => {
  assert.deepEqual([-1, -.05, 0, .004, .05].map(panLabel), ['E 100%', 'E 5%', 'Centro', 'Centro', 'D 5%'])
})
