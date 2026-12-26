import { defineStore } from 'pinia'
import { ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { call, isTauri } from '@/lib/tauri'
import type { Segment, SegmentDone } from '@/lib/types'

/**
 * Sequential generation queue for one chapter.
 * Calls `synth_segment` one segment at a time and folds the `segment-done`
 * event back into the chapter's segment list.
 */
export const useGenerationStore = defineStore('generation', () => {
  const running = ref(false)
  const stopRequested = ref(false)
  const chapterId = ref<string | null>(null)
  const total = ref(0)
  const done = ref(0)
  const currentSegmentId = ref<string | null>(null)
  const lastError = ref<string | null>(null)
  const segments = ref<Segment[]>([])

  let unlisten: UnlistenFn | null = null

  const progress = () => (total.value > 0 ? Math.round((done.value / total.value) * 100) : 0)

  function pendingIds(): string[] {
    return segments.value
      .filter((s) => s.status !== 'done' && s.status !== 'generating')
      .map((s) => s.id)
  }

  function applyDone(doneEvent: SegmentDone) {
    const seg = segments.value.find((s) => s.id === doneEvent.segmentId)
    if (!seg) return
    seg.status = doneEvent.status
    seg.audioPath = doneEvent.audioPath
    seg.durationMs = doneEvent.durationMs
    seg.engineId = doneEvent.engineId
    seg.voiceId = doneEvent.voiceId
    seg.errorMsg = doneEvent.errorMsg
    seg.updatedAt = Date.now()
  }

  async function attachListeners() {
    if (!isTauri() || unlisten) return
    unlisten = await listen<SegmentDone>('segment-done', (event) => {
      applyDone(event.payload)
      if (event.payload.status === 'done') done.value += 1
    })
  }

  function detachListeners() {
    unlisten?.()
    unlisten = null
  }

  function setSegments(next: Segment[]) {
    segments.value = next
  }

  /** Runs every segment that is not done yet, sequentially. */
  async function start(chapter: string, list: Segment[]) {
    if (running.value) return
    await attachListeners()
    chapterId.value = chapter
    segments.value = list
    running.value = true
    stopRequested.value = false
    lastError.value = null
    done.value = list.filter((s) => s.status === 'done').length
    total.value = list.length

    const queue = pendingIds()
    for (const id of queue) {
      if (stopRequested.value) break
      currentSegmentId.value = id
      const seg = segments.value.find((s) => s.id === id)
      if (seg) seg.status = 'generating'
      try {
        await call<void>('set_segment_status', { segmentId: id, status: 'generating' })
      } catch {
        /* status hint only; synthesis still runs */
      }
      try {
        const result = await call<SegmentDone>('synth_segment', { segmentId: id })
        applyDone(result)
        if (result.status === 'done') done.value += 1
        else if (result.errorMsg) lastError.value = result.errorMsg
      } catch (e) {
        lastError.value = String(e)
        if (seg) {
          seg.status = 'error'
          seg.errorMsg = String(e)
        }
      }
    }

    currentSegmentId.value = null
    running.value = false
    stopRequested.value = false
  }

  /** Retries a single failed segment. */
  async function retry(segmentId: string) {
    if (running.value) return
    await attachListeners()
    const seg = segments.value.find((s) => s.id === segmentId)
    if (seg) {
      seg.status = 'generating'
      lastError.value = null
    }
    running.value = true
    currentSegmentId.value = segmentId
    try {
      const result = await call<SegmentDone>('synth_segment', { segmentId })
      applyDone(result)
      if (result.errorMsg) lastError.value = result.errorMsg
    } catch (e) {
      lastError.value = String(e)
      if (seg) {
        seg.status = 'error'
        seg.errorMsg = String(e)
      }
    } finally {
      running.value = false
      currentSegmentId.value = null
    }
  }

  function stop() {
    stopRequested.value = true
  }

  return {
    running,
    stopRequested,
    chapterId,
    total,
    done,
    currentSegmentId,
    lastError,
    segments,
    progress,
    setSegments,
    start,
    retry,
    stop,
    attachListeners,
    detachListeners,
  }
})
