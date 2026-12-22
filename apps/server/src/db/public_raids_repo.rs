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
