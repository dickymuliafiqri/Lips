import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { convertFileSrc } from '@tauri-apps/api/core'
import { call, isTauri } from '@/lib/tauri'
import { logger } from '@/lib/logger'
import { nativeStartKeepAlive, nativeStopKeepAlive } from '@/lib/nativePlayer'
import type {
  CatalogEntry,
  DownloadProgress,
  EngineVoiceInfo,
  InstalledEngine,
  SetupState,
} from '@/lib/types'

export const useEnginesStore = defineStore('engines', () => {
  const catalog = ref<CatalogEntry[]>([])
  const installed = ref<InstalledEngine[]>([])
  const downloads = ref<Record<string, DownloadProgress>>({})
  const setupState = ref<SetupState>({ setupDone: false, hasEngine: false })
  const loading = ref(false)
  const error = ref<string | null>(null)
  /** Voices per engine id, loaded on demand. */
  const voices = ref<Record<string, EngineVoiceInfo[]>>({})

  let unlisteners: UnlistenFn[] = []

  const installedIds = computed(() => new Set(installed.value.map((e) => e.id)))
  const defaultEngine = computed(() => installed.value.find((e) => e.isDefault) ?? null)
  const hasEngine = computed(() => installed.value.length > 0)

  function catalogWithState() {
    return catalog.value.map((entry) => ({
      ...entry,
      installed: entry.installed || installedIds.value.has(entry.id),
      downloading: downloads.value[entry.id] ?? null,
    }))
  }

  async function loadCatalog() {
    catalog.value = await call<CatalogEntry[]>('list_catalog')
  }

  async function loadInstalled() {
    installed.value = await call<InstalledEngine[]>('list_installed_engines')
  }

  async function loadSetupState() {
    setupState.value = await call<SetupState>('get_setup_state')
    return setupState.value
  }

  async function loadAll() {
    if (!isTauri()) return
    loading.value = true
    error.value = null
    try {
      await Promise.all([loadCatalog(), loadInstalled(), loadSetupState()])
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  async function download(engineId: string) {
    if (downloads.value[engineId]) return
    logger.notice('lips::engines', 'engine download requested', { engineId })
    downloads.value[engineId] = { engineId, file: 'model', downloaded: 0, total: 0 }
    nativeStartKeepAlive('Downloading voice…')
    try {
      // Detached on the backend: returns as soon as the download spawns.
      // Completion arrives via `engine-installed` / `engine-download-failed`.
      await call<string>('download_engine', { engineId })
    } catch (e) {
      logger.error('lips::engines', 'engine download failed to start', { engineId, error: String(e) })
      delete downloads.value[engineId]
      nativeStopKeepAlive()
      throw e
    }
  }

  async function cancel(engineId: string) {
    logger.info('lips::engines', 'engine download cancelled', { engineId })
    await call<void>('cancel_download', { engineId })
  }

  async function remove(engineId: string) {
    logger.notice('lips::engines', 'engine removed', { engineId })
    await call<void>('delete_engine', { engineId })
    await Promise.all([loadCatalog(), loadInstalled()])
  }

  async function setDefault(engineId: string) {
    logger.info('lips::engines', 'default engine changed', { engineId })
    await call<void>('set_default_engine', { engineId })
    await loadInstalled()
  }

  /** Loads (or reloads) the voice list of an installed engine. */
  async function loadVoices(engineId: string) {
    if (!engineId || !isTauri()) return []
    try {
      const list = await call<EngineVoiceInfo[]>('list_engine_voices', { engineId })
      voices.value = { ...voices.value, [engineId]: list }
      return list
    } catch (e) {
      logger.warn('lips::engines', 'failed to load engine voices', {
        engineId,
        error: String(e),
      })
      return []
    }
  }

  /** Saves the preferred voice for an engine and refreshes its list. */
  async function setDefaultVoice(engineId: string, voiceId: string) {
    logger.info('lips::engines', 'default voice changed', { engineId, voiceId })
    await call<void>('set_default_voice', { engineId, voiceId })
    await loadVoices(engineId)
  }

  /**
   * Synthesizes a short sample of a voice and plays it.
   * Returns false when the preview failed (the error is logged).
   */
  async function previewVoice(engineId: string, voiceId: string): Promise<boolean> {
    if (!isTauri()) return false
    try {
      const result = await call<{ audioFile: string; durationMs: number }>('preview_voice', {
        engineId,
        voiceId,
      })
      const audio = new Audio(`${convertFileSrc(result.audioFile)}?t=${Date.now()}`)
      await audio.play()
      logger.info('lips::engines', 'voice preview played', {
        engineId,
        voiceId,
        durationMs: result.durationMs,
      })
      return true
    } catch (e) {
      logger.warn('lips::engines', 'voice preview failed', { engineId, voiceId, error: String(e) })
      return false
    }
  }

  async function finishSetup() {
    await call<void>('set_setup_done', { done: true })
    setupState.value = { ...setupState.value, setupDone: true }
  }

  async function attachListeners() {
    if (!isTauri() || unlisteners.length > 0) return
    unlisteners = await Promise.all([
      listen<DownloadProgress>('engine-download-progress', (event) => {
        downloads.value[event.payload.engineId] = event.payload
      }),
      listen<unknown>('engine-download-failed', (event) => {
        const payload = event.payload as { engineId?: string; error?: string } | null
        logger.error('lips::engines', 'engine download failed', {
          engineId: payload?.engineId ?? null,
          error: payload?.error ?? 'unknown',
        })
        if (payload?.engineId) delete downloads.value[payload.engineId]
        else downloads.value = {}
        nativeStopKeepAlive()
      }),
      listen<string>('engine-installed', (event) => {
        logger.notice('lips::engines', 'engine installed', { engineId: event.payload })
        delete downloads.value[event.payload]
        nativeStopKeepAlive()
        void Promise.all([loadCatalog(), loadInstalled()])
      }),
    ])
  }

  function detachListeners() {
    unlisteners.forEach((unlisten) => unlisten())
    unlisteners = []
  }

  return {
    catalog,
    installed,
    downloads,
    setupState,
    loading,
    error,
    voices,
    installedIds,
    defaultEngine,
    hasEngine,
    catalogWithState,
    loadCatalog,
    loadInstalled,
    loadSetupState,
    loadAll,
    download,
    cancel,
    remove,
    setDefault,
    loadVoices,
    setDefaultVoice,
    previewVoice,
    finishSetup,
    attachListeners,
    detachListeners,
  }
})
