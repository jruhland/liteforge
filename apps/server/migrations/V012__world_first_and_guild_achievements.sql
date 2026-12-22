-- V012: Official Blizzard Hall of Fame (Race to World First) & Guild Achievements.
-- Populated automatically by the background Battle.net Game Data API worker.

CREATE TABLE IF NOT EXISTS world_first_entries (
    flavor       TEXT   NOT NULL DEFAULT 'retail',
    raid_slug    TEXT   NOT NULL,
    raid_name    TEXT   NOT NULL,
    expansion_id BIGINT NOT NULL DEFAULT 0,
    faction      TEXT   NOT NULL,
    region       TEXT   NOT NULL DEFAULT '',
    faction_rank INT    NOT NULL,
    world_rank   INT    NOT NULL,
    bnet_guild_id BIGINT NOT NULL DEFAULT 0,
    guild_name   TEXT   NOT NULL,
    guild_slug   TEXT   NOT NULL,
    realm_name   TEXT   NOT NULL,
    realm_slug   TEXT   NOT NULL,
    completed_at BIGINT NOT NULL,
    synced_at    BIGINT NOT NULL,
    PRIMARY KEY (flavor, raid_slug, faction, guild_slug, realm_slug)
);

CREATE INDEX IF NOT EXISTS idx_world_first_flavor_raid_rank
    ON world_first_entries (flavor, raid_slug, world_rank ASC);

CREATE INDEX IF NOT EXISTS idx_world_first_flavor_latest
    ON world_first_entries (flavor, expansion_id DESC, completed_at DESC);

CREATE INDEX IF NOT EXISTS idx_world_first_guild_lookup
    ON world_first_entries (flavor, guild_slug);

CREATE TABLE IF NOT EXISTS guild_achievements (
    flavor           TEXT    NOT NULL,
    region           TEXT    NOT NULL DEFAULT 'us',
    realm_slug       TEXT    NOT NULL,
    realm_name       TEXT    NOT NULL DEFAULT '',
    guild_slug       TEXT    NOT NULL,
    guild_name       TEXT    NOT NULL,
    faction          TEXT    NOT NULL DEFAULT '',
    achievement_id   BIGINT  NOT NULL,
    achievement_name TEXT    NOT NULL,
    difficulty       TEXT    NOT NULL DEFAULT '',
    is_raid_kill     BOOLEAN NOT NULL DEFAULT FALSE,
    is_milestone     BOOLEAN NOT NULL DEFAULT FALSE,
    completed_at     BIGINT  NOT NULL,
    synced_at        BIGINT  NOT NULL,
    PRIMARY KEY (flavor, region, realm_slug, guild_slug, achievement_id)
);

CREATE INDEX IF NOT EXISTS idx_guild_achievements_guild
    ON guild_achievements (flavor, guild_slug, completed_at DESC);

CREATE INDEX IF NOT EXISTS idx_guild_achievements_raid_kills
    ON guild_achievements (flavor, is_raid_kill, completed_at DESC);

CREATE TABLE IF NOT EXISTS guild_achievement_sync_state (
    flavor         TEXT   NOT NULL,
    region         TEXT   NOT NULL,
    realm_slug     TEXT   NOT NULL,
    guild_slug     TEXT   NOT NULL,
    guild_name     TEXT   NOT NULL DEFAULT '',
    last_synced_at BIGINT NOT NULL,
    last_status    INT    NOT NULL DEFAULT 200,
    PRIMARY KEY (flavor, region, realm_slug, guild_slug)
);
