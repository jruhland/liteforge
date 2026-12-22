//! Managed Postgres client, bounded `deadpool-postgres` pool, versioned
//! `refinery` schema migrations (`server/migrations/V*.sql`), and native
//! `TSVECTOR` GIN search over the unified `codex_entries` table.
//!
//! All one-time SQLite -> Postgres backfills completed (`1,081,142` rows across
//! `V001`-`V004`) and legacy typed Codex tables were dropped in `V005`.

use deadpool_postgres::{Config, ManagerConfig, Pool, PoolConfig, RecyclingMethod, Runtime, Timeouts};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio_postgres::NoTls;

use crate::AppState;

const DEFAULT_PG_POOL_SIZE: usize = 4;

static PG_POOL: OnceCell<Pool> = OnceCell::const_new();
static PG_MIGRATIONS_READY: AtomicBool = AtomicBool::new(false);

pub fn migrations_ready() -> bool {
    PG_MIGRATIONS_READY.load(Ordering::Acquire)
}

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
#[allow(dead_code)]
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
    cfg.connect_timeout = Some(Duration::from_secs(6));
    cfg.pool = Some(PoolConfig {
        max_size,
        timeouts: Timeouts {
            wait: Some(Duration::from_secs(6)),
            create: Some(Duration::from_secs(6)),
            recycle: Some(Duration::from_secs(4)),
        },
        ..Default::default()
    });
    cfg.manager = Some(ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    });
    cfg.create_pool(Some(Runtime::Tokio1), NoTls)
        .map_err(|e| format!("deadpool create_pool failed: {e}"))
}

pub async fn get_client() -> Option<deadpool_postgres::Object> {
    PG_POOL.get()?.get().await.ok()
}

/// Checks out a pooled Postgres connection or returns a clean 503 JSON response.
#[allow(dead_code)]
pub async fn require_client(
) -> Result<deadpool_postgres::Object, (axum::http::StatusCode, axum::Json<serde_json::Value>)> {
    get_client().await.ok_or_else(|| {
        (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({ "error": "Database unavailable" })),
        )
    })
}

pub fn pool_status() -> Option<(usize, usize)> {
    let st = PG_POOL.get()?.status();
    Some((st.size, st.max_size))
}

/// Runs embedded `refinery` migrations inside transactional boundaries.
pub async fn run_migrations(client: &mut tokio_postgres::Client) -> Result<(), String> {
    let _ = client.execute("SET lock_timeout = '60s'", &[]).await;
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

pub fn spawn_pg_connector(_state: Arc<AppState>) {
    let Some(url) = database_url() else {
        return;
    };
    let pool = match build_pool(&url) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("[pg] WARN: {e}");
            return;
        }
    };
    let max_size = pool.status().max_size;
    let _ = PG_POOL.set(pool.clone());
    eprintln!(
        "[pg] Initialized Managed Postgres deadpool-postgres pool (max_size: {max_size})"
    );
    tokio::spawn(async move {
        let mut backoff_secs: u64 = 15;
        loop {
            match pool.get().await {
                Ok(mut client) => {
                    eprintln!("[pg] Verified Managed Postgres connection; running refinery migrations");
                    match run_migrations(&mut client).await {
                        Ok(()) => {
                            PG_MIGRATIONS_READY.store(true, Ordering::Release);
                            return;
                        }
                        Err(e) => {
                            eprintln!("[pg] WARN: {e} (retrying in {backoff_secs}s)");
                        }
                    }
                }
                Err(e) => {
                    eprintln!(
                        "[pg] WARN: initial Postgres checkout failed: {e} (retrying in {backoff_secs}s)"
                    );
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(300);
        }
    });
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
        assert!(migrations.len() >= 5);
        for pair in migrations.windows(2) {
            assert!(pair[0].version() < pair[1].version());
        }
    }
}
