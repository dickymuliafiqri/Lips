import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { Segment } from '@/lib/types'

export interface PlayerTrack {
  segmentId: string
  chapterId: string
  idx: number
  text: string
  audioFile: string
  durationMs: number | null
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

  const current = computed<PlayerTrack | null>(() => queue.value[index.value] ?? null)
  const hasNext = computed(() => index.value < queue.value.length - 1)
  const hasPrev = computed(() => index.value > 0)
  const progressPercent = computed(() => {
    const d = duration.value || (current.value?.durationMs ? current.value.durationMs / 1000 : 0)
    return d > 0 ? Math.min(100, (currentTime.value / d) * 100) : 0
  })

  function setQueue(tracks: PlayerTrack[], startAt = 0) {
    queue.value = tracks
    index.value = tracks.length > 0 ? Math.min(startAt, tracks.length - 1) : -1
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
        updatedAt: s.updatedAt,
      }))
    setQueue(tracks, startAt)
  }

  /** Adds a freshly generated track to the queue (keeps order by idx) if absent. */
  function upsertTrack(track: PlayerTrack) {
    if (queue.value.some((t) => t.segmentId === track.segmentId)) return
    const next = [...queue.value, track].sort((a, b) => a.idx - b.idx)
    queue.value = next
  }

  function playAt(nextIndex: number) {
    if (nextIndex < 0 || nextIndex >= queue.value.length) return
    index.value = nextIndex
    currentTime.value = 0
    duration.value = 0
    pendingSeek.value = null
    playing.value = true
  }

  /** Starts playing a track at an optional position (seconds). */
  function playAtPosition(track: PlayerTrack, seconds: number) {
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
  }

  function consumePendingSeek(): number | null {
    const v = pendingSeek.value
    pendingSeek.value = null
    return v
  }

  function play(segmentId?: string) {
    if (segmentId) {
      const found = queue.value.findIndex((t) => t.segmentId === segmentId)
      if (found >= 0) {
        playAt(found)
        return
      }
    }
    if (current.value) playing.value = true
    else if (queue.value.length > 0) playAt(0)
  }

  function pause() {
    playing.value = false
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
    }
  }

  /** Called by <audio> on ended: advance to the next done segment. */
  function handleEnded() {
    if (hasNext.value) playAt(index.value + 1)
    else playing.value = false
  }

  function setSpeed(value: number) {
    speed.value = Math.min(2.5, Math.max(0.5, value))
  }

  function clear() {
    queue.value = []
    index.value = -1
    playing.value = false
    currentTime.value = 0
    duration.value = 0
  }

  return {
    queue,
    index,
    playing,
    currentTime,
    duration,
    speed,
    current,
    hasNext,
    hasPrev,
    progressPercent,
    setQueue,
    fromSegments,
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
