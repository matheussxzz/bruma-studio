import test from 'node:test'
import assert from 'node:assert/strict'
import { meanderDb } from '../src/components/timeline/meander.ts'

test('a onda da timeline é a mesma que o motor aplica ao volume', () => {
  // Os mesmos valores do teste `meander_stays_within_range_and_matches_the_timeline` em dsp.rs.
  for (const [time, db] of [[0, -0.44368079905959745], [600, -0.2273689603482949], [7200.5, 0.9591271588905478]])
    assert.ok(Math.abs(meanderDb('proj_a', 'trk_base', time) - db) < 1e-9)
})
