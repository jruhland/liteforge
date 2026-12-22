-- V006: Unified Codex knowledge graph edges table.
-- Mirrors `codex_entries` (V001): every relationship between any two Codex entities
-- (item, spell, quest, npc, object, area, faction) is a single directed edge row
-- instead of separate typed join tables or embedded JSON arrays.

CREATE TABLE IF NOT EXISTS codex_edges (
    flavor      TEXT    NOT NULL,
    from_type   TEXT    NOT NULL,
    from_id     BIGINT  NOT NULL,
    rel         TEXT    NOT NULL,
    to_type     TEXT    NOT NULL,
    to_id       BIGINT  NOT NULL,
    count       BIGINT  NOT NULL DEFAULT 1,
    samples     BIGINT  NOT NULL DEFAULT 0,
    meta        JSONB   NOT NULL DEFAULT '{}'::jsonb,
    updated_at  BIGINT  NOT NULL DEFAULT 0,
    PRIMARY KEY (flavor, from_type, from_id, rel, to_type, to_id)
);

-- Reverse adjacency lookup (e.g. item <- drops <- npc, item <- reagent <- spell, item <- requires <- quest)
CREATE INDEX IF NOT EXISTS idx_codex_edges_to
    ON codex_edges (flavor, to_type, to_id, rel, from_type, from_id);

-- Relation scan index (e.g. list all edges of a given relation type within a flavor)
CREATE INDEX IF NOT EXISTS idx_codex_edges_rel
    ON codex_edges (flavor, rel, from_type);
