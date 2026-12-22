//! Managed Postgres auth, session, and guild queries (`users`, `sessions`,
//! `guilds`, `guild_members`) over `deadpool-postgres`.

use serde::Serialize;

use crate::pg;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PgAuthUser {
    pub id: i64,
    pub bnet_sub: String,
    pub battletag: String,
}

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

/// Resolves a session `token_hash` to an authenticated user if unexpired.
#[allow(dead_code)]
pub async fn find_user_by_session_hash(token_hash: &str, now_secs: i64) -> Option<PgAuthUser> {
    let client = pg::get_client().await?;
    let row = client
        .query_opt(
            "SELECT u.id, u.bnet_sub, u.battletag
             FROM sessions s
             JOIN users u ON u.id = s.user_id
             WHERE s.token_hash = $1 AND s.expires_at > $2
             LIMIT 1",
            &[&token_hash, &now_secs],
        )
        .await
        .ok()??;
    Some(PgAuthUser {
        id: row.get(0),
        bnet_sub: row.get(1),
        battletag: row.get(2),
    })
}

/// Upserts a Battle.net user and returns their Postgres `id`.
#[allow(dead_code)]
pub async fn upsert_user(bnet_sub: &str, battletag: &str, now_secs: i64) -> Option<i64> {
    let client = pg::get_client().await?;
    let row = client
        .query_one(
            "INSERT INTO users (bnet_sub, battletag, created_at, last_login_at)
             VALUES ($1, $2, $3, $3)
             ON CONFLICT (bnet_sub) DO UPDATE SET
                battletag = EXCLUDED.battletag,
                last_login_at = EXCLUDED.last_login_at
             RETURNING id",
            &[&bnet_sub, &battletag, &now_secs],
        )
        .await
        .ok()?;
    Some(row.get(0))
}

/// Creates a session token row in Postgres (`sessions`).
#[allow(dead_code)]
pub async fn create_session(token_hash: &str, user_id: i64, now_secs: i64, expires_at: i64) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    client
        .execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (token_hash) DO NOTHING",
            &[&token_hash, &user_id, &now_secs, &expires_at],
        )
        .await
        .is_ok()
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

/// Lists guilds a user belongs to directly from Postgres (`guilds JOIN guild_members`).
#[allow(dead_code)]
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
