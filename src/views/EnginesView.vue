<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { Check, Download, Play, Trash2, X, Star, Loader2, ChevronDown, Languages } from 'lucide-vue-next'
import { useEnginesStore } from '@/stores/engines'
import { formatBytes } from '@/lib/format'
import { isTauri } from '@/lib/tauri'

const router = useRouter()
const engines = useEnginesStore()

const selectedLang = ref<string>('all')
const expanded = ref<Record<string, boolean>>({})
const showOthers = ref(false)

onMounted(async () => {
  await engines.loadAll()
  await engines.attachListeners()
})

const languageOptions = computed(() => {
  const set = new Set<string>()
  for (const entry of engines.catalog) {
    for (const lang of entry.languages) set.add(lang)
  }
  const langs = Array.from(set).sort()
  const names: Record<string, string> = { id: 'Bahasa Indonesia', en: 'English' }
  return [
    { code: 'all', label: 'All' },
    ...langs.map((code) => ({ code, label: names[code] ?? code.toUpperCase() })),
  ]
})

const matchesLanguage = (languages: string[]) =>
  selectedLang.value === 'all' || languages.includes(selectedLang.value)

const recommended = computed(() =>
  engines.catalogWithState().filter((e) => e.recommended && matchesLanguage(e.languages)),
)
const others = computed(() =>
  engines.catalogWithState().filter((e) => !e.recommended && matchesLanguage(e.languages)),
)
const filteredCatalog = computed(() => [...recommended.value, ...others.value])

const installedCount = computed(() => engines.installed.length)

function percent(engineId: string) {
  const p = engines.downloads[engineId]
  if (!p || !p.total) return 0
  return Math.min(100, Math.round((p.downloaded / p.total) * 100))
}

function installedInfo(engineId: string) {
  return engines.installed.find((e) => e.id === engineId)
}

function toggleVoices(engineId: string) {
  expanded.value[engineId] = !expanded.value[engineId]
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
        <div class="eyebrow">{{ installedCount }} installed · local voices</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Engines</h1>
      </div>
      <button class="btn-ghost press !py-2 !text-xs" @click="router.push('/setup')">Setup wizard</button>
    </header>

    <!-- Language selector -->
    <div class="mt-5 flex flex-wrap gap-1.5" role="tablist" aria-label="Filter engines by language">
      <button
        v-for="lang in languageOptions"
        :key="lang.code"
        role="tab"
        :aria-selected="selectedLang === lang.code"
        class="press rounded-full px-3.5 py-1.5 text-xs font-semibold"
        :class="
          selectedLang === lang.code
            ? 'bg-marmalade text-accent-contrast'
            : 'bg-surface-2 text-text-muted hover:text-text'
        "
        @click="selectedLang = lang.code"
      >
        {{ lang.label }}
      </button>
    </div>

    <div v-if="engines.error" class="mt-5 rounded-2xl border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
      {{ engines.error }}
    </div>

    <div v-if="engines.loading && engines.catalog.length === 0" class="mt-8 text-sm text-text-muted">
      Checking installed voices…
    </div>

    <div v-else-if="!isTauri()" class="mt-8 rounded-2xl border border-dashed border-border p-6 text-sm text-text-muted">
      Running outside Tauri (browser preview). Launch with
      <code class="rounded bg-surface-2 px-1.5 py-0.5">pnpm tauri dev</code> to download engines.
    </div>

    <div v-else-if="filteredCatalog.length === 0" class="mt-8 rounded-2xl border border-dashed border-border px-4 py-10 text-center text-sm text-text-muted">
      No engine for this language yet. Try another language.
    </div>

    <ul v-else class="mt-5 flex flex-col gap-2.5">
      <li v-for="engine in recommended" :key="engine.id" class="card px-4 py-3">
        <!-- Row 1: name + status + actions -->
        <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="truncate text-sm font-semibold">{{ engine.name }}</h2>
              <span class="chip chip-accent">Recommended</span>
              <span v-if="installedInfo(engine.id)?.isDefault" class="chip chip-accent">
                <Star :size="10" /> Default
              </span>
              <span v-if="engine.installed" class="chip chip-success">Installed</span>
              <span v-else-if="engine.downloading" class="chip chip-accent">
                {{ percent(engine.id) }}%
              </span>
            </div>
            <p class="mt-0.5 truncate text-xs text-text-muted">{{ engine.description }}</p>
          </div>

          <div class="flex shrink-0 items-center gap-1.5">
            <template v-if="engine.installed">
              <button
                v-if="!installedInfo(engine.id)?.isDefault"
                class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
                title="Set as default"
                aria-label="Set as default"
                @click="handleSetDefault(engine.id)"
              >
                <Star :size="14" />
              </button>
              <button
                class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
                title="Delete engine"
                aria-label="Delete engine"
                @click="handleDelete(engine.id)"
              >
                <Trash2 :size="14" />
              </button>
            </template>
            <template v-else-if="engine.downloading">
              <button
                class="press flex h-8 items-center gap-1 rounded-full bg-surface-2 px-3 text-xs font-semibold text-text-muted hover:bg-danger/10 hover:text-danger"
                @click="engines.cancel(engine.id)"
              >
                <X :size="13" /> Cancel
              </button>
            </template>
            <template v-else>
              <button class="btn-primary press !px-3 !py-1.5 !text-xs" @click="handleDownload(engine.id)">
                <Download :size="13" /> Install
              </button>
            </template>
          </div>
        </div>

        <!-- Row 2: compact meta -->
        <div class="mt-2 flex flex-wrap items-center gap-1.5 text-[11px] text-text-muted">
          <span class="chip chip-muted uppercase">{{ engine.languages.join(' · ') }}</span>
          <span class="chip chip-muted">{{ formatBytes(engine.approxSize) }}</span>
          <span class="chip chip-muted">{{ engine.sampleRate / 1000 }} kHz</span>
          <span class="chip chip-muted uppercase">{{ engine.family }}</span>
          <button
            v-if="engine.voices.length"
            class="press flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-semibold text-text-muted hover:bg-surface-2 hover:text-text"
            :aria-expanded="!!expanded[engine.id]"
            @click="toggleVoices(engine.id)"
          >
            <Languages :size="11" />
            {{ engine.voices.length }} {{ engine.voices.length === 1 ? 'voice' : 'voices' }}
            <ChevronDown :size="11" :class="expanded[engine.id] ? 'rotate-180 transition-transform' : 'transition-transform'" />
          </button>
        </div>

        <!-- Download progress -->
        <div v-if="engine.downloading" class="mt-2">
          <div class="h-1 overflow-hidden rounded-full bg-surface-2">
            <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${percent(engine.id)}%` }" />
          </div>
          <div class="mt-1 flex justify-between text-[11px] text-text-muted">
            <span class="flex items-center gap-1">
              <Loader2 :size="10" class="animate-spin" />
              {{ engine.downloading.file }}
            </span>
            <span class="tabular-nums">
              {{ formatBytes(engine.downloading.downloaded) }} / {{ formatBytes(engine.downloading.total) }}
            </span>
          </div>
        </div>

        <!-- Voices (collapsed by default) -->
        <div v-if="expanded[engine.id]" class="mt-2.5 flex flex-wrap gap-1.5 border-t border-border pt-2.5">
          <div
            v-for="voice in engine.voices"
            :key="voice.id"
            class="flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-[11px]"
          >
            <span class="font-medium">{{ voice.name }}</span>
            <span class="text-text-muted">
              {{ voice.language.toUpperCase() }}<template v-if="voice.gender"> · {{ voice.gender }}</template>
            </span>
            <button
              class="flex h-5 w-5 items-center justify-center rounded-full bg-surface text-text-muted opacity-50"
              disabled
              title="Voice preview available after install"
            >
              <Play :size="10" />
            </button>
          </div>
        </div>
      </li>
    </ul>

    <!-- Other engines: hidden behind a toggle -->
    <div v-if="others.length > 0 && filteredCatalog.length > 0" class="mt-6">
      <button
        class="press flex items-center gap-1.5 text-xs font-semibold text-text-muted hover:text-text"
        :aria-expanded="showOthers"
        @click="showOthers = !showOthers"
      >
        <ChevronDown :size="14" :class="showOthers ? 'rotate-180 transition-transform' : 'transition-transform'" />
        {{ showOthers ? 'Hide other engines' : `Show other engines (${others.length})` }}
      </button>

      <ul v-if="showOthers" class="mt-3 flex flex-col gap-2.5">
        <li v-for="engine in others" :key="engine.id" class="card px-4 py-3">
          <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-center gap-2">
                <h2 class="truncate text-sm font-semibold">{{ engine.name }}</h2>
                <span v-if="installedInfo(engine.id)?.isDefault" class="chip chip-accent">
                  <Star :size="10" /> Default
                </span>
                <span v-if="engine.installed" class="chip chip-success">Installed</span>
                <span v-else-if="engine.downloading" class="chip chip-accent">
                  {{ percent(engine.id) }}%
                </span>
              </div>
              <p class="mt-0.5 truncate text-xs text-text-muted">{{ engine.description }}</p>
            </div>

            <div class="flex shrink-0 items-center gap-1.5">
              <template v-if="engine.installed">
                <button
                  v-if="!installedInfo(engine.id)?.isDefault"
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
                  title="Set as default"
                  aria-label="Set as default"
                  @click="handleSetDefault(engine.id)"
                >
                  <Star :size="14" />
                </button>
                <button
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
                  title="Delete engine"
                  aria-label="Delete engine"
                  @click="handleDelete(engine.id)"
                >
                  <Trash2 :size="14" />
                </button>
              </template>
              <template v-else-if="engine.downloading">
                <button
                  class="press flex h-8 items-center gap-1 rounded-full bg-surface-2 px-3 text-xs font-semibold text-text-muted hover:bg-danger/10 hover:text-danger"
                  @click="engines.cancel(engine.id)"
                >
                  <X :size="13" /> Cancel
                </button>
              </template>
              <template v-else>
                <button class="btn-primary press !px-3 !py-1.5 !text-xs" @click="handleDownload(engine.id)">
                  <Download :size="13" /> Install
                </button>
              </template>
            </div>
          </div>

          <div class="mt-2 flex flex-wrap items-center gap-1.5 text-[11px] text-text-muted">
            <span class="chip chip-muted uppercase">{{ engine.languages.join(' · ') }}</span>
            <span class="chip chip-muted">{{ formatBytes(engine.approxSize) }}</span>
            <span class="chip chip-muted">{{ engine.sampleRate / 1000 }} kHz</span>
            <span class="chip chip-muted uppercase">{{ engine.family }}</span>
            <button
              v-if="engine.voices.length"
              class="press flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-semibold text-text-muted hover:bg-surface-2 hover:text-text"
              :aria-expanded="!!expanded[engine.id]"
              @click="toggleVoices(engine.id)"
            >
              <Languages :size="11" />
              {{ engine.voices.length }} {{ engine.voices.length === 1 ? 'voice' : 'voices' }}
              <ChevronDown :size="11" :class="expanded[engine.id] ? 'rotate-180 transition-transform' : 'transition-transform'" />
            </button>
          </div>

          <div v-if="engine.downloading" class="mt-2">
            <div class="h-1 overflow-hidden rounded-full bg-surface-2">
              <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${percent(engine.id)}%` }" />
            </div>
            <div class="mt-1 flex justify-between text-[11px] text-text-muted">
              <span class="flex items-center gap-1">
                <Loader2 :size="10" class="animate-spin" />
                {{ engine.downloading.file }}
              </span>
              <span class="tabular-nums">
                {{ formatBytes(engine.downloading.downloaded) }} / {{ formatBytes(engine.downloading.total) }}
              </span>
            </div>
          </div>

          <div v-if="expanded[engine.id]" class="mt-2.5 flex flex-wrap gap-1.5 border-t border-border pt-2.5">
            <div
              v-for="voice in engine.voices"
              :key="voice.id"
              class="flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-[11px]"
            >
              <span class="font-medium">{{ voice.name }}</span>
              <span class="text-text-muted">
                {{ voice.language.toUpperCase() }}<template v-if="voice.gender"> · {{ voice.gender }}</template>
              </span>
              <button
                class="flex h-5 w-5 items-center justify-center rounded-full bg-surface text-text-muted opacity-50"
                disabled
                title="Voice preview available after install"
              >
                <Play :size="10" />
              </button>
            </div>
          </div>
        </li>
      </ul>
    </div>

    <p class="mt-6 flex items-center gap-1.5 text-[11px] text-text-muted">
      <Check :size="12" /> Engines run fully on this device. Install adds the model files to app storage; models stay in the catalog after deletion so you can reinstall anytime.
    </p>
  </div>
</template>
