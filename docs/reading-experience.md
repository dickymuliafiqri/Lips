# Reading experience: running text, active hierarchy, recent listening, autoplay

Status: plan (not implemented)

Seven related improvements to how the library and chapter pages communicate
state. Each section lists the current behavior found in the code, the design,
the files touched and how it is verified.

## 0. Findings from the code (why some of this does not work today)

- `autoplayNextChapter` exists only in `useSettings.ts` and the Settings toggle.
  Nothing reads it, so playback stops at the end of a chapter.
- `endedWaitingForNext` (player store) is set only by the web `<audio>` ended
  handler. With the native Android player, JS never learns that the queue
  ended, so any autoplay hook must also derive "ended" from the native state.
- Spots (`chapter_spots` table + `src/lib/spots.ts` cache) are written while
  playing, but the book page does not show them and the library does not use
  them at all.
- The active paragraph is known (`player.current.segmentId`), but no page
  shows the parent volume or novel as active.
- Long titles are truncated (`truncate` class) in Library, BookView and
  ChapterView headers.
- Volume header is one row: chip "Volume N", title (truncated), count and
  three buttons. With a long title only the first letter survives.

## A. Running text for long titles

New component `src/components/common/RunningText.vue`:

- Props: `text`, `tag` (default `span`), `speed` (px per second, default 40),
  `pauseMs` (default 1200).
- Renders `<tag class="running-text"><span class="running-text-inner">text</span></tag>`
  with `overflow: hidden; white-space: nowrap`.
- After mount and on resize (ResizeObserver on the outer element), measures
  `inner.scrollWidth` vs `outer.clientWidth`. If it overflows, sets
  `--running-distance` (px) and `--running-duration` (distance / speed s) and
  adds class `is-running`, which animates
  `transform: translateX(0) -> translateX(-distance)` with
  `animation: running-text var(--duration) linear infinite alternate` (ping
  pong, so the end of the title is readable and it comes back).
- Respects `prefers-reduced-motion`: no animation, falls back to the current
  ellipsis (`text-overflow: ellipsis`).
- A pure helper `runningTextDuration(distancePx, speed)` in
  `src/lib/runningText.ts` is unit-tested in Node (clamped to 4..60 s).

Applied to: library book card title, book page title and description heading,
volume titles, chapter titles in the book page, chapter page `<h1>`, player
page current paragraph. Short text keeps the plain non-animated rendering.

## B. Volume header: two rows, plain index

Current (BookView):

```
[chevron] [Volume 12] Title...   · 20 chapters   [edit][delete][+ chapter]
```

New layout:

```
Row 1: [chevron] 12  Long volume title as running text (full width)
Row 2: 20 chapters                              [edit][delete][+ chapter]
```

- The index is the plain number (`volume.idx + 1`) without the chip background.
- Row 1 owns the whole toggle button; row 2 holds the count and the actions.
- Same treatment for the "Chapters without a volume" group (no index there).
- The chapter rows keep their own number column but the title uses
  `RunningText`.

## C. Active hierarchy markers (novel > volume > chapter > paragraph)

Source of truth: a small persisted record of what is playing, written by the
chapter page and read by every page.

New `src/lib/activity.ts`:

```ts
export interface ActiveItem {
  bookId: string; bookTitle: string;
  volumeId: string | null; volumeTitle: string | null; volumeIdx: number | null;
  chapterId: string; chapterTitle: string; chapterIdx: number;
  segmentId: string | null; segmentIdx: number | null;
  playing: boolean; at: number;
}
setActive(item | null)  // writes localStorage 'lips.active' + updates a reactive ref
useActive()             // readonly Ref<ActiveItem | null>
```

- `ChapterView` calls `setActive` on mount, when the track changes, on
  play/pause and on unmount (playing false). It has book, volume and chapter
  data loaded already.
- Visuals (no new colors, reuse the accent):
  - Library book card: left border in accent plus a small dot and the label
    "Playing" when `active.bookId === book.id`.
  - Book page: the volume header of the active volume gets an accent dot,
    the active chapter row gets an accent left border and a playing icon.
  - Chapter page: the header shows the breadcrumb
    `Novel / Volume 12 / Chapter 5` (each part clickable to its page) with the
    active volume and chapter in accent.
  - Paragraph card: already highlighted (kept).
  - Player page and mini player: show the chapter and volume title next to
    the paragraph text.

## D. Last-heard marker

- Book page chapter rows: when a spot exists for that chapter
  (`loadSpot(chapter.id)`), show a compact line or chip:
  `Last heard · paragraph 12 · 03:45`, plus a small "Continue" button that
  navigates to `/chapter/<id>?resume=1`.
- Library book card: show `Last: <chapter title>` (from the recent list, see E)
  under the author line.
- Chapter page: the existing dimmed paragraphs and Resume button already
  convey it; the header button label is unchanged.

## E. Library "Continue listening" rail

Backend command (Rust, `commands.rs`):

```sql
SELECT b.id, b.title, b.author, b.cover_path,
       c.id AS chapter_id, c.title AS chapter_title, c.idx AS chapter_idx,
       v.id AS volume_id, v.title AS volume_title, v.idx AS volume_idx,
       s.segment_id, s.idx AS segment_idx, s.position_ms, s.speed, s.updated_at
FROM chapter_spots s
JOIN chapters c ON c.id = s.chapter_id
JOIN books b ON b.id = c.book_id
LEFT JOIN volumes v ON v.id = c.volume_id
ORDER BY s.updated_at DESC
```

`list_recent_listening(limit) -> Vec<RecentListening>` keeps at most one entry
per book (the most recent chapter spot of that book).

Frontend: a horizontal scroll rail at the very top of Library ("Continue
listening"), cards with cover, book title (running text), chapter title and
`paragraph N · mm:ss`. Tapping navigates to
`/chapter/<chapterId>?resume=1`, which `ChapterView` reads on mount to jump
straight to the spot (same code path as the Resume button).

## F. Autoplay next chapter (actually wired)

- Trigger: `ChapterView` watches `player.endedWaitingForNext` and
  `generation.running`. When the queue ended and no generation is in flight
  for this chapter, and `reading.settings.autoplayNextChapter` is on, go to
  the next chapter.
- Native support: `syncFromNative` sets `endedWaitingForNext` when the state
  says not playing, last queue index, and position at the end
  (`positionMs >= durationMs - 500`), so the trigger also fires with the
  native player.
- Next chapter resolution: chapters of the current book sorted by `idx`,
  next one after the current chapter (across volume boundaries). If none,
  stop.
- Navigation: `router.push({ name: 'chapter', params: { id: next.id }, query: { autoplay: '1' } })`.
- `ChapterView` on mount with `autoplay=1`:
  1. if the chapter has no ready audio and auto generation is on (G), start
     generation;
  2. otherwise build the queue and play from the first ready paragraph;
  3. after generation finishes, play.
- The query is removed from the URL after handling, so a reload does not
  replay it.
- A short toast/line "Continuing to Chapter 5" makes the jump visible.

## G. Auto generate next chapter

New setting `autoGenerateNextChapter` (default off) in Settings next to
Autoplay:

- Two moments where it acts:
  1. When autoplay moves to the next chapter and that chapter still has
     paragraphs without audio, generation starts automatically (F step 1).
  2. While the current chapter is generating and the player is at the last
     ready paragraph, the next chapter is generated in the background after
     the current job finishes. Implementation: `generation` store keeps a
     `pendingChapter` (`{id, segments}`); the `chapter-job-done` listener
     starts it when set. Only one job at a time (the backend gate enforces it
     anyway), and the pending job is cancelled if the user navigates away from
     both chapters.
- The generation notification already shows progress, so a background next
  chapter is visible to the user.
- Guard: never auto generate more than one chapter ahead, and never when the
  next chapter is already fully done.

## Files

```
src/lib/runningText.ts              (new, pure + tests)
src/components/common/RunningText.vue (new)
src/lib/activity.ts                 (new)
src/lib/volumeCollapse.ts           (existing, unchanged)
src/stores/player.ts                (native ended detection)
src/stores/generation.ts            (pendingChapter auto start)
src/views/LibraryView.vue           (recent rail, active/last markers)
src/views/BookView.vue              (two-row volume header, running text, markers)
src/views/ChapterView.vue           (breadcrumb, autoplay/resume query, setActive)
src/views/PlayerView.vue            (voice/chapter line)
src/components/player/MiniPlayer.vue (chapter line)
src/composables/useSettings.ts      (autoGenerateNextChapter)
src/views/SettingsView.vue          (toggle)
src-tauri/src/commands.rs           (list_recent_listening)
src/lib/types.ts                    (RecentListening)
tests/running-text.test.mjs         (new)
```

## Tests

- Node: `runningTextDuration` (clamping, overflow detection helper),
  recent-list dedupe by book (pure helper fed with rows), next-chapter
  resolution (pure helper `nextChapterAfter(chapters, currentId)`).
- Rust: `list_recent_listening` query with an in-memory DB (two books, several
  spots, newest first, one row per book).
- Build: `pnpm build` (vue-tsc).
- Device acceptance:
  1. Long volume and chapter titles scroll and are fully readable.
  2. Volume header shows the plain number and two rows.
  3. Playing a chapter marks novel, volume, chapter and paragraph; pausing
     removes the "Playing" label but keeps the position markers.
  4. Reopening a chapter shows where it was last heard, and Resume continues
     from there (also from the Library rail).
  5. Reaching the end of a chapter with Autoplay on continues into the next
     chapter; with Auto generate on, the next chapter is generated first if
     needed.
  6. Logs show `lips::autoplay` entries for each decision.

## Milestones

1. (done) Running text component + volume header layout (A, B).
2. (done) Activity record + markers (C) and last-heard markers (D).
3. (done) Recent listening backend + Library rail + `?resume=1` deep link (E).
4. (done) Native ended detection + autoplay (F) and auto generate (G) with settings.
5. (done) Follow-ups: autoplay reliability (authoritative native `endedWaiting`
   flag, job-finished signal, playback after generating the next chapter) and
   auto scroll to the last heard volume/chapter on the novel page.
