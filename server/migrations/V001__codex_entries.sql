-- V001: Unified Codex entries table and backfill checkpoint tracking.
-- Schema migrations are immutable and managed exclusively by refinery
-- (`refinery_schema_history`). One-time data backfills are tracked separately
-- in `data_backfill_state` and never mixed into schema migrations.

CREATE TABLE IF NOT EXISTS codex_entries (
    flavor      TEXT    NOT NULL,
    entry_type  TEXT    NOT NULL,
    entry_id    BIGINT  NOT NULL,
    name        TEXT    NOT NULL,
    name_lower  TEXT    NOT NULL,
    icon        TEXT    NOT NULL DEFAULT '',
    zone_name   TEXT    NOT NULL DEFAULT '',
    data        JSONB   NOT NULL DEFAULT '{}'::jsonb,
    updated_at  BIGINT  NOT NULL DEFAULT 0,
    search_tsv  tsvector GENERATED ALWAYS AS (
        to_tsvector('english', COALESCE(name, '') || ' ' || COALESCE(zone_name, ''))
    ) STORED,
    PRIMARY KEY (flavor, entry_type, entry_id)
);

CREATE INDEX IF NOT EXISTS idx_codex_entries_search_tsv
    ON codex_entries USING GIN (search_tsv);

CREATE INDEX IF NOT EXISTS idx_codex_entries_type_name
    ON codex_entries (flavor, entry_type, name_lower text_pattern_ops);

CREATE INDEX IF NOT EXISTS idx_codex_entries_type_updated
    ON codex_entries (flavor, entry_type, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_codex_entries_item_quality_ilvl
    ON codex_entries (flavor, ((data->>'quality')::int) DESC, ((data->>'item_level')::int) DESC)
    WHERE entry_type = 'item';

CREATE INDEX IF NOT EXISTS idx_codex_entries_zone
    ON codex_entries (flavor, entry_type, zone_name)
    WHERE zone_name <> '';

-- Tracks resumable one-time data backfills separately from schema DDL.
CREATE TABLE IF NOT EXISTS data_backfill_state (
    job_name       TEXT        PRIMARY KEY,
    status         TEXT        NOT NULL DEFAULT 'pending',
    cursor_flavor  TEXT        NOT NULL DEFAULT '',
    cursor_id      BIGINT      NOT NULL DEFAULT -1,
    rows_processed BIGINT      NOT NULL DEFAULT 0,
    last_error     TEXT,
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
