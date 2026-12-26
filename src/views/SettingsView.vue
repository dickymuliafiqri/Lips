<script setup lang="ts">
import { Moon, Sun, Monitor } from 'lucide-vue-next'
import { useTheme } from '@/composables/useTheme'

const theme = useTheme()
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header>
      <div class="eyebrow">Preferences</div>
      <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Settings</h1>
    </header>

    <section class="card mt-6 p-5">
      <h2 class="font-semibold">Appearance</h2>
      <p class="mt-0.5 text-xs text-text-muted">Light, dark, or follow the system.</p>
      <div class="mt-4 flex gap-2">
        <button
          v-for="opt in [
            { value: 'system', label: 'System', icon: Monitor },
            { value: 'light', label: 'Light', icon: Sun },
            { value: 'dark', label: 'Dark', icon: Moon },
          ] as const"
          :key="opt.value"
          class="press flex items-center gap-2 rounded-full px-4 py-2 text-sm font-medium"
          :class="theme.mode.value === opt.value ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="theme.setMode(opt.value)"
        >
          <component :is="opt.icon" :size="15" :stroke-width="1.8" /> {{ opt.label }}
        </button>
      </div>
    </section>

    <section class="card mt-4 p-5">
      <h2 class="font-semibold">Reading defaults</h2>
      <p class="mt-0.5 text-xs text-text-muted">Speed, paragraph gap, autoplay and default export format.</p>
      <p class="mt-3 text-sm text-text-muted">More controls arrive with the player and export work.</p>
    </section>

    <section class="card mt-4 p-5">
      <h2 class="font-semibold">Storage</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Database and audio live in the app data folder: <code class="rounded bg-surface-2 px-1.5 py-0.5 text-[11px]">com.lips.audiobook</code>.
      </p>
    </section>
  </div>
</template>
