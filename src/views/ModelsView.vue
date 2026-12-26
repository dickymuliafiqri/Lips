<script setup lang="ts">
import { onMounted } from 'vue'
import { useRouter } from 'vue-router'
import { CheckCircle2, Download, Cpu, Play, Trash2, X, Star, Loader2, Volume2, Languages } from 'lucide-vue-next'
import { useEnginesStore } from '@/stores/engines'
import { formatBytes } from '@/lib/format'
import { isTauri } from '@/lib/tauri'

const router = useRouter()
const engines = useEnginesStore()

onMounted(async () => {
  await engines.loadAll()
  await engines.attachListeners()
})

function percent(engineId: string) {
  const p = engines.downloads[engineId]
  if (!p || !p.total) return 0
  return Math.min(100, Math.round((p.downloaded / p.total) * 100))
}

async function handleDownload(engineId: string) {
  try {
    await engines.download(engineId)
  } catch (e) {
    engines.error = String(e)
  }
}

async function handleDelete(engineId: string) {
  try {
    await engines.remove(engineId)
  } catch (e) {
    engines.error = String(e)
  }
}

async function handleSetDefault(engineId: string) {
  try {
    await engines.setDefault(engineId)
  } catch (e) {
    engines.error = String(e)
  }
}
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div>
        <div class="eyebrow">Voices on this device</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Models</h1>
      </div>
      <button class="btn-ghost press" @click="router.push('/setup')">Setup wizard</button>
    </header>

    <div v-if="engines.error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ engines.error }}
    </div>

    <div v-if="engines.loading && engines.catalog.length === 0" class="mt-8 text-sm text-text-muted">
      Checking installed voices…
    </div>

    <div v-else-if="!isTauri()" class="mt-8 rounded-2xl border border-dashed border-border p-6 text-sm text-text-muted">
      Running outside Tauri (browser preview). Launch with
      <code class="rounded bg-surface-2 px-1.5 py-0.5">pnpm tauri dev</code> to download engines.
    </div>

    <ul v-else class="mt-6 flex flex-col gap-4">
      <li v-for="engine in engines.catalogWithState()" :key="engine.id" class="card p-5">
        <div class="flex flex-wrap items-start gap-4">
          <div
            class="flex h-12 w-12 shrink-0 items-center justify-center rounded-2xl"
            :class="engine.installed ? 'bg-success/15 text-success' : 'bg-marmalade/15 text-marmalade-600'"
          >
            <CheckCircle2 v-if="engine.installed" :size="24" :stroke-width="1.8" />
            <Download v-else :size="24" :stroke-width="1.8" />
          </div>

          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="font-display text-xl font-semibold">{{ engine.name }}</h2>
              <span
                v-if="engine.installed && engines.installed.find((e) => e.id === engine.id)?.isDefault"
                class="chip chip-accent"
              >
                <Star :size="11" /> Default
              </span>
            </div>
            <p class="mt-0.5 text-xs text-text-muted">{{ engine.description }}</p>
            <div class="mt-2 flex flex-wrap items-center gap-1.5 text-xs text-text-muted">
              <span class="chip chip-muted uppercase">{{ engine.languages.join(' · ') }}</span>
              <span class="chip chip-muted">{{ formatBytes(engine.approxSize) }}</span>
              <span class="chip chip-muted">{{ engine.sampleRate }} Hz</span>
              <span class="chip chip-muted uppercase">{{ engine.family }}</span>
              <span v-if="engine.installed" class="chip chip-success">Installed</span>
              <span v-else-if="engine.downloading" class="chip chip-accent">
                Downloading · {{ percent(engine.id) }}%
              </span>
              <span v-else class="chip chip-muted">Not installed</span>
            </div>
          </div>

          <div class="flex shrink-0 items-center gap-2">
            <template v-if="engine.installed">
              <button
                v-if="!engines.installed.find((e) => e.id === engine.id)?.isDefault"
                class="btn-ghost press !px-3.5 !py-2 !text-xs"
                @click="handleSetDefault(engine.id)"
              >
                <Star :size="14" /> Set default
              </button>
              <button
                class="press flex items-center gap-1.5 rounded-full bg-danger/10 px-3.5 py-2 text-xs font-semibold text-danger hover:bg-danger/20"
                @click="handleDelete(engine.id)"
              >
                <Trash2 :size="14" /> Delete
              </button>
            </template>
            <button
              v-else-if="engine.downloading"
              class="press flex items-center gap-1.5 rounded-full bg-surface-2 px-3.5 py-2 text-xs font-semibold hover:bg-danger/10 hover:text-danger"
              @click="engines.cancel(engine.id)"
            >
              <X :size="14" /> Cancel
            </button>
            <button v-else class="btn-primary press !px-4 !py-2 !text-xs" @click="handleDownload(engine.id)">
              <Download :size="14" /> Install
            </button>
          </div>
        </div>

        <div v-if="engine.downloading" class="mt-4">
          <div class="h-1.5 overflow-hidden rounded-full bg-surface-2">
            <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${percent(engine.id)}%` }" />
          </div>
          <div class="mt-1 flex justify-between text-[11px] text-text-muted">
            <span class="flex items-center gap-1">
              <Loader2 :size="11" class="animate-spin" />
              {{ engine.downloading.file }}
            </span>
            <span class="tabular-nums">
              {{ formatBytes(engine.downloading.downloaded) }} / {{ formatBytes(engine.downloading.total) }}
            </span>
          </div>
        </div>

        <!-- Voices -->
        <div class="mt-4 border-t border-border pt-4">
          <div class="mb-2 flex items-center gap-1.5 text-xs font-semibold text-text-muted">
            <Cpu :size="13" /> Voices
          </div>
          <ul class="flex flex-wrap gap-2">
            <li
              v-for="voice in engine.voices"
              :key="voice.id"
              class="flex items-center gap-2 rounded-2xl bg-surface-2 px-3 py-2 text-xs"
            >
              <div class="min-w-0">
                <div class="font-medium">{{ voice.name }}</div>
                <div class="flex items-center gap-1 text-text-muted">
                  <Languages :size="10" /> {{ voice.language.toUpperCase() }}<template v-if="voice.gender"> · {{ voice.gender }}</template>
                </div>
              </div>
              <button
                class="flex h-7 w-7 items-center justify-center rounded-full bg-surface text-text-muted opacity-50"
                disabled
                title="Voice preview available after install"
              >
                <Play :size="12" />
              </button>
            </li>
          </ul>
          <p class="mt-2 flex items-center gap-1 text-[11px] text-text-muted">
            <Volume2 :size="11" /> Voice preview plays once the engine is installed.
          </p>
        </div>
      </li>
    </ul>
  </div>
</template>
