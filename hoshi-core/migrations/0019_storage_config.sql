-- The cache limits moved from the torrent settings to their own section. The default keep time
-- went from 6 hours to 3 days, so whoever still had the old default gets the new one.
UPDATE UserConfig
SET config = json_remove(
    json_set(config, '$.storage', json_object(
        'maxCacheBytes', COALESCE(json_extract(config, '$.torrent.maxDiskUsageBytes'), 10737418240),
        'cacheTtlSeconds', COALESCE(NULLIF(json_extract(config, '$.torrent.finishedFileTtlSeconds'), 21600), 259200),
        'minFreeBytes', COALESCE(json_extract(config, '$.torrent.minFreeDiskSpaceBytes'), 2147483648)
    )),
    '$.torrent.maxDiskUsageBytes',
    '$.torrent.finishedFileTtlSeconds',
    '$.torrent.minFreeDiskSpaceBytes'
)
WHERE json_valid(config)
  AND json_type(config, '$.torrent') = 'object';
