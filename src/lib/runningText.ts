/**
 * Pure helpers for the running-text title component.
 * The DOM part (measuring, CSS custom properties) lives in
 * `src/components/common/RunningText.vue`.
 */

export const DEFAULT_SPEED_PX_PER_SECOND = 40
export const MIN_DURATION_S = 4
export const MAX_DURATION_S = 60
/** A few pixels of overflow are not worth animating. */
export const OVERFLOW_THRESHOLD_PX = 4

/** True when the inner text is wider than its container and should scroll. */
export function shouldRun(innerWidth: number, containerWidth: number): boolean {
  if (!Number.isFinite(innerWidth) || !Number.isFinite(containerWidth)) return false
  if (containerWidth <= 0) return false
  return innerWidth - containerWidth > OVERFLOW_THRESHOLD_PX
}

/**
 * Animation duration for one direction of the ping-pong scroll, clamped so a
 * short overflow is still readable and a very long title is not endless.
 */
export function runningTextDuration(
  distancePx: number,
  speedPxPerSecond = DEFAULT_SPEED_PX_PER_SECOND,
): number {
  if (!Number.isFinite(distancePx) || distancePx <= 0) return MIN_DURATION_S
  const speed = speedPxPerSecond > 0 ? speedPxPerSecond : DEFAULT_SPEED_PX_PER_SECOND
  const seconds = distancePx / speed
  return Math.min(MAX_DURATION_S, Math.max(MIN_DURATION_S, Math.round(seconds * 10) / 10))
}
