-- MangaUpdates' ids were saved as each source writes them, so a title never matched itself: with
-- zeros in front (MangaBaka), without them (MangaUpdates), or as Kitsu's numbers from before 2022,
-- which are other ids. Where another entry has the same id already, it stays for the duplicates
-- check to join them.
DELETE FROM tracker_mappings
 WHERE tracker_name = 'mangaupdates' AND length(tracker_id) < 7 AND tracker_id NOT GLOB '*[^0-9]*';
UPDATE OR IGNORE tracker_mappings SET tracker_id = ltrim(tracker_id, '0')
 WHERE tracker_name = 'mangaupdates' AND tracker_id LIKE '0%';
UPDATE OR IGNORE merged_tracker_ids SET tracker_id = ltrim(tracker_id, '0')
 WHERE tracker_name = 'mangaupdates' AND tracker_id LIKE '0%';
UPDATE OR IGNORE removed_tracker_ids SET tracker_id = ltrim(tracker_id, '0')
 WHERE tracker_name = 'mangaupdates' AND tracker_id LIKE '0%';
UPDATE ListEntrySource SET remote_id = ltrim(remote_id, '0')
 WHERE tracker = 'mangaupdates' AND remote_id LIKE '0%';
