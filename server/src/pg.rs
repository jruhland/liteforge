//! Optional Postgres shadow/primary client (`DATABASE_URL`).
//!
//! Designed for zero-data-loss migration from SQLite (`/data/codex.db`, `/data/market.db`):
//!   - SQLite remains active as the primary store until parity is verified.
//!   - When `DATABASE_URL` is configured (Fly Managed Postgres), `pg.rs` connects
//!     asynchronously in the background, never blocking server startup or `/health`.
//!   - Exposes `GET /api/v1/db/pg-status` comparing live Postgres row counts against
//!     SQLite so migration progress is always observable.

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_postgres::{Client, NoTls};

use crate::AppState;

static PG_CLIENT: std::sync::OnceLock<RwLock<Option<Arc<Client>>>> = std::sync::OnceLock::new();

fn pg_slot() -> &'static RwLock<Option<Arc<Client>>> {
    PG_CLIENT.get_or_init(|| RwLock::new(None))
}

pub fn database_url() -> Option<String> {
    std::env::var("DATABASE_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub async fn get_client() -> Option<Arc<Client>> {
    pg_slot().read().await.clone()
}

/// Connects to Postgres asynchronously in the background when `DATABASE_URL` is set.
/// Safe no-op when unconfigured (local dev / unit tests).
pub fn spawn_pg_connector(state: Arc<AppState>) {
    let Some(url) = database_url() else {
        return;
    };
    tokio::spawn(async move {
        match tokio_postgres::connect(&url, NoTls).await {
            Ok((client, connection)) => {
                let client = Arc::new(client);
                *pg_slot().write().await = Some(Arc::clone(&client));
                eprintln!("[pg] Connected to Managed Postgres");
                let bg_client = Arc::clone(&client);
                let bg_state = Arc::clone(&state);
                tokio::spawn(async move {
                    if let Err(e) = backfill_codex_to_pg(&bg_state, &bg_client).await {
                        eprintln!("[pg] WARN backfill stopped: {e}");
                    }
                });
                if let Err(e) = connection.await {
                    eprintln!("[pg] Connection closed: {e}");
                    *pg_slot().write().await = None;
                }
            }
            Err(e) => {
                eprintln!("[pg] WARN: failed to connect to Postgres: {e}");
            }
        }
    });
}

async fn backfill_codex_to_pg(state: &Arc<AppState>, client: &Client) -> Result<(), String> {
    let st = Arc::clone(state);
    // 1. Areas (small, fast)
    let areas: Vec<(String, i64, String, String, i32, i64, i32, i64)> =
        tokio::task::spawn_blocking(move || {
            st.codex_readers.with_conn_blocking(&st.codex_db, |conn| {
                conn.prepare(
                    "SELECT flavor, area_id, zone_key, name, continent_id, parent_area_id, exploration_level, updated_at FROM codex_areas",
                )
                .ok()
                .and_then(|mut s| {
                    s.query_map([], |r| {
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
        .map_err(|e| e.to_string())?;
    for (fl, id, zkey, name, cont, parent, exp_lvl, upd) in areas {
        let _ = client
            .execute(
                "INSERT INTO codex_areas (flavor, area_id, zone_key, name, continent_id, parent_area_id, exploration_level, updated_at)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
                 ON CONFLICT (flavor, area_id) DO NOTHING",
                &[&fl, &id, &zkey, &name, &cont, &parent, &exp_lvl, &upd],
            )
            .await;
    }

    // 2. Quests / NPCs / Objects (copy if PG table count < SQLite count)
    let pg_quests: i64 = client
        .query_one("SELECT COUNT(*)::BIGINT FROM codex_quests", &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let st_q = Arc::clone(state);
    let sqlite_quests: i64 = tokio::task::spawn_blocking(move || {
        st_q.codex_readers.with_conn_blocking(&st_q.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_quests", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_quests < sqlite_quests {
        let mut offset = 0i64;
        loop {
            let st_b = Arc::clone(state);
            let batch: Vec<(String, i64, String, String, i32, i32, String, String, String, i64)> =
                tokio::task::spawn_blocking(move || {
                    st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                        c.prepare(
                            "SELECT flavor, quest_id, name, name_lower, req_level, quest_level, zone_name, objectives, description, updated_at
                             FROM codex_quests ORDER BY flavor, quest_id LIMIT 250 OFFSET ?1",
                        )
                        .ok()
                        .and_then(|mut s| {
                            s.query_map([offset], |r| {
                                Ok((
                                    r.get(0)?,
                                    r.get(1)?,
                                    r.get(2)?,
                                    r.get(3)?,
                                    r.get::<_, i64>(4)? as i32,
                                    r.get::<_, i64>(5)? as i32,
                                    r.get(6)?,
                                    r.get(7)?,
                                    r.get(8)?,
                                    r.get(9)?,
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
            if batch.is_empty() {
                break;
            }
            let n = batch.len() as i64;
            for (fl, id, name, nl, rl, ql, zone, obj, desc, upd) in batch {
                let _ = client
                    .execute(
                        "INSERT INTO codex_quests (flavor, quest_id, name, name_lower, req_level, quest_level, zone_name, objectives, description, updated_at)
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
                         ON CONFLICT (flavor, quest_id) DO NOTHING",
                        &[&fl, &id, &name, &nl, &rl, &ql, &zone, &obj, &desc, &upd],
                    )
                    .await;
            }
            offset += n;
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        eprintln!("[pg] Backfilled codex_quests ({offset} rows)");
    }

    // 3. NPCs
    let pg_npcs: i64 = client
        .query_one("SELECT COUNT(*)::BIGINT FROM codex_npcs", &[])
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    let st_n = Arc::clone(state);
    let sqlite_npcs: i64 = tokio::task::spawn_blocking(move || {
        st_n.codex_readers.with_conn_blocking(&st_n.codex_db, |c| {
            c.query_row("SELECT COUNT(*) FROM codex_npcs", [], |r| r.get(0))
                .unwrap_or(0)
        })
    })
    .await
    .unwrap_or(0);
    if pg_npcs < sqlite_npcs {
        let mut offset = 0i64;
        loop {
            let st_b = Arc::clone(state);
            let batch: Vec<(String, i64, String, String, String, i32, i32, String, String, i64)> =
                tokio::task::spawn_blocking(move || {
                    st_b.codex_readers.with_conn_blocking(&st_b.codex_db, |c| {
                        c.prepare(
                            "SELECT flavor, npc_id, name, name_lower, zone_name, min_level, max_level, creature_type, classification, updated_at
                             FROM codex_npcs ORDER BY flavor, npc_id LIMIT 250 OFFSET ?1",
                        )
                        .ok()
                        .and_then(|mut s| {
                            s.query_map([offset], |r| {
                                Ok((
                                    r.get(0)?,
                                    r.get(1)?,
                                    r.get(2)?,
                                    r.get(3)?,
                                    r.get(4)?,
                                    r.get::<_, i64>(5)? as i32,
                                    r.get::<_, i64>(6)? as i32,
                                    r.get(7)?,
                                    r.get(8)?,
                                    r.get(9)?,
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
            if batch.is_empty() {
                break;
            }
            let n = batch.len() as i64;
            for (fl, id, name, nl, zone, min_l, max_l, ctype, classif, upd) in batch {
                let _ = client
                    .execute(
                        "INSERT INTO codex_npcs (flavor, npc_id, name, name_lower, zone_name, min_level, max_level, creature_type, classification, updated_at)
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
                         ON CONFLICT (flavor, npc_id) DO NOTHING",
                        &[&fl, &id, &name, &nl, &zone, &min_l, &max_l, &ctype, &classif, &upd],
                    )
                    .await;
            }
            offset += n;
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        eprintln!("[pg] Backfilled codex_npcs ({offset} rows)");
    }

    Ok(())
}

/// Best-effort async dual-write upsert into Postgres `codex_items` (never blocks SQLite).
#[allow(dead_code, clippy::too_many_arguments)]
pub fn spawn_upsert_codex_item(
    flavor: String,
    item_id: i64,
    name: String,
    quality: i32,
    item_level: i32,
    req_level: i32,
    sell_copper: i64,
    icon: String,
    updated_at: i64,
) {
    if database_url().is_none() {
        return;
    }
    let name_lower = name.to_ascii_lowercase();
    tokio::spawn(async move {
        let Some(client) = get_client().await else {
            return;
        };
        let _ = client
            .execute(
                "INSERT INTO codex_items (
                    flavor, item_id, name, name_lower, quality, item_level,
                    req_level, sell_copper, icon, updated_at
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                 ON CONFLICT (flavor, item_id) DO UPDATE SET
                    name = EXCLUDED.name,
                    name_lower = EXCLUDED.name_lower,
                    quality = CASE WHEN EXCLUDED.quality > 0 THEN EXCLUDED.quality ELSE codex_items.quality END,
                    item_level = CASE WHEN EXCLUDED.item_level > 0 THEN EXCLUDED.item_level ELSE codex_items.item_level END,
                    req_level = CASE WHEN EXCLUDED.req_level > 0 THEN EXCLUDED.req_level ELSE codex_items.req_level END,
                    sell_copper = CASE WHEN EXCLUDED.sell_copper > 0 THEN EXCLUDED.sell_copper ELSE codex_items.sell_copper END,
                    icon = CASE WHEN EXCLUDED.icon <> '' THEN EXCLUDED.icon ELSE codex_items.icon END,
                    updated_at = EXCLUDED.updated_at",
                &[
                    &flavor,
                    &item_id,
                    &name,
                    &name_lower,
                    &quality,
                    &item_level,
                    &req_level,
                    &sell_copper,
                    &icon,
                    &updated_at,
                ],
            )
            .await;
    });
}

/// `GET /api/v1/db/pg-status` — compares Postgres & SQLite row counts plus Tigris config status.
pub async fn get_pg_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let configured = database_url().is_some();
    let tigris_configured = crate::object_store::ObjectStoreConfig::from_env().is_some();
    let client_opt = get_client().await;
    let connected = client_opt.is_some();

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
            let sql = format!("SELECT COUNT(*)::BIGINT FROM {tbl}");
            let cnt: i64 = client
                .query_one(&sql, &[])
                .await
                .map(|r| r.get(0))
                .unwrap_or(-1);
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
            "tigrisConfigured": tigris_configured,
            "postgres": pg_counts,
            "sqlite": sqlite_counts,
        })),
    )
}
