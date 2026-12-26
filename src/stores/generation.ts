import { defineStore } from 'pinia'
import { ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { call, isTauri } from '@/lib/tauri'
import type { Segment, SegmentDone, SegmentEffort } from '@/lib/types'

interface JobProgress {
  chapterId: string
  segmentId: string
  idx: number
  status: string
  done: number
  total: number
  errorMsg: string | null
}

/**
 * Chapter generation job (M3): runs every unfinished segment in order on the
 * Rust side, mirrors per-segment progress from events, and can be stopped,
 * resumed (it always continues from the first unfinished segment) or retried.
 */
export const useGenerationStore = defineStore('generation', () => {
  const running = ref(false)
  const chapterId = ref<string | null>(null)
  const total = ref(0)
  const done = ref(0)
  const currentSegmentId = ref<string | null>(null)
  const lastError = ref<string | null>(null)
  const segments = ref<Segment[]>([])
  /** Picker values applied to every not-yet-made paragraph by the job. */
  const generationEngineId = ref<string | null>(null)
  const generationEffort = ref<string | null>(null)

  function setGenerationOptions(engineId: string | null, effort: string | null) {
    generationEngineId.value = engineId
    generationEffort.value = effort
  }

  let unlistenProgress: UnlistenFn | null = null
  let unlistenJob: UnlistenFn | null = null
  let unlistenDone: UnlistenFn | null = null
  let unlistenAligned: UnlistenFn | null = null

  const progress = () => (total.value > 0 ? Math.round((done.value / total.value) * 100) : 0)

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
    if (!isTauri() || unlistenProgress) return
    unlistenProgress = await listen<JobProgress>('segment-progress', (event) => {
      const p = event.payload
      const seg = segments.value.find((s) => s.id === p.segmentId)
      if (seg && p.status === 'generating') seg.status = 'generating'
      total.value = p.total
      done.value = p.done
      currentSegmentId.value = p.status === 'generating' ? p.segmentId : null
      if (p.errorMsg) lastError.value = p.errorMsg
    })
    unlistenJob = await listen<{ chapterId: string; error?: string }>('chapter-job-done', (event) => {
      running.value = false
      currentSegmentId.value = null
      if (event.payload.error) lastError.value = event.payload.error
    })
    unlistenDone = await listen<SegmentDone>('segment-done', (event) => {
      applyDone(event.payload)
    })
    unlistenAligned = await listen<{ segmentId: string; words?: unknown }>('segment-aligned', (event) => {
      const seg = segments.value.find((s) => s.id === event.payload.segmentId)
      if (seg && Array.isArray(event.payload.words)) {
        seg.words = event.payload.words as { startMs: number; endMs: number; text: string }[]
        seg.wordsJson = JSON.stringify(event.payload.words)
      }
    })
  }

  function detachListeners() {
    unlistenProgress?.()
    unlistenJob?.()
    unlistenDone?.()
    unlistenAligned?.()
    unlistenProgress = null
    unlistenJob = null
    unlistenDone = null
    unlistenAligned = null
  }

  function setSegments(next: Segment[]) {
    segments.value = next
  }

  /** Starts (or resumes) generation for the whole chapter. */
  async function start(chapter: string, list: Segment[]) {
    if (running.value) return
    await attachListeners()
    chapterId.value = chapter
    segments.value = list
    running.value = true
    lastError.value = null
    done.value = list.filter((s) => s.status === 'done').length
    total.value = list.length

    try {
      const results = await call<SegmentDone[]>('generate_chapter', {
        chapterId: chapter,
        engineId: generationEngineId.value || null,
        effort: generationEffort.value || null,
      })
      results.forEach(applyDone)
    } catch (e) {
      lastError.value = String(e)
    } finally {
      running.value = false
      currentSegmentId.value = null
      done.value = segments.value.filter((s) => s.status === 'done').length
    }
  }

  /** Asks the backend job to stop after the current segment. */
  async function stop() {
    await call<void>('stop_generation')
  }

  /** Marks a single segment skipped so the job passes over it. */
  async function skip(segmentId: string) {
    await call<void>('skip_segment', { segmentId })
    const seg = segments.value.find((s) => s.id === segmentId)
    if (seg) seg.status = 'skipped'
  }

  /** Regenerates one segment (failed ones, or a fresh take). */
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
      // The backend decides the real effort (fallbacks included); mirror it.
      seg!.effort = await call<SegmentEffort>('get_segment_effort', { segmentId })
      // Fresh audio invalidates old timings; alignment may have re-run automatically.
      seg!.words = null
      seg!.wordsJson = null
      try {
        const raw = await call<string | null>('get_segment_words', { segmentId })
        if (raw) {
          seg!.wordsJson = raw
          seg!.words = JSON.parse(raw)
        }
      } catch {
        /* no timings: UI falls back to the estimate */
      }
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

  return {
    running,
    chapterId,
    total,
    done,
    currentSegmentId,
    lastError,
    segments,
    progress,
    setSegments,
    setGenerationOptions,
    start,
    stop,
    skip,
    retry,
    attachListeners,
    detachListeners,
  }
})
