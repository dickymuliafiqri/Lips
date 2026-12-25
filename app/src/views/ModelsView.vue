<script setup lang="ts">
import { Cpu, FolderDown } from 'lucide-vue-next'
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <h1 class="text-2xl font-bold tracking-tight md:text-3xl">Models</h1>
      <p class="mt-1 text-sm text-text-muted">TTS engines and voices installed on this device.</p>
    </header>

    <div
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-16 w-16 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-600">
        <FolderDown :size="32" />
      </div>
      <h2 class="mt-5 text-lg font-semibold">Model manager coming in M2</h2>
      <p class="mt-1 max-w-md text-sm text-text-muted">
        Download and manage Piper and Kokoro engines, pick voices and set defaults here.
      </p>
      <div class="mt-6 flex items-center gap-2 rounded-full bg-surface-2 px-3 py-1.5 text-xs text-text-muted">
        <Cpu :size="14" /> Rust native inference · offline
      </div>
    </div>
  </div>
</template>
