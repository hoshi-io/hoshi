-- Where a merged title went, so open pages, history and cached lists still find it.
CREATE TABLE IF NOT EXISTS content_redirects (
    old_cid TEXT PRIMARY KEY,
    cid TEXT NOT NULL,
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_redirect_cid ON content_redirects(cid);

-- Ids a merged title had on trackers where the other one already had an id. Without them the
-- title was created again the next time the tracker mentioned it.
CREATE TABLE IF NOT EXISTS merged_tracker_ids (
    tracker_name TEXT NOT NULL,
    tracker_id TEXT NOT NULL,
    cid TEXT NOT NULL,
    PRIMARY KEY (tracker_name, tracker_id),
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_merged_ids_cid ON merged_tracker_ids(cid);

-- Ids the user removed from a title: the ID databases would only add them back.
CREATE TABLE IF NOT EXISTS removed_tracker_ids (
    cid TEXT NOT NULL,
    tracker_name TEXT NOT NULL,
    tracker_id TEXT NOT NULL,
    PRIMARY KEY (cid, tracker_name, tracker_id),
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);

-- A page could only belong to one title, so linking it to a second one (sites that keep every
-- season on one page) did nothing. `secondary` rows are other pages of the same title on the
-- same site: they only serve to recognise the page, episodes load from the main one.
CREATE TABLE extension_sources_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cid TEXT NOT NULL,
    extension_name TEXT NOT NULL,
    extension_id TEXT NOT NULL,
    nsfw INTEGER NOT NULL DEFAULT 0,
    language TEXT,
    url TEXT,
    secondary INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    UNIQUE(cid, extension_name, extension_id),
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);
INSERT INTO extension_sources_new
    (id, cid, extension_name, extension_id, nsfw, language, url, secondary, created_at, updated_at)
SELECT e.id, e.cid, e.extension_name, e.extension_id, e.nsfw, e.language, e.url,
       EXISTS (SELECT 1 FROM extension_sources o
                WHERE o.cid = e.cid AND o.extension_name = e.extension_name AND o.id < e.id),
       e.created_at, e.updated_at
  FROM extension_sources e
 WHERE EXISTS (SELECT 1 FROM content c WHERE c.cid = e.cid);
DROP TABLE extension_sources;
ALTER TABLE extension_sources_new RENAME TO extension_sources;
CREATE UNIQUE INDEX idx_ext_main ON extension_sources(cid, extension_name) WHERE secondary = 0;
CREATE INDEX idx_ext_page ON extension_sources(extension_name, extension_id);

-- Shikimori numbers anime and manga separately and reads a bare number as an anime, so the
-- ids saved without a prefix never matched its own, and manga updates went to an anime.
UPDATE OR IGNORE tracker_mappings
   SET tracker_id = (SELECT CASE c.type WHEN 'anime' THEN 'anime:' ELSE 'manga:' END
                       FROM content c WHERE c.cid = tracker_mappings.cid) || tracker_id
 WHERE tracker_name = 'shikimori'
   AND instr(tracker_id, ':') = 0
   AND EXISTS (SELECT 1 FROM content c WHERE c.cid = tracker_mappings.cid);
-- Left: another copy of the title has it. They merge when one of them is opened.
DELETE FROM tracker_mappings WHERE tracker_name = 'shikimori' AND instr(tracker_id, ':') = 0;

-- What was sent for a manga went to the wrong title, so it isn't what Shikimori has for it.
DELETE FROM ListEntrySource
 WHERE tracker = 'shikimori'
   AND instr(remote_id, ':') = 0
   AND EXISTS (SELECT 1 FROM ListEntry le JOIN content c ON c.cid = le.cid
                WHERE le.id = ListEntrySource.entry_id AND c.type <> 'anime');
UPDATE ListEntrySource SET remote_id = 'anime:' || remote_id
 WHERE tracker = 'shikimori' AND instr(remote_id, ':') = 0;
UPDATE TrackerSyncJob
   SET remote_id = (SELECT CASE c.type WHEN 'anime' THEN 'anime:' ELSE 'manga:' END
                      FROM content c WHERE c.cid = TrackerSyncJob.cid) || remote_id
 WHERE tracker_name = 'shikimori'
   AND remote_id IS NOT NULL
   AND instr(remote_id, ':') = 0
   AND EXISTS (SELECT 1 FROM content c WHERE c.cid = TrackerSyncJob.cid);

-- MyAnimeList's light novels were saved as manga, so they never joined the same novel from
-- another tracker. Not the ones already read with a manga extension.
UPDATE content SET type = 'novel'
 WHERE type = 'manga'
   AND EXISTS (SELECT 1 FROM metadata m
                WHERE m.cid = content.cid AND m.source_name = 'mal'
                  AND replace(replace(lower(COALESCE(m.subtype, '')), '_', ''), ' ', '') IN ('novel', 'lightnovel'))
   AND NOT EXISTS (SELECT 1 FROM extension_sources e WHERE e.cid = content.cid);

DELETE FROM content_relations WHERE source_cid = target_cid;
