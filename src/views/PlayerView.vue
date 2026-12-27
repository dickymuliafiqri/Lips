<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { usePlayerStore } from '@/stores/player'
import { useEnginesStore } from '@/stores/engines'
import { formatDuration } from '@/lib/format'
import { clearSpot, loadSpot, wouldRestart } from '@/lib/spots'
import RestartConfirmDialog from '@/components/common/RestartConfirmDialog.vue'
import { ListMusic, Pause, Play } from 'lucide-vue-next'

const player = usePlayerStore()
const engines = useEnginesStore()

/** Voice name of the paragraph that is playing (falls back to its id). */
const currentVoiceName = computed(() => {
  const track = player.current
  if (!track?.voiceId) return ''
  const list = track.engineId ? engines.voices[track.engineId] : undefined
  const found = list?.find((v) => v.id === track.voiceId)
  return found?.name ?? track.voiceId
})

watch(
  () => player.current?.engineId,
  (engineId) => {
    if (engineId && !engines.voices[engineId]) void engines.loadVoices(engineId)
  },
  { immediate: true },
)

const totalMs = computed(() =>
  player.queue.reduce((sum, t) => sum + (t.durationMs ?? 0), 0),
)

/** Jumping behind the chapter's saved spot needs the two-step confirmation. */
const pendingRestartIndex = ref<number | null>(null)

function isPlayedTrack(idx: number, chapterId: string): boolean {
  const spot = loadSpot(chapterId)
  return !!spot && idx < spot.idx
}

function onTrackClick(index: number) {
  const track = player.queue[index]
  if (!track) return
  if (player.current?.segmentId === track.segmentId) {
    player.toggle()
    return
  }
  const spot = loadSpot(track.chapterId)
  if (wouldRestart(spot, track.idx, track.segmentId)) {
    pendingRestartIndex.value = index
    return
  }
  player.playAt(index)
}

function confirmRestart() {
  const index = pendingRestartIndex.value
  pendingRestartIndex.value = null
  if (index === null) return
  const track = player.queue[index]
  if (track) clearSpot(track.chapterId)
  player.playAt(index)
}

function cancelRestart() {
  pendingRestartIndex.value = null
}
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div>
        <div class="eyebrow">Listen</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Player</h1>
        <p class="mt-1 text-sm text-text-muted">Everything in your queue, in one place.</p>
      </div>
      <div v-if="player.queue.length" class="flex items-center gap-1.5 text-xs text-text-muted">
        <span class="chip chip-muted">{{ player.queue.length }} paragraphs</span>
        <span v-if="totalMs" class="chip chip-muted">{{ formatDuration(totalMs) }}</span>
      </div>
    </header>

    <div
      v-if="player.queue.length === 0"
      class="mt-8 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <ListMusic :size="26" :stroke-width="1.8" />
      </div>
      <h2 class="font-display mt-4 text-xl font-semibold">The queue is empty</h2>
      <p class="mt-1 max-w-md text-sm text-text-muted">
        Open a chapter and press play on any paragraph that is ready. It lands here and keeps playing down the chapter.
      </p>
    </div>

    <template v-else>
      <div class="card mt-6 flex flex-wrap items-center gap-3 p-4">
        <button
          class="press flex h-12 w-12 items-center justify-center rounded-full bg-marmalade text-accent-contrast"
          :aria-label="player.playing ? 'Pause' : 'Play'"
          @click="player.toggle()"
        >
          <Pause v-if="player.playing" :size="20" />
          <Play v-else :size="20" class="translate-x-0.5" />
        </button>
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm font-medium">{{ player.current?.text ?? 'Pick a paragraph' }}</div>
          <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-text-muted tabular-nums">
            <span>
              {{ formatDuration(player.currentTime * 1000) }} /
              {{ formatDuration(player.current?.durationMs) }} · {{ player.speed }}×
            </span>
            <span v-if="currentVoiceName" class="chip chip-muted">{{ currentVoiceName }}</span>
          </div>
        </div>
      </div>

      <ol class="mt-4 flex flex-col gap-2">
        <li
          v-for="(item, index) in player.queue"
          :key="item.segmentId"
          class="card press flex cursor-pointer items-center gap-3 p-3.5"
          :class="player.current?.segmentId === item.segmentId ? '!border-marmalade bg-marmalade/5' : ''"
          @click="onTrackClick(index)"
        >
          <span class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-surface-2 font-mono text-xs font-bold text-text-muted">
            {{ item.idx + 1 }}
          </span>
          <span
            class="min-w-0 flex-1 truncate text-sm"
            :class="isPlayedTrack(item.idx, item.chapterId) ? 'opacity-50' : ''"
          >{{ item.text }}</span>
          <span class="chip chip-muted tabular-nums">{{ formatDuration(item.durationMs) }}</span>
          <Play v-if="player.current?.segmentId === item.segmentId && player.playing" :size="13" class="shrink-0 text-marmalade-600" />
        </li>
      </ol>
    </template>
  </div>

  <RestartConfirmDialog
    :open="pendingRestartIndex !== null"
    title="Start from the beginning?"
    message="This deletes your saved place in this chapter. Playback starts again at the first paragraph instead of continuing where you stopped."
    @confirm="confirmRestart"
    @cancel="cancelRestart"
  />
</template>
