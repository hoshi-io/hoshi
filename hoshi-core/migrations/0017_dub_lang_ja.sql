-- The default dub language was "jp", which mpv doesn't know: Japanese is "ja".
UPDATE UserConfig
SET config = json_set(
    config, '$.player.preferredDubLang',
    trim(replace(',' || replace(lower(json_extract(config, '$.player.preferredDubLang')), ' ', '') || ',', ',jp,', ',ja,'), ',')
)
WHERE json_valid(config)
  AND ',' || replace(lower(json_extract(config, '$.player.preferredDubLang')), ' ', '') || ',' LIKE '%,jp,%';
