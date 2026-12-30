-- Chapters saved for offline reading, and the queue that saves them.
CREATE TABLE IF NOT EXISTS download_items (
    -- AUTOINCREMENT: ids name folders and image URLs, so they must never be reused.
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    cid TEXT NOT NULL,
    extension TEXT NOT NULL,
    item_id TEXT NOT NULL,
    number REAL NOT NULL,
    title TEXT NOT NULL,
    -- The cid it was queued under. Doesn't follow merges, since the files stay where they are.
    folder TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued'
        CHECK(status IN ('queued', 'downloading', 'paused', 'failed', 'done')),
    files_done INTEGER NOT NULL DEFAULT 0,
    files_total INTEGER,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    queued_at INTEGER NOT NULL,
    finished_at INTEGER,
    UNIQUE(cid, extension, item_id),
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_download_items_status ON download_items(status, queued_at);

-- Which profiles saved it. The files are shared and go away with the last one.
CREATE TABLE IF NOT EXISTS download_owners (
    download_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (download_id, user_id),
    FOREIGN KEY (download_id) REFERENCES download_items(id) ON DELETE CASCADE,
    FOREIGN KEY (user_id) REFERENCES User(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_download_owners_user ON download_owners(user_id);

-- Chapter list of titles with downloads: the cached one expires, and the reader needs it to open.
CREATE TABLE IF NOT EXISTS download_lists (
    cid TEXT NOT NULL,
    extension TEXT NOT NULL,
    items TEXT NOT NULL,
    PRIMARY KEY (cid, extension),
    FOREIGN KEY (cid) REFERENCES content(cid) ON DELETE CASCADE
);
