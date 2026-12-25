import { describe, it } from 'node:test'
import assert from 'node:assert/strict'
import { splitParagraphs, MAX_SEGMENT_CHARS } from '../src/lib/text.ts'

describe('splitParagraphs', () => {
  it('splits on blank lines and merges single newlines', () => {
    const raw = 'First line\nsecond line.\n\n\nThird paragraph.\n'
    assert.deepEqual(splitParagraphs(raw), ['First line second line.', 'Third paragraph.'])
  })

  it('keeps standalone dialogue lines separate', () => {
    const raw = 'He walked in.\n\n"Hello," she said.\n\nHe nodded.'
    assert.deepEqual(splitParagraphs(raw), ['He walked in.', '"Hello," she said.', 'He nodded.'])
  })

  it('handles CRLF and whitespace-only separators', () => {
    const raw = 'One.\r\n\r\n  \r\nTwo.'
    assert.deepEqual(splitParagraphs(raw), ['One.', 'Two.'])
  })

  it('splits long paragraphs on sentence boundaries', () => {
    const sentence = 'This is a moderately long sentence that pads the paragraph out nicely. '
    const raw = sentence.repeat(20).trim()
    assert.ok(raw.length > MAX_SEGMENT_CHARS)
    const parts = splitParagraphs(raw)
    assert.ok(parts.length > 1)
    for (const part of parts) {
      assert.ok(part.length <= MAX_SEGMENT_CHARS, `chunk too long: ${part.length}`)
      assert.ok(part.endsWith('.'))
    }
    assert.equal(parts.join(' '), raw)
  })

  it('hard splits when there are no spaces at all', () => {
    const raw = 'a'.repeat(1500)
    const parts = splitParagraphs(raw)
    assert.equal(parts.length, 3)
    assert.ok(parts.every((p) => p.length <= MAX_SEGMENT_CHARS))
    assert.equal(parts.join(''), raw)
  })

  it('returns empty for empty/whitespace input', () => {
    assert.deepEqual(splitParagraphs(''), [])
    assert.deepEqual(splitParagraphs('   \n\n  '), [])
  })
})
