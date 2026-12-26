
-- v6: per-chapter playback spots (source of truth for resume; written by the
-- native player service as well as the frontend).
CREATE TABLE IF NOT EXISTS chapter_spots (
  chapter_id  TEXT PRIMARY KEY,
  segment_id  TEXT,
  idx         INTEGER NOT NULL DEFAULT 0,
  position_ms INTEGER NOT NULL DEFAULT 0,
  speed       REAL NOT NULL DEFAULT 1.0,
  updated_at  INTEGER NOT NULL
);
