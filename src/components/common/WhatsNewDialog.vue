<script setup lang="ts">
import { Megaphone, X } from 'lucide-vue-next'
import { APP_RELEASES } from '@/lib/appInfo'

defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: [] }>()

const releases = APP_RELEASES
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="sheet-backdrop" @click.self="emit('close')">
      <div class="sheet !max-w-lg">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div class="flex items-center gap-2">
            <Megaphone :size="18" class="text-text-muted" />
            <h2 class="font-display text-xl font-semibold">What's new</h2>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="emit('close')">
            <X :size="18" />
          </button>
        </div>
        <div class="max-h-[60vh] space-y-5 overflow-y-auto px-5 py-4">
          <section v-for="release in releases" :key="release.version">
            <div class="flex items-baseline justify-between gap-3">
              <h3 class="font-semibold">Version {{ release.version }}</h3>
              <span class="text-xs text-text-muted">{{ release.date }}</span>
            </div>
            <ul class="mt-2 space-y-1.5">
              <li
                v-for="highlight in release.highlights"
                :key="highlight"
                class="flex gap-2 text-sm leading-relaxed text-text-muted"
              >
                <span class="mt-2 h-1 w-1 shrink-0 rounded-full bg-marmalade" />
                {{ highlight }}
              </li>
            </ul>
          </section>
        </div>
        <div class="flex justify-end border-t border-border px-5 py-3">
          <button class="btn-primary press" @click="emit('close')">Close</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
