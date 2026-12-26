<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { ArrowRight, Check, Download, Globe, Languages, Sparkles, X } from 'lucide-vue-next'
import { useEnginesStore } from '@/stores/engines'
import { formatBytes } from '@/lib/format'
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
  { code: 'id', label: 'Bahasa Indonesia', hint: 'Piper news_tts voice', icon: Languages },
  { code: 'en', label: 'English', hint: 'Piper lessac voice', icon: Globe },
]

function toggleLanguage(code: string) {
  if (selectedLanguages.value.includes(code)) {
    if (selectedLanguages.value.length === 1) return
    selectedLanguages.value = selectedLanguages.value.filter((c) => c !== code)
  } else {
    selectedLanguages.value = [...selectedLanguages.value, code]
  }
}

const recommended = computed<CatalogEntry[]>(() =>
  engines.catalog.filter((e) => e.languages.some((l) => selectedLanguages.value.includes(l))),
)

const downloadingCount = computed(() => Object.keys(engines.downloads).length)

async function downloadAll() {
  error.value = null
  starting.value = true
  try {
    for (const engine of recommended.value) {
      if (engines.installedIds.has(engine.id)) continue
      await engines.download(engine.id)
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
    <!-- progress dots -->
    <div class="mb-8 flex items-center gap-2">
      <span
        v-for="(s, i) in ['language', 'engines', 'ready'] as const"
        :key="s"
        class="h-1.5 flex-1 rounded-full"
        :class="
          ['language', 'engines', 'ready'].indexOf(step) >= i ? 'bg-marmalade' : 'bg-surface-2'
        "
      />
    </div>

    <!-- Step 1: language -->
    <section v-if="step === 'language'">
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <Sparkles :size="28" />
      </div>
      <h1 class="mt-5 text-3xl font-bold tracking-tight">Welcome to Lips</h1>
      <p class="mt-2 max-w-lg text-sm text-text-muted">
        Turn your novels into audiobooks, fully on this device. First, which languages do you read
        most? This picks the voices to install.
      </p>

      <div class="mt-6 grid gap-3 sm:grid-cols-2">
        <button
          v-for="lang in languageOptions"
          :key="lang.code"
          class="flex items-center gap-3 rounded-3xl border p-4 text-left transition-colors"
          :class="
            selectedLanguages.includes(lang.code)
              ? 'border-marmalade bg-marmalade/10'
              : 'border-border bg-surface hover:border-marmalade/50'
          "
          @click="toggleLanguage(lang.code)"
        >
          <div
            class="flex h-11 w-11 items-center justify-center rounded-2xl"
            :class="
              selectedLanguages.includes(lang.code)
                ? 'bg-marmalade text-[#241500]'
                : 'bg-surface-2 text-text-muted'
            "
          >
            <component :is="lang.icon" :size="20" />
          </div>
          <div class="min-w-0 flex-1">
            <div class="font-semibold">{{ lang.label }}</div>
            <div class="text-xs text-text-muted">{{ lang.hint }}</div>
          </div>
          <Check v-if="selectedLanguages.includes(lang.code)" :size="18" class="text-marmalade-600" />
        </button>
      </div>

      <div class="mt-8 flex items-center justify-between">
        <button class="text-sm font-medium text-text-muted hover:text-text" @click="skip">Skip for now</button>
        <button
          class="flex items-center gap-2 rounded-full bg-marmalade px-5 py-2.5 text-sm font-semibold text-[#241500]"
          @click="step = 'engines'"
        >
          Continue <ArrowRight :size="17" />
        </button>
      </div>
    </section>

    <!-- Step 2: engines -->
    <section v-else-if="step === 'engines'">
      <h1 class="text-2xl font-bold tracking-tight">Recommended voices</h1>
      <p class="mt-1 text-sm text-text-muted">
        Models are downloaded from Hugging Face and stored on this device. You can add or remove
        them later in Models.
      </p>

      <ul class="mt-6 flex flex-col gap-3">
        <li
          v-for="engine in recommended"
          :key="engine.id"
          class="rounded-3xl border border-border bg-surface p-4"
        >
          <div class="flex items-start gap-3">
            <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
              <Download :size="20" />
            </div>
            <div class="min-w-0 flex-1">
              <div class="font-semibold">{{ engine.name }}</div>
              <div class="text-xs text-text-muted">
                {{ engine.languages.join(', ').toUpperCase() }} · {{ formatBytes(engine.approxSize) }} · {{ engine.sampleRate }} Hz
              </div>
            </div>
            <span
              v-if="engines.installedIds.has(engine.id)"
              class="flex items-center gap-1 rounded-full bg-success/15 px-2.5 py-1 text-xs font-medium text-success"
            >
              <Check :size="12" /> Installed
            </span>
            <button
              v-else-if="engines.downloads[engine.id]"
              class="flex items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-text-muted"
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
              <span>
                {{ formatBytes(engines.downloads[engine.id]?.downloaded) }} /
                {{ formatBytes(engines.downloads[engine.id]?.total) }}
              </span>
            </div>
          </div>
        </li>
      </ul>

      <p v-if="error" class="mt-4 rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">{{ error }}</p>

      <div class="mt-8 flex items-center justify-between">
        <button class="text-sm font-medium text-text-muted hover:text-text" @click="step = 'language'">
          Back
        </button>
        <div class="flex items-center gap-2">
          <button class="text-sm font-medium text-text-muted hover:text-text" @click="skip">Skip</button>
          <button
            class="flex items-center gap-2 rounded-full bg-marmalade px-5 py-2.5 text-sm font-semibold text-[#241500] disabled:opacity-50"
            :disabled="starting || downloadingCount > 0"
            @click="downloadAll"
          >
            <Download :size="17" />
            {{ starting || downloadingCount > 0 ? 'Downloading…' : 'Download & continue' }}
          </button>
        </div>
      </div>
    </section>

    <!-- Step 3: ready -->
    <section v-else class="flex flex-col items-center text-center">
      <div class="flex h-16 w-16 items-center justify-center rounded-full bg-success/15 text-success">
        <Check :size="32" :stroke-width="2.5" />
      </div>
      <h1 class="mt-5 text-3xl font-bold tracking-tight">Ready</h1>
      <p class="mt-2 max-w-md text-sm text-text-muted">
        {{
          engines.hasEngine
            ? 'Voices are installed. Import your first chapter and hit Generate.'
            : 'You can explore now. Generate stays disabled until you install a voice in Models.'
        }}
      </p>
      <button
        class="mt-8 flex items-center gap-2 rounded-full bg-marmalade px-6 py-3 text-sm font-semibold text-[#241500]"
        @click="finish"
      >
        Go to Library <ArrowRight :size="17" />
      </button>
    </section>
  </div>
</template>
