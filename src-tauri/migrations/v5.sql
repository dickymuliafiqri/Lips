
-- v5: optional word timings for karaoke-style highlighting (JSON array of
-- { startMs, endMs, text } produced by an aligner when available).
ALTER TABLE segments ADD COLUMN words_json TEXT;
