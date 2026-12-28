import { computed, ref, watch } from 'vue'
import { call, isTauri } from '@/lib/tauri'

export interface ReadingSettings {
  defaultSpeed: number
  exportGapMs: number
  autoplayNextChapter: boolean
  autoGenerateNextChapter: boolean
  defaultExportFormat: 'mp3' | 'wav'
}

const DEFAULTS: ReadingSettings = {
  defaultSpeed: 1,
  exportGapMs: 500,
  autoplayNextChapter: false,
  autoGenerateNextChapter: false,
  defaultExportFormat: 'mp3',
}

const STORAGE_KEY = 'lips.reading'
const settings = ref<ReadingSettings>({ ...DEFAULTS })
let loaded = false

function persistLocal() {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(settings.value))
}

async function persistDb() {
  if (!isTauri()) return
  const entries: [string, string][] = [
    ['default_speed', String(settings.value.defaultSpeed)],
    ['export_gap_ms', String(settings.value.exportGapMs)],
    ['autoplay_next_chapter', String(settings.value.autoplayNextChapter)],
    ['auto_generate_next_chapter', String(settings.value.autoGenerateNextChapter)],
    ['default_export_format', settings.value.defaultExportFormat],
  ]
  for (const [key, value] of entries) {
    try {
      await call<void>('set_setting', { key, value })
    } catch {
      /* best effort: local storage still keeps the value */
    }
  }
}

/** Loads settings from the DB (shared with exports and generation) once. */
export async function loadReadingSettings() {
  if (loaded) return settings.value
  const stored = localStorage.getItem(STORAGE_KEY)
  if (stored) {
    try {
      settings.value = { ...DEFAULTS, ...JSON.parse(stored) }
    } catch {
      settings.value = { ...DEFAULTS }
    }
  }
  if (isTauri()) {
    try {
      const pairs = await call<[string, string][]>('get_settings', {
        keys: [
          'default_speed',
          'export_gap_ms',
          'autoplay_next_chapter',
          'auto_generate_next_chapter',
          'default_export_format',
        ],
      })
      const map = new Map(pairs)
      if (map.has('default_speed')) settings.value.defaultSpeed = Number(map.get('default_speed')) || 1
      if (map.has('export_gap_ms')) settings.value.exportGapMs = Number(map.get('export_gap_ms')) || 500
      if (map.has('autoplay_next_chapter')) settings.value.autoplayNextChapter = map.get('autoplay_next_chapter') === 'true'
      if (map.has('auto_generate_next_chapter')) settings.value.autoGenerateNextChapter = map.get('auto_generate_next_chapter') === 'true'
      if (map.has('default_export_format')) settings.value.defaultExportFormat = map.get('default_export_format') === 'wav' ? 'wav' : 'mp3'
    } catch {
      /* keep local values */
    }
  }
  loaded = true
  return settings.value
}

watch(
  settings,
  () => {
    persistLocal()
    void persistDb()
  },
  { deep: true },
)

/** Shared reading/export preferences. */
export function useReadingSettings() {
  const entries = computed(() => Object.entries(settings.value) as [keyof ReadingSettings, unknown][])

  function set<K extends keyof ReadingSettings>(key: K, value: ReadingSettings[K]) {
    settings.value[key] = value
  }

  function reset() {
    settings.value = { ...DEFAULTS }
  }

  return { settings, entries, set, reset }
}
