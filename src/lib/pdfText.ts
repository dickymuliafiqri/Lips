/**
 * Pure helpers for PDF import: header/footer stripping, paragraph joining,
 * chapter-start detection tiers, printed-TOC parsing and title/volume
 * detection. Everything here operates on already-extracted page lines so it
 * can be unit-tested in plain Node (no pdf.js, no network).
 *
 * The pdf.js glue lives in `pdfImport.ts` and feeds these functions.
 */

export interface PdfTextLine {
  text: string
  fontSize?: number
  /** Vertical position, larger = higher on the page (when known). */
  y?: number
}

export interface ChapterStart {
  title: string
  pageIndex: number
  /** How many lines at the top of the page belong to the heading. */
  headingLineCount?: number
}

export interface PdfChapterDraft {
  title: string
  /** 0-based PDF page index of the first page. */
  startPage: number
  /** 0-based PDF page index of the last page (inclusive). */
  endPage: number
  text: string
  charCount: number
}

export type PdfStrategy = 'outline' | 'font' | 'printed-toc' | 'patterns' | 'none'

export interface ChapterDetection {
  starts: ChapterStart[]
  strategy: PdfStrategy
  warnings: string[]
}

const SPELL_NUMBERS =
  'satu|dua|tiga|empat|lima|enam|tujuh|delapan|sembilan|sepuluh|sebelas|dua belas|tiga belas|empat belas|lima belas|enam belas|tujuh belas|delapan belas|sembilan belas|dua puluh|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|thirteen|fourteen|fifteen|sixteen|seventeen|eighteen|nineteen|twenty'

const HEADING_PATTERNS: RegExp[] = [
  new RegExp(`^(bab|chapter|cap[ií]tulo|chapitre|kapitel)\\s+(\\d+|${SPELL_NUMBERS})\\b`, 'i'),
  /^(prolog|prologue|epilog|epilogue|interlude|afterword)\b/i,
  /^(catatan penulis|kata penutup|edisi spesial|special edition|side story|bonus chapter)\b/i,
]

/** Removes zero-width characters and normalizes NBSP to a plain space. */
export function cleanInline(text: string): string {
  return text
    .replace(/[\u200B\u200C\u200D\uFEFF]/g, '')
    .replace(/\u00A0/g, ' ')
    .replace(/[ \t]+/g, ' ')
    .trim()
}

export interface PdfTextItemLike {
  str: string
  hasEOL?: boolean
  transform?: ArrayLike<number>
}

/**
 * Groups pdf.js text items into lines (shared by the browser glue and the
 * Node verification script). Font size comes from the item transform scale;
 * lines are sorted top-to-bottom, left-to-right.
 */
export function linesFromTextItems(items: PdfTextItemLike[]): PdfTextLine[] {
  const lines: PdfTextLine[] = []
  let current: PdfTextLine | null = null
  for (const item of items) {
    const tr = item.transform
    const fontSize = tr ? Math.hypot(tr[0] ?? 0, tr[1] ?? 0) || Math.abs(tr[3] ?? 0) : undefined
    const y = tr ? tr[5] : undefined
    if (!current) {
      current = { text: '', fontSize, y }
    }
    current.text += item.str
    if (fontSize !== undefined) {
      current.fontSize = Math.max(current.fontSize ?? 0, fontSize)
    }
    if (item.hasEOL) {
      lines.push({ ...current, y: current.y ?? y })
      current = null
    }
  }
  if (current && current.text.trim().length > 0) lines.push(current)
  lines.sort((a, b) => {
    const ay = a.y ?? 0
    const by = b.y ?? 0
    if (by !== ay) return by - ay
    return 0
  })
  return lines
}

export function normalizeTitleKey(text: string): string {
  return cleanInline(text)
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()
    .replace(/\s+/g, ' ')
}

function lineTemplate(text: string): string {
  return cleanInline(text).replace(/\d+/g, '#').replace(/\s+/g, ' ').slice(0, 120)
}

function nonEmptyIndexes(lines: PdfTextLine[]): number[] {
  const out: number[] = []
  lines.forEach((line, i) => {
    if (line.text.trim().length > 0) out.push(i)
  })
  return out
}

/**
 * Removes the running header/footer: a line template (digits normalized) that
 * appears within the first/last two non-empty lines of more than half of all
 * pages. Returns new page arrays; blank separator lines are preserved.
 */
export function stripRepeatedHeaderFooter(pages: PdfTextLine[][]): PdfTextLine[][] {
  if (pages.length < 4) return pages.map((page) => page.slice())
  const counts = new Map<string, number>()
  const perPage = pages.map((page) => {
    const idx = nonEmptyIndexes(page)
    const edge = new Set<number>()
    idx.slice(0, 2).forEach((i) => edge.add(i))
    idx.slice(-2).forEach((i) => edge.add(i))
    const templates = new Set<string>()
    for (const i of edge) {
      const t = lineTemplate(page[i]!.text)
      if (t.length >= 8) templates.add(t)
    }
    for (const t of templates) counts.set(t, (counts.get(t) ?? 0) + 1)
    return edge
  })
  const threshold = Math.floor(pages.length * 0.5)
  const remove = new Set<string>()
  for (const [template, count] of counts) {
    if (count > threshold) remove.add(template)
  }
  if (remove.size === 0) return pages.map((page) => page.slice())
  return pages.map((page, p) =>
    page.filter((line, i) => {
      if (!perPage[p]!.has(i)) return true
      return !remove.has(lineTemplate(line.text))
    }),
  )
}

function isSceneBreak(line: string): boolean {
  return /^[•·▪◦\-=*#☆★\s]+$/.test(line) && line.length <= 12
}

/**
 * Joins wrapped lines of one chapter-range into paragraph text.
 * Blank lines are paragraph breaks; single newlines join with a space
 * (or directly when the previous line ends in a hyphenated word break).
 * Page boundaries: a new page continues the paragraph unless the previous
 * page ended with terminal punctuation or a scene break.
 */
export function joinChapterText(pageLines: PdfTextLine[][]): string {
  const paragraphs: string[] = []
  let current = ''

  const flush = () => {
    const text = current.trim().replace(/[ \t]+/g, ' ')
    if (text.length > 0) paragraphs.push(text)
    current = ''
  }

  const appendLine = (line: string) => {
    const text = cleanInline(line)
    if (text.length === 0) {
      flush()
      return
    }
    if (current.length === 0) {
      current = text
      return
    }
    if (/[A-Za-z]-$/.test(current) && /^[a-z]/.test(text)) {
      // Word split across lines: "terbimu-\nla" style hyphenation (rare in
      // these PDFs, mostly extraction artifacts) — glue without the hyphen.
      current = current.slice(0, -1) + text
    } else {
      current += ` ${text}`
    }
  }

  pageLines.forEach((lines, pageIdx) => {
    const nonEmpty = lines.map((l) => cleanInline(l.text)).filter((l) => l.length > 0)
    if (pageIdx > 0 && nonEmpty.length > 0) {
      // Decide whether the page break separates paragraphs.
      const allPrev: string[] = []
      for (let p = pageIdx - 1; p >= 0; p--) {
        const prevLines = pageLines[p]!.map((l) => cleanInline(l.text)).filter((l) => l.length > 0)
        allPrev.push(...prevLines)
        if (prevLines.length > 0) break
      }
      const prevLast = allPrev[0] ?? ''
      const nextFirst = nonEmpty[0]!
      const prevEndsSentence = /[.!?…]["'”’)\]]*\s*$/.test(prevLast)
      if (prevEndsSentence || isSceneBreak(nextFirst)) flush()
    }
    for (const line of lines) appendLine(line.text)
  })
  flush()
  return paragraphs.join('\n\n')
}

/** Weighted-median body font size (by character count). */
export function bodyFontSize(pages: PdfTextLine[][]): number {
  const weights = new Map<number, number>()
  for (const page of pages) {
    for (const line of page) {
      if (line.fontSize == null) continue
      const size = Math.round(line.fontSize * 2) / 2
      weights.set(size, (weights.get(size) ?? 0) + line.text.trim().length)
    }
  }
  if (weights.size === 0) return 12
  const sorted = [...weights.entries()].sort((a, b) => a[0] - b[0])
  const total = sorted.reduce((sum, [, w]) => sum + w, 0)
  let acc = 0
  for (const [size, w] of sorted) {
    acc += w
    if (acc >= total / 2) return size
  }
  return sorted[sorted.length - 1]![0]
}

const TOC_TITLES = new Set(['table of contents', 'daftar isi', 'contents', 'content'])

function isTocLine(text: string): boolean {
  return TOC_TITLES.has(cleanInline(text).toLowerCase())
}

function isJunkLine(text: string): boolean {
  const t = cleanInline(text)
  return t.length === 0 || /^[•·▪◦\-_=*#☆★\s]+$/.test(t)
}

/**
 * Tier B: headings set in a font at least 1.5x the body size, standalone at
 * the top of a page. Consecutive large lines on the same page are merged
 * into one heading (titles wrap). The printed-TOC page is skipped.
 */
export function detectFontHeadings(pages: PdfTextLine[][]): ChapterStart[] {
  const body = bodyFontSize(pages)
  const threshold = body * 1.5
  const out: ChapterStart[] = []

  pages.forEach((page, pageIndex) => {
    const lines = page.map((l) => ({ text: cleanInline(l.text), fontSize: l.fontSize ?? body }))
    const idx = nonEmptyIndexes(page)
    if (idx.length === 0) return
    if (lines.slice(0, 3).some((l) => isTocLine(l.text))) return

    const titleLines: string[] = []
    let chars = 0
    for (const i of idx) {
      const line = lines[i]!
      if (line.fontSize < threshold) break
      if (isJunkLine(line.text)) continue
      if (titleLines.length >= 3 || chars + line.text.length > 120) break
      if (line.text.length > 110) break
      titleLines.push(line.text)
      chars += line.text.length
      // A heading line that ends a sentence-like fragment usually means the
      // next large line is body text (seen in Google Docs exports).
      if (/[.!?]$/.test(line.text) && titleLines.length > 0) break
    }
    if (titleLines.length === 0) return
    // The heading must be the first thing on the page (allow one junk line).
    const firstContent = idx.find((i) => !isJunkLine(lines[i]!.text))
    if (firstContent === undefined || (lines[firstContent]!.fontSize ?? 0) < threshold) return
    out.push({
      title: titleLines.join(' '),
      pageIndex,
      headingLineCount: titleLines.length,
    })
  })
  return out
}

/** Tier D: heading-pattern scan over the first non-empty lines of each page. */
export function detectPatternHeadings(pages: PdfTextLine[][]): ChapterStart[] {
  const out: ChapterStart[] = []
  pages.forEach((page, pageIndex) => {
    const lines = page.map((l) => cleanInline(l.text)).filter((l) => l.length > 0)
    if (lines.length === 0) return
    if (lines.slice(0, 3).some(isTocLine)) return
    for (const line of lines.slice(0, 2)) {
      if (line.length > 120) continue
      if (/[.,;:]$/u.test(line)) continue
      if (!/^[\p{Lu}\d"“]/u.test(line)) continue
      if (HEADING_PATTERNS.some((re) => re.test(line))) {
        out.push({ title: line, pageIndex, headingLineCount: 1 })
        break
      }
    }
  })
  return out
}

export interface PrintedTocEntry {
  title: string
  printedPage: number
}

/** Tier C helper: parses dot-leader lines of a printed table of contents. */
export function parsePrintedToc(pages: PdfTextLine[][]): PrintedTocEntry[] {
  const tocPage = pages.findIndex((page) =>
    page.slice(0, 6).some((l) => isTocLine(l.text)),
  )
  if (tocPage < 0) return []
  const out: PrintedTocEntry[] = []
  const lines = pages[tocPage] ?? []
  for (const line of lines) {
    const text = cleanInline(line.text)
    const match = text.match(/^(.+?)\s*_+\s*(\d{1,4})\s*$/)
    if (!match) continue
    const title = (match[1] ?? '').trim().replace(/[:\-–—]\s*$/, '').trim()
    if (title.length < 2) continue
    out.push({ title, printedPage: Number(match[2]) })
  }
  return out
}

/** Maps printed page numbers (from footers) to 0-based PDF page indexes. */
export function printedPageMap(pages: PdfTextLine[][]): Map<number, number> {
  const map = new Map<number, number>()
  pages.forEach((page, pageIndex) => {
    const lines = page.map((l) => cleanInline(l.text)).filter((l) => l.length > 0)
    const last = lines[lines.length - 1] ?? ''
    const match = last.match(/(\d{1,4})\s*$/)
    if (match) {
      const printed = Number(match[1])
      if (!map.has(printed)) map.set(printed, pageIndex)
    }
  })
  return map
}

function dedupeStarts(starts: ChapterStart[]): ChapterStart[] {
  const byPage = new Map<number, ChapterStart>()
  for (const start of starts) {
    if (!byPage.has(start.pageIndex)) byPage.set(start.pageIndex, start)
  }
  return [...byPage.values()].sort((a, b) => a.pageIndex - b.pageIndex)
}

function titleMatchesPage(title: string, firstLine: string): boolean {
  const key = normalizeTitleKey(title)
  const lineKey = normalizeTitleKey(firstLine)
  if (key.length === 0 || lineKey.length === 0) return false
  return key === lineKey || key.startsWith(lineKey) || lineKey.startsWith(key)
}

/** Fraction of outline entries whose heading is visible on the start page. */
export function outlineMatchRate(
  outline: { title: string; pageIndex: number }[],
  pages: PdfTextLine[][],
): number {
  if (outline.length === 0) return 0
  let matched = 0
  for (const entry of outline) {
    const page = pages[entry.pageIndex] ?? []
    const firstLines = page
      .map((l) => cleanInline(l.text))
      .filter((l) => l.length > 0)
      .slice(0, 3)
    if (firstLines.some((line) => titleMatchesPage(entry.title, line))) matched++
  }
  return matched / outline.length
}

/**
 * Chooses the chapter starts by tier and reports unused candidates as
 * warnings instead of silently dropping them.
 */
export function chooseChapterStarts(input: {
  outline: { title: string; pageIndex: number }[]
  pages: PdfTextLine[][]
  printedMap?: Map<number, number>
}): ChapterDetection {
  const { pages } = input
  const outline = dedupeStarts(
    input.outline
      .filter((e) => cleanInline(e.title).length >= 2)
      .map((e) => ({ title: cleanInline(e.title), pageIndex: e.pageIndex, headingLineCount: 1 })),
  )
  const font = detectFontHeadings(pages)
  const pattern = detectPatternHeadings(pages)
  const printedEntries = parsePrintedToc(pages)
  const printedMap = input.printedMap ?? printedPageMap(pages)
  let printed: ChapterStart[] = []
  if (printedEntries.length > 0) {
    const offsetEntry = printedEntries[0]!
    const firstPdf = printedMap.get(offsetEntry.printedPage)
    // index = printed + offset; in the samples printed == index (offset 0)
    // because the cover page is unnumbered.
    const offset = firstPdf !== undefined ? firstPdf - offsetEntry.printedPage : 0
    printed = printedEntries
      .map((entry) => ({
        title: entry.title,
        pageIndex: printedMap.get(entry.printedPage) ?? entry.printedPage + offset,
        headingLineCount: 1,
      }))
      .filter((s) => s.pageIndex >= 0 && s.pageIndex < pages.length)
    printed = dedupeStarts(printed)
  }

  const warnings: string[] = []
  const noteExtras = (label: string, candidates: ChapterStart[], used: ChapterStart[]) => {
    const usedPages = new Set(used.map((s) => s.pageIndex))
    for (const c of candidates) {
      if (!usedPages.has(c.pageIndex)) {
        warnings.push(
          `${label} candidate not used as a chapter: PDF page ${c.pageIndex + 1} "${c.title}"`,
        )
      }
    }
  }

  const rate = outline.length > 0 ? outlineMatchRate(outline, pages) : 0
  if (outline.length > 0 && rate >= 0.8) {
    noteExtras('Font-size heading', font, outline)
    noteExtras('Pattern heading', pattern, outline)
    return { starts: outline, strategy: 'outline', warnings }
  }
  if (font.length > 0) {
    noteExtras('Outline entry', outline, font)
    noteExtras('Pattern heading', pattern, font)
    return { starts: font, strategy: 'font', warnings }
  }
  if (printed.length > 0) {
    noteExtras('Pattern heading', pattern, printed)
    return { starts: printed, strategy: 'printed-toc', warnings }
  }
  if (pattern.length > 0) {
    return { starts: pattern, strategy: 'patterns', warnings }
  }
  return {
    starts: [],
    strategy: 'none',
    warnings: ['No chapters found: the PDF has no outline, styled headings, printed table of contents or heading patterns.'],
  }
}

/**
 * Assembles chapter drafts from cleaned pages and chosen starts.
 * The heading line(s) at the top of each start page are dropped from the body.
 */
export function assembleChapters(
  pages: PdfTextLine[][],
  starts: ChapterStart[],
): PdfChapterDraft[] {
  const sorted = dedupeStarts(starts)
  const out: PdfChapterDraft[] = []
  sorted.forEach((start, i) => {
    const endExclusive = i + 1 < sorted.length ? sorted[i + 1]!.pageIndex : pages.length
    const range: PdfTextLine[][] = []
    for (let p = start.pageIndex; p < endExclusive && p < pages.length; p++) {
      let lines = pages[p] ?? []
      if (p === start.pageIndex) {
        // Drop the heading lines (and blanks before them) from the body.
        let remaining = start.headingLineCount ?? 1
        const kept: PdfTextLine[] = []
        let dropping = true
        for (const line of lines) {
          const text = cleanInline(line.text)
          if (dropping && text.length === 0) continue
          if (dropping && remaining > 0) {
            remaining--
            if (remaining === 0) dropping = false
            continue
          }
          dropping = false
          kept.push(line)
        }
        lines = kept
      }
      range.push(lines)
    }
    const text = joinChapterText(range)
    out.push({
      title: start.title,
      startPage: start.pageIndex,
      endPage: Math.max(start.pageIndex, endExclusive - 1),
      text,
      charCount: text.length,
    })
  })
  return out
}

/** Removes bracketed tags like `[ANTEIKU TL]` and trailing volume phrases. */
export function cleanPdfTitle(raw: string): string {
  return cleanInline(raw)
    .replace(/\s*\[[^\]]*\]\s*/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/[•·:]+\s*$/, '')
    .trim()
}

const VOLUME_TOKEN = /\b(volume|vol\.?|jilid|arc|part|book|bagian)\b\s*[-#]?\s*(\d+)/gi

/** Extracts "Volume 2 Arc 3 Part 1"-style labels from any text (canonical order). */
export function volumeLabelFromText(text: string): string | null {
  const byKind = new Map<string, string>()
  for (const match of text.matchAll(VOLUME_TOKEN)) {
    const word = (match[1] ?? '').toLowerCase().replace('.', '')
    const num = match[2] ?? ''
    const kind = word === 'arc' ? 'arc' : word === 'part' || word === 'bagian' ? 'part' : 'volume'
    if (!byKind.has(kind)) {
      byKind.set(
        kind,
        kind === 'arc' ? `Arc ${num}` : kind === 'part' ? `Part ${num}` : `Volume ${num}`,
      )
    }
  }
  const ordered = ['volume', 'arc', 'part']
    .map((kind) => byKind.get(kind))
    .filter((label): label is string => label !== undefined)
  return ordered.length > 0 ? ordered.join(' ') : null
}

function titleBeforeVolume(text: string): string | null {
  const match = new RegExp(VOLUME_TOKEN.source, 'i').exec(text)
  const cut = match?.index !== undefined ? text.slice(0, match.index) : text
  const title = cleanPdfTitle(cut.replace(/[|\-–—:]+$/, ''))
  return title.length >= 2 ? title : null
}

/** Filename → { title, volumeLabel } (underscores/dashes become spaces). */
export function parseFilenameMeta(fileName: string): { title: string | null; volumeLabel: string | null } {
  const base = fileName.replace(/\.(pdf)$/i, '').replace(/[_-]+/g, ' ')
  let tokens = base.split(/\s+/).filter((t) => t.length > 0)
  // Drop a leading translator tag like "tr anteiku tl".
  if (tokens[0]?.toLowerCase() === 'tr' && tokens.length > 3) tokens = tokens.slice(3)
  const joined = tokens.join(' ')
  return {
    title: titleBeforeVolume(joined),
    volumeLabel: volumeLabelFromText(joined),
  }
}

/**
 * Picks the novel title + volume label. Priority: running footer line
 * ("Title | volume N … | page") → filename → PDF metadata title.
 */
export function detectTitleVolume(input: {
  footerLine?: string | null
  fileName?: string | null
  metadataTitle?: string | null
}): { title: string | null; volumeLabel: string | null } {
  const fromFile = input.fileName ? parseFilenameMeta(input.fileName) : { title: null, volumeLabel: null }
  const metaText = input.metadataTitle ?? ''
  const fromMetaTitle = titleBeforeVolume(metaText)
  const metaLabel = volumeLabelFromText(metaText)

  let footerTitle: string | null = null
  let footerLabel: string | null = null
  if (input.footerLine) {
    const segments = input.footerLine.split('|').map((s) => cleanInline(s))
    const head = segments[0] ?? ''
    // Some footers have no separator before the translator tag
    // ("Title EX ANTEIKU TL | 1"): drop a trailing two-word "* TL" credit.
    const stripped = head.replace(/\s+\S+\s+TL\s*$/, '')
    if (stripped.length >= 2 && !/^\d+$/.test(stripped)) footerTitle = stripped
    footerLabel = volumeLabelFromText(input.footerLine)
  }

  const title = footerTitle ?? fromFile.title ?? fromMetaTitle
  // Combine: keep footer volume, append arc/part pieces from the filename.
  let label = footerLabel ?? fromFile.volumeLabel ?? metaLabel
  const fileLabel = fromFile.volumeLabel
  if (label && fileLabel) {
    const extra = fileLabel
      .split(' ')
      .reduce<string[]>((acc, word, i, arr) => {
        if (i % 2 === 1) {
          const pair = `${arr[i - 1]} ${word}`
          if (!label!.includes(pair)) acc.push(pair)
        }
        return acc
      }, [])
    if (extra.length > 0) label = `${label} ${extra.join(' ')}`
  }
  // "EX Part 1" style: a bare Part from the filename with no volume anywhere.
  if (!label && fromFile.volumeLabel) label = fromFile.volumeLabel
  return { title, volumeLabel: label }
}
