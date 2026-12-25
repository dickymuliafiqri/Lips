-- Lips initial schema (migration v1).
-- Guarded with IF NOT EXISTS so the Rust fallback runner and the
-- tauri-plugin-sql migrator can both apply it without conflicts.

CREATE TABLE IF NOT EXISTS books (
  id          TEXT PRIMARY KEY,
  title       TEXT NOT NULL,
  author      TEXT,
  cover_path  TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS chapters (
  id         TEXT PRIMARY KEY,
  book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  idx        INTEGER NOT NULL,
  title      TEXT NOT NULL DEFAULT 'Untitled',
  raw_text   TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (book_id, idx)
);

CREATE TABLE IF NOT EXISTS segments (
  id          TEXT PRIMARY KEY,
  chapter_id  TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  idx         INTEGER NOT NULL,
  text        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'pending',
  audio_path  TEXT,
  duration_ms INTEGER,
  engine_id   TEXT,
  voice_id    TEXT,
  speed       REAL NOT NULL DEFAULT 1.0,
  error_msg   TEXT,
  updated_at  INTEGER NOT NULL,
  UNIQUE (chapter_id, idx)
);

CREATE TABLE IF NOT EXISTS engines (
  id           TEXT PRIMARY KEY,
  name         TEXT NOT NULL,
  family       TEXT NOT NULL,
  languages    TEXT NOT NULL DEFAULT '[]',
  model_dir    TEXT NOT NULL,
  installed_at INTEGER,
  is_default   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS voices (
  id        TEXT PRIMARY KEY,
  engine_id TEXT NOT NULL REFERENCES engines(id) ON DELETE CASCADE,
  name      TEXT NOT NULL,
  language  TEXT NOT NULL,
  gender    TEXT,
  sample_path TEXT,
  meta      TEXT
);

CREATE TABLE IF NOT EXISTS settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS jobs (
  id         TEXT PRIMARY KEY,
  chapter_id TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  status     TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  progress   INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_segments_chapter ON segments(chapter_id, idx);
CREATE INDEX IF NOT EXISTS idx_chapters_book ON chapters(book_id, idx);
