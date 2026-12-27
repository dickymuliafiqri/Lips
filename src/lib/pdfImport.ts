/**
 * PDF parsing glue (pdf.js). Reads a picked `.pdf` file, extracts per-page
 * lines, resolves the outline to page indexes and delegates all cleaning /
 * splitting decisions to the pure helpers in `pdfText.ts`.
 *
 * pdf.js is imported lazily so the main bundle does not carry it for users
 * who never import a PDF. If the worker cannot start inside the Tauri
 * WebView, the parse is retried on the main thread (fake worker).
 */
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'
import { logger } from '@/lib/logger'
import {
  assembleChapters,
  chooseChapterStarts,
  cleanInline,
  detectTitleVolume,
  linesFromTextItems,
  printedPageMap,
  stripRepeatedHeaderFooter,
  type PdfChapterDraft,
  type PdfStrategy,
  type PdfTextLine,
} from '@/lib/pdfText'

export type { PdfChapterDraft } from '@/lib/pdfText'

export interface PdfImportPreview {
  fileName: string
  pageCount: number
  metadataTitle: string | null
  detectedTitle: string | null
  volumeLabel: string | null
  strategy: PdfStrategy
  chapters: PdfChapterDraft[]
  warnings: string[]
  /** Pages that contributed (almost) no text: cover, illustrations, blanks. */
  textlessPages: number
}

interface OutlineItemLike {
  title?: string
  dest?: unknown
  items?: OutlineItemLike[]
}

async function flattenOutline(
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  pdf: any,
  items: OutlineItemLike[] | undefined,
  out: { title: string; pageIndex: number }[],
) {
  for (const item of items ?? []) {
    const title = cleanInline(item.title ?? '')
    let pageIndex = -1
    try {
      const resolved =
        typeof item.dest === 'string'
          ? await pdf.getDestination(item.dest)
          : item.dest
      if (Array.isArray(resolved) && resolved.length > 0) {
        const ref = resolved[0]
        pageIndex = typeof ref === 'number' ? ref : await pdf.getPageIndex(ref)
      }
    } catch {
      pageIndex = -1
    }
    if (title.length >= 2 && pageIndex >= 0) out.push({ title, pageIndex })
    if (item.items && item.items.length > 0) {
      await flattenOutline(pdf, item.items, out)
    }
  }
}

function mostCommonFooterLine(pages: PdfTextLine[][]): string | null {
  const counts = new Map<string, { count: number; raw: string }>()
  for (const page of pages) {
    const lines = page.map((l) => cleanInline(l.text)).filter((l) => l.length > 0)
    const last = lines[lines.length - 1]
    if (!last || !last.includes('|')) continue
    const key = last.replace(/\d+/g, '#').replace(/\s+/g, ' ').slice(0, 120)
    const entry = counts.get(key) ?? { count: 0, raw: last }
    entry.count += 1
    counts.set(key, entry)
  }
  let best: { count: number; raw: string } | null = null
  for (const entry of counts.values()) {
    if (!best || entry.count > best.count) best = entry
  }
  return best ? best.raw : null
}

/**
 * Parses a PDF file into a volume preview: detected title/volume label and
 * chapter drafts (cleaned text per chapter, ready for `createChapter`).
 */
export async function parsePdfFile(
  file: File,
  onProgress?: (donePages: number, totalPages: number) => void,
): Promise<PdfImportPreview> {
  const pdfjs = await import('pdfjs-dist')
  pdfjs.GlobalWorkerOptions.workerSrc = workerUrl
  const data = await file.arrayBuffer()

  const loadingTask = pdfjs.getDocument({ data })
  let pdf: Awaited<typeof loadingTask.promise>
  try {
    pdf = await loadingTask.promise
  } catch (e) {
    logger.warn('lips::pdf', 'pdf.js worker failed, retrying on main thread', {
      error: String(e),
    })
    pdfjs.GlobalWorkerOptions.workerSrc = ''
    pdf = await pdfjs.getDocument({ data }).promise
  }

  const pageCount = pdf.numPages
  let metadataTitle: string | null = null
  try {
    const meta = await pdf.getMetadata()
    const title = (meta?.info as { Title?: unknown } | undefined)?.Title
    if (typeof title === 'string' && title.trim().length > 0) metadataTitle = title
  } catch {
    /* metadata is optional */
  }

  const outline: { title: string; pageIndex: number }[] = []
  try {
    const rawOutline = (await pdf.getOutline()) as OutlineItemLike[] | null
    if (rawOutline) await flattenOutline(pdf, rawOutline, outline)
  } catch (e) {
    logger.warn('lips::pdf', 'could not read PDF outline', { error: String(e) })
  }

  const rawPages: PdfTextLine[][] = []
  for (let p = 1; p <= pageCount; p++) {
    const page = await pdf.getPage(p)
    const content = await page.getTextContent()
    const items = content.items.filter(
      (item): item is typeof item & { str: string } => 'str' in item && typeof item.str === 'string',
    )
    rawPages.push(linesFromTextItems(items))
    page.cleanup()
    onProgress?.(p, pageCount)
    if (p % 10 === 0) await new Promise((r) => window.setTimeout(r, 0))
  }
  void loadingTask.destroy().catch(() => {})

  const footerLine = mostCommonFooterLine(rawPages)
  const printedMap = printedPageMap(rawPages)
  const pages = stripRepeatedHeaderFooter(rawPages)

  const detection = chooseChapterStarts({ outline, pages, printedMap })
  const chapters = assembleChapters(pages, detection.starts)

  const warnings = [...detection.warnings]
  let textlessPages = 0
  for (const page of pages) {
    const chars = page.reduce((sum, l) => sum + cleanInline(l.text).length, 0)
    if (chars <= 120) textlessPages++
  }
  for (const chapter of chapters) {
    if (chapter.text.trim().length === 0) {
      warnings.push(`Chapter "${chapter.title}" extracted no text (scanned pages?).`)
    }
  }

  const { title, volumeLabel } = detectTitleVolume({
    footerLine,
    fileName: file.name,
    metadataTitle,
  })

  logger.notice('lips::pdf', 'PDF parsed', {
    file: file.name,
    pages: pageCount,
    strategy: detection.strategy,
    chapters: chapters.length,
    outlineEntries: outline.length,
    textlessPages,
    title,
    volumeLabel,
  })

  return {
    fileName: file.name,
    pageCount,
    metadataTitle,
    detectedTitle: title,
    volumeLabel,
    strategy: detection.strategy,
    chapters,
    warnings,
    textlessPages,
  }
}
