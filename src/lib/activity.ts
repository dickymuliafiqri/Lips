/**
 * What is currently being played, shared across pages through one reactive
 * record (persisted in localStorage so a fresh page still knows).
 *
 * Written by the chapter page: which novel / volume / chapter / paragraph is
 * the current one and whether it is playing. Read by the Library, Book and
 * Chapter pages to mark the active chain, and by the player to show context.
 */
import { ref, type Ref } from 'vue'

export interface ActiveItem {
  bookId: string
  bookTitle: string
  volumeId: string | null
  volumeTitle: string | null
  /** 1-based volume number (volume.idx + 1), null when unfiled. */
  volumeNumber: number | null
  chapterId: string
  chapterTitle: string
  /** 1-based chapter number (chapter.idx + 1). */
  chapterNumber: number
  segmentId: string | null
  /** 1-based paragraph number (segment.idx + 1), null when unknown. */
  paragraphNumber: number | null
  playing: boolean
  at: number
}

const STORAGE_KEY = 'lips.active'
const active = ref<ActiveItem | null>(readStored())

function readStored(): ActiveItem | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as ActiveItem
    if (!parsed || typeof parsed.bookId !== 'string' || typeof parsed.chapterId !== 'string') {
      return null
    }
    return parsed
  } catch {
    return null
  }
}

function persist(item: ActiveItem | null) {
  try {
    if (item) localStorage.setItem(STORAGE_KEY, JSON.stringify(item))
    else localStorage.removeItem(STORAGE_KEY)
  } catch {
    /* storage unavailable: only the in-memory state is lost on restart */
  }
}

/** Replaces the whole record (new chapter opened / played). */
export function setActive(item: ActiveItem | null): void {
  active.value = item
  persist(item)
}

/** Updates some fields of the current record, keeping the rest. */
export function patchActive(patch: Partial<ActiveItem>): void {
  if (!active.value) return
  const next: ActiveItem = { ...active.value, ...patch, at: Date.now() }
  active.value = next
  persist(next)
}

/** Clears the record when playback is fully stopped/cleared by the user. */
export function clearActive(): void {
  active.value = null
  persist(null)
}

/** Reactive read-only access for components. */
export function useActive(): Ref<ActiveItem | null> {
  return active
}
