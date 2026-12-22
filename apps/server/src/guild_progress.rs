use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::AppState;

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

pub async fn list_lfg_posts(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<FlavorRoleQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };
    let role_filter = q.role.trim().to_ascii_lowercase();

    let viewer_uid = if headers.contains_key(header::AUTHORIZATION)
        || headers.contains_key(header::COOKIE)
    {
        crate::pg_auth::authenticate_headers_pg(&headers)
            .await
            .map(|u| u.id)
    } else {
        None
    };

    let Some(mut posts) = crate::pg_queries::list_lfg_posts(&flavor, viewer_uid).await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "error": "Database unavailable", "posts": [] })),
        )
            .into_response();
    };

    if !role_filter.is_empty() && role_filter != "all" {
        posts.retain(|p| p.role == role_filter);
    }

    let cache_ctrl = if viewer_uid.is_some() {
        "private, max-age=0"
    } else {
        "public, max-age=60"
    };
    (
        StatusCode::OK,
        [
            (header::CACHE_CONTROL, cache_ctrl),
            (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
        ],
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
    State(_state): State<Arc<AppState>>,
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

    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };

    // Authoritatively resolve character details from the user's synced Armory profile when available
    let synced: Option<(String, String, String, String)> = client
        .query_opt(
            "SELECT realm, name, class_name, spec_name
             FROM armory_characters
             WHERE owner_user_id = $1 AND flavor = $2 AND LOWER(realm) = LOWER($3) AND LOWER(name) = LOWER($4)
             LIMIT 1",
            &[&user.id, &flavor, &realm, &char_name],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)));

    let (resolved_realm, resolved_name, resolved_class, resolved_spec) = match synced {
        Some((r, n, c, s)) => (r, n, c, s),
        None => (
            realm.to_string(),
            char_name.to_string(),
            req.class_name.trim().to_string(),
            req.spec_name.trim().to_string(),
        ),
    };
    if let Err(e) = client
        .execute(
            "INSERT INTO guild_lfg_posts (
                user_id, flavor, realm, character_name, class_name, spec_name, role, availability, note, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (user_id, flavor, realm, character_name) DO UPDATE SET
                class_name = EXCLUDED.class_name,
                spec_name = EXCLUDED.spec_name,
                role = EXCLUDED.role,
                availability = EXCLUDED.availability,
                note = EXCLUDED.note,
                updated_at = EXCLUDED.updated_at",
            &[
                &user.id,
                &flavor,
                &resolved_realm,
                &resolved_name,
                &resolved_class,
                &resolved_spec,
                &role,
                &clean_avail,
                &clean_note,
                &now,
            ],
        )
        .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving LFG post: {}", crate::pg::fmt_pg_err(&e)) })),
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DeleteLfgRequest>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let flavor = req.flavor.trim().to_ascii_lowercase();
    let realm = req.realm.trim();
    let char_name = req.character_name.trim();
    let _ = client
        .execute(
            "DELETE FROM guild_lfg_posts
             WHERE user_id = $1 AND flavor = $2 AND LOWER(realm) = LOWER($3) AND LOWER(character_name) = LOWER($4)",
            &[&user.id, &flavor, &realm, &char_name],
        )
        .await;
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

/// GET `/api/v1/armory/character/{realm}/{name}/kills?flavor=...`
/// Pure factual per-boss kill counts and fastest kills from uploaded combat logs.
pub async fn get_character_boss_kills(
    State(_state): State<Arc<AppState>>,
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

    match crate::pg_queries::list_character_boss_kills(&flavor, &char_lower).await {
        Some(bosses) => (
            StatusCode::OK,
            [
                (header::CACHE_CONTROL, "public, max-age=120"),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({
                "characterName": name.trim(),
                "flavor": flavor,
                "bosses": bosses,
            })),
        )
            .into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "error": "Database unavailable", "bosses": [] })),
        )
            .into_response(),
    }
}

/// GET `/api/v1/guilds/live-progress?flavor=...`
/// Guilds with recent uploaded combat log activity (last 48 hours) for the live progression strip.
pub async fn get_live_raid_progress(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<FlavorRoleQuery>,
) -> Response {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };
    let cutoff = now_secs() - 48 * 3600;
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let active: Vec<serde_json::Value> = client
        .query(
            "SELECT g.name, g.slug, g.realm, r.zone_name, r.code,
                    r.boss_kills::BIGINT, r.wipes::BIGINT, r.started_at
             FROM log_reports r
             JOIN guilds g ON g.id = r.guild_id
             WHERE g.flavor = $1 AND r.started_at >= $2
             ORDER BY r.started_at DESC
             LIMIT 12",
            &[&flavor, &cutoff],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| {
                    serde_json::json!({
                        "guildName": r.get::<_, String>(0),
                        "guildSlug": r.get::<_, String>(1),
                        "realm": r.get::<_, String>(2),
                        "zoneName": r.get::<_, String>(3),
                        "reportCode": r.get::<_, String>(4),
                        "bossKills": r.get::<_, i64>(5),
                        "wipes": r.get::<_, i64>(6),
                        "startedAt": r.get::<_, i64>(7),
                    })
                })
                .collect()
        })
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
    State(_state): State<Arc<AppState>>,
    Query(q): Query<FlavorRoleQuery>,
) -> Response {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        q.flavor.trim().to_ascii_lowercase()
    };

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };

    let mut players: HashMap<String, serde_json::Value> = HashMap::new();
    if let Ok(rows) = client
        .query(
            "SELECT MAX(char_name), realm, COUNT(*)::BIGINT, COUNT(DISTINCT boss_name)::BIGINT
             FROM log_rankings
             WHERE flavor = $1
             GROUP BY char_lower, realm
             LIMIT 500",
            &[&flavor],
        )
        .await
    {
        for r in rows {
            let cname: String = r.get(0);
            let realm: String = r.get(1);
            let kills: i64 = r.get(2);
            let unique_bosses: i64 = r.get(3);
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

    let lfg_names: Vec<String> = client
        .query(
            "SELECT character_name FROM guild_lfg_posts WHERE flavor = $1 ORDER BY updated_at DESC LIMIT 200",
            &[&flavor],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
        .unwrap_or_default();

    let recruiting_guilds: Vec<String> = client
        .query(
            "SELECT g.name
             FROM guild_recruitment_posts p
             JOIN guilds g ON g.id = p.guild_id
             WHERE g.flavor = $1 AND p.is_open = TRUE
             LIMIT 200",
            &[&flavor],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, String>(0)).collect())
        .unwrap_or_default();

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
