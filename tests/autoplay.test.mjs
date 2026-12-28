import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  nextChapterAfter,
  shouldAutoGenerateNext,
  shouldAutoplayNext,
} from '../src/lib/autoplay.ts'

const chapters = [
  { id: 'c3', idx: 2 },
  { id: 'c1', idx: 0 },
  { id: 'c2', idx: 1 },
]

describe('nextChapterAfter', () => {
  it('returns the next chapter by idx order', () => {
    assert.equal(nextChapterAfter(chapters, 'c1')?.id, 'c2')
    assert.equal(nextChapterAfter(chapters, 'c2')?.id, 'c3')
  })

  it('returns null for the last chapter or unknown ids', () => {
    assert.equal(nextChapterAfter(chapters, 'c3'), null)
    assert.equal(nextChapterAfter(chapters, 'nope'), null)
    assert.equal(nextChapterAfter(chapters, null), null)
  })

  it('crosses volumes (chapters are book-wide ordered)', () => {
    const withVolumes = [
      { id: 'v1c1', idx: 0, volumeId: 'v1' },
      { id: 'v2c1', idx: 1, volumeId: 'v2' },
    ]
    assert.equal(nextChapterAfter(withVolumes, 'v1c1')?.id, 'v2c1')
  })
})

describe('shouldAutoplayNext', () => {
  const base = {
    enabled: true,
    nextChapterId: 'c2',
    endedWaitingForNext: true,
    generationRunning: false,
    currentChapterId: 'c1',
  }

  it('triggers when enabled, ended and not generating', () => {
    assert.equal(shouldAutoplayNext(base), true)
  })

  it('does nothing when disabled or still playing', () => {
    assert.equal(shouldAutoplayNext({ ...base, enabled: false }), false)
    assert.equal(shouldAutoplayNext({ ...base, endedWaitingForNext: false }), false)
  })

  it('waits while generation is running', () => {
    assert.equal(shouldAutoplayNext({ ...base, generationRunning: true }), false)
  })

  it('does nothing without a next chapter or on the same chapter', () => {
    assert.equal(shouldAutoplayNext({ ...base, nextChapterId: null }), false)
    assert.equal(shouldAutoplayNext({ ...base, nextChapterId: 'c1' }), false)
    assert.equal(shouldAutoplayNext({ ...base, currentChapterId: null }), false)
  })
})

describe('shouldAutoGenerateNext', () => {
  const base = {
    enabled: true,
    currentChapterId: 'c1',
    nextChapterId: 'c2',
    nextPendingCount: 3,
    nextDoneCount: 0,
    alreadyQueuedId: null,
  }

  it('queues the next chapter when it still has pending paragraphs', () => {
    assert.equal(shouldAutoGenerateNext(base), true)
  })

  it('skips when disabled, no next chapter, or already queued', () => {
    assert.equal(shouldAutoGenerateNext({ ...base, enabled: false }), false)
    assert.equal(shouldAutoGenerateNext({ ...base, nextChapterId: null }), false)
    assert.equal(shouldAutoGenerateNext({ ...base, alreadyQueuedId: 'c2' }), false)
    assert.equal(shouldAutoGenerateNext({ ...base, nextChapterId: 'c1' }), false)
  })

  it('skips when the next chapter has nothing left to generate', () => {
    assert.equal(shouldAutoGenerateNext({ ...base, nextPendingCount: 0, nextDoneCount: 5 }), false)
  })
})
