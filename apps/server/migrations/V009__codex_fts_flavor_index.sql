-- V009: Flavor-scoped partial composite GIN index on verified codex_entries (`search_tsv`)
-- so default Codex searches filter by `flavor` + verified status inside the tiny GIN index
-- without touching unverified or other-flavor heap pages, followed by explicit ANALYZE.

CREATE EXTENSION IF NOT EXISTS btree_gin;

CREATE INDEX IF NOT EXISTS idx_codex_entries_verified_flavor_tsv
    ON codex_entries USING GIN (flavor, search_tsv)
    WHERE entry_type NOT IN ('item', 'spell')
       OR COALESCE(data->>'crowdsourced', '') IN ('true', '1');

-- Refresh planner statistics after V008 promotions and new index builds.
ANALYZE codex_entries;
ANALYZE codex_edges;
ANALYZE codex_spawns;
ANALYZE candles;
