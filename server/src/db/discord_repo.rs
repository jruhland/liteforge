use rusqlite::{params, Connection, OptionalExtension};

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

pub fn find_linked_user(
    conn: &Connection,
    discord_user_id: &str,
) -> rusqlite::Result<Option<LinkedDiscordUser>> {
    conn.query_row(
        "SELECT l.user_id, COALESCE(u.battletag, l.discord_username)
         FROM user_discord_links l
         LEFT JOIN users u ON u.id = l.user_id
         WHERE l.discord_user_id = ?1",
        params![discord_user_id],
        |r| {
            Ok(LinkedDiscordUser {
                user_id: r.get(0)?,
                display_name: r.get(1)?,
            })
        },
    )
    .optional()
}

pub fn find_linked_user_id(
    conn: &Connection,
    discord_user_id: &str,
) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT user_id FROM user_discord_links WHERE discord_user_id = ?1",
        params![discord_user_id],
        |r| r.get(0),
    )
    .optional()
}

pub fn find_raid_event(
    conn: &Connection,
    event_id: i64,
) -> rusqlite::Result<Option<RaidEventRef>> {
    conn.query_row(
        "SELECT guild_id, title FROM guild_raid_events WHERE id = ?1",
        params![event_id],
        |r| {
            Ok(RaidEventRef {
                guild_id: r.get(0)?,
                title: r.get(1)?,
            })
        },
    )
    .optional()
}

pub fn is_guild_member(conn: &Connection, guild_id: i64, user_id: i64) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM guild_members WHERE guild_id = ?1 AND user_id = ?2",
        params![guild_id, user_id],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

pub fn find_user_signup(
    conn: &Connection,
    event_id: i64,
    user_id: i64,
) -> rusqlite::Result<Option<ExistingRaidSignup>> {
    conn.query_row(
        "SELECT id, character_name, role, sr_item
         FROM guild_raid_signups
         WHERE event_id = ?1 AND user_id = ?2
         LIMIT 1",
        params![event_id, user_id],
        |r| {
            Ok(ExistingRaidSignup {
                id: r.get(0)?,
                character_name: r.get(1)?,
                role: r.get(2)?,
                sr_item: r.get(3)?,
            })
        },
    )
    .optional()
}

pub fn update_discord_signup(
    conn: &Connection,
    signup_id: i64,
    character_name: &str,
    role: &str,
    status: &str,
    sr_item: &str,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE guild_raid_signups
         SET character_name = ?1, role = ?2, status = ?3, sr_item = ?4, updated_at = ?5
         WHERE id = ?6",
        params![character_name, role, status, sr_item, now, signup_id],
    )?;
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

pub fn insert_discord_signup(
    conn: &Connection,
    signup: &NewDiscordSignup<'_>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO guild_raid_signups
            (event_id, user_id, display_name, character_name, class_name, spec_note, role, status, is_pug, sr_item, sr_item_id, note, updated_at)
         VALUES (?1, ?2, ?3, ?4, '', '', ?5, ?6, ?7, ?8, 0, 'via Discord', ?9)",
        params![
            signup.event_id,
            signup.user_id,
            signup.display_name,
            signup.character_name,
            signup.role,
            signup.status,
            i64::from(signup.is_pug),
            signup.sr_item,
            signup.now
        ],
    )?;
    Ok(())
}

pub fn list_upcoming_raids_for_user(
    conn: &Connection,
    user_id: i64,
    min_starts_at: i64,
    limit: i64,
) -> Vec<UpcomingRaidRow> {
    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT e.id, g.name, e.title, e.starts_at, e.loot_rule
         FROM guild_raid_events e
         JOIN guilds g ON g.id = e.guild_id
         JOIN guild_members m ON m.guild_id = e.guild_id AND m.user_id = ?1
         WHERE e.starts_at >= ?2
         ORDER BY e.starts_at ASC
         LIMIT ?3",
    ) {
        if let Ok(rows) = stmt.query_map(params![user_id, min_starts_at, limit], |r| {
            Ok(UpcomingRaidRow {
                event_id: r.get(0)?,
                guild_name: r.get(1)?,
                title: r.get(2)?,
                starts_at: r.get(3)?,
                loot_rule: r.get(4)?,
            })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}
