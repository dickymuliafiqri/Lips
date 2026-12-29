<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  ArrowLeft,
  Play,
  Square,
  AlertCircle,
  CheckCircle2,
  Loader2,
  SkipForward,
  RotateCcw,
  AudioLines,
  Clock3,
  Pause,
  FastForward,
  RefreshCw,
  ChevronDown,
  ChevronUp,
  Mic,
  FileDown,
  Library,
  Crosshair,
  ArrowUp,
  Moon,
  Sun,
  Pencil,
  Trash2,
  Plus,
  X,
} from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { useEnginesStore } from '@/stores/engines'
import { useGenerationStore } from '@/stores/generation'
import { usePlayerStore } from '@/stores/player'
import { formatCount, formatDuration } from '@/lib/format'
import { splitParagraphs, truncate } from '@/lib/text'
import { call, isTauri } from '@/lib/tauri'
import { logger } from '@/lib/logger'
import ConfirmDialog from '@/components/common/ConfirmDialog.vue'
import RestartConfirmDialog from '@/components/common/RestartConfirmDialog.vue'
import RunningText from '@/components/common/RunningText.vue'
import { clearSpot, loadSpot, loadSpots, saveSpot, wouldRestart, type ChapterSpot } from '@/lib/spots'
import { nativeStartKeepAlive, nativeStopKeepAlive } from '@/lib/nativePlayer'
import { setActive, patchActive, useActive } from '@/lib/activity'
import { nextChapterAfter, shouldAutoplayNext, shouldAutoGenerateNext } from '@/lib/autoplay'
import { useStayAwake } from '@/lib/stayAwake'
import { useReadingSettings } from '@/composables/useSettings'
import type { Chapter, Segment, SegmentEffort, SegmentStatus, Volume } from '@/lib/types'

const route = useRoute()
const router = useRouter()
const store = useLibraryStore()
const engines = useEnginesStore()
const generation = useGenerationStore()
const player = usePlayerStore()

const chapterId = computed(() => String(route.params.id))
const chapter = ref<Chapter | null>(null)
const bookTitle = ref('')
const bookChapters = ref<Chapter[]>([])
const reading = useReadingSettings()
const { stayAwakeEnabled, toggleStayAwake, releaseStayAwake } = useStayAwake()
const autoplayNotice = ref<string | null>(null)
/** Chapter queued by "auto generate next chapter" (started when the current job ends). */
const queuedNextChapterId = ref<string | null>(null)
/** When true, playback starts as soon as the chapter's generation finishes. */
const playWhenReady = ref(false)
const bookId = computed(() => chapter.value?.bookId ?? '')
const exporting = ref<string | null>(null)
const exportResult = ref<string | null>(null)
const segments = ref<Segment[]>([])
const volumes = ref<Volume[]>([])
const loading = ref(true)
const error = ref<string | null>(null)
/** segmentId -> absolute WAV path, for the player */
const audioFiles = ref<Record<string, string>>({})

/* ---- CRUD: chapter + paragraphs ---- */
const chapterDialogOpen = ref(false)
const chapterSaving = ref(false)
const chapterForm = ref({ title: '', text: '', volumeId: '' as string | null })
const editingSegmentId = ref<string | null>(null)
const editText = ref('')
const busySegment = ref(false)
const deletingSegment = ref<Segment | null>(null)
const addOpen = ref(false)
const addText = ref('')

/* ---- chapter-wide engine / voice / effort selection ---- */
const selectedEngineId = ref<string>('')
const selectedVoiceId = ref<string>('')
const selectedEffort = ref<SegmentEffort>('medium')
const applying = ref(false)
const expanded = reactive<Record<string, boolean>>({})
/** Set once the user changes the picker; stops automatic re-sync from data. */
const selectionTouched = ref(false)

/** Voices of the selected engine (engine default first in the list). */
const chapterVoices = computed(() => engines.voices[selectedEngineId.value] ?? [])
const currentVoiceName = computed(() => {
  const voice = chapterVoices.value.find((v) => v.id === selectedVoiceId.value)
  return voice?.name ?? (selectedVoiceId.value || 'default')
})
/** Voice per paragraph by segment id, from the DB rows. */
const segmentVoice = (segment: Segment) => segment.voiceId ?? ''

/* ---- follow-along scrolling + karaoke highlight ---- */
const followEnabled = ref(true)
const listEl = ref<HTMLElement | null>(null)
const cardEls = new Map<string, HTMLElement>()
let scrollerEl: HTMLElement | null = null
let programmaticUntil = 0
let scrollTimer: number | null = null

function setCardEl(id: string, el: unknown) {
  if (el) cardEls.set(id, el as HTMLElement)
  else cardEls.delete(id)
}

/** The element that actually scrolls is <main> in App.vue, not the list. */
function findScroller(): HTMLElement | null {
  const main = listEl.value?.closest('main')
  if (main) return main as HTMLElement
  return (document.scrollingElement as HTMLElement | null) ?? null
}

function beginProgrammaticScroll() {
  programmaticUntil = Date.now() + 900
}

/** Centers an element inside the real scroller (avoids window scroll side effects). */
function scrollElementCenter(el: HTMLElement, smooth = true) {
  const scroller = scrollerEl ?? findScroller()
  beginProgrammaticScroll()
  if (!scroller || scroller === document.scrollingElement) {
    el.scrollIntoView({ behavior: smooth ? 'smooth' : 'auto', block: 'center' })
    return
  }
  const scrollerRect = scroller.getBoundingClientRect()
  const elRect = el.getBoundingClientRect()
  const top = scroller.scrollTop + (elRect.top - scrollerRect.top) - (scrollerRect.height - elRect.height) / 2
  scroller.scrollTo({ top: Math.max(0, top), behavior: smooth ? 'smooth' : 'auto' })
}

function scrollToActive(smooth = true) {
  const id = player.current?.segmentId
  if (!id) return
  const el =
    cardEls.get(id) ??
    (listEl.value?.querySelector<HTMLElement>(`[data-segment-id="${id}"]`) || undefined)
  if (!el) return
  scrollElementCenter(el, smooth)
}

function toggleFollow() {
  followEnabled.value = !followEnabled.value
  if (followEnabled.value) scrollToActive(true)
}

/** Scroll to the very top (counts as a user scroll: follow turns off). */
function scrollToTop() {
  followEnabled.value = false
  const scroller = scrollerEl ?? findScroller()
  beginProgrammaticScroll()
  if (scroller) scroller.scrollTo({ top: 0, behavior: 'smooth' })
  else window.scrollTo({ top: 0, behavior: 'smooth' })
}

/**
 * Any real user scroll turns follow off; re-enable from the button.
 * Programmatic smooth scrolling keeps extending the suppression window on
 * every scroll event, so long scrolls are not mistaken for user input.
 */
function onUserScroll() {
  const now = Date.now()
  if (now < programmaticUntil) {
    programmaticUntil = now + 300
    return
  }
  if (followEnabled.value) {
    followEnabled.value = false
  }
}

function onKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)) return
  if (event.code === 'Space' && player.current) {
    event.preventDefault()
    player.toggle()
  } else if (event.code === 'ArrowRight' && player.hasNext) {
    player.next()
  } else if (event.code === 'ArrowLeft' && player.hasPrev) {
    player.prev()
  }
}

watch(
  () => player.current?.segmentId,
  (id) => {
    if (followEnabled.value && id) scrollToActive(true)
  },
)

function chooseEngine(id: string) {
  selectedEngineId.value = id
  selectionTouched.value = true
  selectedVoiceId.value = ''
  void engines.loadVoices(id).then((list) => {
    if (selectedEngineId.value !== id) return
    const preferred = list.find((v) => v.isDefault) ?? list[0]
    selectedVoiceId.value = preferred?.id ?? ''
  })
}

/** Persists the chosen voice as the default for the current engine. */
async function chooseVoice(voiceId: string) {
  selectedVoiceId.value = voiceId
  selectionTouched.value = true
  if (!selectedEngineId.value || !voiceId) return
  try {
    await engines.setDefaultVoice(selectedEngineId.value, voiceId)
    logger.info('lips::tts', 'chapter voice chosen', {
      engineId: selectedEngineId.value,
      voiceId,
    })
  } catch (e) {
    error.value = String(e)
  }
}

function chooseEffort(effort: SegmentEffort) {
  selectedEffort.value = effort
  selectionTouched.value = true
}

const EFFORTS: { value: SegmentEffort; label: string; hint: string }[] = [
  { value: 'low', label: 'Low', hint: 'Most steady, least expressive' },
  { value: 'medium', label: 'Medium', hint: 'Balanced' },
  { value: 'high', label: 'High', hint: 'Most expressive, least steady' },
]

const ENGINE_LABELS: Record<string, string> = {
  'piper-id_ID-news_tts-medium': 'Piper Indonesian',
  'piper-en_US-lessac-medium': 'Piper English',
  'arbotts-nina-v3': 'ArboTTS Nina',
  'arbotts-omar-v3': 'ArboTTS Omar',
}

function engineName(id: string | null | undefined): string {
  if (!id) return 'Default'
  const found = engines.installed.find((e) => e.id === id) ?? engines.catalog.find((e) => e.id === id)
  return found?.name ?? ENGINE_LABELS[id] ?? id
}

/** Display name of a voice id, falling back to the id itself. */
function voiceName(id: string | null | undefined): string {
  if (!id) return 'default'
  const found = (engines.voices[selectedEngineId.value] ?? []).find((v) => v.id === id)
  if (found) return found.name
  for (const list of Object.values(engines.voices)) {
    const hit = list.find((v) => v.id === id)
    if (hit) return hit.name
  }
  return id
}

const STATUS_STYLES: Record<SegmentStatus, { chip: string; label: string }> = {
  pending: { chip: 'chip-muted', label: 'Not made yet' },
  queued: { chip: 'chip-muted', label: 'Queued' },
  generating: { chip: 'chip-accent', label: 'Making audio' },
  done: { chip: 'chip-success', label: 'Ready' },
  error: { chip: 'chip-danger', label: 'Failed' },
  skipped: { chip: 'chip-muted', label: 'Skipped' },
}

const statusIcon = (status: SegmentStatus) => {
  switch (status) {
    case 'done':
      return CheckCircle2
    case 'error':
      return AlertCircle
    case 'generating':
      return Loader2
    case 'queued':
      return Clock3
    case 'skipped':
      return SkipForward
    default:
      return Clock3
  }
}

const doneCount = computed(() => segments.value.filter((s) => s.status === 'done').length)
const errorCount = computed(() => segments.value.filter((s) => s.status === 'error').length)
const pendingCount = computed(
  () => segments.value.filter((s) => s.status === 'pending' || s.status === 'error').length,
)
const totalDuration = computed(() =>
  segments.value.reduce((sum, s) => sum + (s.durationMs ?? 0), 0),
)
const canGenerate = computed(() => engines.hasEngine && !generation.running && pendingCount.value > 0)
const progressLabel = computed(() =>
  generation.total > 0 && generation.running
    ? `${generation.done}/${generation.total}`
    : `${doneCount.value}/${segments.value.length}`,
)
const percentDone = computed(() =>
  segments.value.length ? Math.round((doneCount.value / segments.value.length) * 100) : 0,
)
const currentEngineName = computed(() => engineName(selectedEngineId.value || engines.defaultEngine?.id))
const allDone = computed(() => segments.value.length > 0 && doneCount.value === segments.value.length)

/** True when the chosen engine/voice/effort differs from what the audio was made with. */
const hasStaleAudio = computed(() =>
  doneCount.value > 0 &&
  segments.value.some(
    (s) =>
      s.status === 'done' &&
      ((selectedEngineId.value && s.engineId !== selectedEngineId.value) ||
        (selectedVoiceId.value && s.voiceId && s.voiceId !== selectedVoiceId.value) ||
        s.effort !== selectedEffort.value),
  ),
)

function syncSelectionFromSegments() {
  const ready = segments.value.find((s) => s.status === 'done' && s.engineId)
  selectedEngineId.value = ready?.engineId ?? engines.defaultEngine?.id ?? ''
  selectedEffort.value = ready?.effort ?? 'medium'
  const voice = ready?.voiceId
  void engines.loadVoices(selectedEngineId.value).then((list) => {
    const preferred =
      list.find((v) => v.id === voice) ?? list.find((v) => v.isDefault) ?? list[0]
    if (!selectionTouched.value) selectedVoiceId.value = preferred?.id ?? ''
  })
}

function resetSelectionSync() {
  selectionTouched.value = false
}

const activeVolume = computed(() => {
  if (!chapter.value) return null
  const id = chapter.value.volumeId
  return volumes.value.find((v) => v.id === id) ?? null
})

/** Active chain record (for marking the breadcrumb parts). */
const active = useActive()

/** Publishes the active novel/volume/chapter/paragraph chain for other pages. */
function syncActive() {
  const ch = chapter.value
  if (!ch) return
  const vol = activeVolume.value
  const track = player.current
  setActive({
    bookId: ch.bookId,
    bookTitle: bookTitle.value,
    volumeId: vol?.id ?? null,
    volumeTitle: vol?.title ?? null,
    volumeNumber: vol ? vol.idx + 1 : null,
    chapterId: ch.id,
    chapterTitle: ch.title,
    chapterNumber: ch.idx + 1,
    segmentId: track?.segmentId ?? null,
    paragraphNumber: track ? track.idx + 1 : null,
    playing: player.playing,
    at: Date.now(),
  })
}

watch(
  () => [player.current?.segmentId, player.playing] as const,
  () => {
    if (!chapter.value) return
    patchActive({
      segmentId: player.current?.segmentId ?? null,
      paragraphNumber: player.current ? player.current.idx + 1 : null,
      playing: player.playing,
    })
  },
)

// Keeps the record fresh when the chapter title changes after an edit.
watch(
  () => chapter.value?.title,
  () => syncActive(),
)

/** Consumes `?autoplay=1` / `?resume=1` once (also after in-app navigation). */
async function handleChapterQuery() {
  if (route.query.resume === '1') {
    const spot = loadSpot(chapterId.value)
    const query = { ...route.query }
    delete query.resume
    void router.replace({ query })
    if (spot) {
      await resumeChapter()
      return
    }
  }
  if (route.query.autoplay !== '1') return
  const query = { ...route.query }
  delete query.autoplay
  void router.replace({ query })
  player.endedWaitingForNext = false
  const autoGenerate = reading.settings.value.autoGenerateNextChapter === true
  const ready = segments.value.some((s) => s.status === 'done')
  const pending = segments.value.filter((s) => s.status !== 'done').length
  if (!ready && pending > 0 && autoGenerate) {
    logger.info('lips::autoplay', 'autoplaying: generating the chapter first', {
      chapterId: chapterId.value,
      pending,
    })
    // Start playing as soon as the generation job ends.
    playWhenReady.value = true
    await startGeneration()
    return
  }
  if (ready) {
    logger.info('lips::autoplay', 'autoplaying the chapter', { chapterId: chapterId.value })
    playChapterFromStart()
  } else {
    // Nothing to play yet: stay on the chapter instead of chaining further.
    logger.info('lips::autoplay', 'autoplay stopped: chapter has no ready audio', {
      chapterId: chapterId.value,
      pending,
    })
    autoplayNotice.value = 'Autoplay stopped: this chapter has no audio yet.'
  }
}

async function load() {
  if (!isTauri()) {
    loading.value = false
    return
  }
  loading.value = true
  error.value = null
  try {
    chapter.value = await store.getChapter(chapterId.value)
    segments.value = await store.listSegments(chapterId.value)
    await loadSpots()
    if (chapter.value?.bookId) {
      volumes.value = await store.listVolumes(chapter.value.bookId)
      bookChapters.value = await store.listChapters(chapter.value.bookId)
      try {
        const book = await store.getBook(chapter.value.bookId)
        bookTitle.value = book?.title ?? ''
      } catch {
        bookTitle.value = ''
      }
    }
    generation.setSegments(segments.value)
    // Only derive the picker values from the data on first load; after that the
    // user's own choice in the picker must survive reloads and regeneration.
    if (!selectionTouched.value) syncSelectionFromSegments()
    syncActive()
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

/* ---- CRUD actions ---- */

function openEditChapter() {
  if (!chapter.value) return
  chapterForm.value = {
    title: chapter.value.title,
    text: chapter.value.rawText,
    volumeId: chapter.value.volumeId ?? volumes.value[0]?.id ?? null,
  }
  chapterDialogOpen.value = true
}

const chapterSplitPreview = computed(() => splitParagraphs(chapterForm.value.text))
const chapterTextChanged = computed(
  () => chapter.value !== null && chapterForm.value.text !== chapter.value.rawText,
)

async function submitEditChapter() {
  if (!chapter.value || chapterSaving.value || generation.running) return
  if (!chapterForm.value.title.trim() || splitParagraphs(chapterForm.value.text).length === 0) return
  chapterSaving.value = true
  error.value = null
  try {
    const wasChanged = chapterTextChanged.value
    await store.updateChapter(
      chapter.value.id,
      chapterForm.value.title.trim(),
      chapterForm.value.text,
      chapterForm.value.volumeId,
    )
    chapterDialogOpen.value = false
    if (wasChanged) {
      // Paragraphs and their audio were replaced on the backend; the old
      // resume spot no longer refers to anything playable.
      audioFiles.value = {}
      clearSpot(chapterId.value)
      for (const key of Object.keys(expanded)) delete expanded[key]
      if (player.chapterId === chapterId.value) player.clear()
    }
    await load()
    await cacheAudioPaths()
  } catch (e) {
    error.value = String(e)
  } finally {
    chapterSaving.value = false
  }
}

function startEditSegment(segment: Segment) {
  editingSegmentId.value = segment.id
  editText.value = segment.text
}

function cancelEditSegment() {
  editingSegmentId.value = null
  editText.value = ''
}

async function saveEditSegment(segment: Segment) {
  const text = editText.value.trim()
  if (!text || busySegment.value) return
  busySegment.value = true
  try {
    const updated = await store.updateSegment(segment.id, text)
    const at = segments.value.findIndex((s) => s.id === segment.id)
    if (at >= 0) segments.value[at] = updated
    delete audioFiles.value[segment.id]
    if (player.queue.some((t) => t.segmentId === segment.id)) player.clear()
    // The edited paragraph's audio is gone; keep a spot on it at position 0
    // so Resume lands exactly there once it is generated again.
    const spot = loadSpot(chapterId.value)
    if (spot && spot.segmentId === segment.id) {
      saveSpot(chapterId.value, { ...spot, positionMs: 0, updatedAt: Date.now() })
    }
    cancelEditSegment()
  } catch (e) {
    error.value = String(e)
  } finally {
    busySegment.value = false
  }
}

async function confirmDeleteSegment() {
  const segment = deletingSegment.value
  if (!segment || busySegment.value) return
  busySegment.value = true
  try {
    await store.deleteSegment(segment.id)
    // Keep the chapter's resume spot pointing at a real paragraph.
    const spot = loadSpot(chapterId.value)
    if (spot) {
      if (segment.id === spot.segmentId) {
        const next = segments.value.find((s) => s.idx === segment.idx + 1)
        if (next) {
          saveSpot(chapterId.value, {
            segmentId: next.id,
            idx: next.idx - 1,
            positionMs: 0,
            updatedAt: Date.now(),
          })
        } else {
          clearSpot(chapterId.value)
        }
      } else if (segment.idx < spot.idx) {
        saveSpot(chapterId.value, { ...spot, idx: spot.idx - 1, updatedAt: Date.now() })
      }
    }
    segments.value = segments.value.filter((s) => s.id !== segment.id)
    for (const s of segments.value) {
      if (s.idx > segment.idx) s.idx -= 1
    }
    delete audioFiles.value[segment.id]
    delete expanded[segment.id]
    if (editingSegmentId.value === segment.id) cancelEditSegment()
    if (player.queue.some((t) => t.segmentId === segment.id)) player.clear()
    generation.setSegments(segments.value)
    deletingSegment.value = null
  } catch (e) {
    error.value = String(e)
    deletingSegment.value = null
  } finally {
    busySegment.value = false
  }
}

async function submitAddSegment() {
  const text = addText.value.trim()
  if (!text || busySegment.value) return
  busySegment.value = true
  try {
    const created = await store.createSegment(chapterId.value, text)
    segments.value.push(created)
    generation.setSegments(segments.value)
    addText.value = ''
    addOpen.value = false
  } catch (e) {
    error.value = String(e)
  } finally {
    busySegment.value = false
  }
}

/**
 * Applies the picked engine/effort to every paragraph and starts generating
 * right away. The picker keeps the user's choice (no reload of the selection).
 */
async function applyOptionsToChapter() {
  if (generation.running || segments.value.length === 0) return
  applying.value = true
  error.value = null
  try {
    await call<number>('update_chapter_options', {
      chapterId: chapterId.value,
      engineId: selectedEngineId.value || null,
      voiceId: selectedVoiceId.value || null,
      effort: selectedEffort.value,
    })
    // Forget cached audio for paragraphs that are about to be re-rendered.
    // Their timings change, so the saved resume spot is no longer valid.
    audioFiles.value = {}
    clearSpot(chapterId.value)
    if (player.chapterId === chapterId.value) player.clear()
    for (const segment of segments.value) {
      segment.status = 'pending'
      segment.engineId = selectedEngineId.value || null
      segment.voiceId = selectedVoiceId.value || null
      segment.effort = selectedEffort.value
      segment.durationMs = null
      segment.audioPath = null
    }
    await startGeneration()
  } catch (e) {
    error.value = String(e)
  } finally {
    applying.value = false
  }
}

interface ExportResult {
  path: string
  bytes: number
  durationMs: number
  segments: number
}

/** Touch devices (Android/iOS) get a share sheet for exported files. */
const isMobile = typeof navigator !== 'undefined' && /Android|iPhone|iPad/i.test(navigator.userAgent)

/**
 * Hands exported files to the platform share sheet (Android) so they can be
 * saved or sent where the user wants. Silently skipped when sharing is not
 * available.
 */
async function shareExports(results: ExportResult[]) {
  const files = results.map((r) => r.path)
  if (files.length === 0) return
  try {
    const { shareFiles, canShareFiles } = await import('@/lib/share')
    if (await canShareFiles(files)) {
      await shareFiles(files, 'Lips audiobook export')
    }
  } catch {
    /* share is best effort; the files are already saved */
  }
}

async function dataDir(): Promise<string> {
  return call<string>('app_data_dir')
}

async function exportChapter(format: 'mp3' | 'wav') {
  if (exporting.value || !isTauri()) return
  exporting.value = format
  error.value = null
  exportResult.value = null
  nativeStartKeepAlive('Exporting audiobook…')
  try {
    const dir = await dataDir()
    const result = await call<ExportResult>('export_chapter_audio', {
      dataDir: dir,
      chapterId: chapterId.value,
      format,
    })
    exportResult.value = `Exported ${result.segments} paragraphs → ${result.path}`
    // Android: hand the exported file to the system share sheet / file picker.
    if (isMobile) {
      await shareExports([result])
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    exporting.value = null
    if (!player.playing) nativeStopKeepAlive()
  }
}

async function exportBook(format: 'mp3' | 'wav') {
  if (exporting.value || !bookId.value) return
  exporting.value = `book-${format}`
  error.value = null
  exportResult.value = null
  nativeStartKeepAlive('Exporting audiobook…')
  try {
    const dir = await dataDir()
    const results = await call<ExportResult[]>('export_book_audio', {
      dataDir: dir,
      bookId: bookId.value,
      format,
    })
    exportResult.value = `Exported ${results.length} chapter(s) → ${results[0]?.path.replace(/[\\/][^\\/]+$/, '') ?? ''}`
    // Android: hand the exported files to the system share sheet / file picker.
    if (isMobile && results.length > 0) {
      await shareExports(results)
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    exporting.value = null
    if (!player.playing) nativeStopKeepAlive()
  }
}

async function startGeneration() {
  if (generation.running) return
  error.value = null
  generation.setGenerationOptions(selectedEngineId.value, selectedEffort.value)
  await generation.start(chapterId.value, segments.value)
  await cacheAudioPaths()
  queueNextChapterIfNeeded()
}

/**
 * Queues the next chapter for background generation when the setting is on
 * and the next chapter still has paragraphs without audio.
 */
async function queueNextChapterIfNeeded() {
  const enabled = reading.settings.value.autoGenerateNextChapter === true
  const next = nextChapterAfter(bookChapters.value, chapterId.value)
  if (!enabled || !next) {
    queuedNextChapterId.value = null
    return
  }
  try {
    const nextSegments = await store.listSegments(next.id)
    const pending = nextSegments.filter(
      (s) => s.status === 'pending' || s.status === 'error' || s.status === 'queued' || s.status === 'generating' || s.status === 'skipped',
    ).length
    const done = nextSegments.filter((s) => s.status === 'done').length
    const should = shouldAutoGenerateNext({
      enabled,
      currentChapterId: chapterId.value,
      nextChapterId: next.id,
      nextPendingCount: pending,
      nextDoneCount: done,
      alreadyQueuedId: queuedNextChapterId.value,
    })
    if (should) {
      queuedNextChapterId.value = next.id
      logger.info('lips::autoplay', 'next chapter queued for auto generation', {
        current: chapterId.value,
        next: next.id,
        pending,
        done,
      })
    }
  } catch (e) {
    logger.warn('lips::autoplay', 'failed to inspect next chapter', { error: String(e) })
  }
}

/**
 * Auto generate next chapter: when the current chapter job finishes and a
 * next chapter was queued, start generating it in the background (the
 * generation notification shows its progress). It never goes further than one
 * chapter ahead.
 */
async function runQueuedNextChapter() {
  const nextId = queuedNextChapterId.value
  if (!nextId) return
  queuedNextChapterId.value = null
  if (generation.running) return
  try {
    const nextSegments = await store.listSegments(nextId)
    const pending = nextSegments.filter((s) => s.status !== 'done').length
    if (pending === 0) return
    logger.notice('lips::autoplay', 'starting auto generation of the next chapter', {
      chapterId: nextId,
      pending,
    })
    generation.setGenerationOptions(selectedEngineId.value, selectedEffort.value)
    await generation.start(nextId, nextSegments)
  } catch (e) {
    logger.warn('lips::autoplay', 'auto generation of the next chapter failed', {
      chapterId: nextId,
      error: String(e),
    })
  }
}

watch(
  () => generation.jobFinished,
  () => {
    const finishedChapter = generation.lastFinishedChapterId
    if (finishedChapter !== chapterId.value) return
    // 1. Autoplay: if the chapter was opened by autoplay and had to be
    //    generated first, play it now.
    if (playWhenReady.value) {
      playWhenReady.value = false
      void cacheAudioPaths().then(() => {
        if (segments.value.some((s) => s.status === 'done')) {
          logger.info('lips::autoplay', 'generation finished, starting playback', {
            chapterId: chapterId.value,
          })
          playChapterFromStart()
        }
      })
    }
    // 2. Auto generate next chapter (queued when this one started).
    void runQueuedNextChapter()
  },
)

/**
 * Autoplay next chapter: when the queue ended (all ready paragraphs of this
 * chapter were played) and the setting is on, open the next chapter and
 * start it (generating first when auto generation is on and audio is missing).
 */
function evaluateAutoplay() {
  const next = nextChapterAfter(bookChapters.value, chapterId.value)
  const should = shouldAutoplayNext({
    enabled: reading.settings.value.autoplayNextChapter === true,
    nextChapterId: next?.id ?? null,
    endedWaitingForNext: player.endedWaitingForNext,
    generationRunning: generation.running,
    currentChapterId: chapterId.value,
  })
  if (!should || !next) return
  logger.notice('lips::autoplay', 'moving to the next chapter', {
    from: chapterId.value,
    to: next.id,
    title: next.title,
  })
  autoplayNotice.value = `Continuing to ${next.title}…`
  player.endedWaitingForNext = false
  void router.push({ name: 'chapter', params: { id: next.id }, query: { autoplay: '1' } })
}

watch(
  () => [player.endedWaitingForNext, generation.running, generation.jobFinished] as const,
  () => evaluateAutoplay(),
)

async function stopGeneration() {
  await generation.stop()
}

async function retrySegment(segmentId: string) {
  await generation.retry(segmentId)
  await cacheAudioPaths()
}

async function regenerateSegment(segment: Segment) {
  if (generation.running) return
  try {
    await call<void>('update_segment_options', {
      segmentId: segment.id,
      engineId: selectedEngineId.value || null,
      voiceId: selectedVoiceId.value || null,
      effort: selectedEffort.value,
    })
    await generation.retry(segment.id)
    await cacheAudioPaths()
    // A re-rendered paragraph has new timings; restarting it at 0 keeps the
    // spot valid instead of pointing into the middle of different audio.
    const spot = loadSpot(chapterId.value)
    if (spot && spot.segmentId === segment.id) {
      saveSpot(chapterId.value, { ...spot, positionMs: 0, updatedAt: Date.now() })
    }
  } catch (e) {
    error.value = String(e)
  }
}

async function setSegmentEffort(segment: Segment, effort: SegmentEffort) {
  if (generation.running) return
  try {
    await call<void>('update_segment_options', {
      segmentId: segment.id,
      engineId: segment.engineId ?? (selectedEngineId.value || null),
      voiceId: segment.voiceId ?? null,
      effort,
    })
    segment.effort = effort
    segment.status = 'pending'
  } catch (e) {
    error.value = String(e)
  }
}

/** Overrides the voice of one paragraph (its audio must be made again). */
async function setSegmentVoice(segment: Segment, voiceId: string) {
  if (generation.running || !voiceId) return
  try {
    await call<void>('update_segment_options', {
      segmentId: segment.id,
      engineId: segment.engineId ?? (selectedEngineId.value || null),
      voiceId,
      effort: null,
    })
    segment.voiceId = voiceId
    segment.status = 'pending'
    logger.info('lips::tts', 'paragraph voice changed', {
      segmentId: segment.id,
      voiceId,
    })
  } catch (e) {
    error.value = String(e)
  }
}

async function skipSegment(segmentId: string) {
  await generation.skip(segmentId)
}

async function cacheAudioPaths() {
  if (!isTauri()) return
  const done = segments.value.filter((s) => s.status === 'done')
  for (const segment of done) {
    if (audioFiles.value[segment.id]) continue
    try {
      const path = await call<string | null>('segment_audio_path', { segmentId: segment.id })
      if (path) audioFiles.value[segment.id] = path
    } catch {
      /* ignore individual failures */
    }
  }
}

/**
 * Starting playback behind the saved spot (or replaying the spot paragraph
 * from its beginning) is destructive: it needs the two-step confirmation
 * instead of happening on a single tap.
 */
type PendingRestart =
  | { kind: 'chapter' }
  | { kind: 'segment'; segment: Segment }

const pendingRestart = ref<PendingRestart | null>(null)

function startSegmentPlayback(segment: Segment) {
  void cacheAudioPaths().then(() => {
    const file = audioFiles.value[segment.id]
    if (!file) return
    player.fromSegments(segments.value, audioFiles.value)
    const index = player.queue.findIndex((t) => t.segmentId === segment.id)
    if (index >= 0) {
      player.playAt(index)
      expanded[segment.id] = true
    }
  })
}

function playSegment(segment: Segment) {
  const spot = loadSpot(chapterId.value)
  if (wouldRestart(spot, segment.idx, segment.id)) {
    pendingRestart.value = { kind: 'segment', segment }
    return
  }
  startSegmentPlayback(segment)
}

/** Plays the whole chapter from the first ready paragraph. */
function playChapterFromStart() {
  player.fromSegments(segments.value, audioFiles.value, 0)
  if (player.queue.length > 0) player.playAt(0)
}

/** Resumes this chapter at its saved spot. Used by the Resume button. */
async function resumeChapter() {
  const spot = loadSpot(chapterId.value)
  if (!spot) {
    playChapterFromStart()
    return
  }
  // Restore the listening speed before playback starts: the current speed,
  // else the speed remembered with this chapter's spot, else the saved one.
  if (spot.speed && Math.abs(spot.speed - player.speed) > 0.001 && Math.abs(spot.speed - 1) > 0.001) {
    player.setSpeed(spot.speed)
  }
  await cacheAudioPaths()
  if (player.chapterId !== chapterId.value || !player.queue.some((t) => t.segmentId === spot.segmentId)) {
    player.fromSegments(segments.value, audioFiles.value, 0)
  }
  const track = player.queue.find((t) => t.segmentId === spot.segmentId)
  if (!track) {
    // The remembered paragraph is gone (regenerated or deleted): the spot is
    // unusable, so starting over loses nothing.
    clearSpot(chapterId.value)
    playChapterFromStart()
    return
  }
  logger.info('lips::player', 'resume chapter', {
    chapterId: chapterId.value,
    segmentId: spot.segmentId,
    positionMs: spot.positionMs,
    speed: player.speed,
    native: player.nativeMode,
  })
  player.playAtPosition(track, (spot.positionMs ?? 0) / 1000)
}

/**
 * Main header button: Resume when this chapter has a saved spot, Play
 * chapter only when it was never played.
 */
function onPlayChapterButton() {
  if (loadSpot(chapterId.value)) {
    void resumeChapter()
  } else {
    playChapterFromStart()
  }
}

function requestRestartChapter() {
  pendingRestart.value = { kind: 'chapter' }
}

function confirmRestart() {
  const pending = pendingRestart.value
  pendingRestart.value = null
  if (!pending) return
  clearSpot(chapterId.value)
  if (pending.kind === 'chapter') {
    playChapterFromStart()
  } else {
    startSegmentPlayback(pending.segment)
  }
}

function cancelRestart() {
  pendingRestart.value = null
}

/**
 * Last played paragraph per chapter: see `@/lib/spots`. Each chapter keeps
 * its own spot so reopening it can offer Resume instead of starting over.
 */

/** Resumes the last position of this chapter (never interrupts other audio). */
async function maybeResume() {
  if (!isTauri()) return
  const raw = sessionStorage.getItem('lips:resume')
  const spot = loadSpot(chapterId.value)
  if (!player.current && spot) {
    await cacheAudioPaths()
    const seg = segments.value.find((s) => s.id === spot.segmentId && s.status === 'done')
    const track = player.queue.find((t) => t.segmentId === spot.segmentId)
    if (seg && track) {
      player.playAtPosition(track, (spot.positionMs ?? 0) / 1000)
      sessionStorage.removeItem('lips:resume')
      return
    }
  }
  // Fall back to the DB resume state written by PlaybackPersistence.
  if (raw && !player.current) {
    try {
      const saved = JSON.parse(raw) as { chapterId: string | null; segmentId: string | null; positionMs: number }
      if (saved.chapterId === chapterId.value && saved.segmentId) {
        await cacheAudioPaths()
        const seg = segments.value.find((s) => s.id === saved.segmentId && s.status === 'done')
        const track = player.queue.find((t) => t.segmentId === saved.segmentId)
        if (seg && track) {
          player.playAtPosition(track, (saved.positionMs ?? 0) / 1000)
          sessionStorage.removeItem('lips:resume')
          return
        }
      }
    } catch {
      /* ignore malformed state */
    }
  }
  if (!player.current) sessionStorage.removeItem('lips:resume')
}

/** Scrolls to the remembered paragraph of this chapter on open. */
function scrollToSpot() {
  const spot = loadSpot(chapterId.value)
  if (!spot?.segmentId) return
  const el =
    cardEls.get(spot.segmentId) ??
    listEl.value?.querySelector<HTMLElement>(`[data-segment-id="${spot.segmentId}"]`)
  if (!el) return
  scrollElementCenter(el, false)
}

/** Saves where this chapter was last played (called continuously while playing). */
function persistSpot() {
  const track = player.current
  // Without a playing track the store's position is stale (often 0): writing it
  // would erase the saved spot, e.g. on app close before anything was played.
  if (!track || !player.playing) return
  saveSpot(track.chapterId, {
    segmentId: track.segmentId,
    idx: track.idx,
    positionMs: Math.round(player.currentTime * 1000),
    speed: player.speed,
    updatedAt: Date.now(),
  })
}

/** Last played paragraph of this chapter, for the "continue" marker. */
const savedSpot = computed<ChapterSpot | null>(() => {
  void player.current
  void player.currentTime
  return loadSpot(chapterId.value)
})

let spotTimer: number | null = null

/**
 * Paragraphs already played in this chapter (everything before the saved
 * spot). They are rendered dimmed instead of badged.
 */
const playedSegmentIds = computed<Set<string>>(() => {
  const spot = savedSpot.value
  const ids = new Set<string>()
  if (!spot) return ids
  for (const segment of segments.value) {
    if (segment.idx < spot.idx) ids.add(segment.id)
  }
  return ids
})

const isPlayed = (segment: Segment) => playedSegmentIds.value.has(segment.id)

const isGeneratingSegment = (segment: Segment) => generation.currentSegmentId === segment.id
const isPlayingSegment = (segment: Segment) => player.current?.segmentId === segment.id && player.playing

/**
 * Karaoke highlight. With real word timings (segment.words) the exact word
 * lights up; without them the highlight sweeps the paragraph by character
 * share of the elapsed time, so it still tracks the voice.
 */
const wordTokens = (segment: Segment): string[] => segment.text.split(/(\s+)/)

function karaokeClass(segment: Segment, tokenIndex: number): string {
  if (tokenIndex % 2 === 1) return '' // whitespace token
  const tokens = wordTokens(segment)
  if (segment.words && segment.words.length > 0) {
    const wordIndex = Math.floor(tokenIndex / 2)
    const timing = segment.words[Math.min(wordIndex, segment.words.length - 1)]
    if (!timing) return ''
    const now = player.currentTime * 1000
    if (now >= timing.endMs) return 'karaoke-spoken'
    if (now >= timing.startMs) return 'karaoke-active'
    return ''
  }
  // Character-share fallback.
  const durationMs = player.duration > 0 ? player.duration * 1000 : (segment.durationMs ?? 0)
  if (durationMs <= 0) return ''
  const now = (player.currentTime * 1000) / durationMs
  const totalChars = tokens.reduce((sum, t, i) => (i % 2 === 0 ? sum + t.length : sum), 0)
  let before = 0
  for (let i = 0; i < tokenIndex; i += 1) if (i % 2 === 0) before += tokens[i]!.length
  const share = before / Math.max(1, totalChars)
  const end = (before + tokens[tokenIndex]!.length) / Math.max(1, totalChars)
  if (now >= end) return 'karaoke-spoken'
  if (now >= share) return 'karaoke-active'
  return ''
}
/** Expanded when playing or manually toggled. */
const isExpanded = (segment: Segment) => isPlayingSegment(segment) || !!expanded[segment.id]

function toggleExpanded(segment: Segment) {
  expanded[segment.id] = !expanded[segment.id]
}

onMounted(async () => {
  await Promise.all([load(), engines.loadAll()])
  await cacheAudioPaths()
  // Only build the chapter queue when nothing is playing, so opening this
  // page never interrupts audio from another chapter.
  if (!player.current) {
    player.fromSegments(segments.value, audioFiles.value, 0)
  }
  await maybeResume()
  await handleChapterQuery()
  await nextTick()
  if (!player.current) scrollToSpot()
  // Remember the spot of this chapter while it plays.
  spotTimer = window.setInterval(persistSpot, 2000)
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('beforeunload', persistSpot)
  // The real scroller is <main> in App.vue; wheel/touch are direct user
  // intent signals that programmatic scrolling never produces.
  scrollerEl = findScroller()
  scrollerEl?.addEventListener('scroll', onUserScroll, { passive: true })
  window.addEventListener('wheel', onUserScroll, { passive: true })
  window.addEventListener('touchmove', onUserScroll, { passive: true })
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('beforeunload', persistSpot)
  scrollerEl?.removeEventListener('scroll', onUserScroll)
  window.removeEventListener('wheel', onUserScroll)
  window.removeEventListener('touchmove', onUserScroll)
  scrollerEl = null
  if (scrollTimer) window.clearTimeout(scrollTimer)
  if (spotTimer) window.clearInterval(spotTimer)
  persistSpot()
  void releaseStayAwake()
})
watch(chapterId, async () => {
  audioFiles.value = {}
  for (const key of Object.keys(expanded)) delete expanded[key]
  resetSelectionSync()
  // A chapter change must never inherit the "queue ended" flag of the
  // previous chapter: that used to chain into the next chapters without
  // playing anything.
  player.endedWaitingForNext = false
  await load()
  await cacheAudioPaths()
  if (!player.current) {
    player.fromSegments(segments.value, audioFiles.value, 0)
  }
  await handleChapterQuery()
  await nextTick()
  if (!player.current) scrollToSpot()
})
watch(
  () => segments.value.map((s) => `${s.id}:${s.status}`).join(','),
  () => {
    // A re-rendered paragraph gets a new file at the same path; drop the
    // cached entries so the next play resolves and loads the fresh audio.
    for (const segment of segments.value) {
      if (segment.status !== 'done') delete audioFiles.value[segment.id]
    }
    void cacheAudioPaths()
  },
)
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <button
      class="press mb-5 flex items-center gap-2 text-sm font-medium text-text-muted hover:text-text"
      @click="chapter ? router.push(`/book/${chapter.bookId}`) : router.push('/')"
    >
      <ArrowLeft :size="16" /> Back
    </button>

    <header class="flex flex-wrap items-start justify-between gap-4">
      <div class="min-w-0">
        <div class="eyebrow">Chapter</div>
        <RunningText
          tag="h1"
          :text="chapter?.title || 'Chapter'"
          class="font-display mt-1 text-3xl font-semibold md:text-4xl"
        />
        <nav class="mt-1.5 flex flex-wrap items-center gap-1 text-xs text-text-muted" aria-label="Breadcrumb">
          <button
            class="press rounded-full px-1.5 py-0.5 hover:bg-surface-2 hover:text-text"
            :class="active?.bookId === chapter?.bookId ? 'font-semibold text-marmalade-700 dark:text-marmalade-300' : ''"
            @click="chapter ? router.push(`/book/${chapter.bookId}`) : router.push('/')"
          >
            {{ bookTitle || 'Novel' }}
          </button>
          <span aria-hidden="true">/</span>
          <button
            v-if="chapter?.bookId"
            class="press rounded-full px-1.5 py-0.5 hover:bg-surface-2 hover:text-text"
            :class="active?.volumeId === chapter?.volumeId && chapter?.volumeId ? 'font-semibold text-marmalade-700 dark:text-marmalade-300' : ''"
            @click="router.push(`/book/${chapter?.bookId}`)"
          >
            {{ activeVolume ? `Volume ${activeVolume.idx + 1}` : 'No volume' }}
          </button>
          <span aria-hidden="true">/</span>
          <span class="truncate rounded-full px-1.5 py-0.5 font-semibold text-marmalade-700 dark:text-marmalade-300">
            Chapter {{ chapter ? chapter.idx + 1 : '' }}
          </span>
        </nav>
        <div class="mt-2 flex flex-wrap items-center gap-1.5 text-xs text-text-muted">
          <span class="chip chip-muted">{{ formatCount(segments.length, 'paragraph') }}</span>
          <span class="chip chip-success">{{ doneCount }} ready</span>
          <span v-if="errorCount" class="chip chip-danger">{{ errorCount }} failed</span>
          <span v-if="totalDuration" class="chip chip-muted">{{ formatDuration(totalDuration) }} of audio</span>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <button
          v-if="doneCount > 0"
          class="btn-ghost press"
          :title="savedSpot ? 'Pick up this chapter where you stopped' : 'Play the chapter from the first paragraph that has audio'"
          @click="onPlayChapterButton"
        >
          <Play :size="15" /> {{ savedSpot ? 'Continue chapter' : 'Play chapter' }}
        </button>
        <button
          v-if="savedSpot && doneCount > 0"
          class="press flex items-center gap-1.5 rounded-full bg-danger/10 px-3.5 py-2 text-xs font-semibold text-danger hover:bg-danger/20"
          title="Start this chapter again from the first paragraph"
          @click="requestRestartChapter"
        >
          <RotateCcw :size="13" /> Restart
        </button>
        <button
          class="btn-ghost press"
          title="Edit the chapter title, volume and text"
          :disabled="generation.running"
          @click="openEditChapter"
        >
          <Pencil :size="15" /> Edit chapter
        </button>
        <button v-if="generation.running" class="press flex items-center gap-2 rounded-full bg-danger/15 px-4 py-2.5 text-sm font-semibold text-danger" @click="stopGeneration">
          <Square :size="14" /> Stop
        </button>
        <div class="group relative">
          <button class="btn-primary press" :disabled="!canGenerate" @click="startGeneration()">
            <Loader2 v-if="generation.running" :size="17" class="animate-spin" />
            <Pause v-else-if="allDone" :size="17" />
            <Play v-else :size="17" />
            {{
              generation.running
                ? 'Making audio…'
                : allDone
                  ? 'All done'
                  : doneCount > 0
                    ? `Continue (${pendingCount} left)`
                    : 'Make chapter audio'
            }}
          </button>
          <span
            v-if="!engines.hasEngine"
            class="pointer-events-none absolute right-0 top-full z-10 mt-2 whitespace-nowrap rounded-lg bg-text px-2.5 py-1.5 text-xs font-medium text-bg opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
          >
            Install a voice in Engines first
          </span>
        </div>
      </div>
    </header>

    <!-- Engine & effort picker for the chapter -->
    <section class="card mt-5 flex flex-wrap items-end gap-3 p-3.5">
      <label class="min-w-0 flex-1 basis-52 text-xs">
        <span class="mb-1 flex items-center gap-1.5 font-semibold text-text-muted">
          <Mic :size="12" /> Voice engine
        </span>
        <select
          :value="selectedEngineId"
          class="field !py-2"
          :disabled="generation.running || engines.installed.length === 0"
          @change="chooseEngine(($event.target as HTMLSelectElement).value)"
        >
          <option v-if="engines.installed.length === 0" value="">No engine installed</option>
          <option v-for="engine in engines.installed" :key="engine.id" :value="engine.id">
            {{ engine.name }}
          </option>
        </select>
      </label>

      <label v-if="chapterVoices.length > 1" class="min-w-0 flex-1 basis-44 text-xs">
        <span class="mb-1 flex items-center gap-1.5 font-semibold text-text-muted">
          <AudioLines :size="12" /> Voice
        </span>
        <select
          :value="selectedVoiceId"
          class="field !py-2"
          :disabled="generation.running"
          @change="chooseVoice(($event.target as HTMLSelectElement).value)"
        >
          <option v-for="voice in chapterVoices" :key="voice.id" :value="voice.id" :disabled="!voice.isAvailable">
            {{ voice.name }}{{ voice.isAvailable ? '' : ' (missing)' }}
          </option>
        </select>
      </label>

      <div class="text-xs">
        <span class="mb-1 block font-semibold text-text-muted">Effort</span>
        <div class="flex rounded-full bg-surface-2 p-0.5" role="radiogroup" aria-label="Generation effort">
          <button
            v-for="e in EFFORTS"
            :key="e.value"
            role="radio"
            :aria-checked="selectedEffort === e.value"
            :title="e.hint"
            class="press rounded-full px-3 py-1.5 font-semibold"
            :class="
              selectedEffort === e.value
                ? 'bg-marmalade text-accent-contrast'
                : 'text-text-muted hover:text-text'
            "
            :disabled="generation.running"
            @click="chooseEffort(e.value)"
          >
            {{ e.label }}
          </button>
        </div>
      </div>

      <div class="flex items-center gap-1.5">
        <button
          class="press flex items-center gap-1.5 rounded-full bg-surface-2 px-3.5 py-2 text-xs font-semibold text-text hover:bg-marmalade/15"
          title="Save this chapter as one MP3 file"
          @click="exportChapter('mp3')"
        >
          <FileDown :size="13" /> Export MP3
        </button>
        <button
          class="press flex items-center gap-1.5 rounded-full bg-surface-2 px-3.5 py-2 text-xs font-semibold text-text hover:bg-marmalade/15"
          title="Save this chapter as one WAV file"
          @click="exportChapter('wav')"
        >
          <FileDown :size="13" /> WAV
        </button>
        <button
          v-if="bookId"
          class="press flex items-center gap-1.5 rounded-full bg-surface-2 px-3.5 py-2 text-xs font-semibold text-text hover:bg-marmalade/15"
          title="Export every chapter of this book that has audio"
          @click="exportBook('mp3')"
        >
          <Library :size="13" /> Whole book
        </button>
      </div>

      <button
        v-if="hasStaleAudio"
        class="press flex items-center gap-1.5 rounded-full bg-danger/10 px-3.5 py-2 text-xs font-semibold text-danger hover:bg-danger/20 disabled:opacity-50"
        :disabled="generation.running || applying"
        title="Use this engine and effort for every paragraph, then make the audio again"
        @click="applyOptionsToChapter"
      >
        <RefreshCw :size="13" :class="applying ? 'animate-spin' : ''" />
        Apply to all &amp; remake
      </button>

      <!-- Description always sits on its own row below the controls -->
      <p class="w-full border-t border-border pt-2.5 text-[11px] text-text-muted">
        Engine <span class="font-medium text-text">{{ currentEngineName }}</span>
        · voice <span class="font-medium text-text">{{ currentVoiceName }}</span>
        · effort <span class="font-medium text-text">{{ selectedEffort }}</span>.
        <template v-if="hasStaleAudio">
          Some paragraphs used different settings.
        </template>
      </p>
    </section>

    <div class="mt-4 flex items-center gap-3 text-xs text-text-muted">
      <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-2">
        <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${percentDone}%` }" />
      </div>
      <span class="tabular-nums">{{ progressLabel }} · {{ percentDone }}%</span>
    </div>

    <!-- Floating buttons: scroll to top + follow, always reachable -->
    <div class="fixed bottom-36 right-4 z-20 flex flex-col gap-2 md:bottom-24 md:right-6">
      <button
        class="press flex h-11 w-11 items-center justify-center rounded-full border border-border bg-surface text-text-muted shadow-lg hover:text-text"
        title="Scroll to the top"
        aria-label="Scroll to top"
        @click="scrollToTop"
      >
        <ArrowUp :size="18" :stroke-width="2" />
      </button>
      <button
        class="press flex h-11 w-11 items-center justify-center rounded-full shadow-lg"
        :class="
          followEnabled
            ? 'bg-marmalade text-accent-contrast'
            : 'bg-surface text-text-muted border border-border hover:text-text'
        "
        :aria-pressed="followEnabled"
        title="Keep the page scrolled to the paragraph being read"
        aria-label="Toggle follow"
        @click="toggleFollow"
      >
        <Crosshair :size="18" :stroke-width="2" />
      </button>
      <button
        class="press flex h-11 w-11 items-center justify-center rounded-full shadow-lg"
        :class="
          stayAwakeEnabled
            ? 'bg-marmalade text-accent-contrast'
            : 'bg-surface text-text-muted border border-border hover:text-text'
        "
        :aria-pressed="stayAwakeEnabled"
        :title="stayAwakeEnabled ? 'Screen stays on while reading. Tap to allow it to sleep again.' : 'Keep the screen on while reading'"
        aria-label="Toggle stay awake"
        @click="toggleStayAwake"
      >
        <Sun v-if="stayAwakeEnabled" :size="18" :stroke-width="2" />
        <Moon v-else :size="18" :stroke-width="2" />
      </button>
    </div>

    <div
      v-if="autoplayNotice"
      class="mt-4 rounded-2xl border border-marmalade/50 bg-marmalade/10 p-3 text-sm"
    >
      {{ autoplayNotice }}
    </div>

    <div
      v-if="exportResult"
      class="mt-4 rounded-2xl border border-success/40 bg-success/10 p-3 text-sm text-success"
    >
      {{ exportResult }}
    </div>

    <div
      v-if="generation.lastError"
      class="mt-4 rounded-2xl border border-danger/40 bg-danger/10 p-3 text-sm text-danger"
    >
      {{ generation.lastError }}
    </div>

    <div v-if="loading" class="mt-8 text-sm text-text-muted">Splitting the text into paragraphs…</div>
    <div v-else-if="error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ error }}
    </div>
    <div
      v-else-if="segments.length === 0"
      class="mt-10 rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center text-sm text-text-muted"
    >
      This chapter has no paragraphs yet.
    </div>

    <ol v-else ref="listEl" class="mt-6 flex flex-col gap-2.5">
      <li
        v-for="segment in segments"
        :key="segment.id"
        :data-segment-id="segment.id"
        :ref="(el) => setCardEl(segment.id, el)"
        class="card card-stretch p-3.5"
        :class="[
          isExpanded(segment) ? 'is-expanded' : '',
          isPlayingSegment(segment)
            ? '!border-marmalade bg-marmalade/5'
            : isGeneratingSegment(segment)
              ? '!border-marmalade/60'
              : '',
        ]"
      >
        <div class="flex items-start gap-3">
          <span class="mt-0.5 w-7 shrink-0 text-center font-mono text-xs font-bold text-text-muted">
            {{ segment.idx + 1 }}
          </span>
          <div class="min-w-0 flex-1">
            <!-- Paragraph text: collapsed to 2 lines, expands when playing or tapped -->
            <button
              class="block w-full text-left"
              :aria-expanded="isExpanded(segment)"
              title="Tap to show more or less"
              @click="toggleExpanded(segment)"
            >
              <div class="text-collapse" :class="isExpanded(segment) ? 'text-collapse-open' : 'text-collapse-closed'">
                <p
                  v-if="isPlayingSegment(segment)"
                  class="text-sm leading-relaxed break-words"
                >
                  <span
                    v-for="(word, wi) in segment.text.split(/(\s+)/)"
                    :key="wi"
                    class="karaoke-word"
                    :class="karaokeClass(segment, wi)"
                  >{{ word }}</span>
                </p>
                <p
                  v-else
                  class="text-sm leading-relaxed break-words"
                  :class="isPlayed(segment) ? 'opacity-45' : ''"
                >
                  {{ segment.text }}
                </p>
              </div>
              <span
                v-if="!isExpanded(segment) && segment.text.length > 110"
                class="mt-0.5 inline-flex items-center gap-1 text-[11px] font-semibold text-marmalade-700 dark:text-marmalade-300"
              >
                Show full paragraph <ChevronDown :size="12" />
              </span>
            </button>

            <div class="mt-2 flex flex-wrap items-center gap-1.5 text-xs text-text-muted">
              <span class="chip" :class="STATUS_STYLES[segment.status]?.chip ?? STATUS_STYLES.pending.chip">
                <component
                  :is="statusIcon(segment.status)"
                  :size="12"
                  :class="segment.status === 'generating' ? 'animate-spin' : ''"
                />
                {{ STATUS_STYLES[segment.status]?.label ?? segment.status }}
              </span>
              <span v-if="segment.durationMs" class="chip chip-muted tabular-nums">
                <Clock3 :size="11" /> {{ formatDuration(segment.durationMs) }}
              </span>
              <span v-if="segment.status === 'done' && segment.engineId" class="chip chip-muted">
                {{ engineName(segment.engineId) }}
              </span>
              <span v-if="segment.status === 'done' && segment.voiceId" class="chip chip-muted">
                {{ voiceName(segment.voiceId) }}
              </span>
              <span v-if="segment.status === 'done'" class="chip chip-muted capitalize">
                {{ segment.effort }}
              </span>
              <span v-if="segment.speed !== 1" class="chip chip-muted">{{ segment.speed }}×</span>
              <span v-if="segment.errorMsg" class="truncate text-danger">{{ segment.errorMsg }}</span>
            </div>

            <!-- Per-segment controls when expanded -->
            <div v-if="isExpanded(segment)" class="mt-2.5 flex flex-wrap items-center gap-1.5 border-t border-border pt-2.5">
              <span class="text-[11px] font-semibold text-text-muted">Effort for this paragraph:</span>
              <button
                v-for="e in EFFORTS"
                :key="e.value"
                class="press rounded-full px-2.5 py-1 text-[11px] font-semibold"
                :class="
                  segment.effort === e.value
                    ? 'bg-marmalade text-accent-contrast'
                    : 'bg-surface-2 text-text-muted hover:text-text'
                "
                :disabled="generation.running"
                @click="setSegmentEffort(segment, e.value)"
              >
                {{ e.label }}
              </button>
              <label
                v-if="chapterVoices.length > 1"
                class="flex items-center gap-1.5 text-[11px] font-semibold text-text-muted"
              >
                Voice:
                <select
                  class="rounded-full bg-surface-2 px-2 py-1 text-[11px] font-semibold text-text"
                  :value="segmentVoice(segment) || selectedVoiceId"
                  :disabled="generation.running"
                  @change="setSegmentVoice(segment, ($event.target as HTMLSelectElement).value)"
                >
                  <option v-for="voice in chapterVoices" :key="voice.id" :value="voice.id">
                    {{ voice.name }}
                  </option>
                </select>
              </label>
              <button
                v-if="segment.status === 'done'"
                class="press ml-auto flex items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-[11px] font-semibold text-text hover:bg-marmalade/15 disabled:opacity-40"
                :disabled="generation.running"
                title="Make this paragraph's audio again with the chapter's engine and effort"
                @click="regenerateSegment(segment)"
              >
                <RefreshCw :size="11" /> Remake
              </button>
              <button
                class="press flex items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-[11px] font-semibold text-text hover:bg-marmalade/15 disabled:opacity-40"
                :disabled="generation.running"
                title="Edit this paragraph's text (its audio will be deleted)"
                @click="startEditSegment(segment)"
              >
                <Pencil :size="11" /> Edit
              </button>
              <button
                class="press flex items-center gap-1 rounded-full bg-danger/10 px-2.5 py-1 text-[11px] font-semibold text-danger hover:bg-danger/20 disabled:opacity-40"
                :disabled="generation.running"
                title="Delete this paragraph"
                @click="deletingSegment = segment"
              >
                <Trash2 :size="11" /> Delete
              </button>
              <button
                class="press flex items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-semibold text-text-muted hover:bg-surface-2"
                @click="toggleExpanded(segment)"
              >
                Collapse <ChevronUp :size="11" />
              </button>
            </div>

            <!-- Inline paragraph editor -->
            <div v-if="editingSegmentId === segment.id" class="mt-2.5 border-t border-border pt-2.5">
              <textarea
                v-model="editText"
                rows="4"
                class="field resize-y text-sm leading-relaxed"
                aria-label="Paragraph text"
              />
              <p class="mt-1 text-[11px] text-text-muted">Saving deletes this paragraph's current audio, so it has to be made again.</p>
              <div class="mt-2 flex items-center justify-end gap-1.5">
                <button class="btn-ghost press !bg-transparent !py-1.5 !text-xs" :disabled="busySegment" @click="cancelEditSegment">
                  Cancel
                </button>
                <button class="btn-primary press !px-3.5 !py-1.5 !text-xs" :disabled="busySegment || !editText.trim()" @click="saveEditSegment(segment)">
                  {{ busySegment ? 'Saving…' : 'Save paragraph' }}
                </button>
              </div>
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-1">
            <button
              v-if="segment.status === 'done'"
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-700 hover:bg-marmalade/25 dark:text-marmalade-300"
              title="Play paragraph"
              @click="playSegment(segment)"
            >
              <Play :size="13" />
            </button>
            <button
              v-if="segment.status === 'error'"
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
              :disabled="generation.running"
              :title="generation.running ? 'Stop the chapter job before retrying' : 'Retry paragraph'"
              @click="retrySegment(segment.id)"
            >
              <RotateCcw :size="13" />
            </button>
            <button
              v-if="(segment.status === 'pending' || segment.status === 'error') && generation.running"
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:bg-surface-2/80"
              title="Skip this paragraph"
              @click="skipSegment(segment.id)"
            >
              <FastForward :size="13" />
            </button>
          </div>
        </div>
      </li>
    </ol>

    <!-- Add a paragraph at the end of the chapter -->
    <div v-if="segments.length > 0" class="mt-4">
      <button
        v-if="!addOpen"
        class="btn-ghost press !py-2 !text-xs"
        :disabled="generation.running"
        @click="addOpen = true"
      >
        <Plus :size="13" /> Add a paragraph
      </button>
      <div v-else class="card p-3.5">
        <label class="block text-sm">
          <span class="mb-1 block font-medium">New paragraph</span>
          <textarea
            v-model="addText"
            rows="4"
            class="field resize-y text-sm leading-relaxed"
            placeholder="Type or paste the paragraph text…"
            autofocus
          />
        </label>
        <div class="mt-2 flex items-center justify-end gap-1.5">
          <button class="btn-ghost press !bg-transparent !py-1.5 !text-xs" :disabled="busySegment" @click="addOpen = false; addText = ''">
            Cancel
          </button>
          <button class="btn-primary press !px-3.5 !py-1.5 !text-xs" :disabled="busySegment || !addText.trim()" @click="submitAddSegment">
            {{ busySegment ? 'Adding…' : 'Add paragraph' }}
          </button>
        </div>
      </div>
    </div>

    <div v-if="segments.length > 0" class="mt-6 flex items-center gap-2 text-xs text-text-muted">
      <AudioLines :size="14" /> Each paragraph is saved as its own WAV file, so you can stop any time and continue later.
    </div>
  </div>

  <!-- Edit chapter dialog -->
  <Teleport to="body">
    <div v-if="chapterDialogOpen" class="sheet-backdrop" @click.self="chapterDialogOpen = false">
      <div class="sheet">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="font-display text-xl font-semibold">Edit chapter</h2>
            <p class="mt-0.5 text-xs text-text-muted">
              If you change the text, it is split into new paragraphs and the current audio is deleted.
            </p>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="chapterDialogOpen = false">
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div class="grid gap-3 sm:grid-cols-2">
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Chapter title</span>
              <input v-model="chapterForm.title" class="field" />
            </label>
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Volume</span>
              <select v-model="chapterForm.volumeId" class="field">
                <option v-for="volume in volumes" :key="volume.id" :value="volume.id">
                  {{ volume.title }}
                </option>
              </select>
            </label>
          </div>

          <label class="block text-sm">
            <span class="mb-1 block font-medium">Chapter text</span>
            <textarea
              v-model="chapterForm.text"
              rows="10"
              class="field resize-y font-mono text-[13px] leading-relaxed"
            />
          </label>

          <div v-if="chapterTextChanged" class="rounded-2xl border border-border bg-surface-2/60 p-4 text-sm">
            <div class="flex items-center justify-between font-semibold">
              <span>Preview of the new split</span>
              <span class="chip chip-accent">{{ formatCount(chapterSplitPreview.length, 'paragraph') }}</span>
            </div>
            <ol class="mt-2 space-y-1.5 text-text-muted">
              <li v-for="(segmentText, index) in chapterSplitPreview.slice(0, 4)" :key="index" class="flex gap-2">
                <span class="w-5 shrink-0 text-right font-mono text-xs leading-5">{{ index + 1 }}</span>
                <span class="leading-5">{{ truncate(segmentText, 140) }}</span>
              </li>
            </ol>
            <p v-if="chapterSplitPreview.length > 4" class="mt-2 text-xs text-text-muted">
              …and {{ chapterSplitPreview.length - 4 }} more
            </p>
          </div>
        </div>

        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" :disabled="chapterSaving" @click="chapterDialogOpen = false">
            Cancel
          </button>
          <button
            class="btn-primary press"
            :disabled="chapterSaving || generation.running || !chapterForm.title.trim() || chapterSplitPreview.length === 0"
            @click="submitEditChapter"
          >
            {{ chapterSaving ? 'Saving…' : 'Save changes' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>

  <ConfirmDialog
    :open="deletingSegment !== null"
    title="Delete paragraph?"
    :message="deletingSegment ? `Paragraph ${deletingSegment.idx + 1} and its audio will be deleted. The paragraphs after it move up.` : ''"
    confirm-label="Delete paragraph"
    :busy="busySegment"
    @confirm="confirmDeleteSegment"
    @cancel="deletingSegment = null"
  />

  <RestartConfirmDialog
    :open="pendingRestart !== null"
    title="Start from the beginning?"
    message="This deletes your saved place in this chapter. Playback starts again at the first paragraph instead of continuing where you stopped."
    @confirm="confirmRestart"
    @cancel="cancelRestart"
  />
</template>
