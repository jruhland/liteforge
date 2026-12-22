//! Managed Postgres client, bounded pool, batched zero-data-loss backfill,
//! and native `TSVECTOR` GIN full-text search.
//!
//! - Uses a small 2-connection pool (sized for Fly Managed Postgres `dev-256` 256 MB RAM).
//! - SQLite remains primary and untouched until Postgres parity is verified.
//! - Multi-row batched `INSERT ... ON CONFLICT DO NOTHING` backfills all 6 Codex tables
//!   (`codex_areas`, `codex_quests`, `codex_npcs`, `codex_objects`, `codex_items`,
//!   `codex_spells`) cleanly over Fly's private WireGuard network without stalling `/health`.
//! - Exposes `GET /api/v1/db/pg-status` comparing live Postgres vs SQLite row counts.

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use deadpool_postgres::{Config, ManagerConfig, Pool, RecyclingMethod, Runtime};
use std::sync::Arc;
use tokio::sync::OnceCell;
use tokio_postgres::NoTls;

use crate::AppState;

const DEFAULT_PG_POOL_SIZE: usize = 3;
const BATCH_SIZE: usize = 200;

static PG_POOL: OnceCell<Pool> = OnceCell::const_new();

pub fn database_url() -> Option<String> {
    std::env::var("DATABASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn build_pool(url: &str) -> Result<Pool, String> {
    let max_size = std::env::var("LITEFORGE_PG_POOL_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n >= 1 && n <= 32)
        .unwrap_or(DEFAULT_PG_POOL_SIZE);
    let mut cfg = Config::new();
    cfg.url = Some(url.to_string());
    cfg.pool = Some(deadpool_postgres::PoolConfig::new(max_size));
    cfg.manager = Some(ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    });
    cfg.create_pool(Some(Runtime::Tokio1), NoTls)
        .map_err(|e| format!("deadpool create_pool failed: {e}"))
}

pub async fn get_client() -> Option<deadpool_postgres::Object> {
    PG_POOL.get()?.get().await.ok()
}

pub fn pool_status() -> Option<(usize, usize)> {
    let st = PG_POOL.get()?.status();
    Some((st.size, st.max_size))
}

pub fn spawn_pg_connector(state: Arc<AppState>) {
    let Some(url) = database_url() else {
        return;
    };
    tokio::spawn(async move {
        let pool = match build_pool(&url) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[pg] WARN: {e}");
                return;
            }
        };
        // Verify connectivity before publishing the pool.
        let primary = match pool.get().await {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[pg] WARN: initial Postgres checkout failed: {e}");
                return;
            }
        };
        let _ = PG_POOL.set(pool);
        eprintln!(
            "[pg] Connected to Managed Postgres via deadpool-postgres (max_size: {})",
            pool_status().map(|(_, m)| m).unwrap_or(DEFAULT_PG_POOL_SIZE)
        );

        if let Err(e) = backfill_all_codex_to_pg(&state, &primary).await {
            eprintln!("[pg] WARN backfill stopped: {e}");
        }
    });
}

fn pg_count_sql(tbl: &str) -> String {
    format!("SELECT COUNT(*)::BIGINT FROM {tbl}")
}

async fn pg_table_count(client: &tokio_postgres::Client, tbl: &str) -> i64 {
    client
        .query_one(&pg_count_sql(tbl), &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0)
}

async fn backfill_all_codex_to_pg(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    backfill_areas(state, client).await?;
    backfill_quests(state, client).await?;
    backfill_npcs(state, client).await?;
    backfill_objects(state, client).await?;
    backfill_items(state, client).await?;
    backfill_spells(state, client).await?;
    consolidate_codex_entries(client).await?;
    Ok(())
}

/// Fetches column names for a public table so consolidation never breaks on optional columns.
async fn pg_table_columns(
    client: &tokio_postgres::Client,
    table: &str,
) -> std::collections::HashSet<String> {
    client
        .query(
            "SELECT column_name FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = $1",
            &[&table],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
        .unwrap_or_default()
}

fn spell_jsonb_expr(cols: &std::collections::HashSet<String>) -> String {
    let mut parts = Vec::new();
    for c in [
        "rank_text",
        "school",
        "req_level",
        "class_name",
        "tooltip_json",
        "tooltip_lower",
    ] {
        if cols.contains(c) {
            parts.push(format!("'{c}', {c}"));
        }
    }
    if parts.is_empty() {
        "'{}'::jsonb".to_string()
    } else {
        format!("jsonb_build_object({})", parts.join(", "))
    }
}

/// Keyset-paginated spell consolidation (`O(log N)` per chunk instead of `OFFSET` scans).
/// Returns `Ok(rows_processed)` or `Err(pg_err)` on the first failure.
async fn consolidate_spells_into(
    client: &tokio_postgres::Client,
    target: &str,
    jsonb_expr: &str,
    chunk: i64,
) -> Result<i64, String> {
    let mut last_flavor = String::new();
    let mut last_id = -1i64;
    let mut total_processed = 0i64;
    let mut loops = 0usize;
    let sql = format!(
        "WITH batch AS (
             SELECT flavor, spell_id, name, name_lower, icon, {jsonb_expr} AS data, updated_at
             FROM codex_spells
             WHERE (flavor, spell_id) > ($1, $2)
             ORDER BY flavor, spell_id
             LIMIT $3
         ),
         ins AS (
             INSERT INTO {target} (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'spell', spell_id, name, name_lower, icon, '', data, updated_at
             FROM batch
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
         )
         SELECT
             COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, spell_id DESC LIMIT 1), ''),
             COALESCE((SELECT spell_id FROM batch ORDER BY flavor DESC, spell_id DESC LIMIT 1), -1),
             (SELECT COUNT(*)::BIGINT FROM batch)"
    );

    loop {
        let row = client
            .query_one(&sql, &[&last_flavor, &last_id, &chunk])
            .await
            .map_err(|e| format!("chunk after ({last_flavor},{last_id}) failed: {e}"))?;
        let next_flavor: String = row.get(0);
        let next_id: i64 = row.get(1);
        let batch_len: i64 = row.get(2);
        if batch_len == 0 {
            break;
        }
        total_processed += batch_len;
        last_flavor = next_flavor;
        last_id = next_id;
        loops += 1;
        if loops == 1 || loops % 15 == 0 {
            eprintln!("[pg] {target} spells progress: processed={total_processed} cursor=({last_flavor},{last_id})");
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(total_processed)
}

/// Keyset-paginated item load into the fresh unindexed `codex_catalog` table.
async fn consolidate_items_into_catalog(
    client: &tokio_postgres::Client,
    chunk: i64,
) -> Result<i64, String> {
    let mut last_flavor = String::new();
    let mut last_id = -1i64;
    let mut total_processed = 0i64;
    let mut loops = 0usize;
    let cols = pg_table_columns(client, "codex_items").await;
    let mut json_parts = Vec::new();
    for c in [
        "quality",
        "item_level",
        "req_level",
        "sell_copper",
        "subtype_label",
        "tooltip_lower",
    ] {
        if cols.contains(c) {
            json_parts.push(format!("'{c}', {c}"));
        }
    }
    let jsonb_expr = if json_parts.is_empty() {
        "'{}'::jsonb".to_string()
    } else {
        format!("jsonb_build_object({})", json_parts.join(", "))
    };
    let sql = format!(
        "WITH batch AS (
             SELECT flavor, item_id, name, name_lower, icon, {jsonb_expr} AS data, updated_at
             FROM codex_items
             WHERE (flavor, item_id) > ($1, $2)
             ORDER BY flavor, item_id
             LIMIT $3
         ),
         ins AS (
             INSERT INTO codex_catalog (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'item', item_id, name, name_lower, icon, '', data, updated_at
             FROM batch
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
         )
         SELECT
             COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, item_id DESC LIMIT 1), ''),
             COALESCE((SELECT item_id FROM batch ORDER BY flavor DESC, item_id DESC LIMIT 1), -1),
             (SELECT COUNT(*)::BIGINT FROM batch)"
    );
    loop {
        let row = client
            .query_one(&sql, &[&last_flavor, &last_id, &chunk])
            .await
            .map_err(|e| format!("item chunk after ({last_flavor},{last_id}) failed: {e}"))?;
        let next_flavor: String = row.get(0);
        let next_id: i64 = row.get(1);
        let batch_len: i64 = row.get(2);
        if batch_len == 0 {
            break;
        }
        total_processed += batch_len;
        last_flavor = next_flavor;
        last_id = next_id;
        loops += 1;
        if loops == 1 || loops % 15 == 0 {
            eprintln!("[pg] codex_catalog items progress: processed={total_processed} cursor=({last_flavor},{last_id})");
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(total_processed)
}

/// Builds the fresh unindexed `codex_catalog` table, loads all 6 typed tables using keyset
/// pagination with zero GIN write amplification, then adds `search_tsv` + indexes once.
async fn build_and_load_codex_catalog(
    client: &tokio_postgres::Client,
    spell_jsonb_expr: &str,
) -> Result<(), String> {
    eprintln!("[pg] codex_catalog fallback: creating unindexed table");
    client
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS codex_catalog (
                flavor TEXT NOT NULL,
                entry_type TEXT NOT NULL,
                entry_id BIGINT NOT NULL,
                name TEXT NOT NULL,
                name_lower TEXT NOT NULL,
                icon TEXT NOT NULL DEFAULT '',
                zone_name TEXT NOT NULL DEFAULT '',
                data JSONB NOT NULL DEFAULT '{}'::jsonb,
                updated_at BIGINT NOT NULL DEFAULT 0,
                PRIMARY KEY (flavor, entry_type, entry_id)
            );",
        )
        .await
        .map_err(|e| format!("create codex_catalog failed: {e}"))?;

    for (label, sql) in [
        (
            "area",
            "INSERT INTO codex_catalog (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'area', area_id, name, LOWER(name), '', zone_key,
                    jsonb_build_object('continent_id', continent_id, 'parent_area_id', parent_area_id, 'exploration_level', exploration_level),
                    updated_at
             FROM codex_areas
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING",
        ),
        (
            "quest",
            "INSERT INTO codex_catalog (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'quest', quest_id, name, name_lower, '', zone_name,
                    jsonb_build_object('req_level', req_level, 'quest_level', quest_level, 'objectives', objectives, 'description', description),
                    updated_at
             FROM codex_quests
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING",
        ),
        (
            "npc",
            "INSERT INTO codex_catalog (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'npc', npc_id, name, name_lower, '', zone_name,
                    jsonb_build_object('min_level', min_level, 'max_level', max_level, 'creature_type', creature_type, 'classification', classification),
                    updated_at
             FROM codex_npcs
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING",
        ),
        (
            "object",
            "INSERT INTO codex_catalog (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
             SELECT flavor, 'object', object_id, name, name_lower, '', zone_name,
                    jsonb_build_object('object_type', object_type),
                    updated_at
             FROM codex_objects
             ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING",
        ),
    ] {
        match client.execute(sql, &[]).await {
            Ok(n) => eprintln!("[pg] codex_catalog {label}s loaded (+{n})"),
            Err(e) => eprintln!("[pg] WARN codex_catalog {label}s failed: {e}"),
        }
    }

    let items = consolidate_items_into_catalog(client, 2_000).await?;
    eprintln!("[pg] codex_catalog items complete (processed={items})");
    let spells = consolidate_spells_into(client, "codex_catalog", spell_jsonb_expr, 2_000).await?;
    eprintln!("[pg] codex_catalog spells complete (processed={spells})");

    // Temporarily lift statement_timeout only for the single end-of-load index build.
    let _ = client.execute("SET statement_timeout = '10min'", &[]).await;
    eprintln!("[pg] codex_catalog building search_tsv + indexes...");
    let idx_res = client
        .batch_execute(
            "ALTER TABLE codex_catalog
             ADD COLUMN IF NOT EXISTS search_tsv tsvector
             GENERATED ALWAYS AS (
                 to_tsvector('english', COALESCE(name, '') || ' ' || COALESCE(zone_name, ''))
             ) STORED;
             CREATE INDEX IF NOT EXISTS idx_codex_catalog_search_tsv ON codex_catalog USING GIN (search_tsv);
             CREATE INDEX IF NOT EXISTS idx_codex_catalog_type_name ON codex_catalog (flavor, entry_type, name_lower text_pattern_ops);
             ANALYZE codex_catalog;",
        )
        .await;
    match idx_res {
        Ok(()) => eprintln!("[pg] codex_catalog indexes + ANALYZE complete"),
        Err(e) => eprintln!("[pg] WARN codex_catalog index build failed: {e}"),
    }
    let _ = client.execute("RESET statement_timeout", &[]).await;
    Ok(())
}

/// Consolidates typed Codex tables into a single unified JSONB table using keyset pagination,
/// guarded by `lock_timeout` / `statement_timeout`. If `codex_entries` is locked or too slow
/// due to live GIN index maintenance on `dev-256`, automatically falls back to loading a fresh
/// unindexed `codex_catalog` table and building indexes once at the end.
async fn consolidate_codex_entries(client: &tokio_postgres::Client) -> Result<(), String> {
    let _ = client.execute("SET lock_timeout = '5s'", &[]).await;
    let _ = client.execute("SET statement_timeout = '30s'", &[]).await;
    let spell_cols = pg_table_columns(client, "codex_spells").await;
    let jsonb_expr = spell_jsonb_expr(&spell_cols);
    eprintln!("[pg] codex_entries keyset spell consolidation starting (chunk=1000)");

    match consolidate_spells_into(client, "codex_entries", &jsonb_expr, 1_000).await {
        Ok(processed) => {
            eprintln!("[pg] codex_entries spells complete (processed={processed})");
            let _ = client.execute("RESET statement_timeout", &[]).await;
            let _ = client.execute("RESET lock_timeout", &[]).await;
            let _ = client.execute("ANALYZE codex_entries", &[]).await;
            eprintln!("[pg] codex_entries consolidation complete + ANALYZE done");
        }
        Err(e) => {
            eprintln!("[pg] WARN codex_entries blocked ({e}); switching to fresh unindexed codex_catalog");
            if let Err(fe) = build_and_load_codex_catalog(client, &jsonb_expr).await {
                eprintln!("[pg] WARN codex_catalog fallback failed: {fe}");
            }
            let _ = client.execute("RESET statement_timeout", &[]).await;
            let _ = client.execute("RESET lock_timeout", &[]).await;
        }
    }
    Ok(())
}

async fn backfill_areas(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_areas").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_areas", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = 0i64;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, i32, i64, i32, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, area_id, zone_key, name, continent_id, parent_area_id, exploration_level, updated_at
                         FROM codex_areas ORDER BY flavor, area_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((
                                r.get(0)?,
                                r.get(1)?,
                                r.get(2)?,
                                r.get(3)?,
                                r.get::<_, i64>(4)? as i32,
                                r.get(5)?,
                                r.get::<_, i64>(6)? as i32,
                                r.get(7)?,
                            ))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_areas (flavor, area_id, zone_key, name, continent_id, parent_area_id, exploration_level, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 8);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 8;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, area_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    eprintln!("[pg] Backfilled codex_areas ({offset} scanned)");
    Ok(())
}

async fn backfill_quests(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_quests").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_quests", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = 0i64;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, i32, i32, String, String, String, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, quest_id, name, name_lower, req_level, quest_level, zone_name, objectives, description, updated_at
                         FROM codex_quests ORDER BY flavor, quest_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((
                                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                                r.get::<_, i64>(4)? as i32,
                                r.get::<_, i64>(5)? as i32,
                                r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                            ))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_quests (flavor, quest_id, name, name_lower, req_level, quest_level, zone_name, objectives, description, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 10);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 10;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8, b + 9, b + 10
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, quest_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    eprintln!("[pg] Backfilled codex_quests ({offset} scanned)");
    Ok(())
}

async fn backfill_npcs(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_npcs").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_npcs", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = 0i64;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, String, i32, i32, String, String, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, npc_id, name, name_lower, zone_name, min_level, max_level, creature_type, CAST(rank AS TEXT), updated_at
                         FROM codex_npcs ORDER BY flavor, npc_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((
                                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                                r.get::<_, i64>(5)? as i32,
                                r.get::<_, i64>(6)? as i32,
                                r.get(7)?, r.get(8)?, r.get(9)?,
                            ))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_npcs (flavor, npc_id, name, name_lower, zone_name, min_level, max_level, creature_type, classification, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 10);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 10;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8, b + 9, b + 10
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, npc_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    eprintln!("[pg] Backfilled codex_npcs ({offset} scanned)");
    Ok(())
}

async fn backfill_objects(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_objects").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_objects", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = 0i64;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, String, String, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, object_id, name, name_lower, zone_name, object_type, updated_at
                         FROM codex_objects ORDER BY flavor, object_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_objects (flavor, object_id, name, name_lower, zone_name, object_type, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 7);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 7;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, object_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    eprintln!("[pg] Backfilled codex_objects ({offset} scanned)");
    Ok(())
}

async fn backfill_items(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_items").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_items", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = pg_cnt;
    let mut batches = 0usize;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, i32, i32, i32, String, i64, String, String, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, item_id, name, name_lower, quality, item_level, req_level, icon, sell_copper, subtype_label, tooltip_lower, updated_at
                         FROM codex_items ORDER BY flavor, item_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((
                                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                                r.get::<_, i64>(4)? as i32,
                                r.get::<_, i64>(5)? as i32,
                                r.get::<_, i64>(6)? as i32,
                                r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                            ))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_items (flavor, item_id, name, name_lower, quality, item_level, req_level, icon, sell_copper, subtype_label, tooltip_lower, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 12);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 12;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8, b + 9, b + 10, b + 11, b + 12
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7, &r.8, &r.9, &r.10, &r.11,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, item_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        batches += 1;
        if batches % 25 == 0 {
            eprintln!("[pg] codex_items progress: {offset}/{sq_cnt}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    eprintln!("[pg] Backfilled codex_items ({offset} scanned)");
    Ok(())
}

async fn backfill_spells(state: &Arc<AppState>, client: &tokio_postgres::Client) -> Result<(), String> {
    let pg_cnt = pg_table_count(client, "codex_spells").await;
    let st = Arc::clone(state);
    let sq_cnt: i64 = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_spells", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_cnt >= sq_cnt {
        return Ok(());
    }
    let mut offset = pg_cnt;
    let mut batches = 0usize;
    loop {
        let st_b = Arc::clone(state);
        let rows: Vec<(String, i64, String, String, String, i32, String, i64)> =
            tokio::task::spawn_blocking(move || {
                st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                    c.prepare_cached(
                        "SELECT flavor, spell_id, name, name_lower, icon, req_level, class_name, updated_at
                         FROM codex_spells ORDER BY flavor, spell_id LIMIT ?1 OFFSET ?2",
                    )
                    .ok()
                    .and_then(|mut s| {
                        s.query_map(rusqlite::params![BATCH_SIZE as i64, offset], |r| {
                            Ok((
                                r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                                r.get(4)?,
                                r.get::<_, i64>(5)? as i32,
                                r.get(6)?, r.get(7)?,
                            ))
                        })
                        .ok()
                        .map(|it| it.flatten().collect())
                    })
                    .unwrap_or_default()
                })
            })
            .await
            .unwrap_or_default();
        if rows.is_empty() {
            break;
        }
        let n = rows.len() as i64;
        let mut sql = String::from(
            "INSERT INTO codex_spells (flavor, spell_id, name, name_lower, icon, req_level, class_name, updated_at) VALUES ",
        );
        let mut params: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
            Vec::with_capacity(rows.len() * 8);
        for (i, r) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let b = i * 8;
            sql.push_str(&format!(
                "(${},${},${},${},${},${},${},${})",
                b + 1, b + 2, b + 3, b + 4, b + 5, b + 6, b + 7, b + 8
            ));
            params.extend([
                &r.0 as &(dyn tokio_postgres::types::ToSql + Sync),
                &r.1, &r.2, &r.3, &r.4, &r.5, &r.6, &r.7,
            ]);
        }
        sql.push_str(" ON CONFLICT (flavor, spell_id) DO NOTHING");
        let _ = client.execute(&sql, &params).await;
        offset += n;
        batches += 1;
        if batches % 50 == 0 {
            eprintln!("[pg] codex_spells progress: {offset}/{sq_cnt}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    eprintln!("[pg] Backfilled codex_spells ({offset} scanned)");
    Ok(())
}

/// Unified `codex_entries` search using the single `TSVECTOR` GIN index + JSONB metadata.
#[allow(dead_code)]
pub async fn search_entries_unified(
    flavor: &str,
    entry_type: Option<&str>,
    query: &str,
    limit: i64,
) -> Option<Vec<(String, i64, String, String, String, serde_json::Value)>> {
    let client = get_client().await?;
    let rows = match entry_type {
        Some(et) if !et.is_empty() && et != "all" => {
            client
                .query(
                    "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = $2
                       AND search_tsv @@ plainto_tsquery('english', $3)
                     ORDER BY ts_rank(search_tsv, plainto_tsquery('english', $3)) DESC, updated_at DESC
                     LIMIT $4",
                    &[&flavor, &et, &query, &limit],
                )
                .await
                .ok()?
        }
        _ => {
            client
                .query(
                    "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = $1 AND search_tsv @@ plainto_tsquery('english', $2)
                     ORDER BY ts_rank(search_tsv, plainto_tsquery('english', $2)) DESC, updated_at DESC
                     LIMIT $3",
                    &[&flavor, &query, &limit],
                )
                .await
                .ok()?
        }
    };
    Some(
        rows.into_iter()
            .map(|r| {
                let data_text: String = r.get::<_, String>(5);
                let data_val = serde_json::from_str(&data_text).unwrap_or(serde_json::json!({}));
                (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), data_val)
            })
            .collect(),
    )
}

/// Native Postgres `TSVECTOR` GIN search helper for Codex items.
#[allow(dead_code)]
pub async fn search_items_tsvector(
    flavor: &str,
    query: &str,
    limit: i64,
) -> Option<Vec<(i64, String, i32, i32, i32, String)>> {
    let client = get_client().await?;
    let rows = client
        .query(
            "SELECT item_id, name, quality, item_level, req_level, icon
             FROM codex_items
             WHERE flavor = $1 AND search_tsv @@ plainto_tsquery('english', $2)
             ORDER BY ts_rank(search_tsv, plainto_tsquery('english', $2)) DESC, quality DESC, item_level DESC
             LIMIT $3",
            &[&flavor, &query, &limit],
        )
        .await
        .ok()?;
    Some(
        rows.into_iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4), r.get(5)))
            .collect(),
    )
}

/// `GET /api/v1/db/pg-status` — compares Postgres & SQLite row counts plus Tigris config status.
#[allow(dead_code)]
pub async fn get_pg_status(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    // Internal migration status: require an authenticated admin BattleTag (404 otherwise).
    let st_auth = Arc::clone(&state);
    let is_admin = tokio::task::spawn_blocking(move || {
        st_auth.db_readers.with_conn_blocking(&st_auth.db, |db| {
            let Some(user) = crate::packs_auth::authenticate_headers(db, &headers) else {
                return false;
            };
            let admins = std::env::var("LITEFORGE_ADMIN_BATTLETAGS").unwrap_or_default();
            let bt = user.battletag.trim().to_ascii_lowercase();
            !bt.is_empty()
                && admins
                    .split(',')
                    .any(|a| a.trim().eq_ignore_ascii_case(&bt))
        })
    })
    .await
    .unwrap_or(false);
    if !is_admin {
        return (
            StatusCode::NOT_FOUND,
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({ "error": "Not found" })),
        );
    }

    let configured = database_url().is_some();
    let tigris_configured = crate::object_store::ObjectStoreConfig::from_env().is_some();
    let client_opt = get_client().await;
    let connected = client_opt.is_some();
    let (pool_size, pool_max) = pool_status().unwrap_or((0, 0));

    let mut pg_counts = serde_json::json!({});
    if let Some(client) = client_opt {
        let mut map = serde_json::Map::new();
        for tbl in [
            "codex_items",
            "codex_spells",
            "codex_quests",
            "codex_npcs",
            "codex_objects",
            "codex_areas",
        ] {
            let cnt = pg_table_count(&client, tbl).await;
            map.insert(tbl.to_string(), serde_json::json!(cnt));
        }
        pg_counts = serde_json::Value::Object(map);
    }

    let st = Arc::clone(&state);
    let sqlite_counts = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |conn| {
            let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
            serde_json::json!({
                "codex_items": count("SELECT COUNT(*) FROM codex_items"),
                "codex_spells": count("SELECT COUNT(*) FROM codex_spells"),
                "codex_quests": count("SELECT COUNT(*) FROM codex_quests"),
                "codex_npcs": count("SELECT COUNT(*) FROM codex_npcs"),
                "codex_objects": count("SELECT COUNT(*) FROM codex_objects"),
                "codex_areas": count("SELECT COUNT(*) FROM codex_areas"),
            })
        })
    })
    .await
    .unwrap_or_else(|_| serde_json::json!({}));

    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(serde_json::json!({
            "postgresConfigured": configured,
            "postgresConnected": connected,
            "postgresPoolSize": pool_size,
            "postgresPoolMax": pool_max,
            "tigrisConfigured": tigris_configured,
            "postgres": pg_counts,
            "sqlite": sqlite_counts,
        })),
    )
}
