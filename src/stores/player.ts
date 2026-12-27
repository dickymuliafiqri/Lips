import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import {
  isNativePlayerAvailable,
  nativeAppendTrack,
  nativePause,
  nativePlayAt,
  nativeSeekTo,
  nativeSetQueue,
  nativeSetSpeed,
  nativeStopKeepAlive,
  type NativePlayerState,
  type NativeTrack,
} from '@/lib/nativePlayer'
import { logger } from '@/lib/logger'
import type { Segment } from '@/lib/types'

export interface PlayerTrack {
  segmentId: string
  chapterId: string
  idx: number
  text: string
  audioFile: string
  durationMs: number | null
  /** engine that rendered this paragraph, when known */
  engineId?: string | null
  /** voice that rendered this paragraph, when known */
  voiceId?: string | null
  /** changes whenever the segment is re-rendered, used to bust webview audio cache */
  updatedAt: number
}

/**
 * Queue of finished segments plus playback state.
 * Playback itself lives in the <audio> element owned by useAudioPlayer; this
 * store owns the queue, the current index, play state and the user's speed.
 */
export const usePlayerStore = defineStore('player', () => {
  const queue = ref<PlayerTrack[]>([])
  const index = ref(-1)
  const playing = ref(false)
  const currentTime = ref(0)
  const duration = ref(0)
  const speed = ref(1)
  /** segmentId waiting for a seek once its audio element has the source */
  const pendingSeek = ref<number | null>(null)
  /**
   * True when playback reached the end of the queue while more paragraphs
   * are still being generated for the same chapter. The next generated
   * paragraph then resumes playback automatically instead of stopping.
   */
  const endedWaitingForNext = ref(false)
  /**
   * True on Android when the native MediaPlayer bridge is present. Playback
   * then runs in the native service (survives WebView pause / screen off);
   * on desktop the WebView <audio> element remains the backend.
   */
  const nativeMode = ref(false)

  function native(): boolean {
    return nativeMode.value && isNativePlayerAvailable()
  }

  function setNativeMode(value: boolean) {
    nativeMode.value = value
  }

  function toNativeTrack(t: PlayerTrack): NativeTrack {
    return {
      segmentId: t.segmentId,
      chapterId: t.chapterId,
      idx: t.idx,
      text: t.text,
      audioFile: t.audioFile,
      durationMs: t.durationMs,
      updatedAt: t.updatedAt,
    }
  }

  function mirrorQueueToNative(autoplay = false) {
    logger.debug('lips::player', 'queue mirrored to native', {
      tracks: queue.value.length,
      index: index.value,
      autoplay,
    })
    nativeSetQueue(queue.value.map(toNativeTrack), index.value, autoplay)
  }

  const current = computed<PlayerTrack | null>(() => queue.value[index.value] ?? null)
  const chapterId = computed(() => current.value?.chapterId ?? null)
  const hasNext = computed(() => index.value < queue.value.length - 1)
  const hasPrev = computed(() => index.value > 0)
  const progressPercent = computed(() => {
    const d = duration.value || (current.value?.durationMs ? current.value.durationMs / 1000 : 0)
    return d > 0 ? Math.min(100, (currentTime.value / d) * 100) : 0
  })

  function setQueue(tracks: PlayerTrack[], startAt = 0) {
    endedWaitingForNext.value = false
    queue.value = tracks
    index.value = tracks.length > 0 ? Math.min(startAt, tracks.length - 1) : -1
    if (native()) mirrorQueueToNative(false)
  }

  function fromSegments(segments: Segment[], audioFiles: Record<string, string>, startAt = 0) {
    const tracks: PlayerTrack[] = segments
      .filter((s) => s.status === 'done' && audioFiles[s.id])
      .map((s) => ({
        segmentId: s.id,
        chapterId: s.chapterId,
        idx: s.idx,
        text: s.text,
        audioFile: audioFiles[s.id],
        durationMs: s.durationMs,
        engineId: s.engineId,
        voiceId: s.voiceId,
        updatedAt: s.updatedAt,
      }))
    setQueue(tracks, startAt)
  }

  /**
   * Adds a freshly generated track to the queue in idx order.
   * If the same segment was re-rendered, its track is refreshed in place and
   * the current index is kept, so playback never jumps.
   */
  function addGenerated(track: PlayerTrack) {
    const existing = queue.value.findIndex((t) => t.segmentId === track.segmentId)
    if (existing >= 0) {
      queue.value[existing] = { ...track }
      if (native()) mirrorQueueToNative(playing.value)
      return
    }
    // Fast path: generated tracks come in ascending idx order, append without
    // re-sorting so the queue array is not recreated on every paragraph.
    const last = queue.value[queue.value.length - 1]
    if (!last || last.idx <= track.idx) {
      queue.value.push(track)
    } else {
      queue.value = [...queue.value, track].sort((a, b) => a.idx - b.idx)
    }
    if (native()) nativeAppendTrack(toNativeTrack(track))
    // Playback was waiting at the end of the queue for this chapter: continue
    // with the freshly generated paragraph instead of staying stopped.
    if (endedWaitingForNext.value && current.value && track.chapterId === current.value.chapterId) {
      const at = queue.value.findIndex((t) => t.segmentId === track.segmentId)
      if (at > index.value) {
        endedWaitingForNext.value = false
        playAt(at)
      }
    }
  }

  /** Kept for compatibility: adds a track if absent, in idx order. */
  function upsertTrack(track: PlayerTrack) {
    addGenerated(track)
  }

  function playAt(nextIndex: number) {
    if (nextIndex < 0 || nextIndex >= queue.value.length) return
    endedWaitingForNext.value = false
    index.value = nextIndex
    currentTime.value = 0
    duration.value = 0
    pendingSeek.value = null
    playing.value = true
    logger.info('lips::player', 'play track', {
      index: nextIndex,
      segmentId: queue.value[nextIndex]?.segmentId,
      chapterId: queue.value[nextIndex]?.chapterId,
      native: native(),
    })
    if (native()) nativePlayAt(nextIndex)
  }

  /** Starts playing a track at an optional position (seconds). */
  function playAtPosition(track: PlayerTrack, seconds: number) {
    endedWaitingForNext.value = false
    const found = queue.value.findIndex((t) => t.segmentId === track.segmentId)
    if (found < 0) {
      queue.value = [...queue.value, track].sort((a, b) => a.idx - b.idx)
      index.value = queue.value.findIndex((t) => t.segmentId === track.segmentId)
    } else {
      index.value = found
    }
    currentTime.value = seconds
    pendingSeek.value = seconds
    playing.value = true
    if (native()) {
      mirrorQueueToNative(false)
      nativePlayAt(index.value)
      nativeSeekTo(Math.round(seconds * 1000))
    }
  }

  function consumePendingSeek(): number | null {
    const v = pendingSeek.value
    pendingSeek.value = null
    return v
  }

  function play(segmentId?: string) {
    endedWaitingForNext.value = false
    if (segmentId) {
      const found = queue.value.findIndex((t) => t.segmentId === segmentId)
      if (found >= 0) {
        playAt(found)
        return
      }
    }
    if (current.value) {
      playing.value = true
      if (native()) nativePlayAt(index.value)
    } else if (queue.value.length > 0) playAt(0)
  }

  function pause() {
    endedWaitingForNext.value = false
    playing.value = false
    logger.info('lips::player', 'pause', { index: index.value, native: native() })
    if (native()) nativePause()
  }

  function toggle() {
    if (playing.value) pause()
    else play()
  }

  function next() {
    if (hasNext.value) playAt(index.value + 1)
  }

  function prev() {
    if (hasPrev.value) playAt(index.value - 1)
    else if (current.value) {
      currentTime.value = 0
      playing.value = true
      if (native()) {
        nativeSeekTo(0)
        nativePlayAt(index.value)
      }
    }
  }

  /** Called by <audio> on ended (web backend only; native advances itself). */
  function handleEnded() {
    if (native()) return
    logger.debug('lips::player', 'track ended', { index: index.value, hasNext: hasNext.value })
    if (hasNext.value) playAt(index.value + 1)
    else {
      playing.value = false
      if (current.value) endedWaitingForNext.value = true
    }
  }

  /** Syncs the store from the native player's authoritative state. */
  function syncFromNative(state: NativePlayerState) {
    if (!state.trackId) return
    const at = queue.value.findIndex((t) => t.segmentId === state.trackId)
    if (at >= 0) index.value = at
    currentTime.value = state.positionMs / 1000
    duration.value = state.durationMs / 1000
    playing.value = state.isPlaying
    speed.value = state.speed || 1
    if (state.isPlaying) endedWaitingForNext.value = false
  }
  function setSpeed(value: number) {
    speed.value = Math.min(2.5, Math.max(0.5, value))
    if (native()) nativeSetSpeed(speed.value)
  }

  function clear() {
    endedWaitingForNext.value = false
    queue.value = []
    index.value = -1
    playing.value = false
    currentTime.value = 0
    duration.value = 0
    if (native()) {
      nativeSetQueue([], -1, false)
      nativeStopKeepAlive()
    }
  }

  return {
    queue,
    index,
    playing,
    currentTime,
    duration,
    speed,
    current,
    chapterId,
    endedWaitingForNext,
    nativeMode,
    setNativeMode,
    syncFromNative,
    hasNext,
    hasPrev,
    progressPercent,
    setQueue,
    fromSegments,
    addGenerated,
    upsertTrack,
    play,
    playAt,
    playAtPosition,
    consumePendingSeek,
    pause,
    toggle,
    next,
    prev,
    handleEnded,
    setSpeed,
    clear,
  }
})
