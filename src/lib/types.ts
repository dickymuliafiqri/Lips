export interface Book {
  id: string
  title: string
  author: string | null
  coverPath: string | null
  description?: string | null
  genres?: string[]
  metadataSource?: string | null
  metadataId?: string | null
  createdAt: number
  updatedAt: number
  chapterCount: number
}

/* ---- metadata search ---- */

export interface MetadataSuggestion {
  id: string
  source: string
  title: string
  titleOriginal: string | null
  author: string | null
  year: number | null
  coverUrl: string | null
  description: string | null
  genres: string[]
  language: string | null
  externalUrl: string | null
  score: number
}

export interface MetadataSourceInfo {
  id: string
  name: string
  requiresKey: boolean
  docsUrl: string
  description: string
}

export interface CoverResult {
  path: string
  relativePath: string
  bytes: number
  contentType: string
}

/* ---- continue listening ---- */

export interface RecentListening {
  bookId: string
  bookTitle: string
  bookAuthor: string | null
  coverPath: string | null
  chapterId: string
  chapterTitle: string
  chapterIdx: number
  volumeId: string | null
  volumeTitle: string | null
  volumeIdx: number | null
  segmentId: string | null
  segmentIdx: number
  positionMs: number
  speed: number
  updatedAt: number
}

/* ---- auto update ---- */

export interface UpdateInfo {
  currentVersion: string
  latestVersion: string
  updateAvailable: boolean
  title: string
  notes: string
  publishedAt: string
  releaseUrl: string
  apkName: string
  apkUrl: string
  apkSize: number
  sha256: string | null
}

export interface UpdateDownloadResult {
  path: string
  bytes: number
  sha256: string
}

export interface UpdateDownloadProgress {
  downloaded: number
  total: number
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
  volumeId: string | null
}

export interface Volume {
  id: string
  bookId: string
  idx: number
  title: string
  createdAt: number
  updatedAt: number
  chapterCount: number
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
  effort: SegmentEffort
  errorMsg: string | null
  updatedAt: number
  words?: { startMs: number; endMs: number; text: string }[] | null
}

export type SegmentEffort = 'low' | 'medium' | 'high'

/* ---- engines ---- */

export interface CatalogVoice {
  id: string
  name: string
  language: string
  gender: string | null
}

export interface CatalogEntry {
  id: string
  name: string
  family: string
  languages: string[]
  voices: CatalogVoice[]
  sampleRate: number
  approxSize: number
  recommended: boolean
  description: string
  installed: boolean
}

export interface EngineVoice {
  id: string
  name: string
  language: string
  gender: string | null
}

export interface EngineVoiceInfo extends EngineVoice {
  isDefault: boolean
  isAvailable: boolean
}

export interface InstalledEngine {
  id: string
  name: string
  family: string
  languages: string[]
  voices: EngineVoice[]
  sampleRate: number
  modelDir: string
  installedAt: number | null
  isDefault: boolean
  sizeBytes: number
}

export interface DownloadProgress {
  engineId: string
  file: string
  downloaded: number
  total: number
}

export interface SetupState {
  setupDone: boolean
  hasEngine: boolean
}

/* ---- synthesis ---- */

export interface SegmentDone {
  segmentId: string
  chapterId: string
  idx: number
  status: SegmentStatus
  audioPath: string | null
  audioFile: string | null
  durationMs: number | null
  engineId: string | null
  voiceId: string | null
  errorMsg: string | null
}
