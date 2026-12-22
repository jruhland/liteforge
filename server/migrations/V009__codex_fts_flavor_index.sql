-- V009: Flavor-scoped composite GIN indexes on codex_entries (`search_tsv`)
-- so full-text + prefix Codex searches filter by `flavor` (and verified status)
-- inside the GIN index without scanning other WoW editions' heap pages,
-- followed by explicit ANALYZE on core Codex & Market tables.

CREATE EXTENSION IF NOT EXISTS btree_gin;

-- Partial composite GIN index for default verified-in-game Codex search (~3% of table; stays hot in RAM).
CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_flavor_tsv
    ON codex_entries USING GIN (flavor, search_tsv)
    WHERE entry_type NOT IN ('item', 'spell')
       OR COALESCE(data->>'crowdsourced', '') IN ('true', '1');

-- Full composite GIN index for `includeUnverified=1` searches scoped to a single WoW flavor.
CREATE INDEX IF NOT EXISTS idx_codex_entries_flavor_tsv
    ON codex_entries USING GIN (flavor, search_tsv);

-- Refresh planner statistics after V008 updates/deletes and new index builds.
ANALYZE codex_entries;
ANALYZE codex_edges;
ANALYZE codex_spawns;
ANALYZE candles;
