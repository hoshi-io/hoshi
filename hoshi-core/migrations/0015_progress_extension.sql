-- Extension the entry was last watched/read with, so it can be preselected next time.
ALTER TABLE AnimeProgress ADD COLUMN extension TEXT;
ALTER TABLE ChapterProgress ADD COLUMN extension TEXT;
