<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  ArrowLeft,
  Play,
  Square,
  AlertCircle,
  CheckCircle2,
  Clock3,
  Loader2,
  SkipForward,
  RotateCcw,
  AudioLines,
} from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { useEnginesStore } from '@/stores/engines'
import { useGenerationStore } from '@/stores/generation'
import { usePlayerStore } from '@/stores/player'
import { formatCount, formatDuration } from '@/lib/format'
import { truncate } from '@/lib/text'
import { call, isTauri } from '@/lib/tauri'
import type { Chapter, Segment, SegmentStatus } from '@/lib/types'

const route = useRoute()
const router = useRouter()
const store = useLibraryStore()
const engines = useEnginesStore()
const generation = useGenerationStore()
const player = usePlayerStore()

const chapterId = computed(() => String(route.params.id))
const chapter = ref<Chapter | null>(null)
const segments = ref<Segment[]>([])
const loading = ref(true)
const error = ref<string | null>(null)
/** segmentId -> absolute WAV path, for the mini player */
const audioFiles = ref<Record<string, string>>({})

const STATUS_STYLES: Record<SegmentStatus, { chip: string; label: string }> = {
  pending: { chip: 'bg-surface-2 text-text-muted', label: 'Pending' },
  queued: { chip: 'bg-blue-500/15 text-blue-600 dark:text-blue-400', label: 'Queued' },
  generating: { chip: 'bg-marmalade/20 text-marmalade-700 dark:text-marmalade-300', label: 'Generating' },
  done: { chip: 'bg-success/15 text-success', label: 'Done' },
  error: { chip: 'bg-danger/15 text-danger', label: 'Error' },
  skipped: { chip: 'bg-surface-2 text-text-muted', label: 'Skipped' },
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
const totalDuration = computed(() =>
  segments.value.reduce((sum, s) => sum + (s.durationMs ?? 0), 0),
)
const canGenerate = computed(() => engines.hasEngine && !generation.running && segments.value.length > 0)
const progressLabel = computed(() =>
  generation.total > 0 ? `${generation.done}/${generation.total}` : `${doneCount.value}/${segments.value.length}`,
)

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
    generation.setSegments(segments.value)
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

function syncFromGeneration() {
  // generation.segments holds the same objects passed to start(), so this is
  // only a safety re-sync after a retry.
  segments.value = generation.segments
}

async function startGeneration() {
  if (!canGenerate.value) return
  error.value = null
  // Pass the same reactive segment objects the view renders so the live
  // `segment-done` updates show up as they happen.
  await generation.start(chapterId.value, segments.value)
  await cacheAudioPaths()
}

async function retrySegment(segmentId: string) {
  await generation.retry(segmentId)
  syncFromGeneration()
  await cacheAudioPaths()
}

function stopGeneration() {
  generation.stop()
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

function playSegment(segment: Segment) {
  player.fromSegments(segments.value, audioFiles.value)
  const index = player.queue.findIndex((t) => t.segmentId === segment.id)
  if (index >= 0) player.playAt(index)
}

onMounted(async () => {
  await Promise.all([load(), engines.loadAll()])
  await cacheAudioPaths()
})
watch(chapterId, async () => {
  audioFiles.value = {}
  await load()
  await cacheAudioPaths()
})
watch(
  () => segments.value.map((s) => `${s.id}:${s.status}`).join(','),
  () => {
    void cacheAudioPaths()
  },
)
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <button
      class="mb-5 flex items-center gap-2 text-sm font-medium text-text-muted hover:text-text"
      @click="chapter ? router.push(`/book/${chapter.bookId}`) : router.push('/')"
    >
      <ArrowLeft :size="16" /> Back
    </button>

    <header class="flex flex-wrap items-start justify-between gap-4">
      <div class="min-w-0">
        <h1 class="truncate text-2xl font-bold tracking-tight md:text-3xl">
          {{ chapter?.title || 'Chapter' }}
        </h1>
        <p class="mt-1 text-sm text-text-muted">
          {{ formatCount(segments.length, 'segment') }} ·
          {{ doneCount }} done · {{ formatDuration(totalDuration) }} audio
        </p>
      </div>

      <div class="flex items-center gap-2">
        <button
          v-if="generation.running"
          class="flex items-center gap-2 rounded-full bg-danger/15 px-4 py-2.5 text-sm font-semibold text-danger"
          @click="stopGeneration"
        >
          <Square :size="15" /> Stop
        </button>
        <div class="group relative">
          <button
            class="flex items-center gap-2 rounded-full px-4 py-2.5 text-sm font-semibold transition-transform active:scale-95"
            :class="
              canGenerate
                ? 'bg-marmalade text-[#241500]'
                : 'cursor-not-allowed bg-marmalade/40 text-[#241500]/70'
            "
            :disabled="!canGenerate"
            @click="startGeneration"
          >
            <Loader2 v-if="generation.running" :size="17" class="animate-spin" />
            <Play v-else :size="17" />
            {{ generation.running ? 'Generating…' : 'Generate' }}
          </button>
          <span
            v-if="!engines.hasEngine"
            class="pointer-events-none absolute right-0 top-full z-10 mt-2 whitespace-nowrap rounded-lg bg-text px-2.5 py-1.5 text-xs font-medium text-bg opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
          >
            Install a voice in Models first
          </span>
        </div>
      </div>
    </header>

    <div class="mt-4 flex items-center gap-3 text-xs text-text-muted">
      <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-2">
        <div
          class="h-full rounded-full bg-marmalade transition-all"
          :style="{
            width: segments.length ? `${(doneCount / segments.length) * 100}%` : '0%',
          }"
        />
      </div>
      <span>{{ progressLabel }} · {{ segments.length ? Math.round((doneCount / segments.length) * 100) : 0 }}%</span>
    </div>

    <div
      v-if="generation.lastError"
      class="mt-4 rounded-2xl border border-danger/40 bg-danger/10 p-3 text-sm text-danger"
    >
      {{ generation.lastError }}
    </div>

    <div v-if="loading" class="mt-8 text-sm text-text-muted">Loading…</div>
    <div v-else-if="error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ error }}
    </div>
    <div
      v-else-if="segments.length === 0"
      class="mt-10 rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center text-sm text-text-muted"
    >
      No segments in this chapter yet.
    </div>

    <ol v-else class="mt-6 flex flex-col gap-2.5">
      <li
        v-for="segment in segments"
        :key="segment.id"
        class="flex items-start gap-3 rounded-2xl border bg-surface p-3.5 transition-colors"
        :class="
          player.current?.segmentId === segment.id
            ? 'border-marmalade'
            : generation.currentSegmentId === segment.id
              ? 'border-marmalade/60'
              : 'border-border'
        "
      >
        <span
          class="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-surface-2 text-xs font-bold text-text-muted"
        >
          {{ segment.idx + 1 }}
        </span>
        <div class="min-w-0 flex-1">
          <p class="text-sm leading-relaxed">{{ truncate(segment.text, 220) }}</p>
          <div class="mt-2 flex flex-wrap items-center gap-2 text-xs text-text-muted">
            <span
              class="flex items-center gap-1 rounded-full px-2 py-0.5 font-medium"
              :class="STATUS_STYLES[segment.status]?.chip ?? STATUS_STYLES.pending.chip"
            >
              <component
                :is="statusIcon(segment.status)"
                :size="12"
                :class="segment.status === 'generating' ? 'animate-spin' : ''"
              />
              {{ STATUS_STYLES[segment.status]?.label ?? segment.status }}
            </span>
            <span v-if="segment.durationMs" class="flex items-center gap-1">
              <Clock3 :size="12" /> {{ formatDuration(segment.durationMs) }}
            </span>
            <span v-if="segment.speed !== 1" class="rounded-full bg-surface-2 px-2 py-0.5">
              {{ segment.speed }}×
            </span>
            <span v-if="segment.errorMsg" class="truncate text-danger">{{ segment.errorMsg }}</span>
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1">
          <button
            v-if="segment.status === 'done'"
            class="flex h-8 w-8 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-700 hover:bg-marmalade/25 dark:text-marmalade-300"
            @click="playSegment(segment)"
          >
            <Play :size="14" />
          </button>
          <button
            v-if="segment.status === 'error'"
            class="flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
            :disabled="generation.running"
            @click="retrySegment(segment.id)"
          >
            <RotateCcw :size="14" />
          </button>
        </div>
      </li>
    </ol>

    <div v-if="segments.length > 0" class="mt-6 flex items-center gap-2 text-xs text-text-muted">
      <AudioLines :size="14" /> Audio is stored per segment as WAV in the app data folder.
    </div>
  </div>
</template>
