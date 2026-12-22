use tokio_postgres::Client;

use crate::pg::fmt_pg_err;

pub async fn get_discord_link(
    client: &Client,
    user_id: i64,
) -> Result<Option<(String, String, i64)>, String> {
    let row = client
        .query_opt(
            "SELECT discord_user_id, discord_username, linked_at
             FROM user_discord_links WHERE user_id = $1",
            &[&user_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.map(|r| (r.get(0), r.get(1), r.get(2))))
}

pub async fn save_discord_oauth_state(
    client: &Client,
    state: &str,
    user_id: i64,
    return_to: &str,
    expires_at: i64,
) -> Result<(), String> {
    client
        .execute(
            "INSERT INTO discord_oauth_states (state, user_id, return_to, expires_at)
             VALUES ($1, $2, $3, $4)",
            &[&state, &user_id, &return_to, &expires_at],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn consume_discord_oauth_state(
    client: &Client,
    state: &str,
) -> Option<(i64, String, i64)> {
    client
        .query_opt(
            "DELETE FROM discord_oauth_states
             WHERE state = $1
             RETURNING user_id, return_to, expires_at",
            &[&state],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
}

pub async fn upsert_discord_link(
    client: &Client,
    user_id: i64,
    discord_user_id: &str,
    discord_username: &str,
    linked_at: i64,
) -> Result<(), String> {
    client
        .execute(
            "INSERT INTO user_discord_links (user_id, discord_user_id, discord_username, linked_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (user_id) DO UPDATE SET
               discord_user_id = EXCLUDED.discord_user_id,
               discord_username = EXCLUDED.discord_username,
               linked_at = EXCLUDED.linked_at",
            &[&user_id, &discord_user_id, &discord_username, &linked_at],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn delete_discord_link(client: &Client, user_id: i64) -> Result<(), String> {
    client
        .execute(
            "DELETE FROM user_discord_links WHERE user_id = $1",
            &[&user_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn create_team(
    client: &Client,
    guild_id: i64,
    name: &str,
    raid_days: &str,
    default_loot_rule: &str,
    description: &str,
    created_at: i64,
) -> Result<i64, String> {
    let row = client
        .query_one(
            "INSERT INTO guild_teams (guild_id, name, raid_days, default_loot_rule, description, created_at)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id",
            &[
                &guild_id,
                &name,
                &raid_days,
                &default_loot_rule,
                &description,
                &created_at,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.get(0))
}

pub async fn delete_team(client: &Client, guild_id: i64, team_id: i64) -> Result<(), String> {
    let _ = client
        .execute(
            "UPDATE guild_raid_events SET team_id = NULL WHERE guild_id = $1 AND team_id = $2",
            &[&guild_id, &team_id],
        )
        .await;
    client
        .execute(
            "DELETE FROM guild_teams WHERE id = $1 AND guild_id = $2",
            &[&team_id, &guild_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn set_event_discord_message_id(
    client: &Client,
    event_id: i64,
    message_id: &str,
) -> Result<(), String> {
    client
        .execute(
            "UPDATE guild_raid_events SET discord_message_id = $1 WHERE id = $2",
            &[&message_id, &event_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn delete_signup(client: &Client, signup_id: i64) -> Result<u64, String> {
    client
        .execute(
            "DELETE FROM guild_raid_signups WHERE id = $1",
            &[&signup_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))
}
