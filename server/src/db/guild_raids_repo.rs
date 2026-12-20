use rusqlite::{params, Connection, OptionalExtension};

pub fn get_discord_link(
    conn: &Connection,
    user_id: i64,
) -> rusqlite::Result<Option<(String, String, i64)>> {
    conn.query_row(
        "SELECT discord_user_id, discord_username, linked_at
         FROM user_discord_links WHERE user_id = ?1",
        params![user_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
}

pub fn save_discord_oauth_state(
    conn: &Connection,
    state: &str,
    user_id: i64,
    return_to: &str,
    expires_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO discord_oauth_states (state, user_id, return_to, expires_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![state, user_id, return_to, expires_at],
    )?;
    Ok(())
}

pub fn consume_discord_oauth_state(
    conn: &Connection,
    state: &str,
) -> Option<(i64, String, i64)> {
    let found = conn
        .query_row(
            "SELECT user_id, return_to, expires_at FROM discord_oauth_states WHERE state = ?1",
            params![state],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .unwrap_or(None);
    let _ = conn.execute(
        "DELETE FROM discord_oauth_states WHERE state = ?1",
        params![state],
    );
    found
}

pub fn upsert_discord_link(
    conn: &Connection,
    user_id: i64,
    discord_user_id: &str,
    discord_username: &str,
    linked_at: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO user_discord_links (user_id, discord_user_id, discord_username, linked_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(user_id) DO UPDATE SET
           discord_user_id = excluded.discord_user_id,
           discord_username = excluded.discord_username,
           linked_at = excluded.linked_at",
        params![user_id, discord_user_id, discord_username, linked_at],
    )?;
    Ok(())
}

pub fn delete_discord_link(conn: &Connection, user_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM user_discord_links WHERE user_id = ?1",
        params![user_id],
    )?;
    Ok(())
}

pub fn create_team(
    conn: &Connection,
    guild_id: i64,
    name: &str,
    raid_days: &str,
    default_loot_rule: &str,
    description: &str,
    created_at: i64,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO guild_teams (guild_id, name, raid_days, default_loot_rule, description, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![guild_id, name, raid_days, default_loot_rule, description, created_at],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_team(conn: &Connection, guild_id: i64, team_id: i64) -> rusqlite::Result<()> {
    let _ = conn.execute(
        "UPDATE guild_raid_events SET team_id = NULL WHERE guild_id = ?1 AND team_id = ?2",
        params![guild_id, team_id],
    );
    conn.execute(
        "DELETE FROM guild_teams WHERE id = ?1 AND guild_id = ?2",
        params![team_id, guild_id],
    )?;
    Ok(())
}

pub fn set_event_discord_message_id(
    conn: &Connection,
    event_id: i64,
    message_id: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE guild_raid_events SET discord_message_id = ?1 WHERE id = ?2",
        params![message_id, event_id],
    )?;
    Ok(())
}

pub fn delete_signup(conn: &Connection, signup_id: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM guild_raid_signups WHERE id = ?1",
        params![signup_id],
    )
}
