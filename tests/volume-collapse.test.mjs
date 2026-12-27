import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import {
  UNFILED_KEY,
  defaultExpanded,
  resolveExpanded,
  storageKey,
} from '../src/lib/volumeCollapse.ts'

describe('volumeCollapse defaults', () => {
  it('opens the first volume and closes the rest', () => {
    assert.deepEqual(defaultExpanded(['v1', 'v2', 'v3']), {
      v1: true,
      v2: false,
      v3: false,
    })
  })

  it('keeps a single volume open', () => {
    assert.deepEqual(defaultExpanded(['v1']), { v1: true })
  })

  it('keeps the unfiled group closed by default', () => {
    assert.deepEqual(defaultExpanded(['v1', UNFILED_KEY]), {
      v1: true,
      [UNFILED_KEY]: false,
    })
  })

  it('returns empty for no volumes', () => {
    assert.deepEqual(defaultExpanded([]), {})
  })
})

describe('resolveExpanded', () => {
  it('saved values win, new volumes use defaults, stale ids are dropped', () => {
    const resolved = resolveExpanded(['v1', 'v2', 'v3'], { v1: false, v2: true, old: true })
    assert.deepEqual(resolved, { v1: false, v2: true, v3: false })
  })

  it('ignores non-boolean saved values', () => {
    const resolved = resolveExpanded(['v1', 'v2'], { v1: 'yes', v2: true })
    assert.deepEqual(resolved, { v1: true, v2: true })
  })

  it('falls back to defaults without saved state', () => {
    assert.deepEqual(resolveExpanded(['v1', 'v2'], null), { v1: true, v2: false })
  })
})

describe('storageKey', () => {
  it('is namespaced per book', () => {
    assert.equal(storageKey('book-1'), 'lips.book.volumes.book-1')
  })
})
