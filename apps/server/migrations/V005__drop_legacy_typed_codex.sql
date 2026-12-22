-- V005: Drop legacy duplicated typed Codex tables now that all 866,321 rows
-- are verified in the unified `codex_entries` table (`V001`).
-- Reclaims ~1.5+ GB of disk and index overhead on Managed Postgres.

DROP TABLE IF EXISTS codex_areas;
DROP TABLE IF EXISTS codex_quests;
DROP TABLE IF EXISTS codex_npcs;
DROP TABLE IF EXISTS codex_objects;
DROP TABLE IF EXISTS codex_items;
DROP TABLE IF EXISTS codex_spells;
