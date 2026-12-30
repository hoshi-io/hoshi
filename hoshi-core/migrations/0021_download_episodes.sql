-- Episodes saved from a torrent; all NULL for chapters.
ALTER TABLE download_items ADD COLUMN magnet TEXT;
ALTER TABLE download_items ADD COLUMN info_hash TEXT;
-- Which file of the torrent. The path is relative to the torrent's folder.
ALTER TABLE download_items ADD COLUMN file_index INTEGER;
ALTER TABLE download_items ADD COLUMN file_path TEXT;
-- Known from the start, unlike a chapter's.
ALTER TABLE download_items ADD COLUMN total_bytes INTEGER;
