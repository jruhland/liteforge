use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: i64,
    pub bnet_sub: String,
    pub battletag: String,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfigResponse {
    pub bnet_configured: bool,
    pub callback_url: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartBnetOAuthRequest {
    pub region: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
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
    pub author: Option<String>,
    pub mine: Option<bool>,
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
            custom_client_id     TEXT,
            custom_client_secret TEXT,
            issued_token         TEXT,
            error_msg            TEXT,
            created_at           INTEGER NOT NULL,
            expires_at           INTEGER NOT NULL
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
        ",
    )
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

fn url_encode(input: &str) -> String {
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

fn server_bnet_credentials() -> Option<(String, String)> {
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
    if let Ok(explicit) = std::env::var("LITEFORGE_PUBLIC_URL") {
        let trimmed = explicit.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(host) = headers.get("host").and_then(|v| v.to_str().ok()) {
        let host = host.trim();
        if !host.is_empty() {
            let is_local = host.starts_with("localhost") || host.starts_with("127.0.0.1");
            let proto = headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(',').next().unwrap_or("https").trim())
                .filter(|s| *s == "http" || *s == "https")
                .unwrap_or(if is_local { "http" } else { "https" });
            return format!("{}://{}", proto, host);
        }
    }
    "https://liteforge-market.fly.dev".to_string()
}

fn bnet_oauth_base(region: &str) -> &'static str {
    if region.trim().eq_ignore_ascii_case("cn") {
        "https://oauth.battlenet.com.cn"
    } else {
        "https://oauth.battle.net"
    }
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

pub fn authenticate_token(conn: &Connection, raw_token: &str, now: u64) -> Option<AuthUser> {
    let hash = sha256_hex(raw_token);
    conn.query_row(
        "SELECT u.id, u.bnet_sub, u.battletag, u.created_at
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
            })
        },
    )
    .ok()
}

pub fn authenticate_headers(conn: &Connection, headers: &HeaderMap) -> Option<AuthUser> {
    let token = extract_bearer_token(headers)?;
    authenticate_token(conn, &token, now_secs())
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
            "SELECT id, bnet_sub, battletag, created_at FROM users WHERE bnet_sub = ?1",
            params![clean_sub],
            |r| {
                Ok(AuthUser {
                    id: r.get(0)?,
                    bnet_sub: r.get(1)?,
                    battletag: r.get(2)?,
                    created_at: r.get(3)?,
                })
            },
        )
        .map_err(|e| format!("Failed reading user: {}", e))?;

    let raw_token = format!("lf_{}", random_hex(32));
    let token_hash = sha256_hex(&raw_token);
    let expires_at = (now + SESSION_TTL_SECS) as i64;
    conn.execute(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![token_hash, user.id, now as i64, expires_at],
    )
    .map_err(|e| format!("Failed creating session: {}", e))?;

    Ok((user, raw_token))
}

// ============================================================================
// Battle.net OAuth HTTP Handlers
// ============================================================================

pub async fn get_auth_config(headers: HeaderMap) -> impl IntoResponse {
    let base = resolve_public_base_url(&headers);
    Json(AuthConfigResponse {
        bnet_configured: server_bnet_credentials().is_some(),
        callback_url: format!("{}/api/v1/auth/bnet/callback", base),
    })
}

pub async fn start_bnet_oauth(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Option<Json<StartBnetOAuthRequest>>,
) -> impl IntoResponse {
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let base = resolve_public_base_url(&headers);
    let callback_url = format!("{}/api/v1/auth/bnet/callback", base);

    let custom_creds = match (
        req.client_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        req.client_secret.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        (Some(id), Some(sec)) => Some((id.to_string(), sec.to_string())),
        _ => None,
    };

    let server_creds = server_bnet_credentials();
    let (effective_client_id, store_custom_id, store_custom_secret) =
        if let Some((cid, csec)) = custom_creds {
            (cid.clone(), Some(cid), Some(csec))
        } else if let Some((cid, _)) = server_creds {
            (cid, None, None)
        } else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "Battle.net OAuth credentials are not configured on the server yet. Enter a Battle.net Client ID & Secret from develop.battle.net (with Redirect URI set to the callback URL below), or set LITEFORGE_BNET_CLIENT_ID and LITEFORGE_BNET_CLIENT_SECRET on the server.",
                    "callbackUrl": callback_url,
                })),
            )
                .into_response();
        };

    let region = req
        .region
        .as_deref()
        .map(|r| sanitize_part(r, 8))
        .unwrap_or_else(|| "us".to_string());
    let oauth_base = bnet_oauth_base(&region);

    let oauth_state = random_hex(24);
    let poll_token = random_hex(32);
    let poll_hash = sha256_hex(&poll_token);
    let now = now_secs();
    let expires_at = now + OAUTH_PENDING_TTL_SECS;

    {
        let db = state.db.lock().unwrap();
        let _ = db.execute(
            "DELETE FROM oauth_pending WHERE expires_at < ?1",
            params![now as i64],
        );
        if let Err(e) = db.execute(
            "INSERT INTO oauth_pending (
                state, poll_hash, redirect_uri, bnet_region,
                custom_client_id, custom_client_secret, created_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                oauth_state,
                poll_hash,
                callback_url,
                region,
                store_custom_id,
                store_custom_secret,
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
        "{}/authorize?client_id={}&scope=openid&state={}&redirect_uri={}&response_type=code",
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

fn render_oauth_result_html(ok: bool, title: &str, detail: &str) -> Html<String> {
    let accent = if ok { "#34d399" } else { "#f87171" };
    let badge = if ok { "Battle.net Connected" } else { "Sign-In Failed" };
    let esc = |s: &str| -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    Html(format!(
        r#"<!doctype html>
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
  </div>
</body>
</html>"#,
        accent = accent,
        badge = badge,
        title = esc(title),
        detail = esc(detail),
    ))
}

#[derive(Deserialize)]
struct BnetTokenResponse {
    access_token: String,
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
    Query(q): Query<BnetCallbackQuery>,
) -> impl IntoResponse {
    let Some(state_key) = q.state.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return render_oauth_result_html(
            false,
            "Invalid OAuth Callback",
            "Missing OAuth state parameter. Start the sign-in flow from inside the LiteForge desktop app.",
        );
    };

    let now = now_secs();
    let pending_row: Option<(String, String, Option<String>, Option<String>)> = {
        let db = state.db.lock().unwrap();
        db.query_row(
            "SELECT redirect_uri, bnet_region, custom_client_id, custom_client_secret
             FROM oauth_pending
             WHERE state = ?1 AND expires_at >= ?2 AND issued_token IS NULL",
            params![state_key, now as i64],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok()
    };

    let Some((redirect_uri, bnet_region, custom_cid, custom_csec)) = pending_row else {
        return render_oauth_result_html(
            false,
            "Sign-In Session Expired",
            "This Battle.net sign-in link has expired or was already completed. Return to LiteForge and click Sign in with Battle.net again.",
        );
    };

    if let Some(err) = q.error.as_deref() {
        let msg = q
            .error_description
            .as_deref()
            .unwrap_or(err)
            .chars()
            .take(200)
            .collect::<String>();
        let db = state.db.lock().unwrap();
        let _ = db.execute(
            "UPDATE oauth_pending
             SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL
             WHERE state = ?2",
            params![msg, state_key],
        );
        return render_oauth_result_html(false, "Battle.net Authorization Declined", &msg);
    }

    let Some(code) = q.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return render_oauth_result_html(
            false,
            "Missing Authorization Code",
            "Battle.net did not return an authorization code.",
        );
    };

    let creds = match (custom_cid, custom_csec) {
        (Some(id), Some(sec)) if !id.is_empty() && !sec.is_empty() => Some((id, sec)),
        _ => server_bnet_credentials(),
    };
    let Some((client_id, client_secret)) = creds else {
        return render_oauth_result_html(
            false,
            "Server OAuth Not Configured",
            "Battle.net client credentials are missing on the server.",
        );
    };

    let oauth_base = bnet_oauth_base(&bnet_region);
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

    let access_token = match token_res {
        Ok(resp) if resp.status().is_success() => match resp.json::<BnetTokenResponse>().await {
            Ok(tok) => tok.access_token,
            Err(e) => {
                let msg = format!("Invalid token response from Battle.net: {}", e);
                let db = state.db.lock().unwrap();
                let _ = db.execute(
                    "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                    params![msg, state_key],
                );
                return render_oauth_result_html(false, "Battle.net Token Error", &msg);
            }
        },
        Ok(resp) => {
            let status = resp.status();
            let body_txt = resp.text().await.unwrap_or_default();
            let msg = format!(
                "Battle.net token exchange failed ({}): {}",
                status,
                body_txt.chars().take(160).collect::<String>()
            );
            let db = state.db.lock().unwrap();
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                params![msg, state_key],
            );
            return render_oauth_result_html(false, "Battle.net Token Exchange Failed", &msg);
        }
        Err(e) => {
            let msg = format!("Failed reaching Battle.net OAuth service: {}", e);
            let db = state.db.lock().unwrap();
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                params![msg, state_key],
            );
            return render_oauth_result_html(false, "Battle.net Connection Error", &msg);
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
                let msg = format!("Failed reading Battle.net profile: {}", e);
                let db = state.db.lock().unwrap();
                let _ = db.execute(
                    "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                    params![msg, state_key],
                );
                return render_oauth_result_html(false, "Battle.net Profile Error", &msg);
            }
        },
        Ok(resp) => {
            let msg = format!("Battle.net userinfo returned HTTP {}", resp.status());
            let db = state.db.lock().unwrap();
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                params![msg, state_key],
            );
            return render_oauth_result_html(false, "Battle.net Profile Failed", &msg);
        }
        Err(e) => {
            let msg = format!("Failed reaching Battle.net userinfo: {}", e);
            let db = state.db.lock().unwrap();
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                params![msg, state_key],
            );
            return render_oauth_result_html(false, "Battle.net Connection Error", &msg);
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

    let db = state.db.lock().unwrap();
    match upsert_bnet_user_and_session(&db, &bnet_sub, &battletag, now_secs()) {
        Ok((user, raw_token)) => {
            let _ = db.execute(
                "UPDATE oauth_pending
                 SET issued_token = ?1, custom_client_id = NULL, custom_client_secret = NULL
                 WHERE state = ?2",
                params![raw_token, state_key],
            );
            render_oauth_result_html(
                true,
                &format!("Signed in as {}", user.battletag),
                "Your LiteForge desktop app is now linked to your Battle.net account. You can close this browser tab.",
            )
        }
        Err(e) => {
            let _ = db.execute(
                "UPDATE oauth_pending SET error_msg = ?1, custom_client_id = NULL, custom_client_secret = NULL WHERE state = ?2",
                params![e, state_key],
            );
            render_oauth_result_html(false, "Account Link Failed", &e)
        }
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
        let _ = db.execute("DELETE FROM oauth_pending WHERE poll_hash = ?1", params![poll_hash]);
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
        let _ = db.execute("DELETE FROM oauth_pending WHERE poll_hash = ?1", params![poll_hash]);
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
        let _ = db.execute("DELETE FROM oauth_pending WHERE poll_hash = ?1", params![poll_hash]);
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
    if let Some(tok) = extract_bearer_token(&headers) {
        let hash = sha256_hex(&tok);
        let db = state.db.lock().unwrap();
        let _ = db.execute("DELETE FROM sessions WHERE token_hash = ?1", params![hash]);
    }
    Json(serde_json::json!({ "ok": true }))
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
    Ok(CommunityPackSummary {
        id: r.get(0)?,
        kind: r.get(1)?,
        slug: r.get(2)?,
        author_user_id: author_uid,
        author_name: r.get(4)?,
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
    })
}

pub fn publish_pack_in_db(
    conn: &Connection,
    user: &AuthUser,
    req: PublishPackRequest,
    now: u64,
) -> Result<CommunityPackSummary, String> {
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
                format!("{} addons by {}", item_count, user.battletag)
            } else {
                format!("{} leveling steps by {}", item_count, user.battletag)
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
                 payload_gz = ?11, updated_at = ?12
             WHERE id = ?13 AND author_user_id = ?14",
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
                created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0, ?14, ?15, ?15)",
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
                now as i64
            ],
        )
        .map_err(|e| format!("Failed inserting pack: {}", e))?;
        new_id
    };

    conn.query_row(
        "SELECT id, kind, slug, author_user_id, author_name, name, tagline, description,
                flavor, faction, version, tags, item_count, downloads, created_at, updated_at
         FROM community_packs WHERE id = ?1",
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
        where_clauses.push("kind = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(kind.to_ascii_lowercase()));
    }
    if let Some(fl) = q.flavor.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        where_clauses.push("flavor = ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(sanitize_part(fl, 32)));
    }
    if let Some(fac) = q.faction.as_deref().map(str::trim).filter(|s| !s.is_empty() && *s != "all") {
        where_clauses.push("(faction = ? OR faction = 'all')".to_string());
        bind_vals.push(rusqlite::types::Value::Text(sanitize_part(fac, 16)));
    }
    if q.mine == Some(true) {
        if let Some(u) = viewer {
            where_clauses.push("author_user_id = ?".to_string());
            bind_vals.push(rusqlite::types::Value::Integer(u.id));
        } else {
            return CommunityPackListResponse {
                total: 0,
                packs: Vec::new(),
            };
        }
    } else if let Some(author) = q.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        where_clauses.push("LOWER(author_name) LIKE ?".to_string());
        bind_vals.push(rusqlite::types::Value::Text(format!(
            "%{}%",
            author.to_ascii_lowercase()
        )));
    }
    if let Some(search) = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        for term in search.split_whitespace().take(6) {
            let pat = format!("%{}%", term.to_ascii_lowercase());
            where_clauses.push(
                "(LOWER(name) LIKE ? OR LOWER(tagline) LIKE ? OR LOWER(description) LIKE ? OR LOWER(author_name) LIKE ? OR LOWER(tags) LIKE ?)"
                    .to_string(),
            );
            for _ in 0..5 {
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
        "recent" | "new" => "ORDER BY updated_at DESC, downloads DESC",
        "name" => "ORDER BY LOWER(name) ASC",
        _ => "ORDER BY downloads DESC, updated_at DESC",
    };

    let count_sql = format!("SELECT COUNT(*) FROM community_packs {}", where_sql);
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
        "SELECT id, kind, slug, author_user_id, author_name, name, tagline, description,
                flavor, faction, version, tags, item_count, downloads, created_at, updated_at
         FROM community_packs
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
    if increment_downloads {
        let _ = conn.execute(
            "UPDATE community_packs SET downloads = downloads + 1 WHERE id = ?1",
            params![pack_id],
        );
    }

    let row: Option<(CommunityPackSummary, Vec<u8>)> = conn
        .query_row(
            "SELECT id, kind, slug, author_user_id, author_name, name, tagline, description,
                    flavor, faction, version, tags, item_count, downloads, created_at, updated_at,
                    payload_gz
             FROM community_packs WHERE id = ?1",
            params![pack_id],
            |r| {
                let summary = row_to_summary(r, viewer_uid)?;
                let gz: Vec<u8> = r.get(16)?;
                Ok((summary, gz))
            },
        )
        .optional()
        .map_err(|e| format!("DB query failed: {}", e))?;

    let Some((summary, gz)) = row else {
        return Ok(None);
    };
    let raw = gunzip_bytes(&gz)?;
    let payload: Value = serde_json::from_slice(&raw)
        .map_err(|e| format!("Corrupt pack payload JSON: {}", e))?;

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
        assert_eq!(addon_summary.author_name, "Thrall#1234");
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
                payload: detail.payload,
            },
            1_700_000_600,
        )
        .unwrap();
        assert_ne!(forked.id, lvl_summary.id);
        assert_eq!(forked.author_name, "Sylvanas#9999");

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
        assert_eq!(u2_mine.packs[0].author_name, "Sylvanas#9999");
    }
}
