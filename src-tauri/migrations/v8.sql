
-- v8: book metadata filled from the online catalogue search (description,
-- genres, and the source/record it came from). cover_path already exists.
ALTER TABLE books ADD COLUMN description TEXT;
ALTER TABLE books ADD COLUMN genres TEXT;
ALTER TABLE books ADD COLUMN metadata_source TEXT;
ALTER TABLE books ADD COLUMN metadata_id TEXT;
