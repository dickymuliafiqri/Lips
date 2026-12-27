/**
 * Opens an external link (https, mailto) with the system handler.
 * Uses Tauri's opener plugin inside the app and a new tab in a browser
 * preview. Failures are logged, never thrown into the UI.
 */
import { logger } from '@/lib/logger'

export async function openExternal(url: string): Promise<void> {
  try {
    if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
      const { openUrl } = await import('@tauri-apps/plugin-opener')
      await openUrl(url)
      return
    }
    window.open(url, '_blank', 'noopener,noreferrer')
  } catch (e) {
    logger.warn('lips::links', 'could not open link', { url, error: String(e) })
  }
}
