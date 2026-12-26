<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, AudioLines, BookText, FolderPlus, Plus, Upload, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { formatCount, formatDate } from '@/lib/format'
import { splitParagraphs, truncate } from '@/lib/text'
import { isTauri } from '@/lib/tauri'
import type { Book, Chapter, Volume } from '@/lib/types'

const route = useRoute()
const router = useRouter()
const store = useLibraryStore()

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

const splitResult = computed(() => splitParagraphs(form.value.text))
const canSave = computed(() => form.value.title.trim().length > 0 && splitResult.value.length > 0)
const totalSegments = computed(() => chapters.value.reduce((sum, c) => sum + c.segmentCount, 0))

/** Chapters grouped by volume id (chapters without a volume go to "unfiled"). */
const grouped = computed(() => {
  const map = new Map<string, Chapter[]>()
  for (const chapter of chapters.value) {
    const key = chapter.volumeId ?? ''
    if (!map.has(key)) map.set(key, [])
    map.get(key)!.push(chapter)
  }
  return map
})

const hasVolumes = computed(() => volumes.value.length > 0)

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
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

onMounted(load)
watch(bookId, load)

function openNewChapter(volume?: Volume) {
  saveError.value = null
  form.value = {
    title: `Chapter ${chapters.value.length + 1}`,
    text: '',
    volumeId: volume?.id ?? volumes.value[0]?.id ?? null,
  }
  dialogOpen.value = true
}

function openNewVolume() {
  volumeTitle.value = `Volume ${volumes.value.length + 1}`
  volumeDialogOpen.value = true
}

async function submitVolume() {
  try {
    await store.createVolume(bookId.value, volumeTitle.value.trim() || `Volume ${volumes.value.length + 1}`)
    volumeDialogOpen.value = false
    await load()
  } catch (e) {
    saveError.value = String(e)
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

async function submitChapter() {
  if (!canSave.value || saving.value) return
  saving.value = true
  saveError.value = null
  try {
    let volumeId = form.value.volumeId
    // A book with volumes always files a new chapter somewhere.
    if (volumes.value.length > 0 && !volumeId) volumeId = volumes.value[0]?.id ?? null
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
      <div class="min-w-0">
        <div class="eyebrow">Book</div>
        <h1 class="font-display mt-1 truncate text-3xl font-semibold md:text-4xl">
          {{ book?.title || 'Book' }}
        </h1>
        <p class="mt-1 text-sm text-text-muted">
          {{ book?.author || 'Unknown author' }}
          <span v-if="chapters.length">
            · {{ formatCount(volumes.length, 'volume') }} · {{ formatCount(chapters.length, 'chapter') }} · {{ formatCount(totalSegments, 'segment') }}
          </span>
        </p>
      </div>
      <div class="flex shrink-0 items-center gap-1.5">
        <button class="btn-ghost press !py-2 !text-xs" @click="openNewVolume">
          <FolderPlus :size="14" /> New volume
        </button>
        <button class="btn-primary press shrink-0" @click="openNewChapter()">
          <Plus :size="18" :stroke-width="2.4" /> New chapter
        </button>
      </div>
    </header>

    <div v-if="loading" class="mt-8 text-sm text-text-muted">Opening chapters…</div>
    <div v-else-if="error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ error }}
    </div>
    <div
      v-else-if="chapters.length === 0 && volumes.length === 0"
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <BookText :size="28" :stroke-width="1.8" />
      </div>
      <h2 class="font-display mt-4 text-xl font-semibold">No chapters yet</h2>
      <p class="mt-1 max-w-sm text-sm text-text-muted">
        Add the first chapter by pasting text or loading a .txt file. You can group chapters into volumes later.
      </p>
      <button class="btn-primary press mt-6" @click="openNewChapter()">
        <Plus :size="16" :stroke-width="2.4" /> New chapter
      </button>
    </div>

    <template v-else>
      <!-- Volumes with their chapters -->
      <section
        v-for="volume in volumes"
        :key="volume.id"
        class="mt-6"
      >
        <div class="flex items-center justify-between gap-3">
          <h2 class="flex items-center gap-2 text-sm font-semibold">
            <span class="chip chip-accent">Volume {{ volume.idx + 1 }}</span>
            <span class="truncate">{{ volume.title }}</span>
            <span class="text-xs font-normal text-text-muted">
              · {{ formatCount(volume.chapterCount, 'chapter') }}
            </span>
          </h2>
          <button
            class="press flex items-center gap-1 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-semibold text-text-muted hover:text-text"
            @click="openNewChapter(volume)"
          >
            <Plus :size="12" /> Chapter
          </button>
        </div>

        <ol v-if="chaptersOf(volume.id).length > 0" class="mt-3 flex flex-col gap-3">
          <li v-for="chapter in chaptersOf(volume.id)" :key="chapter.id">
            <button
              class="card press group flex w-full items-center gap-4 p-4 text-left hover:border-marmalade/60 hover:shadow-sm"
              @click="router.push(`/chapter/${chapter.id}`)"
            >
              <div
                class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl bg-marmalade/15 font-display text-lg font-semibold text-marmalade-700 dark:text-marmalade-300"
              >
                {{ chapter.idx + 1 }}
              </div>
              <div class="min-w-0 flex-1">
                <div class="font-display truncate text-[17px] font-semibold">{{ chapter.title }}</div>
                <div class="mt-1 flex items-center gap-2 text-xs text-text-muted">
                  <span class="chip chip-muted">{{ formatCount(chapter.segmentCount, 'segment') }}</span>
                  <span>{{ formatDate(chapter.updatedAt) }}</span>
                </div>
              </div>
              <AudioLines :size="18" class="shrink-0 text-text-muted" :stroke-width="1.8" />
            </button>
          </li>
        </ol>
        <div v-else class="mt-3 rounded-2xl border border-dashed border-border px-4 py-6 text-center text-xs text-text-muted">
          No chapters in this volume yet.
        </div>
      </section>

      <!-- Chapters without a volume -->
      <section v-if="chaptersOf('').length > 0" class="mt-6">
        <h2 class="text-sm font-semibold text-text-muted">
          {{ hasVolumes ? 'Unfiled chapters' : 'Chapters' }}
        </h2>
        <ol class="mt-3 flex flex-col gap-3">
          <li v-for="chapter in chaptersOf('')" :key="chapter.id">
            <button
              class="card press group flex w-full items-center gap-4 p-4 text-left hover:border-marmalade/60 hover:shadow-sm"
              @click="router.push(`/chapter/${chapter.id}`)"
            >
              <div
                class="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl bg-marmalade/15 font-display text-lg font-semibold text-marmalade-700 dark:text-marmalade-300"
              >
                {{ chapter.idx + 1 }}
              </div>
              <div class="min-w-0 flex-1">
                <div class="font-display truncate text-[17px] font-semibold">{{ chapter.title }}</div>
                <div class="mt-1 flex items-center gap-2 text-xs text-text-muted">
                  <span class="chip chip-muted">{{ formatCount(chapter.segmentCount, 'segment') }}</span>
                  <span>{{ formatDate(chapter.updatedAt) }}</span>
                </div>
              </div>
              <AudioLines :size="18" class="shrink-0 text-text-muted" :stroke-width="1.8" />
            </button>
          </li>
        </ol>
      </section>
    </template>
  </div>

  <!-- New chapter dialog -->
  <Teleport to="body">
    <div v-if="dialogOpen" class="sheet-backdrop" @click.self="closeDialog">
      <div class="sheet">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="font-display text-xl font-semibold">New chapter</h2>
            <p class="mt-0.5 text-xs text-text-muted">In {{ book?.title || 'this book' }}</p>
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
            <label v-if="volumes.length > 0" class="block text-sm">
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
              <span class="chip chip-accent">{{ formatCount(splitResult.length, 'segment') }}</span>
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
            {{ saving ? 'Saving…' : 'Save chapter' }}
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
          <h2 class="font-display text-xl font-semibold">New volume</h2>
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
            A volume groups chapters. New chapters added inside a volume go to it automatically.
          </p>
        </div>
        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="volumeDialogOpen = false">Cancel</button>
          <button class="btn-primary press" @click="submitVolume">Create volume</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
