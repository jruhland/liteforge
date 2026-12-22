use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::AppState;

// ============================================================================
// Official Blizzard Hall of Fame (Race to World First) & Guild Achievements
// Uses Blizzard's first-party Battle.net Game Data API via server OAuth
// client_credentials:
//   - /data/wow/journal-expansion/index & /data/wow/journal-expansion/{id}
//   - /data/wow/leaderboard/hall-of-fame/{raid}/{faction}
//   - /data/wow/guild/{realmSlug}/{nameSlug}/achievements
// ============================================================================

const DEFAULT_POLL_INTERVAL_SECS: u64 = 1800; // 30 minutes
const GUILD_ACHIEVEMENT_TTL_SECS: i64 = 6 * 3600; // refresh each guild at most every 6h
const MAX_GUILDS_PER_SYNC_PASS: usize = 36;

/// Fallback slugs for recent Retail raids in case Blizzard's journal API is
/// temporarily unreachable or uses a non-obvious slug.
const FALLBACK_RETAIL_RAIDS: &[(&str, &str, i64)] = &[
    ("manaforge-omega", "Manaforge Omega", 514),
    ("liberation-of-undermine", "Liberation of Undermine", 514),
    ("nerubar-palace", "Nerub-ar Palace", 514),
    ("amirdrassil-the-dreams-hope", "Amirdrassil, the Dream's Hope", 503),
];

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn slugify_bnet_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch == '\'' || ch == '\u{2019}' {
            continue;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Convert a Blizzard journal raid name to its Hall of Fame leaderboard slug.
/// Handles special hyphenated raid names like `"Nerub-ar Palace"` -> `"nerubar-palace"`.
pub fn slugify_raid_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.eq_ignore_ascii_case("Nerub-ar Palace") {
        return "nerubar-palace".to_string();
    }
    slugify_bnet_name(trimmed)
}

/// Canonical LiteForge guild slug combining guild name + realm so World First
/// guilds across different realms never collide.
pub fn canonical_world_guild_slug(guild_name: &str, realm_slug: &str) -> String {
    let g = slugify_bnet_name(guild_name);
    let r = slugify_bnet_name(realm_slug);
    if r.is_empty() {
        g
    } else if g.is_empty() {
        r
    } else {
        format!("{}-{}", g, r)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldFirstEntry {
    pub flavor: String,
    pub raid_slug: String,
    pub raid_name: String,
    pub expansion_id: i64,
    pub faction: String,
    pub region: String,
    pub faction_rank: i32,
    pub world_rank: i32,
    pub bnet_guild_id: i64,
    pub guild_name: String,
    pub guild_slug: String,
    pub realm_name: String,
    pub realm_slug: String,
    pub completed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HallOfFameRaidSummary {
    pub raid_slug: String,
    pub raid_name: String,
    pub expansion_id: i64,
    pub entry_count: i64,
    pub world_first_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuildAchievementRow {
    pub achievement_id: i64,
    pub achievement_name: String,
    pub difficulty: String,
    pub is_raid_kill: bool,
    pub is_milestone: bool,
    pub completed_at: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedGuildAchievement {
    pub achievement_id: i64,
    pub achievement_name: String,
    pub difficulty: String,
    pub is_raid_kill: bool,
    pub is_milestone: bool,
    pub completed_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct HallOfFameQuery {
    #[serde(default)]
    pub flavor: Option<String>,
    #[serde(default)]
    pub raid: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct GuildAchievementsQuery {
    #[serde(default)]
    pub flavor: Option<String>,
    #[serde(default)]
    pub raid_only: Option<bool>,
}

/// Infer region code from a Blizzard Hall of Fame entry's `region` field or
/// nested `key.href` (`https://eu.api.blizzard.com/...`).
fn infer_region_from_entry(entry: &serde_json::Value) -> String {
    if let Some(r) = entry.get("region").and_then(|v| v.as_str()) {
        let low = r.trim().to_ascii_lowercase();
        if !low.is_empty() {
            return low;
        }
    }
    if let Some(href) = entry
        .pointer("/guild/realm/key/href")
        .or_else(|| entry.pointer("/guild/key/href"))
        .and_then(|v| v.as_str())
    {
        for reg in ["us", "eu", "kr", "tw", "cn"] {
            if href.contains(&format!("//{}.api.blizzard.com", reg))
                || href.contains(&format!("namespace=dynamic-{}", reg))
                || href.contains(&format!("namespace=profile-{}", reg))
            {
                return reg.to_string();
            }
        }
    }
    String::new()
}

/// Parse one faction payload from Blizzard's `/data/wow/leaderboard/hall-of-fame/{raid}/{faction}`.
pub fn parse_hall_of_fame_payload(
    val: &serde_json::Value,
    flavor: &str,
    raid_slug: &str,
    raid_name: &str,
    expansion_id: i64,
    faction: &str,
) -> Vec<WorldFirstEntry> {
    let Some(entries) = val.get("entries").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(entries.len());
    for item in entries {
        let Some(guild) = item.get("guild") else {
            continue;
        };
        let guild_name = guild
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if guild_name.is_empty() {
            continue;
        }
        let bnet_guild_id = guild.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let realm_name = guild
            .pointer("/realm/name")
            .and_then(|v| v.as_str())
            .or_else(|| guild.pointer("/realm/name/en_US").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        let realm_slug = guild
            .pointer("/realm/slug")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| slugify_bnet_name(&realm_name));
        let faction_rank = item.get("rank").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        let raw_ts = item.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
        // Blizzard timestamps are milliseconds; normalize to Unix seconds.
        let completed_at = if raw_ts > 10_000_000_000 {
            raw_ts / 1000
        } else {
            raw_ts
        };
        if completed_at <= 0 {
            continue;
        }
        let region = infer_region_from_entry(item);
        let guild_slug = canonical_world_guild_slug(&guild_name, &realm_slug);

        out.push(WorldFirstEntry {
            flavor: flavor.to_string(),
            raid_slug: raid_slug.to_string(),
            raid_name: raid_name.to_string(),
            expansion_id,
            faction: faction.to_ascii_lowercase(),
            region,
            faction_rank,
            world_rank: faction_rank,
            bnet_guild_id,
            guild_name,
            guild_slug,
            realm_name: if realm_name.is_empty() {
                realm_slug.clone()
            } else {
                realm_name
            },
            realm_slug,
            completed_at,
        });
    }
    out
}

/// Merge Alliance + Horde Hall of Fame entries and compute true global World Ranks
/// ordered by earliest kill timestamp (`completed_at ASC`), tie-broken by faction rank.
pub fn merge_and_rank_world_first(mut entries: Vec<WorldFirstEntry>) -> Vec<WorldFirstEntry> {
    // Deduplicate same guild on same realm (can happen if a guild faction-changed mid-tier)
    entries.sort_by(|a, b| {
        a.completed_at
            .cmp(&b.completed_at)
            .then_with(|| a.faction_rank.cmp(&b.faction_rank))
            .then_with(|| a.guild_slug.cmp(&b.guild_slug))
    });
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(entries.len());
    for mut entry in entries {
        let key = (entry.guild_slug.clone(), entry.realm_slug.clone());
        if seen.insert(key) {
            entry.world_rank = (merged.len() + 1) as i32;
            merged.push(entry);
        }
    }
    merged
}

/// Classify a Blizzard guild achievement by title to determine whether it represents
/// a raid boss kill or prestige milestone (Hall of Fame, Cutting Edge, Ahead of the Curve).
pub fn classify_guild_achievement(name: &str) -> (bool, bool, &'static str) {
    let trimmed = name.trim();
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("hall of fame:") {
        return (true, true, "mythic");
    }
    if low.starts_with("cutting edge:") {
        return (true, true, "mythic");
    }
    if low.starts_with("ahead of the curve:") {
        return (true, true, "heroic");
    }
    if low.starts_with("mythic:") {
        return (true, false, "mythic");
    }
    if low.starts_with("heroic:") {
        return (true, false, "heroic");
    }
    if low.contains("guild edition") {
        let diff = if low.contains("mythic") {
            "mythic"
        } else if low.contains("heroic") {
            "heroic"
        } else {
            "normal"
        };
        return (true, false, diff);
    }
    (false, false, "")
}

/// Parse Blizzard `/data/wow/guild/{realm}/{name}/achievements` JSON response.
pub fn parse_guild_achievements_payload(val: &serde_json::Value) -> Vec<ParsedGuildAchievement> {
    let Some(list) = val.get("achievements").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list {
        let Some(raw_ts) = item.get("completed_timestamp").and_then(|v| v.as_i64()) else {
            continue;
        };
        let completed_at = if raw_ts > 10_000_000_000 {
            raw_ts / 1000
        } else {
            raw_ts
        };
        if completed_at <= 0 {
            continue;
        }
        let achievement_id = item
            .get("id")
            .and_then(|v| v.as_i64())
            .or_else(|| item.pointer("/achievement/id").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        if achievement_id <= 0 {
            continue;
        }
        let achievement_name = item
            .pointer("/achievement/name")
            .and_then(|v| v.as_str())
            .or_else(|| item.pointer("/achievement/name/en_US").and_then(|v| v.as_str()))
            .unwrap_or("")
            .trim()
            .to_string();
        if achievement_name.is_empty() {
            continue;
        }
        let (is_raid_kill, is_milestone, diff) = classify_guild_achievement(&achievement_name);
        // Persist all raid kills, milestones, plus top-level guild raid achievements
        if !is_raid_kill && !is_milestone {
            continue;
        }
        out.push(ParsedGuildAchievement {
            achievement_id,
            achievement_name,
            difficulty: diff.to_string(),
            is_raid_kill,
            is_milestone,
            completed_at,
        });
    }
    out.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
    out
}

/// Discover recent Retail raid slugs dynamically from Blizzard's Journal Expansion API,
/// combined with our curated fallback list.
async fn discover_retail_raids(http: &reqwest::Client, token: &str) -> Vec<(String, String, i64)> {
    let mut discovered: Vec<(String, String, i64)> = Vec::new();
    let mut seen_slugs: HashSet<String> = HashSet::new();

    if let Ok(resp) = http
        .get("https://us.api.blizzard.com/data/wow/journal-expansion/index?namespace=static-us&locale=en_US")
        .bearer_auth(token)
        .timeout(Duration::from_secs(12))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if let Some(tiers) = val.get("tiers").and_then(|v| v.as_array()) {
                    let mut tier_ids: Vec<(i64, String)> = tiers
                        .iter()
                        .filter_map(|t| {
                            let id = t.get("id")?.as_i64()?;
                            let name = t.get("name")?.as_str()?.trim().to_string();
                            // Skip synthetic "Current Season" tier (id 505 / etc.) only if desired,
                            // keeping real expansions sorted newest first.
                            Some((id, name))
                        })
                        .collect();
                    tier_ids.sort_by(|a, b| b.0.cmp(&a.0));

                    for (exp_id, _exp_name) in tier_ids.into_iter().take(4) {
                        let url = format!(
                            "https://us.api.blizzard.com/data/wow/journal-expansion/{}?namespace=static-us&locale=en_US",
                            exp_id
                        );
                        if let Ok(er) = http
                            .get(&url)
                            .bearer_auth(token)
                            .timeout(Duration::from_secs(12))
                            .send()
                            .await
                        {
                            if er.status().is_success() {
                                if let Ok(ev) = er.json::<serde_json::Value>().await {
                                    if let Some(raids) = ev.get("raids").and_then(|v| v.as_array()) {
                                        for r in raids.iter().rev() {
                                            let Some(rname) =
                                                r.get("name").and_then(|v| v.as_str())
                                            else {
                                                continue;
                                            };
                                            let slug = slugify_raid_name(rname);
                                            if !slug.is_empty() && seen_slugs.insert(slug.clone()) {
                                                discovered.push((
                                                    slug,
                                                    rname.trim().to_string(),
                                                    exp_id,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(120)).await;
                    }
                }
            }
        }
    }

    for (slug, name, exp_id) in FALLBACK_RETAIL_RAIDS {
        if seen_slugs.insert((*slug).to_string()) {
            discovered.push(((*slug).to_string(), (*name).to_string(), *exp_id));
        }
    }

    // Cap to most recent 6 candidate raids to stay polite with Blizzard API quotas.
    discovered.truncate(6);
    discovered
}

async fn sync_hall_of_fame_once(http: &reqwest::Client, token: &str) -> usize {
    let Some(client) = crate::pg::get_client().await else {
        return 0;
    };
    let raids = discover_retail_raids(http, token).await;
    let now = now_secs();
    let mut total_upserted = 0usize;

    for (raid_slug, raid_name, expansion_id) in raids {
        let mut combined: Vec<WorldFirstEntry> = Vec::new();
        for faction in ["alliance", "horde"] {
            let url = format!(
                "https://us.api.blizzard.com/data/wow/leaderboard/hall-of-fame/{}/{}?namespace=dynamic-us&locale=en_US",
                raid_slug, faction
            );
            match http
                .get(&url)
                .bearer_auth(token)
                .timeout(Duration::from_secs(12))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        let parsed = parse_hall_of_fame_payload(
                            &val,
                            "retail",
                            &raid_slug,
                            &raid_name,
                            expansion_id,
                            faction,
                        );
                        combined.extend(parsed);
                    }
                }
                Ok(resp) if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS => {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }

        if combined.is_empty() {
            continue;
        }
        let ranked = merge_and_rank_world_first(combined);
        for e in ranked {
            let res = client
                .execute(
                    "INSERT INTO world_first_entries (
                        flavor, raid_slug, raid_name, expansion_id, faction, region,
                        faction_rank, world_rank, bnet_guild_id, guild_name, guild_slug,
                        realm_name, realm_slug, completed_at, synced_at
                     ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
                     ON CONFLICT (flavor, raid_slug, faction, guild_slug, realm_slug)
                     DO UPDATE SET
                        raid_name     = EXCLUDED.raid_name,
                        expansion_id  = GREATEST(world_first_entries.expansion_id, EXCLUDED.expansion_id),
                        region        = CASE WHEN EXCLUDED.region <> '' THEN EXCLUDED.region ELSE world_first_entries.region END,
                        faction_rank  = EXCLUDED.faction_rank,
                        world_rank    = EXCLUDED.world_rank,
                        bnet_guild_id = CASE WHEN EXCLUDED.bnet_guild_id > 0 THEN EXCLUDED.bnet_guild_id ELSE world_first_entries.bnet_guild_id END,
                        guild_name    = EXCLUDED.guild_name,
                        realm_name    = EXCLUDED.realm_name,
                        completed_at  = EXCLUDED.completed_at,
                        synced_at     = EXCLUDED.synced_at",
                    &[
                        &e.flavor,
                        &e.raid_slug,
                        &e.raid_name,
                        &e.expansion_id,
                        &e.faction,
                        &e.region,
                        &e.faction_rank,
                        &e.world_rank,
                        &e.bnet_guild_id,
                        &e.guild_name,
                        &e.guild_slug,
                        &e.realm_name,
                        &e.realm_slug,
                        &e.completed_at,
                        &now,
                    ],
                )
                .await;
            if res.is_ok() {
                total_upserted += 1;
            }
        }
    }

    total_upserted
}

fn bnet_profile_namespace_for_guild(flavor: &str, region: &str) -> Option<String> {
    let reg = match region.trim().to_ascii_lowercase().as_str() {
        "eu" => "eu",
        "kr" => "kr",
        "tw" => "tw",
        _ => "us",
    };
    match flavor {
        "retail" => Some(format!("profile-{}", reg)),
        "classic" => Some(format!("profile-classic-{}", reg)),
        _ => None, // Classic Era / Anniversary / Forever do not have Blizzard guild achievement endpoints
    }
}

#[derive(Debug, Clone)]
struct GuildSyncCandidate {
    flavor: String,
    region: String,
    realm_slug: String,
    realm_name: String,
    guild_slug: String,
    bnet_guild_slug: String,
    guild_name: String,
    faction: String,
}

async fn collect_guild_achievement_candidates() -> Vec<GuildSyncCandidate> {
    let Some(client) = crate::pg::get_client().await else {
        return Vec::new();
    };
    let stale_before = now_secs() - GUILD_ACHIEVEMENT_TTL_SECS;
    let mut out: Vec<GuildSyncCandidate> = Vec::new();
    let mut seen: HashSet<(String, String, String, String)> = HashSet::new();

    // 1. Registered LiteForge guilds (Retail & Classic progression)
    if let Ok(rows) = client
        .query(
            "SELECT g.flavor, g.realm, g.slug, g.name, COALESCE(g.faction, '')
             FROM guilds g
             LEFT JOIN guild_achievement_sync_state s
               ON s.flavor = g.flavor
              AND s.guild_slug = g.slug
             WHERE g.flavor IN ('retail', 'classic')
               AND g.realm <> ''
               AND COALESCE(s.last_synced_at, 0) < $1
             ORDER BY COALESCE(s.last_synced_at, 0) ASC, g.created_at DESC
             LIMIT 20",
            &[&stale_before],
        )
        .await
    {
        for r in rows {
            let flavor: String = r.get(0);
            let realm_name: String = r.get(1);
            let guild_slug: String = r.get(2);
            let guild_name: String = r.get(3);
            let faction: String = r.get(4);
            let realm_slug = slugify_bnet_name(&realm_name);
            let bnet_guild_slug = slugify_bnet_name(&guild_name);
            if realm_slug.is_empty() || bnet_guild_slug.is_empty() {
                continue;
            }
            let key = (flavor.clone(), "us".to_string(), realm_slug.clone(), guild_slug.clone());
            if seen.insert(key) {
                out.push(GuildSyncCandidate {
                    flavor,
                    region: "us".to_string(),
                    realm_slug,
                    realm_name,
                    guild_slug,
                    bnet_guild_slug,
                    guild_name,
                    faction,
                });
            }
        }
    }

    // 2. Top Hall of Fame guilds from the newest Retail raid
    if let Ok(rows) = client
        .query(
            "WITH latest_raid AS (
                SELECT raid_slug
                FROM world_first_entries
                WHERE flavor = 'retail'
                GROUP BY raid_slug, expansion_id
                ORDER BY expansion_id DESC, MAX(completed_at) DESC
                LIMIT 1
             )
             SELECT w.flavor, COALESCE(NULLIF(w.region, ''), 'us'), w.realm_slug, w.realm_name,
                    w.guild_slug, w.guild_name, w.faction
             FROM world_first_entries w
             JOIN latest_raid lr ON lr.raid_slug = w.raid_slug
             LEFT JOIN guild_achievement_sync_state s
               ON s.flavor = w.flavor
              AND s.region = COALESCE(NULLIF(w.region, ''), 'us')
              AND s.realm_slug = w.realm_slug
              AND s.guild_slug = w.guild_slug
             WHERE w.flavor = 'retail'
               AND COALESCE(s.last_synced_at, 0) < $1
             ORDER BY w.world_rank ASC
             LIMIT 24",
            &[&stale_before],
        )
        .await
    {
        for r in rows {
            let flavor: String = r.get(0);
            let region: String = r.get(1);
            let realm_slug: String = r.get(2);
            let realm_name: String = r.get(3);
            let guild_slug: String = r.get(4);
            let guild_name: String = r.get(5);
            let faction: String = r.get(6);
            let bnet_guild_slug = slugify_bnet_name(&guild_name);
            if realm_slug.is_empty() || bnet_guild_slug.is_empty() {
                continue;
            }
            let key = (
                flavor.clone(),
                region.clone(),
                realm_slug.clone(),
                guild_slug.clone(),
            );
            if seen.insert(key) {
                out.push(GuildSyncCandidate {
                    flavor,
                    region,
                    realm_slug,
                    realm_name,
                    guild_slug,
                    bnet_guild_slug,
                    guild_name,
                    faction,
                });
            }
        }
    }

    out.truncate(MAX_GUILDS_PER_SYNC_PASS);
    out
}

async fn sync_guild_achievements_batch(http: &reqwest::Client, token: &str) -> usize {
    let Some(client) = crate::pg::get_client().await else {
        return 0;
    };
    let candidates = collect_guild_achievement_candidates().await;
    if candidates.is_empty() {
        return 0;
    }

    let now = now_secs();
    let mut total_upserted = 0usize;

    for cand in candidates {
        // Try primary region first, then fallback US <-> EU if 404 (Hall of Fame region may be omitted).
        let regions_to_try: Vec<&str> = if cand.region == "eu" {
            vec!["eu", "us"]
        } else if cand.region == "kr" || cand.region == "tw" {
            vec![cand.region.as_str()]
        } else {
            vec!["us", "eu"]
        };

        let mut synced_region = cand.region.clone();
        let mut final_status: i32 = 404;
        let mut parsed_achievements: Vec<ParsedGuildAchievement> = Vec::new();

        for reg in regions_to_try {
            let Some(ns) = bnet_profile_namespace_for_guild(&cand.flavor, reg) else {
                continue;
            };
            let url = format!(
                "https://{}.api.blizzard.com/data/wow/guild/{}/{}/achievements?namespace={}&locale=en_US",
                reg, cand.realm_slug, cand.bnet_guild_slug, ns
            );
            match http
                .get(&url)
                .bearer_auth(token)
                .timeout(Duration::from_secs(10))
                .send()
                .await
            {
                Ok(resp) => {
                    final_status = resp.status().as_u16() as i32;
                    if resp.status().is_success() {
                        if let Ok(val) = resp.json::<serde_json::Value>().await {
                            parsed_achievements = parse_guild_achievements_payload(&val);
                            synced_region = reg.to_string();
                            break;
                        }
                    } else if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        tokio::time::sleep(Duration::from_secs(4)).await;
                        break;
                    }
                }
                Err(_) => {
                    final_status = 0;
                }
            }
            tokio::time::sleep(Duration::from_millis(180)).await;
        }

        let _ = client
            .execute(
                "INSERT INTO guild_achievement_sync_state (
                    flavor, region, realm_slug, guild_slug, guild_name, last_synced_at, last_status
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7)
                 ON CONFLICT (flavor, region, realm_slug, guild_slug)
                 DO UPDATE SET
                    guild_name = EXCLUDED.guild_name,
                    last_synced_at = EXCLUDED.last_synced_at,
                    last_status = EXCLUDED.last_status",
                &[
                    &cand.flavor,
                    &synced_region,
                    &cand.realm_slug,
                    &cand.guild_slug,
                    &cand.guild_name,
                    &now,
                    &final_status,
                ],
            )
            .await;

        for ach in parsed_achievements {
            let res = client
                .execute(
                    "INSERT INTO guild_achievements (
                        flavor, region, realm_slug, realm_name, guild_slug, guild_name, faction,
                        achievement_id, achievement_name, difficulty, is_raid_kill, is_milestone,
                        completed_at, synced_at
                     ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)
                     ON CONFLICT (flavor, region, realm_slug, guild_slug, achievement_id)
                     DO UPDATE SET
                        achievement_name = EXCLUDED.achievement_name,
                        difficulty       = EXCLUDED.difficulty,
                        is_raid_kill     = EXCLUDED.is_raid_kill,
                        is_milestone     = EXCLUDED.is_milestone,
                        completed_at     = EXCLUDED.completed_at,
                        synced_at        = EXCLUDED.synced_at",
                    &[
                        &cand.flavor,
                        &synced_region,
                        &cand.realm_slug,
                        &cand.realm_name,
                        &cand.guild_slug,
                        &cand.guild_name,
                        &cand.faction,
                        &ach.achievement_id,
                        &ach.achievement_name,
                        &ach.difficulty,
                        &ach.is_raid_kill,
                        &ach.is_milestone,
                        &ach.completed_at,
                        &now,
                    ],
                )
                .await;
            if res.is_ok() {
                total_upserted += 1;
            }
        }
        tokio::time::sleep(Duration::from_millis(220)).await;
    }

    total_upserted
}

/// Spawn the background worker that keeps Blizzard Hall of Fame & Guild Achievements
/// continuously up to date in Postgres.
pub fn spawn_background_world_first_poller(state: Arc<AppState>) {
    let enabled = std::env::var("LITEFORGE_WORLD_FIRST_SYNC")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    if !enabled {
        return;
    }
    let interval_secs: u64 = std::env::var("LITEFORGE_WORLD_FIRST_POLL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&s| s >= 300)
        .unwrap_or(DEFAULT_POLL_INTERVAL_SECS);

    tokio::spawn(async move {
        // Delay initial poll slightly so server startup & health checks finish instantly.
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            if let Some(token) = crate::codex_db::get_or_refresh_bnet_data_token(&state.http).await
            {
                let hof_count = sync_hall_of_fame_once(&state.http, &token).await;
                let ach_count = sync_guild_achievements_batch(&state.http, &token).await;
                if hof_count > 0 || ach_count > 0 {
                    eprintln!(
                        "[world_first] synced {} Hall of Fame rows and {} guild achievements from Battle.net",
                        hof_count, ach_count
                    );
                }
            }
            tokio::time::sleep(Duration::from_secs(interval_secs)).await;
        }
    });
}

// ============================================================================
// Query Helpers & HTTP Handlers
// ============================================================================

/// Fetch official Hall of Fame standings for the active (or requested) raid.
pub async fn load_hall_of_fame_rows(
    flavor: &str,
    raid_slug: Option<&str>,
    limit: i64,
) -> (Vec<HallOfFameRaidSummary>, Option<String>, Vec<WorldFirstEntry>) {
    let Some(client) = crate::pg::get_client().await else {
        return (Vec::new(), None, Vec::new());
    };
    let lim = limit.clamp(1, 200);

    let raids: Vec<HallOfFameRaidSummary> = client
        .query(
            "SELECT raid_slug, MAX(raid_name), MAX(expansion_id), COUNT(*)::BIGINT, MIN(completed_at)
             FROM world_first_entries
             WHERE flavor = $1
             GROUP BY raid_slug
             ORDER BY MAX(expansion_id) DESC, MAX(completed_at) DESC",
            &[&flavor],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| HallOfFameRaidSummary {
                    raid_slug: r.get(0),
                    raid_name: r.get(1),
                    expansion_id: r.get(2),
                    entry_count: r.get(3),
                    world_first_at: r.get(4),
                })
                .collect()
        })
        .unwrap_or_default();

    let active_raid = raid_slug
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .or_else(|| raids.first().map(|r| r.raid_slug.clone()));

    let Some(ref target_raid) = active_raid else {
        return (raids, None, Vec::new());
    };

    let entries: Vec<WorldFirstEntry> = client
        .query(
            "SELECT flavor, raid_slug, raid_name, expansion_id, faction, region,
                    faction_rank, world_rank, bnet_guild_id, guild_name, guild_slug,
                    realm_name, realm_slug, completed_at
             FROM world_first_entries
             WHERE flavor = $1 AND raid_slug = $2
             ORDER BY world_rank ASC, completed_at ASC
             LIMIT $3",
            &[&flavor, target_raid, &lim],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| WorldFirstEntry {
                    flavor: r.get(0),
                    raid_slug: r.get(1),
                    raid_name: r.get(2),
                    expansion_id: r.get(3),
                    faction: r.get(4),
                    region: r.get(5),
                    faction_rank: r.get(6),
                    world_rank: r.get(7),
                    bnet_guild_id: r.get(8),
                    guild_name: r.get(9),
                    guild_slug: r.get(10),
                    realm_name: r.get(11),
                    realm_slug: r.get(12),
                    completed_at: r.get(13),
                })
                .collect()
        })
        .unwrap_or_default();

    (raids, active_raid, entries)
}

/// Fetch per-guild raid-kill achievement counts keyed by lowercase `guild_slug`.
pub async fn load_guild_raid_achievement_counts(flavor: &str) -> HashMap<String, (i64, i64)> {
    let Some(client) = crate::pg::get_client().await else {
        return HashMap::new();
    };
    let rows = match client
        .query(
            "SELECT guild_slug, COUNT(*)::BIGINT, MAX(completed_at)
             FROM guild_achievements
             WHERE flavor = $1 AND is_raid_kill = TRUE
             GROUP BY guild_slug",
            &[&flavor],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => return HashMap::new(),
    };
    let mut map = HashMap::with_capacity(rows.len());
    for r in rows {
        let slug: String = r.get(0);
        let cnt: i64 = r.get(1);
        let latest: i64 = r.get(2);
        map.insert(slug, (cnt, latest));
    }
    map
}

/// Fetch a single guild's synced Blizzard Guild Achievements.
pub async fn load_guild_achievements(
    flavor: &str,
    guild_slug: &str,
    raid_only: bool,
) -> Vec<GuildAchievementRow> {
    let Some(client) = crate::pg::get_client().await else {
        return Vec::new();
    };
    let sql = if raid_only {
        "SELECT achievement_id, achievement_name, difficulty, is_raid_kill, is_milestone, completed_at
         FROM guild_achievements
         WHERE flavor = $1 AND guild_slug = $2 AND is_raid_kill = TRUE
         ORDER BY is_milestone DESC, completed_at DESC
         LIMIT 120"
    } else {
        "SELECT achievement_id, achievement_name, difficulty, is_raid_kill, is_milestone, completed_at
         FROM guild_achievements
         WHERE flavor = $1 AND guild_slug = $2
         ORDER BY is_milestone DESC, completed_at DESC
         LIMIT 120"
    };
    client
        .query(sql, &[&flavor, &guild_slug])
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| GuildAchievementRow {
                    achievement_id: r.get(0),
                    achievement_name: r.get(1),
                    difficulty: r.get(2),
                    is_raid_kill: r.get(3),
                    is_milestone: r.get(4),
                    completed_at: r.get(5),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Lookup a Hall of Fame entry by `(flavor, guild_slug)` so clicking a World First
/// guild opens a rich Guild Hub profile even before the guild uploads LiteForge logs.
pub async fn find_world_first_guild(flavor: &str, guild_slug: &str) -> Option<WorldFirstEntry> {
    let client = crate::pg::get_client().await?;
    let r = client
        .query_opt(
            "SELECT flavor, raid_slug, raid_name, expansion_id, faction, region,
                    faction_rank, world_rank, bnet_guild_id, guild_name, guild_slug,
                    realm_name, realm_slug, completed_at
             FROM world_first_entries
             WHERE flavor = $1 AND guild_slug = $2
             ORDER BY expansion_id DESC, world_rank ASC
             LIMIT 1",
            &[&flavor, &guild_slug],
        )
        .await
        .ok()
        .flatten()?;
    Some(WorldFirstEntry {
        flavor: r.get(0),
        raid_slug: r.get(1),
        raid_name: r.get(2),
        expansion_id: r.get(3),
        faction: r.get(4),
        region: r.get(5),
        faction_rank: r.get(6),
        world_rank: r.get(7),
        bnet_guild_id: r.get(8),
        guild_name: r.get(9),
        guild_slug: r.get(10),
        realm_name: r.get(11),
        realm_slug: r.get(12),
        completed_at: r.get(13),
    })
}

pub async fn get_hall_of_fame(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<HallOfFameQuery>,
) -> impl IntoResponse {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("retail")
        .trim()
        .to_ascii_lowercase();
    let limit = q.limit.unwrap_or(100);
    let (raids, active_raid, entries) =
        load_hall_of_fame_rows(&flavor, q.raid.as_deref(), limit).await;
    (
        StatusCode::OK,
        [(
            header::CACHE_CONTROL,
            "public, max-age=180, stale-while-revalidate=600",
        )],
        Json(serde_json::json!({
            "flavor": flavor,
            "activeRaid": active_raid,
            "raids": raids,
            "entries": entries,
        })),
    )
}

pub async fn get_guild_achievements_handler(
    State(_state): State<Arc<AppState>>,
    AxumPath(slug): AxumPath<String>,
    Query(q): Query<GuildAchievementsQuery>,
) -> impl IntoResponse {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("retail")
        .trim()
        .to_ascii_lowercase();
    let slug_clean = slug.trim().to_ascii_lowercase();
    let raid_only = q.raid_only.unwrap_or(false);
    let achievements = load_guild_achievements(&flavor, &slug_clean, raid_only).await;
    (
        StatusCode::OK,
        [(
            header::CACHE_CONTROL,
            "public, max-age=180, stale-while-revalidate=600",
        )],
        Json(serde_json::json!({
            "flavor": flavor,
            "slug": slug_clean,
            "achievements": achievements,
        })),
    )
}

#[cfg(test)]
#[path = "world_first_test.rs"]
mod tests;
