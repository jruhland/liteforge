use tokio_postgres::Client;

use crate::pg::fmt_pg_err;

pub struct NewLootAward<'a> {
    pub guild_id: i64,
    pub item_id: i64,
    pub item_name: &'a str,
    pub boss_name: &'a str,
    pub awarded_to: &'a str,
    pub note: &'a str,
    pub awarded_by: &'a str,
    pub awarded_at: i64,
}

/// Inserts a loot award if an identical `(guild_id, item_id, item_name, awarded_to, awarded_at)`
/// row does not already exist. Returns `true` if inserted, `false` if deduplicated.
pub async fn insert_award_idempotent(
    client: &Client,
    award: &NewLootAward<'_>,
) -> Result<bool, String> {
    let exists: i64 = client
        .query_one(
            "SELECT COUNT(*)::BIGINT FROM guild_loot_awards
             WHERE guild_id = $1 AND item_id = $2 AND item_name = $3
               AND awarded_to = $4 AND awarded_at = $5",
            &[
                &award.guild_id,
                &award.item_id,
                &award.item_name,
                &award.awarded_to,
                &award.awarded_at,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?
        .get(0);
    if exists > 0 {
        return Ok(false);
    }

    client
        .execute(
            "INSERT INTO guild_loot_awards
                (guild_id, item_id, item_name, boss_name, awarded_to, note, awarded_by, awarded_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                &award.guild_id,
                &award.item_id,
                &award.item_name,
                &award.boss_name,
                &award.awarded_to,
                &award.note,
                &award.awarded_by,
                &award.awarded_at,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(true)
}
