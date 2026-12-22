-- V008: Pure DDL partial indexes for fast default verified-in-game Codex searches
-- and slot lookups. (No bulk UPDATEs inside the DDL transaction so migration finishes
-- cleanly without rewriting GIN index tuples on 256 MB Managed Postgres.)

CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_type_name
    ON codex_entries (flavor, entry_type, name_lower text_pattern_ops)
    WHERE COALESCE(data->>'crowdsourced', '') IN ('true', '1');

CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_item_quality_ilvl
    ON codex_entries (flavor, ((data->>'quality')::int) DESC, ((data->>'item_level')::int) DESC)
    WHERE entry_type = 'item'
      AND COALESCE(data->>'crowdsourced', '') IN ('true', '1');
