-- V010: Drop orphaned pre-refinery table `codex_entries_v2` (386 MB) and 8 unused
-- duplicate `idx_ce_*` indexes on `codex_entries` (260 MB, including redundant full
-- JSONB GIN `idx_ce_data` and duplicate TSV GIN `idx_ce_tsv`), then refresh planner stats.

DROP TABLE IF EXISTS codex_entries_v2;

DROP INDEX IF EXISTS idx_ce_flavor_type_name;
DROP INDEX IF EXISTS idx_ce_data;
DROP INDEX IF EXISTS idx_ce_flavor_name_pat;
DROP INDEX IF EXISTS idx_ce_tsv;
DROP INDEX IF EXISTS idx_ce_spell_lvl;
DROP INDEX IF EXISTS idx_ce_item_equip;
DROP INDEX IF EXISTS idx_ce_item_quality_ilvl;
DROP INDEX IF EXISTS idx_ce_zone;

ANALYZE codex_entries;
ANALYZE candles;
ANALYZE codex_edges;
ANALYZE codex_spawns;
ANALYZE codex_item_revisions;
ANALYZE news_posts;
ANALYZE users;
ANALYZE sessions;
