/**
 * Structured logging for the frontend.
 *
 * The backend (`logging.rs`) owns the storage, filtering and export. This
 * module buffers entries in memory and flushes them in batches to the
 * `log_frontend` command, so logging never blocks a user interaction and
 * survives a frozen webview (entries are flushed again on resume).
 *
 * Levels follow RFC 5424 severities: emerg(0) alert(1) crit(2) error(3)
 * warn(4) notice(5) info(6) debug(7). Entries below the configured minimum
 * level are dropped before they are queued.
 */
import { call, isTauri } from '@/lib/tauri'

export const LEVELS = ['error', 'warn', 'notice', 'info', 'debug'] as const
export type LogLevel = (typeof LEVELS)[number]

export const LEVEL_SEVERITY: Record<LogLevel, number> = {
  error: 3,
  warn: 4,
  notice: 5,
  info: 6,
  debug: 7,
}

export interface QueuedLogEntry {
  tsMs: number
  level: LogLevel
  severity: number
  source: 'frontend'
  target: string
  message: string
  context: Record<string, unknown> | null
}

const RING_CAP = 500
const FLUSH_INTERVAL_MS = 4000
const FLUSH_BATCH = 100
/** Mirrors the backend default (info); the Logs page updates it live. */
const MIN_LEVEL_KEY = 'lips.log.minLevel'

import { nativeLog } from '@/lib/nativePlayer'

let minLevel: LogLevel = readMinLevel()
const queue: QueuedLogEntry[] = []
let flushTimer: number | null = null
let flushing = false

/** Levels at or above the minimum (more severe or equal) are kept. */
function isEnabled(level: LogLevel): boolean {
  return LEVEL_SEVERITY[level] <= LEVEL_SEVERITY[minLevel]
}

function readMinLevel(): LogLevel {
  try {
    const stored = localStorage.getItem(MIN_LEVEL_KEY)
    if (stored && stored in LEVEL_SEVERITY) return stored as LogLevel
  } catch {
    /* ignore */
  }
  return 'info'
}

export function getLocalMinLevel(): LogLevel {
  return minLevel
}

export function setLocalMinLevel(level: LogLevel) {
  minLevel = level
  try {
    localStorage.setItem(MIN_LEVEL_KEY, level)
  } catch {
    /* ignore */
  }
}

function safeContext(context?: Record<string, unknown>): Record<string, unknown> | null {
  if (!context) return null
  try {
    // Drop undefined values, keep everything JSON-serialisable.
    return JSON.parse(JSON.stringify(context)) as Record<string, unknown>
  } catch {
    return { note: 'context was not serializable' }
  }
}

export function log(level: LogLevel, target: string, message: string, context?: Record<string, unknown>) {
  const entry: QueuedLogEntry = {
    tsMs: Date.now(),
    level,
    severity: LEVEL_SEVERITY[level],
    source: 'frontend',
    target,
    message: String(message),
    context: safeContext(context),
  }
  if (!isEnabled(level)) return
  // Always keep at least the last entries in memory for immediate UI use.
  queue.push(entry)
  if (queue.length > RING_CAP) queue.splice(0, queue.length - RING_CAP)
  if (level === 'error') console.error(`[${target}] ${message}`, context ?? '')
  else if (level === 'warn') console.warn(`[${target}] ${message}`, context ?? '')
  else if (level === 'debug') console.debug(`[${target}] ${message}`, context ?? '')
  // Mirror to the Android native log (file + shared DB) so the native
  // timeline includes frontend events even when the WebView is paused.
  nativeLog(level, target, message, context)
  scheduleFlush()
  void flushNowIfNeeded()
}

function scheduleFlush() {
  if (flushTimer !== null || !isTauri()) return
  flushTimer = window.setTimeout(() => {
    flushTimer = null
    void flush()
  }, FLUSH_INTERVAL_MS)
}

/** Drains the queue into the backend. Safe to call any time. */
export async function flush(): Promise<number> {
  if (!isTauri() || flushing || queue.length === 0) return queue.length
  flushing = true
  let sent = 0
  try {
    // Send the oldest batch regardless of the current minimum level: the
    // backend applies its own filter on write, and entries logged before the
    // level changed must not be lost. The frontend filter only avoids
    // queueing disabled levels in the first place.
    const batch = queue.slice(0, FLUSH_BATCH)
    if (batch.length > 0) {
      await call<void>('log_frontend', { entries: batch })
      queue.splice(0, batch.length)
      sent = batch.length
    }
  } catch {
    // Backend not ready or busy: keep entries for the next flush.
  } finally {
    flushing = false
  }
  return sent
}

async function flushNowIfNeeded() {
  if (queue.length >= FLUSH_BATCH) await flush()
}

export const logger = {
  error: (target: string, message: string, context?: Record<string, unknown>) =>
    log('error', target, message, context),
  warn: (target: string, message: string, context?: Record<string, unknown>) =>
    log('warn', target, message, context),
  notice: (target: string, message: string, context?: Record<string, unknown>) =>
    log('notice', target, message, context),
  info: (target: string, message: string, context?: Record<string, unknown>) =>
    log('info', target, message, context),
  debug: (target: string, message: string, context?: Record<string, unknown>) =>
    log('debug', target, message, context),
}
