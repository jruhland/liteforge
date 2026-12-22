-- V007: Complete Postgres schema parity across all remaining domain tables and columns.
-- Covers OAuth state, community packs, armory builds/crafters, game config, wago sync,
-- and Codex metadata/spawns/comments/revisions/contributions/zone maps.

-- Column parity additions on V002-V004 tables
ALTER TABLE users
    ADD COLUMN IF NOT EXISTS bnet_access_token     TEXT,
    ADD COLUMN IF NOT EXISTS bnet_token_expires_at BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS bnet_token_scope      TEXT   NOT NULL DEFAULT '';

ALTER TABLE guilds
    ADD COLUMN IF NOT EXISTS kind       TEXT NOT NULL DEFAULT 'guild',
    ADD COLUMN IF NOT EXISTS source     TEXT NOT NULL DEFAULT 'manual',
    ADD COLUMN IF NOT EXISTS visibility TEXT NOT NULL DEFAULT 'public';

ALTER TABLE guild_members
    ADD COLUMN IF NOT EXISTS auto_joined BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE armory_characters
    ADD COLUMN IF NOT EXISTS owner_battletag TEXT  NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS reputations     JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS pvp             JSONB NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE log_reports
    ADD COLUMN IF NOT EXISTS visibility TEXT   NOT NULL DEFAULT 'public',
    ADD COLUMN IF NOT EXISTS guild_id   BIGINT REFERENCES guilds(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS raw_sha256 TEXT   NOT NULL DEFAULT '';

ALTER TABLE log_fights
    ADD COLUMN IF NOT EXISTS pull_fingerprint TEXT   NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS started_at       BIGINT NOT NULL DEFAULT 0;

ALTER TABLE log_rankings
    ADD COLUMN IF NOT EXISTS pull_fingerprint TEXT NOT NULL DEFAULT '';

ALTER TABLE addon_index
    ADD COLUMN IF NOT EXISTS description_html TEXT  NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS screenshots      JSONB NOT NULL DEFAULT '[]'::jsonb;

-- Auth OAuth flow tables
CREATE TABLE IF NOT EXISTS oauth_pending (
    state        TEXT   PRIMARY KEY,
    poll_hash    TEXT   NOT NULL UNIQUE,
    redirect_uri TEXT   NOT NULL,
    bnet_region  TEXT   NOT NULL DEFAULT 'us',
    app_callback TEXT,
    app_state    TEXT,
    return_to    TEXT,
    issued_token TEXT,
    error_msg    TEXT,
    created_at   BIGINT NOT NULL,
    expires_at   BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS oauth_exchange_codes (
    code_hash   TEXT   PRIMARY KEY,
    session_tok TEXT   NOT NULL,
    created_at  BIGINT NOT NULL,
    expires_at  BIGINT NOT NULL
);

-- Community packs (addon & leveling packs)
CREATE TABLE IF NOT EXISTS community_packs (
    id             TEXT   PRIMARY KEY,
    kind           TEXT   NOT NULL,
    slug           TEXT   NOT NULL,
    author_user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_name    TEXT   NOT NULL,
    name           TEXT   NOT NULL,
    tagline        TEXT   NOT NULL,
    description    TEXT   NOT NULL DEFAULT '',
    flavor         TEXT   NOT NULL,
    faction        TEXT   NOT NULL DEFAULT 'all',
    version        TEXT   NOT NULL DEFAULT '1.0.0',
    tags           TEXT   NOT NULL DEFAULT '',
    item_count     INT    NOT NULL DEFAULT 0,
    downloads      BIGINT NOT NULL DEFAULT 0,
    payload_gz     BYTEA  NOT NULL,
    visibility     TEXT   NOT NULL DEFAULT 'public',
    guild_id       BIGINT REFERENCES guilds(id) ON DELETE SET NULL,
    created_at     BIGINT NOT NULL,
    updated_at     BIGINT NOT NULL,
    UNIQUE (author_user_id, kind, slug)
);
CREATE INDEX IF NOT EXISTS idx_community_packs_lookup
    ON community_packs (kind, flavor, downloads DESC, updated_at DESC);

-- Armory builds & crafter directory
CREATE TABLE IF NOT EXISTS armory_builds (
    code           TEXT   PRIMARY KEY,
    author_user_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    author_name    TEXT   NOT NULL DEFAULT 'Adventurer',
    flavor         TEXT   NOT NULL,
    title          TEXT   NOT NULL,
    notes          TEXT   NOT NULL DEFAULT '',
    class_name     TEXT   NOT NULL,
    race           TEXT   NOT NULL DEFAULT '',
    faction        TEXT   NOT NULL DEFAULT '',
    level          INT    NOT NULL DEFAULT 60,
    spec_name      TEXT   NOT NULL DEFAULT '',
    talent_summary TEXT   NOT NULL DEFAULT '',
    avg_item_level INT    NOT NULL DEFAULT 0,
    equipment      JSONB  NOT NULL DEFAULT '[]'::jsonb,
    talents        JSONB  NOT NULL DEFAULT '{}'::jsonb,
    stats          JSONB  NOT NULL DEFAULT '{}'::jsonb,
    views          BIGINT NOT NULL DEFAULT 0,
    created_at     BIGINT NOT NULL,
    updated_at     BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_armory_builds_flavor
    ON armory_builds (flavor, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_armory_builds_author
    ON armory_builds (author_user_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS crafter_recipes (
    flavor            TEXT   NOT NULL,
    realm_slug        TEXT   NOT NULL,
    realm             TEXT   NOT NULL DEFAULT '',
    char_name         TEXT   NOT NULL,
    char_name_lower   TEXT   NOT NULL,
    faction           TEXT   NOT NULL DEFAULT '',
    profession        TEXT   NOT NULL,
    recipe_name       TEXT   NOT NULL,
    recipe_name_lower TEXT   NOT NULL,
    item_id           BIGINT NOT NULL DEFAULT 0,
    skill_level       INT    NOT NULL DEFAULT 0,
    updated_at        BIGINT NOT NULL,
    PRIMARY KEY (flavor, realm_slug, char_name_lower, profession, recipe_name_lower)
);
CREATE INDEX IF NOT EXISTS idx_crafter_recipes_name
    ON crafter_recipes (flavor, recipe_name_lower);
CREATE INDEX IF NOT EXISTS idx_crafter_recipes_item
    ON crafter_recipes (flavor, item_id);

-- Flavor-scoped configuration & Wago sync state
CREATE TABLE IF NOT EXISTS game_config (
    flavor     TEXT   NOT NULL,
    config_key TEXT   NOT NULL,
    version    INT    NOT NULL DEFAULT 1,
    payload    JSONB  NOT NULL DEFAULT '{}'::jsonb,
    updated_at BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (flavor, config_key)
);

CREATE TABLE IF NOT EXISTS wago_sync_state (
    product        TEXT   PRIMARY KEY,
    flavor         TEXT   NOT NULL,
    last_build     TEXT   NOT NULL DEFAULT '',
    items_synced   BIGINT NOT NULL DEFAULT 0,
    spells_synced  BIGINT NOT NULL DEFAULT 0,
    synced_at      BIGINT NOT NULL DEFAULT 0,
    schema_version INT    NOT NULL DEFAULT 1
);

-- Codex operational / community tables (companion to unified codex_entries + codex_edges)
CREATE TABLE IF NOT EXISTS codex_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS codex_contributions (
    id               BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    flavor           TEXT   NOT NULL,
    contributor      TEXT   NOT NULL,
    items_upserted   INT    NOT NULL DEFAULT 0,
    quests_upserted  INT    NOT NULL DEFAULT 0,
    npcs_upserted    INT    NOT NULL DEFAULT 0,
    objects_upserted INT    NOT NULL DEFAULT 0,
    spells_upserted  INT    NOT NULL DEFAULT 0,
    drop_samples     INT    NOT NULL DEFAULT 0,
    archive_file     TEXT   NOT NULL DEFAULT '',
    batch_sha256     TEXT   NOT NULL DEFAULT '',
    created_at       BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_codex_contributions_sha
    ON codex_contributions (batch_sha256)
    WHERE batch_sha256 <> '';

CREATE TABLE IF NOT EXISTS codex_comments (
    id               BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    flavor           TEXT    NOT NULL,
    entity_kind      TEXT    NOT NULL,
    entity_id        BIGINT  NOT NULL,
    parent_id        BIGINT  REFERENCES codex_comments(id) ON DELETE SET NULL,
    author_user_id   BIGINT  NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_battletag TEXT    NOT NULL,
    body             TEXT    NOT NULL,
    patch_tag        TEXT    NOT NULL DEFAULT '',
    updated_at       BIGINT  NOT NULL DEFAULT 0,
    is_deleted       BOOLEAN NOT NULL DEFAULT FALSE,
    created_at       BIGINT  NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_codex_comments_entity
    ON codex_comments (flavor, entity_kind, entity_id, created_at DESC);

CREATE TABLE IF NOT EXISTS codex_comment_votes (
    comment_id BIGINT   NOT NULL REFERENCES codex_comments(id) ON DELETE CASCADE,
    user_id    BIGINT   NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    vote       SMALLINT NOT NULL,
    created_at BIGINT   NOT NULL,
    PRIMARY KEY (comment_id, user_id)
);

CREATE TABLE IF NOT EXISTS codex_zone_maps (
    flavor       TEXT   NOT NULL,
    zone_key     TEXT   NOT NULL,
    zone_name    TEXT   NOT NULL,
    ui_map_id    INT    NOT NULL DEFAULT 0,
    layer_width  INT    NOT NULL DEFAULT 1002,
    layer_height INT    NOT NULL DEFAULT 668,
    tile_width   INT    NOT NULL DEFAULT 256,
    tile_height  INT    NOT NULL DEFAULT 256,
    tiles        JSONB  NOT NULL DEFAULT '[]'::jsonb,
    updated_at   BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (flavor, zone_key)
);

CREATE TABLE IF NOT EXISTS codex_spawns (
    flavor      TEXT             NOT NULL,
    entity_type TEXT             NOT NULL,
    entity_id   BIGINT           NOT NULL,
    zone_name   TEXT             NOT NULL,
    x_bucket    INT              NOT NULL,
    y_bucket    INT              NOT NULL,
    x_avg       DOUBLE PRECISION NOT NULL,
    y_avg       DOUBLE PRECISION NOT NULL,
    samples     BIGINT           NOT NULL DEFAULT 1,
    updated_at  BIGINT           NOT NULL DEFAULT 0,
    PRIMARY KEY (flavor, entity_type, entity_id, zone_name, x_bucket, y_bucket)
);
CREATE INDEX IF NOT EXISTS idx_codex_spawns_zone
    ON codex_spawns (flavor, zone_name, entity_type);

CREATE TABLE IF NOT EXISTS codex_item_revisions (
    id             BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
    flavor         TEXT   NOT NULL,
    item_id        BIGINT NOT NULL,
    version_num    INT    NOT NULL,
    patch_tag      TEXT   NOT NULL DEFAULT '',
    content_hash   TEXT   NOT NULL,
    name           TEXT   NOT NULL,
    quality        INT    NOT NULL DEFAULT 1,
    item_level     INT    NOT NULL DEFAULT 0,
    req_level      INT    NOT NULL DEFAULT 0,
    sell_copper    BIGINT NOT NULL DEFAULT 0,
    tooltip        JSONB  NOT NULL DEFAULT '[]'::jsonb,
    changed_fields JSONB  NOT NULL DEFAULT '[]'::jsonb,
    observed_at    BIGINT NOT NULL DEFAULT 0,
    UNIQUE (flavor, item_id, content_hash)
);
CREATE INDEX IF NOT EXISTS idx_codex_item_revisions_lookup
    ON codex_item_revisions (flavor, item_id, version_num DESC);
