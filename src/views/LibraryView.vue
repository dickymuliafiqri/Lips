<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { convertFileSrc } from '@tauri-apps/api/core'
import { BookAudio, ChevronRight, Pencil, Play, Plus, Search, Trash2, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { useMetadataStore } from '@/stores/metadata'
import { useUpdateStore } from '@/stores/update'
import { useActive } from '@/lib/activity'
import { call, isTauri } from '@/lib/tauri'
import { logger } from '@/lib/logger'
import { formatCount, formatDate } from '@/lib/format'
import ConfirmDialog from '@/components/common/ConfirmDialog.vue'
import RunningText from '@/components/common/RunningText.vue'
import MetadataSearch from '@/components/library/MetadataSearch.vue'
import type { Book, CoverResult, MetadataSuggestion, RecentListening } from '@/lib/types'

const store = useLibraryStore()
const metadata = useMetadataStore()
const update = useUpdateStore()
const active = useActive()
const router = useRouter()

/** True when the player is currently on a chapter of this novel. */
function isActiveBook(bookId: string): boolean {
  return !!active.value && active.value.bookId === bookId
}

const dialogOpen = ref(false)
const saving = ref(false)
const saveError = ref<string | null>(null)

const form = ref({
  title: '',
  author: '',
  coverUrl: '',
  coverPath: null as string | null,
  description: null as string | null,
  genres: [] as string[],
  metadataSource: null as string | null,
  metadataId: null as string | null,
})
const editingBook = ref<Book | null>(null)
const deletingBook = ref<Book | null>(null)
const deleting = ref(false)
const recent = ref<RecentListening[]>([])

async function loadRecent() {
  if (!isTauri()) return
  try {
    recent.value = await call<RecentListening[]>('list_recent_listening', { limit: 10 })
  } catch (e) {
    logger.warn('lips::library', 'failed to load recent listening', { error: String(e) })
  }
}

function openRecent(item: RecentListening) {
  void router.push({ name: 'chapter', params: { id: item.chapterId }, query: { resume: '1' } })
}

function recentMeta(item: RecentListening): string {
  const parts: string[] = []
  if (item.volumeIdx !== null && item.volumeIdx !== undefined) parts.push(`Vol. ${item.volumeIdx + 1}`)
  parts.push(`Ch. ${item.chapterIdx + 1}`)
  parts.push(`¶ ${item.segmentIdx + 1}`)
  return parts.join(' · ')
}

onMounted(() => {
  if (isTauri()) {
    void store.loadBooks()
    void loadRecent()
  }
})

const canSave = computed(() => form.value.title.trim().length > 0)
const hasMetadata = computed(
  () => Boolean(form.value.coverUrl || form.value.coverPath || form.value.metadataId),
)

function coverSrc(path: string): string {
  return convertFileSrc(path)
}

function openImport() {
  saveError.value = null
  editingBook.value = null
  form.value = {
    title: '',
    author: '',
    coverUrl: '',
    coverPath: null,
    description: null,
    genres: [],
    metadataSource: null,
    metadataId: null,
  }
  metadata.reset()
  dialogOpen.value = true
}

function openEdit(book: Book) {
  saveError.value = null
  editingBook.value = book
  form.value = {
    title: book.title,
    author: book.author ?? '',
    coverUrl: '',
    coverPath: book.coverPath,
    description: book.description ?? null,
    genres: book.genres ?? [],
    metadataSource: book.metadataSource ?? null,
    metadataId: book.metadataId ?? null,
  }
  metadata.reset()
  dialogOpen.value = true
}

/** Fills the form from a picked suggestion. */
function applySuggestion(suggestion: MetadataSuggestion) {
  form.value.title = suggestion.title
  form.value.author = suggestion.author ?? ''
  form.value.coverUrl = suggestion.coverUrl ?? ''
  form.value.description = suggestion.description
  form.value.genres = suggestion.genres
  form.value.metadataSource = suggestion.source
  form.value.metadataId = suggestion.id
}

/** Drops the picked suggestion, keeping what the user typed. */
function clearSuggestion() {
  form.value.coverUrl = ''
  form.value.coverPath = null
  form.value.description = null
  form.value.genres = []
  form.value.metadataSource = null
  form.value.metadataId = null
}

/**
 * Saves the picked cover next to the other app data and returns its path.
 * A failed download is not fatal: the book is saved without a cover.
 */
async function persistCover(): Promise<string | null> {
  if (form.value.coverPath) return form.value.coverPath
  if (!form.value.coverUrl) return null
  try {
    const result = await call<CoverResult>('download_cover', { url: form.value.coverUrl })
    return result.path
  } catch (e) {
    logger.warn('lips::metadata', 'cover download failed', {
      url: form.value.coverUrl,
      error: String(e),
    })
    return null
  }
}

function openDelete(book: Book) {
  deletingBook.value = book
}

async function confirmDeleteBook() {
  if (!deletingBook.value || deleting.value) return
  deleting.value = true
  try {
    await store.deleteBook(deletingBook.value.id)
    deletingBook.value = null
  } catch (e) {
    saveError.value = String(e)
    deletingBook.value = null
  } finally {
    deleting.value = false
  }
}

function closeImport() {
  if (saving.value) return
  dialogOpen.value = false
  metadata.reset()
}

async function submitImport() {
  if (!canSave.value || saving.value) return
  saving.value = true
  saveError.value = null
  try {
    const coverPath = await persistCover()
    const extra = {
      coverPath,
      description: form.value.description,
      genres: form.value.genres,
      metadataSource: form.value.metadataSource,
      metadataId: form.value.metadataId,
    }
    if (editingBook.value) {
      await store.updateBook(
        editingBook.value.id,
        form.value.title.trim(),
        form.value.author.trim() || undefined,
        extra,
      )
      dialogOpen.value = false
      metadata.reset()
      return
    }
    const book = await store.createBook(
      form.value.title.trim(),
      form.value.author.trim() || undefined,
      extra,
    )
    dialogOpen.value = false
    metadata.reset()
    await router.push(`/book/${book.id}`)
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
        <div class="eyebrow">Saved novels</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Library</h1>
      </div>
      <button class="btn-primary press" @click="openImport()">
        <Plus :size="18" :stroke-width="2.4" />
        Add novel
      </button>
    </header>

    <div
      v-if="update.hasUnseenUpdate"
      class="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-marmalade/50 bg-marmalade/10 px-4 py-3 text-sm"
    >
      <span>
        Update <span class="font-semibold">v{{ update.info?.latestVersion }}</span> is available.
      </span>
      <button class="btn-primary press !py-1.5 !text-xs" @click="update.openDialog()">
        See what's new
      </button>
    </div>

    <div
      v-if="recent.length > 0"
      class="mt-5"
      aria-label="Continue listening"
    >
      <div class="mb-1.5 flex items-center justify-between">
        <h2 class="text-sm font-semibold">Continue listening</h2>
        <span class="text-[11px] text-text-muted">Most recent first</span>
      </div>
      <ul class="flex snap-x snap-mandatory gap-3 overflow-x-auto pb-2">
        <li
          v-for="item in recent"
          :key="item.bookId"
          class="w-40 shrink-0 snap-start"
        >
          <button
            class="card press flex w-full flex-col gap-2 p-2 text-left hover:border-marmalade/60 hover:shadow-sm"
            @click="openRecent(item)"
          >
            <div class="h-32 w-full overflow-hidden rounded-lg bg-surface-2">
              <img
                v-if="item.coverPath"
                :src="coverSrc(item.coverPath)"
                alt=""
                class="h-full w-full object-cover"
              />
              <div v-else class="flex h-full w-full items-center justify-center text-marmalade-600">
                <BookAudio :size="26" :stroke-width="1.8" />
              </div>
            </div>
            <RunningText :text="item.bookTitle" class="text-xs font-semibold" />
            <RunningText :text="item.chapterTitle" class="text-[11px] text-text-muted" />
            <span class="text-[10px] font-semibold uppercase tracking-wide text-marmalade-700 dark:text-marmalade-300">
              {{ recentMeta(item) }}
            </span>
          </button>
        </li>
      </ul>
    </div>

    <div class="relative mt-6">
      <Search :size="18" class="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-text-muted" />
      <input
        v-model="store.search"
        type="search"
        placeholder="Search by title or author"
        class="field !rounded-2xl !py-3 !pl-11 !pr-4"
      />
    </div>

    <div v-if="!isTauri()" class="mt-6 rounded-2xl border border-dashed border-border p-6 text-sm text-text-muted">
      Running outside Tauri (browser preview). Launch with <code class="rounded bg-surface-2 px-1.5 py-0.5">pnpm tauri dev</code> to use the database.
    </div>

    <div v-else-if="store.loading && store.books.length === 0" class="mt-8 text-sm text-text-muted">
      Loading your novels…
    </div>

    <div v-else-if="store.error" class="mt-6 rounded-2xl border border-danger/40 bg-danger/10 p-4 text-sm text-danger">
      {{ store.error }}
    </div>

    <div
      v-else-if="store.filteredBooks.length === 0"
      class="mt-10 flex flex-col items-center rounded-3xl border border-dashed border-border bg-surface/60 px-6 py-16 text-center"
    >
      <div class="flex h-14 w-14 items-center justify-center rounded-2xl bg-marmalade/15 text-marmalade-600">
        <BookAudio :size="28" :stroke-width="1.8" />
      </div>
      <h2 class="font-display mt-4 text-xl font-semibold">
        {{ store.search ? 'No novel matches that search' : 'No novels yet' }}
      </h2>
      <p class="mt-1 max-w-sm text-sm text-text-muted">
        {{
          store.search
            ? 'Try a different title or author.'
            : 'Add a novel first, then a volume, then a chapter with its text.'
        }}
      </p>
      <button v-if="!store.search" class="btn-primary press mt-6" @click="openImport()">
        <Plus :size="16" :stroke-width="2.4" /> Add your first novel
      </button>
    </div>

    <ul v-else class="mt-6 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
      <li v-for="(book, index) in store.filteredBooks" :key="book.id" class="rise" :style="{ animationDelay: `${Math.min(index, 8) * 35}ms` }">
        <div
          class="card press group flex items-stretch gap-1 p-2 hover:border-marmalade/60 hover:shadow-sm"
          :class="isActiveBook(book.id) ? '!border-marmalade' : ''"
        >
          <button
            class="flex min-w-0 flex-1 items-center gap-4 p-2 text-left"
            @click="router.push(`/book/${book.id}`)"
          >
            <div
              v-if="book.coverPath"
              class="h-16 w-12 shrink-0 overflow-hidden rounded-lg bg-surface-2 shadow-inner"
            >
              <img :src="coverSrc(book.coverPath)" alt="" class="h-full w-full object-cover" />
            </div>
            <div
              v-else
              class="flex h-16 w-12 shrink-0 items-center justify-center rounded-lg bg-marmalade text-accent-contrast shadow-inner"
            >
              <BookAudio :size="22" :stroke-width="2" />
            </div>
            <div class="min-w-0 flex-1">
              <RunningText :text="book.title" class="font-display text-[17px] font-semibold" />
              <div class="truncate text-sm text-text-muted">{{ book.author || 'Unknown author' }}</div>
              <div v-if="isActiveBook(book.id) && active" class="mt-1 flex items-center gap-1 truncate text-xs font-semibold text-marmalade-700 dark:text-marmalade-300">
                <Play :size="11" class="shrink-0" />
                <span class="truncate">
                  {{ active.playing ? 'Playing' : 'Active' }} ·
                  {{ active.volumeNumber ? `Vol. ${active.volumeNumber} · ` : '' }}Ch.
                  {{ active.chapterNumber }}{{ active.chapterTitle ? ` · ${active.chapterTitle}` : '' }}
                </span>
              </div>
              <div class="mt-1.5 flex items-center gap-2 text-xs text-text-muted">
                <span class="chip chip-muted">{{ formatCount(book.chapterCount, 'chapter') }}</span>
                <span>{{ formatDate(book.updatedAt) }}</span>
              </div>
            </div>
            <ChevronRight :size="18" class="shrink-0 text-text-muted transition-transform group-hover:translate-x-0.5" />
          </button>
          <div class="flex shrink-0 flex-col justify-center gap-1 pr-1">
            <button
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-text-muted hover:text-text"
              title="Edit novel"
              aria-label="Edit novel"
              @click="openEdit(book)"
            >
              <Pencil :size="14" />
            </button>
            <button
              class="press flex h-8 w-8 items-center justify-center rounded-full bg-danger/10 text-danger hover:bg-danger/20"
              title="Delete novel"
              aria-label="Delete novel"
              @click="openDelete(book)"
            >
              <Trash2 :size="14" />
            </button>
          </div>
        </div>
      </li>
    </ul>
  </div>

  <!-- Add novel dialog: metadata only -->
  <Teleport to="body">
    <div v-if="dialogOpen" class="sheet-backdrop" @click.self="closeImport">
      <div class="sheet !max-w-lg">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="font-display text-xl font-semibold">{{ editingBook ? 'Edit novel' : 'Add novel' }}</h2>
            <p class="mt-0.5 text-xs text-text-muted">
              {{ editingBook ? 'Volumes and chapters are not touched.' : 'Search a title to fill in cover, author and synopsis, or type them yourself.' }}
            </p>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="closeImport">
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <div class="flex gap-3">
            <div
              class="h-24 w-16 shrink-0 overflow-hidden rounded-lg border border-border bg-surface-2"
            >
              <img
                v-if="form.coverUrl"
                :src="form.coverUrl"
                alt=""
                class="h-full w-full object-cover"
                referrerpolicy="no-referrer"
              />
              <img
                v-else-if="form.coverPath"
                :src="coverSrc(form.coverPath)"
                alt=""
                class="h-full w-full object-cover"
              />
              <div v-else class="flex h-full w-full items-center justify-center text-text-muted">
                <BookAudio :size="20" />
              </div>
            </div>
            <div class="min-w-0 flex-1">
              <label class="block text-sm">
                <span class="mb-1 block font-medium">Novel title</span>
                <MetadataSearch
                  v-model="form.title"
                  :selected-id="form.metadataId"
                  placeholder="e.g. My Gift Lvl 9999 Unlimited Gacha"
                  @select="applySuggestion"
                  @clear="clearSuggestion"
                />
              </label>
            </div>
          </div>
          <div
            v-if="form.metadataId"
            class="rounded-xl bg-surface-2 px-3 py-2 text-xs text-text-muted"
          >
            Metadata from <span class="font-semibold text-text">{{ form.metadataSource }}</span>
            <template v-if="form.genres.length"> · {{ form.genres.slice(0, 4).join(', ') }}</template>
          </div>
          <label class="block text-sm">
            <span class="mb-1 block font-medium">Author <span class="text-text-muted">(optional)</span></span>
            <input v-model="form.author" class="field" placeholder="Patrick Rothfuss" @keyup.enter="submitImport" />
          </label>
          <label v-if="hasMetadata" class="block text-sm">
            <span class="mb-1 block font-medium">Description <span class="text-text-muted">(optional)</span></span>
            <textarea
              v-model="form.description"
              class="field min-h-24 resize-y"
              placeholder="Short summary of the story…"
            />
          </label>
          <p v-if="saveError" class="rounded-xl bg-danger/10 px-3 py-2 text-sm text-danger">{{ saveError }}</p>
        </div>

        <div class="flex items-center justify-end gap-2 border-t border-border px-5 py-4">
          <button class="btn-ghost press !bg-transparent" @click="closeImport">Cancel</button>
          <button class="btn-primary press" :disabled="!canSave || saving" @click="submitImport">
            {{ saving ? 'Saving…' : editingBook ? 'Save changes' : 'Save novel' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>

  <ConfirmDialog
    :open="deletingBook !== null"
    title="Delete novel?"
    :message="deletingBook ? `“${deletingBook.title}” and all its volumes, chapters and generated audio will be deleted from this phone. You cannot undo this.` : ''"
    confirm-label="Delete novel"
    :busy="deleting"
    @confirm="confirmDeleteBook"
    @cancel="deletingBook = null"
  />
</template>
