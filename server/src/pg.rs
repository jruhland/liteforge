//! Managed Postgres client, bounded `deadpool-postgres` pool, versioned
//! `refinery` schema migrations (`server/migrations/V*.sql`), and native
//! `TSVECTOR` GIN search over the unified `codex_entries` table.
//!
//! - Schema DDL is managed exclusively by `refinery` (`refinery_schema_history`).
//!   Never add ad-hoc `CREATE TABLE IF NOT EXISTS` or runtime table-swap fallbacks here.
//! - One-time data backfills are strictly separated from schema migrations, tracked in
//!   `data_backfill_state`, use tiny 100-row keyset chunks with zero `COUNT(*)`, and
//!   only run when `LITEFORGE_PG_BACKFILL=1`.

use deadpool_postgres::{Config, ManagerConfig, Pool, RecyclingMethod, Runtime};
use std::sync::Arc;
use tokio::sync::OnceCell;
use tokio_postgres::NoTls;

use crate::AppState;

const DEFAULT_PG_POOL_SIZE: usize = 3;
const BACKFILL_CHUNK: i64 = 100;

static PG_POOL: OnceCell<Pool> = OnceCell::const_new();

mod embedded {
    use refinery::embed_migrations;
    embed_migrations!("migrations");
}

pub fn database_url() -> Option<String> {
    std::env::var("DATABASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Formats a `tokio_postgres::Error` with its real SQLSTATE, message, and detail
/// instead of the opaque `"db error"` returned by `Display`.
pub fn fmt_pg_err(e: &tokio_postgres::Error) -> String {
    if let Some(db) = e.as_db_error() {
        let mut msg = format!("[{}] {}", db.code().code(), db.message());
        if let Some(detail) = db.detail() {
            msg.push_str(&format!(" ({detail})"));
        }
        msg
    } else {
        e.to_string()
    }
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

/// Runs embedded `refinery` migrations inside transactional boundaries.
/// Uses a generous `statement_timeout` because building a GIN index across hundreds of
/// thousands of rows on `dev-256` takes longer than the 30s backfill chunk timeout.
pub async fn run_migrations(client: &mut tokio_postgres::Client) -> Result<(), String> {
    let _ = client.execute("SET lock_timeout = '10s'", &[]).await;
    let _ = client.execute("SET statement_timeout = '10min'", &[]).await;
    let res = embedded::migrations::runner()
        .run_async(client)
        .await
        .map_err(|e| format!("refinery migration failed: {e:?}"));
    let _ = client.execute("RESET statement_timeout", &[]).await;
    let _ = client.execute("RESET lock_timeout", &[]).await;
    let report = res?;
    let applied = report.applied_migrations();
    if applied.is_empty() {
        eprintln!("[pg] refinery schema up to date");
    } else {
        for m in applied {
            eprintln!("[pg] refinery applied V{} ({})", m.version(), m.name());
        }
    }
    Ok(())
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
        let mut client = match pool.get().await {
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

        if let Err(e) = run_migrations(&mut client).await {
            eprintln!("[pg] WARN: {e}");
            return;
        }

        if std::env::var("LITEFORGE_PG_BACKFILL").as_deref() == Ok("1") {
            if let Err(e) = run_all_codex_entries_backfills(&client).await {
                eprintln!("[pg] WARN backfill stopped: {e}");
            }
            crate::pg_backfill_market::run_market_core_backfills(&state, &client).await;
            crate::pg_backfill_domain::run_domain_backfills(&state, &client).await;
        }
    });
}

struct BackfillSpec {
    job_name: &'static str,
    label: &'static str,
    sql: &'static str,
}

const CODEX_BACKFILL_JOBS: &[BackfillSpec] = &[
    BackfillSpec {
        job_name: "codex_entries_areas_v1",
        label: "areas",
        sql: "WITH batch AS (
                  SELECT flavor, area_id AS entry_id, name, LOWER(name) AS name_lower,
                         ''::text AS icon, zone_key AS zone_name, updated_at,
                         jsonb_build_object(
                             'continent_id', continent_id,
                             'parent_area_id', parent_area_id,
                             'exploration_level', exploration_level
                         ) AS data
                  FROM codex_areas
                  WHERE (flavor, area_id) > ($1, $2)
                  ORDER BY flavor, area_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'area', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
    BackfillSpec {
        job_name: "codex_entries_quests_v1",
        label: "quests",
        sql: "WITH batch AS (
                  SELECT flavor, quest_id AS entry_id, name, name_lower,
                         ''::text AS icon, zone_name, updated_at,
                         jsonb_build_object(
                             'req_level', req_level,
                             'quest_level', quest_level,
                             'objectives', objectives,
                             'description', description
                         ) AS data
                  FROM codex_quests
                  WHERE (flavor, quest_id) > ($1, $2)
                  ORDER BY flavor, quest_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'quest', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
    BackfillSpec {
        job_name: "codex_entries_npcs_v1",
        label: "npcs",
        sql: "WITH batch AS (
                  SELECT flavor, npc_id AS entry_id, name, name_lower,
                         ''::text AS icon, zone_name, updated_at,
                         jsonb_build_object(
                             'min_level', min_level,
                             'max_level', max_level,
                             'creature_type', creature_type,
                             'classification', classification
                         ) AS data
                  FROM codex_npcs
                  WHERE (flavor, npc_id) > ($1, $2)
                  ORDER BY flavor, npc_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'npc', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
    BackfillSpec {
        job_name: "codex_entries_objects_v1",
        label: "objects",
        sql: "WITH batch AS (
                  SELECT flavor, object_id AS entry_id, name, name_lower,
                         ''::text AS icon, zone_name, updated_at,
                         jsonb_build_object('object_type', object_type) AS data
                  FROM codex_objects
                  WHERE (flavor, object_id) > ($1, $2)
                  ORDER BY flavor, object_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'object', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
    BackfillSpec {
        job_name: "codex_entries_items_v1",
        label: "items",
        sql: "WITH batch AS (
                  SELECT flavor, item_id AS entry_id, name, name_lower, icon,
                         ''::text AS zone_name, updated_at,
                         jsonb_build_object(
                             'quality', quality,
                             'item_level', item_level,
                             'req_level', req_level,
                             'sell_copper', sell_copper,
                             'subtype_label', subtype_label,
                             'tooltip_lower', tooltip_lower
                         ) AS data
                  FROM codex_items
                  WHERE (flavor, item_id) > ($1, $2)
                  ORDER BY flavor, item_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'item', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
    BackfillSpec {
        job_name: "codex_entries_spells_v1",
        label: "spells",
        sql: "WITH batch AS (
                  SELECT flavor, spell_id AS entry_id, name, name_lower, icon,
                         ''::text AS zone_name, updated_at,
                         jsonb_build_object(
                             'rank_text', rank_text,
                             'school', school,
                             'req_level', req_level,
                             'class_name', class_name,
                             'tooltip_json', tooltip_json,
                             'tooltip_lower', tooltip_lower
                         ) AS data
                  FROM codex_spells
                  WHERE (flavor, spell_id) > ($1, $2)
                  ORDER BY flavor, spell_id
                  LIMIT $3
              ),
              ins AS (
                  INSERT INTO codex_entries (flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at)
                  SELECT flavor, 'spell', entry_id, name, name_lower, icon, zone_name, data, updated_at
                  FROM batch
                  ON CONFLICT (flavor, entry_type, entry_id) DO NOTHING
              )
              SELECT
                  COALESCE((SELECT flavor FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), ''),
                  COALESCE((SELECT entry_id FROM batch ORDER BY flavor DESC, entry_id DESC LIMIT 1), -1),
                  (SELECT COUNT(*)::BIGINT FROM batch)",
    },
];

async fn run_all_codex_entries_backfills(client: &tokio_postgres::Client) -> Result<(), String> {
    let _ = client.execute("SET lock_timeout = '5s'", &[]).await;
    let _ = client.execute("SET statement_timeout = '30s'", &[]).await;
    for spec in CODEX_BACKFILL_JOBS {
        if let Err(e) = run_keyset_backfill(client, spec).await {
            eprintln!("[pg] WARN backfill {} paused: {e}", spec.job_name);
        }
    }
    let _ = client.execute("RESET statement_timeout", &[]).await;
    let _ = client.execute("RESET lock_timeout", &[]).await;
    let _ = client.execute("ANALYZE codex_entries", &[]).await;
    eprintln!("[pg] codex_entries backfill pass finished + ANALYZE done");
    Ok(())
}

/// Resumable 100-row keyset backfill with zero `COUNT(*)` scans, checkpointed in
/// `data_backfill_state` so completed jobs never re-run.
async fn run_keyset_backfill(
    client: &tokio_postgres::Client,
    spec: &BackfillSpec,
) -> Result<(), String> {
    let state_row = client
        .query_opt(
            "SELECT status, cursor_flavor, cursor_id, rows_processed
             FROM data_backfill_state WHERE job_name = $1",
            &[&spec.job_name],
        )
        .await
        .map_err(|e| format!("read state failed: {}", fmt_pg_err(&e)))?;

    let (status, mut last_flavor, mut last_id, mut total_processed) = match state_row {
        Some(r) => (
            r.get::<_, String>(0),
            r.get::<_, String>(1),
            r.get::<_, i64>(2),
            r.get::<_, i64>(3),
        ),
        None => {
            client
                .execute(
                    "INSERT INTO data_backfill_state (job_name, status) VALUES ($1, 'running')
                     ON CONFLICT (job_name) DO NOTHING",
                    &[&spec.job_name],
                )
                .await
                .map_err(|e| format!("init state failed: {}", fmt_pg_err(&e)))?;
            ("running".to_string(), String::new(), -1i64, 0i64)
        }
    };

    if status == "completed" {
        eprintln!("[pg] backfill {} already completed ({total_processed} rows)", spec.label);
        return Ok(());
    }

    eprintln!(
        "[pg] backfill {} starting (chunk={BACKFILL_CHUNK}, cursor=({last_flavor},{last_id}), processed={total_processed})",
        spec.label
    );

    let mut loops = 0usize;
    let mut consecutive_timeouts = 0usize;
    loop {
        let row = match client
            .query_one(spec.sql, &[&last_flavor, &last_id, &BACKFILL_CHUNK])
            .await
        {
            Ok(r) => {
                consecutive_timeouts = 0;
                r
            }
            Err(e) => {
                let err_msg = fmt_pg_err(&e);
                let _ = client
                    .execute(
                        "UPDATE data_backfill_state
                         SET status = 'paused', cursor_flavor = $2, cursor_id = $3,
                             rows_processed = $4, last_error = $5, updated_at = NOW()
                         WHERE job_name = $1",
                        &[&spec.job_name, &last_flavor, &last_id, &total_processed, &err_msg],
                    )
                    .await;
                if err_msg.contains("[57014]") && consecutive_timeouts < 6 {
                    consecutive_timeouts += 1;
                    eprintln!(
                        "[pg] backfill {} transient timeout #{consecutive_timeouts} at ({last_flavor},{last_id}); backing off 10s",
                        spec.label
                    );
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    continue;
                }
                return Err(format!("chunk after ({last_flavor},{last_id}): {err_msg}"));
            }
        };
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
        if loops == 1 || loops % 20 == 0 {
            let _ = client
                .execute(
                    "UPDATE data_backfill_state
                     SET status = 'running', cursor_flavor = $2, cursor_id = $3,
                         rows_processed = $4, last_error = NULL, updated_at = NOW()
                     WHERE job_name = $1",
                    &[&spec.job_name, &last_flavor, &last_id, &total_processed],
                )
                .await;
            if loops == 1 || loops % 100 == 0 {
                eprintln!(
                    "[pg] backfill {}: processed={total_processed} cursor=({last_flavor},{last_id})",
                    spec.label
                );
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }

    let _ = client
        .execute(
            "UPDATE data_backfill_state
             SET status = 'completed', cursor_flavor = $2, cursor_id = $3,
                 rows_processed = $4, last_error = NULL, updated_at = NOW()
             WHERE job_name = $1",
            &[&spec.job_name, &last_flavor, &last_id, &total_processed],
        )
        .await;
    eprintln!("[pg] backfill {} completed ({total_processed} rows)", spec.label);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_migrations_parse_in_order() {
        let runner = embedded::migrations::runner();
        let migrations = runner.get_migrations();
        assert_eq!(migrations.len(), 6);
        assert_eq!(migrations[0].version(), 1);
        assert_eq!(migrations[1].version(), 2);
        assert_eq!(migrations[2].version(), 3);
        assert_eq!(migrations[3].version(), 4);
        assert_eq!(migrations[4].version(), 5);
        assert_eq!(migrations[5].version(), 6);
    }
}
