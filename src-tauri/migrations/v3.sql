
-- v3: per-segment voice/effort choices
ALTER TABLE segments ADD COLUMN effort TEXT NOT NULL DEFAULT 'medium';
