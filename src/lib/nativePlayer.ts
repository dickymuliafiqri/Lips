/**
 * Bridge to the native Android playback service (Kotlin, injected as
 * `window.LipsNative` by MainActivity). On desktop / non-Android this is
 * always unavailable and every call is a no-op.
 */

export interface NativeTrack {
  segmentId: string
  chapterId: string
  idx: number
  text: string
  audioFile: string
  durationMs: number | null
  updatedAt: number
}

export interface NativePlayerState {
  trackId: string | null
  chapterId: string | null
  idx: number
  index: number
  isPlaying: boolean
  positionMs: number
  durationMs: number
  speed: number
  queueSize: number
  /** True when the native queue played its last track to the end. */
  endedWaiting?: boolean
}

interface LipsNativeBridge {
  startKeepAlive(text: string): void
  stopKeepAlive(): void
  setGenerationChapter(chapterId: string): void
  setGenerationSession(chapterId: string, manual: boolean): void
  getGenerationProgress(): string
  setQueue(json: string, startIndex: number, autoplay: boolean): void
  appendTrack(json: string): void
  playAt(index: number): void
  playPause(): void
  pause(): void
  seekTo(ms: number): void
  setSpeed(rate: number): void
  getState(): string
  openBatterySettings(): void
  openNotificationSettings(): void
  openAppSettings(): void
  log(level: string, target: string, message: string, contextJson: string | null): void
}

export interface NativeGenerationProgress {
  running: boolean
  done: number
  total: number
  failed: number
  elapsedMs: number
  etaMs: number
  chapterId: string | null
}

function bridge(): LipsNativeBridge | null {
  if (typeof window === 'undefined') return null
  return (window as unknown as { LipsNative?: LipsNativeBridge }).LipsNative ?? null
}

export function isNativePlayerAvailable(): boolean {
  return bridge() !== null
}

/** Starts the foreground service (keeps the process alive in background). */
export function nativeStartKeepAlive(text: string) {
  try {
    bridge()?.startKeepAlive(text)
  } catch {
    /* desktop / unavailable */
  }
}

export function nativeStopKeepAlive() {
  try {
    bridge()?.stopKeepAlive()
  } catch {
    /* ignore */
  }
}

export function nativeSetGenerationChapter(chapterId: string, manual = false) {
  try {
    bridge()?.setGenerationSession(chapterId, manual)
  } catch {
    /* ignore */
  }
}

export function nativeGetGenerationProgress(): NativeGenerationProgress | null {
  try {
    const raw = bridge()?.getGenerationProgress()
    if (!raw) return null
    return JSON.parse(raw) as NativeGenerationProgress
  } catch {
    return null
  }
}

export function nativeSetQueue(tracks: NativeTrack[], startIndex: number, autoplay: boolean) {
  try {
    bridge()?.setQueue(JSON.stringify(tracks), startIndex, autoplay)
  } catch {
    /* ignore */
  }
}

export function nativeAppendTrack(track: NativeTrack) {
  try {
    bridge()?.appendTrack(JSON.stringify(track))
  } catch {
    /* ignore */
  }
}

export function nativePlayAt(index: number) {
  try {
    bridge()?.playAt(index)
  } catch {
    /* ignore */
  }
}

export function nativePause() {
  try {
    bridge()?.pause()
  } catch {
    /* ignore */
  }
}

export function nativePlayPause() {
  try {
    bridge()?.playPause()
  } catch {
    /* ignore */
  }
}

export function nativeSeekTo(ms: number) {
  try {
    bridge()?.seekTo(ms)
  } catch {
    /* ignore */
  }
}

export function nativeSetSpeed(rate: number) {
  try {
    bridge()?.setSpeed(rate)
  } catch {
    /* ignore */
  }
}

export function nativeGetState(): NativePlayerState | null {
  try {
    const raw = bridge()?.getState()
    if (!raw) return null
    return JSON.parse(raw) as NativePlayerState
  } catch {
    return null
  }
}

export function nativeOpenBatterySettings() {
  try {
    bridge()?.openBatterySettings()
  } catch {
    /* ignore */
  }
}

export function nativeOpenNotificationSettings() {
  try {
    bridge()?.openNotificationSettings()
  } catch {
    /* ignore */
  }
}

export function nativeOpenAppSettings() {
  try {
    bridge()?.openAppSettings()
  } catch {
    /* ignore */
  }
}

/**
 * Writes a structured entry to the Android side's log (file + shared DB).
 * No-op off Android. Kept synchronous because it runs on the JS bridge.
 */
export function nativeLog(
  level: string,
  target: string,
  message: string,
  context?: Record<string, unknown>,
) {
  try {
    const json = context ? JSON.stringify(context) : null
    bridge()?.log(level, target, message, json)
  } catch {
    /* ignore */
  }
}
