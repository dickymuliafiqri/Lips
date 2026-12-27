<script setup lang="ts">
import { computed, ref } from 'vue'
import { AlertTriangle, FileUp, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { splitParagraphs } from '@/lib/text'
import { logger } from '@/lib/logger'
import type { PdfImportPreview } from '@/lib/pdfImport'

/**
 * Preview + confirm dialog for a parsed PDF volume. The user can rename the
 * volume and each chapter, and untick chapters, before anything is written.
 */
const props = defineProps<{
  bookId: string
  preview: PdfImportPreview
  existingVolumeLabels?: string[]
}>()

const emit = defineEmits<{
  close: []
  done: []
}>()

const store = useLibraryStore()

interface Row {
  title: string
  include: boolean
  startPage: number
  endPage: number
  charCount: number
  hasText: boolean
}

const volumeLabel = ref(props.preview.volumeLabel ?? 'Volume 1')
const rows = ref<Row[]>(
  props.preview.chapters.map((c) => ({
    title: c.title,
    include: c.text.trim().length > 0,
    startPage: c.startPage,
    endPage: c.endPage,
    charCount: c.charCount,
    hasText: c.text.trim().length > 0,
  })),
)
const importing = ref(false)
const progress = ref('')
const importError = ref<string | null>(null)
const doneCount = ref(0)

const selectedCount = computed(() => rows.value.filter((r) => r.include && r.hasText).length)
const duplicateVolume = computed(() => {
  const label = volumeLabel.value.trim().toLowerCase()
  return label.length > 0 && (props.existingVolumeLabels ?? []).some((v) => v.toLowerCase() === label)
})

const strategyLabel: Record<string, string> = {
  outline: "Split by the PDF's built-in table of contents (bookmarks).",
  font: 'Split by large chapter headings (no usable bookmarks found).',
  'printed-toc': 'Split by the printed table of contents page.',
  patterns: 'Split by chapter heading patterns (no table of contents found).',
  none: 'No chapters could be found in this PDF.',
}

function paragraphEstimate(index: number): number {
  const chapter = props.preview.chapters[index]
  if (!chapter) return 0
  return splitParagraphs(chapter.text).length
}

async function confirm() {
  if (importing.value || selectedCount.value === 0) return
  importing.value = true
  importError.value = null
  doneCount.value = 0
  let volumeId: string | null = null
  try {
    const volume = await store.createVolume(props.bookId, volumeLabel.value.trim() || 'Volume 1')
    volumeId = volume.id
    logger.notice('lips::pdf', 'volume created for PDF import', {
      volumeId,
      label: volumeLabel.value,
      file: props.preview.fileName,
    })
    const selected = props.preview.chapters
      .map((chapter, i) => ({ chapter, row: rows.value[i]! }))
      .filter(({ row }) => row.include && row.hasText)
    for (const { chapter, row } of selected) {
      progress.value = `Chapter ${doneCount.value + 1} of ${selected.length}: ${row.title}`
      await store.createChapter(
        props.bookId,
        row.title.trim() || chapter.title,
        chapter.text,
        volumeId,
      )
      doneCount.value += 1
      logger.info('lips::pdf', 'chapter imported', {
        title: row.title,
        pages: `${chapter.startPage + 1}-${chapter.endPage + 1}`,
        chars: chapter.charCount,
      })
    }
    logger.notice('lips::pdf', 'PDF import finished', {
      volumeId,
      chapters: doneCount.value,
      file: props.preview.fileName,
    })
    emit('done')
  } catch (e) {
    importError.value = `${String(e)}${volumeId ? ` (volume already created with ${doneCount.value} chapter(s); delete it from the book page if unwanted)` : ''}`
    logger.error('lips::pdf', 'PDF import failed', {
      error: String(e),
      done: doneCount.value,
      volumeId,
    })
  } finally {
    importing.value = false
    progress.value = ''
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="sheet-backdrop" @click.self="!importing && emit('close')">
      <div class="sheet !max-w-2xl">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div class="min-w-0">
            <h2 class="font-display truncate text-xl font-semibold">Import PDF volume</h2>
            <p class="mt-0.5 truncate text-xs text-text-muted">
              {{ preview.fileName }} · {{ preview.pageCount }} pages · {{ preview.detectedTitle || 'unknown title' }}
            </p>
          </div>
          <button
            class="rounded-full p-2 text-text-muted hover:bg-surface-2"
            :disabled="importing"
            @click="emit('close')"
          >
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <label class="block text-sm">
            <span class="mb-1 block font-medium">Volume title</span>
            <input v-model="volumeLabel" class="field" :disabled="importing" />
          </label>
          <p v-if="duplicateVolume" class="flex items-start gap-2 rounded-xl bg-danger/10 px-3 py-2 text-xs text-danger">
            <AlertTriangle :size="14" class="mt-0.5 shrink-0" />
            A volume named “{{ volumeLabel }}” already exists in this book. Importing adds a second one with the same name.
          </p>
          <p class="text-xs text-text-muted">{{ strategyLabel[preview.strategy] ?? preview.strategy }}</p>
          <div
            v-if="preview.warnings.length > 0"
            class="space-y-1 rounded-xl bg-surface-2 px-3 py-2 text-xs text-text-muted"
          >
            <div v-for="(warning, i) in preview.warnings" :key="i" class="flex items-start gap-2">
              <AlertTriangle :size="13" class="mt-0.5 shrink-0" />
              <span>{{ warning }}</span>
            </div>
          </div>

          <ul class="divide-y divide-border overflow-hidden rounded-2xl border border-border">
            <li
              v-for="(row, i) in rows"
              :key="i"
              class="flex items-center gap-3 px-3 py-2"
              :class="row.hasText && row.include ? '' : 'opacity-50'"
            >
              <input
                v-model="row.include"
                type="checkbox"
                class="h-4 w-4 shrink-0 accent-[#f5a623]"
                :disabled="!row.hasText || importing"
                :aria-label="`Include chapter ${row.title}`"
              />
              <input
                v-model="row.title"
                class="min-w-0 flex-1 bg-transparent text-sm font-medium outline-none"
                :disabled="importing"
              />
              <span class="shrink-0 font-mono text-[11px] tabular-nums text-text-muted">
                p{{ row.startPage + 1 }}–{{ row.endPage + 1 }}
              </span>
              <span class="hidden shrink-0 text-[11px] text-text-muted sm:inline">
                {{ row.charCount.toLocaleString() }} chars · ~{{ paragraphEstimate(i) }} paras
              </span>
            </li>
          </ul>

          <p v-if="importError" class="rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">
            {{ importError }}
          </p>
          <p v-if="progress" class="text-xs text-text-muted">{{ progress }}</p>
        </div>

        <div class="flex items-center justify-between gap-2 border-t border-border px-5 py-4">
          <span class="text-xs text-text-muted">{{ selectedCount }} chapter(s) selected</span>
          <div class="flex gap-2">
            <button class="btn-ghost press" :disabled="importing" @click="emit('close')">Cancel</button>
            <button
              class="btn-primary press"
              :disabled="importing || selectedCount === 0"
              @click="confirm"
            >
              <FileUp :size="15" /> {{ importing ? 'Importing…' : 'Import volume' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>
