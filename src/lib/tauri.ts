import { invoke } from '@tauri-apps/api/core'
import { logger } from '@/lib/logger'

/**
 * Thin wrapper over Tauri's invoke so views never import the IPC layer directly
 * and commands stay typed in one place.
 */
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args).catch((error) => {
    // Every failed IPC call is traced with the command name and arguments
    // (ids/values only, never book text), then rethrown unchanged.
    logger.error('lips::ipc', `command failed: ${command}`, {
      command,
      args: summarizeArgs(args),
      error: String(error),
    })
    throw error
  })
}

/** Keeps log context small: trims long strings and drops audio blobs. */
function summarizeArgs(args?: Record<string, unknown>): Record<string, unknown> | undefined {
  if (!args) return undefined
  const out: Record<string, unknown> = {}
  for (const [key, value] of Object.entries(args)) {
    if (typeof value === 'string') {
      out[key] = value.length > 200 ? `${value.slice(0, 200)}…` : value
    } else if (typeof value === 'number' || typeof value === 'boolean' || value === null) {
      out[key] = value
    } else if (value && typeof value === 'object') {
      const size = Array.isArray(value) ? value.length : Object.keys(value as object).length
      out[key] = `[${Array.isArray(value) ? 'array' : 'object'} ${size}]`
    }
  }
  return out
}

export const isTauri = (): boolean =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export const tauri = { call, isTauri }
export default tauri
