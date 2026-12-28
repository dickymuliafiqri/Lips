import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  MAX_DURATION_S,
  MIN_DURATION_S,
  runningTextDuration,
  shouldRun,
} from '../src/lib/runningText.ts'

describe('shouldRun', () => {
  it('runs only when the text really overflows', () => {
    assert.equal(shouldRun(300, 200), true)
    assert.equal(shouldRun(203, 200), false, 'a few pixels are not worth animating')
    assert.equal(shouldRun(150, 200), false)
    assert.equal(shouldRun(300, 0), false, 'not laid out yet')
    assert.equal(shouldRun(Number.NaN, 200), false)
  })
})

describe('runningTextDuration', () => {
  it('scales with the distance and the speed', () => {
    assert.equal(runningTextDuration(40, 40), 4, 'clamped to the minimum')
    assert.equal(runningTextDuration(400, 40), 10)
    assert.equal(runningTextDuration(400, 80), 5)
  })

  it('clamps to the readable range', () => {
    assert.equal(runningTextDuration(1), MIN_DURATION_S)
    assert.equal(runningTextDuration(100000, 1), MAX_DURATION_S)
  })

  it('handles invalid input', () => {
    assert.equal(runningTextDuration(0), MIN_DURATION_S)
    assert.equal(runningTextDuration(-5), MIN_DURATION_S)
    assert.equal(runningTextDuration(Number.NaN), MIN_DURATION_S)
    assert.equal(runningTextDuration(400, 0), 10, 'falls back to the default speed')
  })
})
