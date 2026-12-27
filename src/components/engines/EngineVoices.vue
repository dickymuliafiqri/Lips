<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Loader2, Play, Star } from 'lucide-vue-next'
import { useEnginesStore } from '@/stores/engines'
import type { EngineVoice, EngineVoiceInfo } from '@/lib/types'

/**
 * Voice list of one engine. When the engine is installed the voices come
 * from the backend (with availability + saved default) and each voice can be
 * previewed and set as default. Before install the catalog voices are shown
 * read-only.
 */
const props = defineProps<{
  engineId: string
  installed: boolean
  catalogVoices: EngineVoice[]
}>()

const engines = useEnginesStore()
const loading = ref(false)
const playingId = ref<string | null>(null)
const message = ref<string | null>(null)
let messageTimer: number | null = null

function flash(text: string) {
  message.value = text
  if (messageTimer !== null) window.clearTimeout(messageTimer)
  messageTimer = window.setTimeout(() => {
    message.value = null
    messageTimer = null
  }, 3500)
}

async function refresh() {
  if (!props.installed) return
  loading.value = true
  try {
    await engines.loadVoices(props.engineId)
  } finally {
    loading.value = false
  }
}

watch(
  () => [props.engineId, props.installed],
  () => {
    void refresh()
  },
  { immediate: true },
)

const voices = computed<EngineVoiceInfo[]>(() => {
  if (props.installed) {
    const loaded = engines.voices[props.engineId]
    if (loaded && loaded.length > 0) return loaded
  }
  return props.catalogVoices.map((v) => ({
    ...v,
    isDefault: false,
    isAvailable: false,
  }))
})

const hasMultiple = computed(() => voices.value.length > 1)

async function setDefault(voice: EngineVoiceInfo) {
  if (!props.installed || voice.isDefault) return
  try {
    await engines.setDefaultVoice(props.engineId, voice.id)
    flash(`${voice.name} is now the default voice`)
  } catch (e) {
    flash(String(e))
  }
}

async function preview(voice: EngineVoiceInfo) {
  if (!props.installed || playingId.value) return
  if (!voice.isAvailable) {
    flash('This voice file is missing. Reinstall the engine.')
    return
  }
  playingId.value = voice.id
  message.value = null
  try {
    const ok = await engines.previewVoice(props.engineId, voice.id)
    if (!ok) flash('Preview failed (maybe generation is running or requested too fast)')
  } finally {
    playingId.value = null
  }
}
</script>

<template>
  <div>
    <div class="flex flex-wrap gap-1.5">
      <div
        v-for="voice in voices"
        :key="voice.id"
        class="flex items-center gap-1 rounded-full border px-2.5 py-1 text-[11px]"
        :class="
          voice.isDefault && installed
            ? 'border-marmalade bg-marmalade/10'
            : 'border-transparent bg-surface-2'
        "
      >
        <button
          v-if="installed && hasMultiple"
          class="press flex items-center gap-1 font-medium text-text"
          :title="voice.isDefault ? 'Default voice' : `Use ${voice.name} as default`"
          :disabled="voice.isDefault"
          @click="setDefault(voice)"
        >
          <Star
            :size="11"
            :fill="voice.isDefault ? 'currentColor' : 'none'"
            :class="voice.isDefault ? 'text-marmalade-600' : 'text-text-muted'"
          />
          {{ voice.name }}
        </button>
        <span v-else class="font-medium text-text">{{ voice.name }}</span>
        <span class="text-text-muted">
          {{ voice.language === 'multi' ? 'ID/EN' : voice.language.toUpperCase()
          }}<template v-if="voice.gender"> · {{ voice.gender }}</template>
        </span>
        <button
          class="press ml-0.5 flex h-5 w-5 items-center justify-center rounded-full"
          :class="
            installed && voice.isAvailable
              ? 'bg-surface text-text-muted hover:text-text'
              : 'bg-surface text-text-muted opacity-40'
          "
          :disabled="!installed || !voice.isAvailable || playingId !== null"
          :title="
            !installed
              ? 'Preview is available after installing'
              : !voice.isAvailable
                ? 'Voice file missing'
                : `Preview ${voice.name}`
          "
          :aria-label="`Preview ${voice.name}`"
          @click="preview(voice)"
        >
          <Loader2 v-if="playingId === voice.id" :size="10" class="animate-spin" />
          <Play v-else :size="10" />
        </button>
      </div>
    </div>
    <p v-if="installed && hasMultiple" class="mt-1.5 text-[11px] text-text-muted">
      Tap the star to pick the default voice, the play button to hear a sample.
      <template v-if="engineId === 'supertonic-3'">Every voice reads both Indonesian and English; only the timbre differs.</template>
    </p>
    <p v-if="message" class="mt-1 text-[11px] text-marmalade-700 dark:text-marmalade-300">{{ message }}</p>
    <p v-if="loading && installed && voices.length === 0" class="mt-1 text-[11px] text-text-muted">
      Loading voices…
    </p>
  </div>
</template>
