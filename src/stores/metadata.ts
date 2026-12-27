import { defineStore } from 'pinia'
import { ref } from 'vue'
import { call, isTauri } from '@/lib/tauri'
import { logger } from '@/lib/logger'
import type { MetadataSourceInfo, MetadataSuggestion } from '@/lib/types'

const DEBOUNCE_MS = 400

/**
 * Metadata suggestion search for the add/edit novel dialog.
 * Requests are debounced and sequence-numbered so a slow response for an
 * older query can never overwrite the results of a newer one.
 */
export const useMetadataStore = defineStore('metadata', () => {
  const query = ref('')
  const results = ref<MetadataSuggestion[]>([])
  const loading = ref(false)
  const searched = ref(false)
  const error = ref<string | null>(null)
  const selected = ref<MetadataSuggestion | null>(null)
  const sources = ref<MetadataSourceInfo[]>([])
  const sourcesLoaded = ref(false)

  let debounceTimer: number | null = null
  let requestSeq = 0

  async function loadSources() {
    if (sourcesLoaded.value || !isTauri()) return
    try {
      sources.value = await call<MetadataSourceInfo[]>('metadata_sources')
      sourcesLoaded.value = true
    } catch (e) {
      logger.warn('lips::metadata', 'failed to load metadata sources', { error: String(e) })
    }
  }

  async function searchNow(text: string) {
    const trimmed = text.trim()
    const seq = ++requestSeq
    if (trimmed.length < 2) {
      results.value = []
      searched.value = false
      loading.value = false
      error.value = null
      return
    }
    if (!isTauri()) return
    loading.value = true
    error.value = null
    try {
      await loadSources()
      const found = await call<MetadataSuggestion[]>('metadata_search', {
        query: trimmed,
        limit: 15,
        sources: null,
      })
      if (seq !== requestSeq) return // stale response: a newer query is in flight
      results.value = found
      searched.value = true
      logger.debug('lips::metadata', 'suggestions loaded', {
        query: trimmed,
        count: found.length,
      })
    } catch (e) {
      if (seq !== requestSeq) return
      error.value = String(e)
      results.value = []
      searched.value = true
      logger.error('lips::metadata', 'metadata search failed', {
        query: trimmed,
        error: String(e),
      })
    } finally {
      if (seq === requestSeq) loading.value = false
    }
  }

  function onQueryInput(text: string) {
    query.value = text
    if (debounceTimer !== null) window.clearTimeout(debounceTimer)
    debounceTimer = window.setTimeout(() => {
      debounceTimer = null
      void searchNow(text)
    }, DEBOUNCE_MS)
  }

  function select(suggestion: MetadataSuggestion) {
    selected.value = suggestion
    logger.info('lips::metadata', 'suggestion selected', {
      id: suggestion.id,
      source: suggestion.source,
      title: suggestion.title,
      hasCover: suggestion.coverUrl !== null,
    })
  }

  function clearSelection() {
    selected.value = null
  }

  function reset() {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer)
      debounceTimer = null
    }
    requestSeq += 1
    query.value = ''
    results.value = []
    loading.value = false
    searched.value = false
    error.value = null
    selected.value = null
  }

  return {
    query,
    results,
    loading,
    searched,
    error,
    selected,
    sources,
    loadSources,
    searchNow,
    onQueryInput,
    select,
    clearSelection,
    reset,
  }
})
