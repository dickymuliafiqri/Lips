/**
 * Splits raw chapter text into speakable segments.
 *
 * 1. Paragraphs are separated by blank lines (2+ newlines / whitespace-only lines).
 *    Single newlines inside a paragraph are merged back into one paragraph.
 *    Dialogue lines that stand alone (surrounded by blank lines) stay separate.
 * 2. Paragraphs longer than MAX_SEGMENT_CHARS are split into sentence chunks on
 *    ". ", "! ", "? ", with a hard split fallback when a single sentence is still
 *    too long.
 */

export const MAX_SEGMENT_CHARS = 600

const SENTENCE_END = /([.!?]+)(["'”’)\]]*)\s+/g

function hardSplit(text: string, max: number): string[] {
  const parts: string[] = []
  let rest = text.trim()
  while (rest.length > max) {
    let cut = rest.lastIndexOf(' ', max)
    if (cut < max * 0.4) cut = max
    parts.push(rest.slice(0, cut).trim())
    rest = rest.slice(cut).trim()
  }
  if (rest.length > 0) parts.push(rest)
  return parts
}

function splitLongParagraph(paragraph: string, max: number): string[] {
  const result: string[] = []
  let buffer = ''

  // Walk sentence boundaries: punctuation followed by whitespace.
  let lastIndex = 0
  SENTENCE_END.lastIndex = 0
  const boundaries: number[] = []
  let match: RegExpExecArray | null
  while ((match = SENTENCE_END.exec(paragraph)) !== null) {
    boundaries.push(match.index + match[0].length)
  }
  boundaries.push(paragraph.length)

  for (const boundary of boundaries) {
    const piece = paragraph.slice(lastIndex, boundary)
    lastIndex = boundary
    if (piece.length === 0) continue

    if (piece.length > max) {
      if (buffer.trim().length > 0) result.push(buffer.trim())
      buffer = ''
      result.push(...hardSplit(piece, max))
      continue
    }

    if (buffer.length + piece.length > max && buffer.trim().length > 0) {
      result.push(buffer.trim())
      buffer = piece
    } else {
      buffer += piece
    }
  }

  if (buffer.trim().length > 0) result.push(buffer.trim())
  return result
}

export function splitParagraphs(raw: string): string[] {
  if (!raw) return []
  const normalized = raw.replace(/\r\n?/g, '\n')

  // Split on blank lines: one or more lines that are empty after trimming.
  const blocks = normalized
    .split(/\n[ \t]*\n+/)
    .map((block) =>
      block
        .split('\n')
        .map((line) => line.trim())
        .filter((line) => line.length > 0)
        .join(' '),
    )
    .map((block) => block.trim())
    .filter((block) => block.length > 0)

  const segments: string[] = []
  for (const block of blocks) {
    if (block.length <= MAX_SEGMENT_CHARS) {
      segments.push(block)
    } else {
      segments.push(...splitLongParagraph(block, MAX_SEGMENT_CHARS))
    }
  }
  return segments
}

export function truncate(text: string, max = 120): string {
  if (text.length <= max) return text
  return text.slice(0, max - 1).trimEnd() + '…'
}
