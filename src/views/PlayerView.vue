<script setup lang="ts">
import { usePlayerStore } from '@/stores/player'
import { formatDuration } from '@/lib/format'

const player = usePlayerStore()
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <div class="eyebrow">Listen</div>
      <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Player</h1>
      <p class="mt-1 text-sm text-text-muted">Everything you have queued, in one place.</p>
    </header>

    <div
      v-if="player.queue.length === 0"
      class="mt-8 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <h2 class="font-display text-xl font-semibold">Nothing queued</h2>
      <p class="mt-1 max-w-md text-sm text-text-muted">
        Open a chapter and press play on any paragraph that is ready. It lands here and keeps playing down the chapter.
      </p>
    </div>

    <ol v-else class="mt-6 flex flex-col gap-2">
      <li
        v-for="(item, index) in player.queue"
        :key="item.segmentId"
        class="card press flex cursor-pointer items-center gap-3 p-3.5"
        :class="player.current?.segmentId === item.segmentId ? '!border-marmalade bg-marmalade/5' : ''"
        @click="player.playAt(index)"
      >
        <span class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-surface-2 font-mono text-xs font-bold text-text-muted">
          {{ index + 1 }}
        </span>
        <span class="min-w-0 flex-1 truncate text-sm">{{ item.text }}</span>
        <span class="chip chip-muted tabular-nums">{{ formatDuration(item.durationMs) }}</span>
      </li>
    </ol>
  </div>
</template>
