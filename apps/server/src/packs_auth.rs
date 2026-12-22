use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect},
    Json,
};
use base64::Engine;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::sync::Arc;
use tokio_postgres::{types::ToSql, Client, Row};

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
    crate::security::validate_relative_return_to(raw, "/")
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

pub async fn issue_one_time_exchange_code(
    client: &Client,
    session_token: &str,
    now: u64,
) -> Result<String, String> {
    let now_i64 = now as i64;
    let _ = client
        .execute(
            "DELETE FROM oauth_exchange_codes WHERE expires_at < $1",
            &[&now_i64],
        )
        .await;
    let code = format!("lfc_{}", random_hex(24));
    let code_hash = sha256_hex(&code);
    let expires_at = (now + EXCHANGE_CODE_TTL_SECS) as i64;
    client
        .execute(
            "INSERT INTO oauth_exchange_codes (code_hash, session_tok, created_at, expires_at)
             VALUES ($1, $2, $3, $4)",
            &[&code_hash, &session_token, &now_i64, &expires_at],
        )
        .await
        .map_err(|e| format!("Failed issuing exchange code: {}", crate::pg::fmt_pg_err(&e)))?;
    Ok(code)
}

pub async fn consume_one_time_exchange_code(
    client: &Client,
    raw_code: &str,
    now: u64,
) -> Option<(String, AuthUser)> {
    let clean = raw_code.trim();
    if clean.is_empty() {
        return None;
    }
    let code_hash = sha256_hex(clean);
    let row: Option<(String, i64)> = client
        .query_opt(
            "SELECT session_tok, expires_at FROM oauth_exchange_codes WHERE code_hash = $1",
            &[&code_hash],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get(0), r.get(1)));
    // Always delete immediately so every code is strictly single-use
    let _ = client
        .execute(
            "DELETE FROM oauth_exchange_codes WHERE code_hash = $1",
            &[&code_hash],
        )
        .await;
    let (tok, exp) = row?;
    if exp < now as i64 {
        return None;
    }
    let user = authenticate_token(client, &tok, now).await?;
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

pub async fn create_session_for_user(
    client: &Client,
    user_id: i64,
    now: u64,
) -> Result<String, String> {
    let raw_token = format!("lf_{}", random_hex(32));
    let token_hash = sha256_hex(&raw_token);
    let now_i64 = now as i64;
    let expires_at = (now + SESSION_TTL_SECS) as i64;
    client
        .execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
             VALUES ($1, $2, $3, $4)",
            &[&token_hash, &user_id, &now_i64, &expires_at],
        )
        .await
        .map_err(|e| format!("Failed creating session: {}", crate::pg::fmt_pg_err(&e)))?;
    Ok(raw_token)
}

pub async fn authenticate_token(client: &Client, raw_token: &str, now: u64) -> Option<AuthUser> {
    let hash = sha256_hex(raw_token);
    let now_i64 = now as i64;
    let r = client
        .query_opt(
            "SELECT u.id, u.bnet_sub, u.battletag, u.created_at,
                    (u.bnet_access_token IS NOT NULL AND u.bnet_access_token <> ''
                     AND (COALESCE(u.bnet_token_expires_at, 0) = 0 OR u.bnet_token_expires_at > $2)
                     AND COALESCE(u.bnet_token_scope, '') LIKE '%wow.profile%')
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = $1 AND s.expires_at > $2
             LIMIT 1",
            &[&hash, &now_i64],
        )
        .await
        .ok()
        .flatten()?;
    Some(AuthUser {
        id: r.get(0),
        bnet_sub: r.get(1),
        battletag: r.get(2),
        created_at: r.get(3),
        has_wow_profile_scope: r.get(4),
    })
}

pub async fn authenticate_headers(client: &Client, headers: &HeaderMap) -> Option<AuthUser> {
    let now = now_secs();
    if let Some(bearer) = extract_bearer_token(headers) {
        if let Some(u) = authenticate_token(client, &bearer, now).await {
            return Some(u);
        }
    }
    if let Some(cookie_tok) = extract_cookie_token(headers) {
        if let Some(u) = authenticate_token(client, &cookie_tok, now).await {
            return Some(u);
        }
    }
    None
}

pub async fn upsert_bnet_user_and_session(
    client: &Client,
    bnet_sub: &str,
    battletag: &str,
    now: u64,
) -> Result<(AuthUser, String), String> {
    let clean_sub = bnet_sub.trim();
    if clean_sub.is_empty() {
        return Err("Missing Battle.net account subject".to_string());
    }
    let clean_tag = battletag.trim();
    let display_tag: String = if clean_tag.is_empty() {
        format!("Adventurer#{}", &clean_sub[..clean_sub.len().min(4)])
    } else {
        clean_tag.chars().take(48).collect()
    };
    let now_i64 = now as i64;

    let r = client
        .query_one(
            "INSERT INTO users (bnet_sub, battletag, created_at, last_login_at)
             VALUES ($1, $2, $3, $3)
             ON CONFLICT (bnet_sub) DO UPDATE SET
                 battletag = EXCLUDED.battletag,
                 last_login_at = EXCLUDED.last_login_at
             RETURNING id, bnet_sub, battletag, created_at,
                       (bnet_access_token IS NOT NULL AND bnet_access_token <> ''
                        AND (COALESCE(bnet_token_expires_at, 0) = 0 OR bnet_token_expires_at > $3)
                        AND COALESCE(bnet_token_scope, '') LIKE '%wow.profile%')",
            &[&clean_sub, &display_tag, &now_i64],
        )
        .await
        .map_err(|e| format!("Failed saving user: {}", crate::pg::fmt_pg_err(&e)))?;

    let user = AuthUser {
        id: r.get(0),
        bnet_sub: r.get(1),
        battletag: r.get(2),
        created_at: r.get(3),
        has_wow_profile_scope: r.get(4),
    };

    let raw_token = create_session_for_user(client, user.id, now).await?;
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct NormalizedBnetAuthParams {
    app_callback: Option<String>,
    app_state: Option<String>,
    return_to: String,
}

fn normalize_bnet_auth_params(q: &ServerLoginPageQuery) -> NormalizedBnetAuthParams {
    let app_callback = q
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
        })
        .filter(|s| !s.is_empty());
    let return_to = validate_web_return_to(q.return_to.as_deref());
    NormalizedBnetAuthParams {
        app_callback,
        app_state,
        return_to,
    }
}

/// Canonical Battle.net OAuth entrypoint shared by direct Web sign-in and the Desktop `/auth/login` page.
fn build_bnet_authorize_href(params: &NormalizedBnetAuthParams) -> String {
    append_query_params(
        "/api/v1/auth/bnet/authorize",
        &[
            ("app_callback", params.app_callback.as_deref().unwrap_or("")),
            ("state", params.app_state.as_deref().unwrap_or("")),
            ("return_to", &params.return_to),
        ],
    )
}

fn build_blizzard_oauth_authorize_url(
    client_id: &str,
    oauth_state: &str,
    server_callback: &str,
) -> String {
    format!(
        "{}/authorize?client_id={}&scope=openid%20wow.profile&state={}&redirect_uri={}&response_type=code",
        BNET_OAUTH_BASE,
        url_encode(client_id),
        url_encode(oauth_state),
        url_encode(server_callback)
    )
}

/// Hosted Desktop Login Page (`GET /auth/login`):
/// The LiteForge Desktop App sends users here with `?app_callback=...&state=...` so an already
/// signed-in browser session can auto-SSO back to Desktop or render the Desktop sign-in page.
/// Direct Web visitors without `app_callback` are redirected straight into Battle.net OAuth
/// (or back to `return_to` if already signed in) via the same centralized authorize link.
pub async fn serve_bnet_login_page(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ServerLoginPageQuery>,
) -> impl IntoResponse {
    let configured = server_bnet_credentials().is_some();
    let params = normalize_bnet_auth_params(&q);
    let authorize_href = build_bnet_authorize_href(&params);

    // Instant SSO vs. Direct Scope Upgrade:
    // - If the browser already has a valid `lf_session` cookie AND already holds an active
    //   `wow.profile` Battle.net token (and `force` was not requested), complete SSO immediately.
    // - If the browser has a valid `lf_session` cookie WITHOUT `wow.profile` scope (or `force=1`),
    //   jump straight to `/api/v1/auth/bnet/authorize` so re-authorization works in 1 click
    //   instead of bouncing back to `return_to` in a no-op SSO loop.
    if let Some(client) = crate::pg::get_client().await {
        let now = now_secs();
        let existing_user = authenticate_headers(&client, &headers).await;

        if let Some(user) = existing_user {
            if !q.force_reauth() && user.has_wow_profile_scope {
                if let Some(app_cb) = params.app_callback.as_deref() {
                    let maybe_ex_code = match create_session_for_user(&client, user.id, now).await {
                        Ok(tok) => issue_one_time_exchange_code(&client, &tok, now).await.ok(),
                        Err(_) => None,
                    };
                    if let Some(ex_code) = maybe_ex_code {
                        let target = append_query_params(
                            app_cb,
                            &[
                                ("code", &ex_code),
                                ("state", params.app_state.as_deref().unwrap_or("")),
                            ],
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
                return Redirect::to(&params.return_to).into_response();
            }

            if configured {
                return Redirect::to(&authorize_href).into_response();
            }
        }
    }

    // The hosted `/auth/login` interstitial page is only needed for the Desktop App
    // (`app_callback` present). Web requests jump straight into Battle.net OAuth.
    if params.app_callback.is_none() && configured {
        return Redirect::to(&authorize_href).into_response();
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
    State(_state): State<Arc<AppState>>,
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

    let params = normalize_bnet_auth_params(&q);
    let app_cb = params.app_callback;
    let app_state = params.app_state;
    let return_to = Some(params.return_to);

    let region = "us".to_string();

    let oauth_state = random_hex(24);
    let poll_token = random_hex(32);
    let poll_hash = sha256_hex(&poll_token);
    let now = now_secs() as i64;
    let expires_at = now + OAUTH_PENDING_TTL_SECS as i64;

    let Some(client) = crate::pg::get_client().await else {
        return render_oauth_result_html(
            false,
            "Failed Starting Battle.net Sign-In",
            "Database unavailable. Please try again in a moment.",
            None,
        )
        .into_response();
    };
    let _ = crate::db::packs_repo::delete_expired_oauth_pending(&client, now).await;
    if let Err(e) = client
        .execute(
            "INSERT INTO oauth_pending (
                state, poll_hash, redirect_uri, bnet_region,
                app_callback, app_state, return_to, created_at, expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            &[
                &oauth_state,
                &poll_hash,
                &server_callback,
                &region,
                &app_cb,
                &app_state,
                &return_to,
                &now,
                &expires_at,
            ],
        )
        .await
    {
        return render_oauth_result_html(
            false,
            "Failed Starting Battle.net Sign-In",
            &format!("Database error: {}", crate::pg::fmt_pg_err(&e)),
            None,
        )
        .into_response();
    }

    let authorize_url =
        build_blizzard_oauth_authorize_url(&client_id, &oauth_state, &server_callback);

    Redirect::to(&authorize_url).into_response()
}

/// JSON start endpoint (`POST /api/v1/auth/bnet/start`) kept for backwards compatibility
/// with older desktop builds while returning the hosted `/auth/login` server URL and never
/// accepting client-side Client IDs or Secrets.
pub async fn start_bnet_oauth(
    State(_state): State<Arc<AppState>>,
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
    let now = now_secs() as i64;
    let expires_at = now + OAUTH_PENDING_TTL_SECS as i64;

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let _ = crate::db::packs_repo::delete_expired_oauth_pending(&client, now).await;
    if let Err(e) = client
        .execute(
            "INSERT INTO oauth_pending (
                state, poll_hash, redirect_uri, bnet_region,
                app_callback, app_state, created_at, expires_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                &oauth_state,
                &poll_hash,
                &callback_url,
                &region,
                &app_cb,
                &app_state,
                &now,
                &expires_at,
            ],
        )
        .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed starting OAuth flow: {}", crate::pg::fmt_pg_err(&e)) })),
        )
            .into_response();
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
        let raw_js_dl = serde_json::to_string(dl).unwrap_or_else(|_| "\"/\"".to_string());
        let js_dl = crate::security::escape_json_for_script_tag(&raw_js_dl);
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

async fn record_oauth_error_and_respond(
    state_key: &str,
    msg: String,
    title: &str,
    app_callback: Option<&str>,
    app_state: Option<&str>,
) -> axum::response::Response {
    if let Some(client) = crate::pg::get_client().await {
        let _ = client
            .execute(
                "UPDATE oauth_pending SET error_msg = $1 WHERE state = $2",
                &[&msg, &state_key],
            )
            .await;
    }
    if let Some(cb) = app_callback.and_then(validate_app_callback_url) {
        let st = app_state.unwrap_or("");
        if cb.starts_with("http://127.0.0.1:") || cb.starts_with("http://localhost:") {
            let err_redirect = append_query_params(&cb, &[("error", &msg), ("state", st)]);
            return Redirect::to(&err_redirect).into_response();
        }
    }
    render_oauth_result_html(false, title, &msg, None).into_response()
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

    let now = now_secs() as i64;
    let pending_row: Option<(String, String, Option<String>, Option<String>, Option<String>)> = {
        let Some(client) = crate::pg::get_client().await else {
            return render_oauth_result_html(
                false,
                "Database Unavailable",
                "LiteForge database is temporarily unavailable. Please try signing in again.",
                None,
            )
            .into_response();
        };
        client
            .query_opt(
                "SELECT redirect_uri, bnet_region, app_callback, app_state, return_to
                 FROM oauth_pending
                 WHERE state = $1 AND expires_at >= $2 AND issued_token IS NULL",
                &[&state_key, &now],
            )
            .await
            .ok()
            .flatten()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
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

    if let Some(err) = q.error.as_deref() {
        let msg = q
            .error_description
            .as_deref()
            .unwrap_or(err)
            .chars()
            .take(200)
            .collect::<String>();
        return record_oauth_error_and_respond(
            state_key,
            msg,
            "Battle.net Authorization Declined",
            app_callback.as_deref(),
            app_state.as_deref(),
        )
        .await;
    }

    let Some(code) = q.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return record_oauth_error_and_respond(
            state_key,
            "Battle.net did not return an authorization code.".to_string(),
            "Missing Authorization Code",
            app_callback.as_deref(),
            app_state.as_deref(),
        )
        .await;
    };

    let Some((client_id, client_secret)) = server_bnet_credentials() else {
        return record_oauth_error_and_respond(
            state_key,
            "Battle.net client credentials are missing on the server.".to_string(),
            "Server OAuth Not Configured",
            app_callback.as_deref(),
            app_state.as_deref(),
        )
        .await;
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
                tok.scope
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "openid wow.profile".to_string()),
            ),
            Err(e) => {
                return record_oauth_error_and_respond(
                    state_key,
                    format!("Invalid token response from Battle.net: {}", e),
                    "Battle.net Token Error",
                    app_callback.as_deref(),
                    app_state.as_deref(),
                )
                .await;
            }
        },
        Ok(resp) => {
            let status = resp.status();
            let body_txt = resp.text().await.unwrap_or_default();
            return record_oauth_error_and_respond(
                state_key,
                format!(
                    "Battle.net token exchange failed ({}): {}",
                    status,
                    body_txt.chars().take(160).collect::<String>()
                ),
                "Battle.net Token Exchange Failed",
                app_callback.as_deref(),
                app_state.as_deref(),
            )
            .await;
        }
        Err(e) => {
            return record_oauth_error_and_respond(
                state_key,
                format!("Failed reaching Battle.net OAuth service: {}", e),
                "Battle.net Connection Error",
                app_callback.as_deref(),
                app_state.as_deref(),
            )
            .await;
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
                return record_oauth_error_and_respond(
                    state_key,
                    format!("Failed reading Battle.net profile: {}", e),
                    "Battle.net Profile Error",
                    app_callback.as_deref(),
                    app_state.as_deref(),
                )
                .await;
            }
        },
        Ok(resp) => {
            return record_oauth_error_and_respond(
                state_key,
                format!("Battle.net userinfo returned HTTP {}", resp.status()),
                "Battle.net Profile Failed",
                app_callback.as_deref(),
                app_state.as_deref(),
            )
            .await;
        }
        Err(e) => {
            return record_oauth_error_and_respond(
                state_key,
                format!("Failed reaching Battle.net userinfo: {}", e),
                "Battle.net Connection Error",
                app_callback.as_deref(),
                app_state.as_deref(),
            )
            .await;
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
    let session_result: Result<(AuthUser, String, String), String> = {
        match crate::pg::get_client().await {
            Some(client) => {
                match upsert_bnet_user_and_session(&client, &bnet_sub, &battletag, now_done).await {
                    Ok((user, primary_token)) => {
                        let token_exp = (now_done + token_ttl) as i64;
                        let _ = client
                            .execute(
                                "UPDATE users SET bnet_access_token = $1, bnet_token_expires_at = $2, bnet_token_scope = $3 WHERE id = $4",
                                &[&access_token, &token_exp, &token_scope, &user.id],
                            )
                            .await;
                        let _ = client
                            .execute(
                                "UPDATE oauth_pending SET issued_token = $1 WHERE state = $2",
                                &[&primary_token, &state_key],
                            )
                            .await;
                        match issue_one_time_exchange_code(&client, &primary_token, now_done).await
                        {
                            Ok(ex_code) => {
                                // Mint an independent browser cookie session so signing out on Web doesn't revoke Desktop (or vice versa)
                                match create_session_for_user(&client, user.id, now_done).await {
                                    Ok(web_cookie_tok) => {
                                        let mut authed_user = user;
                                        authed_user.has_wow_profile_scope =
                                            token_scope.contains("wow.profile");
                                        Ok((authed_user, ex_code, web_cookie_tok))
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            Err(e) => Err(e),
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            None => Err("Database unavailable".to_string()),
        }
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

            // 2. Web App redirect on our server (when return_to was captured via direct `/api/v1/auth/bnet/authorize` or `/auth/login`).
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
        Err(e) => {
            record_oauth_error_and_respond(
                state_key,
                e,
                "Account Link Failed",
                app_callback.as_deref(),
                app_state.as_deref(),
            )
            .await
        }
    }
}

pub async fn exchange_auth_code(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ExchangeAuthCodeRequest>,
) -> impl IntoResponse {
    let now = now_secs();
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match consume_one_time_exchange_code(&client, &req.code, now).await {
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let now = now_secs();
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Not signed in" })),
        )
            .into_response();
    };
    let res = match create_session_for_user(&client, user.id, now).await {
        Ok(web_tok) => issue_one_time_exchange_code(&client, &web_tok, now).await,
        Err(e) => Err(e),
    };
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
    State(_state): State<Arc<AppState>>,
    Query(q): Query<BnetPollQuery>,
) -> impl IntoResponse {
    let poll_hash = sha256_hex(q.poll_token.trim());
    let now = now_secs();
    let Some(client) = crate::pg::get_client().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(BnetPollResponse {
                status: "error".into(),
                token: None,
                user: None,
                error: Some("Database unavailable".into()),
            }),
        );
    };

    let row: Option<(Option<String>, Option<String>, i64)> = client
        .query_opt(
            "SELECT issued_token, error_msg, expires_at FROM oauth_pending WHERE poll_hash = $1",
            &[&poll_hash],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get(0), r.get(1), r.get(2)));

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
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&client, &poll_hash).await;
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
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&client, &poll_hash).await;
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
        let _ = crate::db::packs_repo::delete_oauth_pending_by_poll_hash(&client, &poll_hash).await;
        if let Some(user) = authenticate_token(&client, &tok, now).await {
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    // Distinguish transient DB unavailability (503) from invalid/expired sessions (401)
    // so clients never wipe a valid login during brief database hiccups.
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err((status, body)) => {
            return (
                status,
                [(header::CACHE_CONTROL, "private, no-store")],
                body,
            )
                .into_response();
        }
    };
    match authenticate_headers(&client, &headers).await {
        Some(user) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(serde_json::to_value(user).unwrap()),
        )
            .into_response(),
        None => (
            StatusCode::UNAUTHORIZED,
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(serde_json::json!({ "error": "Not signed in" })),
        )
            .into_response(),
    }
}

pub async fn logout_auth(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Some(client) = crate::pg::get_client().await {
        if let Some(tok) = extract_bearer_token(&headers) {
            let hash = sha256_hex(&tok);
            let _ = crate::db::packs_repo::delete_session_by_hash(&client, &hash).await;
        }
        if let Some(cookie_tok) = extract_cookie_token(&headers) {
            let hash = sha256_hex(&cookie_tok);
            let _ = crate::db::packs_repo::delete_session_by_hash(&client, &hash).await;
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

fn row_to_summary(r: &Row, viewer_user_id: Option<i64>) -> CommunityPackSummary {
    let author_uid: i64 = r.get(3);
    let tags_csv: String = r.get(11);
    let vis: String = r
        .get::<_, Option<String>>(16)
        .unwrap_or_else(|| "public".to_string());
    let gid: Option<i64> = r.get(17);
    let gname: Option<String> = r.get(18);
    CommunityPackSummary {
        id: r.get(0),
        kind: r.get(1),
        slug: r.get(2),
        author_user_id: author_uid,
        // Never expose uploader BattleTags on uploaded community packs.
        author_name: String::new(),
        name: r.get(5),
        tagline: r.get(6),
        description: r.get(7),
        flavor: r.get(8),
        faction: r.get(9),
        version: r.get(10),
        tags: parse_tags_csv(&tags_csv),
        item_count: r.get::<_, i32>(12) as i64,
        downloads: r.get(13),
        created_at: r.get(14),
        updated_at: r.get(15),
        is_owner: viewer_user_id == Some(author_uid),
        visibility: vis,
        guild_id: gid,
        guild_name: gname,
    }
}

// ============================================================================
// LiteForge Guilds & Shared Visibility Helpers
// ============================================================================

pub async fn is_guild_member(client: &Client, guild_id: i64, user_id: i64) -> bool {
    crate::db::packs_repo::is_guild_member(client, guild_id, user_id).await
}

pub async fn user_guild_ids(client: &Client, user_id: i64) -> Vec<i64> {
    client
        .query(
            "SELECT guild_id FROM guild_members WHERE user_id = $1 ORDER BY joined_at ASC",
            &[&user_id],
        )
        .await
        .map(|rows| rows.into_iter().map(|r| r.get::<_, i64>(0)).collect())
        .unwrap_or_default()
}

pub async fn guild_name_by_id(client: &Client, guild_id: i64) -> Option<String> {
    crate::db::packs_repo::get_guild_name(client, guild_id).await
}

pub async fn can_access_shared_item(
    client: &Client,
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
                Some(gid) => is_guild_member(client, gid, vuid).await,
                None => false,
            }
        }
        _ => false,
    }
}

pub async fn create_guild_in_db(
    client: &Client,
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
    let now_i64 = now as i64;

    let ruleset = crate::game_scope::normalize_ruleset(&flavor, "", &realm);
    let gid: i64 = client
        .query_one(
            "INSERT INTO guilds (name, slug, realm, ruleset, flavor, faction, owner_user_id, invite_code, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             RETURNING id",
            &[&name, &slug, &realm, &ruleset, &flavor, &faction, &user.id, &invite_code, &now_i64],
        )
        .await
        .map_err(|e| {
            let is_unique = e
                .as_db_error()
                .map(|d| d.code().code() == "23505")
                .unwrap_or(false);
            if is_unique {
                format!(
                    "Guild <{}> on {} already exists. Ask an officer for its invite code.",
                    name, realm
                )
            } else {
                format!("Failed creating guild: {}", crate::pg::fmt_pg_err(&e))
            }
        })?
        .get(0);

    client
        .execute(
            "INSERT INTO guild_members (guild_id, user_id, role, joined_at)
             VALUES ($1, $2, 'owner', $3)",
            &[&gid, &user.id, &now_i64],
        )
        .await
        .map_err(|e| format!("Failed adding guild owner: {}", crate::pg::fmt_pg_err(&e)))?;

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
        created_at: now_i64,
    })
}

/// Automatically creates (if absent) a `kind = 'guild'` Group keyed by `GameScope`
/// and auto-joins the user as a member (`auto_joined = TRUE`).
/// Called whenever Battle.net Armory sync or Companion sync discovers a character's guild.
pub async fn ensure_synced_guild_group(
    client: &Client,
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
        client,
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
    .await
}

pub async fn list_user_guilds_in_db(client: &Client, user_id: i64) -> Vec<GuildSummary> {
    let rows = match client
        .query(
            "SELECT g.id, g.name, g.slug, g.realm, COALESCE(g.ruleset, 'default'), g.flavor, g.faction,
                    COALESCE(g.kind, 'guild'), COALESCE(g.source, 'manual'), COALESCE(g.visibility, 'public'),
                    m.role,
                    (SELECT COUNT(*)::BIGINT FROM guild_members gm WHERE gm.guild_id = g.id),
                    g.invite_code, g.created_at
             FROM guild_members m
             JOIN guilds g ON g.id = m.guild_id
             WHERE m.user_id = $1
             ORDER BY (g.kind = 'guild') DESC, (m.role = 'owner') DESC, g.name ASC",
            &[&user_id],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    rows.into_iter()
        .map(|r| {
            let role: String = r.get(10);
            let inv: String = r.get(12);
            let can_see_invite = role == "owner" || role == "officer" || role == "member";
            let raw_realm: String = r.get(3);
            let raw_ruleset: String = r.get(4);
            let flavor: String = r.get(5);
            let ruleset = crate::game_scope::normalize_ruleset(&flavor, &raw_ruleset, &raw_realm);
            GuildSummary {
                id: r.get(0),
                name: r.get(1),
                slug: r.get(2),
                realm: raw_realm,
                ruleset,
                flavor,
                faction: r.get(6),
                kind: r.get(7),
                source: r.get(8),
                visibility: r.get(9),
                role,
                member_count: r.get(11),
                invite_code: if can_see_invite { Some(inv) } else { None },
                created_at: r.get(13),
            }
        })
        .collect()
}

pub async fn join_guild_by_invite_in_db(
    client: &Client,
    user: &AuthUser,
    raw_code: &str,
    now: u64,
) -> Result<GuildSummary, String> {
    let clean = raw_code.trim();
    if clean.is_empty() {
        return Err("Guild invite code is required.".to_string());
    }
    let gid: i64 = client
        .query_opt(
            "SELECT id FROM guilds WHERE invite_code = $1",
            &[&clean],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0))
        .ok_or_else(|| "Invalid or expired guild invite code.".to_string())?;

    let now_i64 = now as i64;
    let _ = client
        .execute(
            "INSERT INTO guild_members (guild_id, user_id, role, joined_at)
             VALUES ($1, $2, 'member', $3)
             ON CONFLICT (guild_id, user_id) DO NOTHING",
            &[&gid, &user.id, &now_i64],
        )
        .await;

    list_user_guilds_in_db(client, user.id)
        .await
        .into_iter()
        .find(|g| g.id == gid)
        .ok_or_else(|| "Failed loading joined guild.".to_string())
}

pub async fn list_guilds(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user_id = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (StatusCode::OK, Json(serde_json::json!({ "groups": [] }))).into_response();
    };
    let groups = list_user_guilds_in_db(&client, user.id).await;
    (StatusCode::OK, Json(serde_json::json!({ "groups": groups }))).into_response()
}

pub async fn create_group(
    State(_state): State<Arc<AppState>>,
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
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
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
    let gid: i64 = match client
        .query_one(
            "INSERT INTO guilds
                (name, slug, realm, ruleset, flavor, faction, kind, source, visibility, owner_user_id, invite_code, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'manual', $8, $9, $10, $11)
             RETURNING id",
            &[
                &name,
                &slug,
                &realm_display,
                &scope.ruleset,
                &scope.flavor,
                &faction,
                &clean_kind,
                &visibility,
                &user.id,
                &invite_code,
                &now,
            ],
        )
        .await
    {
        Ok(r) => r.get(0),
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Could not create group: {}", crate::pg::fmt_pg_err(&e)) })),
            )
                .into_response();
        }
    };
    let _ = client
        .execute(
            "INSERT INTO guild_members (guild_id, user_id, role, joined_at, auto_joined)
             VALUES ($1, $2, 'owner', $3, FALSE)",
            &[&gid, &user.id, &now],
        )
        .await;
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raid_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub achievement_kills: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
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
    State(_state): State<Arc<AppState>>,
    Query(q): Query<GuildFlavorQuery>,
) -> impl IntoResponse {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase();
    let Some(client) = crate::pg::get_client().await else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Database unavailable", "flavor": flavor, "rankings": [] })),
        )
            .into_response();
    };
    let pg_rows = match client
        .query(
            "SELECT
                g.id, g.name, g.slug, g.realm, COALESCE(g.ruleset, 'default'), g.flavor, g.faction,
                (SELECT COUNT(*)::BIGINT FROM guild_members gm WHERE gm.guild_id = g.id) AS member_count,
                COALESCE(COUNT(DISTINCT CASE WHEN f.is_boss AND f.kill THEN f.boss_name END), 0)::BIGINT AS unique_kills,
                COALESCE(SUM(CASE WHEN f.is_boss AND f.kill THEN 1 ELSE 0 END), 0)::BIGINT AS total_kills,
                COALESCE(COUNT(DISTINCT r.code), 0)::BIGINT AS total_reports,
                MIN(CASE WHEN f.is_boss AND f.kill AND f.duration_ms > 0 THEN f.duration_ms END) AS best_kill_ms,
                MAX(CASE WHEN f.is_boss AND f.kill THEN r.started_at END) AS latest_kill_at
             FROM guilds g
             LEFT JOIN log_reports r ON r.guild_id = g.id AND r.flavor = g.flavor
             LEFT JOIN log_fights f ON f.report_code = r.code
             WHERE g.flavor = $1
             GROUP BY g.id
             ORDER BY unique_kills DESC, total_kills DESC,
                      COALESCE(MIN(CASE WHEN f.is_boss AND f.kill AND f.duration_ms > 0 THEN f.duration_ms END), 999999999) ASC,
                      member_count DESC
             LIMIT 100",
            &[&flavor],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return (
                StatusCode::OK,
                Json(serde_json::json!({ "flavor": flavor, "rankings": [] })),
            )
                .into_response()
        }
    };
    let ach_counts = crate::world_first::load_guild_raid_achievement_counts(&flavor).await;
    let (_hof_raids, active_hof_raid, hof_entries) =
        crate::world_first::load_hall_of_fame_rows(&flavor, None, 100).await;

    let mut local_rows: Vec<GuildKillRankingRow> = pg_rows
        .into_iter()
        .map(|r| {
            let raw_realm: String = r.get(3);
            let raw_ruleset: String = r.get(4);
            let fl: String = r.get(5);
            let gslug: String = r.get(2);
            let gname: String = r.get(1);
            let ruleset = crate::game_scope::normalize_ruleset(&fl, &raw_ruleset, &raw_realm);
            let canonical_slug =
                crate::world_first::canonical_world_guild_slug(&gname, &raw_realm);
            let ach = ach_counts
                .get(&gslug.to_ascii_lowercase())
                .or_else(|| ach_counts.get(&canonical_slug))
                .copied();
            let unique_kills: i64 = r.get(8);
            let total_kills: i64 = r.get(9);
            let latest_log_kill: Option<i64> = r.get(12);
            let (ach_kills, ach_latest) = ach.map(|(c, ts)| (Some(c), Some(ts))).unwrap_or((None, None));
            let source = if unique_kills > 0 {
                "logs".to_string()
            } else if ach_kills.unwrap_or(0) > 0 {
                "achievements".to_string()
            } else {
                "logs".to_string()
            };
            GuildKillRankingRow {
                rank: 0,
                guild_id: r.get(0),
                name: gname,
                slug: gslug,
                realm: raw_realm,
                ruleset,
                flavor: fl,
                faction: r.get(6),
                member_count: r.get(7),
                unique_bosses_killed: unique_kills,
                total_boss_kills: total_kills,
                total_reports: r.get(10),
                best_kill_ms: r.get(11),
                latest_kill_at: latest_log_kill.or(ach_latest),
                source: Some(source),
                raid_name: None,
                achievement_kills: ach_kills,
                region: None,
                completed_at: ach_latest,
            }
        })
        .collect();

    // Sort local guilds by logged kills first, then Blizzard guild achievement raid kills.
    local_rows.sort_by(|a, b| {
        b.unique_bosses_killed
            .cmp(&a.unique_bosses_killed)
            .then_with(|| b.achievement_kills.unwrap_or(0).cmp(&a.achievement_kills.unwrap_or(0)))
            .then_with(|| b.total_boss_kills.cmp(&a.total_boss_kills))
            .then_with(|| {
                a.best_kill_ms
                    .unwrap_or(i64::MAX)
                    .cmp(&b.best_kill_ms.unwrap_or(i64::MAX))
            })
            .then_with(|| b.member_count.cmp(&a.member_count))
    });

    let mut rows: Vec<GuildKillRankingRow> = Vec::new();
    let mut seen_keys = std::collections::HashSet::<String>::new();

    // If official Blizzard Hall of Fame standings exist for this flavor (e.g. Retail),
    // lead the Race to World First board with them and merge any matching LiteForge guild stats.
    for hof in hof_entries {
        let hof_key = format!(
            "{}:{}",
            hof.guild_name.to_ascii_lowercase(),
            hof.realm_slug.to_ascii_lowercase()
        );
        seen_keys.insert(hof_key.clone());
        seen_keys.insert(hof.guild_slug.to_ascii_lowercase());

        let matched = local_rows.iter().find(|lr| {
            lr.slug.eq_ignore_ascii_case(&hof.guild_slug)
                || (lr.name.eq_ignore_ascii_case(&hof.guild_name)
                    && crate::world_first::slugify_bnet_name(&lr.realm) == hof.realm_slug)
        });
        let ach = ach_counts.get(&hof.guild_slug.to_ascii_lowercase()).copied();

        rows.push(GuildKillRankingRow {
            rank: hof.world_rank.max(1) as usize,
            guild_id: matched.map(|m| m.guild_id).unwrap_or(-hof.bnet_guild_id.abs().max(hof.world_rank as i64)),
            name: hof.guild_name,
            slug: matched.map(|m| m.slug.clone()).unwrap_or(hof.guild_slug),
            realm: hof.realm_name,
            ruleset: "default".to_string(),
            flavor: hof.flavor,
            faction: hof.faction,
            member_count: matched.map(|m| m.member_count).unwrap_or(0),
            unique_bosses_killed: matched.map(|m| m.unique_bosses_killed).unwrap_or(0),
            total_boss_kills: matched.map(|m| m.total_boss_kills).unwrap_or(0),
            total_reports: matched.map(|m| m.total_reports).unwrap_or(0),
            best_kill_ms: matched.and_then(|m| m.best_kill_ms),
            latest_kill_at: Some(hof.completed_at),
            source: Some("hall_of_fame".to_string()),
            raid_name: Some(hof.raid_name),
            achievement_kills: ach.map(|(c, _)| c).or_else(|| matched.and_then(|m| m.achievement_kills)),
            region: if hof.region.is_empty() {
                None
            } else {
                Some(hof.region)
            },
            completed_at: Some(hof.completed_at),
        });
    }

    for lr in local_rows {
        let k1 = lr.slug.to_ascii_lowercase();
        let k2 = format!(
            "{}:{}",
            lr.name.to_ascii_lowercase(),
            crate::world_first::slugify_bnet_name(&lr.realm)
        );
        if seen_keys.contains(&k1) || seen_keys.contains(&k2) {
            continue;
        }
        seen_keys.insert(k1);
        seen_keys.insert(k2);
        rows.push(lr);
    }

    rows.truncate(100);
    for (idx, row) in rows.iter_mut().enumerate() {
        row.rank = idx + 1;
    }
    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=60, stale-while-revalidate=180")],
        Json(serde_json::json!({
            "flavor": flavor,
            "activeRaid": active_hof_raid,
            "rankings": rows,
        })),
    )
        .into_response()
}

pub async fn get_guild_hub(
    State(_state): State<Arc<AppState>>,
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
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let viewer_uid = authenticate_headers(&client, &headers).await.map(|u| u.id);

    let g_row = client
        .query_opt(
            "SELECT g.id, g.name, g.slug, g.realm, g.flavor, g.faction, g.created_at,
                    (SELECT COUNT(*)::BIGINT FROM guild_members gm WHERE gm.guild_id = g.id)
             FROM guilds g WHERE g.flavor = $1 AND LOWER(g.slug) = $2",
            &[&flavor, &slug_clean],
        )
        .await
        .ok()
        .flatten()
        .map(|r| {
            (
                r.get::<_, i64>(0),
                r.get::<_, String>(1),
                r.get::<_, String>(2),
                r.get::<_, String>(3),
                r.get::<_, String>(4),
                r.get::<_, String>(5),
                r.get::<_, i64>(6),
                r.get::<_, i64>(7),
            )
        });
    let Some((gid, gname, gslug, grealm, gflavor, gfaction, gcreated, member_count)) = g_row else {
        // Fallback: synthesize a read-only Guild Hub for official Blizzard Hall of Fame guilds
        // so clicking any World First guild opens its Hall of Fame standing & synced achievements.
        if let Some(hof) = crate::world_first::find_world_first_guild(&flavor, &slug_clean).await {
            let achievements =
                crate::world_first::load_guild_achievements(&flavor, &hof.guild_slug, false).await;
            let ach_raid_kills = achievements.iter().filter(|a| a.is_raid_kill).count() as i64;
            let mut roster: Vec<serde_json::Value> = Vec::new();
            if let Ok(rows) = client
                .query(
                    "SELECT name, realm, realm_slug, level::BIGINT, class_name, spec_name, avg_item_level::BIGINT, COALESCE(avatar_url, '')
                     FROM armory_characters
                     WHERE flavor = $1 AND LOWER(guild_name) = LOWER($2) AND LOWER(realm_slug) = LOWER($3)
                     ORDER BY level DESC, avg_item_level DESC, name ASC
                     LIMIT 120",
                    &[&hof.flavor, &hof.guild_name, &hof.realm_slug],
                )
                .await
            {
                for r in rows {
                    roster.push(serde_json::json!({
                        "name": r.get::<_, String>(0),
                        "realm": r.get::<_, String>(1),
                        "realmSlug": r.get::<_, String>(2),
                        "level": r.get::<_, i64>(3),
                        "className": r.get::<_, String>(4),
                        "specName": r.get::<_, String>(5),
                        "avgItemLevel": r.get::<_, i64>(6),
                        "avatarUrl": r.get::<_, String>(7),
                        "kills": 0,
                        "hasArmory": true,
                    }));
                }
            }
            return (
                StatusCode::OK,
                Json(serde_json::json!({
                    "guild": {
                        "id": 0,
                        "name": hof.guild_name,
                        "slug": hof.guild_slug,
                        "realm": hof.realm_name,
                        "flavor": hof.flavor,
                        "faction": hof.faction,
                        "memberCount": roster.len() as i64,
                        "createdAt": hof.completed_at,
                        "isMember": false,
                        "uniqueBossesKilled": ach_raid_kills,
                        "totalBossKills": ach_raid_kills,
                    },
                    "hallOfFame": hof,
                    "achievements": achievements,
                    "recruitment": serde_json::Value::Null,
                    "roster": roster,
                    "bosses": [],
                    "recentReports": [],
                    "sharedPacks": [],
                })),
            )
                .into_response();
        }
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guild not found." })),
        )
            .into_response();
    };

    let is_member = match viewer_uid {
        Some(uid) => is_guild_member(&client, gid, uid).await,
        None => false,
    };

    let bosses: Vec<GuildBossProgressRow> = client
        .query(
            "SELECT f.boss_name, r.zone_name,
                    SUM(CASE WHEN f.kill THEN 1 ELSE 0 END)::BIGINT AS kills,
                    SUM(CASE WHEN NOT f.kill THEN 1 ELSE 0 END)::BIGINT AS wipes,
                    MIN(CASE WHEN f.kill AND f.duration_ms > 0 THEN f.duration_ms END) AS best_ms,
                    COALESCE(MAX(r.code), '') AS latest_code,
                    COALESCE(MAX(f.fight_id), 0)::BIGINT AS latest_fight_id,
                    COALESCE(MAX(r.started_at), 0) AS latest_at
             FROM log_reports r
             JOIN log_fights f ON f.report_code = r.code
             WHERE r.guild_id = $1 AND f.is_boss
             GROUP BY f.boss_name, r.zone_name
             ORDER BY kills DESC, latest_at DESC",
            &[&gid],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| GuildBossProgressRow {
                    boss_name: r.get(0),
                    zone_name: r.get(1),
                    kills: r.get(2),
                    wipes: r.get(3),
                    best_duration_ms: r.get(4),
                    latest_report_code: r.get(5),
                    latest_fight_id: r.get(6),
                    latest_at: r.get(7),
                })
                .collect()
        })
        .unwrap_or_default();

    let recent_reports: Vec<GuildRecentReportRow> = client
        .query(
            "SELECT code, title, zone_name, boss_kills::BIGINT, wipes::BIGINT, duration_ms, started_at
             FROM log_reports
             WHERE guild_id = $1
             ORDER BY started_at DESC
             LIMIT 15",
            &[&gid],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| GuildRecentReportRow {
                    code: r.get(0),
                    title: r.get(1),
                    zone_name: r.get(2),
                    boss_kills: r.get(3),
                    wipes: r.get(4),
                    duration_ms: r.get(5),
                    started_at: r.get(6),
                })
                .collect()
        })
        .unwrap_or_default();

    let packs_sql = if is_member {
        "SELECT id, kind, name, tagline, item_count::BIGINT, downloads
         FROM community_packs
         WHERE guild_id = $1 AND visibility IN ('public', 'guild')
         ORDER BY downloads DESC, updated_at DESC
         LIMIT 20"
    } else {
        "SELECT id, kind, name, tagline, item_count::BIGINT, downloads
         FROM community_packs
         WHERE guild_id = $1 AND visibility = 'public'
         ORDER BY downloads DESC, updated_at DESC
         LIMIT 20"
    };
    let shared_packs: Vec<GuildSharedPackRow> = client
        .query(packs_sql, &[&gid])
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| GuildSharedPackRow {
                    id: r.get(0),
                    kind: r.get(1),
                    name: r.get(2),
                    tagline: r.get(3),
                    item_count: r.get(4),
                    downloads: r.get(5),
                })
                .collect()
        })
        .unwrap_or_default();

    let unique_bosses_killed = bosses.iter().filter(|b| b.kills > 0).count();
    let total_boss_kills: i64 = bosses.iter().map(|b| b.kills).sum();

    let recruitment: Option<serde_json::Value> = client
        .query_opt(
            "SELECT title, role_tags, raid_times, loot_system, description, is_open, updated_at
             FROM guild_recruitment_posts
             WHERE guild_id = $1
             LIMIT 1",
            &[&gid],
        )
        .await
        .ok()
        .flatten()
        .map(|r| {
            serde_json::json!({
                "title": r.get::<_, String>(0),
                "roleTags": r.get::<_, String>(1),
                "raidTimes": r.get::<_, String>(2),
                "lootSystem": r.get::<_, String>(3),
                "description": r.get::<_, String>(4),
                "isOpen": r.get::<_, bool>(5),
                "updatedAt": r.get::<_, i64>(6),
            })
        });

    let mut seen_roster = std::collections::HashSet::<String>::new();
    let mut roster: Vec<serde_json::Value> = Vec::new();
    if let Ok(rows) = client
        .query(
            "SELECT name, realm, realm_slug, level::BIGINT, class_name, spec_name, avg_item_level::BIGINT, COALESCE(avatar_url, '')
             FROM armory_characters
             WHERE flavor = $1 AND LOWER(guild_name) = LOWER($2)
             ORDER BY level DESC, avg_item_level DESC, name ASC
             LIMIT 120",
            &[&gflavor, &gname],
        )
        .await
    {
        for r in rows {
            let cname: String = r.get(0);
            let crealm: String = r.get(1);
            let rslug: String = r.get(2);
            let lvl: i64 = r.get(3);
            let cls: String = r.get(4);
            let spec: String = r.get(5);
            let ilvl: i64 = r.get(6);
            let avatar_url: String = r.get(7);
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
    if let Ok(rows) = client
        .query(
            "SELECT MAX(rk.char_name), rk.realm, MAX(rk.class_name), MAX(rk.spec_name), COUNT(*)::BIGINT
             FROM log_rankings rk
             JOIN log_reports r ON r.code = rk.report_code
             WHERE r.guild_id = $1
             GROUP BY rk.char_lower, rk.realm
             ORDER BY COUNT(*) DESC, MAX(rk.char_name) ASC
             LIMIT 120",
            &[&gid],
        )
        .await
    {
        for r in rows {
            let cname: String = r.get(0);
            let crealm: String = r.get(1);
            let cls: String = r.get(2);
            let spec: String = r.get(3);
            let kills: i64 = r.get(4);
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

    let canonical_slug = crate::world_first::canonical_world_guild_slug(&gname, &grealm);
    let mut achievements =
        crate::world_first::load_guild_achievements(&gflavor, &gslug.to_ascii_lowercase(), false)
            .await;
    if achievements.is_empty() && canonical_slug != gslug.to_ascii_lowercase() {
        achievements =
            crate::world_first::load_guild_achievements(&gflavor, &canonical_slug, false).await;
    }
    let mut hall_of_fame =
        crate::world_first::find_world_first_guild(&gflavor, &gslug.to_ascii_lowercase()).await;
    if hall_of_fame.is_none() && canonical_slug != gslug.to_ascii_lowercase() {
        hall_of_fame =
            crate::world_first::find_world_first_guild(&gflavor, &canonical_slug).await;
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
            "hallOfFame": hall_of_fame,
            "achievements": achievements,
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateGuildRequest>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to create a guild." })),
        )
            .into_response();
    };
    match create_guild_in_db(&client, &user, req, now_secs()).await {
        Ok(g) => (StatusCode::OK, Json(serde_json::to_value(g).unwrap())).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn join_guild(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<JoinGuildRequest>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to join a guild." })),
        )
            .into_response();
    };
    match join_guild_by_invite_in_db(&client, &user, &req.invite_code, now_secs()).await {
        Ok(g) => (StatusCode::OK, Json(serde_json::to_value(g).unwrap())).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn rotate_guild_invite(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(guild_id): AxumPath<i64>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let role: Option<String> = client
        .query_opt(
            "SELECT role FROM guild_members WHERE guild_id = $1 AND user_id = $2",
            &[&guild_id, &user.id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0));
    if !matches!(role.as_deref(), Some("owner") | Some("officer")) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the Guild Master or Officers can rotate the invite code." })),
        )
            .into_response();
    }
    let next_code = format!("lfg_{}", random_hex(8));
    let _ = client
        .execute(
            "UPDATE guilds SET invite_code = $1 WHERE id = $2",
            &[&next_code, &guild_id],
        )
        .await;
    (
        StatusCode::OK,
        Json(serde_json::json!({ "inviteCode": next_code })),
    )
        .into_response()
}

pub async fn leave_guild(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(guild_id): AxumPath<i64>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let owner_uid: Option<i64> = client
        .query_opt(
            "SELECT owner_user_id FROM guilds WHERE id = $1",
            &[&guild_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0));
    let Some(owner) = owner_uid else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guild not found." })),
        )
            .into_response();
    };
    if owner == user.id {
        let _ = client
            .execute("DELETE FROM guild_members WHERE guild_id = $1", &[&guild_id])
            .await;
        let _ = client
            .execute("DELETE FROM guilds WHERE id = $1", &[&guild_id])
            .await;
    } else {
        let _ = client
            .execute(
                "DELETE FROM guild_members WHERE guild_id = $1 AND user_id = $2",
                &[&guild_id, &user.id],
            )
            .await;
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

pub async fn publish_pack_in_db(
    client: &Client,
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
        if !is_guild_member(client, gid, user.id).await {
            return Err("You are not a member of the selected guild.".to_string());
        }
        Some(gid)
    } else {
        None
    };

    let json_bytes = serde_json::to_vec(&req.payload)
        .map_err(|e| format!("Failed serializing pack payload: {}", e))?;
    let gz = gzip_bytes(&json_bytes)?;
    let item_count_i32 = item_count as i32;
    let now_i64 = now as i64;

    // Check if updating an existing pack owned by this user (by explicit id or (author_user_id, kind, slug))
    let existing_by_id: Option<String> = if let Some(explicit_id) = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let owner_opt: Option<i64> = client
            .query_opt(
                "SELECT author_user_id FROM community_packs WHERE id = $1",
                &[&explicit_id],
            )
            .await
            .map_err(|e| crate::pg::fmt_pg_err(&e))?
            .map(|r| r.get(0));
        match owner_opt {
            Some(owner_id) if owner_id == user.id => Some(explicit_id.to_string()),
            // If explicit_id belongs to someone else (e.g. forking another author's pack!), fall through and create a new pack under `user`!
            _ => None,
        }
    } else {
        None
    };

    let existing_id = match existing_by_id {
        Some(id) => Some(id),
        None => client
            .query_opt(
                "SELECT id FROM community_packs WHERE author_user_id = $1 AND kind = $2 AND slug = $3",
                &[&user.id, &kind, &slug],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get(0)),
    };

    let pack_id = if let Some(eid) = existing_id {
        // Ensure slug update doesn't collide with another pack by the same author
        let slug_collision = client
            .query_opt(
                "SELECT id FROM community_packs WHERE author_user_id = $1 AND kind = $2 AND slug = $3 AND id <> $4",
                &[&user.id, &kind, &slug, &eid],
            )
            .await
            .ok()
            .flatten()
            .is_some();
        let effective_slug = if slug_collision {
            format!("{}-{}", slug, &random_hex(2))
        } else {
            slug
        };
        client
            .execute(
                "UPDATE community_packs
                 SET slug = $1, author_name = $2, name = $3, tagline = $4, description = $5,
                     flavor = $6, faction = $7, version = $8, tags = $9, item_count = $10,
                     payload_gz = $11, updated_at = $12, visibility = $13, guild_id = $14
                 WHERE id = $15 AND author_user_id = $16",
                &[
                    &effective_slug,
                    &user.battletag,
                    &name,
                    &tagline,
                    &description,
                    &flavor,
                    &faction,
                    &version,
                    &tags_csv,
                    &item_count_i32,
                    &gz,
                    &now_i64,
                    &visibility,
                    &guild_id,
                    &eid,
                    &user.id,
                ],
            )
            .await
            .map_err(|e| format!("Failed updating pack: {}", crate::pg::fmt_pg_err(&e)))?;
        eid
    } else {
        let new_id = format!(
            "{}-{}-{}",
            if kind == "addon" { "ap" } else { "lp" },
            &slug[..slug.len().min(20)].trim_end_matches('-'),
            random_hex(3)
        );
        client
            .execute(
                "INSERT INTO community_packs (
                    id, kind, slug, author_user_id, author_name, name, tagline, description,
                    flavor, faction, version, tags, item_count, downloads, payload_gz,
                    created_at, updated_at, visibility, guild_id
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 0, $14, $15, $15, $16, $17)",
                &[
                    &new_id,
                    &kind,
                    &slug,
                    &user.id,
                    &user.battletag,
                    &name,
                    &tagline,
                    &description,
                    &flavor,
                    &faction,
                    &version,
                    &tags_csv,
                    &item_count_i32,
                    &gz,
                    &now_i64,
                    &visibility,
                    &guild_id,
                ],
            )
            .await
            .map_err(|e| format!("Failed inserting pack: {}", crate::pg::fmt_pg_err(&e)))?;
        new_id
    };

    let row = client
        .query_one(
            "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                    p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                    p.visibility, p.guild_id, g.name
             FROM community_packs p
             LEFT JOIN guilds g ON g.id = p.guild_id
             WHERE p.id = $1",
            &[&pack_id],
        )
        .await
        .map_err(|e| format!("Failed reading saved pack: {}", crate::pg::fmt_pg_err(&e)))?;
    Ok(row_to_summary(&row, Some(user.id)))
}

enum PgPackParam {
    Text(String),
    Int64(i64),
    Int64Vec(Vec<i64>),
}

pub async fn query_packs_in_db(
    client: &Client,
    q: &ListPacksQuery,
    viewer: Option<&AuthUser>,
) -> CommunityPackListResponse {
    let mut where_clauses: Vec<String> = Vec::new();
    let mut bind_vals: Vec<PgPackParam> = Vec::new();

    if let Some(kind) = q.kind.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        let idx = bind_vals.len() + 1;
        where_clauses.push(format!("p.kind = ${idx}"));
        bind_vals.push(PgPackParam::Text(kind.to_ascii_lowercase()));
    }
    if let Some(fl) = q.flavor.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        let idx = bind_vals.len() + 1;
        where_clauses.push(format!("p.flavor = ${idx}"));
        bind_vals.push(PgPackParam::Text(sanitize_part(fl, 32)));
    }
    if let Some(fac) = q.faction.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        let idx = bind_vals.len() + 1;
        where_clauses.push(format!("(p.faction = ${idx} OR p.faction = 'all')"));
        bind_vals.push(PgPackParam::Text(sanitize_part(fac, 16)));
    }

    let scope = if q.mine == Some(true) {
        "mine"
    } else {
        q.scope.as_deref().map(str::trim).unwrap_or("public")
    };

    match scope {
        "mine" => {
            if let Some(u) = viewer {
                let idx = bind_vals.len() + 1;
                where_clauses.push(format!("p.author_user_id = ${idx}"));
                bind_vals.push(PgPackParam::Int64(u.id));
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
            let gids = user_guild_ids(client, u.id).await;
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
                let idx = bind_vals.len() + 1;
                where_clauses.push(format!("p.visibility = 'guild' AND p.guild_id = ${idx}"));
                bind_vals.push(PgPackParam::Int64(req_gid));
            } else {
                let idx = bind_vals.len() + 1;
                where_clauses.push(format!("p.visibility = 'guild' AND p.guild_id = ANY(${idx})"));
                bind_vals.push(PgPackParam::Int64Vec(gids));
            }
        }
        _ => {
            where_clauses.push("p.visibility = 'public'".to_string());
        }
    }

    if let Some(search) = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        for term in search.split_whitespace().take(6) {
            let pat = format!("%{}%", term.to_ascii_lowercase());
            let idx = bind_vals.len() + 1;
            where_clauses.push(format!(
                "(LOWER(p.name) LIKE ${idx} OR LOWER(p.tagline) LIKE ${idx} OR LOWER(p.description) LIKE ${idx} OR LOWER(p.tags) LIKE ${idx})"
            ));
            bind_vals.push(PgPackParam::Text(pat));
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

    let count_sql = format!("SELECT COUNT(*)::BIGINT FROM community_packs p {}", where_sql);
    let total: i64 = {
        let param_refs: Vec<&(dyn ToSql + Sync)> = bind_vals
            .iter()
            .map(|p| match p {
                PgPackParam::Text(s) => s as &(dyn ToSql + Sync),
                PgPackParam::Int64(n) => n as &(dyn ToSql + Sync),
                PgPackParam::Int64Vec(v) => v as &(dyn ToSql + Sync),
            })
            .collect();
        client
            .query_one(&count_sql, &param_refs)
            .await
            .map(|r| r.get(0))
            .unwrap_or(0)
    };

    let limit = q.limit.unwrap_or(50).clamp(1, 200) as i64;
    let offset = q.offset.unwrap_or(0) as i64;
    let lim_idx = bind_vals.len() + 1;
    bind_vals.push(PgPackParam::Int64(limit));
    let off_idx = bind_vals.len() + 1;
    bind_vals.push(PgPackParam::Int64(offset));

    let list_sql = format!(
        "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                p.visibility, p.guild_id, g.name
         FROM community_packs p
         LEFT JOIN guilds g ON g.id = p.guild_id
         {}
         {}
         LIMIT ${} OFFSET ${}",
        where_sql, order_sql, lim_idx, off_idx
    );

    let viewer_uid = viewer.map(|u| u.id);
    let param_refs: Vec<&(dyn ToSql + Sync)> = bind_vals
        .iter()
        .map(|p| match p {
            PgPackParam::Text(s) => s as &(dyn ToSql + Sync),
            PgPackParam::Int64(n) => n as &(dyn ToSql + Sync),
            PgPackParam::Int64Vec(v) => v as &(dyn ToSql + Sync),
        })
        .collect();
    let packs = client
        .query(&list_sql, &param_refs)
        .await
        .map(|rows| {
            rows.iter()
                .map(|r| row_to_summary(r, viewer_uid))
                .collect()
        })
        .unwrap_or_default();

    CommunityPackListResponse { total, packs }
}

pub async fn get_pack_detail_in_db(
    client: &Client,
    pack_id: &str,
    increment_downloads: bool,
    viewer_uid: Option<i64>,
) -> Result<Option<CommunityPackDetail>, String> {
    let row = client
        .query_opt(
            "SELECT p.id, p.kind, p.slug, p.author_user_id, p.author_name, p.name, p.tagline, p.description,
                    p.flavor, p.faction, p.version, p.tags, p.item_count, p.downloads, p.created_at, p.updated_at,
                    p.visibility, p.guild_id, g.name, p.payload_gz
             FROM community_packs p
             LEFT JOIN guilds g ON g.id = p.guild_id
             WHERE p.id = $1",
            &[&pack_id],
        )
        .await
        .map_err(|e| format!("DB query failed: {}", crate::pg::fmt_pg_err(&e)))?;

    let Some(r) = row else {
        return Ok(None);
    };
    let mut summary = row_to_summary(&r, viewer_uid);
    let gz: Vec<u8> = r.get(19);

    if !can_access_shared_item(
        client,
        &summary.visibility,
        Some(summary.author_user_id),
        summary.guild_id,
        viewer_uid,
    )
    .await
    {
        return Err("FORBIDDEN:This pack is restricted to its author or guild members.".to_string());
    }

    if increment_downloads {
        let _ = client
            .execute(
                "UPDATE community_packs SET downloads = downloads + 1 WHERE id = $1",
                &[&pack_id],
            )
            .await;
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListPacksQuery>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let viewer = authenticate_headers(&client, &headers).await;
    Json(query_packs_in_db(&client, &q, viewer.as_ref()).await).into_response()
}

pub async fn get_community_pack(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
    Query(q): Query<GetPackQuery>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let viewer_uid = authenticate_headers(&client, &headers).await.map(|u| u.id);
    match get_pack_detail_in_db(&client, pack_id.trim(), q.preview != Some(true), viewer_uid).await {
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PublishPackRequest>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "Sign in with your Battle.net account to publish or update packs."
            })),
        )
            .into_response();
    };

    match publish_pack_in_db(&client, &user, req, now_secs()).await {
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
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(pack_id): AxumPath<String>,
) -> impl IntoResponse {
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(user) = authenticate_headers(&client, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    let clean_id = pack_id.trim();
    let owner: Option<i64> = client
        .query_opt(
            "SELECT author_user_id FROM community_packs WHERE id = $1",
            &[&clean_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0));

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
            let _ = client
                .execute(
                    "DELETE FROM community_packs WHERE id = $1 AND author_user_id = $2",
                    &[&clean_id, &user.id],
                )
                .await;
            (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_callback_allowlist_cookies_and_pack_payloads() {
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

        let mut cookie_headers = HeaderMap::new();
        cookie_headers.insert(
            header::COOKIE,
            "other=1; lf_session=lf_testtoken123; theme=dark"
                .parse()
                .unwrap(),
        );
        assert_eq!(
            extract_cookie_token(&cookie_headers),
            Some("lf_testtoken123".to_string())
        );

        let q_force = ServerLoginPageQuery {
            force: Some("1".into()),
            ..Default::default()
        };
        assert!(q_force.force_reauth());

        let web_params = normalize_bnet_auth_params(&ServerLoginPageQuery {
            return_to: Some("/forever/codex?q=thunderfury".into()),
            ..Default::default()
        });
        assert_eq!(web_params.app_callback, None);
        assert_eq!(web_params.return_to, "/forever/codex?q=thunderfury");
        assert_eq!(
            build_bnet_authorize_href(&web_params),
            "/api/v1/auth/bnet/authorize?return_to=%2Fforever%2Fcodex%3Fq%3Dthunderfury"
        );

        let desktop_params = normalize_bnet_auth_params(&ServerLoginPageQuery {
            app_callback: Some("http://127.0.0.1:49210/auth/callback".into()),
            state: Some("abc_123-xyz".into()),
            return_to: Some("//evil.example.com".into()),
            ..Default::default()
        });
        assert_eq!(
            desktop_params.app_callback.as_deref(),
            Some("http://127.0.0.1:49210/auth/callback")
        );
        assert_eq!(desktop_params.app_state.as_deref(), Some("abc_123-xyz"));
        assert_eq!(desktop_params.return_to, "/");
        assert!(
            build_bnet_authorize_href(&desktop_params).starts_with(
                "/api/v1/auth/bnet/authorize?app_callback=http%3A%2F%2F127.0.0.1%3A49210%2Fauth%2Fcallback&state=abc_123-xyz&return_to=%2F"
            )
        );

        let addon_payload = serde_json::json!({
            "version": 1,
            "addons": [
                { "provider": "git_hub", "externalId": "Questie/Questie", "name": "Questie" }
            ]
        });
        assert_eq!(validate_pack_payload("addon", &addon_payload).unwrap(), 1);

        let raw = serde_json::to_vec(&addon_payload).unwrap();
        let gz = gzip_bytes(&raw).unwrap();
        let roundtrip = gunzip_bytes(&gz).unwrap();
        assert_eq!(raw, roundtrip);
    }
}
