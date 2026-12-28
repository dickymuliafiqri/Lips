/**
 * Pure helpers for "autoplay next chapter" and "auto generate next chapter".
 * Kept free of Vue/Tauri so they can be unit-tested in Node.
 */

export interface ChapterRef {
  id: string
  idx: number
  bookId?: string
}

/**
 * The chapter that follows `currentId` in the same book, ordered by idx
 * (chapters are book-wide ordered, so this crosses volume boundaries).
 * Returns null for unknown ids or when the current chapter is the last one.
 */
export function nextChapterAfter<T extends ChapterRef>(chapters: T[], currentId: string | null | undefined): T | null {
  if (!currentId) return null
  const sorted = [...chapters].sort((a, b) => a.idx - b.idx)
  const at = sorted.findIndex((c) => c.id === currentId)
  if (at < 0) return null
  return sorted[at + 1] ?? null
}

/**
 * Decides whether the "auto generate next chapter" should kick in while a
 * chapter job is running or just finished.
 *
 * Rules:
 * - the setting must be on
 * - there must be a next chapter
 * - the next chapter must still have paragraphs without audio (pending/error)
 * - we never queue the same chapter twice
 */
export function shouldAutoGenerateNext(input: {
  enabled: boolean
  currentChapterId: string | null
  nextChapterId: string | null
  nextPendingCount: number
  nextDoneCount: number
  alreadyQueuedId: string | null
}): boolean {
  if (!input.enabled) return false
  if (!input.currentChapterId || !input.nextChapterId) return false
  if (input.nextChapterId === input.currentChapterId) return false
  if (input.alreadyQueuedId === input.nextChapterId) return false
  if (input.nextPendingCount <= 0) return false
  // Safety: only auto generate when the next chapter is not already complete.
  return input.nextDoneCount < input.nextDoneCount + input.nextPendingCount
}

/**
 * Whether autoplay should move to the next chapter now.
 * Requires the setting, a next chapter, the current queue to have ended and
 * no generation in flight for the current chapter.
 */
export function shouldAutoplayNext(input: {
  enabled: boolean
  nextChapterId: string | null
  endedWaitingForNext: boolean
  generationRunning: boolean
  currentChapterId: string | null
}): boolean {
  if (!input.enabled) return false
  if (!input.nextChapterId) return false
  if (!input.currentChapterId) return false
  if (input.nextChapterId === input.currentChapterId) return false
  if (!input.endedWaitingForNext) return false
  if (input.generationRunning) return false
  return true
}
