-- V008: Verified-in-game Codex partial indexes, dev/placeholder cleanup,
-- and promotion of real in-game observations (AH candles, Armory gear,
-- Loot Council awards, in-game tooltips, and observed graph edges).

-- 1. Promote items already observed on the live Auction House (`candles`).
UPDATE codex_entries c
SET data = c.data || '{"crowdsourced": true}'::jsonb
FROM (
    SELECT DISTINCT flavor, item_id
    FROM candles
    WHERE item_id > 0
) m
WHERE c.flavor = m.flavor
  AND c.entry_type = 'item'
  AND c.entry_id = m.item_id
  AND COALESCE(c.data->>'crowdsourced', '') NOT IN ('true', '1');

-- 2. Promote items equipped on real synced characters (`armory_characters`).
UPDATE codex_entries c
SET data = c.data || '{"crowdsourced": true}'::jsonb
FROM (
    SELECT DISTINCT
        ac.flavor,
        COALESCE(NULLIF(eq->>'itemId', ''), NULLIF(eq->>'item_id', ''))::bigint AS item_id
    FROM armory_characters ac
    CROSS JOIN LATERAL jsonb_array_elements(
        CASE WHEN jsonb_typeof(ac.equipment) = 'array' THEN ac.equipment ELSE '[]'::jsonb END
    ) AS eq
    WHERE COALESCE(NULLIF(eq->>'itemId', ''), NULLIF(eq->>'item_id', '')) ~ '^[0-9]+$'
) equipped
WHERE c.flavor = equipped.flavor
  AND c.entry_type = 'item'
  AND c.entry_id = equipped.item_id
  AND equipped.item_id > 0
  AND COALESCE(c.data->>'crowdsourced', '') NOT IN ('true', '1');

-- 3. Promote items awarded in Loot Council (`guild_loot_awards`).
UPDATE codex_entries c
SET data = c.data || '{"crowdsourced": true}'::jsonb
FROM (
    SELECT DISTINCT g.flavor, a.item_id
    FROM guild_loot_awards a
    JOIN guilds g ON g.id = a.guild_id
    WHERE a.item_id > 0
) aw
WHERE c.flavor = aw.flavor
  AND c.entry_type = 'item'
  AND c.entry_id = aw.item_id
  AND COALESCE(c.data->>'crowdsourced', '') NOT IN ('true', '1');

-- 4. Promote items & spells that carry real in-game tooltip/runtime scans
-- (Wago DB2 never writes `tooltip_lines`, `rank_text`, `cost_text`, or `cast_time_text`).
UPDATE codex_entries
SET data = data || '{"crowdsourced": true}'::jsonb
WHERE entry_type IN ('item', 'spell')
  AND COALESCE(data->>'crowdsourced', '') NOT IN ('true', '1')
  AND (
      (jsonb_typeof(data->'tooltip_lines') = 'array' AND jsonb_array_length(data->'tooltip_lines') > 0)
      OR (entry_type = 'spell' AND (
          COALESCE(data->>'rank_text', '') <> ''
          OR COALESCE(data->>'cost_text', '') <> ''
          OR COALESCE(data->>'cast_time_text', '') <> ''
      ))
  );

-- 5. Promote items & spells linked to player-observed in-game edges
-- (actual NPC drops, container loot, vendor stock, quest rewards/objectives, NPC casts, trainers).
UPDATE codex_entries c
SET data = c.data || '{"crowdsourced": true}'::jsonb
FROM (
    SELECT DISTINCT flavor, to_type AS entry_type, to_id AS entry_id
    FROM codex_edges
    WHERE to_type IN ('item', 'spell')
      AND (
          samples > 0
          OR rel IN ('drops', 'contains', 'sells', 'casts', 'teaches', 'rewards', 'reward_choice', 'requires')
      )
) obs
WHERE c.flavor = obs.flavor
  AND c.entry_type = obs.entry_type
  AND c.entry_id = obs.entry_id
  AND COALESCE(c.data->>'crowdsourced', '') NOT IN ('true', '1');

-- 6. Remove obvious unverified Blizzard dev/QA/placeholder/monster DB2 rows.
DELETE FROM codex_entries
WHERE entry_type IN ('item', 'spell')
  AND COALESCE(data->>'crowdsourced', '') NOT IN ('true', '1')
  AND (
      name ~* '(\[ph\]|\[dnt\]|\(ph\)|\(dnt\)|\(test\)|\(nyi\)|\(deprecated\)|\(old\))'
      OR name_lower LIKE 'zzold%'
      OR name_lower LIKE 'monster - %'
      OR name_lower LIKE 'npc - %'
      OR name_lower LIKE 'qa - %'
      OR name_lower LIKE 'qa_%'
      OR name_lower LIKE 'test - %'
      OR name_lower LIKE 'old - %'
      OR name_lower LIKE 'deprecated%'
      OR name_lower LIKE 'debug %'
      OR name_lower LIKE '%do not use%'
      OR name_lower LIKE '%donotuse%'
      OR name_lower IN ('test', 'placeholder', 'unused', 'nyi')
  );

-- 7. Partial indexes for fast default verified-in-game Codex searches and slot lookups.
CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_type_name
    ON codex_entries (flavor, entry_type, name_lower text_pattern_ops)
    WHERE COALESCE(data->>'crowdsourced', '') IN ('true', '1');

CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_item_quality_ilvl
    ON codex_entries (flavor, ((data->>'quality')::int) DESC, ((data->>'item_level')::int) DESC)
    WHERE entry_type = 'item'
      AND COALESCE(data->>'crowdsourced', '') IN ('true', '1');
