use tokio_postgres::Client;

use crate::pg::fmt_pg_err;

pub struct LinkedDiscordUser {
    pub user_id: i64,
    pub display_name: String,
}

pub struct RaidEventRef {
    pub guild_id: i64,
    pub title: String,
}

pub struct ExistingRaidSignup {
    pub id: i64,
    pub character_name: String,
    pub role: String,
    pub sr_item: String,
}

pub struct UpcomingRaidRow {
    pub event_id: i64,
    pub guild_name: String,
    pub title: String,
    pub starts_at: i64,
    pub loot_rule: String,
}

pub async fn find_linked_user(
    client: &Client,
    discord_user_id: &str,
) -> Result<Option<LinkedDiscordUser>, String> {
    let row = client
        .query_opt(
            "SELECT l.user_id, COALESCE(u.battletag, l.discord_username)
             FROM user_discord_links l
             LEFT JOIN users u ON u.id = l.user_id
             WHERE l.discord_user_id = $1",
            &[&discord_user_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.map(|r| LinkedDiscordUser {
        user_id: r.get(0),
        display_name: r.get(1),
    }))
}

pub async fn find_linked_user_id(
    client: &Client,
    discord_user_id: &str,
) -> Result<Option<i64>, String> {
    let row = client
        .query_opt(
            "SELECT user_id FROM user_discord_links WHERE discord_user_id = $1",
            &[&discord_user_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.map(|r| r.get(0)))
}

pub async fn find_raid_event(
    client: &Client,
    event_id: i64,
) -> Result<Option<RaidEventRef>, String> {
    let row = client
        .query_opt(
            "SELECT guild_id, title FROM guild_raid_events WHERE id = $1",
            &[&event_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.map(|r| RaidEventRef {
        guild_id: r.get(0),
        title: r.get(1),
    }))
}

pub async fn is_guild_member(client: &Client, guild_id: i64, user_id: i64) -> bool {
    client
        .query_one(
            "SELECT EXISTS(SELECT 1 FROM guild_members WHERE guild_id = $1 AND user_id = $2)",
            &[&guild_id, &user_id],
        )
        .await
        .map(|r| r.get::<_, bool>(0))
        .unwrap_or(false)
}

pub async fn find_user_signup(
    client: &Client,
    event_id: i64,
    user_id: i64,
) -> Result<Option<ExistingRaidSignup>, String> {
    let row = client
        .query_opt(
            "SELECT id, character_name, role, sr_item
             FROM guild_raid_signups
             WHERE event_id = $1 AND user_id = $2
             LIMIT 1",
            &[&event_id, &user_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.map(|r| ExistingRaidSignup {
        id: r.get(0),
        character_name: r.get(1),
        role: r.get(2),
        sr_item: r.get(3),
    }))
}

pub async fn update_discord_signup(
    client: &Client,
    signup_id: i64,
    character_name: &str,
    role: &str,
    status: &str,
    sr_item: &str,
    now: i64,
) -> Result<(), String> {
    client
        .execute(
            "UPDATE guild_raid_signups
             SET character_name = $1, role = $2, status = $3, sr_item = $4, updated_at = $5
             WHERE id = $6",
            &[&character_name, &role, &status, &sr_item, &now, &signup_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub struct NewDiscordSignup<'a> {
    pub event_id: i64,
    pub user_id: i64,
    pub display_name: &'a str,
    pub character_name: &'a str,
    pub role: &'a str,
    pub status: &'a str,
    pub is_pug: bool,
    pub sr_item: &'a str,
    pub now: i64,
}

pub async fn insert_discord_signup(
    client: &Client,
    signup: &NewDiscordSignup<'_>,
) -> Result<(), String> {
    client
        .execute(
            "INSERT INTO guild_raid_signups
                (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
             VALUES ($1, $2, $3, $4, '', '', $5, $6, $7, $8, 0, 'via Discord', $9)",
            &[
                &signup.event_id,
                &signup.user_id,
                &signup.display_name,
                &signup.character_name,
                &signup.role,
                &signup.status,
                &signup.is_pug,
                &signup.sr_item,
                &signup.now,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(())
}

pub async fn list_upcoming_raids_for_user(
    client: &Client,
    user_id: i64,
    min_starts_at: i64,
    limit: i64,
) -> Vec<UpcomingRaidRow> {
    client
        .query(
            "SELECT e.id, g.name, e.title, e.starts_at, e.loot_rule
             FROM guild_raid_events e
             JOIN guilds g ON g.id = e.guild_id
             JOIN guild_members m ON m.guild_id = e.guild_id AND m.user_id = $1
             WHERE e.starts_at >= $2
             ORDER BY e.starts_at ASC
             LIMIT $3",
            &[&user_id, &min_starts_at, &limit],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| UpcomingRaidRow {
                    event_id: r.get(0),
                    guild_name: r.get(1),
                    title: r.get(2),
                    starts_at: r.get(3),
                    loot_rule: r.get(4),
                })
                .collect()
        })
        .unwrap_or_default()
}
