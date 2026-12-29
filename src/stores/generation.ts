import { defineStore } from 'pinia'
import { ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { call, isTauri } from '@/lib/tauri'
import { logger } from '@/lib/logger'
import { usePlayerStore } from '@/stores/player'
import { nativeSetGenerationChapter } from '@/lib/nativePlayer'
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
  const player = usePlayerStore()
  /**
   * Increments every time a chapter generation job ends (done, stopped or
   * failed) with the id of that chapter. Views watch it to run follow-up work
   * (autoplay, auto generate) exactly once per finished job instead of racing
   * against `running`.
   */
  const jobFinished = ref(0)
  const lastFinishedChapterId = ref<string | null>(null)

  function markJobFinished(chapter: string | null) {
    lastFinishedChapterId.value = chapter
    jobFinished.value += 1
  }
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
  let pollTimer: number | null = null

  function stopPoll() {
    if (pollTimer !== null) {
      window.clearInterval(pollTimer)
      pollTimer = null
    }
  }

  /** Merges fresh rows into the live segment objects (keeps view references). */
  function mergeSegments(fresh: Segment[]) {
    const byId = new Map(fresh.map((s) => [s.id, s]))
    for (let i = segments.value.length - 1; i >= 0; i--) {
      const current = segments.value[i]!
      const next = byId.get(current.id)
      if (!next) segments.value.splice(i, 1)
      else Object.assign(current, next)
    }
    for (const seg of fresh) {
      if (!segments.value.some((s) => s.id === seg.id)) segments.value.push(seg)
    }
    segments.value.sort((a, b) => a.idx - b.idx)
  }

  async function reloadSegments() {
    if (!chapterId.value) return
    try {
      const fresh = await call<Segment[]>('list_segments', { chapterId: chapterId.value })
      mergeSegments(fresh)
      done.value = segments.value.filter((s) => s.status === 'done').length
      total.value = segments.value.length
    } catch {
      /* keep current rows */
    }
  }

  /**
   * While a detached job runs, poll its status. This is also the resync
   * path after the webview was paused and progress events were missed.
   */
  function watchJob() {
    stopPoll()
    pollTimer = window.setInterval(() => {
      void (async () => {
        try {
          const status = await call<{ running: boolean; done: number; total: number }>(
            'get_generation_status',
            { chapterId: chapterId.value },
          )
          done.value = status.done
          total.value = status.total
          if (!status.running) {
            stopPoll()
            running.value = false
            currentSegmentId.value = null
            nativeSetGenerationChapter('')
            await reloadSegments()
            markJobFinished(chapterId.value)
          }
        } catch {
          /* backend busy: keep polling */
        }
      })()
    }, 3000)
  }

  const progress = () => (total.value > 0 ? Math.round((done.value / total.value) * 100) : 0)

  function applyDone(doneEvent: SegmentDone) {
    const seg = segments.value.find((s) => s.id === doneEvent.segmentId)
    if (!seg) return
    if (doneEvent.status === 'error') {
      logger.error('lips::generation', 'paragraph failed', {
        segmentId: doneEvent.segmentId,
        chapterId: doneEvent.chapterId,
        idx: doneEvent.idx,
        error: doneEvent.errorMsg,
      })
    } else {
      logger.debug('lips::generation', 'paragraph ready', {
        segmentId: doneEvent.segmentId,
        idx: doneEvent.idx,
        durationMs: doneEvent.durationMs,
      })
    }
    seg.status = doneEvent.status
    seg.audioPath = doneEvent.audioPath
    seg.durationMs = doneEvent.durationMs
    seg.engineId = doneEvent.engineId
    seg.voiceId = doneEvent.voiceId
    seg.errorMsg = doneEvent.errorMsg
    seg.updatedAt = Date.now()
    // A freshly generated paragraph becomes playable right away, so the player
    // can keep going into it while the rest of the chapter still generates.
    if (doneEvent.status === 'done' && doneEvent.audioFile) {
      const onChapter = !chapterId.value || !player.chapterId || player.chapterId === doneEvent.chapterId
      if (onChapter) {
        player.addGenerated({
          segmentId: doneEvent.segmentId,
          chapterId: doneEvent.chapterId,
          idx: doneEvent.idx,
          text: seg.text,
          audioFile: doneEvent.audioFile,
          durationMs: doneEvent.durationMs,
          updatedAt: seg.updatedAt,
        })
      }
    }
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
      stopPoll()
      nativeSetGenerationChapter('')
      if (event.payload.error) lastError.value = event.payload.error
      void reloadSegments()
      markJobFinished(event.payload.chapterId)
    })
    unlistenDone = await listen<SegmentDone>('segment-done', (event) => {
      applyDone(event.payload)
    })
  }

  function detachListeners() {
    unlistenProgress?.()
    unlistenJob?.()
    unlistenDone?.()
    stopPoll()
    unlistenProgress = null
    unlistenJob = null
    unlistenDone = null
  }

  function setSegments(next: Segment[]) {
    segments.value = next
  }

  /** Starts (or resumes) generation for the whole chapter. The backend job
   *  is detached: this call returns as soon as the job is spawned, and
   *  progress arrives via events plus status polling. */
  async function start(chapter: string, list: Segment[]) {
    if (running.value) return
    await attachListeners()
    chapterId.value = chapter
    segments.value = list
    running.value = true
    lastError.value = null
    done.value = list.filter((s) => s.status === 'done').length
    total.value = list.length

    nativeSetGenerationChapter(chapter)
    logger.notice('lips::generation', 'chapter generation requested', {
      chapterId: chapter,
      segments: list.length,
      alreadyDone: done.value,
      engineId: generationEngineId.value || null,
      effort: generationEffort.value || null,
    })
    try {
      await call<string>('generate_chapter', {
        chapterId: chapter,
        engineId: generationEngineId.value || null,
        effort: generationEffort.value || null,
      })
      watchJob()
    } catch (e) {
      running.value = false
      lastError.value = String(e)
      logger.error('lips::generation', 'chapter generation failed to start', {
        chapterId: chapter,
        error: String(e),
      })
      nativeSetGenerationChapter('')
    }
  }

  /** Asks the backend job to stop after the current segment. */
  async function stop() {
    logger.notice('lips::generation', 'stop requested', { chapterId: chapterId.value })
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
    nativeSetGenerationChapter(seg?.chapterId ?? '', true)
    try {
      const result = await call<SegmentDone>('synth_segment', { segmentId })
      applyDone(result)
      // The backend decides the real effort (fallbacks included); mirror it.
      seg!.effort = await call<SegmentEffort>('get_segment_effort', { segmentId })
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
      nativeSetGenerationChapter('')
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
    jobFinished,
    lastFinishedChapterId,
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
