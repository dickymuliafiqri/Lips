import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { logger } from '@/lib/logger'
import {
  cancelUpdateDownload,
  canNativeInstall,
  checkForUpdate,
  downloadUpdate,
  nativeCanInstallApk,
  nativeInstallApk,
  nativeStartUpdateService,
  nativeStopUpdateService,
} from '@/lib/updater'
import type { UpdateInfo } from '@/lib/types'

const LAST_CHECK_KEY = 'lips.update.lastCheck'
const LAST_NOTIFIED_KEY = 'lips.update.lastNotified'
const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000

export type UpdateStatus =
  | 'idle'
  | 'checking'
  | 'available'
  | 'up-to-date'
  | 'downloading'
  | 'ready'
  | 'error'

/**
 * Auto update state machine.
 * - `check()` asks the Rust backend for the latest GitHub release.
 * - `checkOnStartup()` runs at most once per 24 h and only when online.
 * - `download()` streams the APK (native service keeps it alive) and then
 *   `install()` hands the file to Android's installer.
 */
export const useUpdateStore = defineStore('update', () => {
  const status = ref<UpdateStatus>('idle')
  const info = ref<UpdateInfo | null>(null)
  const error = ref<string | null>(null)
  const downloaded = ref(0)
  const total = ref(0)
  const downloadedPath = ref<string | null>(null)
  const downloadedSha = ref<string | null>(null)
  const dialogOpen = ref(false)

  const percent = computed(() => {
    if (!total.value) return 0
    return Math.min(100, Math.round((downloaded.value / total.value) * 100))
  })

  const updateAvailable = computed(() => info.value?.updateAvailable === true)
  /** Unseen update: shown as a dot on the Settings nav and on the Library. */
  const hasUnseenUpdate = computed(() => {
    if (!info.value?.updateAvailable) return false
    try {
      return localStorage.getItem(LAST_NOTIFIED_KEY) !== info.value.latestVersion
    } catch {
      return true
    }
  })

  function markNotified() {
    if (!info.value) return
    try {
      localStorage.setItem(LAST_NOTIFIED_KEY, info.value.latestVersion)
    } catch {
      /* ignore */
    }
  }

  async function check(): Promise<UpdateInfo | null> {
    if (status.value === 'checking' || status.value === 'downloading') return info.value
    status.value = 'checking'
    error.value = null
    try {
      const result = await checkForUpdate()
      info.value = result
      status.value = result.updateAvailable ? 'available' : 'up-to-date'
      try {
        localStorage.setItem(LAST_CHECK_KEY, String(Date.now()))
      } catch {
        /* ignore */
      }
      logger.info('lips::update', 'update check', {
        current: result.currentVersion,
        latest: result.latestVersion,
        available: result.updateAvailable,
      })
      return result
    } catch (e) {
      error.value = String(e)
      status.value = 'error'
      logger.warn('lips::update', 'update check failed', { error: String(e) })
      return null
    }
  }

  /** Runs a check only if the last one is older than 24 h and online. */
  async function checkOnStartup() {
    if (typeof navigator !== 'undefined' && navigator.onLine === false) return
    try {
      const last = Number(localStorage.getItem(LAST_CHECK_KEY) ?? '0')
      if (Date.now() - last < CHECK_INTERVAL_MS) return
    } catch {
      /* ignore */
    }
    await check()
  }

  async function download(): Promise<boolean> {
    if (!info.value || status.value === 'downloading') return false
    status.value = 'downloading'
    error.value = null
    downloaded.value = 0
    total.value = info.value.apkSize
    nativeStartUpdateService('Downloading update…')
    let unlisten: (() => void) | null = null
    try {
      const { result, unlisten: off } = await downloadUpdate(info.value.apkUrl, (progress) => {
        downloaded.value = progress.downloaded
        total.value = progress.total || info.value?.apkSize || progress.downloaded
        nativeStartUpdateService(`Downloading update… ${Math.round((progress.downloaded / (progress.total || progress.downloaded)) * 100)}%`)
      })
      unlisten = off
      const done = await result
      downloaded.value = done.bytes
      downloadedPath.value = done.path
      downloadedSha.value = done.sha256
      if (info.value.sha256 && info.value.sha256.toLowerCase() !== done.sha256.toLowerCase()) {
        throw new Error('downloaded file checksum does not match the release')
      }
      status.value = 'ready'
      logger.notice('lips::update', 'update downloaded', {
        path: done.path,
        bytes: done.bytes,
      })
      return true
    } catch (e) {
      error.value = String(e)
      status.value = 'error'
      logger.error('lips::update', 'update download failed', { error: String(e) })
      return false
    } finally {
      unlisten?.()
      nativeStopUpdateService()
    }
  }

  async function cancelDownload() {
    try {
      await cancelUpdateDownload()
      logger.info('lips::update', 'update download cancel requested')
    } catch (e) {
      logger.warn('lips::update', 'cancel request failed', { error: String(e) })
    }
  }

  /** Opens the system installer for the downloaded APK. */
  function install(): string {
    if (!downloadedPath.value) return 'not-downloaded'
    const result = nativeInstallApk(downloadedPath.value)
    logger.info('lips::update', 'install requested', {
      result: result || 'opened',
      canInstall: canNativeInstall() ? nativeCanInstallApk() : null,
    })
    return result
  }

  function openDialog() {
    dialogOpen.value = true
    markNotified()
    // The dialog must never open with stale/empty info ("v → v"): check now
    // when nothing was checked yet or the last check failed.
    if (!info.value || status.value === 'idle' || status.value === 'error') {
      void check()
    }
  }

  function closeDialog() {
    dialogOpen.value = false
  }

  function reset() {
    status.value = 'idle'
    info.value = null
    error.value = null
    downloaded.value = 0
    total.value = 0
    downloadedPath.value = null
    downloadedSha.value = null
  }

  return {
    status,
    info,
    error,
    downloaded,
    total,
    downloadedPath,
    downloadedSha,
    dialogOpen,
    percent,
    updateAvailable,
    hasUnseenUpdate,
    check,
    checkOnStartup,
    download,
    cancelDownload,
    install,
    markNotified,
    openDialog,
    closeDialog,
    reset,
  }
})
