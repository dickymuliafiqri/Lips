/**
 * Last played paragraph per chapter. The database (`chapter_spots`) is the
 * source of truth (the native player service writes it too); this module
 * keeps an in-memory cache so views can read spots synchronously during
 * render and mirrors every change back to the DB.
 */
import { call, isTauri } from '@/lib/tauri'

export interface ChapterSpot {
  chapterId: string
  segmentId: string | null
  idx: number
  positionMs: number
  speed: number
  updatedAt: number
}

let cache: Record<string, ChapterSpot> = {}
let loaded = false

function readLocal(): Record<string, ChapterSpot> {
  try {
    return JSON.parse(localStorage.getItem('lips.chapter-spots') ?? '{}') as Record<string, ChapterSpot>
  } catch {
    return {}
  }
}

function writeLocal(spots: Record<string, ChapterSpot>) {
  try {
    localStorage.setItem('lips.chapter-spots', JSON.stringify(spots))
  } catch {
    /* storage full: not fatal */
  }
}

/** Loads spots from the DB into the cache (call once at startup / chapter load). */
export async function loadSpots(): Promise<Record<string, ChapterSpot>> {
  cache = readLocal()
  if (isTauri()) {
    try {
      const rows = await call<ChapterSpot[]>('get_chapter_spots')
      for (const row of rows) cache[row.chapterId] = row
      writeLocal(cache)
    } catch {
      /* keep the local copy */
    }
  }
  loaded = true
  return cache
}

export function spotsLoaded(): boolean {
  return loaded
}

function persist(spot: ChapterSpot) {
  if (!isTauri()) return
  void call<void>('save_chapter_spot', { spot }).catch(() => {})
}

export function saveSpot(
  chapterId: string,
  spot: Omit<ChapterSpot, 'chapterId' | 'speed'> & { chapterId?: string; speed?: number },
) {
  const previous = cache[chapterId]
  const full: ChapterSpot = {
    ...spot,
    chapterId,
    // Keep the remembered speed when the caller does not have one.
    speed: spot.speed ?? previous?.speed ?? 1,
  }
  cache[chapterId] = full
  writeLocal(cache)
  persist(full)
}

export function loadSpot(chapterId: string): ChapterSpot | null {
  return cache[chapterId] ?? null
}

export function clearSpot(chapterId: string) {
  if (cache[chapterId]) {
    delete cache[chapterId]
    writeLocal(cache)
  }
  if (isTauri()) {
    void call<void>('clear_chapter_spot', { chapterId }).catch(() => {})
  }
}

/**
 * True when starting playback at `idx` (or at `segmentId` from the start)
 * would rewind past the remembered spot of this chapter.
 */
export function wouldRestart(
  spot: ChapterSpot | null,
  idx: number,
  segmentId?: string,
  restartThresholdMs = 2000,
): boolean {
  if (!spot) return false
  if (idx < spot.idx) return true
  if (segmentId && segmentId === spot.segmentId && spot.positionMs > restartThresholdMs) return true
  return false
}
