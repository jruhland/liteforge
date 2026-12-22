use tokio_postgres::Client;

use crate::pg::fmt_pg_err;

pub async fn set_application_status(
    client: &Client,
    guild_id: i64,
    app_id: i64,
    status: &str,
) -> Result<(), String> {
    client
        .execute(
            "UPDATE guild_applications SET status = $1 WHERE id = $2 AND guild_id = $3",
            &[&status, &app_id, &guild_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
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

pub async fn upsert_wishlist_item(
    client: &Client,
    item: &UpsertWishlistItem<'_>,
) -> Result<(), String> {
    client
        .execute(
            "INSERT INTO guild_loot_wishlist
                (guild_id, user_id, member_name, character_name, item_id, item_name, boss_name, priority, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (guild_id, user_id, item_name) DO UPDATE SET
                member_name = EXCLUDED.member_name,
                character_name = EXCLUDED.character_name,
                item_id = EXCLUDED.item_id,
                boss_name = EXCLUDED.boss_name,
                priority = EXCLUDED.priority,
                updated_at = EXCLUDED.updated_at",
            &[
                &item.guild_id,
                &item.user_id,
                &item.member_name,
                &item.character_name,
                &item.item_id,
                &item.item_name,
                &item.boss_name,
                &item.priority,
                &item.now,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn delete_wishlist_item(
    client: &Client,
    guild_id: i64,
    user_id: i64,
    item_name: &str,
) -> Result<(), String> {
    client
        .execute(
            "DELETE FROM guild_loot_wishlist WHERE guild_id = $1 AND user_id = $2 AND item_name = $3",
            &[&guild_id, &user_id, &item_name],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn get_webhook(client: &Client, guild_id: i64) -> Option<(String, bool)> {
    client
        .query_opt(
            "SELECT discord_webhook_url, enabled FROM guild_webhooks WHERE guild_id = $1",
            &[&guild_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get::<_, String>(0), r.get::<_, bool>(1)))
}

pub async fn upsert_webhook(
    client: &Client,
    guild_id: i64,
    url: &str,
    enabled: bool,
    now: i64,
) -> Result<(), String> {
    client
        .execute(
            "INSERT INTO guild_webhooks (guild_id, discord_webhook_url, enabled, updated_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (guild_id) DO UPDATE SET
                discord_webhook_url = EXCLUDED.discord_webhook_url,
                enabled = EXCLUDED.enabled,
                updated_at = EXCLUDED.updated_at",
            &[&guild_id, &url, &enabled, &now],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn list_recent_loot_awards(
    client: &Client,
    guild_id: i64,
    limit: i64,
) -> Vec<(i64, i64, String, String, String, String, String, i64)> {
    client
        .query(
            "SELECT id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at
             FROM guild_loot_awards
             WHERE guild_id = $1
             ORDER BY awarded_at DESC
             LIMIT $2",
            &[&guild_id, &limit],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| {
                    (
                        r.get(0),
                        r.get(1),
                        r.get(2),
                        r.get(3),
                        r.get(4),
                        r.get(5),
                        r.get(6),
                        r.get(7),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}
