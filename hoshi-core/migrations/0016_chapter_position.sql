-- How far into the chapter the reader was (0..1), so it reopens at the same place in any layout.
ALTER TABLE ChapterProgress ADD COLUMN position REAL;
