import { invoke } from '@tauri-apps/api/core'

/**
 * Thin wrapper over Tauri's invoke so views never import the IPC layer directly
 * and commands stay typed in one place.
 */
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args)
}

export const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const tauri = { call, isTauri }
export default tauri
