/**
 * Auto-update helpers: talks to the Rust update commands and the Android
 * native installer bridge (`window.LipsNative`, see native/android/
 * UpdateInstaller.kt). Off Android/Tauri every call degrades to a no-op.
 */
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { call, isTauri } from '@/lib/tauri'
import type {
  UpdateDownloadProgress,
  UpdateDownloadResult,
  UpdateInfo,
} from '@/lib/types'

interface UpdateNativeBridge {
  startUpdateService?(text: string): void
  stopUpdateService?(): void
  installApk?(path: string): string
  canInstallApk?(): boolean
}

function bridge(): UpdateNativeBridge | null {
  if (typeof window === 'undefined') return null
  return (window as unknown as { LipsNative?: UpdateNativeBridge }).LipsNative ?? null
}

/** True when the native installer bridge is present (Android). */
export function canNativeInstall(): boolean {
  return typeof bridge()?.installApk === 'function'
}

/** Whether Android currently allows this app to install packages. */
export function nativeCanInstallApk(): boolean {
  try {
    return bridge()?.canInstallApk?.() ?? false
  } catch {
    return false
  }
}

/**
 * Opens the Android system installer for the downloaded APK.
 * Returns '' on success, or a reason such as 'permission-required'.
 */
export function nativeInstallApk(path: string): string {
  try {
    return bridge()?.installApk?.(path) ?? 'no-bridge'
  } catch (e) {
    return String(e)
  }
}

export function nativeStartUpdateService(text: string) {
  try {
    bridge()?.startUpdateService?.(text)
  } catch {
    /* ignore */
  }
}

export function nativeStopUpdateService() {
  try {
    bridge()?.stopUpdateService?.()
  } catch {
    /* ignore */
  }
}

/** Asks GitHub (through Rust) for the latest release. */
export function checkForUpdate(): Promise<UpdateInfo> {
  return call<UpdateInfo>('update_check')
}

/**
 * Downloads the APK and forwards progress. Returns an unlisten function for
 * the progress event.
 */
export async function downloadUpdate(
  url: string,
  onProgress: (progress: UpdateDownloadProgress) => void,
): Promise<{ result: Promise<UpdateDownloadResult>; unlisten: () => void }> {
  let unlistenFn: UnlistenFn | null = null
  if (isTauri()) {
    unlistenFn = await listen<UpdateDownloadProgress>('update-download-progress', (event) => {
      onProgress(event.payload)
    })
  }
  const result = call<UpdateDownloadResult>('update_download', { url })
  const unlisten = () => {
    unlistenFn?.()
    unlistenFn = null
  }
  return { result, unlisten }
}

export function cancelUpdateDownload(): Promise<void> {
  return call<void>('update_cancel_download')
}
