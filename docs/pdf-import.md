# PDF volume importer

Status: plan (not implemented)

Goal: import one PDF that is a whole volume of a novel as **one new Volume
containing many Chapters**, split by the book's own table of contents — not as
one very long chapter. Example: `volume_12.pdf` → Volume "Volume 12" →
20 chapters (Prolog, Bab 1…6, Edisi Spesial I…XII, Catatan Penulis).

## 1. Evidence from the sample files (`pdf/`)

Inspected with PyMuPDF on 2026-12-27 (first the two Mugen Gacha files, then
three more ANTEIKU TL volumes added to `pdf/`):

| | Vol. 12 | Vol. 13 | Isle Vol. 1 | Water Magician A3V2P1 | Tensura EX P1 |
|---|---|---|---|---|---|
| File | `..._volume_12.pdf` | `..._volume_13_full_chapter.pdf` | `..._the_isle_of_paramounsts_volume_1.pdf` | `..._volume_2_arc_3_part_1.pdf` | `..._tensura_ex_part_1.pdf` |
| Pages | 226 | 239 | 246 | 75 | 27 |
| Producer | Skia/PDF (Google Docs) | same | same | same | same |
| PDF metadata title | `The Mugen Gacha LVL 9999 volume 12 [ANTEIKU TL]` | same series | `The Isle of Paramounts Volume 1 [ANTEIKU TL]` | **wrong**: copy of the Mugen title | `That TimeIGot Reincarnated as a SLIME EX (EDISI EXTRA) [ANTEIKU TL]` |
| Text layer | selected, ~1.9k chars/page | same | same | same | same |
| Outline entries | 48 (incl. blank artifacts) | 41 | 40 | 46 | 26 |
| Real chapters (non-blank, deduped by page) | **20** | **19** | **14** | **2** | **1** |
| Printed TOC page | yes (p7) | yes (p7) | no (image pages only) | no | no |
| Large-font headings (≥16pt) | outline ± wrapped lines | same | same | = outline (2) | = outline (1) |

Structure facts that shape the design:

1. **Real PDF outline/bookmarks exist in all five files.** Non-blank entries
   point at the exact PDF page where the chapter heading sits (verified:
   heading text is the first non-empty line of that page, e.g. "Bab 1 – Finea
   sang Centaur"). The outline also contains empty artifacts (blank headings
   for illustration pages, mostly at level 1) that must be filtered out.
   Chapter counts: Mugen 20/19, Isle 14 ("Bab Satu:" … "Bab Sepuluh:", spelled
   out), Water Magician **2** (Prolog + "Perubahan Mendadak" — the part really
   contains two long chapters; the "Diskusi di Atas Rhondark" line on p49 is a
   same-size scene subtitle, not a heading), Tensura EX **1** ("Liburan Kerja").
2. **Large-font headings agree with the outline in all five files.** Body text
   is 12pt; chapter headings are 24pt bold standalone lines at the top of their
   page (group wrapped continuation lines on the same page). Caveats found:
   the printed-TOC page also uses 24pt, one scene-break "•" is 24pt (Isle p239),
   and in Mugen Vol.12/13 the first body line of the Prolog page is also set
   large (24/30pt) — so font detection must take only the first large line
   block at the very top of a page and must be cross-checked, never blindly
   trusted (see the tiered strategy in §2).
3. **Printed TOC page exists only in the Mugen files** (PDF page 7): dot-leader
   lines with printed page numbers. Printed number = PDF page − 1 (cover is
   unnumbered). Printed titles can be stale — Vol.13's printed TOC says
   "Bab 4 – Taksi Crow" while the actual heading/outline say "Bab 4 – Faksi
   Crow" — so the outline wins over the printed TOC, which is only a fallback.
4. **PDF metadata title is unreliable**: the Water Magician file carries a
   copy-pasted Mugen Gacha title. The running footer
   (`The Water Magician Arc 3 | volume 2 … ANTEIKU TL | <printed page>`) and
   the filename are correct there. Title/volume detection must therefore be:
   footer header → filename → PDF metadata (see §3).
5. **Front matter**: page 1 = cover image (no text), following pages =
   illustration pages (only the running footer is extractable). Import must
   start at the first chapter, not at page 1.
6. **Running header/footer on (almost) every page** (last line
   `… | volume N … ANTEIKU TL | <printed page>`, on 225+ of 226 pages).
   Must be stripped generically (repeated-line detection), not by hard-coding
   a title. The same repeated footer is also the most reliable source of the
   novel title and volume number.
7. **Chapter start pages sometimes follow a blank illustration page**
   (e.g. Vol.13 Bab 6 at PDF p70, p69 is illustration-only). Page ranges are
   therefore [chapterStart .. nextChapterStart) in PDF pages; illustration
   pages inside a range simply contribute no text.
8. **Line wrapping**: body lines wrap at ~70 chars; paragraphs are separated by
   blank lines. Joining wrapped lines with a space (except at blank lines)
   reconstructs paragraphs that the existing `splitParagraphs` can consume.
   Zero-width characters (U+200B) appear in afterwords and are removed.
9. Chapter sizes after extraction: ~2k chars (Prolog) to ~49k chars
   (Vol.13 Bab 16). `create_chapter` already splits these into ≤600-char
   segments, so no new splitting logic is needed on the write side.

## 2. Extraction strategy

Use **pdf.js** (`pdfjs-dist`) in the frontend, lazy-loaded only when the
import dialog opens (same pattern as the current `.txt` input):

- File comes from the existing `<input type="file" accept=".pdf">` in the
  WebView; read `file.arrayBuffer()`. No Tauri dialog plugin and no
  base64-through-IPC needed on mobile.
- `pdf.getOutline()` → entries with `dest`; resolve each with
  `pdf.getDestination(dest)` + `pdf.getPageIndex(ref)` to a 0-based page index.
- Keep only entries that are: non-blank title, first occurrence per page.
  (Level is not trusted: Google Docs emits blanks at level 1 and 2; we take
  every non-blank entry in document order and dedupe by page.)
- `page.getTextContent()` → items with `hasEOL`; reconstruct lines, then clean:
  1. join items per line (`hasEOL` → newline);
  2. drop repeated header/footer lines: after digit-normalizing a page's first
     and last non-empty lines, a line that appears on >50% of pages is removed
     from every page;
  3. remove U+200B and normalize NBSP → space;
  4. join wrapped lines: newline → space unless the line is blank (paragraph
     break) or ends with a hyphen at a word break;
  5. drop the chapter heading line itself when the first line of the chapter
     text equals the title (the DB stores title separately);
  6. trim trailing/leading blank lines per chapter.
- Worker: Tauri serves the bundle from a custom protocol, where a module
  worker may be blocked. Run pdf.js on the main thread (no
  `GlobalWorkerOptions.workerSrc`) — a 226-page import is a one-shot user
  action and completes in a few seconds; yield to the UI every 10 pages
  (`await new Promise(requestAnimationFrame)`) so the spinner stays alive.
  If the fake-worker path misbehaves on a device, the contingency is the
  Rust fallback in §8.

### Fallbacks (when there is no usable outline)

Detection is tiered, and every tier is cross-validated before anything is
written. The preview dialog shows which tier produced the split.

1. **Outline (tier A, primary).** Keep non-blank entries, dedupe by page.
   Validate: at least ~80% of entries must match the first large-font line
   (24pt-class) or the first non-empty line of their start page. In all five
   sample files the match is 100%.
2. **Large-font headings (tier B).** Standalone lines at ≥1.5× the median body
   font size (12pt body → ≥18pt), bold or not, located at the top of a page
   before the first body-size line; merge consecutive large lines on the same
   page into one heading (titles wrap). Exclude: the printed-TOC page itself,
   non-text lines (`•`, rules), and any candidate whose page already is a
   tier-A chapter. This tier catches books whose outline was stripped but
   whose headings are styled (the common publisher-PDF case).
3. **Printed TOC (tier C).** Find the page containing `Table of Contents`
   (or `Daftar Isi` / `Contents`); parse lines matching
   `^(.+?)\s*\.+\s*(\d+)\s*$` (dot leaders); map printed → PDF page by the
   footer page numbers detected per page (the printed number appears in the
   footer of each page), falling back to a constant offset
   (first entry's printed number vs. the TOC page offset). Titles from the
   printed TOC are only used when tiers A/B found nothing — they can be stale
   (Vol.13 prints "Taksi Crow" for the chapter actually headed "Faksi Crow").
4. **Heading-pattern scan (tier D, last resort).** Scan each page's first
   non-empty lines for chapter-heading patterns in several languages:
   `Bab <1..n|satu..sepuluh…>`, `Chapter <n>`, `Prolog`, `Epilog`, `Epilogue`,
   `Afterword`, `Catatan Penulis`, `Kata Penutup`, `Edisi Spesial`,
   `Side Story`, `Interlude`. Requires the line to be short (<120 chars) and
   title-like. This is intentionally conservative: a missed split is better
   than a wrong one, because the preview is editable.
5. **Merge rule.** Chapters come from the highest tier that produced ≥1
   chapter. Candidates found by lower tiers but not by the chosen tier are
   listed in the preview as warnings ("also detected: p49 'Diskusi di Atas
   Rhondark' — not treated as a chapter") so the user can add them manually
   by editing titles. Nothing is silently merged or dropped.
6. If a chapter range yields no text (scanned/image PDF): report the count of
   text-less pages in the preview and let the user cancel; OCR is out of scope.

## 3. Title and volume detection

Priority (highest first), because each source lies in a different way:

1. **Running footer/header** — the repeated last (or first) line. Pattern:
   `<Title> | volume <n> … <source> | <printed page>`. Strip the page number
   and anything after `|`. Example: `The Water Magician Arc 3 | volume 2` —
   correct even though this file's PDF metadata title is a copy-paste of the
   Mugen Gacha title.
2. **Filename** — `tr_anteiku_tl_the_water_magician_volume_2_arc_3_part_1.pdf`:
   underscores → spaces; drop the leading translator tag segment when present
   (`tr_anteiku_tl_`); extract trailing components matching
   `(volume|arc|part|book)\s*\d+` (also `vol`, `jilid`) as the volume label,
   the rest is the novel title (`The Water Magician`).
3. **PDF metadata title** — strip trailing bracketed tags (`[ANTEIKU TL]`)
   and any `volume <n>` suffix into the volume label. Used only when the
   footer/filename gave nothing; the preview shows all three candidates'
   winner and stays editable. (Tensura's footer/metadata merge words
   — "TimeIGot" — which is why the title field stays editable and why the
   phase-2 flow matches it against metadata-search suggestions.)

Volume label construction: join the detected components in filename order,
e.g. `Volume 2 Arc 3 Part 1`, `Volume 12`, `EX Part 1` (from the footer
subtitle) — always editable in the preview before anything is created.

## 4. UX flow

Entry point (phase 1): **BookView header button "Import PDF"** next to
"New volume" — the PDF is the next volume of the current book.

1. Pick `.pdf` → parse with progress (`lips::pdf` logs: pages, outline
   entries kept, chars, duration).
2. **Preview dialog** (`PdfImportDialog.vue`):
   - detected novel title (from PDF metadata, editable),
   - detected volume label (parse `volume 12` from metadata title, then from
     the filename `..._volume_12.pdf`; default `Volume N`), editable,
   - chapter table: `#`, title (editable text field), PDF pages `12–38`,
     characters, estimated paragraphs (using the existing
     `splitParagraphs` count), include checkbox;
   - warnings list (fallback used, text-less pages, duplicate titles, chapters
     whose extracted text is empty);
   - footer: source note ("Split by the PDF's table of contents" /
     "by printed TOC" / "by heading scan").
3. Confirm → `useLibraryStore.createVolume(bookId, label)` once, then
   `createChapter(bookId, title, cleanedText, volumeId)` per chapter,
   sequentially, with a progress line ("Chapter 7/20…"). Each step is logged.
   A mid-import failure stops the loop and reports the partially imported
   volume (already-created chapters stay; the user can delete the volume).
4. Success → navigate to the new chapter list (reload BookView) and log a
   `notice` with counts.

Phase 2 (later): same dialog from **LibraryView** "Add novel → Import PDF",
where the detected title is matched against the metadata search suggestions
and the user picks an existing novel or creates a new one. The parser and
preview dialog are shared; only the target-book resolution differs.

## 5. Code layout

New files:

```
src/lib/pdfText.ts        // pure, node-testable: header/footer strip, line joining,
                          // printed-TOC parsing, heading patterns, chapter assembly
src/lib/pdfImport.ts      // pdf.js glue: parsePdfFile(file) -> PdfImportPreview
                          //   { metadataTitle, volumeLabel, fileName, pageCount,
                          //     chapters: PdfChapterDraft[], warnings[], strategy }
src/components/library/PdfImportDialog.vue
tests/pdf-text.test.mjs   // node:test coverage for the pure functions
```

Modified files:

- `src/views/BookView.vue` — "Import PDF" button + hidden
  `<input type="file" accept=".pdf,application/pdf">` + dialog wiring.
- `src/stores/library.ts` — no change needed (`createVolume`/`createChapter`
  already accept a volume id and raw text).
- `src/lib/types.ts` — `PdfChapterDraft`, `PdfImportPreview` types.
- `package.json` — add `pdfjs-dist` (lazy `await import('pdfjs-dist')` in
  `pdfImport.ts`, so the main bundle does not grow for non-import users).
- `docs/pdf-import.md` — this file.

No Rust changes and no DB migration in phase 1: volumes and chapters already
exist; `create_chapter` splits the cleaned text into segments.

## 6. Tests

- `tests/pdf-text.test.mjs` (pure, node:test, like `text.test.mjs`):
  header/footer stripping from synthetic pages, paragraph joining, hyphen
  joins, printed-TOC line parsing, heading-pattern matching, chapter assembly
  from page ranges (including illustration-only pages inside a range), and
  heading-line removal.
- Manual acceptance on the five sample files (device):
  1. Vol. 12 → preview shows 20 chapters, first = "Prolog" (PDF p8–9),
     last = "Catatan Penulis"; no `ANTEIKU TL` footer text inside paragraphs.
  2. Vol. 13 → 19 chapters (incl. Epilog + Afterword); outline titles win over
     the printed TOC ("Faksi Crow", not "Taksi Crow").
  3. Isle of Paramounts Vol. 1 → 14 chapters from the outline alone
     (no printed TOC; spelled-out "Bab Satu…Bab Sepuluh").
  4. Water Magician Arc 3 Vol. 2 Part 1 → 2 chapters; detected title comes
     from the footer, **not** the wrong PDF metadata title; preview warns
     about the unstyled p49 subtitle instead of splitting there.
  5. Tensura EX Part 1 → 1 chapter ("Liburan Kerja", p7–24), illustration
     pages skipped.
  6. Generate from one imported chapter → TTS audio spot-check.
  7. Logs page shows `lips::pdf` entries (parse counts, per-chapter creates).

CI gate: `pnpm build` (vue-tsc + vite) must pass, including the pdf.js worker
chunk emitted by Vite.

## 7. Risks and mitigations

| Risk | Mitigation |
|------|------------|
| pdf.js worker blocked in Tauri WebView | Run without a worker (main thread); lazy chunk; Rust fallback (§7) |
| Outline contains junk (blank entries, illustration bookmarks) | Filter non-blank + dedupe by page; preview is editable before writing |
| Outline missing or stripped | Tiered fallbacks: large-font headings → printed TOC → heading patterns (§2) |
| Metadata title wrong (Water Magician file) | Title priority footer → filename → metadata; preview stays editable (§3) |
| Unstyled scene subtitles look like chapters (Water Magician p49) | Only validated tiers split; other candidates appear as warnings in the preview |
| Printed TOC numbers missing for last entries | Outline is primary; printed TOC is fallback only |
| Scanned PDFs (no text layer) | Detect ≤120 cleaned chars/page overall; warn and abort with a clear message |
| Encrypted PDFs | pdf.js password prompt is out of scope: surface the error in the preview |
| Very large PDFs (1000+ pages) | Progress dialog, yields every 10 pages, per-chapter writes are sequential and resumable by hand |
| Duplicate import (same volume twice) | Preview warns when a volume with the same label already exists for the book |
| Header/footer pattern differs per book | Generic repeated-line detection (>50% of pages), no hard-coded strings |

## 8. Contingency: Rust extractor

If pdf.js proves unreliable in the Android WebView, switch extraction to Rust
without changing the UI/types:

- `lopdf` (already the basis of `pdf-extract`) to walk `Outlines` →
  title + destination page object → page number via `Document::get_pages()`.
- `pdf-extract::extract_text_from_mem_by_pages(&bytes)` for per-page text
  (bytes come from the frontend as base64; PDFs here are ~7 MB).
- The `pdfText` cleaning/splitting functions move to Rust
  (`src-tauri/src/pdf_import.rs`) with fixture tests built from the extracted
  page texts of the two sample files.

## 9. Milestones

- M1: `pdfText.ts` pure functions + node tests; `pdfImport.ts` pdf.js glue;
  parsing all five sample files yields the chapter lists in §1 (tier A/B).
- M2: `PdfImportDialog` preview + BookView wiring + sequential create calls;
  logging.
- M3: hardening — tier C/D fallbacks (printed TOC, heading patterns) with
  cross-validation warnings, scanned/encrypted errors, duplicate-volume
  warning; device acceptance with all five sample PDFs.
