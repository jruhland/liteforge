use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{packs_auth, AppState};

// ============================================================================
// Guild & Raid Progression APIs:
// 1. "Looking for Guild" (LFG) player cards (`guild_lfg_posts`)
// 2. Per-character factual Boss Kills & Fastest Times (from `log_rankings`)
// 3. Live Raid Progress strip (recent guild kills)
// 4. Compact In-Game Tooltip Snapshot for LiteForge Desktop / Companion
// ============================================================================

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn init_guild_progress_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS guild_lfg_posts (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id        INTEGER NOT NULL,
            flavor         TEXT NOT NULL DEFAULT 'forever',
            realm          TEXT NOT NULL,
            character_name TEXT NOT NULL,
            class_name     TEXT NOT NULL DEFAULT '',
            spec_name      TEXT NOT NULL DEFAULT '',
            role           TEXT NOT NULL DEFAULT 'dps',
            availability   TEXT NOT NULL DEFAULT '',
            note           TEXT NOT NULL DEFAULT '',
            updated_at     INTEGER NOT NULL,
            UNIQUE(user_id, flavor, realm, character_name)
        );
        CREATE INDEX IF NOT EXISTS idx_lfg_flavor_updated
            ON guild_lfg_posts (flavor, updated_at DESC);",
    )?;
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct FlavorRoleQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LfgPostView {
    pub id: i64,
    pub flavor: String,
    pub realm: String,
    pub realm_slug: String,
    pub character_name: String,
    pub class_name: String,
    pub spec_name: String,
    pub level: i64,
    pub avg_item_level: i64,
    pub avatar_url: String,
    pub role: String,
    pub availability: String,
    pub note: String,
    pub has_armory: bool,
    pub is_mine: bool,
    pub updated_at: i64,
}

fn slugify_realm(realm: &str) -> String {
    realm
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub async fn list_lfg_posts(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlavorRoleQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };
    let role_filter = q.role.trim().to_ascii_lowercase();

    if !headers.contains_key(axum::http::header::AUTHORIZATION)
        && !headers.contains_key(axum::http::header::COOKIE)
    {
        if let Some(mut posts) = crate::pg_queries::list_lfg_posts(&flavor, None).await {
            if !role_filter.is_empty() && role_filter != "all" {
                posts.retain(|p| p.role == role_filter);
            }
            return (
                StatusCode::OK,
                [
                    (header::CACHE_CONTROL, "public, max-age=60"),
                    (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
                ],
                Json(serde_json::json!({ "posts": posts })),
            )
                .into_response();
        }
    }

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let rf = role_filter.clone();
    let (viewer_uid, posts) = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            let viewer_uid = packs_auth::authenticate_headers(db, &headers).map(|u| u.id);
            let mut posts: Vec<LfgPostView> = Vec::new();
            if let Ok(mut stmt) = db.prepare_cached(
                "SELECT l.id, l.user_id, l.flavor, l.realm, l.character_name,
                        COALESCE(NULLIF(a.class_name, ''), l.class_name),
                        COALESCE(NULLIF(a.spec_name, ''), l.spec_name),
                        COALESCE(a.level, 0),
                        COALESCE(a.avg_item_level, 0),
                        COALESCE(a.realm_slug, ''),
                        COALESCE(a.avatar_url, ''),
                        CASE WHEN a.id IS NOT NULL THEN 1 ELSE 0 END,
                        l.role, l.availability, l.note, l.updated_at
                 FROM guild_lfg_posts l
                 LEFT JOIN armory_characters a
                   ON a.flavor = l.flavor
                  AND LOWER(a.name) = LOWER(l.character_name)
                  AND LOWER(a.realm) = LOWER(l.realm)
                 WHERE l.flavor = ?1
                 ORDER BY l.updated_at DESC
                 LIMIT 120",
            ) {
                if let Ok(rows) = stmt.query_map(params![fl], |r| {
                    let uid: i64 = r.get(1)?;
                    let realm: String = r.get(3)?;
                    let db_slug: String = r.get(9)?;
                    let realm_slug = if db_slug.is_empty() {
                        slugify_realm(&realm)
                    } else {
                        db_slug
                    };
                    Ok(LfgPostView {
                        id: r.get(0)?,
                        flavor: r.get(2)?,
                        realm,
                        realm_slug,
                        character_name: r.get(4)?,
                        class_name: r.get(5)?,
                        spec_name: r.get(6)?,
                        level: r.get(7)?,
                        avg_item_level: r.get(8)?,
                        avatar_url: r.get(10)?,
                        has_armory: r.get::<_, i64>(11)? != 0,
                        role: r.get(12)?,
                        availability: r.get(13)?,
                        note: r.get(14)?,
                        is_mine: viewer_uid.map(|v| v == uid).unwrap_or(false),
                        updated_at: r.get(15)?,
                    })
                }) {
                    for p in rows.flatten() {
                        if rf.is_empty() || rf == "all" || p.role == rf {
                            posts.push(p);
                        }
                    }
                }
            }
            (viewer_uid, posts)
        })
    })
    .await
    .unwrap_or((None, Vec::new()));

    let cache_ctrl = if viewer_uid.is_some() {
        "private, max-age=0"
    } else {
        "public, max-age=60"
    };
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, cache_ctrl)],
        Json(serde_json::json!({ "posts": posts })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertLfgRequest {
    #[serde(default = "default_forever")]
    pub flavor: String,
    pub realm: String,
    pub character_name: String,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub spec_name: String,
    #[serde(default = "default_dps")]
    pub role: String,
    #[serde(default)]
    pub availability: String,
    #[serde(default)]
    pub note: String,
}

fn default_forever() -> String {
    "forever".to_string()
}

fn default_dps() -> String {
    "dps".to_string()
}

pub async fn upsert_lfg_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<UpsertLfgRequest>,
) -> impl IntoResponse {
    let char_name = req.character_name.trim();
    let realm = req.realm.trim();
    if char_name.is_empty() || realm.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "characterName and realm are required." })),
        )
            .into_response();
    }
    let role = match req.role.trim().to_ascii_lowercase().as_str() {
        "tank" => "tank",
        "healer" => "healer",
        _ => "dps",
    };
    let flavor = req.flavor.trim().to_ascii_lowercase();
    let clean_note: String = req.note.trim().chars().take(240).collect();
    let clean_avail: String = req.availability.trim().chars().take(120).collect();
    let now = now_secs();

    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net required." })),
        )
            .into_response();
    };
    let _ = init_guild_progress_tables(&db);
    // Authoritatively resolve character details from the user's synced Armory profile when available
    let synced: Option<(String, String, String, String)> = db
        .query_row(
            "SELECT realm, name, class_name, spec_name
             FROM armory_characters
             WHERE owner_user_id = ?1 AND flavor = ?2 AND LOWER(realm) = LOWER(?3) AND LOWER(name) = LOWER(?4)
             LIMIT 1",
            params![user.id, flavor, realm, char_name],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    let (resolved_realm, resolved_name, resolved_class, resolved_spec) = match synced {
        Some((r, n, c, s)) => (r, n, c, s),
        None => (
            realm.to_string(),
            char_name.to_string(),
            req.class_name.trim().to_string(),
            req.spec_name.trim().to_string(),
        ),
    };
    if let Err(e) = db.execute(
        "INSERT INTO guild_lfg_posts (
            user_id, flavor, realm, character_name, class_name, spec_name, role, availability, note, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(user_id, flavor, realm, character_name) DO UPDATE SET
            class_name = excluded.class_name,
            spec_name = excluded.spec_name,
            role = excluded.role,
            availability = excluded.availability,
            note = excluded.note,
            updated_at = excluded.updated_at",
        params![
            user.id,
            flavor,
            resolved_realm,
            resolved_name,
            resolved_class,
            resolved_spec,
            role,
            clean_avail,
            clean_note,
            now
        ],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving LFG post: {e}") })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLfgRequest {
    #[serde(default = "default_forever")]
    pub flavor: String,
    pub realm: String,
    pub character_name: String,
}

pub async fn delete_lfg_post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DeleteLfgRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let _ = init_guild_progress_tables(&db);
    let _ = db.execute(
        "DELETE FROM guild_lfg_posts WHERE user_id = ?1 AND flavor = ?2 AND LOWER(realm) = LOWER(?3) AND LOWER(character_name) = LOWER(?4)",
        params![
            user.id,
            req.flavor.trim().to_ascii_lowercase(),
            req.realm.trim(),
            req.character_name.trim()
        ],
    );
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

/// GET `/api/v1/armory/character/{realm}/{name}/kills?flavor=...`
/// Pure factual per-boss kill counts and fastest kills from uploaded combat logs.
pub async fn get_character_boss_kills(
    State(state): State<Arc<AppState>>,
    AxumPath((_realm, name)): AxumPath<(String, String)>,
    Query(q): Query<FlavorRoleQuery>,
) -> Response {
    let char_lower = name.trim().to_ascii_lowercase();
    if char_lower.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let cl = char_lower.clone();
    let bosses: Vec<serde_json::Value> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            let mut out = Vec::new();
            if let Ok(mut stmt) = db.prepare_cached(
                "SELECT boss_name, zone_name, COUNT(*), MIN(CASE WHEN duration_ms > 0 THEN duration_ms END), MAX(dps), MAX(hps), MAX(report_code)
                 FROM log_rankings
                 WHERE flavor = ?1 AND char_lower = ?2
                 GROUP BY boss_name, zone_name
                 ORDER BY COUNT(*) DESC, boss_name ASC
                 LIMIT 50",
            ) {
                if let Ok(rows) = stmt.query_map(params![fl, cl], |r| {
                    Ok(serde_json::json!({
                        "bossName": r.get::<_, String>(0)?,
                        "zoneName": r.get::<_, String>(1)?,
                        "kills": r.get::<_, i64>(2)?,
                        "bestDurationMs": r.get::<_, Option<i64>>(3)?,
                        "bestDps": r.get::<_, f64>(4)?,
                        "bestHps": r.get::<_, f64>(5)?,
                        "latestReportCode": r.get::<_, String>(6)?,
                    }))
                }) {
                    out = rows.flatten().collect();
                }
            }
            out
        })
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=120")],
        Json(serde_json::json!({
            "characterName": name.trim(),
            "flavor": flavor,
            "bosses": bosses,
        })),
    )
        .into_response()
}

/// GET `/api/v1/guilds/live-progress?flavor=...`
/// Guilds with recent uploaded combat log activity (last 48 hours) for the live progression strip.
pub async fn get_live_raid_progress(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FlavorRoleQuery>,
) -> Response {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };
    let cutoff = now_secs() - 48 * 3600;
    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let active: Vec<serde_json::Value> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            let mut out = Vec::new();
            if let Ok(mut stmt) = db.prepare_cached(
                "SELECT g.name, g.slug, g.realm, r.zone_name, r.code, r.boss_kills, r.wipes, r.started_at
                 FROM log_reports r
                 JOIN guilds g ON g.id = r.guild_id
                 WHERE g.flavor = ?1 AND r.started_at >= ?2
                 ORDER BY r.started_at DESC
                 LIMIT 12",
            ) {
                if let Ok(rows) = stmt.query_map(params![fl, cutoff], |r| {
                    Ok(serde_json::json!({
                        "guildName": r.get::<_, String>(0)?,
                        "guildSlug": r.get::<_, String>(1)?,
                        "realm": r.get::<_, String>(2)?,
                        "zoneName": r.get::<_, String>(3)?,
                        "reportCode": r.get::<_, String>(4)?,
                        "bossKills": r.get::<_, i64>(5)?,
                        "wipes": r.get::<_, i64>(6)?,
                        "startedAt": r.get::<_, i64>(7)?,
                    }))
                }) {
                    out = rows.flatten().collect();
                }
            }
            out
        })
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=60")],
        Json(serde_json::json!({ "flavor": flavor, "activeRaids": active })),
    )
        .into_response()
}

/// GET `/api/v1/companion/tooltip-snapshot?flavor=...`
/// Compact in-game tooltip snapshot synced by LiteForge Desktop into `LiteForgeCompanion`.
pub async fn get_tooltip_snapshot(
    State(state): State<Arc<AppState>>,
    Query(q): Query<FlavorRoleQuery>,
) -> Response {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };

    let db = state.db.lock().expect("db mutex poisoned");
    let _ = init_guild_progress_tables(&db);

    let mut players: HashMap<String, serde_json::Value> = HashMap::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT char_name, realm, COUNT(*), COUNT(DISTINCT boss_name)
         FROM log_rankings
         WHERE flavor = ?1
         GROUP BY char_lower, realm
         LIMIT 500",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        }) {
            for (cname, realm, kills, unique_bosses) in rows.flatten() {
                players.insert(
                    cname.to_ascii_lowercase(),
                    serde_json::json!({
                        "name": cname,
                        "realm": realm,
                        "kills": kills,
                        "uniqueBosses": unique_bosses,
                    }),
                );
            }
        }
    }

    let mut lfg_names: Vec<String> = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT character_name FROM guild_lfg_posts WHERE flavor = ?1 ORDER BY updated_at DESC LIMIT 200",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| r.get::<_, String>(0)) {
            lfg_names = rows.flatten().collect();
        }
    }

    let mut recruiting_guilds: Vec<String> = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT g.name FROM guild_recruitment_posts p JOIN guilds g ON g.id = p.guild_id WHERE g.flavor = ?1 AND p.is_open = 1 LIMIT 200",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| r.get::<_, String>(0)) {
            recruiting_guilds = rows.flatten().collect();
        }
    }

    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=300")],
        Json(serde_json::json!({
            "flavor": flavor,
            "generatedAt": now_secs(),
            "players": players,
            "lfgPlayers": lfg_names,
            "recruitingGuilds": recruiting_guilds,
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_lfg_table_cleanly() {
        let conn = Connection::open_in_memory().unwrap();
        init_guild_progress_tables(&conn).unwrap();
        conn.execute(
            "INSERT INTO guild_lfg_posts (user_id, flavor, realm, character_name, role, updated_at)
             VALUES (1, 'forever', 'PvP', 'Testchar', 'tank', 1000)",
            [],
        )
        .unwrap();
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM guild_lfg_posts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cnt, 1);
    }
}
