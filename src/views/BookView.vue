<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { convertFileSrc } from '@tauri-apps/api/core'
import { ArrowLeft, AudioLines, BookText, ChevronDown, FileUp, FolderPlus, Pencil, Play, Plus, Trash2, Upload, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { useActive } from '@/lib/activity'
import { loadSpot } from '@/lib/spots'
import { parsePdfFile, type PdfImportPreview } from '@/lib/pdfImport'
import { logger } from '@/lib/logger'
import PdfImportDialog from '@/components/library/PdfImportDialog.vue'
import RunningText from '@/components/common/RunningText.vue'
import { formatCount, formatDate } from '@/lib/format'
import { splitParagraphs, truncate } from '@/lib/text'
import { isTauri } from '@/lib/tauri'
import { UNFILED_KEY, readExpanded, writeExpanded } from '@/lib/volumeCollapse'
import ConfirmDialog from '@/components/common/ConfirmDialog.vue'
import type { Book, Chapter, Volume } from '@/lib/types'

const route = useRoute()
const router = useRouter()
const store = useLibraryStore()
const active = useActive()

/** True when the player is on a chapter of the given volume of this novel. */
function isActiveVolume(volumeId: string | null): boolean {
  return !!active.value && active.value.bookId === bookId.value && active.value.volumeId === volumeId
}

function isActiveChapter(chapterId: string): boolean {
  return !!active.value && active.value.bookId === bookId.value && active.value.chapterId === chapterId
}

/** Saved resume position of a chapter (or null). */
function chapterSpot(chapterId: string) {
  return loadSpot(chapterId)
}

function chapterSpotLabel(chapterId: string): string {
  const spot = loadSpot(chapterId)
  if (!spot) return ''
  const seconds = Math.round((spot.positionMs ?? 0) / 1000)
  const mm = Math.floor(seconds / 60)
  const ss = String(seconds % 60).padStart(2, '0')
  return `Last heard · paragraph ${spot.idx + 1} · ${mm}:${ss}`
}

const bookId = computed(() => String(route.params.id))
const book = ref<Book | null>(null)
const volumes = ref<Volume[]>([])
const chapters = ref<Chapter[]>([])
const loading = ref(true)
const error = ref<string | null>(null)

const dialogOpen = ref(false)
const saving = ref(false)
const saveError = ref<string | null>(null)
const fileInput = ref<HTMLInputElement | null>(null)
const form = ref({ title: 'Chapter 1', text: '', volumeId: '' as string | null })

const volumeDialogOpen = ref(false)
const volumeTitle = ref('')
const pdfInput = ref<HTMLInputElement | null>(null)
const pdfParsing = ref(false)
const pdfParseProgress = ref('')
const pdfPreview = ref<PdfImportPreview | null>(null)
const editingVolume = ref<Volume | null>(null)
const deletingVolume = ref<Volume | null>(null)
const editingChapter = ref<Chapter | null>(null)
const deletingChapter = ref<Chapter | null>(null)
const busyDelete = ref(false)

/** Open/closed chapter lists per volume, remembered per book. */
const expandedVolumes = ref<Record<string, boolean>>({})

function syncExpanded() {
  const ids = volumes.value.map((v) => v.id)
  if (chaptersOf('').length > 0) ids.push(UNFILED_KEY)
  expandedVolumes.value = readExpanded(bookId.value, ids)
}

function isExpanded(key: string): boolean {
  return expandedVolumes.value[key] === true
}

function toggleVolume(key: string) {
  expandedVolumes.value = { ...expandedVolumes.value, [key]: !isExpanded(key) }
  writeExpanded(bookId.value, expandedVolumes.value)
}

/**
 * Opens the volume/chapter that was heard last and scrolls to it, so a long
 * book does not have to be scrolled by hand. Runs once per book load, and
 * never fights a volume the user toggled meanwhile.
 */
async function revealLastHeard() {
  const candidates = chapters.value
    .map((chapter) => ({ chapter, spot: chapterSpot(chapter.id) }))
    .filter((entry): entry is { chapter: Chapter; spot: NonNullable<ReturnType<typeof chapterSpot>> } =>
      entry.spot !== null,
    )
    .sort((a, b) => b.spot.updatedAt - a.spot.updatedAt)
  const latest = candidates[0]
  if (!latest) return
  const volumeKey = latest.chapter.volumeId ?? UNFILED_KEY
  if (volumeKey !== UNFILED_KEY) {
    expandedVolumes.value = { ...expandedVolumes.value, [volumeKey]: true }
    writeExpanded(bookId.value, expandedVolumes.value)
  } else {
    expandedVolumes.value = { ...expandedVolumes.value, [UNFILED_KEY]: true }
    writeExpanded(bookId.value, expandedVolumes.value)
  }
  await nextTick()
  const el = document.querySelector<HTMLElement>(`[data-chapter-id="${latest.chapter.id}"]`)
  if (!el) return
  el.scrollIntoView({ block: 'center', behavior: 'smooth' })
  el.classList.add('ring-2', 'ring-marmalade')
  window.setTimeout(() => el.classList.remove('ring-2', 'ring-marmalade'), 2500)
  logger.info('lips::ui', 'scrolled to the last heard chapter', {
    chapterId: latest.chapter.id,
    volumeId: latest.chapter.volumeId,
    updatedAt: latest.spot.updatedAt,
  })
}

const splitResult = computed(() => splitParagraphs(form.value.text))
const canSave = computed(() => form.value.title.trim().length > 0 && splitResult.value.length > 0)

/** Chapters grouped by volume id. */
const grouped = computed(() => {
  const map = new Map<string, Chapter[]>()
  for (const chapter of chapters.value) {
    const key = chapter.volumeId ?? ''
    if (!map.has(key)) map.set(key, [])
    map.get(key)!.push(chapter)
  }
  return map
})

async function load() {
  if (!isTauri()) {
    loading.value = false
    return
  }
  loading.value = true
  error.value = null
  try {
    book.value = await store.getBook(bookId.value)
    volumes.value = await store.listVolumes(bookId.value)
    chapters.value = await store.listChapters(bookId.value)
    syncExpanded()
    await nextTick()
    await revealLastHeard()
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

onMounted(load)
watch(bookId, load)

/** Chapters can only be added inside a volume. */
function openNewChapter(volume?: Volume) {
  if (volumes.value.length === 0) {
    openNewVolume()
    return
  }
  saveError.value = null
  editingChapter.value = null
  form.value = {
    title: `Chapter ${chapters.value.length + 1}`,
    text: '',
    volumeId: volume?.id ?? volumes.value[0]?.id ?? null,
  }
  dialogOpen.value = true
}

function openEditChapter(chapter: Chapter) {
  saveError.value = null
  editingChapter.value = chapter
  form.value = {
    title: chapter.title,
    text: chapter.rawText,
    volumeId: chapter.volumeId ?? volumes.value[0]?.id ?? null,
  }
  dialogOpen.value = true
}

function openNewVolume() {
  editingVolume.value = null
  volumeTitle.value = `Volume ${volumes.value.length + 1}`
  volumeDialogOpen.value = true
}

function openEditVolume(volume: Volume) {
  editingVolume.value = volume
  volumeTitle.value = volume.title
  volumeDialogOpen.value = true
}

async function submitVolume() {
  try {
    if (editingVolume.value) {
      await store.updateVolume(editingVolume.value.id, volumeTitle.value.trim() || editingVolume.value.title)
      volumeDialogOpen.value = false
      editingVolume.value = null
      await load()
      return
    }
    const volume = await store.createVolume(bookId.value, volumeTitle.value.trim() || `Volume ${volumes.value.length + 1}`)
    volumeDialogOpen.value = false
    await load()
    // Right after a volume exists, offer to put a chapter in it.
    openNewChapter(volume)
  } catch (e) {
    saveError.value = String(e)
  }
}

async function confirmDeleteVolume() {
  if (!deletingVolume.value || busyDelete.value) return
  busyDelete.value = true
  try {
    await store.deleteVolume(deletingVolume.value.id)
    deletingVolume.value = null
    await load()
  } catch (e) {
    saveError.value = String(e)
    deletingVolume.value = null
  } finally {
    busyDelete.value = false
  }
}

async function confirmDeleteChapter() {
  if (!deletingChapter.value || busyDelete.value) return
  busyDelete.value = true
  try {
    await store.deleteChapter(deletingChapter.value.id)
    deletingChapter.value = null
    await load()
  } catch (e) {
    saveError.value = String(e)
    deletingChapter.value = null
  } finally {
    busyDelete.value = false
  }
}

function closeDialog() {
  if (saving.value) return
  dialogOpen.value = false
}

async function onFilePicked(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  form.value.text = await file.text()
  input.value = ''
}

async function onPdfPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file || pdfParsing.value) return
  pdfParsing.value = true
  error.value = null
  pdfParseProgress.value = 'Opening the PDF…'
  try {
    pdfPreview.value = await parsePdfFile(file, (done, total) => {
      pdfParseProgress.value = `Reading pages… ${done}/${total}`
    })
    logger.notice('lips::pdf', 'PDF preview ready', {
      file: file.name,
      chapters: pdfPreview.value.chapters.length,
      strategy: pdfPreview.value.strategy,
    })
  } catch (e) {
    error.value = `Could not read this PDF: ${String(e)}`
    logger.error('lips::pdf', 'PDF parse failed', { file: file.name, error: String(e) })
  } finally {
    pdfParsing.value = false
    pdfParseProgress.value = ''
  }
}

function onPdfImported() {
  pdfPreview.value = null
  void load()
}

async function submitChapter() {
  if (!canSave.value || saving.value) return
  saving.value = true
  saveError.value = null
  try {
    let volumeId = form.value.volumeId
    if (!volumeId) volumeId = volumes.value[0]?.id ?? null
    if (editingChapter.value) {
      // Backend keeps the audio when the text is unchanged; a changed text
      // re-splits the chapter into fresh paragraphs.
      await store.updateChapter(
        editingChapter.value.id,
        form.value.title.trim() || 'Untitled',
        form.value.text,
        volumeId,
      )
      dialogOpen.value = false
      editingChapter.value = null
      await load()
      return
    }
    const chapter = await store.createChapter(
      bookId.value,
      form.value.title.trim() || 'Untitled',
      form.value.text,
      volumeId,
    )
    dialogOpen.value = false
    await router.push(`/chapter/${chapter.id}`)
  } catch (e) {
    saveError.value = String(e)
  } finally {
    saving.value = false
  }
}

function chaptersOf(volumeId: string): Chapter[] {
  return grouped.value.get(volumeId) ?? []
}
</script>

<template>
  <div class="mx-auto w-full max-w-4xl px-4 py-6 md:px-8 md:py-10">
    <button
      class="press mb-5 flex items-center gap-2 text-sm font-medium text-text-muted hover:text-text"
      @click="router.push('/')"
    >
      <ArrowLeft :size="16" /> Library
    </button>

    <header class="flex flex-wrap items-start justify-between gap-4">
      <div class="flex min-w-0 items-start gap-3">
        <img
          v-if="book?.coverPath"
          :src="convertFileSrc(book.coverPath)"
          alt=""
          class="h-24 w-16 shrink-0 rounded-lg border border-border object-cover shadow-sm"
        />
        <div class="min-w-0">
          <div class="eyebrow">Novel</div>
          <RunningText
            tag="h1"
            :text="book?.title || 'Novel'"
            class="font-display mt-1 text-3xl font-semibold md:text-4xl"
          />
        <p class="mt-1 text-sm text-text-muted">
          {{ book?.author || 'Unknown author' }}
          <span v-if="volumes.length">
            · {{ formatCount(volumes.length, 'volume') }} · {{ formatCount(chapters.length, 'chapter') }}
          </span>
        </p>
        </div>
      </div>
      <div class="flex shrink-0 items-center gap-2">
        <button
          class="btn-ghost press shrink-0 !py-2 !text-xs"
          :disabled="pdfParsing"
          @click="pdfInput?.click()"
        >
          <FileUp :size="15" /> {{ pdfParsing ? pdfParseProgress || 'Reading…' : 'Import PDF' }}
        </button>
        <input
          ref="pdfInput"
          type="file"
          accept=".pdf,application/pdf"
          class="hidden"
          @change="onPdfPicked"
        />
        <button class="btn-primary press shrink-0" @click="openNewVolume">
          <FolderPlus :size="17" :stroke-width="2.4" /> New volume
        </button>
      </div>
    </header>
    <PdfImportDialog
      v-if="pdfPreview"
      :book-id="bookId"
      :preview="pdfPreview"
      :existing-volume-labels="volumes.map((v) => v.title)"
      @close="pdfPreview = null"
      @done="onPdfImported"
    />
    <div v-if="book?.genres?.length" class="mt-3 flex flex-wrap gap-1.5">
      <span v-for="genre in book.genres" :key="genre" class="chip chip-muted">{{ genre }}</span>
    </div>
    <p v-if="book?.description" class="mt-2 text-sm leading-relaxed text-text-muted whitespace-pre-line">
      {{ book.description }}
    </p>

    <div v-if="loading" class="mt-8 text-sm text-text-muted">Loading volumes…</div>
    <div v-else-if="error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ error }}
    </div>

    <!-- Empty: no volumes yet -->
    <div
      v-else-if="volumes.length === 0 && chapters.length === 0"
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <BookText :size="28" :stroke-width="1.8" />
      </div>
      <h2 class="font-display mt-4 text-xl font-semibold">No volumes yet</h2>
      <p class="mt-1 max-w-sm text-sm text-text-muted">
        Each novel holds volumes, and each volume holds chapters. Start with a volume.
      </p>
      <button class="btn-primary press mt-6" @click="openNewVolume">
        <FolderPlus :size="16" :stroke-width="2.4" /> Create first volume
      </button>
    </div>

    <template v-else>
      <!-- Volumes with their chapters -->
      <section v-for="volume in volumes" :key="volume.id" class="mt-6">
        <!-- Row 1: index + full-width title (running text) -->
        <h2 class="min-w-0 text-sm font-semibold">
          <button
            class="press flex w-full min-w-0 items-center gap-2 rounded-2xl py-1 pl-1 pr-2 text-left hover:bg-surface-2"
            :aria-expanded="isExpanded(volume.id)"
            :aria-controls="`volume-${volume.id}-chapters`"
            :title="isExpanded(volume.id) ? 'Hide the chapters of this volume' : 'Show the chapters of this volume'"
            @click="toggleVolume(volume.id)"
          >
            <ChevronDown
              :size="15"
              class="shrink-0 text-text-muted transition-transform"
              :class="isExpanded(volume.id) ? 'rotate-180' : ''"
            />
            <span class="w-6 shrink-0 text-right font-display text-base tabular-nums text-text">
              {{ volume.idx + 1 }}
            </span>
            <RunningText
              :text="volume.title"
              class="min-w-0 flex-1"
              :class="isActiveVolume(volume.id) ? 'text-marmalade-700 dark:text-marmalade-300' : ''"
            />
            <span
              v-if="isActiveVolume(volume.id)"
              class="flex shrink-0 items-center gap-1 text-[11px] font-semibold text-marmalade-700 dark:text-marmalade-300"
            >
              <AudioLines :size="13" />
              {{ active?.playing ? 'Playing' : 'Active' }}
            </span>
          </button>
        </h2>
        <!-- Row 2: count + actions -->
        <div class="mt-1 flex items-center justify-between gap-3 pl-8">
          <span class="min-w-0 truncate text-xs text-text-muted">
            {{ formatCount(chaptersOf(volume.id).length, 'chapter') }}
          </span>
          <div class="flex shrink-0 items-center gap-1">
            <button
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
              title="Edit volume"
              aria-label="Edit volume"
              @click="openEditVolume(volume)"
            >
              <Pencil :size="13" />
            </button>
            <button
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
              title="Delete volume"
              aria-label="Delete volume"
              @click="deletingVolume = volume"
            >
              <Trash2 :size="13" />
            </button>
            <button
              class="press flex shrink-0 items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-semibold text-text-muted hover:text-text"
              @click="openNewChapter(volume)"
            >
              <Plus :size="12" /> Chapter
            </button>
          </div>
        </div>

        <p
          v-if="!isExpanded(volume.id)"
          class="mt-1 pl-8 text-xs text-text-muted"
        >
          {{
            chaptersOf(volume.id).length > 0
              ? `${formatCount(chaptersOf(volume.id).length, 'chapter')} hidden. Tap the volume title to show them.`
              : 'Empty volume. Tap the title to open it.'
          }}
        </p>

        <ol
          v-if="isExpanded(volume.id) && chaptersOf(volume.id).length > 0"
          :id="`volume-${volume.id}-chapters`"
          class="mt-3 flex flex-col gap-3"
        >
          <li v-for="chapter in chaptersOf(volume.id)" :key="chapter.id" :data-chapter-id="chapter.id">
            <div
              class="card press group flex items-stretch gap-1 p-2 hover:border-marmalade/60 hover:shadow-sm"
              :class="isActiveChapter(chapter.id) ? '!border-marmalade' : ''"
            >
              <button
                class="flex min-w-0 flex-1 items-center gap-4 p-2 text-left"
                @click="router.push(`/chapter/${chapter.id}`)"
              >
                <div
                  class="w-11 shrink-0 text-center font-display text-lg font-semibold"
                  :class="isActiveChapter(chapter.id) ? 'text-marmalade-600' : 'text-text-muted'"
                >
                  <AudioLines v-if="isActiveChapter(chapter.id) && active?.playing" :size="18" class="mx-auto" />
                  <template v-else>{{ chapter.idx + 1 }}</template>
                </div>
                <div class="min-w-0 flex-1">
                  <RunningText :text="chapter.title" class="font-display text-[17px] font-semibold" />
                  <div class="mt-1 flex flex-wrap items-center gap-2 text-xs text-text-muted">
                    <span class="chip chip-muted">{{ formatCount(chapter.segmentCount, 'paragraph') }}</span>
                    <span>{{ formatDate(chapter.updatedAt) }}</span>
                    <span v-if="chapterSpotLabel(chapter.id)" class="chip chip-accent">
                      {{ chapterSpotLabel(chapter.id) }}
                    </span>
                  </div>
                </div>
              </button>
              <div class="flex shrink-0 flex-col justify-center gap-1 pr-1">
                <button
                  v-if="chapterSpot(chapter.id)"
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-marmalade/15 text-marmalade-700 hover:bg-marmalade/25 dark:text-marmalade-300"
                  title="Continue this chapter where you stopped"
                  aria-label="Continue chapter"
                  @click="router.push(`/chapter/${chapter.id}?resume=1`)"
                >
                  <Play :size="13" />
                </button>
                <button
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
                  title="Edit chapter"
                  aria-label="Edit chapter"
                  @click="openEditChapter(chapter)"
                >
                  <Pencil :size="14" />
                </button>
                <button
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
                  title="Delete chapter"
                  aria-label="Delete chapter"
                  @click="deletingChapter = chapter"
                >
                  <Trash2 :size="14" />
                </button>
              </div>
            </div>
          </li>
        </ol>
        <div
          v-else-if="isExpanded(volume.id)"
          class="mt-3 rounded-2xl border border-dashed border-border px-4 py-6 text-center text-xs text-text-muted"
        >
          This volume has no chapters yet.
        </div>
      </section>

      <!-- Chapters without a volume (from older data) -->
      <section v-if="chaptersOf('').length > 0" class="mt-6">
        <h2 class="flex items-center text-sm font-semibold text-text-muted">
          <button
            class="press flex items-center gap-2 rounded-full py-1 pl-1 pr-2 text-left hover:bg-surface-2"
            :aria-expanded="isExpanded(UNFILED_KEY)"
            aria-controls="unfiled-chapters"
            @click="toggleVolume(UNFILED_KEY)"
          >
            <ChevronDown
              :size="15"
              class="shrink-0 transition-transform"
              :class="isExpanded(UNFILED_KEY) ? 'rotate-180' : ''"
            />
            Chapters without a volume
            <span class="text-xs font-normal">· {{ formatCount(chaptersOf('').length, 'chapter') }}</span>
          </button>
        </h2>
        <ol v-if="isExpanded(UNFILED_KEY)" id="unfiled-chapters" class="mt-3 flex flex-col gap-3">
          <li v-for="chapter in chaptersOf('')" :key="chapter.id" :data-chapter-id="chapter.id">
            <div class="card press group flex items-stretch gap-1 p-2 hover:border-marmalade/60 hover:shadow-sm">
              <button
                class="flex min-w-0 flex-1 items-center gap-4 p-2 text-left"
                @click="router.push(`/chapter/${chapter.id}`)"
              >
                <div class="w-11 shrink-0 text-center font-display text-lg font-semibold text-text-muted">
                  {{ chapter.idx + 1 }}
                </div>
                <div class="min-w-0 flex-1">
                  <RunningText :text="chapter.title" class="font-display text-[17px] font-semibold" />
                  <div class="mt-1 flex items-center gap-2 text-xs text-text-muted">
                    <span class="chip chip-muted">{{ formatCount(chapter.segmentCount, 'paragraph') }}</span>
                    <span>{{ formatDate(chapter.updatedAt) }}</span>
                  </div>
                </div>
              </button>
              <div class="flex shrink-0 flex-col justify-center gap-1 pr-1">
                <button
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
                  title="Edit chapter"
                  aria-label="Edit chapter"
                  @click="openEditChapter(chapter)"
                >
                  <Pencil :size="14" />
                </button>
                <button
                  class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
                  title="Delete chapter"
                  aria-label="Delete chapter"
                  @click="deletingChapter = chapter"
                >
                  <Trash2 :size="14" />
                </button>
              </div>
            </div>
          </li>
        </ol>
      </section>
    </template>
  </div>

  <!-- New chapter dialog (only reachable inside a volume) -->
  <Teleport to="body">
    <div v-if="dialogOpen" class="sheet-backdrop" @click.self="closeDialog">
      <div class="sheet">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="font-display text-xl font-semibold">{{ editingChapter ? 'Edit chapter' : 'New chapter' }}</h2>
            <p class="mt-0.5 text-xs text-text-muted">
              {{ editingChapter ? 'If you change the text, it is split into new paragraphs and the current audio is deleted.' : `In ${book?.title || 'this novel'}` }}
            </p>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="closeDialog">
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div class="grid gap-3 sm:grid-cols-2">
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Chapter title</span>
              <input v-model="form.title" class="field" />
            </label>
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Volume</span>
              <select v-model="form.volumeId" class="field">
                <option v-for="volume in volumes" :key="volume.id" :value="volume.id">
                  {{ volume.title }}
                </option>
              </select>
            </label>
          </div>

          <div class="block text-sm">
            <div class="mb-1 flex items-center justify-between">
              <span class="font-medium">Chapter text</span>
              <button
                class="flex items-center gap-1 text-xs font-semibold text-marmalade-700 hover:underline dark:text-marmalade-400"
                @click="fileInput?.click()"
              >
                <Upload :size="13" /> Load .txt
              </button>
              <input ref="fileInput" type="file" accept=".txt,text/plain" class="hidden" @change="onFilePicked" />
            </div>
            <textarea
              v-model="form.text"
              rows="8"
              class="field resize-y font-mono text-[13px] leading-relaxed"
              placeholder="Paste your chapter text here…"
            />
          </div>

          <div v-if="splitResult.length > 0" class="rounded-2xl border border-border bg-surface-2/60 p-4 text-sm">
            <div class="flex items-center justify-between font-semibold">
              <span>Split preview</span>
              <span class="chip chip-accent">{{ formatCount(splitResult.length, 'paragraph') }}</span>
            </div>
            <ol class="mt-2 space-y-1.5 text-text-muted">
              <li v-for="(segment, index) in splitResult.slice(0, 4)" :key="index" class="flex gap-2">
                <span class="w-5 shrink-0 text-right font-mono text-xs leading-5">{{ index + 1 }}</span>
                <span class="leading-5">{{ truncate(segment, 140) }}</span>
              </li>
            </ol>
            <p v-if="splitResult.length > 4" class="mt-2 text-xs text-text-muted">
              …and {{ splitResult.length - 4 }} more
            </p>
          </div>

          <p v-if="saveError" class="rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">{{ saveError }}</p>
        </div>

        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="closeDialog">Cancel</button>
          <button class="btn-primary press" :disabled="!canSave || saving" @click="submitChapter">
            {{ saving ? 'Saving…' : editingChapter ? 'Save changes' : 'Save chapter' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>

  <!-- New volume dialog -->
  <Teleport to="body">
    <div v-if="volumeDialogOpen" class="sheet-backdrop" @click.self="volumeDialogOpen = false">
      <div class="sheet !max-w-md">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <h2 class="font-display text-xl font-semibold">{{ editingVolume ? 'Edit volume' : 'New volume' }}</h2>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="volumeDialogOpen = false">
            <X :size="18" />
          </button>
        </div>
        <div class="px-5 py-4">
          <label class="block text-sm">
            <span class="mb-1 block font-medium">Volume title</span>
            <input v-model="volumeTitle" class="field" placeholder="Volume 1" @keyup.enter="submitVolume" />
          </label>
          <p class="mt-2 text-xs text-text-muted">
            {{ editingVolume ? 'Only the title changes. The chapters stay.' : 'A volume groups chapters. After creating one you can add its first chapter right away.' }}
          </p>
        </div>
        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="volumeDialogOpen = false">Cancel</button>
          <button class="btn-primary press" @click="submitVolume">{{ editingVolume ? 'Save changes' : 'Create volume' }}</button>
        </div>
      </div>
    </div>
  </Teleport>

  <ConfirmDialog
    :open="deletingVolume !== null"
    title="Delete volume?"
    :message="deletingVolume ? `“${deletingVolume.title}” will be deleted. Its chapters stay, without a volume.` : ''"
    confirm-label="Delete volume"
    :busy="busyDelete"
    @confirm="confirmDeleteVolume"
    @cancel="deletingVolume = null"
  />
  <ConfirmDialog
    :open="deletingChapter !== null"
    title="Delete chapter?"
    :message="deletingChapter ? `“${deletingChapter.title}” and its generated audio will be deleted. You cannot undo this.` : ''"
    confirm-label="Delete chapter"
    :busy="busyDelete"
    @confirm="confirmDeleteChapter"
    @cancel="deletingChapter = null"
  />
</template>
