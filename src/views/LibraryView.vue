<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import { BookAudio, ChevronRight, Pencil, Plus, Search, Trash2, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { formatCount, formatDate } from '@/lib/format'
import { isTauri } from '@/lib/tauri'
import ConfirmDialog from '@/components/common/ConfirmDialog.vue'
import type { Book } from '@/lib/types'

const store = useLibraryStore()
const router = useRouter()

const dialogOpen = ref(false)
const saving = ref(false)
const saveError = ref<string | null>(null)

const form = ref({
  title: '',
  author: '',
})
const editingBook = ref<Book | null>(null)
const deletingBook = ref<Book | null>(null)
const deleting = ref(false)

onMounted(() => {
  if (isTauri()) store.loadBooks()
})

const canSave = computed(() => form.value.title.trim().length > 0)

function openImport() {
  saveError.value = null
  editingBook.value = null
  form.value = { title: '', author: '' }
  dialogOpen.value = true
}

function openEdit(book: Book) {
  saveError.value = null
  editingBook.value = book
  form.value = { title: book.title, author: book.author ?? '' }
  dialogOpen.value = true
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
}

async function submitImport() {
  if (!canSave.value || saving.value) return
  saving.value = true
  saveError.value = null
  try {
    if (editingBook.value) {
      await store.updateBook(
        editingBook.value.id,
        form.value.title.trim(),
        form.value.author.trim() || undefined,
      )
      dialogOpen.value = false
      return
    }
    const book = await store.createBook(
      form.value.title.trim(),
      form.value.author.trim() || undefined,
    )
    dialogOpen.value = false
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
        <div class="eyebrow">Your shelf</div>
        <h1 class="font-display mt-1 text-3xl font-semibold md:text-4xl">Library</h1>
      </div>
      <button class="btn-primary press" @click="openImport()">
        <Plus :size="18" :stroke-width="2.4" />
        Add novel
      </button>
    </header>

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
      Opening your shelf…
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
        {{ store.search ? 'Nothing matches that search' : 'The shelf is empty' }}
      </h2>
      <p class="mt-1 max-w-sm text-sm text-text-muted">
        {{
          store.search
            ? 'Try another title or author.'
            : 'Add a novel to start. Then create volumes, and add chapters with their text inside each volume.'
        }}
      </p>
      <button v-if="!store.search" class="btn-primary press mt-6" @click="openImport()">
        <Plus :size="16" :stroke-width="2.4" /> Add your first novel
      </button>
    </div>

    <ul v-else class="mt-6 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
      <li v-for="(book, index) in store.filteredBooks" :key="book.id" class="rise" :style="{ animationDelay: `${Math.min(index, 8) * 35}ms` }">
        <div class="card press group flex items-stretch gap-1 p-2 hover:border-marmalade/60 hover:shadow-sm">
          <button
            class="flex min-w-0 flex-1 items-center gap-4 p-2 text-left"
            @click="router.push(`/book/${book.id}`)"
          >
            <div
              class="flex h-16 w-12 shrink-0 items-center justify-center rounded-lg bg-marmalade text-accent-contrast shadow-inner"
            >
              <BookAudio :size="22" :stroke-width="2" />
            </div>
            <div class="min-w-0 flex-1">
              <div class="font-display truncate text-[17px] font-semibold">{{ book.title }}</div>
              <div class="truncate text-sm text-text-muted">{{ book.author || 'Unknown author' }}</div>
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
              {{ editingBook ? 'Title and author only; volumes and chapters stay untouched.' : 'Just the title and author. Volumes and chapters come next.' }}
            </p>
          </div>
          <button class="rounded-full p-2 text-text-muted hover:bg-surface-2" @click="closeImport">
            <X :size="18" />
          </button>
        </div>

        <div class="min-h-0 flex-1 space-y-4 overflow-y-auto px-5 py-4">
          <label class="block text-sm">
            <span class="mb-1 block font-medium">Novel title</span>
            <input
              v-model="form.title"
              class="field"
              placeholder="The Name of the Wind"
              autofocus
              @keyup.enter="submitImport"
            />
          </label>
          <label class="block text-sm">
            <span class="mb-1 block font-medium">Author <span class="text-text-muted">(optional)</span></span>
            <input v-model="form.author" class="field" placeholder="Patrick Rothfuss" @keyup.enter="submitImport" />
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
    :message="deletingBook ? `“${deletingBook.title}” and all its volumes, chapters and generated audio will be removed from this device. This cannot be undone.` : ''"
    confirm-label="Delete novel"
    :busy="deleting"
    @confirm="confirmDeleteBook"
    @cancel="deletingBook = null"
  />
</template>
