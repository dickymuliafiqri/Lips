/**
 * Last played paragraph per chapter, so each chapter remembers its own spot.
 * Stored in localStorage (survives closing the app), keyed by chapter id.
 */

export interface ChapterSpot {
  segmentId: string
  idx: number
  positionMs: number
  updatedAt: number
}

const SPOTS_KEY = 'lips.chapter-spots'

export function readSpots(): Record<string, ChapterSpot> {
  try {
    return JSON.parse(localStorage.getItem(SPOTS_KEY) ?? '{}') as Record<string, ChapterSpot>
  } catch {
    return {}
  }
}

export function writeSpots(spots: Record<string, ChapterSpot>) {
  try {
    localStorage.setItem(SPOTS_KEY, JSON.stringify(spots))
  } catch {
    /* storage full: not fatal */
  }
}

export function saveSpot(chapterId: string, spot: ChapterSpot) {
  const spots = readSpots()
  spots[chapterId] = spot
  writeSpots(spots)
}

export function loadSpot(chapterId: string): ChapterSpot | null {
  return readSpots()[chapterId] ?? null
}

export function clearSpot(chapterId: string) {
  const spots = readSpots()
  if (spots[chapterId]) {
    delete spots[chapterId]
    writeSpots(spots)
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
