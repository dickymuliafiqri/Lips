/**
 * Platform share-sheet wrapper (Android/iOS) around tauri-plugin-sharekit.
 * On desktop both functions resolve to false/undefined so callers can skip
 * sharing silently.
 */
import { invoke } from '@tauri-apps/api/core'

const isMobile =
  typeof navigator !== 'undefined' && /Android|iPhone|iPad/i.test(navigator.userAgent)

interface SharekitShareOptions {
  title?: string
  mimeType?: string
}

function toFileUrl(path: string): string {
  if (path.startsWith('file://')) return path
  return `file://${path}`
}

export async function canShareFiles(files: string[]): Promise<boolean> {
  return isMobile && files.length > 0
}

export async function shareFiles(files: string[], title?: string): Promise<void> {
  if (!isMobile || files.length === 0) return
  for (const file of files) {
    const mimeType = file.toLowerCase().endsWith('.wav') ? 'audio/wav' : 'audio/mpeg'
    const options: SharekitShareOptions = { title: title ?? 'Lips', mimeType }
    await invoke('plugin:sharekit|share_file', {
      filePath: toFileUrl(file),
      options,
    })
  }
}
