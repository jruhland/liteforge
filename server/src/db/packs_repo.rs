use rusqlite::{params, Connection, OptionalExtension};

pub fn is_guild_member(conn: &Connection, guild_id: i64, user_id: i64) -> bool {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM guild_members WHERE guild_id = ?1 AND user_id = ?2)",
        params![guild_id, user_id],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        != 0
}

pub fn get_guild_name(conn: &Connection, guild_id: i64) -> Option<String> {
    conn.query_row(
        "SELECT name FROM guilds WHERE id = ?1",
        params![guild_id],
        |r| r.get(0),
    )
    .optional()
    .unwrap_or(None)
}

pub fn delete_session_by_hash(conn: &Connection, token_hash: &str) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM sessions WHERE token_hash = ?1",
        params![token_hash],
    )?;
    Ok(())
}

pub fn delete_expired_oauth_pending(conn: &Connection, now: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM oauth_pending WHERE expires_at < ?1", params![now])?;
    Ok(())
}

pub fn delete_oauth_pending_by_poll_hash(
    conn: &Connection,
    poll_hash: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM oauth_pending WHERE poll_hash = ?1",
        params![poll_hash],
    )?;
    Ok(())
}
