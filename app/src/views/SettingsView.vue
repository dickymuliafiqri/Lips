<script setup lang="ts">
import { Settings, Moon, Sun, Monitor } from 'lucide-vue-next'
import { useTheme } from '@/composables/useTheme'

const theme = useTheme()
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <h1 class="text-2xl font-bold tracking-tight md:text-3xl">Settings</h1>
      <p class="mt-1 text-sm text-text-muted">Preferences for Lips.</p>
    </header>

    <section class="mt-6 rounded-3xl border border-border bg-surface p-5">
      <h2 class="text-sm font-semibold">Appearance</h2>
      <p class="mt-0.5 text-xs text-text-muted">Theme follows your system by default.</p>
      <div class="mt-4 flex gap-2">
        <button
          v-for="opt in [
            { value: 'system', label: 'System', icon: Monitor },
            { value: 'light', label: 'Light', icon: Sun },
            { value: 'dark', label: 'Dark', icon: Moon },
          ] as const"
          :key="opt.value"
          class="flex items-center gap-2 rounded-full px-4 py-2 text-sm font-medium transition-colors"
          :class="theme.mode.value === opt.value ? 'bg-marmalade text-[#241500]' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="theme.setMode(opt.value)"
        >
          <component :is="opt.icon" :size="15" /> {{ opt.label }}
        </button>
      </div>
    </section>

    <div
      class="mt-6 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-14 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-600">
        <Settings :size="28" />
      </div>
      <h2 class="mt-4 text-lg font-semibold">More settings coming in M4</h2>
      <p class="mt-1 max-w-md text-sm text-text-muted">
        Data folder location, parallel workers, autoplay, export format and UI language.
      </p>
    </div>
  </div>
</template>
