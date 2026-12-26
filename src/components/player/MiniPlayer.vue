<script setup lang="ts">
import { Pause, Play, SkipBack, SkipForward, X } from 'lucide-vue-next'
import { truncate } from '@/lib/text'
import { formatDuration } from '@/lib/format'
import { usePlayerStore } from '@/stores/player'
import { useAudioPlayer } from '@/composables/useAudioQueue'

const player = usePlayerStore()
const { bind, onTimeUpdate, onLoadedMetadata, onEnded } = useAudioPlayer()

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
            {{ formatDuration(player.currentTime * 1000) }} / {{ formatDuration(player.current.durationMs) }}
          </span>
        </div>
        <div class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-surface-2">
          <div
            class="h-full rounded-full bg-marmalade transition-[width] duration-150"
            :style="{ width: `${player.progressPercent}%` }"
          />
        </div>
      </div>

      <div class="flex shrink-0 items-center gap-0.5">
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
  </div>
</template>
