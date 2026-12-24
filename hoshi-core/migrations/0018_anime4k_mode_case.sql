-- The default Anime4K mode was "A", but modes are lowercase: it matched no shaders and showed as "Off".
UPDATE UserConfig
SET config = json_set(
    config, '$.player.anime4kMode',
    CASE WHEN lower(json_extract(config, '$.player.anime4kMode')) IN ('a', 'b', 'c', 'aa', 'bb', 'ca')
         THEN lower(json_extract(config, '$.player.anime4kMode'))
         ELSE 'a' END
)
WHERE json_valid(config)
  AND json_extract(config, '$.player.anime4kMode') NOT IN ('a', 'b', 'c', 'aa', 'bb', 'ca');
