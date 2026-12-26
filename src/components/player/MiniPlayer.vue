<script setup lang="ts">
import { Pause, Play, SkipBack, SkipForward, X } from 'lucide-vue-next'
import { truncate } from '@/lib/text'
import { usePlayerStore } from '@/stores/player'
import { useAudioPlayer } from '@/composables/useAudioQueue'

const player = usePlayerStore()
const { bind, seek, onTimeUpdate, onLoadedMetadata, onEnded } = useAudioPlayer()

function seekTo(event: Event) {
  const el = event.target as HTMLInputElement
  seek(Number(el.value))
}

const progressPercent = () => {
  const d = player.duration || (player.current?.durationMs ? player.current.durationMs / 1000 : 0)
  return d > 0 ? Math.min(100, (player.currentTime / d) * 100) : 0
}
</script>

<template>
  <div v-if="player.current" class="border-t border-border bg-surface/95 backdrop-blur">
    <audio
      :ref="(el) => bind(el as HTMLAudioElement | null)"
      data-mini-player
      preload="metadata"
      class="hidden"
      @timeupdate="onTimeUpdate"
      @loadedmetadata="onLoadedMetadata"
      @ended="onEnded"
    />

    <div class="mx-auto flex w-full max-w-5xl items-center gap-3 px-4 py-2.5">
      <button
        class="press flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-marmalade text-accent-contrast"
        @click="player.toggle()"
      >
        <Pause v-if="player.playing" :size="18" />
        <Play v-else :size="18" class="translate-x-0.5" />
      </button>

      <div class="min-w-0 flex-1">
        <div class="truncate text-xs font-medium">
          {{ truncate(player.current.text, 80) }}
        </div>
        <input
          type="range"
          min="0"
          :max="player.duration || (player.current.durationMs ?? 0) / 1000 || 1"
          step="0.1"
          :value="player.currentTime"
          class="mt-1 h-1 w-full cursor-pointer accent-[var(--accent)]"
          @input="seekTo"
        />
      </div>

      <div class="flex shrink-0 items-center gap-1">
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasPrev"
          @click="player.prev()"
        >
          <SkipBack :size="17" :stroke-width="1.8" />
        </button>
        <button
          class="press rounded-full p-2 text-text-muted hover:bg-surface-2 disabled:opacity-40"
          :disabled="!player.hasNext"
          @click="player.next()"
        >
          <SkipForward :size="17" :stroke-width="1.8" />
        </button>
        <button class="press rounded-full p-2 text-text-muted hover:bg-surface-2" @click="player.clear()">
          <X :size="17" :stroke-width="1.8" />
        </button>
      </div>
    </div>

    <div class="h-0.5 w-full bg-surface-2">
      <div class="h-full bg-marmalade transition-all" :style="{ width: `${progressPercent()}%` }" />
    </div>
  </div>
</template>
