use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::og_card::{render_og_card_png, OgCardSpec, OgLine};
use crate::{now_secs, packs_auth, sanitize_part, AppState};

fn strip_battletag(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some((head, tail)) = trimmed.rsplit_once('#') {
        if !head.is_empty() && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return head.to_string();
        }
    }
    trimmed.to_string()
}

pub fn is_valid_discord_webhook(url: &str) -> bool {
    let u = url.trim();
    if u.is_empty() {
        return true;
    }
    u.starts_with("https://discord.com/api/webhooks/")
        || u.starts_with("https://discordapp.com/api/webhooks/")
        || u.starts_with("https://canary.discord.com/api/webhooks/")
        || u.starts_with("https://ptb.discord.com/api/webhooks/")
}

fn mask_webhook(url: &str) -> String {
    let u = url.trim();
    if u.is_empty() {
        return String::new();
    }
    if let Some((prefix, _)) = u.rsplit_once('/') {
        format!("{prefix}/••••••")
    } else {
        "••••••".into()
    }
}

pub fn init_guild_ops_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS guild_recruitment_posts (
            guild_id     INTEGER PRIMARY KEY,
            flavor       TEXT NOT NULL DEFAULT 'forever',
            title        TEXT NOT NULL DEFAULT '',
            role_tags    TEXT NOT NULL DEFAULT '',
            raid_times   TEXT NOT NULL DEFAULT '',
            loot_system  TEXT NOT NULL DEFAULT '',
            description  TEXT NOT NULL DEFAULT '',
            is_open      INTEGER NOT NULL DEFAULT 1,
            updated_at   INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS guild_applications (
            id                INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id          INTEGER NOT NULL,
            applicant_user_id INTEGER NOT NULL,
            applicant_name    TEXT NOT NULL,
            character_name    TEXT NOT NULL,
            realm             TEXT NOT NULL DEFAULT '',
            flavor            TEXT NOT NULL DEFAULT 'forever',
            spec_note         TEXT NOT NULL DEFAULT '',
            message           TEXT NOT NULL DEFAULT '',
            status            TEXT NOT NULL DEFAULT 'pending',
            created_at        INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_guild_apps_guild
            ON guild_applications (guild_id, created_at DESC);

        CREATE TABLE IF NOT EXISTS guild_loot_wishlist (
            guild_id       INTEGER NOT NULL,
            user_id        INTEGER NOT NULL,
            member_name    TEXT NOT NULL,
            character_name TEXT NOT NULL DEFAULT '',
            item_id        INTEGER NOT NULL DEFAULT 0,
            item_name      TEXT NOT NULL,
            boss_name      TEXT NOT NULL DEFAULT 'General',
            priority       TEXT NOT NULL DEFAULT 'med',
            updated_at     INTEGER NOT NULL,
            PRIMARY KEY (guild_id, user_id, item_name)
        );
        CREATE INDEX IF NOT EXISTS idx_guild_wishlist_guild
            ON guild_loot_wishlist (guild_id, boss_name, priority);

        CREATE TABLE IF NOT EXISTS guild_loot_awards (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id    INTEGER NOT NULL,
            item_id     INTEGER NOT NULL DEFAULT 0,
            item_name   TEXT NOT NULL,
            boss_name   TEXT NOT NULL DEFAULT '',
            awarded_to  TEXT NOT NULL,
            note        TEXT NOT NULL DEFAULT '',
            awarded_by  TEXT NOT NULL,
            awarded_at  INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_guild_awards_guild
            ON guild_loot_awards (guild_id, awarded_at DESC);

        CREATE TABLE IF NOT EXISTS guild_webhooks (
            guild_id            INTEGER PRIMARY KEY,
            discord_webhook_url TEXT NOT NULL DEFAULT '',
            enabled             INTEGER NOT NULL DEFAULT 0,
            updated_at          INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS guild_attendance (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id    INTEGER NOT NULL,
            raid_date   TEXT NOT NULL,
            player_name TEXT NOT NULL,
            status      TEXT NOT NULL DEFAULT 'present',
            source      TEXT NOT NULL DEFAULT 'manual',
            boss_kills  INTEGER NOT NULL DEFAULT 0,
            note        TEXT NOT NULL DEFAULT '',
            updated_by  TEXT NOT NULL DEFAULT '',
            updated_at  INTEGER NOT NULL,
            UNIQUE(guild_id, raid_date, player_name)
        );
        CREATE INDEX IF NOT EXISTS idx_guild_attendance_guild_date
            ON guild_attendance (guild_id, raid_date DESC, player_name ASC);
        ",
    )?;
    Ok(())
}

// ============================================================================
// 1. Guild Recruitment Board & 1-Click Applications
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecruitmentPostView {
    pub guild_id: i64,
    pub guild_name: String,
    pub guild_slug: String,
    pub realm: String,
    pub faction: String,
    pub flavor: String,
    pub title: String,
    pub role_tags: String,
    pub raid_times: String,
    pub loot_system: String,
    pub description: String,
    pub is_open: bool,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct RecruitmentQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertRecruitmentRequest {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub role_tags: String,
    #[serde(default)]
    pub raid_times: String,
    #[serde(default)]
    pub loot_system: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub is_open: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildApplicationView {
    pub id: i64,
    pub guild_id: i64,
    pub applicant_name: String,
    pub character_name: String,
    pub realm: String,
    pub flavor: String,
    pub spec_note: String,
    pub message: String,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateApplicationRequest {
    pub character_name: String,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub spec_note: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct DecideApplicationRequest {
    pub action: String, // "accept" | "decline"
}

pub async fn list_recruitment_posts(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RecruitmentQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let role_q = q.role.trim().to_lowercase();

    let posts: Vec<RecruitmentPostView> = {
        let db = state.db.lock().expect("db mutex poisoned");
        db.prepare(
            "SELECT p.guild_id, g.name, g.slug, g.realm, g.faction, p.flavor,
                    p.title, p.role_tags, p.raid_times, p.loot_system,
                    p.description, p.is_open, p.updated_at
             FROM guild_recruitment_posts p
             JOIN guilds g ON g.id = p.guild_id
             WHERE p.flavor = ?1 AND p.is_open = 1
             ORDER BY p.updated_at DESC
             LIMIT 100",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![flavor], |r| {
                Ok(RecruitmentPostView {
                    guild_id: r.get(0)?,
                    guild_name: r.get(1)?,
                    guild_slug: r.get(2)?,
                    realm: r.get(3)?,
                    faction: r.get(4)?,
                    flavor: r.get(5)?,
                    title: r.get(6)?,
                    role_tags: r.get(7)?,
                    raid_times: r.get(8)?,
                    loot_system: r.get(9)?,
                    description: r.get(10)?,
                    is_open: r.get::<_, i64>(11)? != 0,
                    updated_at: r.get(12)?,
                })
            })?;
            Ok(it
                .filter_map(Result::ok)
                .filter(|p| {
                    role_q.is_empty() || p.role_tags.to_lowercase().contains(&role_q)
                })
                .collect())
        })
        .unwrap_or_default()
    };

    (StatusCode::OK, Json(serde_json::json!({ "posts": posts }))).into_response()
}

pub async fn get_guild_recruitment(
    State(state): State<Arc<AppState>>,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let post = db
        .query_row(
            "SELECT p.guild_id, g.name, g.slug, g.realm, g.faction, p.flavor,
                    p.title, p.role_tags, p.raid_times, p.loot_system,
                    p.description, p.is_open, p.updated_at
             FROM guild_recruitment_posts p
             JOIN guilds g ON g.id = p.guild_id
             WHERE p.guild_id = ?1",
            params![guild_id],
            |r| {
                Ok(RecruitmentPostView {
                    guild_id: r.get(0)?,
                    guild_name: r.get(1)?,
                    guild_slug: r.get(2)?,
                    realm: r.get(3)?,
                    faction: r.get(4)?,
                    flavor: r.get(5)?,
                    title: r.get(6)?,
                    role_tags: r.get(7)?,
                    raid_times: r.get(8)?,
                    loot_system: r.get(9)?,
                    description: r.get(10)?,
                    is_open: r.get::<_, i64>(11)? != 0,
                    updated_at: r.get(12)?,
                })
            },
        )
        .optional()
        .unwrap_or(None);

    (StatusCode::OK, Json(serde_json::json!({ "post": post }))).into_response()
}

pub async fn upsert_guild_recruitment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<UpsertRecruitmentRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let flavor = if req.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        sanitize_part(&req.flavor, 24)
    };
    let now = now_secs() as i64;
    let _ = db.execute(
        "INSERT INTO guild_recruitment_posts
            (guild_id, flavor, title, role_tags, raid_times, loot_system, description, is_open, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(guild_id) DO UPDATE SET
            flavor = excluded.flavor,
            title = excluded.title,
            role_tags = excluded.role_tags,
            raid_times = excluded.raid_times,
            loot_system = excluded.loot_system,
            description = excluded.description,
            is_open = excluded.is_open,
            updated_at = excluded.updated_at",
        params![
            guild_id,
            flavor,
            req.title.trim().chars().take(120).collect::<String>(),
            req.role_tags.trim().chars().take(180).collect::<String>(),
            req.raid_times.trim().chars().take(120).collect::<String>(),
            req.loot_system.trim().chars().take(80).collect::<String>(),
            req.description.trim().chars().take(2000).collect::<String>(),
            req.is_open as i64,
            now
        ],
    );
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn create_guild_application(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<CreateApplicationRequest>,
) -> impl IntoResponse {
    let char_name = req.character_name.trim();
    if char_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Character name is required." })),
        )
            .into_response();
    }
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to apply." })),
        )
            .into_response();
    };
    let flavor = if req.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        sanitize_part(&req.flavor, 24)
    };
    let now = now_secs() as i64;
    let _ = db.execute(
        "INSERT INTO guild_applications
            (guild_id, applicant_user_id, applicant_name, character_name, realm, flavor, spec_note, message, status, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
        params![
            guild_id,
            user.id,
            strip_battletag(&user.battletag),
            char_name.chars().take(64).collect::<String>(),
            req.realm.trim().chars().take(64).collect::<String>(),
            flavor,
            req.spec_note.trim().chars().take(120).collect::<String>(),
            req.message.trim().chars().take(1200).collect::<String>(),
            now
        ],
    );
    (StatusCode::CREATED, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn list_guild_applications(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let is_member = packs_auth::is_guild_member(&db, guild_id, user.id);
    let apps: Vec<GuildApplicationView> = db
        .prepare(
            "SELECT id, guild_id, applicant_name, character_name, realm, flavor,
                    spec_note, message, status, created_at
             FROM guild_applications
             WHERE guild_id = ?1 AND (?2 = 1 OR applicant_user_id = ?3)
             ORDER BY created_at DESC
             LIMIT 100",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![guild_id, is_member as i64, user.id], |r| {
                Ok(GuildApplicationView {
                    id: r.get(0)?,
                    guild_id: r.get(1)?,
                    applicant_name: r.get(2)?,
                    character_name: r.get(3)?,
                    realm: r.get(4)?,
                    flavor: r.get(5)?,
                    spec_note: r.get(6)?,
                    message: r.get(7)?,
                    status: r.get(8)?,
                    created_at: r.get(9)?,
                })
            })?;
            Ok(it.filter_map(Result::ok).collect())
        })
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(serde_json::json!({ "applications": apps, "isMember": is_member })),
    )
        .into_response()
}

pub async fn decide_guild_application(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((guild_id, app_id)): Path<(i64, i64)>,
    Json(req): Json<DecideApplicationRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let next = match req.action.trim().to_lowercase().as_str() {
        "accept" | "accepted" => "accepted",
        "decline" | "declined" | "reject" => "declined",
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Action must be accept or decline." })),
            )
                .into_response();
        }
    };
    let _ = crate::db::guild_ops_repo::set_application_status(&db, guild_id, app_id, next);
    (StatusCode::OK, Json(serde_json::json!({ "ok": true, "status": next }))).into_response()
}

// ============================================================================
// 2. Guild Loot Wishlists & Drop Award History
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildWishlistEntry {
    pub member_name: String,
    pub character_name: String,
    pub item_id: i64,
    pub item_name: String,
    pub boss_name: String,
    pub priority: String,
    pub is_mine: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildLootAwardView {
    pub id: i64,
    pub item_id: i64,
    pub item_name: String,
    pub boss_name: String,
    pub awarded_to: String,
    pub note: String,
    pub awarded_by: String,
    pub awarded_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertWishlistRequest {
    #[serde(default)]
    pub character_name: String,
    #[serde(default)]
    pub item_id: i64,
    pub item_name: String,
    #[serde(default)]
    pub boss_name: String,
    #[serde(default)]
    pub priority: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteWishlistRequest {
    pub item_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLootAwardRequest {
    #[serde(default)]
    pub item_id: i64,
    pub item_name: String,
    #[serde(default)]
    pub boss_name: String,
    pub awarded_to: String,
    #[serde(default)]
    pub response: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub awarded_at: i64,
}

pub async fn get_guild_wishlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let viewer = packs_auth::authenticate_headers(&db, &headers);
    let viewer_id = viewer.as_ref().map(|u| u.id);

    let items: Vec<GuildWishlistEntry> = db
        .prepare(
            "SELECT user_id, member_name, character_name, item_id, item_name,
                    boss_name, priority, updated_at
             FROM guild_loot_wishlist
             WHERE guild_id = ?1
             ORDER BY boss_name ASC, CASE priority WHEN 'high' THEN 0 WHEN 'med' THEN 1 ELSE 2 END, updated_at DESC
             LIMIT 300",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![guild_id], |r| {
                let uid: i64 = r.get(0)?;
                Ok(GuildWishlistEntry {
                    member_name: r.get(1)?,
                    character_name: r.get(2)?,
                    item_id: r.get(3)?,
                    item_name: r.get(4)?,
                    boss_name: r.get(5)?,
                    priority: r.get(6)?,
                    is_mine: viewer_id == Some(uid),
                    updated_at: r.get(7)?,
                })
            })?;
            Ok(it.filter_map(Result::ok).collect())
        })
        .unwrap_or_default();

    let awards: Vec<GuildLootAwardView> = db
        .prepare(
            "SELECT id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at
             FROM guild_loot_awards
             WHERE guild_id = ?1
             ORDER BY awarded_at DESC
             LIMIT 100",
        )
        .and_then(|mut stmt| {
            let it = stmt.query_map(params![guild_id], |r| {
                Ok(GuildLootAwardView {
                    id: r.get(0)?,
                    item_id: r.get(1)?,
                    item_name: r.get(2)?,
                    boss_name: r.get(3)?,
                    awarded_to: r.get(4)?,
                    note: r.get(5)?,
                    awarded_by: r.get(6)?,
                    awarded_at: r.get(7)?,
                })
            })?;
            Ok(it.filter_map(Result::ok).collect())
        })
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(serde_json::json!({ "items": items, "awards": awards })),
    )
        .into_response()
}

pub async fn upsert_guild_wishlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<UpsertWishlistRequest>,
) -> impl IntoResponse {
    let item_name = req.item_name.trim();
    if item_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Item name is required." })),
        )
            .into_response();
    }
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Join this guild to add wishlist items." })),
        )
            .into_response();
    }
    let prio = match req.priority.trim().to_lowercase().as_str() {
        "high" | "bis" => "high",
        "low" => "low",
        _ => "med",
    };
    let boss = if req.boss_name.trim().is_empty() {
        "General"
    } else {
        req.boss_name.trim()
    };
    let now = now_secs() as i64;
    let member_name = strip_battletag(&user.battletag);
    let char_name: String = req.character_name.trim().chars().take(64).collect();
    let clean_item: String = item_name.chars().take(120).collect();
    let clean_boss: String = boss.chars().take(100).collect();
    let _ = crate::db::guild_ops_repo::upsert_wishlist_item(
        &db,
        &crate::db::guild_ops_repo::UpsertWishlistItem {
            guild_id,
            user_id: user.id,
            member_name: &member_name,
            character_name: &char_name,
            item_id: req.item_id.max(0),
            item_name: &clean_item,
            boss_name: &clean_boss,
            priority: prio,
            now,
        },
    );
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn delete_guild_wishlist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<DeleteWishlistRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let _ = crate::db::guild_ops_repo::delete_wishlist_item(
        &db,
        guild_id,
        user.id,
        req.item_name.trim(),
    );
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn create_guild_loot_award(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<CreateLootAwardRequest>,
) -> impl IntoResponse {
    let item_name = req.item_name.trim();
    let awarded_to = req.awarded_to.trim();
    if item_name.is_empty() || awarded_to.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Item name and recipient are required." })),
        )
            .into_response();
    }
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let now = now_secs() as i64;
    let item_id = req.item_id.max(0);
    let clean_item_name: String = item_name.chars().take(120).collect();
    let clean_boss_name: String = req.boss_name.trim().chars().take(100).collect();
    let clean_awarded_to: String = awarded_to.chars().take(64).collect();
    let awarded_at = if req.awarded_at > 1_500_000_000 && req.awarded_at <= now + 86_400 {
        req.awarded_at
    } else {
        now
    };
    let clean_note_raw = req.note.trim();
    let clean_resp = req.response.trim().to_ascii_uppercase();
    let clean_note: String = if !clean_resp.is_empty() && !clean_note_raw.to_ascii_uppercase().contains(&clean_resp) {
        if clean_note_raw.is_empty() {
            format!("[{clean_resp}]")
        } else {
            format!("[{clean_resp}] {clean_note_raw}")
        }
    } else {
        clean_note_raw.to_string()
    }
    .chars()
    .take(240)
    .collect();

    let awarded_by = strip_battletag(&user.battletag);
    match crate::db::loot_repo::insert_award_idempotent(
        &db,
        &crate::db::loot_repo::NewLootAward {
            guild_id,
            item_id,
            item_name: &clean_item_name,
            boss_name: &clean_boss_name,
            awarded_to: &clean_awarded_to,
            note: &clean_note,
            awarded_by: &awarded_by,
            awarded_at,
        },
    ) {
        Ok(true) => (StatusCode::CREATED, Json(serde_json::json!({ "ok": true }))).into_response(),
        Ok(false) => (
            StatusCode::OK,
            Json(serde_json::json!({ "ok": true, "deduped": true })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed recording loot award: {e}") })),
        )
            .into_response(),
    }
}

// ============================================================================
// 3. Raid Recap PNG Cards & Optional Discord Webhook
// ============================================================================

pub async fn get_raid_recap_png(
    State(state): State<Arc<AppState>>,
    Path(raw_code): Path<String>,
) -> Response {
    let code = raw_code.trim().trim_end_matches(".png");
    let row = {
        let db = state.db.lock().expect("db mutex poisoned");
        db.query_row(
            "SELECT title, zone_name, boss_kills, wipes, duration_ms, flavor, uploaded_by
             FROM log_reports
             WHERE code = ?1",
            params![code],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            },
        )
        .optional()
        .unwrap_or(None)
    };

    let spec = match row {
        Some((title, zone, kills, wipes, dur_ms, flavor, uploader)) => {
            let mins = (dur_ms / 1000) / 60;
            let secs = (dur_ms / 1000) % 60;
            OgCardSpec {
                title: if title.is_empty() { "Raid Recap".into() } else { title },
                subtitle: format!("{zone} · {}", flavor.to_uppercase()),
                badge: format!("{kills} Kills"),
                footer: format!("liteforge.gg · Report {code} · Uploaded by {}", strip_battletag(&uploader)),
                accent_rgb: [212, 168, 83],
                lines: vec![
                    OgLine {
                        text: format!("Boss Kills: {kills}   |   Wipes: {wipes}"),
                        rgb: [74, 222, 128],
                    },
                    OgLine {
                        text: format!("Logged Combat Time: {mins}m {secs:02}s"),
                        rgb: [229, 231, 235],
                    },
                    OgLine {
                        text: "Open report for Replay, Pull Compare & Death Timeline".into(),
                        rgb: [156, 163, 175],
                    },
                ],
            }
        }
        None => OgCardSpec {
            title: "LiteForge Raid Recap".into(),
            subtitle: format!("Report {code}"),
            badge: "Logs".into(),
            footer: "liteforge.gg".into(),
            accent_rgb: [212, 168, 83],
            lines: vec![OgLine {
                text: "Report not found or still processing.".into(),
                rgb: [156, 163, 175],
            }],
        },
    };

    match render_og_card_png(&spec) {
        Ok(bytes) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=300"),
            ],
            bytes,
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertWebhookRequest {
    pub discord_webhook_url: String,
    #[serde(default)]
    pub enabled: bool,
}

pub async fn get_guild_webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let (url, enabled) = crate::db::guild_ops_repo::get_webhook(&db, guild_id).unwrap_or_default();
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "configured": !url.trim().is_empty(),
            "maskedUrl": mask_webhook(&url),
            "enabled": enabled,
        })),
    )
        .into_response()
}

pub async fn upsert_guild_webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<UpsertWebhookRequest>,
) -> impl IntoResponse {
    if !is_valid_discord_webhook(&req.discord_webhook_url) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Webhook URL must start with https://discord.com/api/webhooks/."
            })),
        )
            .into_response();
    }
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }
    let clean = req.discord_webhook_url.trim();
    let now = now_secs() as i64;
    let _ = crate::db::guild_ops_repo::upsert_webhook(
        &db,
        guild_id,
        clean,
        req.enabled && !clean.is_empty(),
        now,
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "configured": !clean.is_empty(),
            "maskedUrl": mask_webhook(clean),
            "enabled": req.enabled && !clean.is_empty(),
        })),
    )
        .into_response()
}

pub async fn test_guild_webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let url_opt = {
        let db = state.db.lock().expect("db mutex poisoned");
        let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "Sign in required." })),
            )
                .into_response();
        };
        if !packs_auth::is_guild_member(&db, guild_id, user.id) {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "Guild membership required." })),
            )
                .into_response();
        }
        let gname = packs_auth::guild_name_by_id(&db, guild_id).unwrap_or_else(|| "Guild".into());
        let url: Option<String> = db
            .query_row(
                "SELECT discord_webhook_url FROM guild_webhooks WHERE guild_id = ?1",
                params![guild_id],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        url.filter(|u| !u.trim().is_empty() && is_valid_discord_webhook(u))
            .map(|u| (u, gname))
    };

    let Some((url, gname)) = url_opt else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "No valid Discord webhook configured for this guild." })),
        )
            .into_response();
    };

    let payload = serde_json::json!({
        "embeds": [{
            "title": format!("{gname} · LiteForge Raid Recap Connected"),
            "description": "Your Discord channel is connected for LiteForge raid recap cards.",
            "color": 13936723
        }]
    });

    match state
        .http
        .post(&url)
        .json(&payload)
        .timeout(std::time::Duration::from_secs(6))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
        }
        Ok(resp) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": format!("Discord returned HTTP {}", resp.status()) })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": format!("Failed to reach Discord: {e}") })),
        )
            .into_response(),
    }
}

// ============================================================================
// 4. Guild Loot & Attendance Ledger (Pure Factual — No Scores / Weights)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttendanceRowView {
    pub id: i64,
    pub raid_date: String,
    pub player_name: String,
    pub status: String,
    pub source: String,
    pub boss_kills: i64,
    pub note: String,
    pub updated_by: String,
    pub updated_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertAttendanceRequest {
    pub raid_date: String,
    pub player_name: String,
    #[serde(default = "default_present_status")]
    pub status: String,
    #[serde(default)]
    pub boss_kills: Option<i64>,
    #[serde(default)]
    pub note: String,
}

fn default_present_status() -> String {
    "present".to_string()
}

fn normalize_attendance_status(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "present" => Some("present"),
        "bench" | "benched" => Some("bench"),
        "late" => Some("late"),
        "absent" => Some("absent"),
        _ => None,
    }
}

fn is_valid_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

pub fn upsert_attendance_record(
    conn: &Connection,
    guild_id: i64,
    raid_date: &str,
    player_name: &str,
    status: &str,
    source: &str,
    boss_kills: i64,
    note: &str,
    updated_by: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO guild_attendance (
            guild_id, raid_date, player_name, status, source, boss_kills, note, updated_by, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(guild_id, raid_date, player_name) DO UPDATE SET
            status = CASE
                WHEN excluded.source = 'manual' THEN excluded.status
                WHEN guild_attendance.source = 'manual' THEN guild_attendance.status
                ELSE excluded.status
            END,
            source = CASE
                WHEN excluded.source = 'manual' THEN 'manual'
                ELSE guild_attendance.source
            END,
            boss_kills = MAX(guild_attendance.boss_kills, excluded.boss_kills),
            note = CASE
                WHEN excluded.source = 'manual' THEN excluded.note
                WHEN guild_attendance.source = 'manual' THEN guild_attendance.note
                ELSE excluded.note
            END,
            updated_by = CASE
                WHEN excluded.source = 'manual' THEN excluded.updated_by
                WHEN guild_attendance.source = 'manual' THEN guild_attendance.updated_by
                ELSE excluded.updated_by
            END,
            updated_at = excluded.updated_at",
        params![
            guild_id,
            raid_date,
            player_name,
            status,
            source,
            boss_kills.max(0),
            note,
            updated_by,
            now
        ],
    )?;
    Ok(())
}

/// GET `/api/v1/guilds/{id}/ledger` — Pure factual guild loot awards + attendance history.
/// Visible to all guild members (officers and raiders) for full transparency.
pub async fn get_guild_ledger(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }

    let mut awards: Vec<serde_json::Value> = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at
         FROM guild_loot_awards
         WHERE guild_id = ?1
         ORDER BY awarded_at DESC
         LIMIT 200",
    ) {
        if let Ok(rows) = stmt.query_map(params![guild_id], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "itemId": r.get::<_, i64>(1)?,
                "itemName": r.get::<_, String>(2)?,
                "bossName": r.get::<_, String>(3)?,
                "awardedTo": r.get::<_, String>(4)?,
                "note": r.get::<_, String>(5)?,
                "awardedBy": r.get::<_, String>(6)?,
                "awardedAt": r.get::<_, i64>(7)?,
            }))
        }) {
            awards = rows.flatten().collect();
        }
    }

    let mut attendance: Vec<AttendanceRowView> = Vec::new();
    let mut dates_set = std::collections::BTreeSet::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT id, raid_date, player_name, status, source, boss_kills, note, updated_by, updated_at
         FROM guild_attendance
         WHERE guild_id = ?1
         ORDER BY raid_date DESC, player_name ASC
         LIMIT 400",
    ) {
        if let Ok(rows) = stmt.query_map(params![guild_id], |r| {
            Ok(AttendanceRowView {
                id: r.get(0)?,
                raid_date: r.get(1)?,
                player_name: r.get(2)?,
                status: r.get(3)?,
                source: r.get(4)?,
                boss_kills: r.get(5)?,
                note: r.get(6)?,
                updated_by: r.get(7)?,
                updated_at: r.get(8)?,
            })
        }) {
            for row in rows.flatten() {
                dates_set.insert(row.raid_date.clone());
                attendance.push(row);
            }
        }
    }
    let dates: Vec<String> = dates_set.into_iter().rev().collect();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "awards": awards,
            "attendance": attendance,
            "dates": dates,
            "canEdit": true,
        })),
    )
        .into_response()
}

/// PUT `/api/v1/guilds/{id}/attendance` — Officer/member manual override (`present`, `bench`, `late`, `absent`).
pub async fn upsert_guild_attendance(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(guild_id): Path<i64>,
    Json(req): Json<UpsertAttendanceRequest>,
) -> impl IntoResponse {
    let raid_date = req.raid_date.trim();
    let player_name = req.player_name.trim();
    if !is_valid_iso_date(raid_date) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "raidDate must be YYYY-MM-DD." })),
        )
            .into_response();
    }
    if player_name.is_empty() || player_name.len() > 64 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Valid playerName is required." })),
        )
            .into_response();
    }
    let Some(status) = normalize_attendance_status(&req.status) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "status must be present, bench, late, or absent." })),
        )
            .into_response();
    };

    let db = state.db.lock().expect("db mutex poisoned");
    let Some(user) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !packs_auth::is_guild_member(&db, guild_id, user.id) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Guild membership required." })),
        )
            .into_response();
    }

    let clean_note: String = req.note.trim().chars().take(200).collect();
    let updated_by = strip_battletag(&user.battletag);
    let now = now_secs() as i64;
    if let Err(e) = upsert_attendance_record(
        &db,
        guild_id,
        raid_date,
        player_name,
        status,
        "manual",
        req.boss_kills.unwrap_or(0),
        &clean_note,
        &updated_by,
        now,
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving attendance: {e}") })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_masks_discord_webhooks_strictly() {
        assert!(is_valid_discord_webhook(""));
        assert!(is_valid_discord_webhook(
            "https://discord.com/api/webhooks/123/secret"
        ));
        assert!(!is_valid_discord_webhook("https://evil.example/webhooks/1/2"));
        assert!(!is_valid_discord_webhook("http://127.0.0.1:8080/internal"));
        assert_eq!(
            mask_webhook("https://discord.com/api/webhooks/123/secret"),
            "https://discord.com/api/webhooks/123/••••••"
        );
    }

    #[test]
    fn initializes_guild_ops_tables_cleanly() {
        let conn = Connection::open_in_memory().unwrap();
        packs_auth::init_auth_and_packs_tables(&conn).unwrap();
        init_guild_ops_tables(&conn).unwrap();
    }

    #[test]
    fn attendance_manual_override_is_preserved_across_log_syncs() {
        let conn = Connection::open_in_memory().unwrap();
        packs_auth::init_auth_and_packs_tables(&conn).unwrap();
        init_guild_ops_tables(&conn).unwrap();

        // Initial automatic log entry
        upsert_attendance_record(&conn, 1, "2026-12-20", "Raiderone", "present", "log", 4, "", "log-sync", 1000).unwrap();
        // Officer overrides to "late" with note
        upsert_attendance_record(&conn, 1, "2026-12-20", "Raiderone", "late", "manual", 4, "Joined after boss 2", "Officer", 1100).unwrap();
        // Subsequent log re-sync updates boss_kills MAX but MUST preserve manual status/note
        upsert_attendance_record(&conn, 1, "2026-12-20", "Raiderone", "present", "log", 6, "", "log-sync", 1200).unwrap();

        let (status, source, kills, note): (String, String, i64, String) = conn
            .query_row(
                "SELECT status, source, boss_kills, note FROM guild_attendance WHERE guild_id = 1 AND player_name = 'Raiderone'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(status, "late");
        assert_eq!(source, "manual");
        assert_eq!(kills, 6);
        assert_eq!(note, "Joined after boss 2");
    }
}
