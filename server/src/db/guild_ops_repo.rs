use rusqlite::{params, Connection, OptionalExtension};

pub fn set_application_status(
    conn: &Connection,
    guild_id: i64,
    app_id: i64,
    status: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE guild_applications SET status = ?1 WHERE id = ?2 AND guild_id = ?3",
        params![status, app_id, guild_id],
    )?;
    Ok(())
}

pub struct UpsertWishlistItem<'a> {
    pub guild_id: i64,
    pub user_id: i64,
    pub member_name: &'a str,
    pub character_name: &'a str,
    pub item_id: i64,
    pub item_name: &'a str,
    pub boss_name: &'a str,
    pub priority: &'a str,
    pub now: i64,
}

pub fn upsert_wishlist_item(conn: &Connection, item: &UpsertWishlistItem<'_>) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO guild_loot_wishlist
            (guild_id, user_id, member_name, character_name, item_id, item_name, boss_name, priority, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            item.guild_id,
            item.user_id,
            item.member_name,
            item.character_name,
            item.item_id,
            item.item_name,
            item.boss_name,
            item.priority,
            item.now
        ],
    )?;
    Ok(())
}

pub fn delete_wishlist_item(
    conn: &Connection,
    guild_id: i64,
    user_id: i64,
    item_name: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM guild_loot_wishlist WHERE guild_id = ?1 AND user_id = ?2 AND item_name = ?3",
        params![guild_id, user_id, item_name],
    )?;
    Ok(())
}

pub fn get_webhook(conn: &Connection, guild_id: i64) -> Option<(String, bool)> {
    conn.query_row(
        "SELECT discord_webhook_url, enabled FROM guild_webhooks WHERE guild_id = ?1",
        params![guild_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0)),
    )
    .optional()
    .ok()
    .flatten()
}

pub fn upsert_webhook(
    conn: &Connection,
    guild_id: i64,
    url: &str,
    enabled: bool,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO guild_webhooks (guild_id, discord_webhook_url, enabled, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(guild_id) DO UPDATE SET
            discord_webhook_url = excluded.discord_webhook_url,
            enabled = excluded.enabled,
            updated_at = excluded.updated_at",
        params![guild_id, url, i64::from(enabled), now],
    )?;
    Ok(())
}

pub fn list_recent_loot_awards(
    conn: &Connection,
    guild_id: i64,
    limit: i64,
) -> Vec<(i64, i64, String, String, String, String, String, i64)> {
    conn.prepare(
        "SELECT id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at
         FROM guild_loot_awards
         WHERE guild_id = ?1
         ORDER BY awarded_at DESC
         LIMIT ?2",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![guild_id, limit], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}
