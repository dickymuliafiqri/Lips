export interface Book {
  id: string
  title: string
  author: string | null
  coverPath: string | null
  createdAt: number
  updatedAt: number
  chapterCount: number
}

export interface Chapter {
  id: string
  bookId: string
  idx: number
  title: string
  rawText: string
  createdAt: number
  updatedAt: number
  segmentCount: number
}

export type SegmentStatus = 'pending' | 'queued' | 'generating' | 'done' | 'error' | 'skipped'

export interface Segment {
  id: string
  chapterId: string
  idx: number
  text: string
  status: SegmentStatus
  audioPath: string | null
  durationMs: number | null
  engineId: string | null
  voiceId: string | null
  speed: number
  errorMsg: string | null
  updatedAt: number
}
