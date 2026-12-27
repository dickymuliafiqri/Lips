import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { call } from '@/lib/tauri'
import { logger } from '@/lib/logger'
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
      logger.debug('lips::library', 'books loaded', { count: books.value.length })
    } catch (e) {
      error.value = String(e)
      logger.error('lips::library', 'failed to load books', { error: String(e) })
    } finally {
      loading.value = false
    }
  }

  async function createBook(
    title: string,
    author?: string,
    extra?: {
      coverPath?: string | null
      description?: string | null
      genres?: string[]
      metadataSource?: string | null
      metadataId?: string | null
    },
  ): Promise<Book> {
    const book = await call<Book>('create_book', {
      title,
      author: author || null,
      coverPath: extra?.coverPath ?? null,
      description: extra?.description ?? null,
      genres: extra?.genres ?? null,
      metadataSource: extra?.metadataSource ?? null,
      metadataId: extra?.metadataId ?? null,
    })
    books.value = [book, ...books.value]
    return book
  }

  async function updateBook(
    id: string,
    title: string,
    author?: string,
    extra?: {
      coverPath?: string | null
      description?: string | null
      genres?: string[]
      metadataSource?: string | null
      metadataId?: string | null
    },
  ): Promise<Book> {
    // undefined = leave untouched, null = clear (matches the backend's
    // Option<Option<String>>).
    const args: Record<string, unknown> = {
      id,
      title,
      author: author || null,
    }
    if (extra) {
      if (extra.coverPath !== undefined) args.coverPath = extra.coverPath
      if (extra.description !== undefined) args.description = extra.description
      if (extra.genres !== undefined) args.genres = extra.genres
      if (extra.metadataSource !== undefined) args.metadataSource = extra.metadataSource
      if (extra.metadataId !== undefined) args.metadataId = extra.metadataId
    }
    const book = await call<Book>('update_book', args)
    const at = books.value.findIndex((b) => b.id === id)
    if (at >= 0) books.value[at] = book
    return book
  }

  async function deleteBook(id: string): Promise<void> {
    await call<void>('delete_book', { id })
    books.value = books.value.filter((b) => b.id !== id)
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
    logger.info('lips::library', 'creating chapter', {
      bookId,
      title,
      textChars: rawText.length,
      volumeId: volumeId ?? null,
    })
    const chapter = await call<Chapter>('create_chapter', {
      bookId,
      title,
      rawText,
      volumeId: volumeId ?? null,
    })
    logger.info('lips::library', 'chapter created', {
      chapterId: chapter.id,
      segments: chapter.segmentCount,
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

  async function updateVolume(id: string, title: string): Promise<Volume> {
    return call<Volume>('update_volume', { id, title })
  }

  async function deleteVolume(id: string): Promise<void> {
    await call<void>('delete_volume', { id })
  }

  async function updateChapter(
    id: string,
    title: string,
    rawText: string | null,
    volumeId: string | null,
  ): Promise<Chapter> {
    return call<Chapter>('update_chapter', { id, title, rawText, volumeId })
  }

  async function deleteChapter(id: string): Promise<void> {
    await call<void>('delete_chapter', { id })
  }

  async function createSegment(chapterId: string, text: string): Promise<Segment> {
    return call<Segment>('create_segment', { chapterId, text })
  }

  async function updateSegment(id: string, text: string): Promise<Segment> {
    return call<Segment>('update_segment', { id, text })
  }

  async function deleteSegment(id: string): Promise<void> {
    await call<void>('delete_segment', { id })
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
    updateBook,
    deleteBook,
    getBook,
    listChapters,
    createChapter,
    updateChapter,
    deleteChapter,
    getChapter,
    listSegments,
    createSegment,
    updateSegment,
    deleteSegment,
    listVolumes,
    getVolume,
    createVolume,
    updateVolume,
    deleteVolume,
    listVolumeChapters,
  }
})
