use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    middleware,
    response::{Html, IntoResponse, Response},
    routing::{any, delete, get, post},
    Json, Router,
};
use flate2::{write::GzEncoder, Compression};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;

mod addon_catalog;
mod addon_mirror;
mod armory;
mod character_hub;
mod codex_areas;
mod codex_db;
mod db;
mod db_pool;
mod discord_app;
mod etag;
mod guides;
mod guild_ops;
mod guild_progress;
mod guild_raids;
mod logs_server;
mod search_vector;
mod game_config;
mod game_scope;
mod media;
mod og_card;
mod object_store;
mod news;
mod packs_auth;
mod pg;
mod pg_auth;
mod pg_codex;
mod pg_queries;
mod security;
mod seo;
mod ttl_cache;
mod util;
mod wago_sync;
mod wtf_backups;

const MAX_REASONABLE_COPPER: u64 = 10_000_000_000; // 1,000,000g sanity cap
// Auctionator day 0 epoch = 2020-01-01 00:00:00 UTC (Unix timestamp 1577836800)
const AUCTIONATOR_EPOCH_SECS: i64 = 1_577_836_800;

pub(crate) struct CachedWebAsset {
    pub(crate) mime: &'static str,
    pub(crate) raw: Bytes,
    pub(crate) gzip: Option<Bytes>,
    pub(crate) etag: String,
}

pub(crate) struct AppState {
    pub(crate) db: Mutex<Connection>,
    pub(crate) codex_db: Mutex<Connection>,
    pub(crate) db_readers: db_pool::SqliteReadPool,
    pub(crate) codex_readers: db_pool::SqliteReadPool,
    pub(crate) backups_dir: PathBuf,
    pub(crate) wtf_backups_dir: PathBuf,
    pub(crate) codex_batches_dir: PathBuf,
    pub(crate) logs_dir: PathBuf,
    pub(crate) web_dist_dir: PathBuf,
    pub(crate) ssr_origin: String,
    pub(crate) asset_cache: RwLock<HashMap<String, Arc<CachedWebAsset>>>,
    pub(crate) http: reqwest::Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadItem {
    item_id: u32,
    current_copper: u64,
    #[serde(default)]
    available_qty: Option<u32>,
    /// Optional historical daily tuples: [auctionator_day_or_unix_day, low_copper, high_copper]
    #[serde(default)]
    history: Vec<(u32, u64, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadPayload {
    flavor: String,
    #[serde(default = "default_region")]
    region: String,
    #[serde(default = "default_ruleset")]
    ruleset: String,
    realm: String,
    #[serde(default)]
    uploader: Option<String>,
    #[serde(default)]
    scanned_at: Option<u64>,
    items: Vec<UploadItem>,
}

fn default_region() -> String {
    "us".to_string()
}

fn default_ruleset() -> String {
    "default".to_string()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct UploadResponse {
    ok: bool,
    accepted: usize,
    day: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OhlcCandle {
    day: String,
    open: u64,
    high: u64,
    low: u64,
    close: u64,
    qty: Option<u32>,
    samples: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemCandles {
    item_id: u32,
    candles: Vec<OhlcCandle>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchCandlesResponse {
    flavor: String,
    region: String,
    ruleset: String,
    realm: String,
    items: Vec<ItemCandles>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CandlesQuery {
    flavor: String,
    #[serde(default = "default_region")]
    region: String,
    #[serde(default = "default_ruleset")]
    ruleset: String,
    realm: String,
    #[serde(default)]
    item_ids: Option<String>,
    #[serde(default)]
    days: Option<u32>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    q: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RealmsQuery {
    flavor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RealmSummary {
    flavor: String,
    region: String,
    ruleset: String,
    realm: String,
    item_count: i64,
    last_updated: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ServerMarketItem {
    id: u32,
    c: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    q: Option<u32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quality: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item_level: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    req_level: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    type_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    subtype_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    equip_loc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sell_copper: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    in_codex: bool,
    /// Daily [day_ymd, low_copper, high_copper, close_copper]
    candles: Vec<(String, u64, u64, u64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RealmMarketResponse {
    flavor: String,
    region: String,
    ruleset: String,
    realm: String,
    last_updated: i64,
    items: Vec<ServerMarketItem>,
}

pub(crate) fn now_secs() -> u64 {
    util::now_secs()
}

pub(crate) fn sanitize_part(s: &str, max_len: usize) -> String {
    let cleaned: String = s
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .take(max_len)
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

/// Normalizes upload `ruleset` based on flavor:
/// - In WoW Forever (`"forever"`), derives the ruleset slug (`"pvp"`, `"pve"`, `"hardcore"`,
///   `"roleplay-pvp"`, etc.) from the selected Forever ruleset when `"default"` / empty is passed.
/// - In Retail & Classic flavors, uses `"default"` so data is keyed cleanly by Server (`realm`).
fn normalize_upload_ruleset(flavor: &str, raw_ruleset: &str, realm: &str) -> String {
    game_scope::normalize_ruleset(flavor, raw_ruleset, realm)
}

fn migrate_legacy_forever_rulesets(conn: &mut Connection) {
    let mut pairs: Vec<(String, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT region, realm FROM candles WHERE flavor = 'forever' AND ruleset = 'default'",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            pairs.extend(rows.flatten());
        }
    }

    if !pairs.is_empty() {
        if let Ok(tx) = conn.transaction() {
            for (region, realm) in &pairs {
                let derived = normalize_upload_ruleset("forever", "default", realm);
                if derived == "default" {
                    continue;
                }
                let _ = tx.execute(
                    "INSERT INTO candles (
                        flavor, region, ruleset, realm, item_id, day,
                        open_copper, high_copper, low_copper, close_copper,
                        volume_qty, sample_count, first_seen_ts, last_seen_ts
                     )
                     SELECT
                        flavor, region, ?1, realm, item_id, day,
                        open_copper, high_copper, low_copper, close_copper,
                        volume_qty, sample_count, first_seen_ts, last_seen_ts
                     FROM candles
                     WHERE flavor = 'forever' AND region = ?2 AND ruleset = 'default' AND realm = ?3
                     ON CONFLICT(flavor, region, ruleset, realm, item_id, day) DO UPDATE SET
                        open_copper   = CASE WHEN excluded.first_seen_ts < candles.first_seen_ts THEN excluded.open_copper ELSE candles.open_copper END,
                        high_copper   = MAX(candles.high_copper, excluded.high_copper),
                        low_copper    = MIN(candles.low_copper, excluded.low_copper),
                        close_copper  = CASE WHEN excluded.last_seen_ts >= candles.last_seen_ts THEN excluded.close_copper ELSE candles.close_copper END,
                        volume_qty    = COALESCE(candles.volume_qty, excluded.volume_qty),
                        sample_count  = candles.sample_count + excluded.sample_count,
                        first_seen_ts = MIN(candles.first_seen_ts, excluded.first_seen_ts),
                        last_seen_ts  = MAX(candles.last_seen_ts, excluded.last_seen_ts)",
                    params![derived, region, realm],
                );
                let _ = tx.execute(
                    "DELETE FROM candles WHERE flavor = 'forever' AND region = ?1 AND ruleset = 'default' AND realm = ?2",
                    params![region, realm],
                );
            }
            let _ = tx.commit();
        }
    }

    let mut log_realms: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT DISTINCT realm FROM uploads_log WHERE flavor = 'forever' AND ruleset = 'default'",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            log_realms.extend(rows.flatten());
        }
    }
    for realm in log_realms {
        let derived = normalize_upload_ruleset("forever", "default", &realm);
        if derived != "default" {
            let _ = conn.execute(
                "UPDATE uploads_log SET ruleset = ?1 WHERE flavor = 'forever' AND ruleset = 'default' AND realm = ?2",
                params![derived, realm],
            );
        }
    }
}

/// Convert Unix timestamp (seconds) to UTC "YYYY-MM-DD" without external chrono dependency.
pub(crate) fn unix_secs_to_ymd(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", year, m, d)
}

fn auctionator_day_to_ymd(day: u32) -> String {
    // Auctionator v4 days are days since 2020-01-01 (roughly 1..5000).
    // Legacy Auctionator days are days since 1970-01-01 (~18000+).
    let secs = if day > 15_000 {
        (day as i64) * 86_400
    } else {
        AUCTIONATOR_EPOCH_SECS + (day as i64) * 86_400
    };
    unix_secs_to_ymd(secs)
}

fn init_db(db_path: &Path) -> Result<Connection, rusqlite::Error> {
    if let Some(parent) = db_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut conn = Connection::open(db_path)?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA busy_timeout = 5000;
        PRAGMA temp_store = MEMORY;
        PRAGMA cache_size = -16000;
        PRAGMA mmap_size = 268435456;

        CREATE TABLE IF NOT EXISTS candles (
            flavor        TEXT NOT NULL,
            region        TEXT NOT NULL,
            ruleset       TEXT NOT NULL,
            realm         TEXT NOT NULL,
            item_id       INTEGER NOT NULL,
            day           TEXT NOT NULL,
            open_copper   INTEGER NOT NULL,
            high_copper   INTEGER NOT NULL,
            low_copper    INTEGER NOT NULL,
            close_copper  INTEGER NOT NULL,
            volume_qty    INTEGER,
            sample_count  INTEGER NOT NULL DEFAULT 1,
            first_seen_ts INTEGER NOT NULL,
            last_seen_ts  INTEGER NOT NULL,
            PRIMARY KEY (flavor, region, ruleset, realm, item_id, day)
        );

        CREATE INDEX IF NOT EXISTS idx_candles_lookup
            ON candles (flavor, region, ruleset, realm, item_id, day);

        CREATE TABLE IF NOT EXISTS uploads_log (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor        TEXT NOT NULL,
            region        TEXT NOT NULL,
            ruleset       TEXT NOT NULL,
            realm         TEXT NOT NULL,
            uploader      TEXT NOT NULL DEFAULT 'anonymous',
            item_count    INTEGER NOT NULL,
            backup_file   TEXT NOT NULL,
            uploaded_at   INTEGER NOT NULL
        );
        ",
    )?;
    // Safe migration for existing databases created before the uploader column existed
    let _ = conn.execute(
        "ALTER TABLE uploads_log ADD COLUMN uploader TEXT NOT NULL DEFAULT 'anonymous'",
        [],
    );
    migrate_legacy_forever_rulesets(&mut conn);
    packs_auth::init_auth_and_packs_tables(&conn)?;
    armory::init_armory_tables(&conn)?;
    logs_server::init_logs_tables(&conn)?;
    news::init_news_tables(&conn)?;
    wtf_backups::init_wtf_backups_tables(&conn)?;
    guides::init_guide_tables(&conn)?;
    guild_ops::init_guild_ops_tables(&conn)?;
    guild_progress::init_guild_progress_tables(&conn)?;
    guild_raids::init_guild_raid_tables(&conn)?;
    addon_mirror::init_addon_mirror_tables(&conn)?;
    db::migrations::run_migrations(&mut conn)?;
    Ok(conn)
}

fn write_backup_gz(
    backups_dir: &Path,
    day: &str,
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    ts: u64,
    raw_json: &[u8],
) -> Result<String, String> {
    let day_dir = backups_dir.join(day);
    fs::create_dir_all(&day_dir).map_err(|e| format!("Failed creating backup dir: {}", e))?;
    let safe_realm: String = realm
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let filename = format!(
        "{}_{}_{}_{}_{}.json.gz",
        flavor, region, ruleset, safe_realm, ts
    );
    let full_path = day_dir.join(&filename);
    let file = fs::File::create(&full_path)
        .map_err(|e| format!("Failed creating backup file: {}", e))?;
    let mut enc = GzEncoder::new(file, Compression::fast());
    enc.write_all(raw_json)
        .map_err(|e| format!("Failed writing gzip backup: {}", e))?;
    enc.finish()
        .map_err(|e| format!("Failed finalizing gzip backup: {}", e))?;
    Ok(format!("{}/{}", day, filename))
}

fn upsert_payload(
    conn: &mut Connection,
    payload: &UploadPayload,
    backup_rel: &str,
    ts: u64,
) -> Result<(usize, String), String> {
    let flavor = sanitize_part(&payload.flavor, 32);
    let region = sanitize_part(&payload.region, 16);
    let realm = payload.realm.trim().to_string();
    if realm.is_empty() {
        return Err("realm is required".to_string());
    }
    let ruleset = normalize_upload_ruleset(&flavor, &payload.ruleset, &realm);

    let scan_ts = payload.scanned_at.unwrap_or(ts) as i64;
    let today = unix_secs_to_ymd(scan_ts);

    let tx = conn
        .transaction()
        .map_err(|e| format!("DB transaction error: {}", e))?;
    let mut accepted = 0usize;

    {
        let mut stmt = tx
            .prepare_cached(
                "
                INSERT INTO candles (
                    flavor, region, ruleset, realm, item_id, day,
                    open_copper, high_copper, low_copper, close_copper,
                    volume_qty, sample_count, first_seen_ts, last_seen_ts
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1, ?12, ?12)
                ON CONFLICT(flavor, region, ruleset, realm, item_id, day) DO UPDATE SET
                    open_copper   = CASE WHEN excluded.first_seen_ts < candles.first_seen_ts THEN excluded.open_copper ELSE candles.open_copper END,
                    high_copper   = MAX(candles.high_copper, excluded.high_copper),
                    low_copper    = MIN(candles.low_copper, excluded.low_copper),
                    close_copper  = CASE WHEN excluded.last_seen_ts >= candles.last_seen_ts THEN excluded.close_copper ELSE candles.close_copper END,
                    volume_qty    = COALESCE(excluded.volume_qty, candles.volume_qty),
                    sample_count  = candles.sample_count + 1,
                    first_seen_ts = MIN(candles.first_seen_ts, excluded.first_seen_ts),
                    last_seen_ts  = MAX(candles.last_seen_ts, excluded.last_seen_ts)
                ",
            )
            .map_err(|e| format!("Prepare failed: {}", e))?;

        for item in &payload.items {
            if item.item_id == 0 {
                continue;
            }
            // Live current observation updates today's OHLC candle
            if item.current_copper > 0 && item.current_copper <= MAX_REASONABLE_COPPER {
                let p = item.current_copper as i64;
                let qty = item.available_qty.map(|q| q as i64);
                stmt.execute(params![
                    flavor,
                    region,
                    ruleset,
                    realm,
                    item.item_id as i64,
                    today,
                    p,
                    p,
                    p,
                    p,
                    qty,
                    scan_ts
                ])
                .map_err(|e| format!("Insert live candle failed: {}", e))?;
                accepted += 1;
            }

            // Historical daily (day, low, high) tuples seed prior days' OHLC candles
            for &(h_day, h_low, h_high) in &item.history {
                if h_low == 0 && h_high == 0 {
                    continue;
                }
                let low = if h_low > 0 { h_low } else { h_high };
                let high = if h_high >= low { h_high } else { low };
                if low > MAX_REASONABLE_COPPER || high > MAX_REASONABLE_COPPER {
                    continue;
                }
                let day_str = auctionator_day_to_ymd(h_day);
                // Anchor historical timestamp at noon UTC of that day
                let day_ts = if h_day > 15_000 {
                    (h_day as i64) * 86_400 + 43_200
                } else {
                    AUCTIONATOR_EPOCH_SECS + (h_day as i64) * 86_400 + 43_200
                };
                stmt.execute(params![
                    flavor,
                    region,
                    ruleset,
                    realm,
                    item.item_id as i64,
                    day_str,
                    low as i64,
                    high as i64,
                    low as i64,
                    high as i64,
                    Option::<i64>::None,
                    day_ts
                ])
                .map_err(|e| format!("Insert historical candle failed: {}", e))?;
            }
        }
    }

    let uploader = payload
        .uploader
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(48).collect::<String>())
        .unwrap_or_else(|| "anonymous".to_string());

    db::market_repo::insert_upload_log(
        &tx,
        &flavor,
        &region,
        &ruleset,
        &realm,
        &uploader,
        accepted as i64,
        &backup_rel,
        ts as i64,
    )
    .map_err(|e| format!("Insert uploads_log failed: {}", e))?;

    tx.commit().map_err(|e| format!("DB commit failed: {}", e))?;
    Ok((accepted, today))
}

#[derive(Debug, Default, Deserialize)]
struct HealthQuery {
    #[serde(default)]
    stats: Option<String>,
}

async fn health(
    State(state): State<Arc<AppState>>,
    Query(q): Query<HealthQuery>,
) -> impl IntoResponse {
    let want_stats = matches!(
        q.stats.as_deref().map(str::trim),
        Some("1") | Some("true") | Some("full")
    );
    if !want_stats {
        // Keep liveness probes strictly lock-free and O(1) so Fly.io never marks
        // the machine unhealthy during write transactions or heavy queries.
        return Json(serde_json::json!({
            "ok": true,
            "status": "ok",
        }));
    }
    if let Some((news_posts, users, _guilds, _armory, reports)) =
        crate::pg_queries::load_pg_health_counts().await
    {
        return Json(serde_json::json!({
            "ok": true,
            "db": "postgres",
            "newsPosts": news_posts,
            "users": users,
            "reports": reports,
        }));
    }
    let counts = {
        let db = state.db.lock().unwrap();
        db::market_repo::load_health_counts(&db)
    };
    let codex_counts = {
        let codex_db = state.codex_db.lock().unwrap();
        db::market_repo::load_codex_health_counts(&codex_db)
    };
    Json(serde_json::json!({
        "ok": true,
        "newsPosts": counts.news_posts,
        "candles": counts.candles,
        "realms": counts.realms,
        "packs": counts.packs,
        "users": counts.users,
        "reports": counts.reports,
        "bossKills": counts.boss_kills,
        "codexItems": codex_counts.items,
        "codexQuests": codex_counts.quests,
        "codexNpcs": codex_counts.npcs,
        "codexObjects": codex_counts.objects,
        "codexSpells": codex_counts.spells,
        "codexComments": codex_counts.comments,
    }))
}

async fn upload_scan(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let authed = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(authed) = authed else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with Battle.net to upload Auction House market scans."
            })),
        )
            .into_response();
    };

    // Support both plain JSON and Content-Encoding: gzip (with zip-bomb cap)
    let json_bytes: Vec<u8> = match security::maybe_decompress_gzip_bounded(
        &headers,
        &body,
        security::MAX_DECOMPRESSED_INGEST_BYTES,
    ) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    let mut payload: UploadPayload = match serde_json::from_slice(&json_bytes) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Invalid JSON payload: {}", e) })),
            )
                .into_response();
        }
    };

    let ts = now_secs();
    let day = unix_secs_to_ymd(payload.scanned_at.unwrap_or(ts) as i64);
    let flavor = sanitize_part(&payload.flavor, 32);
    let region = sanitize_part(&payload.region, 16);
    let ruleset = normalize_upload_ruleset(&flavor, &payload.ruleset, payload.realm.trim());

    let backup_rel = match write_backup_gz(
        &state.backups_dir,
        &day,
        &flavor,
        &region,
        &ruleset,
        payload.realm.trim(),
        ts,
        &json_bytes,
    ) {
        Ok(rel) => rel,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    payload.uploader = Some(authed.battletag);
    let mut db = state.db.lock().expect("db mutex poisoned");
    match upsert_payload(&mut db, &payload, &backup_rel, ts) {
        Ok((accepted, day)) => {
            codex_db::notify_market_codex_bridge();
            (
                StatusCode::OK,
                Json(UploadResponse {
                    ok: true,
                    accepted,
                    day,
                }),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

fn resolve_realm_coords(
    conn: &Connection,
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
) -> Option<(String, String, String, i64)> {
    // 1. Exact match (case-insensitive realm)
    if !realm.is_empty() {
        if let Ok(found) = conn.query_row(
            "SELECT region, ruleset, realm, MAX(last_seen_ts)
             FROM candles
             WHERE flavor = ?1 AND region = ?2 AND ruleset = ?3 AND LOWER(realm) = LOWER(?4)
             GROUP BY region, ruleset, realm",
            params![flavor, region, ruleset, realm],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ) {
            return Some(found);
        }

        // 2. Fallback across ruleset/region when only realm + flavor are known
        if let Ok(found) = conn.query_row(
            "SELECT region, ruleset, realm, MAX(last_seen_ts)
             FROM candles
             WHERE flavor = ?1 AND LOWER(realm) = LOWER(?2)
             GROUP BY region, ruleset, realm
             ORDER BY (region = ?3) DESC, MAX(last_seen_ts) DESC
             LIMIT 1",
            params![flavor, realm, region],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ) {
            return Some(found);
        }
    }

    // 3. When no realm specified, pick most active/recent realm for this flavor
    conn.query_row(
        "SELECT region, ruleset, realm, MAX(last_seen_ts)
         FROM candles
         WHERE flavor = ?1
         GROUP BY region, ruleset, realm
         ORDER BY (region = ?2) DESC, COUNT(DISTINCT item_id) DESC, MAX(last_seen_ts) DESC
         LIMIT 1",
        params![flavor, region],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .ok()
}

fn query_item_candles(
    conn: &Connection,
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    item_id: u32,
    days: u32,
) -> Vec<OhlcCandle> {
    let (res_region, res_ruleset, res_realm) =
        match resolve_realm_coords(conn, flavor, region, ruleset, realm) {
            Some((rg, rs, rm, _)) => (rg, rs, rm),
            None => (region.to_string(), ruleset.to_string(), realm.to_string()),
        };

    let limit = days.clamp(1, 365) as i64;
    let mut stmt = match conn.prepare_cached(
        "
        SELECT day, open_copper, high_copper, low_copper, close_copper, volume_qty, sample_count
        FROM candles
        WHERE flavor = ?1 AND region = ?2 AND ruleset = ?3 AND realm = ?4 AND item_id = ?5
        ORDER BY day DESC
        LIMIT ?6
        ",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };

    let rows = stmt
        .query_map(
            params![flavor, res_region, res_ruleset, res_realm, item_id as i64, limit],
            |r| {
                Ok(OhlcCandle {
                    day: r.get(0)?,
                    open: r.get::<_, i64>(1)? as u64,
                    high: r.get::<_, i64>(2)? as u64,
                    low: r.get::<_, i64>(3)? as u64,
                    close: r.get::<_, i64>(4)? as u64,
                    qty: r.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                    samples: r.get::<_, i64>(6)? as u32,
                })
            },
        )
        .ok();

    let mut out: Vec<OhlcCandle> = rows
        .map(|it| it.flatten().collect())
        .unwrap_or_default();
    out.reverse(); // chronological ascending
    out
}

fn query_realm_market(
    conn: &Connection,
    flavor: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    days: u32,
) -> RealmMarketResponse {
    let Some((res_region, res_ruleset, res_realm, last_updated)) =
        resolve_realm_coords(conn, flavor, region, ruleset, realm)
    else {
        return RealmMarketResponse {
            flavor: flavor.to_string(),
            region: region.to_string(),
            ruleset: ruleset.to_string(),
            realm: realm.to_string(),
            last_updated: 0,
            items: Vec::new(),
        };
    };

    // Anchor cutoff relative to the realm's latest scan timestamp so historic data never ages out to empty
    let anchor_ts = if last_updated > 0 {
        last_updated
    } else {
        now_secs() as i64
    };
    let cutoff_ymd = unix_secs_to_ymd(anchor_ts - (days.clamp(7, 365) as i64) * 86_400);

    let mut items: Vec<ServerMarketItem> = Vec::new();
    if let Ok(mut stmt) = conn.prepare_cached(
        "
        SELECT item_id, day, low_copper, high_copper, close_copper, volume_qty
        FROM candles
        WHERE flavor = ?1 AND region = ?2 AND ruleset = ?3 AND realm = ?4 AND day >= ?5
        ORDER BY item_id ASC, day ASC
        ",
    ) {
        if let Ok(rows) = stmt.query_map(
            params![flavor, res_region, res_ruleset, res_realm, cutoff_ymd],
            |r| {
                Ok((
                    r.get::<_, i64>(0)? as u32,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? as u64,
                    r.get::<_, i64>(3)? as u64,
                    r.get::<_, i64>(4)? as u64,
                    r.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                ))
            },
        ) {
            for row in rows.flatten() {
                let (item_id, day, low, high, close, qty) = row;
                if let Some(last) = items.last_mut().filter(|it| it.id == item_id) {
                    last.c = close;
                    if qty.is_some() {
                        last.q = qty;
                    }
                    last.candles.push((day, low, high, close));
                } else {
                    items.push(ServerMarketItem {
                        id: item_id,
                        c: close,
                        q: qty,
                        name: String::new(),
                        quality: None,
                        icon: String::new(),
                        item_level: None,
                        req_level: None,
                        type_label: String::new(),
                        subtype_label: String::new(),
                        equip_loc: String::new(),
                        sell_copper: None,
                        in_codex: false,
                        candles: vec![(day, low, high, close)],
                    });
                }
            }
        }
    }

    RealmMarketResponse {
        flavor: flavor.to_string(),
        region: res_region,
        ruleset: res_ruleset,
        realm: res_realm,
        last_updated,
        items,
    }
}

async fn get_realm_market(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CandlesQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 32);
    let region = sanitize_part(&q.region, 16);
    let ruleset = sanitize_part(&q.ruleset, 24);
    let realm = q.realm.trim().to_string();
    let days = q.days.unwrap_or(30).clamp(7, 180);
    let limit = q.limit.filter(|&l| l > 0).map(|l| l.min(2000));
    let search = q
        .q
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let cache_key = format!("{flavor}|{region}|{ruleset}|{realm}|{days}");
    static MARKET_CACHE: std::sync::OnceLock<
        Mutex<HashMap<String, (std::time::Instant, Arc<RealmMarketResponse>)>>,
    > = std::sync::OnceLock::new();
    let cache = MARKET_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let cached_full: Option<Arc<RealmMarketResponse>> = cache.lock().ok().and_then(|g| {
        g.get(&cache_key)
            .filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(60))
            .map(|(_, v)| Arc::clone(v))
    });

    let full = match cached_full {
        Some(v) => v,
        None => {
            let st = Arc::clone(&state);
            let fl = flavor.clone();
            let reg = region.clone();
            let rs = ruleset.clone();
            let rm = realm.clone();
            let built = tokio::task::spawn_blocking(move || {
                let mut resp = {
                    let db = st.db.lock().unwrap();
                    query_realm_market(&db, &fl, &reg, &rs, &rm, days)
                };
                if !resp.items.is_empty() {
                    let codex_metas = {
                        let codex_db = st.codex_db.lock().expect("codex_db mutex poisoned");
                        codex_db::lookup_codex_market_metas(&codex_db, &fl)
                    };
                    for it in resp.items.iter_mut() {
                        if let Some(m) = codex_metas.get(&it.id) {
                            it.name = m.name.clone();
                            it.quality = Some(m.quality);
                            it.icon = m.icon.clone();
                            it.item_level = (m.item_level > 0).then_some(m.item_level);
                            it.req_level = (m.req_level > 0).then_some(m.req_level);
                            it.type_label = m.type_label.clone();
                            it.subtype_label = m.subtype_label.clone();
                            it.equip_loc = m.equip_loc.clone();
                            it.sell_copper = (m.sell_copper > 0).then_some(m.sell_copper);
                            it.in_codex = true;
                        }
                    }
                    // Sort named & highest-activity items first so `limit=` slices show real items immediately
                    resp.items.sort_by(|a, b| {
                        (!b.name.is_empty())
                            .cmp(&!a.name.is_empty())
                            .then_with(|| b.candles.len().cmp(&a.candles.len()))
                            .then_with(|| b.c.cmp(&a.c))
                    });
                }
                resp
            })
            .await
            .unwrap_or_else(|_| RealmMarketResponse {
                flavor: flavor.clone(),
                region: region.clone(),
                ruleset: ruleset.clone(),
                realm: realm.clone(),
                last_updated: 0,
                items: Vec::new(),
            });
            let arc = Arc::new(built);
            if let Ok(mut g) = cache.lock() {
                if g.len() > 24 {
                    g.clear();
                }
                g.insert(cache_key, (std::time::Instant::now(), Arc::clone(&arc)));
            }
            arc
        }
    };

    let cache_hdr = [(
        axum::http::header::CACHE_CONTROL,
        "public, max-age=60, stale-while-revalidate=180",
    )];

    if limit.is_none() && search.is_none() {
        return (StatusCode::OK, cache_hdr, Json((*full).clone()));
    }

    let num_q = search
        .as_deref()
        .and_then(|s| s.trim_start_matches('#').parse::<u32>().ok());
    let mut items: Vec<ServerMarketItem> = full
        .items
        .iter()
        .filter(|it| match &search {
            None => true,
            Some(q_low) => {
                num_q == Some(it.id)
                    || it.name.to_ascii_lowercase().contains(q_low)
                    || it.type_label.to_ascii_lowercase().contains(q_low)
                    || it.subtype_label.to_ascii_lowercase().contains(q_low)
            }
        })
        .take(limit.unwrap_or(usize::MAX))
        .cloned()
        .collect();
    items.shrink_to_fit();

    (
        StatusCode::OK,
        cache_hdr,
        Json(RealmMarketResponse {
            flavor: full.flavor.clone(),
            region: full.region.clone(),
            ruleset: full.ruleset.clone(),
            realm: full.realm.clone(),
            last_updated: full.last_updated,
            items,
        }),
    )
}

async fn get_batch_candles(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CandlesQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 32);
    let region = sanitize_part(&q.region, 16);
    let ruleset = sanitize_part(&q.ruleset, 24);
    let realm = q.realm.trim().to_string();
    let days = q.days.unwrap_or(30).clamp(1, 365);

    let ids: Vec<u32> = q
        .item_ids
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .take(200)
        .collect();

    let db = state.db.lock().unwrap();
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        let candles = query_item_candles(&db, &flavor, &region, &ruleset, &realm, id, days);
        if !candles.is_empty() {
            items.push(ItemCandles { item_id: id, candles });
        }
    }

    Json(BatchCandlesResponse {
        flavor,
        region,
        ruleset,
        realm,
        items,
    })
}

async fn get_single_item_candles(
    State(state): State<Arc<AppState>>,
    AxumPath(item_id): AxumPath<u32>,
    Query(q): Query<CandlesQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 32);
    let region = sanitize_part(&q.region, 16);
    let ruleset = sanitize_part(&q.ruleset, 24);
    let realm = q.realm.trim().to_string();
    let days = q.days.unwrap_or(90).clamp(1, 365);

    let db = state.db.lock().unwrap();
    let candles = query_item_candles(&db, &flavor, &region, &ruleset, &realm, item_id, days);
    Json(ItemCandles { item_id, candles })
}

async fn list_realms(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RealmsQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let mut out = Vec::new();
    let sql = if q.flavor.is_some() {
        "SELECT flavor, region, ruleset, realm, COUNT(DISTINCT item_id), MAX(last_seen_ts)
         FROM candles WHERE flavor = ?1
         GROUP BY flavor, region, ruleset, realm ORDER BY MAX(last_seen_ts) DESC"
    } else {
        "SELECT flavor, region, ruleset, realm, COUNT(DISTINCT item_id), MAX(last_seen_ts)
         FROM candles
         GROUP BY flavor, region, ruleset, realm ORDER BY MAX(last_seen_ts) DESC"
    };

    if let Ok(mut stmt) = db.prepare(sql) {
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<RealmSummary> {
            Ok(RealmSummary {
                flavor: r.get(0)?,
                region: r.get(1)?,
                ruleset: r.get(2)?,
                realm: r.get(3)?,
                item_count: r.get(4)?,
                last_updated: r.get(5)?,
            })
        };
        if let Some(fl) = q.flavor {
            let fl = sanitize_part(&fl, 32);
            if let Ok(rows) = stmt.query_map(params![fl], mapper) {
                out.extend(rows.flatten());
            }
        } else if let Ok(rows) = stmt.query_map([], mapper) {
            out.extend(rows.flatten());
        }
    }
    Json(out)
}

fn render_fallback_html() -> Response {
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-cache".to_string())],
        Html(FALLBACK_HTML),
    )
        .into_response()
}

async fn proxy_tanstack_ssr(
    State(state): State<Arc<AppState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.web_dist_dir.join("server/server.js").is_file() {
        return render_fallback_html();
    }

    let pq = uri
        .path_and_query()
        .map(|v| v.as_str())
        .unwrap_or_else(|| uri.path());
    let target_url = format!("{}{}", state.ssr_origin, pq);
    let nonce = packs_auth::random_hex(16);
    let is_https = security::is_https_or_production(&headers);

    let req_method = reqwest::Method::from_bytes(method.as_str().as_bytes())
        .unwrap_or(reqwest::Method::GET);

    let mut ssr_resp_opt = None;
    for attempt in 0..40 {
        let mut req = state
            .http
            .request(req_method.clone(), &target_url)
            .header("x-liteforge-csp-nonce", &nonce);

        for fwd in [
            header::COOKIE,
            header::ACCEPT,
            header::CONTENT_TYPE,
            header::USER_AGENT,
            header::HOST,
        ] {
            if let Some(val) = headers.get(&fwd) {
                if let Ok(s) = val.to_str() {
                    req = req.header(fwd.as_str(), s);
                }
            }
        }
        req = req.header(
            "x-forwarded-proto",
            if is_https { "https" } else { "http" },
        );

        if !body.is_empty() && method != Method::GET && method != Method::HEAD {
            req = req.body(body.clone());
        }

        match req.send().await {
            Ok(r) => {
                ssr_resp_opt = Some(r);
                break;
            }
            Err(e) if e.is_connect() && attempt < 39 => {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            }
            Err(_) => break,
        }
    }

    let Some(ssr_resp) = ssr_resp_opt else {
        return render_fallback_html();
    };

    let status = StatusCode::from_u16(ssr_resp.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();
    let mut is_html = false;

    for (name, value) in ssr_resp.headers() {
        let n = name.as_str();
        if matches!(
            n,
            "transfer-encoding" | "content-length" | "content-encoding" | "connection"
        ) {
            continue;
        }
        if n.eq_ignore_ascii_case("content-type") {
            if let Ok(ct) = value.to_str() {
                if ct.starts_with("text/html") {
                    is_html = true;
                }
            }
        }
        if let (Ok(hn), Ok(hv)) = (
            axum::http::HeaderName::from_bytes(name.as_str().as_bytes()),
            HeaderValue::from_bytes(value.as_bytes()),
        ) {
            out_headers.append(hn, hv);
        }
    }

    if is_html {
        let csp = security::build_spa_csp_with_nonce(is_https, &nonce);
        if let Ok(hv) = HeaderValue::from_str(&csp) {
            out_headers.insert(header::CONTENT_SECURITY_POLICY, hv);
        }
        out_headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
    }

    let stream_body = Body::from_stream(ssr_resp.bytes_stream());
    let mut resp = Response::new(stream_body);
    *resp.status_mut() = status;
    *resp.headers_mut() = out_headers;
    resp
}

async fn spa_or_api_fallback(
    State(state): State<Arc<AppState>>,
    method: Method,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("API endpoint not found: {}", path) })),
        )
            .into_response();
    }
    if path.starts_with("/assets/") {
        return (
            StatusCode::NOT_FOUND,
            Html("<!doctype html><html><body>Asset not found</body></html>"),
        )
            .into_response();
    }
    if path.starts_with("/auth/login") || path.starts_with("/login") {
        let q = Query::<packs_auth::ServerLoginPageQuery>::try_from_uri(&uri)
            .unwrap_or_else(|_| Query(Default::default()));
        return packs_auth::serve_bnet_login_page(State(state), headers, q)
            .await
            .into_response();
    }
    proxy_tanstack_ssr(State(state), method, uri, headers, body).await
}

async fn serve_web_asset(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(rel): AxumPath<String>,
) -> Response {
    let clean_rel = rel.trim_start_matches('/');
    if clean_rel.is_empty() || clean_rel.contains("..") || clean_rel.contains('\\') {
        return (
            StatusCode::BAD_REQUEST,
            Html("<!doctype html><html><body>Invalid path</body></html>"),
        )
            .into_response();
    }

    let cached = {
        let guard = state.asset_cache.read().unwrap();
        guard.get(clean_rel).cloned()
    };

    let asset = if let Some(hit) = cached {
        hit
    } else {
        let primary = state.web_dist_dir.join("client").join("assets").join(clean_rel);
        let fallback = state.web_dist_dir.join("assets").join(clean_rel);
        let bytes = match fs::read(&primary).or_else(|_| fs::read(&fallback)) {
            Ok(b) => b,
            Err(_) => {
                return (
                    StatusCode::NOT_FOUND,
                    Html("<!doctype html><html><body>Asset not found</body></html>"),
                )
                    .into_response();
            }
        };

        let mime = if clean_rel.ends_with(".js") || clean_rel.ends_with(".mjs") {
            "application/javascript; charset=utf-8"
        } else if clean_rel.ends_with(".css") {
            "text/css; charset=utf-8"
        } else if clean_rel.ends_with(".svg") {
            "image/svg+xml"
        } else if clean_rel.ends_with(".png") {
            "image/png"
        } else if clean_rel.ends_with(".jpg") || clean_rel.ends_with(".jpeg") {
            "image/jpeg"
        } else if clean_rel.ends_with(".webp") {
            "image/webp"
        } else if clean_rel.ends_with(".ico") {
            "image/x-icon"
        } else if clean_rel.ends_with(".woff2") {
            "font/woff2"
        } else if clean_rel.ends_with(".json") || clean_rel.ends_with(".map") {
            "application/json; charset=utf-8"
        } else if clean_rel.ends_with(".webmanifest") {
            "application/manifest+json; charset=utf-8"
        } else {
            "application/octet-stream"
        };

        let compressible = mime.starts_with("application/javascript")
            || mime.starts_with("text/css")
            || mime == "image/svg+xml"
            || mime.starts_with("application/json");
        let gzip = if compressible && bytes.len() > 128 {
            let mut enc = GzEncoder::new(Vec::new(), Compression::best());
            if enc.write_all(&bytes).is_ok() {
                enc.finish().ok().map(Bytes::from)
            } else {
                None
            }
        } else {
            None
        };

        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let digest = hasher.finalize();
        let etag = format!(
            "\"{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}\"",
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7]
        );

        let built = Arc::new(CachedWebAsset {
            mime,
            raw: Bytes::from(bytes),
            gzip,
            etag,
        });
        let mut w = state.asset_cache.write().unwrap();
        if w.len() < 512 {
            w.insert(clean_rel.to_string(), built.clone());
        }
        built
    };

    if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm.trim() == asset.etag {
            return (
                StatusCode::NOT_MODIFIED,
                [
                    (header::ETAG, asset.etag.clone()),
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable".to_string(),
                    ),
                ],
            )
                .into_response();
        }
    }

    let accepts_gzip = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.contains("gzip"))
        .unwrap_or(false);

    if accepts_gzip {
        if let Some(gz) = &asset.gzip {
            return (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, asset.mime.to_string()),
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=31536000, immutable".to_string(),
                    ),
                    (header::CONTENT_ENCODING, "gzip".to_string()),
                    (header::VARY, "Accept-Encoding".to_string()),
                    (header::ETAG, asset.etag.clone()),
                ],
                gz.clone(),
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, asset.mime.to_string()),
            (
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable".to_string(),
            ),
            (header::VARY, "Accept-Encoding".to_string()),
            (header::ETAG, asset.etag.clone()),
        ],
        asset.raw.clone(),
    )
        .into_response()
}

async fn proxy_tanstack_static_root(
    State(state): State<Arc<AppState>>,
    uri: Uri,
) -> Response {
    let fname = uri.path().trim_start_matches('/');
    if fname.is_empty() || fname.contains('/') || fname.contains("..") || fname.contains('\\') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let primary = state.web_dist_dir.join("client").join(fname);
    let fallback = state.web_dist_dir.join(fname);
    let public_fallback = std::path::PathBuf::from("../public").join(fname);
    let bytes = match fs::read(&primary)
        .or_else(|_| fs::read(&fallback))
        .or_else(|_| fs::read(&public_fallback))
    {
        Ok(b) => b,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let mime = if fname.ends_with(".ico") {
        "image/x-icon"
    } else if fname.ends_with(".png") {
        "image/png"
    } else if fname.ends_with(".svg") {
        "image/svg+xml"
    } else if fname.ends_with(".webmanifest") {
        "application/manifest+json; charset=utf-8"
    } else {
        "application/octet-stream"
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
        ],
        bytes,
    )
        .into_response()
}

const FALLBACK_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>LiteForge — World of Warcraft News, Codex, Market &amp; Logs</title>
  <style>
    body {
      margin: 0; min-height: 100vh; display: grid; place-items: center;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: #09090b; color: #f4f4f5;
    }
    .card {
      max-width: 480px; padding: 32px 28px; border-radius: 14px;
      background: #111115; border: 1px solid rgba(255,255,255,0.08); text-align: center;
    }
    h1 { margin: 0 0 8px; font-size: 20px; }
    p { margin: 0; color: #a1a1aa; font-size: 14px; line-height: 1.5; }
  </style>
</head>
<body>
  <div class="card">
    <h1>LiteForge</h1>
    <p>World of Warcraft News, Blue Tracker, Codex Database, Market &amp; Combat Logs.</p>
  </div>
</body>
</html>
"##;

#[tokio::main]
async fn main() {
    let bind_addr =
        std::env::var("LITEFORGE_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
    let data_dir = PathBuf::from(
        std::env::var("LITEFORGE_DATA_DIR").unwrap_or_else(|_| "./data".to_string()),
    );
    let db_path = data_dir.join("market.db");
    let codex_db_path = data_dir.join("codex.db");
    let backups_dir = data_dir.join("backups");
    let wtf_backups_dir = data_dir.join("wtf_backups");
    let codex_batches_dir = data_dir.join("codex_batches");
    let logs_dir = data_dir.join("logs");
    fs::create_dir_all(&backups_dir).expect("failed to create backups directory");
    fs::create_dir_all(&wtf_backups_dir).expect("failed to create wtf_backups directory");
    fs::create_dir_all(&codex_batches_dir).expect("failed to create codex_batches directory");
    fs::create_dir_all(&logs_dir).expect("failed to create logs directory");

    let web_dist_dir = PathBuf::from(
        std::env::var("LITEFORGE_WEB_DIST").unwrap_or_else(|_| "../dist-web".to_string()),
    );
    let ssr_port: u16 = std::env::var("LITEFORGE_SSR_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3001);
    let ssr_origin = std::env::var("LITEFORGE_SSR_ORIGIN")
        .unwrap_or_else(|_| format!("http://127.0.0.1:{}", ssr_port));

    let mut conn = init_db(&db_path).expect("failed to initialize SQLite market cache");
    let codex_conn = codex_db::init_codex_db(&codex_db_path, Some(&mut conn))
        .expect("failed to initialize persistent SQLite Codex storage");
    let db_readers = db_pool::SqliteReadPool::open(&db_path, 3, 4000);
    let codex_readers = db_pool::SqliteReadPool::open(&codex_db_path, 4, 4000);
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("LiteForgeServer/0.37")
        .build()
        .expect("failed to build HTTP client");
    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        codex_db: Mutex::new(codex_conn),
        db_readers,
        codex_readers,
        backups_dir,
        wtf_backups_dir,
        codex_batches_dir,
        logs_dir,
        web_dist_dir: web_dist_dir.clone(),
        ssr_origin,
        asset_cache: RwLock::new(HashMap::new()),
        http,
    });

    news::spawn_background_news_poller(state.clone());
    wago_sync::spawn_background_wago_poller(state.clone());
    codex_db::spawn_market_codex_bridge_worker(state.clone());
    armory::spawn_bnet_forever_backfill(state.clone());
    pg::spawn_pg_connector(state.clone());
    object_store::spawn_sync_data_dir_to_tigris(state.http.clone(), data_dir.clone());

    let cors = security::build_cors_layer();
    let security_state = security::SecurityState::default();
    let compression = CompressionLayer::new().br(true).gzip(true);

    let app = Router::new()
        .route("/robots.txt", get(seo::get_robots_txt))
        .route("/sitemap.xml", get(seo::get_sitemap_xml))
        .route("/llms.txt", get(seo::get_llms_txt))
        .route("/favicon.ico", get(proxy_tanstack_static_root))
        .route("/favicon-32x32.png", get(proxy_tanstack_static_root))
        .route("/favicon-64x64.png", get(proxy_tanstack_static_root))
        .route("/apple-touch-icon.png", get(proxy_tanstack_static_root))
        .route("/icon.png", get(proxy_tanstack_static_root))
        .route("/site.webmanifest", get(proxy_tanstack_static_root))
        .route("/", get(proxy_tanstack_ssr))
        .route("/news", get(proxy_tanstack_ssr))
        .route("/news/{*path}", get(proxy_tanstack_ssr))
        .route("/guilds", get(proxy_tanstack_ssr))
        .route("/addons", get(proxy_tanstack_ssr))
        .route("/addons/{*path}", get(proxy_tanstack_ssr))
        .route("/app", get(proxy_tanstack_ssr))
        .route("/assets/{*path}", get(serve_web_asset))
        .route("/_serverFn", any(proxy_tanstack_ssr))
        .route("/_serverFn/{*path}", any(proxy_tanstack_ssr))
        .route("/forever", get(proxy_tanstack_ssr))
        .route("/forever/{*path}", get(proxy_tanstack_ssr))
        .route("/classic", get(proxy_tanstack_ssr))
        .route("/classic/{*path}", get(proxy_tanstack_ssr))
        .route("/classic-era", get(proxy_tanstack_ssr))
        .route("/classic-era/{*path}", get(proxy_tanstack_ssr))
        .route("/tbc", get(proxy_tanstack_ssr))
        .route("/tbc/{*path}", get(proxy_tanstack_ssr))
        .route("/mop", get(proxy_tanstack_ssr))
        .route("/mop/{*path}", get(proxy_tanstack_ssr))
        .route("/retail", get(proxy_tanstack_ssr))
        .route("/retail/{*path}", get(proxy_tanstack_ssr))
        .route("/db", get(proxy_tanstack_ssr))
        .route("/db/{*path}", get(proxy_tanstack_ssr))
        .route("/codex", get(proxy_tanstack_ssr))
        .route("/codex/{*path}", get(proxy_tanstack_ssr))
        .route("/armory", get(proxy_tanstack_ssr))
        .route("/armory/{*path}", get(proxy_tanstack_ssr))
        .route("/logs", get(proxy_tanstack_ssr))
        .route("/logs/{*path}", get(proxy_tanstack_ssr))
        .route("/market", get(proxy_tanstack_ssr))
        .route("/market/{*path}", get(proxy_tanstack_ssr))
        .route("/guides", get(proxy_tanstack_ssr))
        .route("/guides/{*path}", get(proxy_tanstack_ssr))
        .route("/maps", get(proxy_tanstack_ssr))
        .route("/maps/{*path}", get(proxy_tanstack_ssr))
        .route("/packs", get(proxy_tanstack_ssr))
        .route("/packs/{*path}", get(proxy_tanstack_ssr))
        .route("/health", get(health))
        .route("/api/v1/og/card.png", get(og_card::get_generic_og_card))
        .route(
            "/api/v1/config/raid-planner",
            get(game_config::get_raid_planner_config),
        )
        .route(
            "/api/v1/config/codex",
            get(game_config::get_codex_config),
        )
        .route(
            "/api/v1/config/guides",
            get(game_config::get_guides_config),
        )
        .route(
            "/api/v1/config/talents",
            get(game_config::get_talents_config),
        )
        .route(
            "/api/v1/og/codex/{flavor}/{kind}/{id_png}",
            get(og_card::get_codex_og_card),
        )
        .route(
            "/api/v1/og/guild/{flavor}/{slug_png}",
            get(og_card::get_guild_og_card),
        )
        .route(
            "/api/v1/og/character/{flavor}/{realm}/{name_png}",
            get(og_card::get_character_og_card),
        )
        .route("/api/v1/news", get(news::list_news_posts))
        .route("/api/v1/news/{id_or_slug}", get(news::get_news_post_detail))
        .route("/api/v1/addons/catalog", get(addon_catalog::search_addon_catalog))
        // CurseForge-compatible self-hosted addon mirror + hybrid FTS5/vector search + compacted blob downloads
        .route("/api/v1/cf/mods/search", get(addon_mirror::cf_compat_search))
        .route(
            "/api/v1/cf/mods",
            post(addon_mirror::cf_compat_get_mods_batch),
        )
        .route(
            "/api/v1/cf/mods/{mod_id}",
            get(addon_mirror::cf_compat_get_mod),
        )
        .route(
            "/api/v1/cf/mods/{mod_id}/project",
            get(addon_mirror::cf_compat_get_project_page),
        )
        .route(
            "/api/v1/cf/fingerprints/{game_id}",
            post(addon_mirror::cf_compat_match_fingerprints),
        )
        .route(
            "/api/v1/cf/mods/{mod_id}/files/{file_id}/download",
            get(addon_mirror::cf_compat_download_blob),
        )
        .route(
            "/api/v1/upload",
            post(upload_scan).layer(DefaultBodyLimit::max(security::BATCH_INGEST_BODY_LIMIT)),
        )
        .route("/api/v1/market", get(get_realm_market))
        .route("/api/v1/candles", get(get_batch_candles))
        .route("/api/v1/item/{item_id}/candles", get(get_single_item_candles))
        .route("/api/v1/realms", get(list_realms))
        .route("/api/v1/db/stats", get(codex_db::get_codex_stats))
        .route("/api/v1/db/factions", get(codex_db::list_codex_factions))
        .route("/api/v1/db/guides-for", get(guides::guides_for_entity))
        .route(
            "/api/v1/guides",
            get(guides::list_guides).post(guides::create_guide),
        )
        .route("/api/v1/guides/pending", get(guides::list_pending_guides))
        .route(
            "/api/v1/guides/{slug}",
            get(guides::get_guide)
                .put(guides::update_guide)
                .delete(guides::delete_guide),
        )
        .route(
            "/api/v1/guides/{slug}/review",
            post(guides::review_guide),
        )
        .route(
            "/api/v1/guilds/recruitment",
            get(guild_ops::list_recruitment_posts),
        )
        .route(
            "/api/v1/guilds/{id}/recruitment",
            get(guild_ops::get_guild_recruitment).put(guild_ops::upsert_guild_recruitment),
        )
        .route(
            "/api/v1/guilds/{id}/applications",
            get(guild_ops::list_guild_applications).post(guild_ops::create_guild_application),
        )
        .route(
            "/api/v1/guilds/{id}/applications/{app_id}/decide",
            post(guild_ops::decide_guild_application),
        )
        .route(
            "/api/v1/guilds/{id}/wishlist",
            get(guild_ops::get_guild_wishlist)
                .post(guild_ops::upsert_guild_wishlist)
                .delete(guild_ops::delete_guild_wishlist),
        )
        .route(
            "/api/v1/guilds/{id}/loot-awards",
            post(guild_ops::create_guild_loot_award),
        )
        .route(
            "/api/v1/lfg",
            get(guild_progress::list_lfg_posts)
                .post(guild_progress::upsert_lfg_post)
                .delete(guild_progress::delete_lfg_post),
        )
        .route(
            "/api/v1/armory/character/{realm}/{name}/kills",
            get(guild_progress::get_character_boss_kills),
        )
        .route(
            "/api/v1/guilds/live-progress",
            get(guild_progress::get_live_raid_progress),
        )
        .route(
            "/api/v1/companion/tooltip-snapshot",
            get(guild_progress::get_tooltip_snapshot),
        )
        .route(
            "/api/v1/guilds/{id}/ledger",
            get(guild_ops::get_guild_ledger),
        )
        .route(
            "/api/v1/guilds/{id}/attendance",
            axum::routing::put(guild_ops::upsert_guild_attendance),
        )
        .route(
            "/api/v1/guilds/{id}/webhook",
            get(guild_ops::get_guild_webhook).put(guild_ops::upsert_guild_webhook),
        )
        .route(
            "/api/v1/guilds/{id}/webhook/test",
            post(guild_ops::test_guild_webhook),
        )
        .route(
            "/api/v1/og/raid-recap/{code}",
            get(guild_ops::get_raid_recap_png),
        )
        .route(
            "/api/v1/auth/discord/status",
            get(guild_raids::get_discord_link_status),
        )
        .route(
            "/api/v1/auth/discord/start",
            get(guild_raids::start_discord_link),
        )
        .route(
            "/api/v1/auth/discord/callback",
            get(guild_raids::discord_link_callback),
        )
        .route(
            "/api/v1/auth/discord",
            delete(guild_raids::unlink_discord),
        )
        .route(
            "/api/v1/discord/app-info",
            get(discord_app::get_discord_app_info),
        )
        .route(
            "/api/v1/discord/interactions",
            post(discord_app::handle_discord_interaction),
        )
        .route(
            "/api/v1/guilds/{id}/teams",
            get(guild_raids::list_guild_teams).post(guild_raids::create_guild_team),
        )
        .route(
            "/api/v1/guilds/{id}/teams/{team_id}",
            delete(guild_raids::delete_guild_team),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events",
            get(guild_raids::list_guild_raid_events).post(guild_raids::create_guild_raid_event),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events/{event_id}/signups",
            post(guild_raids::upsert_raid_signup),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events/{event_id}/signups/{signup_id}",
            delete(guild_raids::delete_raid_signup),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events/{event_id}/assignments",
            get(guild_raids::list_raid_assignments).post(guild_raids::create_raid_assignment),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events/{event_id}/assignments/{assign_id}",
            delete(guild_raids::delete_raid_assignment),
        )
        .route(
            "/api/v1/guilds/{id}/raid-events/{event_id}/report-link",
            axum::routing::put(guild_raids::link_raid_event_report),
        )
        .route("/api/v1/raids/public", get(guild_raids::list_public_raids))
        .route("/api/v1/db/zones", get(codex_db::list_codex_zones))
        .route("/api/v1/db/areas", get(codex_areas::list_codex_areas))
        .route(
            "/api/v1/db/raid-instances",
            get(codex_db::list_codex_raid_instances),
        )
        // Internal status endpoints removed from public router; inspect via WireGuard / CLI.
        .route("/api/v1/db/zone", get(codex_db::get_codex_zone_overview))
        .route("/api/v1/db/search", get(codex_db::search_codex))
        .route(
            "/api/v1/db/missing-market-items",
            get(codex_db::list_missing_market_items),
        )
        .route("/api/v1/db/items/brief", get(codex_db::get_codex_items_brief))
        .route("/api/v1/db/icon/{spec}", get(media::get_codex_icon))
        .route("/api/v1/db/zone-map", get(media::get_codex_zone_map))
        .route(
            "/api/v1/db/zone-map/floors",
            get(media::get_codex_zone_map_floors),
        )
        .route(
            "/api/v1/db/zone-map/pins",
            get(media::get_codex_zone_map_pins),
        )
        .route("/api/v1/db/item/{item_id}", get(codex_db::get_codex_item))
        .route("/api/v1/db/quest/{quest_id}", get(codex_db::get_codex_quest))
        .route("/api/v1/db/npc/{npc_id}", get(codex_db::get_codex_npc))
        .route("/api/v1/db/object/{object_id}", get(codex_db::get_codex_object))
        .route("/api/v1/db/spell/{spell_id}", get(codex_db::get_codex_spell))
        .route("/api/v1/db/area/{area_id}", get(pg_codex::get_codex_area_detail))
        .route("/api/v1/db/spawns/{kind}/{id}", get(pg_codex::get_codex_entity_spawns))
        .route("/api/v1/db/edges/{kind}/{id}", get(pg_codex::get_codex_edges))
        .route(
            "/api/v1/db/comments",
            get(codex_db::list_codex_comments).post(codex_db::post_codex_comment),
        )
        .route(
            "/api/v1/db/comments/{comment_id}",
            delete(codex_db::delete_codex_comment),
        )
        .route(
            "/api/v1/db/comments/{comment_id}/edit",
            post(codex_db::edit_codex_comment),
        )
        .route(
            "/api/v1/db/comments/{comment_id}/vote",
            post(codex_db::vote_codex_comment),
        )
        .route(
            "/api/v1/db/ingest",
            post(codex_db::ingest_codex_batch)
                .layer(DefaultBodyLimit::max(security::BATCH_INGEST_BODY_LIMIT)),
        )
        .route(
            "/api/v1/logs/upload",
            post(logs_server::upload_parsed_log)
                .layer(DefaultBodyLimit::max(security::RAW_LOG_UPLOAD_BODY_LIMIT)),
        )
        .route(
            "/api/v1/logs/upload-raw",
            post(logs_server::upload_raw_combat_log)
                .layer(DefaultBodyLimit::max(security::RAW_LOG_UPLOAD_BODY_LIMIT)),
        )
        .route("/api/v1/logs/reports", get(logs_server::list_log_reports))
        .route(
            "/api/v1/logs/reports/{code}",
            get(logs_server::get_log_report_overview).delete(logs_server::delete_log_report),
        )
        .route(
            "/api/v1/logs/reports/{code}/visibility",
            post(logs_server::update_log_report_visibility),
        )
        .route(
            "/api/v1/logs/reports/{code}/fights/{fight_id}",
            get(logs_server::get_log_fight_detail),
        )
        .route(
            "/api/v1/logs/reports/{code}/events",
            get(logs_server::get_log_raw_events),
        )
        .route(
            "/api/v1/logs/reports/{code}/raw",
            get(logs_server::download_raw_combat_log),
        )
        .route("/api/v1/logs/rankings", get(logs_server::get_log_rankings))
        .route("/api/v1/logs/speedruns", get(logs_server::get_log_speedruns))
        .route("/api/v1/logs/character", get(logs_server::get_character_logs_profile))
        .route("/auth/login", get(packs_auth::serve_bnet_login_page))
        .route("/login", get(packs_auth::serve_bnet_login_page))
        .route("/api/v1/auth/config", get(packs_auth::get_auth_config))
        .route("/api/v1/auth/bnet/authorize", get(packs_auth::authorize_bnet_redirect))
        .route("/api/v1/auth/bnet/start", post(packs_auth::start_bnet_oauth))
        .route("/api/v1/auth/bnet/callback", get(packs_auth::bnet_oauth_callback))
        .route("/api/v1/auth/bnet/poll", get(packs_auth::poll_bnet_oauth))
        .route("/api/v1/auth/exchange", post(packs_auth::exchange_auth_code))
        .route("/api/v1/auth/web-handoff", post(packs_auth::create_web_handoff_code))
        .route("/api/v1/auth/me", get(packs_auth::get_auth_me))
        .route("/api/v1/auth/logout", post(packs_auth::logout_auth))
        .route(
            "/api/v1/packs",
            get(packs_auth::list_community_packs).post(packs_auth::publish_community_pack),
        )
        .route(
            "/api/v1/packs/{pack_id}",
            get(packs_auth::get_community_pack).delete(packs_auth::delete_community_pack),
        )
        .route(
            "/api/v1/guilds",
            get(packs_auth::list_guilds).post(packs_auth::create_guild),
        )
        .route(
            "/api/v1/groups",
            get(packs_auth::list_groups).post(packs_auth::create_group),
        )
        .route("/api/v1/guilds/join", post(packs_auth::join_guild))
        .route("/api/v1/guilds/rankings", get(packs_auth::get_guild_rankings))
        .route("/api/v1/guilds/{slug}/hub", get(packs_auth::get_guild_hub))
        .route(
            "/api/v1/guilds/{guild_id}/rotate-invite",
            post(packs_auth::rotate_guild_invite),
        )
        .route("/api/v1/guilds/{guild_id}", delete(packs_auth::leave_guild))
        .route(
            "/api/v1/armory/my-characters",
            get(armory::get_my_armory_characters),
        )
        .route(
            "/api/v1/armory/character/{realm}/{name}/parses",
            get(character_hub::get_character_parses),
        )
        .route(
            "/api/v1/armory/character/{realm}/{name}/loot",
            get(character_hub::get_character_loot_and_reserves),
        )
        .route(
            "/api/v1/strings",
            get(character_hub::list_ui_strings).post(character_hub::create_ui_string),
        )
        .route(
            "/api/v1/strings/{id}/copy",
            post(character_hub::record_ui_string_copy),
        )
        .route(
            "/api/v1/armory/sync-bnet",
            post(armory::trigger_bnet_character_sync),
        )
        .route(
            "/api/v1/armory/sync-companion",
            post(armory::sync_companion_characters)
                .layer(DefaultBodyLimit::max(security::BATCH_INGEST_BODY_LIMIT)),
        )
        .route(
            "/api/v1/armory/characters",
            get(armory::list_public_armory_characters),
        )
        .route(
            "/api/v1/armory/crafters",
            get(armory::list_crafters),
        )
        .route(
            "/api/v1/armory/character/{realm}/{name}",
            get(armory::get_public_armory_character),
        )
        .route(
            "/api/v1/armory/builds",
            get(armory::list_armory_builds).post(armory::save_armory_build),
        )
        .route(
            "/api/v1/armory/builds/{code}",
            get(armory::get_public_armory_build).delete(armory::delete_armory_build),
        )
        .route(
            "/api/v1/wtf-backups",
            get(wtf_backups::list_cloud_wtf_backups),
        )
        .route(
            "/api/v1/wtf-backups/upload",
            post(wtf_backups::upload_cloud_wtf_backup)
                .layer(DefaultBodyLimit::max(security::CLOUD_WTF_BACKUP_BODY_LIMIT)),
        )
        .route(
            "/api/v1/wtf-backups/{backup_id}/download",
            get(wtf_backups::download_cloud_wtf_backup),
        )
        .route(
            "/api/v1/wtf-backups/{backup_id}",
            delete(wtf_backups::delete_cloud_wtf_backup_handler),
        )
        .fallback(spa_or_api_fallback)
        .layer(DefaultBodyLimit::max(security::DEFAULT_JSON_BODY_LIMIT))
        .layer(RequestBodyLimitLayer::new(
            security::RAW_LOG_UPLOAD_BODY_LIMIT,
        ))
        .layer(middleware::from_fn(etag::etag_middleware))
        .layer(compression)
        .layer(middleware::from_fn_with_state(
            security_state,
            security::security_middleware,
        ))
        .layer(cors)
        .with_state(state);

    let addr: SocketAddr = bind_addr.parse().expect("invalid LITEFORGE_BIND address");
    println!(
        "LiteForge Market Server listening on {} (data dir: {})",
        addr,
        data_dir.display()
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    let local_api_port = listener.local_addr().map(|a| a.port()).unwrap_or(8080);
    let ssr_supervisor = spawn_supervised_ssr_worker(web_dist_dir, ssr_port, local_api_port);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server error");
    ssr_supervisor.abort();
    let _ = ssr_supervisor.await;
}

fn locate_ssr_runner_script() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("LITEFORGE_SSR_SCRIPT") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    for candidate in [
        "/app/ssr-server.mjs",
        "../scripts/ssr-server.mjs",
        "./scripts/ssr-server.mjs",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn spawn_supervised_ssr_worker(
    web_dist_dir: PathBuf,
    ssr_port: u16,
    local_api_port: u16,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let server_entry = web_dist_dir.join("server/server.js");
        if !server_entry.is_file() {
            eprintln!(
                "[LiteForge SSR] {} not found; running in API + fallback HTML mode",
                server_entry.display()
            );
            return;
        }
        let Some(runner_script) = locate_ssr_runner_script() else {
            eprintln!("[LiteForge SSR] ssr-server.mjs not found; running in API + fallback HTML mode");
            return;
        };

        let abs_dist = fs::canonicalize(&web_dist_dir).unwrap_or(web_dist_dir);
        let internal_api = format!("http://127.0.0.1:{}", local_api_port);

        loop {
            let mut cmd = tokio::process::Command::new("node");
            cmd.arg(&runner_script)
                .env("NODE_ENV", "production")
                .env("LITEFORGE_SSR_HOST", "127.0.0.1")
                .env("LITEFORGE_SSR_PORT", ssr_port.to_string())
                .env("LITEFORGE_WEB_DIST", &abs_dist)
                .env("LITEFORGE_INTERNAL_API", &internal_api)
                .kill_on_drop(true);

            match cmd.spawn() {
                Ok(mut child) => {
                    let status = child.wait().await;
                    eprintln!(
                        "[LiteForge SSR] Node SSR worker exited ({:?}); restarting in 250ms...",
                        status
                    );
                }
                Err(e) => {
                    eprintln!("[LiteForge SSR] Failed spawning Node SSR worker: {}", e);
                    return;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    })
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    println!("Shutting down LiteForge Market Server cleanly...");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_intraday_ohlc_candles_from_multiple_uploads() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE candles (
                flavor TEXT NOT NULL, region TEXT NOT NULL, ruleset TEXT NOT NULL,
                realm TEXT NOT NULL, item_id INTEGER NOT NULL, day TEXT NOT NULL,
                open_copper INTEGER NOT NULL, high_copper INTEGER NOT NULL,
                low_copper INTEGER NOT NULL, close_copper INTEGER NOT NULL,
                volume_qty INTEGER, sample_count INTEGER NOT NULL DEFAULT 1,
                first_seen_ts INTEGER NOT NULL, last_seen_ts INTEGER NOT NULL,
                PRIMARY KEY (flavor, region, ruleset, realm, item_id, day)
            );
            CREATE TABLE uploads_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                flavor TEXT NOT NULL, region TEXT NOT NULL, ruleset TEXT NOT NULL,
                realm TEXT NOT NULL, uploader TEXT NOT NULL DEFAULT 'anonymous',
                item_count INTEGER NOT NULL,
                backup_file TEXT NOT NULL, uploaded_at INTEGER NOT NULL
            );
            ",
        )
        .unwrap();

        let p1 = UploadPayload {
            flavor: "forever".into(),
            region: "us".into(),
            ruleset: "pvp".into(),
            realm: "Whitemane".into(),
            uploader: Some("jarrod".into()),
            scanned_at: Some(1_733_550_000), // morning
            items: vec![UploadItem {
                item_id: 12360,
                current_copper: 650_000,
                available_qty: Some(20),
                history: vec![(1800, 600_000, 700_000)],
            }],
        };
        let p2 = UploadPayload {
            flavor: "forever".into(),
            region: "us".into(),
            ruleset: "pvp".into(),
            realm: "Whitemane".into(),
            uploader: Some("jarrod".into()),
            scanned_at: Some(1_733_560_000), // midday spike
            items: vec![UploadItem {
                item_id: 12360,
                current_copper: 740_000,
                available_qty: Some(14),
                history: vec![],
            }],
        };
        let p3 = UploadPayload {
            flavor: "forever".into(),
            region: "us".into(),
            ruleset: "pvp".into(),
            realm: "Whitemane".into(),
            uploader: Some("jarrod".into()),
            scanned_at: Some(1_733_570_000), // evening dip
            items: vec![UploadItem {
                item_id: 12360,
                current_copper: 610_000,
                available_qty: Some(31),
                history: vec![],
            }],
        };

        upsert_payload(&mut conn, &p1, "b1.json.gz", 1_733_550_000).unwrap();
        upsert_payload(&mut conn, &p2, "b2.json.gz", 1_733_560_000).unwrap();
        upsert_payload(&mut conn, &p3, "b3.json.gz", 1_733_570_000).unwrap();

        let candles = query_item_candles(&conn, "forever", "us", "pvp", "Whitemane", 12360, 30);
        assert_eq!(candles.len(), 2); // 1 historical day + 1 intraday aggregated day
        let today = candles.last().unwrap();
        assert_eq!(today.open, 650_000);
        assert_eq!(today.high, 740_000);
        assert_eq!(today.low, 610_000);
        assert_eq!(today.close, 610_000);
        assert_eq!(today.samples, 3);
        assert_eq!(today.qty, Some(31));

        // Full realm historic market snapshot works even with mismatched ruleset ("default" vs "pvp") or empty realm
        let snap = query_realm_market(&conn, "forever", "us", "default", "", 30);
        assert_eq!(snap.realm, "Whitemane");
        assert_eq!(snap.ruleset, "pvp");
        assert_eq!(snap.items.len(), 1);
        assert_eq!(snap.items[0].id, 12360);
        assert_eq!(snap.items[0].c, 610_000);
        assert_eq!(snap.items[0].q, Some(31));
        assert_eq!(snap.items[0].candles.len(), 2);
    }

    #[test]
    fn converts_unix_timestamps_to_ymd() {
        assert_eq!(unix_secs_to_ymd(1_577_836_800), "2020-01-01");
        assert_eq!(unix_secs_to_ymd(1_733_529_600), "2024-12-07");
    }

    #[test]
    fn normalizes_and_migrates_forever_rulesets_vs_retail_servers() {
        assert_eq!(normalize_upload_ruleset("forever", "default", "PvP-Horde"), "pvp");
        assert_eq!(normalize_upload_ruleset("forever", "", "PvE"), "pve");
        assert_eq!(
            normalize_upload_ruleset("forever", "default", "Hardcore-Alliance"),
            "hardcore"
        );
        assert_eq!(normalize_upload_ruleset("retail", "pvp", "Area 52"), "default");
        assert_eq!(
            normalize_upload_ruleset("classic_anniversary", "pvp", "Nightslayer-Horde"),
            "default"
        );

        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE candles (
                flavor TEXT NOT NULL, region TEXT NOT NULL, ruleset TEXT NOT NULL,
                realm TEXT NOT NULL, item_id INTEGER NOT NULL, day TEXT NOT NULL,
                open_copper INTEGER NOT NULL, high_copper INTEGER NOT NULL,
                low_copper INTEGER NOT NULL, close_copper INTEGER NOT NULL,
                volume_qty INTEGER, sample_count INTEGER NOT NULL DEFAULT 1,
                first_seen_ts INTEGER NOT NULL, last_seen_ts INTEGER NOT NULL,
                PRIMARY KEY (flavor, region, ruleset, realm, item_id, day)
            );
            CREATE TABLE uploads_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                flavor TEXT NOT NULL, region TEXT NOT NULL, ruleset TEXT NOT NULL,
                realm TEXT NOT NULL, uploader TEXT NOT NULL DEFAULT 'anonymous',
                item_count INTEGER NOT NULL,
                backup_file TEXT NOT NULL, uploaded_at INTEGER NOT NULL
            );
            INSERT INTO candles VALUES ('forever','us','default','PvP-Horde',12360,'2026-12-18',600000,650000,590000,640000,15,2,1797600000,1797610000);
            INSERT INTO uploads_log (flavor, region, ruleset, realm, uploader, item_count, backup_file, uploaded_at)
                VALUES ('forever','us','default','PvP-Horde','Kaizoku#11304',7661,'b.json.gz',1797685485);
            ",
        )
        .unwrap();

        migrate_legacy_forever_rulesets(&mut conn);

        let migrated_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM candles WHERE flavor='forever' AND ruleset='pvp' AND realm='PvP-Horde'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let legacy_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM candles WHERE flavor='forever' AND ruleset='default'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let log_ruleset: String = conn
            .query_row("SELECT ruleset FROM uploads_log WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(migrated_count, 1);
        assert_eq!(legacy_count, 0);
        assert_eq!(log_ruleset, "pvp");
    }

    #[tokio::test]
    async fn rejects_all_uploads_without_bnet_authentication() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "lf_auth_gate_test_{}_{}",
            std::process::id(),
            now_secs()
        ));
        let backups_dir = tmp_dir.join("backups");
        let wtf_backups_dir = tmp_dir.join("wtf_backups");
        let codex_batches_dir = tmp_dir.join("codex_batches");
        let logs_dir = tmp_dir.join("logs");
        fs::create_dir_all(&backups_dir).unwrap();
        fs::create_dir_all(&wtf_backups_dir).unwrap();
        fs::create_dir_all(&codex_batches_dir).unwrap();
        fs::create_dir_all(&logs_dir).unwrap();

        let db = init_db(&tmp_dir.join("market.db")).unwrap();
        let cdb = codex_db::init_codex_db(&tmp_dir.join("codex.db"), None).unwrap();

        let state = Arc::new(AppState {
            db: Mutex::new(db),
            codex_db: Mutex::new(cdb),
            db_readers: db_pool::SqliteReadPool::empty(),
            codex_readers: db_pool::SqliteReadPool::empty(),
            backups_dir: backups_dir.clone(),
            wtf_backups_dir: wtf_backups_dir.clone(),
            codex_batches_dir: codex_batches_dir.clone(),
            logs_dir: logs_dir.clone(),
            web_dist_dir: tmp_dir.join("web"),
            ssr_origin: "http://127.0.0.1:3001".to_string(),
            asset_cache: RwLock::new(HashMap::new()),
            http: reqwest::Client::new(),
        });

        let empty_headers = HeaderMap::new();

        let market_resp = upload_scan(
            State(state.clone()),
            empty_headers.clone(),
            Bytes::from_static(br#"{"flavor":"forever","realm":"PvP-Horde","items":[{"itemId":12360,"currentCopper":600000}]}"#),
        )
        .await
        .into_response();
        assert_eq!(market_resp.status(), StatusCode::UNAUTHORIZED);

        let codex_resp = codex_db::ingest_codex_batch(
            State(state.clone()),
            empty_headers.clone(),
            Bytes::from_static(br#"{"flavor":"forever","items":[{"id":19019,"name":"Thunderfury"}],"quests":[],"npcs":[]}"#),
        )
        .await
        .into_response();
        assert_eq!(codex_resp.status(), StatusCode::UNAUTHORIZED);

        let parsed_log_resp = logs_server::upload_parsed_log(
            State(state.clone()),
            empty_headers.clone(),
            Query(logs_server::ParsedLogUploadQuery::default()),
            Bytes::from_static(br#"{"title":"Raid","flavor":"forever","realm":"PvP-Horde","fights":[]}"#),
        )
        .await
        .into_response();
        assert_eq!(parsed_log_resp.status(), StatusCode::UNAUTHORIZED);

        let raw_log_resp = logs_server::upload_raw_combat_log(
            State(state.clone()),
            empty_headers.clone(),
            Query(logs_server::RawLogUploadQuery {
                flavor: "forever".to_string(),
                realm: "PvP-Horde".to_string(),
                title: Some("Raid".to_string()),
                visibility: None,
                guild_id: None,
                report_code: None,
                auto_merge: None,
            }),
            Bytes::from_static(b"12/19 20:00:00.000  ENCOUNTER_START,1084,\"Onyxia\",9,40\n"),
        )
        .await
        .into_response();
        assert_eq!(raw_log_resp.status(), StatusCode::UNAUTHORIZED);

        let wtf_resp = wtf_backups::upload_cloud_wtf_backup(
            State(state.clone()),
            empty_headers,
            Query(wtf_backups::UploadCloudBackupQuery {
                flavor: "forever".to_string(),
                flavor_dir: "_forever_".to_string(),
                client_name: "WoW Forever".to_string(),
                label: "snapshot".to_string(),
                original_ts: Some(1_797_700_000),
                machine_name: "MacBook Pro".to_string(),
                machine_os: "macOS".to_string(),
                machine_arch: "aarch64".to_string(),
                machine_id: "mac_1".to_string(),
                app_version: "0.44.0".to_string(),
            }),
            Bytes::from_static(b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00test"),
        )
        .await
        .into_response();
        assert_eq!(wtf_resp.status(), StatusCode::UNAUTHORIZED);

        // Verify zero archive/report files were written to disk before auth rejection
        assert_eq!(fs::read_dir(&backups_dir).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&wtf_backups_dir).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&codex_batches_dir).unwrap().count(), 0);
        assert_eq!(fs::read_dir(&logs_dir).unwrap().count(), 0);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
