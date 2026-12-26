<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { BookAudio, ChevronRight, Clock3, Plus, Search, Upload, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { splitParagraphs, truncate } from '@/lib/text'
import { formatCount, formatDate } from '@/lib/format'
import { isTauri } from '@/lib/tauri'
import type { Book } from '@/lib/types'

const store = useLibraryStore()
const router = useRouter()

const dialogOpen = ref(false)
const saving = ref(false)
const saveError = ref<string | null>(null)
const fileInput = ref<HTMLInputElement | null>(null)

const form = ref({
  bookMode: 'new' as 'new' | 'existing',
  bookId: '',
  bookTitle: '',
  bookAuthor: '',
  chapterTitle: 'Chapter 1',
  text: '',
})

onMounted(() => {
  if (isTauri()) store.loadBooks()
})

const splitResult = computed(() => splitParagraphs(form.value.text))
const canSave = computed(() => {
  if (splitResult.value.length === 0) return false
  if (form.value.bookMode === 'new') return form.value.bookTitle.trim().length > 0
  return form.value.bookId.length > 0
})

function openImport(book?: Book) {
  saveError.value = null
  if (book) {
    form.value = {
      bookMode: 'existing',
      bookId: book.id,
      bookTitle: '',
      bookAuthor: '',
      chapterTitle: `Chapter ${book.chapterCount + 1}`,
      text: '',
    }
  } else {
    form.value = {
      bookMode: 'new',
      bookId: '',
      bookTitle: '',
      bookAuthor: '',
      chapterTitle: 'Chapter 1',
      text: '',
    }
  }
  dialogOpen.value = true
}

function closeImport() {
  if (saving.value) return
  dialogOpen.value = false
}

async function onFilePicked(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  const text = await file.text()
  form.value.text = text
  if (form.value.bookMode === 'new' && !form.value.bookTitle.trim()) {
    form.value.bookTitle = file.name.replace(/\.txt$/i, '').replace(/[_-]+/g, ' ').trim()
  }
  input.value = ''
}

async function submitImport() {
  if (!canSave.value || saving.value) return
  saving.value = true
  saveError.value = null
  try {
    let bookId = form.value.bookId
    if (form.value.bookMode === 'new' || !bookId) {
      const book = await store.createBook(
        form.value.bookTitle.trim(),
        form.value.bookAuthor.trim() || undefined,
      )
      bookId = book.id
    }
    const chapter = await store.createChapter(
      bookId,
      form.value.chapterTitle.trim() || 'Untitled',
      form.value.text,
    )
    dialogOpen.value = false
    await router.push(`/chapter/${chapter.id}`)
  } catch (e) {
    saveError.value = String(e)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="mx-auto w-full max-w-5xl px-4 py-6 md:px-8 md:py-10">
    <header class="flex items-end justify-between gap-4">
      <div>
        <h1 class="text-2xl font-bold tracking-tight md:text-3xl">Library</h1>
        <p class="mt-1 text-sm text-text-muted">Books, chapters and segments on this device.</p>
      </div>
      <button
        class="flex items-center gap-2 rounded-full bg-marmalade px-4 py-2.5 text-sm font-semibold text-[#241500] shadow-sm transition-transform active:scale-95"
        @click="openImport()"
      >
        <Plus :size="18" :stroke-width="2.6" />
        Import
      </button>
    </header>

    <div class="relative mt-6">
      <Search
        :size="18"
        class="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-text-muted"
      />
      <input
        v-model="store.search"
        type="search"
        placeholder="Search books or authors…"
        class="w-full rounded-2xl border border-border bg-surface py-3 pl-11 pr-4 text-sm outline-none transition-colors placeholder:text-text-muted focus:border-marmalade"
      />
    </div>

    <div v-if="!isTauri()" class="mt-6 rounded-2xl border border-dashed border-border p-6 text-sm text-text-muted">
      Running outside Tauri (browser preview). Launch with <code class="rounded bg-surface-2 px-1.5 py-0.5">pnpm tauri dev</code> to use the database.
    </div>

    <div v-else-if="store.loading && store.books.length === 0" class="mt-8 text-sm text-text-muted">
      Loading…
    </div>

    <div v-else-if="store.error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ store.error }}
    </div>

    <div
      v-else-if="store.filteredBooks.length === 0"
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <BookAudio :size="28" />
      </div>
      <h2 class="mt-4 text-lg font-semibold">
        {{ store.search ? 'No books match your search' : 'Your shelf is empty' }}
      </h2>
      <p class="mt-1 max-w-sm text-sm text-text-muted">
        {{
          store.search
            ? 'Try a different title or author.'
            : 'Paste a chapter or import a .txt file to create your first audiobook.'
        }}
      </p>
      <button
        v-if="!store.search"
        class="mt-6 flex items-center gap-2 rounded-full bg-marmalade px-4 py-2 text-sm font-semibold text-[#241500]"
        @click="openImport()"
      >
        <Plus :size="16" :stroke-width="2.6" /> Import text
      </button>
    </div>

    <ul v-else class="mt-6 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
      <li v-for="book in store.filteredBooks" :key="book.id">
        <button
          class="group flex w-full items-center gap-4 rounded-3xl border border-border bg-surface p-4 text-left transition-all hover:border-marmalade/60 hover:shadow-sm"
          @click="router.push(`/book/${book.id}`)"
        >
          <div
            class="flex h-16 w-12 shrink-0 items-center justify-center rounded-lg bg-gradient-to-br from-marmalade to-marmalade-700 text-[#241500] shadow-inner"
          >
            <BookAudio :size="22" />
          </div>
          <div class="min-w-0 flex-1">
            <div class="truncate font-semibold">{{ book.title }}</div>
            <div class="truncate text-sm text-text-muted">{{ book.author || 'Unknown author' }}</div>
            <div class="mt-1.5 flex items-center gap-3 text-xs text-text-muted">
              <span class="flex items-center gap-1">
                <BookAudio :size="13" /> {{ formatCount(book.chapterCount, 'chapter') }}
              </span>
              <span class="flex items-center gap-1">
                <Clock3 :size="13" /> {{ formatDate(book.updatedAt) }}
              </span>
            </div>
            <div class="mt-2 h-1 w-full overflow-hidden rounded-full bg-surface-2">
              <div class="h-full w-0 rounded-full bg-marmalade" />
            </div>
          </div>
          <ChevronRight :size="18" class="shrink-0 text-text-muted transition-transform group-hover:translate-x-0.5" />
        </button>
      </li>
    </ul>
  </div>

  <!-- Import dialog -->
  <Teleport to="body">
    <div
      v-if="dialogOpen"
      class="fixed inset-0 z-50 flex items-end justify-center bg-black/50 p-0 backdrop-blur-sm sm:items-center sm:p-6"
      @click.self="closeImport"
    >
      <div
        class="flex max-h-[92vh] w-full max-w-2xl flex-col overflow-hidden rounded-t-3xl border border-border bg-surface shadow-2xl sm:rounded-3xl"
      >
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="text-lg font-bold">Import chapter</h2>
            <p class="text-xs text-text-muted">Paste text or load a .txt file, then preview the split.</p>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="closeImport">
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div class="flex rounded-xl bg-surface-2 p-1 text-sm font-medium">
            <button
              class="flex-1 rounded-lg px-3 py-2 transition-colors"
              :class="form.bookMode === 'new' ? 'bg-surface shadow-sm' : 'text-text-muted'"
              @click="form.bookMode = 'new'"
            >
              New book
            </button>
            <button
              class="flex-1 rounded-lg px-3 py-2 transition-colors disabled:opacity-40"
              :class="form.bookMode === 'existing' ? 'bg-surface shadow-sm' : 'text-text-muted'"
              :disabled="store.books.length === 0"
              @click="form.bookMode = 'existing'; form.bookId = form.bookId || (store.books[0]?.id ?? '')"
            >
              Existing book
            </button>
          </div>

          <div v-if="form.bookMode === 'new'" class="grid gap-3 sm:grid-cols-2">
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Book title</span>
              <input
                v-model="form.bookTitle"
                class="w-full rounded-xl border border-border bg-bg px-3 py-2 outline-none focus:border-marmalade"
                placeholder="The Name of the Wind"
              />
            </label>
            <label class="block text-sm">
              <span class="mb-1 block font-medium">Author <span class="text-text-muted">(optional)</span></span>
              <input
                v-model="form.bookAuthor"
                class="w-full rounded-xl border border-border bg-bg px-3 py-2 outline-none focus:border-marmalade"
                placeholder="Patrick Rothfuss"
              />
            </label>
          </div>

          <label v-else class="block text-sm">
            <span class="mb-1 block font-medium">Book</span>
            <select
              v-model="form.bookId"
              class="w-full rounded-xl border border-border bg-bg px-3 py-2 outline-none focus:border-marmalade"
            >
              <option v-for="book in store.books" :key="book.id" :value="book.id">
                {{ book.title }}
              </option>
            </select>
          </label>

          <label class="block text-sm">
            <span class="mb-1 block font-medium">Chapter title</span>
            <input
              v-model="form.chapterTitle"
              class="w-full rounded-xl border border-border bg-bg px-3 py-2 outline-none focus:border-marmalade"
              placeholder="Chapter 1"
            />
          </label>

          <div class="block text-sm">
            <div class="mb-1 flex items-center justify-between">
              <span class="font-medium">Text</span>
              <button
                class="flex items-center gap-1 text-xs font-medium text-marmalade-700 hover:underline dark:text-marmalade-400"
                @click="fileInput?.click()"
              >
                <Upload :size="13" /> Import .txt
              </button>
              <input
                ref="fileInput"
                type="file"
                accept=".txt,text/plain"
                class="hidden"
                @change="onFilePicked"
              />
            </div>
            <textarea
              v-model="form.text"
              rows="8"
              class="w-full resize-y rounded-xl border border-border bg-bg px-3 py-2 font-mono text-[13px] leading-relaxed outline-none focus:border-marmalade"
              placeholder="Paste your chapter text here…"
            />
          </div>

          <div v-if="splitResult.length > 0" class="rounded-2xl border border-border bg-surface-2/60 p-4 text-sm">
            <div class="flex items-center justify-between font-medium">
              <span>Split preview</span>
              <span class="rounded-full bg-marmalade/20 px-2 py-0.5 text-xs text-marmalade-700 dark:text-marmalade-300">
                {{ formatCount(splitResult.length, 'segment') }}
              </span>
            </div>
            <ol class="mt-2 space-y-1.5 text-text-muted">
              <li v-for="(segment, index) in splitResult.slice(0, 4)" :key="index" class="flex gap-2">
                <span class="w-5 shrink-0 text-right text-xs leading-5">{{ index + 1 }}</span>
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
          <button
            class="rounded-full px-4 py-2 text-sm font-medium text-text-muted hover:bg-surface-2"
            @click="closeImport"
          >
            Cancel
          </button>
          <button
            class="flex items-center gap-2 rounded-full bg-marmalade px-5 py-2 text-sm font-semibold text-[#241500] disabled:opacity-40"
            :disabled="!canSave || saving"
            @click="submitImport"
          >
            {{ saving ? 'Saving…' : 'Save chapter' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
