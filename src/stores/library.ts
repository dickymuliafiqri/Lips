import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { call } from '@/lib/tauri'
import type { Book, Chapter, Segment, Volume } from '@/lib/types'

export const useLibraryStore = defineStore('library', () => {
  const books = ref<Book[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)
  const search = ref('')

  const filteredBooks = computed(() => {
    const q = search.value.trim().toLowerCase()
    if (!q) return books.value
    return books.value.filter(
      (b) =>
        b.title.toLowerCase().includes(q) || (b.author ?? '').toLowerCase().includes(q),
    )
  })

  async function loadBooks() {
    loading.value = true
    error.value = null
    try {
      books.value = await call<Book[]>('list_books')
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  async function createBook(title: string, author?: string): Promise<Book> {
    const book = await call<Book>('create_book', { title, author: author || null })
    books.value = [book, ...books.value]
    return book
  }

  async function getBook(id: string): Promise<Book | null> {
    return call<Book | null>('get_book', { id })
  }

  async function listChapters(bookId: string): Promise<Chapter[]> {
    return call<Chapter[]>('list_chapters', { bookId })
  }

  async function createChapter(
    bookId: string,
    title: string,
    rawText: string,
    volumeId?: string | null,
  ): Promise<Chapter> {
    const chapter = await call<Chapter>('create_chapter', {
      bookId,
      title,
      rawText,
      volumeId: volumeId ?? null,
    })
    const book = books.value.find((b) => b.id === bookId)
    if (book) {
      book.chapterCount += 1
      book.updatedAt = Date.now()
    }
    return chapter
  }

  async function listVolumes(bookId: string): Promise<Volume[]> {
    return call<Volume[]>('list_volumes', { bookId })
  }

  async function getVolume(id: string): Promise<Volume | null> {
    return call<Volume | null>('get_volume', { id })
  }

  async function createVolume(bookId: string, title: string): Promise<Volume> {
    return call<Volume>('create_volume', { bookId, title })
  }

  async function listVolumeChapters(volumeId: string): Promise<Chapter[]> {
    return call<Chapter[]>('list_volume_chapters', { volumeId, bookId: null })
  }

  async function getChapter(id: string): Promise<Chapter | null> {
    return call<Chapter | null>('get_chapter', { id })
  }

  async function listSegments(chapterId: string): Promise<Segment[]> {
    return call<Segment[]>('list_segments', { chapterId })
  }

  return {
    books,
    loading,
    error,
    search,
    filteredBooks,
    loadBooks,
    createBook,
    getBook,
    listChapters,
    createChapter,
    getChapter,
    listSegments,
    listVolumes,
    getVolume,
    createVolume,
    listVolumeChapters,
  }
})
