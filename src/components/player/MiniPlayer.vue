<script setup lang="ts">
import { computed } from 'vue'
import { Pause, Play, SkipBack, SkipForward, X, Gauge } from 'lucide-vue-next'
import { truncate } from '@/lib/text'
import { formatDuration } from '@/lib/format'
import { usePlayerStore } from '@/stores/player'
import { useAudioPlayer } from '@/composables/useAudioQueue'

const player = usePlayerStore()
const { bind, seek, onTimeUpdate, onLoadedMetadata, onEnded } = useAudioPlayer()

const SPEEDS = [0.75, 1, 1.25, 1.5, 1.75, 2]

function seekTo(event: Event) {
  const el = event.target as HTMLInputElement
  seek(Number(el.value))
}

const totalDuration = computed(
  () => player.duration || (player.current?.durationMs ? player.current.durationMs / 1000 : 0),
)

const progressPercent = computed(() => {
  const d = totalDuration.value
  return d > 0 ? Math.min(100, (player.currentTime / d) * 100) : 0
})

function cycleSpeed() {
  const idx = SPEEDS.findIndex((s) => s >= player.speed)
  const next = idx >= 0 && SPEEDS[idx] !== player.speed ? SPEEDS[idx] : SPEEDS[(idx + 1) % SPEEDS.length] ?? 1
  player.setSpeed(next)
}
</script>

<template>
  <div v-if="player.current" class="border-t border-border bg-surface/95 backdrop-blur">
    <audio
      :ref="(el) => bind(el as HTMLAudioElement | null)"
      data-mini-player
      preload="auto"
      class="hidden"
      @timeupdate="onTimeUpdate"
      @loadedmetadata="onLoadedMetadata"
      @ended="onEnded"
    />

    <div class="mx-auto flex w-full max-w-5xl items-center gap-3 px-4 py-2.5">
      <button
        class="press flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-marmalade text-accent-contrast"
        :aria-label="player.playing ? 'Pause' : 'Play'"
        @click="player.toggle()"
      >
        <Pause v-if="player.playing" :size="18" />
        <Play v-else :size="18" class="translate-x-0.5" />
      </button>

      <div class="min-w-0 flex-1">
        <div class="flex items-center justify-between gap-2 text-[11px] text-text-muted">
          <span class="truncate text-xs font-medium text-text">
            {{ truncate(player.current.text, 80) }}
          </span>
          <span class="shrink-0 tabular-nums">
            {{ formatDuration(player.currentTime * 1000) }} / {{ formatDuration(totalDuration * 1000) }}
          </span>
        </div>
        <input
          type="range"
          min="0"
          :max="totalDuration || 1"
          step="0.1"
          :value="player.currentTime"
          class="mt-1 h-1 w-full cursor-pointer accent-[var(--accent)]"
          aria-label="Seek"
          @input="seekTo"
        />
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
        <button
          class="press flex items-center gap-1 rounded-full px-2 py-1.5 text-[11px] font-semibold text-text-muted hover:bg-surface-2"
          title="Playback speed"
          @click="cycleSpeed"
        >
          <Gauge :size="14" :stroke-width="1.8" />
          {{ player.speed }}×
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasPrev"
          aria-label="Previous paragraph"
          @click="player.prev()"
        >
          <SkipBack :size="17" :stroke-width="1.8" />
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasNext"
          aria-label="Next paragraph"
          @click="player.next()"
        >
          <SkipForward :size="17" :stroke-width="1.8" />
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2"
          aria-label="Close player"
          @click="player.clear()"
        >
          <X :size="17" :stroke-width="1.8" />
        </button>
      </div>
    </div>

    <div class="h-0.5 w-full bg-surface-2">
      <div class="h-full bg-marmalade transition-all" :style="{ width: `${progressPercent}%` }" />
    </div>
  </div>
</template>
