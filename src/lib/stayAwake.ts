/**
 * Stay awake: keeps the screen on while the user is on a page that needs it
 * (e.g. a chapter while listening or generating).
 *
 * - Android/Tauri: `window.LipsNative.setStayAwake(true)` sets
 *   FLAG_KEEP_SCREEN_ON on the activity window (see native/android/
 *   MainActivity.kt).
 * - Fallback (desktop/browser): the Screen Wake Lock API when available.
 *
 * The state is shared and persisted (`lips.stayAwake`) so it is remembered
 * across chapters, and always released when the component unmounts.
 */
import { ref } from 'vue'
import { logger } from '@/lib/logger'

const STORAGE_KEY = 'lips.stayAwake'

interface StayAwakeBridge {
  setStayAwake?(enabled: boolean): boolean
  isStayAwake?(): boolean
}

function bridge(): StayAwakeBridge | null {
  if (typeof window === 'undefined') return null
  return (window as unknown as { LipsNative?: StayAwakeBridge }).LipsNative ?? null
}

function readSaved(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === 'true'
  } catch {
    return false
  }
}

const enabled = ref<boolean>(readSaved())

let webWakeLock: { release: () => Promise<void> } | null = null
let attached = false

async function acquireWebWakeLock(): Promise<void> {
  if (typeof navigator === 'undefined') return
  const nav = navigator as Navigator & {
    wakeLock?: { request: (type: 'screen') => Promise<{ release: () => Promise<void> }> }
  }
  if (!nav.wakeLock) return
  try {
    webWakeLock = await nav.wakeLock.request('screen')
  } catch (e) {
    logger.debug('lips::ui', 'screen wake lock not available', { error: String(e) })
    webWakeLock = null
  }
}

async function releaseWebWakeLock(): Promise<void> {
  try {
    await webWakeLock?.release()
  } catch {
    /* ignore */
  }
  webWakeLock = null
}

/** Applies the current state to native or the web wake lock. */
async function apply(): Promise<void> {
  const native = bridge()
  if (native?.setStayAwake) {
    try {
      native.setStayAwake(enabled.value)
    } catch (e) {
      logger.warn('lips::ui', 'native stay awake failed', { error: String(e) })
    }
    return
  }
  if (enabled.value) await acquireWebWakeLock()
  else await releaseWebWakeLock()
}

/** Re-acquires the web wake lock after the page becomes visible again. */
function onVisibility() {
  if (document.visibilityState === 'visible' && enabled.value && !bridge()?.setStayAwake) {
    void acquireWebWakeLock()
  }
}

/** Starts listening to visibility changes once. */
export function attachStayAwake(): void {
  if (attached) return
  attached = true
  document.addEventListener('visibilitychange', onVisibility)
  if (enabled.value) void apply()
}

export function useStayAwake() {
  attachStayAwake()

  async function setStayAwake(next: boolean): Promise<void> {
    enabled.value = next
    try {
      localStorage.setItem(STORAGE_KEY, String(next))
    } catch {
      /* ignore */
    }
    logger.info('lips::ui', 'stay awake toggled', { enabled: next })
    await apply()
  }

  async function toggleStayAwake(): Promise<void> {
    await setStayAwake(!enabled.value)
  }

  /** Releases the wake lock (called when the chapter page unmounts). */
  async function releaseStayAwake(): Promise<void> {
    const native = bridge()
    if (native?.setStayAwake) {
      try {
        native.setStayAwake(false)
      } catch {
        /* ignore */
      }
    }
    await releaseWebWakeLock()
  }

  return { stayAwakeEnabled: enabled, setStayAwake, toggleStayAwake, releaseStayAwake }
}
