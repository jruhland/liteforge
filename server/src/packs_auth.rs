use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect},
    Json,
};
use base64::Engine;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::Arc;

use crate::{now_secs, sanitize_part, AppState};

const SESSION_TTL_SECS: u64 = 90 * 86_400; // 90 days
const OAUTH_PENDING_TTL_SECS: u64 = 600;   // 10 minutes
const EXCHANGE_CODE_TTL_SECS: u64 = 120;   // 2 minutes single-use app callback code
const SESSION_COOKIE_NAME: &str = "lf_session";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: i64,
    pub bnet_sub: String,
    pub battletag: String,
    pub created_at: i64,
    #[serde(default)]
    pub has_wow_profile_scope: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfigResponse {
    pub bnet_configured: bool,
    pub login_url: String,
    pub callback_url: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerLoginPageQuery {
    #[serde(default, alias = "app_callback")]
    pub app_callback: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default, alias = "return_to", alias = "next")]
    pub return_to: Option<String>,
    #[serde(default)]
    pub force: Option<String>,
}

impl ServerLoginPageQuery {
    pub fn force_reauth(&self) -> bool {
        matches!(
            self.force.as_deref().map(str::trim).map(str::to_ascii_lowercase).as_deref(),
            Some("1" | "true" | "yes")
        )
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartBnetOAuthRequest {
    #[serde(default, alias = "app_callback")]
    pub app_callback: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeAuthCodeRequest {
    pub code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeAuthCodeResponse {
    pub token: String,
    pub user: AuthUser,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartBnetOAuthResponse {
    pub authorize_url: String,
    pub poll_token: String,
    pub callback_url: String,
    pub expires_in: u64,
}

#[derive(Debug, Deserialize)]
pub struct BnetCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BnetPollQuery {
    pub poll_token: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BnetPollResponse {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<AuthUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildSummary {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub realm: String,
    #[serde(default)]
    pub ruleset: String,
    pub flavor: String,
    pub faction: String,
    #[serde(default = "default_group_kind")]
    pub kind: String,
    #[serde(default = "default_group_source")]
    pub source: String,
    #[serde(default = "default_group_visibility")]
    pub visibility: String,
    pub role: String,
    pub member_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    pub created_at: i64,
}

fn default_group_kind() -> String {
    "guild".to_string()
}

fn default_group_source() -> String {
    "manual".to_string()
}

fn default_group_visibility() -> String {
    "public".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGuildRequest {
    pub name: String,
    pub realm: String,
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default = "default_faction")]
    pub faction: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinGuildRequest {
    pub invite_code: String,
}

fn default_forever_flavor() -> String {
    "forever".to_string()
}

fn default_public_visibility() -> String {
    "public".to_string()
}

pub fn normalize_visibility(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("private") => "private",
        Some("guild") => "guild",
        _ => "public",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackSummary {
    pub id: String,
    pub kind: String,
    pub slug: String,
    pub author_user_id: i64,
    pub author_name: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub flavor: String,
    pub faction: String,
    pub version: String,
    pub tags: Vec<String>,
    pub item_count: i64,
    pub downloads: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub is_owner: bool,
    #[serde(default = "default_public_visibility")]
    pub visibility: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackListResponse {
    pub total: i64,
    pub packs: Vec<CommunityPackSummary>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityPackDetail {
    pub pack: CommunityPackSummary,
    pub payload: Value,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListPacksQuery {
    pub kind: Option<String>,
    pub flavor: Option<String>,
    pub faction: Option<String>,
    pub q: Option<String>,
    pub mine: Option<bool>,
    pub scope: Option<String>,
    pub guild_id: Option<i64>,
    pub sort: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Deserialize, Default)]
pub struct GetPackQuery {
    pub preview: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishPackRequest {
    pub id: Option<String>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub description: String,
    pub flavor: String,
    #[serde(default = "default_faction")]
    pub faction: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub guild_id: Option<i64>,
    pub payload: Value,
}

fn default_faction() -> String {
    "all".to_string()
}

fn default_version() -> String {
    "1.0.0".to_string()
}

pub fn init_auth_and_packs_tables(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS users (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            bnet_sub      TEXT NOT NULL UNIQUE,
            battletag     TEXT NOT NULL,
            created_at    INTEGER NOT NULL,
            last_login_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS sessions (
            token_hash    TEXT PRIMARY KEY,
            user_id       INTEGER NOT NULL,
            created_at    INTEGER NOT NULL,
            expires_at    INTEGER NOT NULL,
            FOREIGN KEY (user_id) REFERENCES users(id)
        );

        CREATE INDEX IF NOT EXISTS idx_sessions_user ON sessions (user_id);

        CREATE TABLE IF NOT EXISTS oauth_pending (
            state                TEXT PRIMARY KEY,
            poll_hash            TEXT NOT NULL UNIQUE,
            redirect_uri         TEXT NOT NULL,
            bnet_region          TEXT NOT NULL DEFAULT 'us',
            app_callback         TEXT,
            app_state            TEXT,
            return_to            TEXT,
            issued_token         TEXT,
            error_msg            TEXT,
            created_at           INTEGER NOT NULL,
            expires_at           INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS oauth_exchange_codes (
            code_hash    TEXT PRIMARY KEY,
            session_tok  TEXT NOT NULL,
            created_at   INTEGER NOT NULL,
            expires_at   INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS community_packs (
            id              TEXT PRIMARY KEY,
            kind            TEXT NOT NULL,
            slug            TEXT NOT NULL,
            author_user_id  INTEGER NOT NULL,
            author_name     TEXT NOT NULL,
            name            TEXT NOT NULL,
            tagline         TEXT NOT NULL,
            description     TEXT NOT NULL DEFAULT '',
            flavor          TEXT NOT NULL,
            faction         TEXT NOT NULL DEFAULT 'all',
            version         TEXT NOT NULL DEFAULT '1.0.0',
            tags            TEXT NOT NULL DEFAULT '',
            item_count      INTEGER NOT NULL DEFAULT 0,
            downloads       INTEGER NOT NULL DEFAULT 0,
            payload_gz      BLOB NOT NULL,
            created_at      INTEGER NOT NULL,
            updated_at      INTEGER NOT NULL,
            UNIQUE(author_user_id, kind, slug)
        );

        CREATE INDEX IF NOT EXISTS idx_community_packs_lookup
            ON community_packs (kind, flavor, downloads DESC, updated_at DESC);

        CREATE TABLE IF NOT EXISTS guilds (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            name          TEXT NOT NULL,
            slug          TEXT NOT NULL,
            realm         TEXT NOT NULL,
            ruleset       TEXT NOT NULL DEFAULT 'default',
            flavor        TEXT NOT NULL DEFAULT 'forever',
            faction       TEXT NOT NULL DEFAULT 'all',
            owner_user_id INTEGER NOT NULL,
            invite_code   TEXT NOT NULL UNIQUE,
            created_at    INTEGER NOT NULL,
            UNIQUE(flavor, slug)
        );

        CREATE TABLE IF NOT EXISTS guild_members (
            guild_id   INTEGER NOT NULL,
            user_id    INTEGER NOT NULL,
            role       TEXT NOT NULL DEFAULT 'member',
            joined_at  INTEGER NOT NULL,
            PRIMARY KEY (guild_id, user_id)
        );
        CREATE INDEX IF NOT EXISTS idx_guild_members_user ON guild_members (user_id);
        ",
    )?;
    // Safe migrations for existing SQLite DBs on Fly.io volume
    let _ = conn.execute("ALTER TABLE oauth_pending ADD COLUMN app_callback TEXT", []);
    let _ = conn.execute("ALTER TABLE oauth_pending ADD COLUMN app_state TEXT", []);
    let _ = conn.execute(
        "ALTER TABLE guilds ADD COLUMN ruleset TEXT NOT NULL DEFAULT 'default'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE guilds ADD COLUMN kind TEXT NOT NULL DEFAULT 'guild'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE guilds ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE guilds ADD COLUMN visibility TEXT NOT NULL DEFAULT 'public'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE guild_members ADD COLUMN auto_joined INTEGER NOT NULL DEFAULT 0",
        [],
    );
    // Backfill Forever guild rulesets from overloaded `realm` column using canonical GameScope rules
    let mut legacy_forever: Vec<(i64, String)> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT id, realm FROM guilds WHERE flavor = 'forever' AND (ruleset = '' OR ruleset = 'default')",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) {
            legacy_forever.extend(rows.flatten());
        }
    }
    for (gid, rlm) in legacy_forever {
        let rs = crate::game_scope::normalize_ruleset("forever", "", &rlm);
        let _ = conn.execute(
            "UPDATE guilds SET ruleset = ?1 WHERE id = ?2",
            params![rs, gid],
        );
    }
    let _ = conn.execute("ALTER TABLE oauth_pending ADD COLUMN return_to TEXT", []);
    let _ = conn.execute(
        "ALTER TABLE community_packs ADD COLUMN visibility TEXT NOT NULL DEFAULT 'public'",
        [],
    );
    let _ = conn.execute("ALTER TABLE community_packs ADD COLUMN guild_id INTEGER", []);
    let _ = conn.execute("ALTER TABLE users ADD COLUMN bnet_access_token TEXT", []);
    let _ = conn.execute(
        "ALTER TABLE users ADD COLUMN bnet_token_expires_at INTEGER NOT NULL DEFAULT 0",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE users ADD COLUMN bnet_token_scope TEXT NOT NULL DEFAULT ''",
        [],
    );
    Ok(())
}

pub fn random_hex(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    getrandom::getrandom(&mut buf).expect("OS CSPRNG unavailable");
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub(crate) fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "pack".to_string()
    } else {
        trimmed
    }
}

pub(crate) fn server_bnet_credentials() -> Option<(String, String)> {
    let cid = std::env::var("LITEFORGE_BNET_CLIENT_ID")
        .or_else(|_| std::env::var("BNET_CLIENT_ID"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    let secret = std::env::var("LITEFORGE_BNET_CLIENT_SECRET")
        .or_else(|_| std::env::var("BNET_CLIENT_SECRET"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())?;
    Some((cid, secret))
}

fn resolve_public_base_url(headers: &HeaderMap) -> String {
    crate::security::resolve_secure_public_base_url(headers)
}

const BNET_OAUTH_BASE: &str = "https://oauth.battle.net";

/// Strict allowlist for Desktop App callback URLs so our server never acts as an open redirector:
/// - `liteforge://auth/callback` (custom desktop URI scheme)
/// - `http://127.0.0.1:<port>/...` (RFC 8252 native desktop loopback callback)
/// - `http://localhost:<port>/...`
pub fn validate_app_callback_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 256 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let low = s.to_ascii_lowercase();
    if low == "liteforge://auth/callback"
        || low.starts_with("liteforge://auth/callback?")
        || low == "liteforge://callback"
    {
        return Some(s.to_string());
    }
    for prefix in ["http://127.0.0.1:", "http://localhost:"] {
        if let Some(rest) = low.strip_prefix(prefix) {
            let slash_idx = rest.find('/').unwrap_or(rest.len());
            let port_str = &rest[..slash_idx];
            if let Ok(port) = port_str.parse::<u16>() {
                if port > 0 {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

fn validate_web_return_to(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return "/".to_string();
    };
    if s.starts_with('/') && !s.starts_with("//") && !s.contains('\\') && s.len() <= 200 {
        s.to_string()
    } else {
        "/".to_string()
    }
}

fn append_query_params(base_url: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = base_url.to_string();
    let mut sep = if out.contains('?') { '&' } else { '?' };
    for (k, v) in pairs {
        if v.is_empty() {
            continue;
        }
        out.push(sep);
        out.push_str(k);
        out.push('=');
        out.push_str(&url_encode(v));
        sep = '&';
    }
    out
}

pub fn issue_one_time_exchange_code(
    conn: &Connection,
    session_token: &str,
    now: u64,
) -> Result<String, String> {
    let _ = conn.execute(
        "DELETE FROM oauth_exchange_codes WHERE expires_at < ?1",
        params![now as i64],
    );
    let code = format!("lfc_{}", random_hex(24));
    let code_hash = sha256_hex(&code);
    let expires_at = (now + EXCHANGE_CODE_TTL_SECS) as i64;
    conn.execute(
        "INSERT INTO oauth_exchange_codes (code_hash, session_tok, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![code_hash, session_token, now as i64, expires_at],
    )
    .map_err(|e| format!("Failed issuing exchange code: {}", e))?;
    Ok(code)
}

pub fn consume_one_time_exchange_code(
    conn: &Connection,
    raw_code: &str,
    now: u64,
) -> Option<(String, AuthUser)> {
    let clean = raw_code.trim();
    if clean.is_empty() {
        return None;
    }
    let code_hash = sha256_hex(clean);
    let row: Option<(String, i64)> = conn
        .query_row(
            "SELECT session_tok, expires_at FROM oauth_exchange_codes WHERE code_hash = ?1",
            params![code_hash],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .unwrap_or(None);
    // Always delete immediately so every code is strictly single-use
    let _ = conn.execute(
        "DELETE FROM oauth_exchange_codes WHERE code_hash = ?1",
        params![code_hash],
    );
    let (tok, exp) = row?;
    if exp < now as i64 {
        return None;
    }
    let user = authenticate_token(conn, &tok, now)?;
    Some((tok, user))
}

pub fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("authorization")?.to_str().ok()?.trim();
    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))?
        .trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

pub fn extract_cookie_token(headers: &HeaderMap) -> Option<String> {
    for val in headers.get_all(header::COOKIE) {
        let Ok(raw) = val.to_str() else { continue };
        for part in raw.split(';') {
            let trimmed = part.trim();
            if let Some(rest) = trimmed.strip_prefix(SESSION_COOKIE_NAME) {
                if let Some(tok) = rest.strip_prefix('=') {
                    let clean = tok.trim().trim_matches('"');
                    if !clean.is_empty() {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

fn build_session_set_cookie(headers: &HeaderMap, raw_token: &str) -> String {
    let safe_token: String = raw_token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(128)
        .collect();
    let secure = if crate::security::is_https_or_production(headers) {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{}={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}",
        SESSION_COOKIE_NAME, safe_token, SESSION_TTL_SECS, secure
    )
}

fn build_clear_session_cookie(headers: &HeaderMap) -> String {
    let secure = if crate::security::is_https_or_production(headers) {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{}",
        SESSION_COOKIE_NAME, secure
    )
}

pub fn create_session_for_user(
    conn: &Connection,
    user_id: i64,
    now: u64,
) -> Result<String, String> {
    let raw_token = format!("lf_{}", random_hex(32));
    let token_hash = sha256_hex(&raw_token);
    let expires_at = (now + SESSION_TTL_SECS) as i64;
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![token_hash, user_id, now as i64, expires_at],
    )
    .map_err(|e| format!("Failed creating session: {}", e))?;
    Ok(raw_token)
}

pub fn authenticate_token(conn: &Connection, raw_token: &str, now: u64) -> Option<AuthUser> {
    let hash = sha256_hex(raw_token);
    conn.query_row(
        "SELECT u.id, u.bnet_sub, u.battletag, u.created_at,
                CASE WHEN u.bnet_access_token IS NOT NULL AND u.bnet_access_token != ''
                          AND (COALESCE(u.bnet_token_expires_at, 0) = 0 OR u.bnet_token_expires_at > ?2)
                          AND COALESCE(u.bnet_token_scope, '') LIKE '%wow.profile%'
                     THEN 1 ELSE 0 END
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?1 AND s.expires_at > ?2",
        params![hash, now as i64],
        |r| {
            Ok(AuthUser {
                id: r.get(0)?,
                bnet_sub: r.get(1)?,
                battletag: r.get(2)?,
                created_at: r.get(3)?,
                has_wow_profile_scope: r.get::<_, i64>(4).unwrap_or(0) != 0,
            })
        },
    )
    .ok()
}

pub fn authenticate_headers(conn: &Connection, headers: &HeaderMap) -> Option<AuthUser> {
    let now = now_secs();
    if let Some(bearer) = extract_bearer_token(headers) {
        if let Some(u) = authenticate_token(conn, &bearer, now) {
            return Some(u);
        }
    }
    if let Some(cookie_tok) = extract_cookie_token(headers) {
        if let Some(u) = authenticate_token(conn, &cookie_tok, now) {
            return Some(u);
        }
    }
    None
}

pub fn upsert_bnet_user_and_session(
    conn: &Connection,
    bnet_sub: &str,
    battletag: &str,
    now: u64,
) -> Result<(AuthUser, String), String> {
    let clean_sub = bnet_sub.trim();
    if clean_sub.is_empty() {
        return Err("Missing Battle.net account subject".to_string());
    }
    let clean_tag = battletag.trim();
    let display_tag = if clean_tag.is_empty() {
        format!("Adventurer#{}", &clean_sub[..clean_sub.len().min(4)])
    } else {
        clean_tag.chars().take(48).collect()
    };

    conn.execute(
        "INSERT INTO users (bnet_sub, battletag, created_at, last_login_at)
         VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT(bnet_sub) DO UPDATE SET
             battletag = excluded.battletag,
             last_login_at = excluded.last_login_at",
        params![clean_sub, display_tag, now as i64],
    )
    .map_err(|e| format!("Failed saving user: {}", e))?;

    let user: AuthUser = conn
        .query_row(
            "SELECT id, bnet_sub, battletag, created_at,
                    CASE WHEN bnet_access_token IS NOT NULL AND bnet_access_token != ''
                              AND (COALESCE(bnet_token_expires_at, 0) = 0 OR bnet_token_expires_at > ?2)
                              AND COALESCE(bnet_token_scope, '') LIKE '%wow.profile%'
                         THEN 1 ELSE 0 END
             FROM users WHERE bnet_sub = ?1",
            params![clean_sub, now as i64],
            |r| {
                Ok(AuthUser {
                    id: r.get(0)?,
                    bnet_sub: r.get(1)?,
                    battletag: r.get(2)?,
                    created_at: r.get(3)?,
                    has_wow_profile_scope: r.get::<_, i64>(4).unwrap_or(0) != 0,
                })
            },
        )
        .map_err(|e| format!("Failed reading user: {}", e))?;

    let raw_token = create_session_for_user(conn, user.id, now)?;
    Ok((user, raw_token))
}

// ============================================================================
// Battle.net OAuth HTTP Handlers (Global Server Client ID & Secret)
// ============================================================================

pub async fn get_auth_config(headers: HeaderMap) -> impl IntoResponse {
    let base = resolve_public_base_url(&headers);
    Json(AuthConfigResponse {
        bnet_configured: server_bnet_credentials().is_some(),
        login_url: format!("{}/auth/login", base),
        callback_url: format!("{}/api/v1/auth/bnet/callback", base),
    })
}

/// Hosted Server Login Page (`GET /auth/login`):
/// Both the LiteForge Desktop App (passing `?app_callback=...&state=...`) and the LiteForge Web App
/// (passing `?return_to=/packs`) send users here to sign in using the server's single global
/// Battle.net Client ID & Secret.
pub async fn serve_bnet_login_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ServerLoginPageQuery>,
) -> impl IntoResponse {
    let configured = server_bnet_credentials().is_some();
    let app_cb = q
        .app_callback
        .as_deref()
        .and_then(validate_app_callback_url)
        .unwrap_or_default();
    let app_state = q
        .state
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(96)
        .collect::<String>();
    let return_to = validate_web_return_to(q.return_to.as_deref());

    let authorize_href = append_query_params(
        "/api/v1/auth/bnet/authorize",
        &[
            ("app_callback", &app_cb),
            ("state", &app_state),
            ("return_to", &return_to),
        ],
    );

    // Instant SSO vs. Direct Scope Upgrade:
    // - If the browser already has a valid `lf_session` cookie AND already holds an active
    //   `wow.profile` Battle.net token (and `force` was not requested), complete SSO immediately.
    // - If the browser has a valid `lf_session` cookie WITHOUT `wow.profile` scope (or `force=1`),
    //   jump straight to `/api/v1/auth/bnet/authorize` so re-authorization works in 1 click
    //   instead of bouncing back to `return_to` in a no-op SSO loop.
    {
        let now = now_secs();
        let existing_user = {
            let db = state.db.lock().unwrap();
            authenticate_headers(&db, &headers)
        };

        if let Some(user) = existing_user {
            if !q.force_reauth() && user.has_wow_profile_scope {
                if !app_cb.is_empty() {
                    let maybe_ex_code = {
                        let db = state.db.lock().unwrap();
                        create_session_for_user(&db, user.id, now)
                            .ok()
                            .and_then(|tok| issue_one_time_exchange_code(&db, &tok, now).ok())
                    };
                    if let Some(ex_code) = maybe_ex_code {
                        let target = append_query_params(
                            &app_cb,
                            &[("code", &ex_code), ("state", &app_state)],
                        );
                        return render_oauth_result_html(
                            true,
                            &format!("Signed in as {}", user.battletag),
                            "Signing you into LiteForge Desktop automatically...",
                            Some(&target),
                        )
                        .into_response();
                    }
                }
                return Redirect::to(&return_to).into_response();
            }

            if configured {
                return Redirect::to(&authorize_href).into_response();
            }
        }
    }

    let esc = |s: &str| -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };

    let action_block = if configured {
        format!(
            r##"<a href="{authorize_href}" class="btn-bnet">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="9"/>
            <path d="M3.6 9h16.8M3.6 15h16.8"/>
            <path d="M12 3a14.5 14.5 0 0 0 0 18 14.5 14.5 0 0 0 0-18z"/>
          </svg>
          <span>Continue with Battle.net</span>
        </a>"##,
            authorize_href = esc(&authorize_href),
        )
    } else {
        r#"<button type="button" class="btn-bnet" disabled style="opacity:0.5;cursor:not-allowed;">Battle.net Unavailable</button>"#.to_string()
    };

    Html(format!(
        r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>LiteForge — Sign In</title>
  <style>
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      min-height: 100vh;
      display: grid;
      place-items: center;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: radial-gradient(circle at 50% 25%, #1c1713 0%, #090a0f 62%);
      color: #f4f4f5;
    }}
    .card {{
      width: min(360px, 90vw);
      padding: 36px 28px;
      border-radius: 18px;
      background: linear-gradient(180deg, #14161f 0%, #0e1017 100%);
      border: 1px solid rgba(212, 168, 83, 0.24);
      box-shadow: 0 28px 70px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255, 255, 255, 0.05);
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 24px;
    }}
    .brand {{
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 12px;
    }}
    .brand-name {{
      font-size: 22px;
      font-weight: 800;
      letter-spacing: -0.02em;
      background: linear-gradient(180deg, #fef3c7 0%, #d4a853 100%);
      -webkit-background-clip: text;
      -webkit-text-fill-color: transparent;
    }}
    form {{ width: 100%; margin: 0; }}
    .btn-bnet {{
      width: 100%;
      padding: 13px 18px;
      border-radius: 11px;
      border: 1px solid rgba(255, 255, 255, 0.14);
      background: linear-gradient(180deg, #009dff 0%, #0074e0 100%);
      color: #ffffff;
      text-decoration: none;
      font-weight: 700;
      font-size: 14.5px;
      cursor: pointer;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 10px;
      box-shadow: 0 8px 24px rgba(0, 116, 224, 0.38);
      transition: transform 0.12s ease, filter 0.12s ease;
    }}
    .btn-bnet:hover {{
      filter: brightness(1.08);
      transform: translateY(-1px);
    }}
    .btn-bnet:active {{
      transform: translateY(0);
    }}
  </style>
</head>
<body>
  <div class="card">
    <div class="brand">
      <svg width="52" height="52" viewBox="0 0 32 32" fill="none" aria-label="LiteForge">
        <rect width="32" height="32" rx="8" fill="url(#lf_bg)" stroke="#d4a853" stroke-opacity="0.55" />
        <path d="M8 20.5h16l-2 4.5H10l-2-4.5z" fill="#b4a796" />
        <path d="M16 5.5c3.2 3.8 5.6 6.6 5.6 9.9a5.6 5.6 0 0 1-11.2 0C10.4 12.1 12.8 9.3 16 5.5z" fill="url(#lf_flame)" />
        <path d="M16 11c1.4 1.8 2.5 3.1 2.5 4.7a2.5 2.5 0 0 1-5 0c0-1.6 1.1-2.9 2.5-4.7z" fill="#fef3c7" />
        <defs>
          <linearGradient id="lf_bg" x1="0" y1="0" x2="32" y2="32">
            <stop stop-color="#2a211b" />
            <stop offset="1" stop-color="#120e0c" />
          </linearGradient>
          <linearGradient id="lf_flame" x1="16" y1="5.5" x2="16" y2="21">
            <stop stop-color="#f5d78e" />
            <stop offset="1" stop-color="#c87d28" />
          </linearGradient>
        </defs>
      </svg>
      <span class="brand-name">LiteForge</span>
    </div>
    {action_block}
  </div>
</body>
</html>"##,
        action_block = action_block,
    ))
    .into_response()
}

/// Server-initiated OAuth 2.0 redirect (`GET /api/v1/auth/bnet/authorize`):
/// Uses ONLY the server's global `LITEFORGE_BNET_CLIENT_ID` & `LITEFORGE_BNET_CLIENT_SECRET`.
pub async fn authorize_bnet_redirect(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ServerLoginPageQuery>,
) -> impl IntoResponse {
    let base = resolve_public_base_url(&headers);
    let server_callback = format!("{}/api/v1/auth/bnet/callback", base);

    let Some((client_id, _)) = server_bnet_credentials() else {
        return render_oauth_result_html(
            false,
            "Server Battle.net OAuth Not Configured",
            "LITEFORGE_BNET_CLIENT_ID and LITEFORGE_BNET_CLIENT_SECRET must be set on the LiteForge server.",
            None,
        )
        .into_response();
    };

    let app_cb = q
        .app_callback
        .as_deref()
        .and_then(validate_app_callback_url);
    let app_state = q
        .state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(96)
                .collect::<String>()
        });
    let return_to = Some(validate_web_return_to(q.return_to.as_deref()));

    let region = "us".to_string();
    let oauth_base = BNET_OAUTH_BASE;

    let oauth_state = random_hex(24);
    let poll_token = random_hex(32);
    let poll_hash = sha256_hex(&poll_token);
    let now = now_secs();
    let expires_at = now + OAUTH_PENDING_TTL_SECS;

    {
        let db = state.db.lock().unwrap();
            let _ = crate::db::packs_repo::delete_expired_oauth_pending(&db, now as i64);
        if let Err(e) = db.execute(
            "INSERT INTO oauth_pending (
                state, poll_hash, redirect_uri, bnet_region,
                app_callback, app_state, return_to, created_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                oauth_state,
                poll_hash,
                server_callback,
                region,
                app_cb,
                app_state,
                return_to,
                now as i64,
                expires_at as i64
            ],
        ) {
            return render_oauth_result_html(
                false,
                "Failed Starting Battle.net Sign-In",
                &format!("Database error: {}", e),
                None,
            )
            .into_response();
        }
    }

    let authorize_url = format!(
        "{}/authorize?client_id={}&scope=openid%20wow.profile&state={}&redirect_uri={}&response_type=code",
        oauth_base,
        url_encode(&client_id),
        url_encode(&oauth_state),
        url_encode(&server_callback)
    );

    Redirect::to(&authorize_url).into_response()
}

/// JSON start endpoint (`POST /api/v1/auth/bnet/start`) kept for backwards compatibility
/// with older desktop builds while returning the hosted `/auth/login` server URL and never
/// accepting client-side Client IDs or Secrets.
pub async fn start_bnet_oauth(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Option<Json<StartBnetOAuthRequest>>,
) -> impl IntoResponse {
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let base = resolve_public_base_url(&headers);
    let callback_url = format!("{}/api/v1/auth/bnet/callback", base);

    let Some((effective_client_id, _)) = server_bnet_credentials() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "Battle.net sign-in is temporarily unavailable on the LiteForge server (global LITEFORGE_BNET_CLIENT_ID / LITEFORGE_BNET_CLIENT_SECRET not configured yet).",
                "callbackUrl": callback_url,
            })),
        )
            .into_response();
    };

    let app_cb = req
        .app_callback
        .as_deref()
        .and_then(validate_app_callback_url);
    let app_state = req
        .state
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(96).collect::<String>());

    let region = "us".to_string();
    let oauth_base = BNET_OAUTH_BASE;

    let oauth_state = random_hex(24);
    let poll_token = random_hex(32);
    let poll_hash = sha256_hex(&poll_token);
    let now = now_secs();
    let expires_at = now + OAUTH_PENDING_TTL_SECS;

    {
        let db = state.db.lock().unwrap();
            let _ = crate::db::packs_repo::delete_expired_oauth_pending(&db, now as i64);
        if let Err(e) = db.execute(
            "INSERT INTO oauth_pending (
                state, poll_hash, redirect_uri, bnet_region,
                app_callback, app_state, created_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                oauth_state,
                poll_hash,
                callback_url,
                region,
                app_cb,
                app_state,
                now as i64,
                expires_at as i64
            ],
        ) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed starting OAuth flow: {}", e) })),
            )
                .into_response();
        }
    }

    let authorize_url = format!(
        "{}/authorize?client_id={}&scope=openid%20wow.profile&state={}&redirect_uri={}&response_type=code",
        oauth_base,
        url_encode(&effective_client_id),
        url_encode(&oauth_state),
        url_encode(&callback_url)
    );

    (
        StatusCode::OK,
        Json(StartBnetOAuthResponse {
            authorize_url,
            poll_token,
            callback_url,
            expires_in: OAUTH_PENDING_TTL_SECS,
        }),
    )
        .into_response()
}

fn render_oauth_result_html(
    ok: bool,
    title: &str,
    detail: &str,
    deep_link_url: Option<&str>,
) -> axum::response::Response {
    let accent = if ok { "#34d399" } else { "#f87171" };
    let badge = if ok { "Battle.net Connected" } else { "Sign-In Failed" };
    let nonce = random_hex(16);
    let csp = crate::security::build_nonce_html_csp(&nonce, false);
    let esc = |s: &str| -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let deep_link_block = if let Some(dl) = deep_link_url {
        let escaped_dl = esc(dl);
        let js_dl = serde_json::to_string(dl).unwrap_or_else(|_| "\"/\"".to_string());
        let btn_label = if dl.starts_with('/') {
            "Continue to LiteForge"
        } else {
            "Return to LiteForge App"
        };
        format!(
            r#"<div style="margin-top:18px;">
      <a href="{dl_html}" style="display:inline-block;padding:10px 18px;border-radius:9px;background:#0074e0;color:#fff;text-decoration:none;font-weight:700;font-size:13.5px;">{btn_label}</a>
    </div>
    <script nonce="{nonce}">window.location.replace({dl_js});</script>"#,
            dl_html = escaped_dl,
            btn_label = btn_label,
            nonce = nonce,
            dl_js = js_dl
        )
    } else {
        String::new()
    };
    let html = Html(format!(
        r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>LiteForge — {title}</title>
  <style>
    body {{
      margin: 0; min-height: 100vh; display: grid; place-items: center;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
      background: #09090b; color: #f4f4f5;
    }}
    .card {{
      max-width: 440px; padding: 32px 28px; border-radius: 14px;
      background: #111115; border: 1px solid rgba(255,255,255,0.1);
      text-align: center; box-shadow: 0 20px 50px rgba(0,0,0,0.55);
    }}
    .pill {{
      display: inline-block; padding: 4px 12px; border-radius: 999px;
      font-size: 12px; font-weight: 700; color: {accent};
      border: 1px solid {accent}55; background: {accent}18; margin-bottom: 14px;
    }}
    h1 {{ margin: 0 0 10px; font-size: 21px; }}
    p {{ margin: 0; color: #a1a1aa; font-size: 14px; line-height: 1.55; }}
  </style>
</head>
<body>
  <div class="card">
    <div class="pill">{badge}</div>
    <h1>{title}</h1>
    <p>{detail}</p>
    {deep_link_block}
  </div>
</body>
</html>"##,
        accent = accent,
        badge = badge,
        title = esc(title),
        detail = esc(detail),
        deep_link_block = deep_link_block,
    ));
    ([(header::CONTENT_SECURITY_POLICY, csp)], html).into_response()
}

#[derive(Deserialize)]
struct BnetTokenResponse {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Deserialize)]
struct BnetUserInfo {
    #[serde(default)]
    sub: Option<String>,
    #[serde(default)]
    id: Option<Value>,
    #[serde(default)]
    battletag: Option<String>,
}

pub async fn bnet_oauth_callback(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<BnetCallbackQuery>,
) -> impl IntoResponse {
    let Some(state_key) = q.state.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return render_oauth_result_html(
            false,
            "Invalid OAuth Callback",
            "Missing OAuth state parameter. Start the sign-in flow from LiteForge.",
            None,
        )
        .into_response();
    };

    let now = now_secs();
    let pending_row: Option<(String, String, Option<String>, Option<String>, Option<String>)> = {
        let db = state.db.lock().unwrap();
        db.query_row(
            "SELECT redirect_uri, bnet_region, app_callback, app_state, return_to
             FROM oauth_pending
             WHERE state = ?1 AND expires_at >= ?2 AND issued_token IS NULL",
            params![state_key, now as i64],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .ok()
    };

    let Some((redirect_uri, _bnet_region, app_callback, app_state, return_to)) = pending_row else {
        return render_oauth_result_html(
            false,
            "Sign-In Session Expired",
            "This Battle.net sign-in link has expired or was already completed. Click Sign in with Battle.net again.",
            None,
        )
        .into_response();
    };

    let finish_error = |msg: String, title: &str| -> axum::response::Response {
        {
            let db = state.db.lock().unwrap();
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1 WHERE state = ?2",
                params![msg, state_key],
            );
        }
        if let Some(cb) = app_callback.as_deref().and_then(validate_app_callback_url) {
            let st = app_state.as_deref().unwrap_or("");
            if cb.starts_with("http://127.0.0.1:") || cb.starts_with("http://localhost:") {
                let err_redirect = append_query_params(&cb, &[("error", &msg), ("state", st)]);
                return Redirect::to(&err_redirect).into_response();
            }
        }
        render_oauth_result_html(false, title, &msg, None).into_response()
    };

    if let Some(err) = q.error.as_deref() {
        let msg = q
            .error_description
            .as_deref()
            .unwrap_or(err)
            .chars()
            .take(200)
            .collect::<String>();
        return finish_error(msg, "Battle.net Authorization Declined");
    }

    let Some(code) = q.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return finish_error(
            "Battle.net did not return an authorization code.".to_string(),
            "Missing Authorization Code",
        );
    };

    let Some((client_id, client_secret)) = server_bnet_credentials() else {
        return finish_error(
            "Battle.net client credentials are missing on the server.".to_string(),
            "Server OAuth Not Configured",
        );
    };

    let oauth_base = BNET_OAUTH_BASE;
    let basic_auth = base64::engine::general_purpose::STANDARD
        .encode(format!("{}:{}", client_id, client_secret));
    let form_body = format!(
        "grant_type=authorization_code&code={}&redirect_uri={}",
        url_encode(code),
        url_encode(&redirect_uri)
    );

    let token_res = state
        .http
        .post(format!("{}/token", oauth_base))
        .header("Authorization", format!("Basic {}", basic_auth))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await;

    let (access_token, token_ttl, token_scope) = match token_res {
        Ok(resp) if resp.status().is_success() => match resp.json::<BnetTokenResponse>().await {
            Ok(tok) => (
                tok.access_token,
                tok.expires_in.unwrap_or(86_400),
                tok.scope.unwrap_or_else(|| "openid wow.profile".to_string()),
            ),
            Err(e) => {
                return finish_error(
                    format!("Invalid token response from Battle.net: {}", e),
                    "Battle.net Token Error",
                );
            }
        },
        Ok(resp) => {
            let status = resp.status();
            let body_txt = resp.text().await.unwrap_or_default();
            return finish_error(
                format!(
                    "Battle.net token exchange failed ({}): {}",
                    status,
                    body_txt.chars().take(160).collect::<String>()
                ),
                "Battle.net Token Exchange Failed",
            );
        }
        Err(e) => {
            return finish_error(
                format!("Failed reaching Battle.net OAuth service: {}", e),
                "Battle.net Connection Error",
            );
        }
    };

    let userinfo_res = state
        .http
        .get(format!("{}/userinfo", oauth_base))
        .header("Authorization", format!("Bearer {}", access_token))
        .send()
        .await;

    let info: BnetUserInfo = match userinfo_res {
        Ok(resp) if resp.status().is_success() => match resp.json::<BnetUserInfo>().await {
            Ok(i) => i,
            Err(e) => {
                return finish_error(
                    format!("Failed reading Battle.net profile: {}", e),
                    "Battle.net Profile Error",
                );
            }
        },
        Ok(resp) => {
            return finish_error(
                format!("Battle.net userinfo returned HTTP {}", resp.status()),
                "Battle.net Profile Failed",
            );
        }
        Err(e) => {
            return finish_error(
                format!("Failed reaching Battle.net userinfo: {}", e),
                "Battle.net Connection Error",
            );
        }
    };

    let bnet_sub = info
        .sub
        .or_else(|| match info.id {
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::String(s)) => Some(s),
            _ => None,
        })
        .unwrap_or_default();
    let battletag = info.battletag.unwrap_or_default();

    let now_done = now_secs();
    let session_result = {
        let db = state.db.lock().unwrap();
        upsert_bnet_user_and_session(&db, &bnet_sub, &battletag, now_done).and_then(
            |(user, primary_token)| {
                let _ = db.execute(
                    "UPDATE users SET bnet_access_token = ?1, bnet_token_expires_at = ?2, bnet_token_scope = ?3 WHERE id = ?4",
                    params![
                        access_token,
                        (now_done + token_ttl) as i64,
                        token_scope,
                        user.id
                    ],
                );
                let _ = db.execute(
                    "UPDATE oauth_pending SET issued_token = ?1 WHERE state = ?2",
                    params![primary_token, state_key],
                );
                let ex_code = issue_one_time_exchange_code(&db, &primary_token, now_done)?;
                // Mint an independent browser cookie session so signing out on Web doesn't revoke Desktop (or vice versa)
                let web_cookie_tok = create_session_for_user(&db, user.id, now_done)?;
                let mut authed_user = user;
                authed_user.has_wow_profile_scope = token_scope.contains("wow.profile");
                Ok((authed_user, ex_code, web_cookie_tok))
            },
        )
    };

    match session_result {
        Ok((user, exchange_code, web_cookie_tok)) => {
            if user.has_wow_profile_scope {
                let sync_state = state.clone();
                let uid = user.id;
                // Wait up to 3.5s so characters are already imported before redirecting back;
                // if Blizzard takes longer, the spawned task continues running in the background.
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(3500),
                    tokio::spawn(async move {
                        let _ = crate::armory::sync_user_characters_from_bnet(&sync_state, uid).await;
                    }),
                )
                .await;
            }
            let set_cookie = build_session_set_cookie(&headers, &web_cookie_tok);

            // 1. Desktop App Callback URL (`http://127.0.0.1:<port>/auth/callback` or `liteforge://auth/callback`)
            // Render a 200 OK first-party HTML document with Set-Cookie so Safari ITP & all browsers
            // persist `lf_session` on this domain before jumping to the Desktop callback URL!
            if let Some(cb) = app_callback.as_deref().and_then(validate_app_callback_url) {
                let st = app_state.as_deref().unwrap_or("");
                let target =
                    append_query_params(&cb, &[("code", &exchange_code), ("state", st)]);
                return (
                    [(header::SET_COOKIE, set_cookie)],
                    render_oauth_result_html(
                        true,
                        &format!("Signed in as {}", user.battletag),
                        "Completing sign-in for both LiteForge Web and LiteForge Desktop...",
                        Some(&target),
                    ),
                )
                    .into_response();
            }

            // 2. Web App redirect on our server (when return_to was captured via `/auth/login`).
            // Render a 200 OK first-party HTML document with `Set-Cookie` before jumping via
            // `window.location.replace` so Safari ITP & strict cookie browsers persist `lf_session`
            // cleanly outside the cross-site `battle.net` redirect chain.
            if let Some(ret) = return_to.as_deref() {
                let safe_ret = validate_web_return_to(Some(ret));
                return (
                    [(header::SET_COOKIE, set_cookie)],
                    render_oauth_result_html(
                        true,
                        &format!("Signed in as {}", user.battletag),
                        "Completing sign-in and returning to LiteForge...",
                        Some(&safe_ret),
                    ),
                )
                    .into_response();
            }

            // 3. Fallback static confirmation page (legacy poll clients)
            (
                [(header::SET_COOKIE, set_cookie)],
                render_oauth_result_html(
                    true,
                    &format!("Signed in as {}", user.battletag),
                    "Your LiteForge Web and Desktop sessions are now active. You can close this browser tab.",
                    None,
                ),
            )
                .into_response()
        }
        Err(e) => finish_error(e, "Account Link Failed"),
    }
}

pub async fn exchange_auth_code(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ExchangeAuthCodeRequest>,
) -> impl IntoResponse {
    let now = now_secs();
    let db = state.db.lock().unwrap();
    match consume_one_time_exchange_code(&db, &req.code, now) {
        Some((token, user)) => {
            let set_cookie = build_session_set_cookie(&headers, &token);
            (
                StatusCode::OK,
                [(header::SET_COOKIE, set_cookie)],
                Json(serde_json::to_value(ExchangeAuthCodeResponse { token, user }).unwrap()),
            )
                .into_response()
        }
        None => (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Invalid or expired Battle.net sign-in code." })),
        )
            .into_response(),
    }
}

/// Allows an already-signed-in LiteForge Desktop client to mint a single-use 2-minute web handoff
/// code (`/?auth_code=lfc_...`) so opening the Web App from Desktop transfers the session seamlessly.
pub async fn create_web_handoff_code(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let now = now_secs();
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Not signed in" })),
        )
            .into_response();
    };
    let res = create_session_for_user(&db, user.id, now)
        .and_then(|web_tok| issue_one_time_exchange_code(&db, &web_tok, now));
    match res {
        Ok(code) => (StatusCode::OK, Json(serde_json::json!({ "code": code }))).into_response(),
        Err(e) if e.starts_with("FORBIDDEN:") => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e.trim_start_matches("FORBIDDEN:") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn poll_bnet_oauth(
    State(state): State<Arc<AppState>>,
    Query(q): Query<BnetPollQuery>,
) -> impl IntoResponse {
    let poll_hash = sha256_hex(q.poll_token.trim());
    let now = now_secs();
    let db = state.db.lock().unwrap();

    let row: Option<(Option<String>, Option<String>, i64)> = db
        .query_row(
            "SELECT issued_token, error_msg, expires_at FROM oauth_pending WHERE poll_hash = ?1",
            params![poll_hash],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .unwrap_or(None);

    let Some((issued_token, error_msg, expires_at)) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(BnetPollResponse {
                status: "expired".into(),
                token: None,
                user: None,
                error: Some("Sign-in session expired or already completed.".into()),
            }),
        );
    };

    if expires_at < now as i64 {
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&db, &poll_hash);
        return (
            StatusCode::GONE,
            Json(BnetPollResponse {
                status: "expired".into(),
                token: None,
                user: None,
                error: Some("Battle.net sign-in timed out. Please try again.".into()),
            }),
        );
    }

    if let Some(err) = error_msg {
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&db, &poll_hash);
        return (
            StatusCode::OK,
            Json(BnetPollResponse {
                status: "error".into(),
                token: None,
                user: None,
                error: Some(err),
            }),
        );
    }

    if let Some(tok) = issued_token {
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&db, &poll_hash);
        if let Some(user) = authenticate_token(&db, &tok, now) {
            return (
                StatusCode::OK,
                Json(BnetPollResponse {
                    status: "complete".into(),
                    token: Some(tok),
                    user: Some(user),
                    error: None,
                }),
            );
        }
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(BnetPollResponse {
                status: "error".into(),
                token: None,
                user: None,
                error: Some("Session lookup failed after sign-in.".into()),
            }),
        );
    }

    (
        StatusCode::OK,
        Json(BnetPollResponse {
            status: "pending".into(),
            token: None,
            user: None,
            error: None,
        }),
    )
}

pub async fn get_auth_me(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    match authenticate_headers(&db, &headers) {
        Some(user) => (StatusCode::OK, Json(serde_json::to_value(user).unwrap())).into_response(),
        None => (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Not signed in" })),
        )
            .into_response(),
    }
}

pub async fn logout_auth(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    {
        let db = state.db.lock().unwrap();
        if let Some(tok) = extract_bearer_token(&headers) {
            let hash = sha256_hex(&tok);
            let _ = crate::db::packs_repo::delete_session_by_hash(&db, &hash);
        }
        if let Some(cookie_tok) = extract_cookie_token(&headers) {
            let hash = sha256_hex(&cookie_tok);
            let _ = crate::db::packs_repo::delete_session_by_hash(&db, &hash);
        }
    }
    (
        [(header::SET_COOKIE, build_clear_session_cookie(&headers))],
        Json(serde_json::json!({ "ok": true })),
    )
}

// ============================================================================
// Community Packs (Addon Packs & Leveling Packs) Core Logic & Handlers
// ============================================================================

fn parse_tags_csv(csv: &str) -> Vec<String> {
    csv.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in tags {
        let t: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
            .take(24)
            .collect();
        let t = t.trim().to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

fn validate_pack_payload(kind: &str, payload: &Value) -> Result<usize, String> {
    match kind {
        "addon" => {
            let addons = payload
                .get("addons")
                .and_then(|v| v.as_array())
                .ok_or_else(|| "Addon pack payload must include an 'addons' array.".to_string())?;
            if addons.is_empty() {
                return Err("Addon pack must contain at least 1 addon.".to_string());
            }
            if addons.len() > 500 {
                return Err("Addon pack cannot exceed 500 addons.".to_string());
            }
            for item in addons {
                let ext = item
                    .get("externalId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let name = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if ext.is_empty() || name.is_empty() {
                    return Err("Every addon in the pack must include externalId and name.".to_string());
                }
            }
            Ok(addons.len())
        }
        "leveling" => {
            let ds = payload.get("dataset").unwrap_or(payload);
            let steps = ds
                .get("steps")
                .and_then(|v| v.as_array())
                .ok_or_else(|| {
                    "Leveling pack JSON must include a 'steps' array (or 'dataset.steps')."
                        .to_string()
                })?;
            if steps.is_empty() {
                return Err("Leveling pack must include at least 1 step.".to_string());
            }
            if steps.len() > 15_000 {
                return Err("Leveling pack cannot exceed 15,000 steps.".to_string());
            }
            Ok(steps.len())
        }
        _ => Err("Pack kind must be 'addon' or 'leveling'.".to_string()),
    }
}

fn gzip_bytes(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw)
        .map_err(|e| format!("Failed compressing pack payload: {}", e))?;
    enc.finish()
        .map_err(|e| format!("Failed finalizing pack compression: {}", e))
}

fn gunzip_bytes(gz: &[u8]) -> Result<Vec<u8>, String> {
    let mut dec = GzDecoder::new(gz);
    let mut out = Vec::new();
    dec.read_to_end(&mut out)
        .map_err(|e| format!("Failed decompressing pack payload: {}", e))?;
    Ok(out)
}

fn row_to_summary(
    r: &rusqlite::Row<'_>,
    viewer_user_id: Option<i64>,
) -> rusqlite::Result<CommunityPackSummary> {
    let author_uid: i64 = r.get(3)?;
    let tags_csv: String = r.get(11)?;
    let vis: String = r.get::<_, Option<String>>(16).ok().flatten().unwrap_or_else(|| "public".to_string());
    let gid: Option<i64> = r.get::<_, Option<i64>>(17).ok().flatten();
    let gname: Option<String> = r.get::<_, Option<String>>(18).ok().flatten();
    Ok(CommunityPackSummary {
        id: r.get(0)?,
        kind: r.get(1)?,
        slug: r.get(2)?,
        author_user_id: author_uid,
        // Never expose uploader BattleTags on uploaded community packs.
        author_name: String::new(),
        name: r.get(5)?,
        tagline: r.get(6)?,
        description: r.get(7)?,
        flavor: r.get(8)?,
        faction: r.get(9)?,
        version: r.get(10)?,
        tags: parse_tags_csv(&tags_csv),
        item_count: r.get(12)?,
        downloads: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
        is_owner: viewer_user_id == Some(author_uid),
        visibility: vis,
        guild_id: gid,
        guild_name: gname,
    })
}

// ============================================================================
// LiteForge Guilds & Shared Visibility Helpers
// ============================================================================

pub fn is_guild_member(conn: &Connection, guild_id: i64, user_id: i64) -> bool {
    crate::db::packs_repo::is_guild_member(conn, guild_id, user_id)
}

pub fn user_guild_ids(conn: &Connection, user_id: i64) -> Vec<i64> {
    let mut out = Vec::new();
    if let Ok(mut stmt) =
        conn.prepare("SELECT guild_id FROM guild_members WHERE user_id = ?1 ORDER BY joined_at ASC")
    {
        if let Ok(rows) = stmt.query_map(params![user_id], |r| r.get::<_, i64>(0)) {
            out.extend(rows.flatten());
        }
    }
    out
}

pub fn guild_name_by_id(conn: &Connection, guild_id: i64) -> Option<String> {
    crate::db::packs_repo::get_guild_name(conn, guild_id)
}

pub fn can_access_shared_item(
    conn: &Connection,
    visibility: &str,
    owner_uid: Option<i64>,
    guild_id: Option<i64>,
    viewer_uid: Option<i64>,
) -> bool {
    match visibility {
        "public" | "" => true,
        "private" => viewer_uid.is_some() && viewer_uid == owner_uid,
        "guild" => {
            let Some(vuid) = viewer_uid else {
                return false;
            };
            if Some(vuid) == owner_uid {
                return true;
            }
            match guild_id {
                Some(gid) => is_guild_member(conn, gid, vuid),
                None => false,
            }
        }
        _ => false,
    }
}

pub fn create_guild_in_db(
    conn: &Connection,
    user: &AuthUser,
    req: CreateGuildRequest,
    now: u64,
) -> Result<GuildSummary, String> {
    let name: String = req.name.trim().chars().take(48).collect();
    if name.len() < 2 {
        return Err("Guild name must be at least 2 characters.".to_string());
    }
    let realm: String = {
        let r: String = req.realm.trim().chars().take(40).collect();
        if r.is_empty() {
            "Forever".to_string()
        } else {
            r
        }
    };
    let flavor = sanitize_part(&req.flavor, 24);
    let faction = {
        let f = sanitize_part(&req.faction, 16);
        if matches!(f.as_str(), "horde" | "alliance" | "all") {
            f
        } else {
            "all".to_string()
        }
    };
    let slug = format!("{}-{}", slugify(&realm), slugify(&name));
    let invite_code = format!("lfg_{}", random_hex(8));

    let ruleset = crate::game_scope::normalize_ruleset(&flavor, "", &realm);
    conn.execute(
        "INSERT INTO guilds (name, slug, realm, ruleset, flavor, faction, owner_user_id, invite_code, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![name, slug, realm, ruleset, flavor, faction, user.id, invite_code, now as i64],
    )
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            format!("Guild <{}> on {} already exists. Ask an officer for its invite code.", name, realm)
        } else {
            format!("Failed creating guild: {}", e)
        }
    })?;

    let gid = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO guild_members (guild_id, user_id, role, joined_at)
         VALUES (?1, ?2, 'owner', ?3)",
        params![gid, user.id, now as i64],
    )
    .map_err(|e| format!("Failed adding guild owner: {}", e))?;

    Ok(GuildSummary {
        id: gid,
        name,
        slug,
        realm,
        ruleset,
        flavor,
        faction,
        kind: default_group_kind(),
        source: default_group_source(),
        visibility: default_group_visibility(),
        role: "owner".to_string(),
        member_count: 1,
        invite_code: Some(invite_code),
        created_at: now as i64,
    })
}

/// Automatically creates (if absent) a `kind = 'guild'` Group keyed by `GameScope`
/// and auto-joins the user as a member (`auto_joined = 1`).
/// Called whenever Battle.net Armory sync or Companion sync discovers a character's guild.
pub fn ensure_synced_guild_group(
    conn: &Connection,
    user_id: i64,
    scope: &crate::game_scope::GameScope,
    raw_guild_name: &str,
    raw_faction: &str,
    sync_source: &str,
    now: u64,
) -> Option<i64> {
    let guild_name = raw_guild_name.trim();
    if user_id <= 0 || guild_name.is_empty() {
        return None;
    }
    let clean_name: String = guild_name.chars().take(64).collect();
    let partition = scope.partition_key();
    let slug = format!("{}-{}", slugify(&partition), slugify(&clean_name));
    let faction = match raw_faction.trim().to_ascii_lowercase().as_str() {
        "alliance" => "alliance",
        "horde" => "horde",
        _ => "all",
    };
    let group_source = if sync_source.contains("companion") {
        "auto_companion"
    } else {
        "auto_bnet"
    };
    let invite_code = format!("lfg_{}", random_hex(8));
    crate::db::groups_repo::ensure_synced_guild(
        conn,
        &crate::db::groups_repo::SyncedGuildGroupInput {
            user_id,
            scope,
            guild_name: &clean_name,
            slug: &slug,
            faction,
            source: group_source,
            invite_code: &invite_code,
            now: now as i64,
        },
    )
}

pub fn list_user_guilds_in_db(conn: &Connection, user_id: i64) -> Vec<GuildSummary> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT g.id, g.name, g.slug, g.realm, COALESCE(g.ruleset, 'default'), g.flavor, g.faction,
                COALESCE(g.kind, 'guild'), COALESCE(g.source, 'manual'), COALESCE(g.visibility, 'public'),
                m.role,
                (SELECT COUNT(*) FROM guild_members gm WHERE gm.guild_id = g.id),
                g.invite_code, g.created_at
         FROM guild_members m
         JOIN guilds g ON g.id = m.guild_id
         WHERE m.user_id = ?1
         ORDER BY (g.kind = 'guild') DESC, (m.role = 'owner') DESC, g.name ASC",
    ) {
        if let Ok(rows) = stmt.query_map(params![user_id], |r| {
            let role: String = r.get(10)?;
            let inv: String = r.get(12)?;
            let can_see_invite = role == "owner" || role == "officer" || role == "member";
            let raw_realm: String = r.get(3)?;
            let raw_ruleset: String = r.get(4)?;
            let flavor: String = r.get(5)?;
            let ruleset = crate::game_scope::normalize_ruleset(&flavor, &raw_ruleset, &raw_realm);
            Ok(GuildSummary {
                id: r.get(0)?,
                name: r.get(1)?,
                slug: r.get(2)?,
                realm: raw_realm,
                ruleset,
                flavor,
                faction: r.get(6)?,
                kind: r.get(7)?,
                source: r.get(8)?,
                visibility: r.get(9)?,
                role,
                member_count: r.get(11)?,
                invite_code: if can_see_invite { Some(inv) } else { None },
                created_at: r.get(13)?,
            })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}

pub fn join_guild_by_invite_in_db(
    conn: &Connection,
    user: &AuthUser,
    raw_code: &str,
    now: u64,
) -> Result<GuildSummary, String> {
    let clean = raw_code.trim();
    if clean.is_empty() {
        return Err("Guild invite code is required.".to_string());
    }
    let gid: i64 = conn
        .query_row(
            "SELECT id FROM guilds WHERE invite_code = ?1",
            params![clean],
            |r| r.get(0),
        )
        .map_err(|_| "Invalid or expired guild invite code.".to_string())?;

    let _ = conn.execute(
        "INSERT OR IGNORE INTO guild_members (guild_id, user_id, role, joined_at)
         VALUES (?1, ?2, 'member', ?3)",
        params![gid, user.id, now as i64],
    );

    list_user_guilds_in_db(conn, user.id)
        .into_iter()
        .find(|g| g.id == gid)
        .ok_or_else(|| "Failed loading joined guild.".to_string())
}

pub async fn list_guilds(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let st = Arc::clone(&state);
    let user_id = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            authenticate_headers(db, &headers).map(|u| u.id)
        })
    })
    .await
    .ok()
    .flatten();
    let Some(uid) = user_id else {
        return (
            StatusCode::OK,
            [
                (axum::http::header::CACHE_CONTROL, "private, no-cache"),
                (axum::http::header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "guilds": [] })),
        )
            .into_response();
    };
    if let Some(guilds) = crate::pg_auth::list_user_guilds(uid).await {
        return (
            StatusCode::OK,
            [
                (axum::http::header::CACHE_CONTROL, "private, no-cache"),
                (axum::http::header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "guilds": guilds })),
        )
            .into_response();
    }
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [
            (axum::http::header::CACHE_CONTROL, "no-store"),
            (axum::http::header::HeaderName::from_static("x-liteforge-db"), "postgres"),
        ],
        Json(serde_json::json!({ "error": "Database unavailable", "guilds": [] })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateGroupRequest {
    pub name: String,
    #[serde(default = "default_custom_group_kind")]
    pub kind: String, // "custom" | "creator"
    #[serde(default = "default_group_visibility")]
    pub visibility: String, // "public" | "invite_only" | "paid"
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub ruleset: String,
    #[serde(default)]
    pub faction: String,
}

fn default_custom_group_kind() -> String {
    "custom".to_string()
}

pub async fn list_groups(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (StatusCode::OK, Json(serde_json::json!({ "groups": [] }))).into_response();
    };
    let groups = list_user_guilds_in_db(&db, user.id);
    (StatusCode::OK, Json(serde_json::json!({ "groups": groups }))).into_response()
}

pub async fn create_group(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateGroupRequest>,
) -> impl IntoResponse {
    let kind = req.kind.trim().to_ascii_lowercase();
    if kind == "guild" {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "In-game guilds are automatically created and joined when your characters sync. Choose 'custom' or 'creator' for special groups."
            })),
        )
            .into_response();
    }
    let clean_kind = if kind == "creator" { "creator" } else { "custom" };
    let visibility = match req.visibility.trim().to_ascii_lowercase().as_str() {
        "invite_only" | "private" => "invite_only",
        "paid" => "paid",
        _ => "public",
    };
    let name: String = req.name.trim().chars().take(64).collect();
    if name.len() < 2 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Group name must be at least 2 characters." })),
        )
            .into_response();
    }
    let scope = crate::game_scope::GameScope::from_parts(
        if req.flavor.trim().is_empty() { "forever" } else { &req.flavor },
        "us",
        &req.ruleset,
        &req.realm,
    );
    let faction = match req.faction.trim().to_ascii_lowercase().as_str() {
        "alliance" => "alliance",
        "horde" => "horde",
        _ => "all",
    };
    let now = now_secs() as i64;
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let prefix = if clean_kind == "creator" { "creator" } else { "grp" };
    let slug = format!("{}-{}-{}", prefix, slugify(&name), random_hex(3));
    let invite_code = format!("lfg_{}", random_hex(8));
    let realm_display = if scope.realm.is_empty() {
        scope.display_label()
    } else {
        scope.realm.clone()
    };
    if let Err(e) = db.execute(
        "INSERT INTO guilds
            (name, slug, realm, ruleset, flavor, faction, kind, source, visibility, owner_user_id, invite_code, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'manual', ?8, ?9, ?10, ?11)",
        params![
            name,
            slug,
            realm_display,
            scope.ruleset,
            scope.flavor,
            faction,
            clean_kind,
            visibility,
            user.id,
            invite_code,
            now
        ],
    ) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": format!("Could not create group: {e}") })),
        )
            .into_response();
    }
    let gid = db.last_insert_rowid();
    let _ = db.execute(
        "INSERT INTO guild_members (guild_id, user_id, role, joined_at, auto_joined)
         VALUES (?1, ?2, 'owner', ?3, 0)",
        params![gid, user.id, now],
    );
    (
        StatusCode::CREATED,
        Json(serde_json::json!({
            "group": GuildSummary {
                id: gid,
                name,
                slug,
                realm: realm_display,
                ruleset: scope.ruleset,
                flavor: scope.flavor,
                faction: faction.to_string(),
                kind: clean_kind.to_string(),
                source: "manual".to_string(),
                visibility: visibility.to_string(),
                role: "owner".to_string(),
                member_count: 1,
                invite_code: Some(invite_code),
                created_at: now,
            }
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct GuildFlavorQuery {
    pub flavor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildKillRankingRow {
    pub rank: usize,
    pub guild_id: i64,
    pub name: String,
    pub slug: String,
    pub realm: String,
    #[serde(default)]
    pub ruleset: String,
    pub flavor: String,
    pub faction: String,
    pub member_count: i64,
    pub unique_bosses_killed: i64,
    pub total_boss_kills: i64,
    pub total_reports: i64,
    pub best_kill_ms: Option<i64>,
    pub latest_kill_at: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildBossProgressRow {
    pub boss_name: String,
    pub zone_name: String,
    pub kills: i64,
    pub wipes: i64,
    pub best_duration_ms: Option<i64>,
    pub latest_report_code: String,
    pub latest_fight_id: i64,
    pub latest_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildRecentReportRow {
    pub code: String,
    pub title: String,
    pub zone_name: String,
    pub boss_kills: i64,
    pub wipes: i64,
    pub duration_ms: i64,
    pub started_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildSharedPackRow {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub tagline: String,
    pub item_count: i64,
    pub downloads: i64,
}

pub async fn get_guild_rankings(
    State(state): State<Arc<AppState>>,
    Query(q): Query<GuildFlavorQuery>,
) -> impl IntoResponse {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase();
    let db = state.db.lock().unwrap();
    let mut stmt = match db.prepare(
        "SELECT
            g.id, g.name, g.slug, g.realm, COALESCE(g.ruleset, 'default'), g.flavor, g.faction,
            (SELECT COUNT(*) FROM guild_members gm WHERE gm.guild_id = g.id) AS member_count,
            COALESCE(COUNT(DISTINCT CASE WHEN f.is_boss = 1 AND f.kill = 1 THEN f.boss_name END), 0) AS unique_kills,
            COALESCE(SUM(CASE WHEN f.is_boss = 1 AND f.kill = 1 THEN 1 ELSE 0 END), 0) AS total_kills,
            COALESCE(COUNT(DISTINCT r.code), 0) AS total_reports,
            MIN(CASE WHEN f.is_boss = 1 AND f.kill = 1 AND f.duration_ms > 0 THEN f.duration_ms END) AS best_kill_ms,
            MAX(CASE WHEN f.is_boss = 1 AND f.kill = 1 THEN r.started_at END) AS latest_kill_at
         FROM guilds g
         LEFT JOIN log_reports r ON r.guild_id = g.id AND r.flavor = g.flavor
         LEFT JOIN log_fights f ON f.report_code = r.code
         WHERE g.flavor = ?1
         GROUP BY g.id
         ORDER BY unique_kills DESC, total_kills DESC, COALESCE(best_kill_ms, 999999999) ASC, member_count DESC
         LIMIT 100",
    ) {
        Ok(s) => s,
        Err(_) => {
            return (
                StatusCode::OK,
                Json(serde_json::json!({ "flavor": flavor, "rankings": [] })),
            )
                .into_response()
        }
    };
    let mut rows: Vec<GuildKillRankingRow> = stmt
        .query_map(params![flavor], |r| {
            let raw_realm: String = r.get(3)?;
            let raw_ruleset: String = r.get(4)?;
            let fl: String = r.get(5)?;
            let ruleset = crate::game_scope::normalize_ruleset(&fl, &raw_ruleset, &raw_realm);
            Ok(GuildKillRankingRow {
                rank: 0,
                guild_id: r.get(0)?,
                name: r.get(1)?,
                slug: r.get(2)?,
                realm: raw_realm,
                ruleset,
                flavor: fl,
                faction: r.get(6)?,
                member_count: r.get(7)?,
                unique_bosses_killed: r.get(8)?,
                total_boss_kills: r.get(9)?,
                total_reports: r.get(10)?,
                best_kill_ms: r.get(11)?,
                latest_kill_at: r.get(12)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
        .unwrap_or_default();
    for (idx, row) in rows.iter_mut().enumerate() {
        row.rank = idx + 1;
    }
    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=60, stale-while-revalidate=180")],
        Json(serde_json::json!({ "flavor": flavor, "rankings": rows })),
    )
        .into_response()
}

pub async fn get_guild_hub(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(slug): AxumPath<String>,
    Query(q): Query<GuildFlavorQuery>,
) -> impl IntoResponse {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase();
    let slug_clean = slug.trim().to_ascii_lowercase();
    let db = state.db.lock().unwrap();
    let viewer_uid = authenticate_headers(&db, &headers).map(|u| u.id);

    let g_row = db
        .query_row(
            "SELECT g.id, g.name, g.slug, g.realm, g.flavor, g.faction, g.created_at,
                    (SELECT COUNT(*) FROM guild_members gm WHERE gm.guild_id = g.id)
             FROM guilds g WHERE g.flavor = ?1 AND LOWER(g.slug) = ?2",
            params![flavor, slug_clean],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten();
    let Some((gid, gname, gslug, grealm, gflavor, gfaction, gcreated, member_count)) = g_row else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guild not found." })),
        )
            .into_response();
    };

    let is_member = viewer_uid
        .map(|uid| {
            db.query_row(
                "SELECT 1 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
                params![gid, uid],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .ok()
            .flatten()
            .is_some()
        })
        .unwrap_or(false);

    let bosses: Vec<GuildBossProgressRow> = db
        .prepare(
            "SELECT f.boss_name, r.zone_name,
                    SUM(CASE WHEN f.kill = 1 THEN 1 ELSE 0 END) AS kills,
                    SUM(CASE WHEN f.kill = 0 THEN 1 ELSE 0 END) AS wipes,
                    MIN(CASE WHEN f.kill = 1 AND f.duration_ms > 0 THEN f.duration_ms END) AS best_ms,
                    MAX(r.code) AS latest_code,
                    MAX(f.fight_id) AS latest_fight_id,
                    MAX(r.started_at) AS latest_at
             FROM log_reports r
             JOIN log_fights f ON f.report_code = r.code
             WHERE r.guild_id = ?1 AND f.is_boss = 1
             GROUP BY f.boss_name, r.zone_name
             ORDER BY kills DESC, latest_at DESC",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![gid], |r| {
                Ok(GuildBossProgressRow {
                    boss_name: r.get(0)?,
                    zone_name: r.get(1)?,
                    kills: r.get(2)?,
                    wipes: r.get(3)?,
                    best_duration_ms: r.get(4)?,
                    latest_report_code: r.get(5)?,
                    latest_fight_id: r.get(6)?,
                    latest_at: r.get(7)?,
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();

    let recent_reports: Vec<GuildRecentReportRow> = db
        .prepare(
            "SELECT code, title, zone_name, boss_kills, wipes, duration_ms, started_at
             FROM log_reports
             WHERE guild_id = ?1
             ORDER BY started_at DESC
             LIMIT 15",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![gid], |r| {
                Ok(GuildRecentReportRow {
                    code: r.get(0)?,
                    title: r.get(1)?,
                    zone_name: r.get(2)?,
                    boss_kills: r.get(3)?,
                    wipes: r.get(4)?,
                    duration_ms: r.get(5)?,
                    started_at: r.get(6)?,
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();

    let vis_filter = if is_member {
        "('public', 'guild')"
    } else {
        "('public')"
    };
    let packs_sql = format!(
        "SELECT id, kind, name, tagline, item_count, downloads
         FROM community_packs
         WHERE guild_id = ?1 AND visibility IN {}
         ORDER BY downloads DESC, updated_at DESC
         LIMIT 20",
        vis_filter
    );
    let shared_packs: Vec<GuildSharedPackRow> = db
        .prepare(&packs_sql)
        .ok()
        .and_then(|mut st| {
            st.query_map(params![gid], |r| {
                Ok(GuildSharedPackRow {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    tagline: r.get(3)?,
                    item_count: r.get(4)?,
                    downloads: r.get(5)?,
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();

    let unique_bosses_killed = bosses.iter().filter(|b| b.kills > 0).count();
    let total_boss_kills: i64 = bosses.iter().map(|b| b.kills).sum();

    let recruitment: Option<serde_json::Value> = db
        .query_row(
            "SELECT title, role_tags, raid_times, loot_system, description, is_open, updated_at
             FROM guild_recruitment_posts
             WHERE guild_id = ?1
             LIMIT 1",
            params![gid],
            |r| {
                Ok(serde_json::json!({
                    "title": r.get::<_, String>(0)?,
                    "roleTags": r.get::<_, String>(1)?,
                    "raidTimes": r.get::<_, String>(2)?,
                    "lootSystem": r.get::<_, String>(3)?,
                    "description": r.get::<_, String>(4)?,
                    "isOpen": r.get::<_, i64>(5)? != 0,
                    "updatedAt": r.get::<_, i64>(6)?,
                }))
            },
        )
        .optional()
        .ok()
        .flatten();

    let mut seen_roster = std::collections::HashSet::<String>::new();
    let mut roster: Vec<serde_json::Value> = Vec::new();
    if let Ok(mut st) = db.prepare(
        "SELECT name, realm, realm_slug, level, class_name, spec_name, avg_item_level, COALESCE(avatar_url, '')
         FROM armory_characters
         WHERE flavor = ?1 AND LOWER(guild_name) = LOWER(?2)
         ORDER BY level DESC, avg_item_level DESC, name ASC
         LIMIT 120",
    ) {
        if let Ok(rows) = st.query_map(params![gflavor, gname], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, String>(7)?,
            ))
        }) {
            for (cname, crealm, rslug, lvl, cls, spec, ilvl, avatar_url) in rows.flatten() {
                let key = format!("{}:{}", crealm.to_ascii_lowercase(), cname.to_ascii_lowercase());
                if seen_roster.insert(key) {
                    roster.push(serde_json::json!({
                        "name": cname,
                        "realm": crealm,
                        "realmSlug": rslug,
                        "level": lvl,
                        "className": cls,
                        "specName": spec,
                        "avgItemLevel": ilvl,
                        "avatarUrl": avatar_url,
                        "kills": 0,
                        "hasArmory": true,
                    }));
                }
            }
        }
    }
    if let Ok(mut st) = db.prepare(
        "SELECT rk.char_name, rk.realm, rk.class_name, rk.spec_name, COUNT(*)
         FROM log_rankings rk
         JOIN log_reports r ON r.code = rk.report_code
         WHERE r.guild_id = ?1
         GROUP BY rk.char_lower, rk.realm
         ORDER BY COUNT(*) DESC, rk.char_name ASC
         LIMIT 120",
    ) {
        if let Ok(rows) = st.query_map(params![gid], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
            ))
        }) {
            for (cname, crealm, cls, spec, kills) in rows.flatten() {
                let key = format!("{}:{}", crealm.to_ascii_lowercase(), cname.to_ascii_lowercase());
                if seen_roster.insert(key) {
                    let rslug = crealm
                        .trim()
                        .to_ascii_lowercase()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                        .split('-')
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("-");
                    roster.push(serde_json::json!({
                        "name": cname,
                        "realm": crealm,
                        "realmSlug": rslug,
                        "level": 0,
                        "className": cls,
                        "specName": spec,
                        "avgItemLevel": 0,
                        "kills": kills,
                        "hasArmory": false,
                    }));
                }
            }
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "guild": {
                "id": gid,
                "name": gname,
                "slug": gslug,
                "realm": grealm,
                "flavor": gflavor,
                "faction": gfaction,
                "memberCount": member_count,
                "createdAt": gcreated,
                "isMember": is_member,
                "uniqueBossesKilled": unique_bosses_killed,
                "totalBossKills": total_boss_kills,
            },
            "recruitment": recruitment,
            "roster": roster,
            "bosses": bosses,
            "recentReports": recent_reports,
            "sharedPacks": shared_packs,
        })),
    )
        .into_response()
}

pub async fn create_guild(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateGuildRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to create a guild." })),
        )
            .into_response();
    };
    match create_guild_in_db(&db, &user, req, now_secs()) {
        Ok(g) => (StatusCode::OK, Json(serde_json::to_value(g).unwrap())).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn join_guild(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<JoinGuildRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to join a guild." })),
        )
            .into_response();
    };
    match join_guild_by_invite_in_db(&db, &user, &req.invite_code, now_secs()) {
        Ok(g) => (StatusCode::OK, Json(serde_json::to_value(g).unwrap())).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn rotate_guild_invite(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(guild_id): AxumPath<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let role: Option<String> = db
        .query_row(
            "SELECT role FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
            params![guild_id, user.id],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);
    if !matches!(role.as_deref(), Some("owner") | Some("officer")) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the Guild Master or Officers can rotate the invite code." })),
        )
            .into_response();
    }
    let next_code = format!("lfg_{}", random_hex(8));
    let _ = db.execute(
        "UPDATE guilds SET invite_code = ?1 WHERE id = ?2",
        params![next_code, guild_id],
    );
    (
        StatusCode::OK,
        Json(serde_json::json!({ "inviteCode": next_code })),
    )
        .into_response()
}

pub async fn leave_guild(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(guild_id): AxumPath<i64>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let owner_uid: Option<i64> = db
        .query_row(
            "SELECT owner_user_id FROM guilds WHERE id = ?1",
            params![guild_id],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);
    let Some(owner) = owner_uid else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guild not found." })),
        )
            .into_response();
    };
    if owner == user.id {
        let _ = db.execute("DELETE FROM guild_members WHERE guild_id = ?1", params![guild_id]);
        let _ = db.execute("DELETE FROM guilds WHERE id = ?1", params![guild_id]);
    } else {
        let _ = db.execute(
            "DELETE FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
            params![guild_id, user.id],
        );
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

fn scrub_pack_payload_author(val: &mut Value) {
    if let Some(obj) = val.as_object_mut() {
        for key in ["author", "authorName", "author_name", "battletag"] {
            if obj.contains_key(key) {
                obj.insert(key.to_string(), Value::String(String::new()));
            }
        }
        for sub in ["pack", "meta"] {
            if let Some(sub_obj) = obj.get_mut(sub).and_then(Value::as_object_mut) {
                for key in ["author", "authorName", "author_name", "battletag"] {
                    if sub_obj.contains_key(key) {
                        sub_obj.insert(key.to_string(), Value::String(String::new()));
                    }
                }
            }
        }
    }
}

pub fn publish_pack_in_db(
    conn: &Connection,
    user: &AuthUser,
    mut req: PublishPackRequest,
    now: u64,
) -> Result<CommunityPackSummary, String> {
    scrub_pack_payload_author(&mut req.payload);
    let kind = req.kind.trim().to_ascii_lowercase();
    let item_count = validate_pack_payload(&kind, &req.payload)?;

    let name: String = req.name.trim().chars().take(80).collect();
    if name.is_empty() {
        return Err("Pack name is required.".to_string());
    }
    let tagline: String = {
        let t: String = req.tagline.trim().chars().take(160).collect();
        if t.is_empty() {
            if kind == "addon" {
                format!("{} curated addons", item_count)
            } else {
                format!("{} leveling steps", item_count)
            }
        } else {
            t
        }
    };
    let description: String = req.description.trim().chars().take(2_000).collect();
    let flavor = sanitize_part(&req.flavor, 32);
    let faction = {
        let f = sanitize_part(&req.faction, 16);
        if matches!(f.as_str(), "horde" | "alliance" | "all") {
            f
        } else {
            "all".to_string()
        }
    };
    let version: String = {
        let v: String = req
            .version
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(24)
            .collect();
        if v.is_empty() {
            "1.0.0".to_string()
        } else {
            v
        }
    };
    let norm_tags = normalize_tags(&req.tags);
    let tags_csv = norm_tags.join(",");
    let slug = slugify(&name);
    let visibility = normalize_visibility(req.visibility.as_deref());
    let guild_id = if visibility == "guild" {
        let gid = req
            .guild_id
            .ok_or_else(|| "Select a guild when publishing with Guild visibility.".to_string())?;
        if !is_guild_member(conn, gid, user.id) {
            return Err("You are not a member of the selected guild.".to_string());
        }
        Some(gid)
    } else {
        None
    };

    let json_bytes = serde_json::to_vec(&req.payload)
        .map_err(|e| format!("Failed serializing pack payload: {}", e))?;
    let gz = gzip_bytes(&json_bytes)?;

    // Check if updating an existing pack owned by this user (by explicit id or (author_user_id, kind, slug))
    let existing_id: Option<String> = if let Some(explicit_id) = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match conn
            .query_row(
                "SELECT author_user_id FROM community_packs WHERE id = ?1",
                params![explicit_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        {
            Some(owner_id) if owner_id == user.id => Some(explicit_id.to_string()),
            // If explicit_id belongs to someone else (e.g. forking another author's pack!), fall through and create a new pack under `user`!
            _ => None,
        }
    } else {
        None
    }
    .or_else(|| {
        conn.query_row(
            "SELECT id FROM community_packs WHERE author_user_id = ?1 AND kind = ?2 AND slug = ?3",
            params![user.id, kind, slug],
            |r| r.get::<_, String>(0),
        )
        .ok()
    });

    let pack_id = if let Some(eid) = existing_id {
        // Ensure slug update doesn't collide with another pack by the same author
        let effective_slug = if conn
            .query_row(
                "SELECT id FROM community_packs WHERE author_user_id = ?1 AND kind = ?2 AND slug = ?3 AND id != ?4",
                params![user.id, kind, slug, eid],
                |r| r.get::<_, String>(0),
            )
            .is_ok()
        {
            format!("{}-{}", slug, &random_hex(2))
        } else {
            slug
        };
        conn.execute(
            "UPDATE community_packs
             SET slug = ?1, author_name = ?2, name = ?3, tagline = ?4, description = ?5,
                 flavor = ?6, faction = ?7, version = ?8, tags = ?9, item_count = ?10,
                 payload_gz = ?11, updated_at = ?12, visibility = ?13, guild_id = ?14
             WHERE id = ?15 AND author_user_id = ?16",
            params![
                effective_slug,
                user.battletag,
                name,
                tagline,
                description,
                flavor,
                faction,
                version,
                tags_csv,
                item_count as i64,
                gz,
                now as i64,
                visibility,
                guild_id,
                eid,
                user.id
            ],
        )
        .map_err(|e| format!("Failed updating pack: {}", e))?;
        eid
    } else {
        let new_id = format!(
            "{}-{}-{}",
            if kind == "addon" { "ap" } else { "lp" },
            &slug[..slug.len().min(20)].trim_end_matches('-'),
            random_hex(3)
        );
        conn.execute(
            "INSERT INTO community_packs (
                id, kind, slug, author_user_id, author_name, name, tagline, description,
                flavor, faction, version, tags, item_count, downloads, payload_gz,
                created_at, updated_at, visibility, guild_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0, ?14, ?15, ?15, ?16, ?17)",
            params![
                new_id,
                kind,
                slug,
                user.id,
                user.battletag,
                name,
                tagline,
                description,
                flavor,
                faction,
                version,
                tags_csv,
                item_count as i64,
                gz,
                now as i64,
                visibility,
                guild_id
            ],
        )
        .map_err(|e| format!("Failed inserting pack: {}", e))?;
        new_id
    };

    conn.query_row(
        "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                p.visibility, p.guild_id, g.name
         FROM community_packs p
         LEFT JOIN guilds g ON g.id = p.guild_id
         WHERE p.id = ?1",
        params![pack_id],
        |r| row_to_summary(r, Some(user.id)),
    )
    .map_err(|e| format!("Failed reading saved pack: {}", e))
}

pub fn query_packs_in_db(
    conn: &Connection,
    q: &ListPacksQuery,
    viewer: Option<&AuthUser>,
) -> CommunityPackListResponse {
    let mut where_clauses: Vec<String> = Vec::new();
    let mut bind_vals: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(kind) = q.kind.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        where_clauses.push("p.kind = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(kind.to_ascii_lowercase()));
    }
    if let Some(fl) = q.flavor.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        where_clauses.push("p.flavor = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(sanitize_part(fl, 32)));
    }
    if let Some(fac) = q.faction.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        where_clauses.push("(p.faction = ? OR p.faction = 'all')".to_string());
        bind_vals.push(rusqlite::types::Value::Text(sanitize_part(fac, 16)));
    }

    let scope = if q.mine == Some(true) {
        "mine"
    } else {
        q.scope.as_deref().map(str::trim).unwrap_or("public")
    };

    match scope {
        "mine" => {
            if let Some(u) = viewer {
                where_clauses.push("p.author_user_id = ?".to_string());
                bind_vals.push(rusqlite::types::Value::Integer(u.id));
            } else {
                return CommunityPackListResponse {
                    total: 0,
                    packs: Vec::new(),
                };
            }
        }
        "guild" => {
            let Some(u) = viewer else {
                return CommunityPackListResponse {
                    total: 0,
                    packs: Vec::new(),
                };
            };
            let gids = user_guild_ids(conn, u.id);
            if gids.is_empty() {
                return CommunityPackListResponse {
                    total: 0,
                    packs: Vec::new(),
                };
            }
            if let Some(req_gid) = q.guild_id {
                if !gids.contains(&req_gid) {
                    return CommunityPackListResponse {
                        total: 0,
                        packs: Vec::new(),
                    };
                }
                where_clauses.push("p.visibility = 'guild' AND p.guild_id = ?".to_string());
                bind_vals.push(rusqlite::types::Value::Integer(req_gid));
            } else {
                let placeholders = vec!["?"; gids.len()].join(",");
                where_clauses.push(format!(
                    "p.visibility = 'guild' AND p.guild_id IN ({})",
                    placeholders
                ));
                for gid in gids {
                    bind_vals.push(rusqlite::types::Value::Integer(gid));
                }
            }
        }
        _ => {
            where_clauses.push("p.visibility = 'public'".to_string());
        }
    }

    if let Some(search) = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        for term in search.split_whitespace().take(6) {
            let pat = format!("%{}%", term.to_ascii_lowercase());
            where_clauses.push(
                "(LOWER(p.name) LIKE ? OR LOWER(p.tagline) LIKE ? OR LOWER(p.description) LIKE ? OR LOWER(p.tags) LIKE ?)"
                    .to_string(),
            );
            for _ in 0..4 {
                bind_vals.push(rusqlite::types::Value::Text(pat.clone()));
            }
        }
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let order_sql = match q.sort.as_deref().unwrap_or("popular") {
        "recent" | "new" => "ORDER BY p.updated_at DESC, p.downloads DESC",
        "name" => "ORDER BY LOWER(p.name) ASC",
        _ => "ORDER BY p.downloads DESC, p.updated_at DESC",
    };

    let count_sql = format!("SELECT COUNT(*) FROM community_packs p {}", where_sql);
    let total: i64 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(bind_vals.iter()),
            |r| r.get(0),
        )
        .unwrap_or(0);

    let limit = q.limit.unwrap_or(50).clamp(1, 200) as i64;
    let offset = q.offset.unwrap_or(0) as i64;
    bind_vals.push(rusqlite::types::Value::Integer(limit));
    bind_vals.push(rusqlite::types::Value::Integer(offset));

    let list_sql = format!(
        "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                p.visibility, p.guild_id, g.name
         FROM community_packs p
         LEFT JOIN guilds g ON g.id = p.guild_id
         {}
         {}
         LIMIT ? OFFSET ?",
        where_sql, order_sql
    );

    let viewer_uid = viewer.map(|u| u.id);
    let mut packs = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&list_sql) {
        if let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(bind_vals.iter()), |r| {
            row_to_summary(r, viewer_uid)
        }) {
            packs.extend(rows.flatten());
        }
    }

    CommunityPackListResponse { total, packs }
}

pub fn get_pack_detail_in_db(
    conn: &Connection,
    pack_id: &str,
    increment_downloads: bool,
    viewer_uid: Option<i64>,
) -> Result<Option<CommunityPackDetail>, String> {
    let row: Option<(CommunityPackSummary, Vec<u8>)> = conn
        .query_row(
            "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                    p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                    p.visibility, p.guild_id, g.name, p.payload_gz
             FROM community_packs p
             LEFT JOIN guilds g ON g.id = p.guild_id
             WHERE p.id = ?1",
            params![pack_id],
            |r| {
                let summary = row_to_summary(r, viewer_uid)?;
                let gz: Vec<u8> = r.get(19)?;
                Ok((summary, gz))
            },
        )
        .optional()
        .map_err(|e| format!("DB query failed: {}", e))?;

    let Some((mut summary, gz)) = row else {
        return Ok(None);
    };

    if !can_access_shared_item(
        conn,
        &summary.visibility,
        Some(summary.author_user_id),
        summary.guild_id,
        viewer_uid,
    ) {
        return Err("FORBIDDEN:This pack is restricted to its author or guild members.".to_string());
    }

    if increment_downloads {
        let _ = conn.execute(
            "UPDATE community_packs SET downloads = downloads + 1 WHERE id = ?1",
            params![pack_id],
        );
        summary.downloads += 1;
    }

    let raw = gunzip_bytes(&gz)?;
    let mut payload: Value = serde_json::from_slice(&raw)
        .map_err(|e| format!("Corrupt pack payload JSON: {}", e))?;
    scrub_pack_payload_author(&mut payload);

    Ok(Some(CommunityPackDetail {
        pack: summary,
        payload,
    }))
}

pub async fn list_community_packs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListPacksQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let viewer = authenticate_headers(&db, &headers);
    Json(query_packs_in_db(&db, &q, viewer.as_ref()))
}

pub async fn get_community_pack(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Query(q): Query<GetPackQuery>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let viewer_uid = authenticate_headers(&db, &headers).map(|u| u.id);
    match get_pack_detail_in_db(&db, pack_id.trim(), q.preview != Some(true), viewer_uid) {
        Ok(Some(detail)) => (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Community pack not found." })),
        )
            .into_response(),
        Err(e) if e.starts_with("FORBIDDEN:") => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e.trim_start_matches("FORBIDDEN:") })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn publish_community_pack(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PublishPackRequest>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with your Battle.net account to publish or update packs."
            })),
        )
            .into_response();
    };

    match publish_pack_in_db(&db, &user, req, now_secs()) {
        Ok(summary) => (
            StatusCode::OK,
            Json(serde_json::to_value(summary).unwrap()),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn delete_community_pack(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> impl IntoResponse {
    let db = state.db.lock().unwrap();
    let Some(user) = authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    let owner: Option<i64> = db
        .query_row(
            "SELECT author_user_id FROM community_packs WHERE id = ?1",
            params![pack_id.trim()],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);

    match owner {
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Pack not found." })),
        )
            .into_response(),
        Some(uid) if uid != user.id => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "You can only delete packs published under your own Battle.net account." })),
        )
            .into_response(),
        Some(_) => {
            let _ = db.execute(
                "DELETE FROM community_packs WHERE id = ?1 AND author_user_id = ?2",
                params![pack_id.trim(), user.id],
            );
            (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bnet_user_sessions_and_addon_plus_leveling_packs_lifecycle() {
        let conn = Connection::open_in_memory().unwrap();
        init_auth_and_packs_tables(&conn).unwrap();

        let (u1, tok1) =
            upsert_bnet_user_and_session(&conn, "bnet-1001", "Thrall#1234", 1_700_000_000).unwrap();
        let (u2, _tok2) =
            upsert_bnet_user_and_session(&conn, "bnet-2002", "Sylvanas#9999", 1_700_000_000)
                .unwrap();

        let authed = authenticate_token(&conn, &tok1, 1_700_000_100).unwrap();
        assert_eq!(authed.battletag, "Thrall#1234");
        assert!(authenticate_token(&conn, "lf_bogus", 1_700_000_100).is_none());

        // Publish Addon Pack under u1
        let addon_summary = publish_pack_in_db(
            &conn,
            &u1,
            PublishPackRequest {
                id: None,
                kind: "addon".into(),
                name: "WoW Forever Raid & Leveling UI".into(),
                tagline: "Essential Forever addons".into(),
                description: "Questie + BetterBags + DBM".into(),
                flavor: "forever".into(),
                faction: "all".into(),
                version: "1.0.0".into(),
                tags: vec!["Forever".into(), "Raiding".into()],
                visibility: None,
                guild_id: None,
                payload: serde_json::json!({
                    "version": 1,
                    "flavor": "forever",
                    "addons": [
                        { "provider": "git_hub", "externalId": "Questie/Questie", "name": "Questie" },
                        { "provider": "git_hub", "externalId": "Cidan/BetterBags", "name": "BetterBags" }
                    ]
                }),
            },
            1_700_000_200,
        )
        .unwrap();
        assert_eq!(addon_summary.item_count, 2);
        assert!(addon_summary.author_name.is_empty());
        assert!(!addon_summary.tagline.contains('#'));
        assert!(addon_summary.is_owner);

        // Publish Leveling Pack under u1
        let lvl_summary = publish_pack_in_db(
            &conn,
            &u1,
            PublishPackRequest {
                id: None,
                kind: "leveling".into(),
                name: "Horde 1-60 Hyjal Rush".into(),
                tagline: "Lv 57 Mount Hyjal speed route".into(),
                description: "Full 1-60 Forever route".into(),
                flavor: "forever".into(),
                faction: "horde".into(),
                version: "1.2.0".into(),
                tags: vec!["horde".into(), "hyjal".into(), "speedrun".into()],
                visibility: None,
                guild_id: None,
                payload: serde_json::json!({
                    "format": "liteforge-leveling-pack",
                    "dataset": {
                        "id": "forever-session-1",
                        "title": "Horde 1-60 Hyjal Rush",
                        "chapters": [{ "id": "opening", "title": "Opening" }],
                        "paths": [],
                        "classGuides": [],
                        "steps": [
                            { "id": "s1-0001", "text": "Accept quest", "section": "Start", "category": "accept", "secondaryCategories": [], "conditions": [], "noteLabel": "" }
                        ]
                    }
                }),
            },
            1_700_000_300,
        )
        .unwrap();
        assert_eq!(lvl_summary.item_count, 1);

        // Download increments downloads counter and roundtrips gzipped payload
        let detail = get_pack_detail_in_db(&conn, &lvl_summary.id, true, Some(u2.id))
            .unwrap()
            .unwrap();
        assert_eq!(detail.pack.downloads, 1);
        assert!(!detail.pack.is_owner);
        assert_eq!(
            detail.payload["dataset"]["title"],
            serde_json::json!("Horde 1-60 Hyjal Rush")
        );

        // Re-publishing same name/id by u1 updates in-place and preserves download count!
        let updated_lvl = publish_pack_in_db(
            &conn,
            &u1,
            PublishPackRequest {
                id: Some(lvl_summary.id.clone()),
                kind: "leveling".into(),
                name: "Horde 1-60 Hyjal Rush".into(),
                tagline: "Updated v1.3".into(),
                description: "".into(),
                flavor: "forever".into(),
                faction: "horde".into(),
                version: "1.3.0".into(),
                tags: vec!["hyjal".into()],
                visibility: None,
                guild_id: None,
                payload: detail.payload.clone(),
            },
            1_700_000_500,
        )
        .unwrap();
        assert_eq!(updated_lvl.id, lvl_summary.id);
        assert_eq!(updated_lvl.version, "1.3.0");
        assert_eq!(updated_lvl.downloads, 1);

        // If u2 forks u1's pack (passing u1's id), it creates a distinct pack owned by u2 rather than overwriting u1's!
        let forked = publish_pack_in_db(
            &conn,
            &u2,
            PublishPackRequest {
                id: Some(lvl_summary.id.clone()),
                kind: "leveling".into(),
                name: "Sylvanas Undead 1-60 Fork".into(),
                tagline: "Forsaken variant".into(),
                description: "".into(),
                flavor: "forever".into(),
                faction: "horde".into(),
                version: "1.0.0".into(),
                tags: vec!["undead".into()],
                visibility: None,
                guild_id: None,
                payload: detail.payload,
            },
            1_700_000_600,
        )
        .unwrap();
        assert_ne!(forked.id, lvl_summary.id);
        assert!(forked.author_name.is_empty());

        // Search filters by kind, query, and mine
        let search_hyjal = query_packs_in_db(
            &conn,
            &ListPacksQuery {
                kind: Some("leveling".into()),
                q: Some("hyjal".into()),
                ..Default::default()
            },
            Some(&u1),
        );
        assert_eq!(search_hyjal.total, 1);
        assert_eq!(search_hyjal.packs[0].id, lvl_summary.id);

        let u2_mine = query_packs_in_db(
            &conn,
            &ListPacksQuery {
                mine: Some(true),
                ..Default::default()
            },
            Some(&u2),
        );
        assert_eq!(u2_mine.total, 1);
        assert!(u2_mine.packs[0].author_name.is_empty());

        // Verify strict app callback allowlist & single-use exchange code
        assert_eq!(
            validate_app_callback_url("http://127.0.0.1:49210/auth/callback"),
            Some("http://127.0.0.1:49210/auth/callback".to_string())
        );
        assert_eq!(
            validate_app_callback_url("liteforge://auth/callback"),
            Some("liteforge://auth/callback".to_string())
        );
        assert_eq!(validate_app_callback_url("https://evil.example.com/cb"), None);
        assert_eq!(validate_app_callback_url("javascript:alert(1)"), None);

        let ex_code = issue_one_time_exchange_code(&conn, &tok1, 1_700_000_700).unwrap();
        let (ex_tok, ex_user) = consume_one_time_exchange_code(&conn, &ex_code, 1_700_000_710)
            .expect("consumes valid one-time exchange code");
        assert_eq!(ex_tok, tok1);
        assert_eq!(ex_user.battletag, u1.battletag);
        assert!(
            consume_one_time_exchange_code(&conn, &ex_code, 1_700_000_711).is_none(),
            "exchange code cannot be replayed"
        );

        // Verify browser `lf_session` cookie authenticates independently of Desktop Bearer token
        let now_live = now_secs();
        let web_cookie_tok = create_session_for_user(&conn, u1.id, now_live).unwrap();
        let mut cookie_headers = HeaderMap::new();
        cookie_headers.insert(
            header::COOKIE,
            format!("other=1; lf_session={}; theme=dark", web_cookie_tok)
                .parse()
                .unwrap(),
        );
        assert_eq!(
            extract_cookie_token(&cookie_headers),
            Some(web_cookie_tok.clone())
        );
        let cookie_user = authenticate_headers(&conn, &cookie_headers)
            .expect("Cookie lf_session authenticates Web user");
        assert_eq!(cookie_user.battletag, u1.battletag);

        // Verify Guild creation, invite join, and Public/Guild/Private pack access enforcement
        let (u3, _) =
            upsert_bnet_user_and_session(&conn, "bnet-3003", "Jaina#3333", 1_700_000_800).unwrap();
        let guild = create_guild_in_db(
            &conn,
            &u1,
            CreateGuildRequest {
                name: "Warsong Vanguard".into(),
                realm: "Forever".into(),
                flavor: "forever".into(),
                faction: "horde".into(),
            },
            1_700_000_810,
        )
        .unwrap();
        let invite_code = guild.invite_code.clone().unwrap();

        // u2 joins u1's guild via invite code; u3 is an outsider
        let joined =
            join_guild_by_invite_in_db(&conn, &u2, &invite_code, 1_700_000_820).unwrap();
        assert_eq!(joined.id, guild.id);
        assert_eq!(joined.member_count, 2);

        let guild_pack = publish_pack_in_db(
            &conn,
            &u1,
            PublishPackRequest {
                id: None,
                kind: "addon".into(),
                name: "Warsong Mandatory Raid Addons".into(),
                tagline: "Guild raid core".into(),
                description: "".into(),
                flavor: "forever".into(),
                faction: "horde".into(),
                version: "1.0.0".into(),
                tags: vec![],
                visibility: Some("guild".into()),
                guild_id: Some(guild.id),
                payload: serde_json::json!({
                    "version": 1,
                    "flavor": "forever",
                    "addons": [{ "provider": "git_hub", "externalId": "Questie/Questie", "name": "Questie" }]
                }),
            },
            1_700_000_830,
        )
        .unwrap();
        assert_eq!(guild_pack.visibility, "guild");
        assert_eq!(guild_pack.guild_name.as_deref(), Some("Warsong Vanguard"));

        // Guild pack NEVER leaks into public directory
        let pub_list = query_packs_in_db(&conn, &ListPacksQuery::default(), None);
        assert!(!pub_list.packs.iter().any(|p| p.id == guild_pack.id));

        // Guild member u2 CAN list and download guild pack; outsider u3 gets FORBIDDEN
        let g_list = query_packs_in_db(
            &conn,
            &ListPacksQuery {
                scope: Some("guild".into()),
                ..Default::default()
            },
            Some(&u2),
        );
        assert_eq!(g_list.total, 1);
        assert!(get_pack_detail_in_db(&conn, &guild_pack.id, false, Some(u2.id)).is_ok());
        assert!(get_pack_detail_in_db(&conn, &guild_pack.id, false, Some(u3.id)).is_err());
        assert!(get_pack_detail_in_db(&conn, &guild_pack.id, false, None).is_err());

        // Verify `has_wow_profile_scope` tracks unexpired `wow.profile` tokens accurately
        let authed_before = authenticate_headers(&conn, &cookie_headers).unwrap();
        assert!(
            !authed_before.has_wow_profile_scope,
            "user without wow.profile token reports has_wow_profile_scope = false"
        );
        conn.execute(
            "UPDATE users SET bnet_access_token = 'bnet_tok_123', bnet_token_expires_at = ?1, bnet_token_scope = 'wow.profile openid' WHERE id = ?2",
            params![(now_live + 3600) as i64, u1.id],
        )
        .unwrap();
        let authed_after = authenticate_headers(&conn, &cookie_headers).unwrap();
        assert!(
            authed_after.has_wow_profile_scope,
            "user with active wow.profile token reports has_wow_profile_scope = true"
        );

        let q_force = ServerLoginPageQuery {
            force: Some("1".into()),
            ..Default::default()
        };
        assert!(q_force.force_reauth());
    }
}
