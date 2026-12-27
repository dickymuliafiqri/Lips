/**
 * Persisted open/closed state of the chapter lists on the novel page.
 * Pure helpers so the default rules can be unit-tested without a browser.
 */

export const UNFILED_KEY = '__unfiled__'

export function storageKey(bookId: string): string {
  return `lips.book.volumes.${bookId}`
}

/**
 * Default visibility: the first volume is open, the rest are closed.
 * With a single volume (or none) it is open so nothing looks missing.
 */
export function defaultExpanded(volumeIds: string[]): Record<string, boolean> {
  const out: Record<string, boolean> = {}
  volumeIds.forEach((id, index) => {
    out[id] = id === UNFILED_KEY ? false : volumeIds.length === 1 || index === 0
  })
  return out
}

/**
 * Merges saved state over the defaults. Unknown ids from an older session are
 * dropped, new volumes get the default, saved values always win.
 */
export function resolveExpanded(
  volumeIds: string[],
  saved: Record<string, boolean> | null | undefined,
): Record<string, boolean> {
  const base = defaultExpanded(volumeIds)
  if (!saved) return base
  for (const id of volumeIds) {
    if (typeof saved[id] === 'boolean') base[id] = saved[id]
  }
  return base
}

export function readExpanded(bookId: string, volumeIds: string[]): Record<string, boolean> {
  let saved: Record<string, boolean> | null = null
  try {
    const raw = localStorage.getItem(storageKey(bookId))
    if (raw) saved = JSON.parse(raw) as Record<string, boolean>
  } catch {
    saved = null
  }
  return resolveExpanded(volumeIds, saved)
}

export function writeExpanded(bookId: string, map: Record<string, boolean>): void {
  try {
    localStorage.setItem(storageKey(bookId), JSON.stringify(map))
  } catch {
    /* storage full or unavailable: state simply is not persisted */
  }
}
