use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicRaidListing {
    pub event_id: i64,
    pub guild_id: i64,
    pub guild_name: String,
    pub guild_slug: String,
    pub guild_faction: String,
    pub flavor: String,
    pub ruleset: String,
    pub realm: String,
    pub team_name: String,
    pub title: String,
    pub instance_name: String,
    pub starts_at: i64,
    pub max_size: i64,
    pub loot_rule: String,
    pub loot_notes: String,
    pub discord_synced: bool,
    pub tanks_confirmed: i64,
    pub healers_confirmed: i64,
    pub dps_confirmed: i64,
}

pub fn list_upcoming_public_raids(
    conn: &Connection,
    flavor: &str,
    instance_filter: &str,
    loot_rule_filter: &str,
    min_starts_at: i64,
) -> Vec<PublicRaidListing> {
    let fl = flavor.trim().to_ascii_lowercase();
    let inst = instance_filter.trim().to_ascii_lowercase();
    let lr = loot_rule_filter.trim().to_ascii_lowercase();

    conn.prepare(
        "SELECT
            e.id, e.guild_id, g.name, g.slug, g.faction, g.flavor, COALESCE(g.ruleset, 'default'), g.realm,
            COALESCE(t.name, ''), e.title, e.instance_name, e.starts_at, e.max_size,
            e.loot_rule, e.loot_notes, (e.discord_message_id != ''),
            (SELECT COUNT(*) FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'tank'),
            (SELECT COUNT(*) FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'healer'),
            (SELECT COUNT(*) FROM guild_raid_signups s WHERE s.event_id = e.id AND s.status = 'confirmed' AND s.role = 'dps')
         FROM guild_raid_events e
         JOIN guilds g ON g.id = e.guild_id
         LEFT JOIN guild_teams t ON t.id = e.team_id
         WHERE e.allow_pugs = 1
           AND e.starts_at >= ?1
           AND (?2 = '' OR ?2 = 'all' OR g.flavor = ?2)
           AND (?3 = '' OR LOWER(e.instance_name) = ?3)
           AND (?4 = '' OR ?4 = 'all' OR LOWER(e.loot_rule) = ?4)
         ORDER BY e.starts_at ASC
         LIMIT 100",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![min_starts_at, fl, inst, lr], |r| {
            Ok(PublicRaidListing {
                event_id: r.get(0)?,
                guild_id: r.get(1)?,
                guild_name: r.get(2)?,
                guild_slug: r.get(3)?,
                guild_faction: r.get(4)?,
                flavor: r.get(5)?,
                ruleset: r.get(6)?,
                realm: r.get(7)?,
                team_name: r.get(8)?,
                title: r.get(9)?,
                instance_name: r.get(10)?,
                starts_at: r.get(11)?,
                max_size: r.get(12)?,
                loot_rule: r.get(13)?,
                loot_notes: r.get(14)?,
                discord_synced: r.get::<_, i64>(15)? != 0,
                tanks_confirmed: r.get(16)?,
                healers_confirmed: r.get(17)?,
                dps_confirmed: r.get(18)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}
