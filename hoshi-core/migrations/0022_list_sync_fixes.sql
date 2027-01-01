-- MangaBaka's latest chapter was saved as the total of ongoing series, which marked them as
-- completed and stopped the progress there.
UPDATE metadata
   SET eps_or_chapters = '0'
 WHERE source_name = 'mangabaka'
   AND COALESCE(status, '') <> '"completed"';

-- Entries made private on the tracker stayed public here, and the next push undid it there.
-- Left alone if the choice was made in the app.
UPDATE ListEntry
   SET is_private = 1
 WHERE is_private = 0
   AND EXISTS (SELECT 1 FROM ListEntrySource s
                WHERE s.entry_id = ListEntry.id
                  AND s.tracker IN ('anilist', 'kitsu', 'mangabaka')
                  AND json_valid(s.remote_snapshot)
                  AND json_extract(s.remote_snapshot, '$.isPrivate') = 1)
   AND NOT EXISTS (SELECT 1 FROM ListEntryChange c
                    WHERE c.entry_id = ListEntry.id AND c.field = 'is_private' AND c.source = 'LOCAL');
