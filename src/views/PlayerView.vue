<script setup lang="ts">
import { Disc3, Play, SkipBack, SkipForward } from 'lucide-vue-next'
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <h1 class="text-2xl font-bold tracking-tight md:text-3xl">Player</h1>
      <p class="mt-1 text-sm text-text-muted">Listen to generated segments with continuous playback.</p>
    </header>

    <div
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-16 w-16 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-600">
        <Disc3 :size="32" />
      </div>
      <h2 class="mt-5 text-lg font-semibold">Player coming in M4</h2>
      <p class="mt-1 max-w-md text-sm text-text-muted">
        Mini and full player, speed control, resume position and generate-ahead will live here.
      </p>
      <div class="mt-8 flex items-center gap-6 text-text-muted/50">
        <SkipBack :size="24" />
        <span class="flex h-14 w-14 items-center justify-center rounded-full bg-marmalade/20 text-marmalade-700">
          <Play :size="24" />
        </span>
        <SkipForward :size="24" />
      </div>
    </div>
  </div>
</template>
