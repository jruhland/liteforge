//! Managed Postgres auth, session, and guild queries (`users`, `sessions`,
//! `guilds`, `guild_members`) over `deadpool-postgres`.

use axum::http::HeaderMap;
use serde::Serialize;

use crate::packs_auth::{extract_bearer_token, extract_cookie_token, sha256_hex, AuthUser};
use crate::pg;

const SESSION_TTL_SECS: i64 = 30 * 24 * 3600;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PgGuildSummary {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub realm: String,
    pub ruleset: String,
    pub flavor: String,
    pub faction: String,
    pub role: String,
    pub invite_code: String,
    pub member_count: i64,
}

fn now_secs_i64() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Resolves a raw bearer or cookie session token to an `AuthUser` in Postgres.
pub async fn authenticate_token_pg(raw_token: &str, now_secs: i64) -> Option<AuthUser> {
    let client = pg::get_client().await?;
    let hash = sha256_hex(raw_token);
    let row = client
        .query_opt(
            "SELECT u.id, u.bnet_sub, u.battletag, u.created_at,
                    (u.bnet_access_token IS NOT NULL AND u.bnet_access_token <> ''
                     AND (COALESCE(u.bnet_token_expires_at, 0) = 0 OR u.bnet_token_expires_at > $2)
                     AND COALESCE(u.bnet_token_scope, '') LIKE '%wow.profile%')
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = $1 AND s.expires_at > $2
             LIMIT 1",
            &[&hash, &now_secs],
        )
        .await
        .ok()??;
    Some(AuthUser {
        id: row.get(0),
        bnet_sub: row.get(1),
        battletag: row.get(2),
        created_at: row.get(3),
        has_wow_profile_scope: row.get(4),
    })
}

/// Authenticates an HTTP request's `Authorization: Bearer` or `lf_session` cookie against Postgres.
pub async fn authenticate_headers_pg(headers: &HeaderMap) -> Option<AuthUser> {
    let now = now_secs_i64();
    if let Some(bearer) = extract_bearer_token(headers) {
        if let Some(u) = authenticate_token_pg(&bearer, now).await {
            return Some(u);
        }
    }
    if let Some(cookie_tok) = extract_cookie_token(headers) {
        if let Some(u) = authenticate_token_pg(&cookie_tok, now).await {
            return Some(u);
        }
    }
    None
}

/// Upserts a Battle.net user and returns `(AuthUser, raw_session_token)` in Postgres.
#[allow(dead_code)]
pub async fn upsert_bnet_user_and_session_pg(
    bnet_sub: &str,
    battletag: &str,
    now_secs: i64,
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
    let client = pg::get_client()
        .await
        .ok_or_else(|| "Database unavailable".to_string())?;
    let row = client
        .query_one(
            "INSERT INTO users (bnet_sub, battletag, created_at, last_login_at)
             VALUES ($1, $2, $3, $3)
             ON CONFLICT (bnet_sub) DO UPDATE SET
                battletag = EXCLUDED.battletag,
                last_login_at = EXCLUDED.last_login_at
             RETURNING id, bnet_sub, battletag, created_at",
            &[&clean_sub, &display_tag, &now_secs],
        )
        .await
        .map_err(|e| format!("Failed upserting user: {}", pg::fmt_pg_err(&e)))?;
    let user = AuthUser {
        id: row.get(0),
        bnet_sub: row.get(1),
        battletag: row.get(2),
        created_at: row.get(3),
        has_wow_profile_scope: false,
    };
    let raw_token = create_session_for_user_pg(user.id, now_secs).await?;
    Ok((user, raw_token))
}

/// Creates a session token row in Postgres (`sessions`) and returns the raw token.
#[allow(dead_code)]
pub async fn create_session_for_user_pg(user_id: i64, now_secs: i64) -> Result<String, String> {
    let client = pg::get_client()
        .await
        .ok_or_else(|| "Database unavailable".to_string())?;
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("CSPRNG failed: {e}"))?;
    let mut hex = String::with_capacity(64);
    for b in bytes {
        hex.push_str(&format!("{b:02x}"));
    }
    let raw_token = format!("lf_{hex}");
    let token_hash = sha256_hex(&raw_token);
    let expires_at = now_secs + SESSION_TTL_SECS;
    client
        .execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
             VALUES ($1, $2, $3, $4)",
            &[&token_hash, &user_id, &now_secs, &expires_at],
        )
        .await
        .map_err(|e| format!("Failed creating session: {}", pg::fmt_pg_err(&e)))?;
    Ok(raw_token)
}

/// Deletes a session token row (logout) from Postgres.
#[allow(dead_code)]
pub async fn delete_session(token_hash: &str) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute("DELETE FROM sessions WHERE token_hash = $1", &[&token_hash])
        .await
        .is_ok()
}

/// Returns the user's role in a guild (`"owner"`, `"officer"`, `"member"`) if a member.
#[allow(dead_code)]
pub async fn guild_member_role_pg(guild_id: i64, user_id: i64) -> Option<String> {
    let client = pg::get_client().await?;
    client
        .query_opt(
            "SELECT role FROM guild_members WHERE guild_id = $1 AND user_id = $2 LIMIT 1",
            &[&guild_id, &user_id],
        )
        .await
        .ok()?
        .map(|r| r.get(0))
}

/// Returns true if the user is an owner or officer of `guild_id`.
#[allow(dead_code)]
pub async fn is_guild_officer_pg(guild_id: i64, user_id: i64) -> bool {
    matches!(
        guild_member_role_pg(guild_id, user_id).await.as_deref(),
        Some("owner") | Some("officer")
    )
}

/// Lists guilds a user belongs to directly from Postgres (`guilds JOIN guild_members`).
pub async fn list_user_guilds(user_id: i64) -> Option<Vec<PgGuildSummary>> {
    let client = pg::get_client().await?;
    let rows = client
        .query(
            "SELECT g.id, g.name, g.slug, g.realm, g.ruleset, g.flavor, g.faction,
                    gm.role, g.invite_code,
                    (SELECT COUNT(*)::BIGINT FROM guild_members gm2 WHERE gm2.guild_id = g.id)
             FROM guilds g
             JOIN guild_members gm ON gm.guild_id = g.id
             WHERE gm.user_id = $1
             ORDER BY g.created_at ASC",
            &[&user_id],
        )
        .await
        .ok()?;
    Some(
        rows.into_iter()
            .map(|r| PgGuildSummary {
                id: r.get(0),
                name: r.get(1),
                slug: r.get(2),
                realm: r.get(3),
                ruleset: r.get(4),
                flavor: r.get(5),
                faction: r.get(6),
                role: r.get(7),
                invite_code: r.get(8),
                member_count: r.get(9),
            })
            .collect(),
    )
}
