
-- v2: generation control, per-segment progress, playback position
ALTER TABLE segments ADD COLUMN retry_count INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS playback_state (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  chapter_id  TEXT,
  segment_id  TEXT,
  position_ms INTEGER NOT NULL DEFAULT 0,
  speed       REAL NOT NULL DEFAULT 1.0,
  updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS jobs (
  id         TEXT PRIMARY KEY,
  chapter_id TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  status     TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  progress   INTEGER NOT NULL DEFAULT 0
);
