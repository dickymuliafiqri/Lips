<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  ArrowDownToLine,
  ChevronLeft,
  ChevronRight,
  RefreshCw,
  Search,
  Share2,
  Trash2,
} from 'lucide-vue-next'
import { call, isTauri } from '@/lib/tauri'
import { flush, getLocalMinLevel, LEVELS, setLocalMinLevel, type LogLevel } from '@/lib/logger'
import { formatBytes } from '@/lib/format'
import { shareFiles } from '@/lib/share'

interface LogEntry {
  id: number
  tsMs: number
  level: string
  severity: number
  source: string
  target: string
  message: string
  context: Record<string, unknown> | null
  sessionId: string
}

interface LogPage {
  entries: LogEntry[]
  total: number
  levels: { level: string; count: number }[]
}

interface ExportResult {
  path: string
  bytes: number
  entries: number
  format: string
}

const PAGE_SIZE = 100
const REFRESH_MS = 10_000

const entries = ref<LogEntry[]>([])
const total = ref(0)
const levelCounts = ref<{ level: string; count: number }[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const offset = ref(0)

const levelFilter = ref<string>('all')
const sourceFilter = ref<string>('all')
const search = ref('')
const expandedId = ref<number | null>(null)

const minLevel = ref<LogLevel>(getLocalMinLevel())
const levels = LEVELS
const backendLevel = ref<string>('')

const exportFormat = ref<'jsonl' | 'text'>('jsonl')
const exporting = ref(false)
const exportResult = ref<ExportResult | null>(null)
const clearing = ref(false)

let refreshTimer: number | null = null
let searchTimer: number | null = null

const levelOptions = computed(() => {
  const order = ['emerg', 'alert', 'crit', 'error', 'warn', 'notice', 'info', 'debug']
  const rank = (level: string) => (order.includes(level) ? order.indexOf(level) : order.length)
  const sorted = [...levelCounts.value].sort((a, b) => rank(a.level) - rank(b.level))
  return [{ level: 'all', count: total.value }, ...sorted]
})

const sourceOptions = computed(() => {
  const set = new Set(entries.value.map((e) => e.source))
  return ['all', ...Array.from(set).sort()]
})

const page = computed(() => Math.floor(offset.value / PAGE_SIZE) + 1)
const pageCount = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)))

const levelClass: Record<string, string> = {
  emerg: 'bg-danger text-white',
  alert: 'bg-danger text-white',
  crit: 'bg-danger text-white',
  error: 'bg-danger/15 text-danger',
  warn: 'bg-marmalade/20 text-marmalade-700 dark:text-marmalade-300',
  notice: 'bg-surface-2 text-text',
  info: 'bg-surface-2 text-text-muted',
  debug: 'bg-transparent text-text-muted',
}

function formatTime(ms: number): string {
  const d = new Date(ms)
  const pad = (n: number, w = 2) => String(n).padStart(w, '0')
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`
}

function formatDateFull(ms: number): string {
  const d = new Date(ms)
  return d.toISOString().replace('T', ' ').replace('Z', 'Z')
}

function contextLine(entry: LogEntry): string {
  if (!entry.context) return ''
  try {
    return JSON.stringify(entry.context)
  } catch {
    return String(entry.context)
  }
}

async function load() {
  if (!isTauri()) return
  loading.value = true
  error.value = null
  try {
    await flush()
    const query = {
      level: levelFilter.value === 'all' ? null : levelFilter.value,
      source: sourceFilter.value === 'all' ? null : sourceFilter.value,
      search: search.value.trim() || null,
      limit: PAGE_SIZE,
      offset: offset.value,
    }
    const result = await call<LogPage>('list_logs', { query })
    entries.value = result.entries
    total.value = result.total
    levelCounts.value = result.levels
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

async function loadBackendLevel() {
  if (!isTauri()) return
  try {
    backendLevel.value = await call<string>('get_log_level')
  } catch {
    /* ignore */
  }
}

function setFilter(level: string) {
  levelFilter.value = level
  offset.value = 0
  void load()
}

function onSearchInput() {
  if (searchTimer !== null) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    offset.value = 0
    void load()
  }, 350)
}

watch(sourceFilter, () => {
  offset.value = 0
  void load()
})

function prevPage() {
  if (offset.value === 0) return
  offset.value = Math.max(0, offset.value - PAGE_SIZE)
  void load()
}

function nextPage() {
  if (offset.value + PAGE_SIZE >= total.value) return
  offset.value += PAGE_SIZE
  void load()
}

async function applyMinLevel(level: LogLevel) {
  minLevel.value = level
  setLocalMinLevel(level)
  if (!isTauri()) return
  try {
    backendLevel.value = await call<string>('set_log_level', { level })
  } catch (e) {
    error.value = String(e)
  }
}

async function exportLogs() {
  if (exporting.value || !isTauri()) return
  exporting.value = true
  exportResult.value = null
  error.value = null
  try {
    await flush()
    const result = await call<ExportResult>('export_logs', {
      query: {
        level: levelFilter.value === 'all' ? null : levelFilter.value,
        source: sourceFilter.value === 'all' ? null : sourceFilter.value,
        search: search.value.trim() || null,
      },
      format: exportFormat.value,
    })
    exportResult.value = result
    if (/Android|iPhone|iPad/i.test(navigator.userAgent)) {
      await shareFiles([result.path], 'Lips log export')
    }
  } catch (e) {
    error.value = String(e)
  } finally {
    exporting.value = false
  }
}

async function clearAll() {
  if (clearing.value) return
  clearing.value = true
  try {
    await call<void>('clear_logs')
    offset.value = 0
    await load()
  } catch (e) {
    error.value = String(e)
  } finally {
    clearing.value = false
  }
}

onMounted(() => {
  void loadBackendLevel()
  void load()
  refreshTimer = window.setInterval(() => void load(), REFRESH_MS)
})

onBeforeUnmount(() => {
  if (refreshTimer !== null) window.clearInterval(refreshTimer)
  if (searchTimer !== null) window.clearTimeout(searchTimer)
})
</script>

<template>
  <div class="mx-auto w-full max-w-5xl px-4 py-6 md:px-8 md:py-10">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div>
        <div class="eyebrow">{{ total }} entries · ring buffer</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Logs</h1>
        <p class="mt-1 max-w-2xl text-xs leading-relaxed text-text-muted">
          Every subsystem writes here with standard RFC 5424 severities (emerg · alert · crit ·
          error · warn · notice · info · debug), from the Rust backend, the frontend and the Android
          service. Export to trace a problem outside the app.
        </p>
      </div>
      <div class="flex items-center gap-1.5">
        <button class="btn-ghost press !py-2 !text-xs" :disabled="loading" @click="load">
          <RefreshCw :size="13" :class="loading ? 'animate-spin' : ''" /> Refresh
        </button>
        <button class="btn-ghost press !py-2 !text-xs" :disabled="clearing" @click="clearAll">
          <Trash2 :size="13" /> Clear
        </button>
      </div>
    </header>

    <div v-if="error" class="mt-5 rounded-2xl border border-danger/40 bg-danger/10 p-3 text-sm text-danger">
      {{ error }}
    </div>

    <!-- Level filter -->
    <div class="mt-5 flex flex-wrap gap-1.5" role="tablist" aria-label="Filter logs by level">
      <button
        v-for="option in levelOptions"
        :key="option.level"
        role="tab"
        :aria-selected="levelFilter === option.level"
        class="press rounded-full px-3 py-1.5 text-xs font-semibold"
        :class="
          levelFilter === option.level
            ? 'bg-marmalade text-accent-contrast'
            : 'bg-surface-2 text-text-muted hover:text-text'
        "
        @click="setFilter(option.level)"
      >
        {{ option.level === 'all' ? 'All' : option.level.toUpperCase() }}
        <span class="ml-1 opacity-70">{{ option.count }}</span>
      </button>
    </div>

    <!-- Source + search -->
    <div class="mt-3 flex flex-wrap items-center gap-2">
      <select
        v-model="sourceFilter"
        class="rounded-xl border border-border bg-surface px-3 py-2 text-xs font-medium text-text"
        aria-label="Filter logs by source"
      >
        <option v-for="source in sourceOptions" :key="source" :value="source">
          {{ source === 'all' ? 'All sources' : source }}
        </option>
      </select>
      <label class="relative flex-1 min-w-[180px]">
        <Search :size="14" class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-text-muted" />
        <input
          v-model="search"
          class="w-full rounded-xl border border-border bg-surface py-2 pl-8 pr-3 text-xs text-text placeholder:text-text-muted"
          placeholder="Search message, target or context…"
          @input="onSearchInput"
        />
      </label>
    </div>

    <!-- Entries -->
    <ul class="mt-4 divide-y divide-border overflow-hidden rounded-2xl border border-border bg-surface">
      <li v-for="entry in entries" :key="entry.id">
        <button
          class="flex w-full items-start gap-2.5 px-3 py-2 text-left hover:bg-surface-2/60"
          @click="expandedId = expandedId === entry.id ? null : entry.id"
        >
          <span class="mt-0.5 shrink-0 font-mono text-[10px] tabular-nums text-text-muted">
            {{ formatTime(entry.tsMs) }}
          </span>
          <span
            class="mt-0.5 w-14 shrink-0 rounded px-1 py-0.5 text-center text-[10px] font-bold uppercase tracking-wide"
            :class="levelClass[entry.level] ?? 'bg-surface-2 text-text-muted'"
          >
            {{ entry.level }}
          </span>
          <span class="mt-0.5 shrink-0 rounded bg-surface-2 px-1.5 py-0.5 font-mono text-[10px] text-text-muted">
            {{ entry.source }}
          </span>
          <span class="min-w-0 flex-1 break-words text-xs leading-relaxed text-text">
            <span class="font-mono text-[10px] text-text-muted">{{ entry.target }}</span>
            <span class="mx-1 text-text-muted">·</span>
            {{ entry.message }}
          </span>
        </button>
        <div
          v-if="expandedId === entry.id"
          class="border-t border-border bg-surface-2/50 px-3 py-2.5 font-mono text-[11px] leading-relaxed text-text-muted"
        >
          <div>severity: {{ entry.severity }} (RFC 5424) · session: {{ entry.sessionId }}</div>
          <div>time: {{ formatDateFull(entry.tsMs) }}</div>
          <pre v-if="entry.context" class="mt-1 overflow-x-auto whitespace-pre-wrap break-words">{{ contextLine(entry) }}</pre>
        </div>
      </li>
      <li v-if="entries.length === 0" class="px-4 py-10 text-center text-sm text-text-muted">
        {{ loading ? 'Loading logs…' : 'No entries match this filter.' }}
      </li>
    </ul>

    <!-- Pagination -->
    <div class="mt-3 flex items-center justify-between text-xs text-text-muted">
      <span>Page {{ page }} / {{ pageCount }}</span>
      <div class="flex gap-1.5">
        <button class="btn-ghost press !py-1.5 !text-xs" :disabled="offset === 0" @click="prevPage">
          <ChevronLeft :size="13" /> Newer
        </button>
        <button
          class="btn-ghost press !py-1.5 !text-xs"
          :disabled="offset + PAGE_SIZE >= total"
          @click="nextPage"
        >
          Older <ChevronRight :size="13" />
        </button>
      </div>
    </div>

    <!-- Capture level -->
    <section class="card mt-6 p-5">
      <h2 class="font-semibold">Capture level</h2>
      <p class="mt-0.5 text-xs text-text-muted">
        Entries less severe than this are dropped before they are written. Lower it to
        <span class="font-mono">debug</span> before reproducing a bug, then export.
        <span v-if="backendLevel">Backend: <span class="font-mono">{{ backendLevel }}</span>.</span>
      </p>
      <div class="mt-3 flex flex-wrap gap-1.5">
        <button
          v-for="level in levels"
          :key="level"
          class="press rounded-full px-3 py-1.5 text-xs font-semibold"
          :class="minLevel === level ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
          @click="applyMinLevel(level)"
        >
          {{ level }}
        </button>
      </div>
    </section>

    <!-- Export -->
    <section class="card mt-4 p-5">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 class="font-semibold">Export</h2>
          <p class="mt-0.5 text-xs text-text-muted">
            Current filters are applied. JSONL keeps one JSON object per line (RFC 7464 style)
            with a metadata sidecar; text is human-readable.
          </p>
        </div>
        <div class="flex gap-1.5">
          <button
            v-for="format in (['jsonl', 'text'] as const)"
            :key="format"
            class="press rounded-full px-3 py-1.5 text-xs font-semibold"
            :class="exportFormat === format ? 'bg-marmalade text-accent-contrast' : 'bg-surface-2 text-text-muted hover:text-text'"
            @click="exportFormat = format"
          >
            {{ format.toUpperCase() }}
          </button>
        </div>
      </div>
      <div class="mt-4 flex flex-wrap items-center gap-2">
        <button class="btn press !py-2 !text-xs" :disabled="exporting" @click="exportLogs">
          <ArrowDownToLine :size="13" :class="exporting ? 'animate-pulse' : ''" />
          {{ exporting ? 'Exporting…' : 'Export logs' }}
        </button>
        <button
          v-if="exportResult"
          class="btn-ghost press !py-2 !text-xs"
          @click="shareFiles([exportResult.path], 'Lips log export')"
        >
          <Share2 :size="13" /> Share file
        </button>
      </div>
      <div v-if="exportResult" class="mt-3 rounded-xl bg-surface-2 p-3 text-xs text-text-muted">
        Exported {{ exportResult.entries }} entries ({{ formatBytes(exportResult.bytes) }}, {{ exportResult.format }})
        <div class="mt-1 break-all font-mono text-[11px] text-text">{{ exportResult.path }}</div>
      </div>
    </section>
  </div>
</template>
