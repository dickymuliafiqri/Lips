<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, Play, AlertCircle, CheckCircle2, Clock3, Loader2, SkipForward } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { formatCount, formatDuration } from '@/lib/format'
import { truncate } from '@/lib/text'
import { isTauri } from '@/lib/tauri'
import type { Chapter, Segment, SegmentStatus } from '@/lib/types'

const route = useRoute()
const router = useRouter()
const store = useLibraryStore()

const chapterId = computed(() => String(route.params.id))
const chapter = ref<Chapter | null>(null)
const segments = ref<Segment[]>([])
const loading = ref(true)
const error = ref<string | null>(null)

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
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

onMounted(load)
watch(chapterId, load)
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
      <div class="group relative">
        <button
          class="flex cursor-not-allowed items-center gap-2 rounded-full bg-marmalade/40 px-4 py-2.5 text-sm font-semibold text-[#241500]/70"
          disabled
        >
          <Play :size="17" /> Generate
        </button>
        <span
          class="pointer-events-none absolute right-0 top-full z-10 mt-2 whitespace-nowrap rounded-lg bg-text px-2.5 py-1.5 text-xs font-medium text-bg opacity-0 shadow-lg transition-opacity group-hover:opacity-100"
        >
          TTS engine coming in M2
        </span>
      </div>
    </header>

    <div class="mt-4 flex items-center gap-3 text-xs text-text-muted">
      <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-surface-2">
        <div
          class="h-full rounded-full bg-marmalade transition-all"
          :style="{ width: segments.length ? `${(doneCount / segments.length) * 100}%` : '0%' }"
        />
      </div>
      <span>{{ segments.length ? Math.round((doneCount / segments.length) * 100) : 0 }}%</span>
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
        class="flex items-start gap-3 rounded-2xl border border-border bg-surface p-3.5"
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
      </li>
    </ol>
  </div>
</template>
