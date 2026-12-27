<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowRight, Check, Download, Globe, Languages, X } from 'lucide-vue-next'
import { useEnginesStore } from '@/stores/engines'
import { formatBytes } from '@/lib/format'
import EngineVoices from '@/components/engines/EngineVoices.vue'
import type { CatalogEntry } from '@/lib/types'

const router = useRouter()
const engines = useEnginesStore()

const step = ref<'language' | 'engines' | 'ready'>('language')
const selectedLanguages = ref<string[]>(['id'])
const starting = ref(false)
const error = ref<string | null>(null)

onMounted(async () => {
  await engines.loadAll()
  await engines.attachListeners()
  if (engines.hasEngine) step.value = 'ready'
})

const languageOptions = [
  { code: 'id', label: 'Bahasa Indonesia', hint: 'Supertonic 3 voice', icon: Languages },
  { code: 'en', label: 'English', hint: 'Supertonic 3 voice', icon: Globe },
]

function toggleLanguage(code: string) {
  if (selectedLanguages.value.includes(code)) {
    if (selectedLanguages.value.length === 1) return
    selectedLanguages.value = selectedLanguages.value.filter((c) => c !== code)
  } else {
    selectedLanguages.value = [...selectedLanguages.value, code]
  }
}

/** The recommended engine (Supertonic) covers every language the app speaks. */
const recommended = computed<CatalogEntry[]>(() =>
  engines.catalog.filter(
    (e) => e.recommended && e.languages.some((l) => selectedLanguages.value.includes(l)),
  ),
)

const downloadingCount = computed(() => Object.keys(engines.downloads).length)

async function downloadAll() {
  error.value = null
  starting.value = true
  try {
    const wanted = recommended.value.filter((e) => !engines.installedIds.has(e.id))
    for (const engine of wanted) {
      await engines.download(engine.id)
    }
    // Downloads are detached on the backend: wait until they report installed
    // (via the engine-installed listener) or fail, polling the store.
    const deadline = Date.now() + 15 * 60 * 1000
    while (Date.now() < deadline) {
      const pending = wanted.filter((e) => !engines.installedIds.has(e.id))
      if (pending.length === 0) break
      if (pending.every((e) => !engines.downloads[e.id])) {
        throw new Error('download failed')
      }
      await new Promise((r) => window.setTimeout(r, 1500))
      await engines.loadInstalled()
    }
    if (wanted.some((e) => !engines.installedIds.has(e.id))) {
      throw new Error('download timed out')
    }
    step.value = 'ready'
  } catch (e) {
    error.value = String(e)
  } finally {
    starting.value = false
  }
}

async function skip() {
  await engines.finishSetup()
  router.push('/')
}

async function finish() {
  await engines.finishSetup()
  router.push('/')
}

function percent(engineId: string) {
  const p = engines.downloads[engineId]
  if (!p || !p.total) return 0
  return Math.min(100, Math.round((p.downloaded / p.total) * 100))
}
</script>

<template>
  <div class="mx-auto w-full max-w-3xl px-4 py-8 md:px-8 md:py-14">
    <!-- progress -->
    <div class="mb-8 flex items-center gap-2">
      <span
        v-for="(s, i) in ['language', 'engines', 'ready'] as const"
        :key="s"
        class="h-1.5 flex-1 rounded-full"
        :class="['language', 'engines', 'ready'].indexOf(step) >= i ? 'bg-marmalade' : 'bg-surface-2'"
      />
    </div>

    <!-- Step 1: language -->
    <section v-if="step === 'language'" class="rise">
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <Download :size="26" :stroke-width="1.8" />
      </div>
      <h1 class="font-display mt-5 text-4xl font-semibold tracking-tight">Welcome to Lips</h1>
      <p class="mt-2 max-w-lg text-sm leading-relaxed text-text-muted">
        Turn novels into audiobooks on this phone. Which languages do you read most? That picks the voices to install.
      </p>

      <div class="mt-6 grid gap-3 sm:grid-cols-2">
        <button
          v-for="lang in languageOptions"
          :key="lang.code"
          class="press flex items-center gap-3 rounded-3xl border p-4 text-left"
          :class="
            selectedLanguages.includes(lang.code)
              ? 'border-marmalade bg-marmalade/10'
              : 'border-border bg-surface hover:border-marmalade/50'
          "
          @click="toggleLanguage(lang.code)"
        >
          <div
            class="flex h-11 w-11 items-center justify-center rounded-2xl"
            :class="selectedLanguages.includes(lang.code) ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted'"
          >
            <component :is="lang.icon" :size="20" :stroke-width="1.8" />
          </div>
          <div class="min-w-0 flex-1">
            <div class="font-semibold">{{ lang.label }}</div>
            <div class="text-xs text-text-muted">{{ lang.hint }}</div>
          </div>
          <Check v-if="selectedLanguages.includes(lang.code)" :size="18" class="text-marmalade-600" />
        </button>
      </div>

      <div class="mt-8 flex items-center justify-between">
        <button class="press text-sm font-medium text-text-muted hover:text-text" @click="skip">Skip for now</button>
        <button class="btn-primary press" @click="step = 'engines'">
          Continue <ArrowRight :size="17" />
        </button>
      </div>
    </section>

    <!-- Step 2: engines -->
    <section v-else-if="step === 'engines'" class="rise">
      <h1 class="font-display text-3xl font-semibold tracking-tight">Pick your voices</h1>
      <p class="mt-1 text-sm text-text-muted">
        Voices are downloaded from Hugging Face and stored on this phone. You can add or remove them later in Engines.
      </p>

      <ul class="mt-6 flex flex-col gap-3">
        <li v-for="engine in recommended" :key="engine.id" class="card p-4">
          <div class="flex items-start gap-3">
            <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
              <Download :size="20" :stroke-width="1.8" />
            </div>
            <div class="min-w-0 flex-1">
              <div class="font-semibold">{{ engine.name }}</div>
              <div class="mt-0.5 text-xs text-text-muted">
                {{ engine.languages.join(', ').toUpperCase() }} · {{ formatBytes(engine.approxSize) }} · {{ engine.sampleRate }} Hz
              </div>
            </div>
            <span v-if="engines.installedIds.has(engine.id)" class="chip chip-success">
              <Check :size="12" /> Installed
            </span>
            <button
              v-else-if="engines.downloads[engine.id]"
              class="chip chip-muted press"
              @click="engines.cancel(engine.id)"
            >
              <X :size="12" /> Cancel
            </button>
          </div>

          <div v-if="engines.downloads[engine.id]" class="mt-3">
            <div class="h-1.5 overflow-hidden rounded-full bg-surface-2">
              <div class="h-full rounded-full bg-marmalade transition-all" :style="{ width: `${percent(engine.id)}%` }" />
            </div>
            <div class="mt-1 flex justify-between text-[11px] text-text-muted">
              <span>{{ engines.downloads[engine.id]?.file }}</span>
              <span class="tabular-nums">
                {{ formatBytes(engines.downloads[engine.id]?.downloaded) }} /
                {{ formatBytes(engines.downloads[engine.id]?.total) }}
              </span>
            </div>
          </div>

          <div v-if="engines.installedIds.has(engine.id)" class="mt-3 border-t border-border pt-3">
            <div class="mb-1.5 text-[11px] font-semibold text-text-muted">Pick a voice</div>
            <EngineVoices
              :engine-id="engine.id"
              :installed="true"
              :catalog-voices="engine.voices"
            />
          </div>
        </li>
      </ul>

      <p v-if="recommended.length === 0" class="mt-6 rounded-2xl border border-dashed border-border px-4 py-6 text-sm text-text-muted">
        No voice matches the languages you picked yet.
      </p>

      <p v-if="error" class="mt-4 rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">{{ error }}</p>

      <div class="mt-8 flex items-center justify-between">
        <button class="press text-sm font-medium text-text-muted hover:text-text" @click="step = 'language'">
          Back
        </button>
        <div class="flex items-center gap-2">
          <button class="press text-sm font-medium text-text-muted hover:text-text" @click="skip">Skip</button>
          <button class="btn-primary press" :disabled="starting || downloadingCount > 0" @click="downloadAll">
            <Download :size="17" />
            {{ starting || downloadingCount > 0 ? 'Downloading…' : 'Download & continue' }}
          </button>
        </div>
      </div>
    </section>

    <!-- Step 3: ready -->
    <section v-else class="rise flex flex-col items-center text-center">
      <div class="flex h-16 w-16 items-center justify-center rounded-full bg-success/15 text-success">
        <Check :size="32" :stroke-width="2.5" />
      </div>
      <h1 class="font-display mt-5 text-4xl font-semibold tracking-tight">Ready</h1>
      <p class="mt-2 max-w-md text-sm text-text-muted">
        {{
          engines.hasEngine
            ? 'Voices are installed. Add a novel, create a volume, add a chapter, then press Make chapter audio.'
            : 'You can look around now. Generating stays disabled until you install a voice in Engines.'
        }}
      </p>
      <button class="btn-primary press mt-8" @click="finish">
        Go to Library <ArrowRight :size="17" />
      </button>
    </section>
  </div>
</template>
