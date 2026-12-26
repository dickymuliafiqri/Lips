
-- v4: volumes. A book has volumes, a volume has chapters.
CREATE TABLE IF NOT EXISTS volumes (
  id         TEXT PRIMARY KEY,
  book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  idx        INTEGER NOT NULL,
  title      TEXT NOT NULL DEFAULT 'Volume 1',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (book_id, idx)
);

ALTER TABLE chapters ADD COLUMN volume_id TEXT REFERENCES volumes(id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_volumes_book ON volumes(book_id, idx);
CREATE INDEX IF NOT EXISTS idx_chapters_volume ON chapters(volume_id, idx);
