<script setup lang="ts">
import { computed } from 'vue'
import { Loader2, Search, X } from 'lucide-vue-next'
import { useMetadataStore } from '@/stores/metadata'
import type { MetadataSuggestion } from '@/lib/types'

/**
 * Title input with live metadata suggestions. Picking one emits the
 * suggestion so the parent can fill title/author/cover.
 */
const props = defineProps<{
  modelValue: string
  selectedId?: string | null
  placeholder?: string
}>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
  select: [suggestion: MetadataSuggestion]
  clear: []
}>()

const metadata = useMetadataStore()

const sourceLabel: Record<string, string> = {
  openlibrary: 'Open Library',
  anilist: 'AniList',
  webnovel: 'WebNovel',
}

const hasSelection = computed(() => Boolean(props.selectedId))
const showList = computed(
  () => !hasSelection.value && (metadata.results.length > 0 || metadata.loading || metadata.searched),
)

function onInput(event: Event) {
  const value = (event.target as HTMLInputElement).value
  emit('update:modelValue', value)
  metadata.onQueryInput(value)
}

function pick(suggestion: MetadataSuggestion) {
  emit('select', suggestion)
  metadata.select(suggestion)
}

function clear() {
  emit('clear')
  metadata.clearSelection()
}
</script>

<template>
  <div>
    <div class="relative">
      <Search :size="15" class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
      <input
        :value="modelValue"
        class="field !pl-9"
        :placeholder="placeholder ?? 'Search a title to fill in cover, author and synopsis…'"
        autocomplete="off"
        @input="onInput"
      />
      <Loader2
        v-if="metadata.loading"
        :size="15"
        class="absolute right-3 top-1/2 -translate-y-1/2 animate-spin text-text-muted"
      />
      <button
        v-else-if="hasSelection"
        class="absolute right-2 top-1/2 -translate-y-1/2 rounded-full p-1.5 text-text-muted hover:bg-surface-2"
        title="Remove metadata"
        aria-label="Remove selected metadata"
        @click="clear"
      >
        <X :size="14" />
      </button>
    </div>

    <div v-if="showList" class="mt-2 overflow-hidden rounded-2xl border border-border bg-surface">
      <div v-if="metadata.loading && metadata.results.length === 0" class="px-4 py-3 text-xs text-text-muted">
        Searching…
      </div>
      <div
        v-else-if="metadata.error"
        class="px-4 py-3 text-xs text-danger"
      >
        Search failed: {{ metadata.error }}
      </div>
      <div
        v-else-if="metadata.results.length === 0 && metadata.searched"
        class="px-4 py-3 text-xs text-text-muted"
      >
        No matches. You can still type the title and author yourself.
      </div>
      <button
        v-for="suggestion in metadata.results"
        :key="suggestion.id"
        class="flex w-full items-center gap-3 border-b border-border/60 px-3 py-2 text-left last:border-b-0 hover:bg-surface-2/60"
        @click="pick(suggestion)"
      >
        <img
          v-if="suggestion.coverUrl"
          :src="suggestion.coverUrl"
          alt=""
          class="h-14 w-10 shrink-0 rounded object-cover"
          loading="lazy"
        />
        <div
          v-else
          class="flex h-14 w-10 shrink-0 items-center justify-center rounded bg-surface-2 text-[10px] text-text-muted"
        >
          no cover
        </div>
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm font-medium">{{ suggestion.title }}</div>
          <div class="truncate text-xs text-text-muted">
            {{ suggestion.author || 'Unknown author' }}
            <template v-if="suggestion.year"> · {{ suggestion.year }}</template>
          </div>
          <div v-if="suggestion.titleOriginal" class="truncate text-[11px] text-text-muted">
            {{ suggestion.titleOriginal }}
          </div>
        </div>
        <span class="shrink-0 rounded-full bg-surface-2 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-text-muted">
          {{ sourceLabel[suggestion.source] ?? suggestion.source }}
        </span>
      </button>
      <div v-if="metadata.sources.length > 0" class="border-t border-border px-3 py-1.5 text-[10px] text-text-muted">
        Sources:
        <a
          v-for="source in metadata.sources"
          :key="source.id"
          :href="source.docsUrl"
          target="_blank"
          rel="noreferrer"
          class="ml-1 underline decoration-dotted"
          >{{ source.name }}</a
        >
      </div>
    </div>
  </div>
</template>
