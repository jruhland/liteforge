use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

use crate::{codex_db, now_secs, packs_auth, sanitize_part, AppState};

// ============================================================================
// Public & Shared Armory Data Models
// ============================================================================

pub fn strip_battletag_discriminator(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Adventurer".to_string();
    }
    let base = trimmed.split('#').next().unwrap_or(trimmed).trim();
    if base.is_empty() {
        "Adventurer".to_string()
    } else {
        base.to_string()
    }
}

pub fn slugify_realm(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch == '\'' || ch == '’' {
            continue;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "forever".to_string()
    } else {
        out.chars().take(48).collect()
    }
}

fn generate_share_code() -> String {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let mut raw = [0u8; 8];
    getrandom::getrandom(&mut raw).expect("OS CSPRNG unavailable");
    let mut out = String::with_capacity(8);
    for b in raw {
        out.push(ALPHABET[(b as usize) % ALPHABET.len()] as char);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryEquippedItem {
    pub slot: i64, // 1..=19 canonical WoW InventorySlotId
    pub item_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_common_quality")]
    pub quality: i64,
    #[serde(default)]
    pub item_level: i64,
    #[serde(default)]
    pub req_level: i64,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub equip_loc: String,
    #[serde(default)]
    pub type_label: String,
    #[serde(default)]
    pub subtype_label: String,
    #[serde(default)]
    pub enchant_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub enchant_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gems: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tooltip_lines: Vec<String>,
}

fn default_common_quality() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryTalentTreeAllocation {
    pub name: String,
    #[serde(default)]
    pub points: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Maps talent node key (e.g. `"arms-0-0"` or `"1:1"` tier:col) -> allocated rank `1..=5`
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub ranks: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryTalentOrderStep {
    pub tree_idx: usize,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryTalentsPayload {
    #[serde(default)]
    pub spec_name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub trees: Vec<ArmoryTalentTreeAllocation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub point_order: Vec<ArmoryTalentOrderStep>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub legacy_summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legacy_trees: Vec<ArmoryTalentTreeAllocation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legacy_order: Vec<ArmoryTalentOrderStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryStatsPayload {
    #[serde(default)]
    pub health: i64,
    #[serde(default)]
    pub power: i64,
    #[serde(default)]
    pub power_type: String,
    #[serde(default)]
    pub armor: i64,
    #[serde(default)]
    pub strength: i64,
    #[serde(default)]
    pub agility: i64,
    #[serde(default)]
    pub stamina: i64,
    #[serde(default)]
    pub intellect: i64,
    #[serde(default)]
    pub spirit: i64,
    #[serde(default)]
    pub attack_power: i64,
    #[serde(default)]
    pub spell_power: i64,
    #[serde(default)]
    pub healing_power: i64,
    #[serde(default)]
    pub crit_pct: f64,
    #[serde(default)]
    pub spell_crit_pct: f64,
    #[serde(default)]
    pub hit_pct: f64,
    #[serde(default)]
    pub haste_pct: f64,
    #[serde(default)]
    pub mp5: i64,
    #[serde(default)]
    pub defense: i64,
    #[serde(default)]
    pub dodge_pct: f64,
    #[serde(default)]
    pub parry_pct: f64,
    #[serde(default)]
    pub block_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryProfession {
    pub name: String,
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub max_rank: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryCharacterSummary {
    pub id: i64,
    pub flavor: String,
    pub region: String,
    pub realm: String,
    pub realm_slug: String,
    pub name: String,
    pub level: i64,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub guild_name: String,
    pub title: String,
    pub spec_name: String,
    pub talent_summary: String,
    pub avg_item_level: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub avatar_url: String,
    pub owner_name: String,
    pub source: String,
    pub synced_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryCharacterDetail {
    pub id: i64,
    pub flavor: String,
    pub region: String,
    pub realm: String,
    pub realm_slug: String,
    pub name: String,
    pub level: i64,
    pub race: String,
    pub class_name: String,
    pub faction: String,
    pub guild_name: String,
    pub title: String,
    pub spec_name: String,
    pub talent_summary: String,
    pub avg_item_level: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub avatar_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub render_url: String,
    pub owner_name: String,
    pub is_owner: bool,
    pub source: String,
    pub synced_at: i64,
    pub equipment: Vec<ArmoryEquippedItem>,
    pub talents: ArmoryTalentsPayload,
    pub stats: ArmoryStatsPayload,
    pub professions: Vec<ArmoryProfession>,
    #[serde(default)]
    pub reputations: Vec<ArmoryReputation>,
    #[serde(default)]
    pub pvp: ArmoryPvpSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryReputation {
    pub name: String,
    #[serde(default)]
    pub standing_id: i64,
    #[serde(default)]
    pub bar_min: i64,
    #[serde(default)]
    pub bar_max: i64,
    #[serde(default)]
    pub bar_value: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryPvpSummary {
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub rank_name: String,
    #[serde(default)]
    pub rank_progress: f64,
    #[serde(default)]
    pub lifetime_kills: i64,
    #[serde(default)]
    pub lifetime_highest_rank: i64,
    #[serde(default)]
    pub yesterday_kills: i64,
    #[serde(default)]
    pub yesterday_honor: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryRecipeItem {
    pub name: String,
    #[serde(default)]
    pub item_id: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryRecipeBook {
    #[serde(default)]
    pub skill: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub items: Vec<ArmoryRecipeItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrafterDirectoryEntry {
    pub char_name: String,
    pub realm: String,
    pub realm_slug: String,
    pub faction: String,
    pub profession: String,
    pub skill_level: i64,
    pub recipe_name: String,
    pub item_id: i64,
    pub updated_at: i64,
    pub flavor: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryBuildSummary {
    pub code: String,
    pub flavor: String,
    pub title: String,
    pub notes: String,
    pub class_name: String,
    pub race: String,
    pub faction: String,
    pub level: i64,
    pub spec_name: String,
    pub talent_summary: String,
    pub avg_item_level: i64,
    pub equipped_count: usize,
    pub author_name: String,
    pub views: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArmoryBuildDetail {
    pub code: String,
    pub flavor: String,
    pub title: String,
    pub notes: String,
    pub class_name: String,
    pub race: String,
    pub faction: String,
    pub level: i64,
    pub spec_name: String,
    pub talent_summary: String,
    pub avg_item_level: i64,
    pub author_name: String,
    pub is_owner: bool,
    pub views: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub equipment: Vec<ArmoryEquippedItem>,
    pub talents: ArmoryTalentsPayload,
    pub stats: ArmoryStatsPayload,
}

// ============================================================================
// SQLite Schema Initialization
// ============================================================================

pub fn init_armory_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS armory_characters (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            owner_user_id    INTEGER NOT NULL,
            owner_battletag  TEXT NOT NULL DEFAULT '',
            flavor           TEXT NOT NULL,
            region           TEXT NOT NULL DEFAULT 'us',
            realm            TEXT NOT NULL,
            realm_slug       TEXT NOT NULL,
            name             TEXT NOT NULL,
            name_lower       TEXT NOT NULL,
            level            INTEGER NOT NULL DEFAULT 60,
            race             TEXT NOT NULL DEFAULT '',
            class_name       TEXT NOT NULL DEFAULT '',
            faction          TEXT NOT NULL DEFAULT '',
            guild_name       TEXT NOT NULL DEFAULT '',
            title            TEXT NOT NULL DEFAULT '',
            spec_name        TEXT NOT NULL DEFAULT '',
            talent_summary   TEXT NOT NULL DEFAULT '',
            avg_item_level   INTEGER NOT NULL DEFAULT 0,
            avatar_url       TEXT NOT NULL DEFAULT '',
            render_url       TEXT NOT NULL DEFAULT '',
            equipment_json   TEXT NOT NULL DEFAULT '[]',
            talents_json     TEXT NOT NULL DEFAULT '{}',
            stats_json       TEXT NOT NULL DEFAULT '{}',
            professions_json TEXT NOT NULL DEFAULT '[]',
            source           TEXT NOT NULL DEFAULT 'companion',
            synced_at        INTEGER NOT NULL,
            UNIQUE(flavor, realm_slug, name_lower)
        );
        CREATE INDEX IF NOT EXISTS idx_armory_chars_owner
            ON armory_characters (owner_user_id, level DESC, avg_item_level DESC, synced_at DESC);
        CREATE INDEX IF NOT EXISTS idx_armory_chars_flavor
            ON armory_characters (flavor, level DESC, avg_item_level DESC, synced_at DESC);

        CREATE TABLE IF NOT EXISTS armory_builds (
            code             TEXT PRIMARY KEY,
            author_user_id   INTEGER,
            author_name      TEXT NOT NULL DEFAULT 'Adventurer',
            flavor           TEXT NOT NULL,
            title            TEXT NOT NULL,
            notes            TEXT NOT NULL DEFAULT '',
            class_name       TEXT NOT NULL,
            race             TEXT NOT NULL DEFAULT '',
            faction          TEXT NOT NULL DEFAULT '',
            level            INTEGER NOT NULL DEFAULT 60,
            spec_name        TEXT NOT NULL DEFAULT '',
            talent_summary   TEXT NOT NULL DEFAULT '',
            avg_item_level   INTEGER NOT NULL DEFAULT 0,
            equipment_json   TEXT NOT NULL DEFAULT '[]',
            talents_json     TEXT NOT NULL DEFAULT '{}',
            stats_json       TEXT NOT NULL DEFAULT '{}',
            views            INTEGER NOT NULL DEFAULT 0,
            created_at       INTEGER NOT NULL,
            updated_at       INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_armory_builds_flavor
            ON armory_builds (flavor, updated_at DESC);
        CREATE INDEX IF NOT EXISTS idx_armory_builds_author
            ON armory_builds (author_user_id, updated_at DESC);

        CREATE TABLE IF NOT EXISTS crafter_recipes (
            flavor            TEXT NOT NULL,
            realm_slug        TEXT NOT NULL,
            realm             TEXT NOT NULL DEFAULT '',
            char_name         TEXT NOT NULL,
            char_name_lower   TEXT NOT NULL,
            faction           TEXT NOT NULL DEFAULT '',
            profession        TEXT NOT NULL,
            recipe_name       TEXT NOT NULL,
            recipe_name_lower TEXT NOT NULL,
            item_id           INTEGER NOT NULL DEFAULT 0,
            skill_level       INTEGER NOT NULL DEFAULT 0,
            updated_at        INTEGER NOT NULL,
            PRIMARY KEY (flavor, realm_slug, char_name_lower, profession, recipe_name_lower)
        );
        CREATE INDEX IF NOT EXISTS idx_crafter_recipes_name
            ON crafter_recipes (flavor, recipe_name_lower);
        CREATE INDEX IF NOT EXISTS idx_crafter_recipes_item
            ON crafter_recipes (flavor, item_id);
        ",
    )?;
    // Safe idempotent column migrations for Reputations & PvP
    let _ = conn.execute(
        "ALTER TABLE armory_characters ADD COLUMN reputations_json TEXT NOT NULL DEFAULT '[]'",
        [],
    );
    let _ = conn.execute(
        "ALTER TABLE armory_characters ADD COLUMN pvp_json TEXT NOT NULL DEFAULT '{}'",
        [],
    );
    Ok(())
}

// ============================================================================
// Equipment Hydration & Average Item Level Helpers
// ============================================================================

pub fn compute_average_ilvl(equipment: &[ArmoryEquippedItem]) -> i64 {
    // Exclude Shirt (4) and Tabard (19) from average item level calculations
    let mut sum = 0i64;
    let mut count = 0i64;
    for it in equipment {
        if it.slot == 4 || it.slot == 19 || it.item_id <= 0 || it.item_level <= 0 {
            continue;
        }
        sum += it.item_level;
        count += 1;
    }
    if count > 0 {
        (sum + count / 2) / count
    } else {
        0
    }
}

fn ingest_armory_equipment_to_codex(
    codex: &mut Connection,
    flavor: &str,
    equipment_lists: &[&[ArmoryEquippedItem]],
    contributor: &str,
    now: i64,
) {
    let mut codex_items = Vec::new();
    for list in equipment_lists {
        for eq in *list {
            if eq.item_id > 0 && !eq.name.trim().is_empty() {
                codex_items.push(codex_db::CodexIngestItem {
                    id: eq.item_id,
                    name: eq.name.clone(),
                    quality: Some(eq.quality),
                    ilvl: (eq.item_level > 0).then_some(eq.item_level),
                    rlvl: (eq.req_level > 0).then_some(eq.req_level),
                    equip_loc: (!eq.equip_loc.is_empty()).then(|| eq.equip_loc.clone()),
                    type_label: (!eq.type_label.is_empty()).then(|| eq.type_label.clone()),
                    subtype_label: (!eq.subtype_label.is_empty())
                        .then(|| eq.subtype_label.clone()),
                    icon: (!eq.icon.is_empty()).then(|| eq.icon.clone()),
                    tooltip_lines: eq.tooltip_lines.clone(),
                    ..Default::default()
                });
            }
        }
    }
    if !codex_items.is_empty() {
        let batch = codex_db::CodexIngestPayload {
            flavor: flavor.to_string(),
            items: codex_items,
            ..Default::default()
        };
        let _ = codex_db::ingest_codex_payload(codex, &batch, contributor, "", now);
    }
}

pub fn hydrate_equipment_from_codex(
    codex_conn: &Connection,
    flavor: &str,
    equipment: &mut [ArmoryEquippedItem],
) {
    let Ok(mut stmt) = codex_conn.prepare(
        "SELECT name, quality, item_level, req_level, icon, equip_loc, type_label, subtype_label, tooltip_json
         FROM codex_items
         WHERE flavor = ?1 AND item_id = ?2",
    ) else {
        return;
    };

    for slot_item in equipment.iter_mut() {
        if slot_item.item_id <= 0 {
            continue;
        }
        if let Ok(Some((name, qual, ilvl, rlvl, icon, equip_loc, t_lbl, st_lbl, tt_json))) = stmt
            .query_row(params![flavor, slot_item.item_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                ))
            })
            .optional()
        {
            if slot_item.name.is_empty() && !name.is_empty() {
                slot_item.name = name;
            }
            if slot_item.quality <= 1 && qual > 0 {
                slot_item.quality = qual;
            }
            if slot_item.item_level <= 0 && ilvl > 0 {
                slot_item.item_level = ilvl;
            }
            if slot_item.req_level <= 0 && rlvl > 0 {
                slot_item.req_level = rlvl;
            }
            let norm_icon = codex_db::normalize_wow_icon_slug(&icon);
            if slot_item.icon.is_empty() && !norm_icon.is_empty() {
                slot_item.icon = norm_icon;
            } else if !slot_item.icon.is_empty() {
                slot_item.icon = codex_db::normalize_wow_icon_slug(&slot_item.icon);
            }
            if slot_item.equip_loc.is_empty() && !equip_loc.is_empty() {
                slot_item.equip_loc = equip_loc;
            }
            if slot_item.type_label.is_empty() && !t_lbl.is_empty() {
                slot_item.type_label = t_lbl;
            }
            if slot_item.subtype_label.is_empty() && !st_lbl.is_empty() {
                slot_item.subtype_label = st_lbl;
            }
            if slot_item.tooltip_lines.is_empty() {
                if let Ok(lines) = serde_json::from_str::<Vec<String>>(&tt_json) {
                    slot_item.tooltip_lines = lines;
                }
            }
        } else if !slot_item.icon.is_empty() {
            slot_item.icon = codex_db::normalize_wow_icon_slug(&slot_item.icon);
        }
    }
}

fn parse_bnet_spec_talent_ranks(spec: &Value) -> HashMap<String, i64> {
    let mut ranks = HashMap::new();
    let Some(list) = spec.get("talents").and_then(|x| x.as_array()) else {
        return ranks;
    };
    for t in list {
        let rank = t
            .get("talent_rank")
            .or_else(|| t.get("rank"))
            .and_then(|x| x.as_i64())
            .unwrap_or(0);
        if rank <= 0 {
            continue;
        }
        // Prefer explicit 0-indexed grid coordinates when present
        let tier_opt = t
            .get("tier")
            .or_else(|| t.get("tier_index"))
            .or_else(|| t.get("row"))
            .or_else(|| t.pointer("/talent/tier"))
            .or_else(|| t.pointer("/talent/tier_index"))
            .or_else(|| t.pointer("/talent/row"))
            .and_then(|x| x.as_i64());
        let col_opt = t
            .get("column")
            .or_else(|| t.get("column_index"))
            .or_else(|| t.get("col"))
            .or_else(|| t.pointer("/talent/column"))
            .or_else(|| t.pointer("/talent/column_index"))
            .or_else(|| t.pointer("/talent/col"))
            .and_then(|x| x.as_i64());
        if let (Some(tier), Some(col)) = (tier_opt, col_opt) {
            if tier >= 0 && col >= 0 {
                ranks.insert(format!("{tier}:{col}"), rank);
                continue;
            }
        }
        // Otherwise store normalized spell/talent name so the frontend resolves it to tier:col
        let tname = t
            .pointer("/spell_tooltip/spell/name")
            .or_else(|| t.pointer("/talent/name"))
            .or_else(|| t.get("name"))
            .and_then(|x| x.as_str())
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default();
        if !tname.is_empty() {
            ranks.insert(format!("name:{tname}"), rank);
        }
    }
    ranks
}

fn summarize_talents(talents: &ArmoryTalentsPayload) -> (String, String) {
    let mut best_spec = talents.spec_name.trim().to_string();
    if !talents.trees.is_empty() {
        let pts: Vec<String> = talents.trees.iter().map(|t| t.points.to_string()).collect();
        let total: i64 = talents.trees.iter().map(|t| t.points).sum();
        if best_spec.is_empty() && total > 0 {
            if let Some(top) = talents.trees.iter().max_by_key(|t| t.points) {
                if top.points > 0 {
                    best_spec = top.name.clone();
                }
            }
        }
        let summary = if !talents.summary.trim().is_empty() {
            talents.summary.trim().to_string()
        } else if total > 0 {
            pts.join(" / ")
        } else {
            String::new()
        };
        return (best_spec, summary);
    }
    (best_spec, talents.summary.trim().to_string())
}

// ============================================================================
// Upsert Logic for Synced Characters (Companion + Battle.net Profile API)
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncomingSyncCharacter {
    pub name: String,
    pub realm: String,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub level: Option<i64>,
    #[serde(default)]
    pub race: Option<String>,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub faction: Option<String>,
    #[serde(default)]
    pub guild_name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub render_url: Option<String>,
    #[serde(default)]
    pub fallback_avg_ilvl: Option<i64>,
    #[serde(default)]
    pub equipment: Vec<ArmoryEquippedItem>,
    #[serde(default)]
    pub talents: ArmoryTalentsPayload,
    #[serde(default)]
    pub stats: ArmoryStatsPayload,
    #[serde(default)]
    pub professions: Vec<ArmoryProfession>,
    #[serde(default)]
    pub reputations: Vec<ArmoryReputation>,
    #[serde(default)]
    pub pvp: ArmoryPvpSummary,
    #[serde(default)]
    pub recipes: HashMap<String, ArmoryRecipeBook>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionArmorySyncRequest {
    #[serde(default = "default_forever")]
    pub flavor: String,
    #[serde(default)]
    pub characters: Vec<IncomingSyncCharacter>,
}

fn default_forever() -> String {
    "forever".to_string()
}

pub fn upsert_armory_character(
    db: &Connection,
    codex_conn: Option<&Connection>,
    owner_user_id: i64,
    owner_battletag: &str,
    flavor: &str,
    source: &str,
    ch: &IncomingSyncCharacter,
    now: i64,
) -> rusqlite::Result<bool> {
    let clean_name = ch.name.trim();
    let clean_realm = ch.realm.trim();
    if clean_name.is_empty() || clean_name == "Unknown" || clean_realm.is_empty() {
        return Ok(false);
    }
    let name_lower = clean_name.to_lowercase();
    let realm_slug = slugify_realm(clean_realm);
    let region = ch
        .region
        .as_deref()
        .map(|s| sanitize_part(s, 8))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "us".to_string());
    let level = ch.level.unwrap_or(1).clamp(1, 100);
    let race = ch.race.as_deref().unwrap_or("").trim();
    let class_name = ch.class_name.as_deref().unwrap_or("").trim();
    let faction = ch.faction.as_deref().unwrap_or("").trim();
    let guild_name = ch.guild_name.as_deref().unwrap_or("").trim();
    let title = ch.title.as_deref().unwrap_or("").trim();
    let avatar_url = ch.avatar_url.as_deref().unwrap_or("").trim();
    let render_url = ch.render_url.as_deref().unwrap_or("").trim();

    let mut clean_eq: Vec<ArmoryEquippedItem> = ch
        .equipment
        .iter()
        .filter(|e| (1..=19).contains(&e.slot) && e.item_id > 0)
        .cloned()
        .collect();
    clean_eq.sort_by_key(|e| e.slot);
    clean_eq.dedup_by_key(|e| e.slot);

    if let Some(cx) = codex_conn {
        hydrate_equipment_from_codex(cx, flavor, &mut clean_eq);
    }

    let computed_ilvl = compute_average_ilvl(&clean_eq);
    let avg_ilvl = if computed_ilvl > 0 {
        computed_ilvl
    } else {
        ch.fallback_avg_ilvl.unwrap_or(0).max(0)
    };
    let (spec_name, talent_summary) = summarize_talents(&ch.talents);

    let eq_json = serde_json::to_string(&clean_eq).unwrap_or_else(|_| "[]".into());
    let tal_json = serde_json::to_string(&ch.talents).unwrap_or_else(|_| "{}".into());
    let st_json = serde_json::to_string(&ch.stats).unwrap_or_else(|_| "{}".into());
    let prof_json = serde_json::to_string(&ch.professions).unwrap_or_else(|_| "[]".into());
    let rep_json = serde_json::to_string(&ch.reputations).unwrap_or_else(|_| "[]".into());
    let pvp_json = serde_json::to_string(&ch.pvp).unwrap_or_else(|_| "{}".into());
    let has_eq = !clean_eq.is_empty();
    let has_tal = !ch.talents.trees.is_empty() || !spec_name.is_empty();
    let has_stats = ch.stats.health > 0 || ch.stats.stamina > 0 || ch.stats.armor > 0;
    let has_profs = !ch.professions.is_empty();
    let has_reps = !ch.reputations.is_empty();
    let has_pvp = ch.pvp.rank > 0 || ch.pvp.lifetime_kills > 0 || ch.pvp.lifetime_highest_rank > 0;

    db.execute(
        "INSERT INTO armory_characters (
            owner_user_id, owner_battletag, flavor, region, realm, realm_slug,
            name, name_lower, level, race, class_name, faction, guild_name, title,
            spec_name, talent_summary, avg_item_level, avatar_url, render_url,
            equipment_json, talents_json, stats_json, professions_json,
            reputations_json, pvp_json, source, synced_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
            ?15, ?16, ?17, ?18, ?19,
            ?20, ?21, ?22, ?23,
            ?30, ?31, ?24, ?25
         )
         ON CONFLICT(flavor, realm_slug, name_lower) DO UPDATE SET
            owner_user_id = excluded.owner_user_id,
            owner_battletag = excluded.owner_battletag,
            realm = excluded.realm,
            level = CASE WHEN excluded.level >= armory_characters.level THEN excluded.level ELSE armory_characters.level END,
            race = CASE WHEN excluded.race != '' THEN excluded.race ELSE armory_characters.race END,
            class_name = CASE WHEN excluded.class_name != '' THEN excluded.class_name ELSE armory_characters.class_name END,
            faction = CASE WHEN excluded.faction != '' THEN excluded.faction ELSE armory_characters.faction END,
            guild_name = CASE WHEN excluded.guild_name != '' THEN excluded.guild_name ELSE armory_characters.guild_name END,
            title = CASE WHEN excluded.title != '' THEN excluded.title ELSE armory_characters.title END,
            spec_name = CASE WHEN excluded.spec_name != '' THEN excluded.spec_name ELSE armory_characters.spec_name END,
            talent_summary = CASE WHEN excluded.talent_summary != '' THEN excluded.talent_summary ELSE armory_characters.talent_summary END,
            avg_item_level = CASE WHEN excluded.avg_item_level > 0 THEN excluded.avg_item_level ELSE armory_characters.avg_item_level END,
            avatar_url = CASE WHEN excluded.avatar_url != '' THEN excluded.avatar_url ELSE armory_characters.avatar_url END,
            render_url = CASE WHEN excluded.render_url != '' THEN excluded.render_url ELSE armory_characters.render_url END,
            equipment_json = CASE WHEN ?26 THEN excluded.equipment_json ELSE armory_characters.equipment_json END,
            talents_json = CASE WHEN ?27 THEN excluded.talents_json ELSE armory_characters.talents_json END,
            stats_json = CASE WHEN ?28 THEN excluded.stats_json ELSE armory_characters.stats_json END,
            professions_json = CASE WHEN ?29 THEN excluded.professions_json ELSE armory_characters.professions_json END,
            reputations_json = CASE WHEN ?32 THEN excluded.reputations_json ELSE armory_characters.reputations_json END,
            pvp_json = CASE WHEN ?33 THEN excluded.pvp_json ELSE armory_characters.pvp_json END,
            source = excluded.source,
            synced_at = excluded.synced_at",
        params![
            owner_user_id,
            owner_battletag,
            flavor,
            region,
            clean_realm,
            realm_slug,
            clean_name,
            name_lower,
            level,
            race,
            class_name,
            faction,
            guild_name,
            title,
            spec_name,
            talent_summary,
            avg_ilvl,
            avatar_url,
            render_url,
            eq_json,
            tal_json,
            st_json,
            prof_json,
            source,
            now,
            has_eq,
            has_tal,
            has_stats,
            has_profs,
            rep_json,
            pvp_json,
            has_reps,
            has_pvp,
        ],
    )?;

    // Automatically create (if absent) and join the user's in-game guild as a Group
    // keyed by canonical GameScope (ruleset on Forever, realm elsewhere).
    if !guild_name.is_empty() && owner_user_id > 0 {
        let scope = crate::game_scope::GameScope::from_parts(flavor, &region, "", &clean_realm);
        let _ = crate::packs_auth::ensure_synced_guild_group(
            db,
            owner_user_id,
            &scope,
            guild_name,
            faction,
            source,
            now as u64,
        );
    }

    // Upsert known profession recipes into the public Crafter Directory index
    if !ch.recipes.is_empty() {
        for (prof_name, book) in &ch.recipes {
            let clean_prof = prof_name.trim();
            if clean_prof.is_empty() || book.items.is_empty() {
                continue;
            }
            let _ = crate::db::armory_repo::delete_crafter_recipes_for_char(
                db,
                flavor,
                &realm_slug,
                &name_lower,
                clean_prof,
            );
            for item in book.items.iter().take(600) {
                let rname = item.name.trim();
                if rname.is_empty() {
                    continue;
                }
                let _ = db.execute(
                    "INSERT OR REPLACE INTO crafter_recipes (
                        flavor, realm_slug, realm, char_name, char_name_lower, faction,
                        profession, recipe_name, recipe_name_lower, item_id, skill_level, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        flavor,
                        realm_slug,
                        clean_realm,
                        clean_name,
                        name_lower,
                        faction,
                        clean_prof,
                        rname,
                        rname.to_lowercase(),
                        item.item_id.max(0),
                        book.skill.max(0),
                        if book.updated_at > 0 { book.updated_at } else { now },
                    ],
                );
            }
        }
    }
    Ok(true)
}

// ============================================================================
// Battle.net WoW Profile API Importer (`wow.profile` OAuth Scope)
// ============================================================================

fn bnet_slot_type_to_id(slot_type: &str) -> Option<i64> {
    match slot_type.to_ascii_uppercase().as_str() {
        "HEAD" => Some(1),
        "NECK" => Some(2),
        "SHOULDER" => Some(3),
        "SHIRT" => Some(4),
        "CHEST" => Some(5),
        "WAIST" => Some(6),
        "LEGS" => Some(7),
        "FEET" => Some(8),
        "WRIST" => Some(9),
        "HANDS" | "HAND" => Some(10),
        "FINGER_1" => Some(11),
        "FINGER_2" => Some(12),
        "TRINKET_1" => Some(13),
        "TRINKET_2" => Some(14),
        "BACK" | "CLOAK" => Some(15),
        "MAIN_HAND" => Some(16),
        "OFF_HAND" | "SHIELD" | "HOLDABLE" => Some(17),
        "RANGED" | "RELIC" => Some(18),
        "TABARD" => Some(19),
        _ => None,
    }
}

fn bnet_quality_to_i64(q: &str) -> i64 {
    match q.to_ascii_uppercase().as_str() {
        "POOR" => 0,
        "COMMON" => 1,
        "UNCOMMON" => 2,
        "RARE" => 3,
        "EPIC" => 4,
        "LEGENDARY" => 5,
        "ARTIFACT" => 6,
        "HEIRLOOM" => 7,
        _ => 1,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DiscoveredBnetChar {
    pub api_host: &'static str,
    pub region: &'static str,
    pub profile_ns: &'static str,
    pub flavor: &'static str,
    pub name: String,
    pub char_slug: String,
    pub realm_name: String,
    pub realm_slug: String,
    pub char_href: String,
    pub protected_href: String,
    pub level: i64,
    pub race: String,
    pub class_name: String,
    pub faction: String,
}

fn normalize_bnet_faction(raw: &str) -> String {
    let t = raw.trim();
    match t.to_ascii_uppercase().as_str() {
        "ALLIANCE" => "Alliance".to_string(),
        "HORDE" => "Horde".to_string(),
        "NEUTRAL" => "Neutral".to_string(),
        _ => t.to_string(),
    }
}

fn normalize_forever_ruleset_label(raw: &str) -> String {
    crate::game_scope::normalize_ruleset_label(raw)
}

fn strip_url_query(raw: &str) -> String {
    let t = raw.trim();
    match t.split_once('?') {
        Some((base, _)) => base.trim_end_matches('/').to_string(),
        None => t.trim_end_matches('/').to_string(),
    }
}

fn combine_first_and_surname(first: &str, surname: &str) -> String {
    let f = first.trim();
    let s = surname.trim();
    if f.is_empty() {
        return String::new();
    }
    if s.is_empty() {
        return f.to_string();
    }
    let f_low = f.to_lowercase();
    let s_low = s.to_lowercase();
    if f_low.ends_with(&format!(" {}", s_low)) || f_low.ends_with(&format!("-{}", s_low)) {
        f.to_string()
    } else {
        format!("{} {}", f, s)
    }
}

fn build_forever_character_slug(
    first: &str,
    surname: &str,
    explicit_slug: &str,
    char_href: &str,
) -> String {
    if !explicit_slug.trim().is_empty() {
        return explicit_slug.trim().to_lowercase();
    }
    if let Some(idx) = char_href.find("/profile/wow/character/") {
        let tail = &char_href[idx + "/profile/wow/character/".len()..];
        let last_seg = tail.rsplit('/').next().unwrap_or("").trim();
        if !last_seg.is_empty() {
            return last_seg.to_lowercase();
        }
    }
    let combined = combine_first_and_surname(first, surname);
    combined
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

pub(crate) fn parse_bnet_account_characters(
    api_host: &'static str,
    region: &'static str,
    profile_ns: &'static str,
    flavor: &'static str,
    v: &Value,
) -> Vec<DiscoveredBnetChar> {
    let mut out = Vec::new();
    let Some(accounts) = v.get("wow_accounts").and_then(|x| x.as_array()) else {
        return out;
    };

    for acc in accounts {
        let Some(chars) = acc.get("characters").and_then(|x| x.as_array()) else {
            continue;
        };
        for c in chars {
            let first_name = c
                .get("name")
                .or_else(|| c.pointer("/character/name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            if first_name.is_empty() {
                continue;
            }
            let surname = c
                .get("surname")
                .or_else(|| c.pointer("/character/surname"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim();
            let display_name = combine_first_and_surname(first_name, surname);

            let raw_href = c
                .pointer("/character/href")
                .or_else(|| c.pointer("/character/key/href"))
                .or_else(|| c.pointer("/key/href"))
                .or_else(|| c.pointer("/_links/self/href"))
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let char_href = strip_url_query(raw_href);

            let protected_href = c
                .pointer("/protected_character/href")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let explicit_char_slug = c
                .get("character_slug")
                .or_else(|| c.pointer("/character/slug"))
                .and_then(|x| x.as_str())
                .unwrap_or("");

            let char_slug = if flavor == "forever" || !surname.is_empty() {
                build_forever_character_slug(first_name, surname, explicit_char_slug, &char_href)
            } else if !explicit_char_slug.trim().is_empty() {
                explicit_char_slug.trim().to_lowercase()
            } else {
                first_name.to_lowercase()
            };

            let ruleset_name = c
                .pointer("/ruleset/name")
                .or_else(|| c.pointer("/character/ruleset/name"))
                .or_else(|| c.pointer("/ruleset/type"))
                .or_else(|| c.pointer("/character/ruleset/type"))
                .and_then(|x| x.as_str())
                .map(normalize_forever_ruleset_label)
                .unwrap_or_default();

            let raw_realm_slug = c
                .pointer("/realm/slug")
                .or_else(|| c.pointer("/character/realm/slug"))
                .or_else(|| c.pointer("/ruleset/slug"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let raw_realm_name = c
                .pointer("/realm/name")
                .or_else(|| c.pointer("/character/realm/name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();

            let (realm_name, realm_slug) = if flavor == "forever" {
                let r_name = if !ruleset_name.is_empty() {
                    ruleset_name
                } else if !raw_realm_name.is_empty() {
                    raw_realm_name
                } else if !raw_realm_slug.is_empty() {
                    normalize_forever_ruleset_label(&raw_realm_slug)
                } else {
                    "WoW Forever".to_string()
                };
                let r_slug = if !raw_realm_slug.is_empty() {
                    slugify_realm(&raw_realm_slug)
                } else {
                    slugify_realm(&r_name)
                };
                (r_name, r_slug)
            } else {
                if raw_realm_slug.is_empty() && raw_realm_name.is_empty() && char_href.is_empty() {
                    continue;
                }
                let r_name = if !raw_realm_name.is_empty() {
                    raw_realm_name
                } else {
                    raw_realm_slug.clone()
                };
                let r_slug = if !raw_realm_slug.is_empty() {
                    raw_realm_slug
                } else {
                    slugify_realm(&r_name)
                };
                if r_slug.is_empty() {
                    continue;
                }
                (r_name, r_slug)
            };

            let level = c
                .get("level")
                .or_else(|| c.pointer("/character/level"))
                .and_then(|x| x.as_i64())
                .unwrap_or(0);
            let race = c
                .pointer("/playable_race/name")
                .or_else(|| c.pointer("/race/name"))
                .or_else(|| c.pointer("/character/playable_race/name"))
                .or_else(|| c.pointer("/character/race/name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let class_name = c
                .pointer("/playable_class/name")
                .or_else(|| c.pointer("/character_class/name"))
                .or_else(|| c.pointer("/character/playable_class/name"))
                .or_else(|| c.pointer("/character/character_class/name"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let faction = c
                .pointer("/faction/name")
                .or_else(|| c.pointer("/faction/type"))
                .or_else(|| c.pointer("/character/faction/name"))
                .or_else(|| c.pointer("/character/faction/type"))
                .and_then(|x| x.as_str())
                .map(normalize_bnet_faction)
                .unwrap_or_default();

            out.push(DiscoveredBnetChar {
                api_host,
                region,
                profile_ns,
                flavor,
                name: display_name,
                char_slug,
                realm_name,
                realm_slug,
                char_href,
                protected_href,
                level,
                race,
                class_name,
                faction,
            });
        }
    }
    out
}

pub(crate) fn apply_bnet_character_summary_json(
    flavor: &str,
    incoming: &mut IncomingSyncCharacter,
    cv: &Value,
) {
    let cv_first = cv
        .get("name")
        .or_else(|| cv.pointer("/character/name"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let cv_surname = cv
        .get("surname")
        .or_else(|| cv.pointer("/character/surname"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    if !cv_surname.is_empty() {
        let base_first = if !cv_first.is_empty() {
            cv_first.to_string()
        } else {
            incoming.name.clone()
        };
        incoming.name = combine_first_and_surname(&base_first, cv_surname);
    } else if incoming.name.is_empty() && !cv_first.is_empty() {
        incoming.name = cv_first.to_string();
    }

    if let Some(rs) = cv
        .pointer("/ruleset/name")
        .or_else(|| cv.pointer("/ruleset/type"))
        .and_then(|x| x.as_str())
    {
        let norm_rs = normalize_forever_ruleset_label(rs);
        if !norm_rs.is_empty() {
            incoming.realm = norm_rs;
        }
    } else if (incoming.realm.is_empty() || incoming.realm == "WoW Forever")
        && cv.pointer("/realm/name").and_then(|x| x.as_str()).is_some()
    {
        if let Some(rn) = cv.pointer("/realm/name").and_then(|x| x.as_str()) {
            if !rn.trim().is_empty() {
                incoming.realm = if flavor == "forever" {
                    normalize_forever_ruleset_label(rn)
                } else {
                    rn.trim().to_string()
                };
            }
        }
    }

    if let Some(lvl) = cv.get("level").and_then(|x| x.as_i64()) {
        if lvl > 0 && lvl >= incoming.level.unwrap_or(0) {
            incoming.level = Some(lvl);
        }
    }
    if let Some(r_name) = cv
        .pointer("/race/name")
        .or_else(|| cv.pointer("/playable_race/name"))
        .or_else(|| cv.pointer("/character/playable_race/name"))
        .and_then(|x| x.as_str())
    {
        if !r_name.trim().is_empty() {
            incoming.race = Some(r_name.trim().to_string());
        }
    }
    if let Some(c_name) = cv
        .pointer("/character_class/name")
        .or_else(|| cv.pointer("/playable_class/name"))
        .or_else(|| cv.pointer("/character/playable_class/name"))
        .and_then(|x| x.as_str())
    {
        if !c_name.trim().is_empty() {
            incoming.class_name = Some(c_name.trim().to_string());
        }
    }
    if let Some(fac) = cv
        .pointer("/faction/name")
        .or_else(|| cv.pointer("/faction/type"))
        .and_then(|x| x.as_str())
    {
        let nf = normalize_bnet_faction(fac);
        if !nf.is_empty() {
            incoming.faction = Some(nf);
        }
    }
    if let Some(g) = cv.pointer("/guild/name").and_then(|x| x.as_str()) {
        if !g.trim().is_empty() {
            incoming.guild_name = Some(g.trim().to_string());
        }
    }
    if let Some(t) = cv.pointer("/active_title/name").and_then(|x| x.as_str()) {
        if !t.trim().is_empty() {
            incoming.title = Some(t.trim().to_string());
        }
    }
    if let Some(sp) = cv.pointer("/active_spec/name").and_then(|x| x.as_str()) {
        if !sp.trim().is_empty() {
            incoming.talents.spec_name = sp.trim().to_string();
        }
    }
    if let Some(ilvl) = cv
        .get("equipped_item_level")
        .or_else(|| cv.get("average_item_level"))
        .and_then(|x| x.as_i64())
    {
        if ilvl > 0 {
            incoming.fallback_avg_ilvl = Some(ilvl);
        }
    }

    // Protected-character payload also includes `character_stats` directly
    if let Some(cst) = cv.get("character_stats") {
        let stat_num = |k: &str| -> i64 {
            cst.get(k)
                .and_then(|o| o.get("effective").or(Some(o)))
                .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
                .unwrap_or(0)
        };
        if incoming.stats.health == 0 {
            incoming.stats.health = stat_num("health");
        }
        if incoming.stats.power == 0 {
            incoming.stats.power = stat_num("power");
        }
        if incoming.stats.strength == 0 {
            incoming.stats.strength = stat_num("strength");
        }
        if incoming.stats.agility == 0 {
            incoming.stats.agility = stat_num("agility");
        }
        if incoming.stats.stamina == 0 {
            incoming.stats.stamina = stat_num("stamina");
        }
        if incoming.stats.intellect == 0 {
            incoming.stats.intellect = stat_num("intellect");
        }
        if incoming.stats.spirit == 0 {
            incoming.stats.spirit = stat_num("spirit");
        }
        if incoming.stats.armor == 0 {
            incoming.stats.armor = stat_num("armor");
        }
    }
}

pub fn spawn_bnet_forever_backfill(state: Arc<AppState>) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let user_ids: Vec<i64> = {
            let db = state.db.lock().expect("db mutex poisoned");
            let now = now_secs() as i64;
            db.prepare(
                "SELECT u.id
                 FROM users u
                 WHERE u.bnet_access_token IS NOT NULL AND u.bnet_access_token != ''
                   AND (COALESCE(u.bnet_token_expires_at, 0) = 0 OR u.bnet_token_expires_at > ?1)
                   AND COALESCE(u.bnet_token_scope, '') LIKE '%wow.profile%'
                   AND NOT EXISTS (
                       SELECT 1 FROM armory_characters ac
                       WHERE ac.owner_user_id = u.id AND ac.flavor = 'forever'
                   )
                 LIMIT 50",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map(params![now], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default()
        };
        for uid in user_ids {
            let _ = sync_user_characters_from_bnet(&state, uid).await;
        }
    });
}

pub async fn sync_user_characters_from_bnet(
    state: &Arc<AppState>,
    user_id: i64,
) -> Result<usize, String> {
    let (battletag, bnet_token, token_exp, token_scope) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let row: Option<(String, Option<String>, i64, String)> = db
            .query_row(
                "SELECT battletag, bnet_access_token, COALESCE(bnet_token_expires_at, 0), COALESCE(bnet_token_scope, '')
                 FROM users WHERE id = ?1",
                params![user_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .unwrap_or(None);
        let Some((bt, tok, exp, scope)) = row else {
            return Err("User account not found.".to_string());
        };
        let Some(clean_tok) = tok.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
            return Err("REAUTH_REQUIRED".to_string());
        };
        (bt, clean_tok, exp, scope)
    };

    let now = now_secs() as i64;
    if (token_exp > 0 && token_exp < now) || !token_scope.contains("wow.profile") {
        return Err("REAUTH_REQUIRED".to_string());
    }

    // Query Official Blizzard WoW Account Profile endpoints across all 5 editions (Americas & Europe),
    // prioritizing `profile-forever-*` first!
    let namespaces: [(&'static str, &'static str, &'static str, &'static str); 10] = [
        ("https://us.api.blizzard.com", "us", "profile-forever-us", "forever"),
        ("https://eu.api.blizzard.com", "eu", "profile-forever-eu", "forever"),
        ("https://us.api.blizzard.com", "us", "profile-classic1x-us", "classic_era"),
        ("https://eu.api.blizzard.com", "eu", "profile-classic1x-eu", "classic_era"),
        ("https://us.api.blizzard.com", "us", "profile-classicann-us", "classic_anniversary"),
        ("https://eu.api.blizzard.com", "eu", "profile-classicann-eu", "classic_anniversary"),
        ("https://us.api.blizzard.com", "us", "profile-classic-us", "classic"),
        ("https://eu.api.blizzard.com", "eu", "profile-classic-eu", "classic"),
        ("https://us.api.blizzard.com", "us", "profile-us", "retail"),
        ("https://eu.api.blizzard.com", "eu", "profile-eu", "retail"),
    ];

    let mut ns_tasks = tokio::task::JoinSet::new();
    for (idx, (api_host, region, profile_ns, flavor)) in namespaces.into_iter().enumerate() {
        let http = state.http.clone();
        let tok = bnet_token.clone();
        ns_tasks.spawn(async move {
            let url = format!(
                "{}/profile/user/wow?namespace={}&locale=en_US",
                api_host, profile_ns
            );
            let Ok(resp) = http
                .get(&url)
                .bearer_auth(&tok)
                .timeout(std::time::Duration::from_secs(9))
                .send()
                .await
            else {
                return (idx, false, false, Vec::new());
            };
            if resp.status() == StatusCode::UNAUTHORIZED || resp.status() == StatusCode::FORBIDDEN {
                return (idx, true, false, Vec::new());
            }
            if !resp.status().is_success() {
                return (idx, false, false, Vec::new());
            }
            let Ok(v) = resp.json::<Value>().await else {
                return (idx, false, true, Vec::new());
            };
            let parsed = parse_bnet_account_characters(api_host, region, profile_ns, flavor, &v);
            (idx, false, true, parsed)
        });
    }

    let mut ns_results: Vec<(usize, Vec<DiscoveredBnetChar>)> = Vec::new();
    let mut saw_auth_rejection = false;
    let mut succeeded_any_profile_call = false;

    while let Some(Ok((idx, rejected, succeeded, chars))) = ns_tasks.join_next().await {
        if rejected {
            saw_auth_rejection = true;
        }
        if succeeded {
            succeeded_any_profile_call = true;
        }
        if !chars.is_empty() {
            ns_results.push((idx, chars));
        }
    }

    if !succeeded_any_profile_call && saw_auth_rejection {
        let db = state.db.lock().expect("db mutex poisoned");
        let _ = db.execute(
            "UPDATE users SET bnet_access_token = NULL, bnet_token_scope = '' WHERE id = ?1",
            params![user_id],
        );
        return Err("REAUTH_REQUIRED".to_string());
    }

    // Preserve edition priority (`forever` first) and cap per edition (up to 16 per edition, 48 total)
    // so high-level Retail characters never push out WoW Forever characters.
    ns_results.sort_by_key(|(idx, _)| *idx);
    let mut per_flavor_counts: HashMap<&'static str, usize> = HashMap::new();
    let mut discovered: Vec<DiscoveredBnetChar> = Vec::new();
    for (_idx, mut chars) in ns_results {
        chars.sort_by(|a, b| b.level.cmp(&a.level));
        for ch in chars {
            let count = per_flavor_counts.entry(ch.flavor).or_insert(0);
            if *count < 16 && discovered.len() < 48 {
                *count += 1;
                discovered.push(ch);
            }
        }
    }

    let mut synced_count = 0usize;

    for dc in discovered {
        let mut candidate_urls: Vec<String> = Vec::new();
        if !dc.char_href.is_empty() {
            candidate_urls.push(dc.char_href.clone());
        }
        if dc.flavor == "forever" {
            let realmless_url = format!(
                "{}/profile/wow/character/{}",
                dc.api_host,
                packs_auth::url_encode(&dc.char_slug)
            );
            if !candidate_urls.contains(&realmless_url) {
                candidate_urls.push(realmless_url);
            }
            if !dc.realm_slug.is_empty() {
                let ruleset_url = format!(
                    "{}/profile/wow/character/{}/{}",
                    dc.api_host,
                    dc.realm_slug,
                    packs_auth::url_encode(&dc.char_slug)
                );
                if !candidate_urls.contains(&ruleset_url) {
                    candidate_urls.push(ruleset_url);
                }
            }
        } else {
            let realmed_url = format!(
                "{}/profile/wow/character/{}/{}",
                dc.api_host,
                dc.realm_slug,
                packs_auth::url_encode(&dc.char_slug)
            );
            if !candidate_urls.contains(&realmed_url) {
                candidate_urls.push(realmed_url);
            }
        }

        let mut base_char_url = candidate_urls.first().cloned().unwrap_or_else(|| {
            format!(
                "{}/profile/wow/character/{}",
                dc.api_host,
                packs_auth::url_encode(&dc.char_slug)
            )
        });

        let mut incoming = IncomingSyncCharacter {
            name: dc.name.clone(),
            realm: dc.realm_name.clone(),
            region: Some(dc.region.to_string()),
            level: Some(dc.level.max(1)),
            race: Some(dc.race.clone()),
            class_name: Some(dc.class_name.clone()),
            faction: Some(dc.faction.clone()),
            guild_name: None,
            title: None,
            avatar_url: None,
            render_url: None,
            fallback_avg_ilvl: None,
            equipment: Vec::new(),
            talents: ArmoryTalentsPayload::default(),
            stats: ArmoryStatsPayload::default(),
            professions: Vec::new(),
            reputations: Vec::new(),
            pvp: ArmoryPvpSummary::default(),
            recipes: HashMap::new(),
        };

        // 1. Character summary (tries realmless Forever URL / href first, falls back cleanly)
        let mut summary_loaded = false;
        for cand_url in &candidate_urls {
            if let Ok(resp) = state
                .http
                .get(format!("{}?namespace={}&locale=en_US", cand_url, dc.profile_ns))
                .bearer_auth(&bnet_token)
                .timeout(std::time::Duration::from_secs(7))
                .send()
                .await
            {
                if resp.status().is_success() {
                    base_char_url = cand_url.clone();
                    summary_loaded = true;
                    if let Ok(cv) = resp.json::<Value>().await {
                        apply_bnet_character_summary_json(dc.flavor, &mut incoming, &cv);
                    }
                    break;
                }
            }
        }

        // 1b. Protected character fallback (crucial for Forever characters < Lv 10 or not yet logged out)
        if (!summary_loaded
            || incoming.class_name.as_deref().unwrap_or("").is_empty()
            || dc.level == 0)
            && !dc.protected_href.is_empty()
        {
            if let Ok(resp) = state
                .http
                .get(&dc.protected_href)
                .bearer_auth(&bnet_token)
                .timeout(std::time::Duration::from_secs(7))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(pv) = resp.json::<Value>().await {
                        apply_bnet_character_summary_json(dc.flavor, &mut incoming, &pv);
                    }
                }
            }
        }

        // 2. Equipped items
        if let Ok(resp) = state
            .http
            .get(format!(
                "{}/equipment?namespace={}&locale=en_US",
                base_char_url, dc.profile_ns
            ))
            .bearer_auth(&bnet_token)
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(ev) = resp.json::<Value>().await {
                    if let Some(eq_arr) = ev.get("equipped_items").and_then(|x| x.as_array()) {
                        for eq in eq_arr {
                            let slot_type = eq
                                .pointer("/slot/type")
                                .and_then(|x| x.as_str())
                                .unwrap_or("");
                            let Some(slot_id) = bnet_slot_type_to_id(slot_type) else {
                                continue;
                            };
                            let item_id = eq
                                .pointer("/item/id")
                                .and_then(|x| x.as_i64())
                                .unwrap_or(0);
                            if item_id <= 0 {
                                continue;
                            }
                            let name = eq
                                .get("name")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            let quality = eq
                                .pointer("/quality/type")
                                .and_then(|x| x.as_str())
                                .map(bnet_quality_to_i64)
                                .unwrap_or(1);
                            let ilvl = eq
                                .pointer("/level/value")
                                .and_then(|x| x.as_i64())
                                .unwrap_or(0);
                            let rlvl = eq
                                .pointer("/requirements/level/value")
                                .and_then(|x| x.as_i64())
                                .unwrap_or(0);
                            let subtype_label = eq
                                .pointer("/item_subclass/name")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            let type_label = eq
                                .pointer("/item_class/name")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();

                            let mut enchant_text = String::new();
                            if let Some(enchs) = eq.get("enchantments").and_then(|x| x.as_array()) {
                                for en in enchs {
                                    if let Some(ds) =
                                        en.get("display_string").and_then(|x| x.as_str())
                                    {
                                        let cleaned = ds
                                            .trim()
                                            .trim_start_matches("Enchanted: ")
                                            .trim()
                                            .to_string();
                                        if !cleaned.is_empty() {
                                            enchant_text = cleaned;
                                            break;
                                        }
                                    }
                                }
                            }

                            let mut gems = Vec::new();
                            if let Some(socks) = eq.get("sockets").and_then(|x| x.as_array()) {
                                for sk in socks {
                                    if let Some(gn) =
                                        sk.pointer("/item/name").and_then(|x| x.as_str())
                                    {
                                        if !gn.trim().is_empty() {
                                            gems.push(gn.trim().to_string());
                                        }
                                    }
                                }
                            }

                            let mut lines = Vec::new();
                            if let Some(b) = eq.pointer("/binding/name").and_then(|x| x.as_str()) {
                                lines.push(b.to_string());
                            }
                            if let Some(arm) = eq
                                .pointer("/armor/display/display_string")
                                .and_then(|x| x.as_str())
                            {
                                lines.push(arm.to_string());
                            }
                            if let Some(dmg) = eq
                                .pointer("/weapon/damage/display_string")
                                .and_then(|x| x.as_str())
                            {
                                let spd = eq
                                    .pointer("/weapon/attack_speed/display_string")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("");
                                if !spd.is_empty() {
                                    lines.push(format!("{}   {}", dmg, spd));
                                } else {
                                    lines.push(dmg.to_string());
                                }
                            }
                            if let Some(stats) = eq.get("stats").and_then(|x| x.as_array()) {
                                for st in stats {
                                    if let Some(ds) = st
                                        .pointer("/display/display_string")
                                        .and_then(|x| x.as_str())
                                    {
                                        lines.push(ds.to_string());
                                    }
                                }
                            }
                            if let Some(spells) = eq.get("spells").and_then(|x| x.as_array()) {
                                for sp in spells {
                                    if let Some(ds) =
                                        sp.get("description").and_then(|x| x.as_str())
                                    {
                                        lines.push(ds.to_string());
                                    }
                                }
                            }

                            incoming.equipment.push(ArmoryEquippedItem {
                                slot: slot_id,
                                item_id,
                                name,
                                quality,
                                item_level: ilvl,
                                req_level: rlvl,
                                icon: String::new(),
                                equip_loc: String::new(),
                                type_label,
                                subtype_label,
                                enchant_id: 0,
                                enchant_text,
                                gems,
                                tooltip_lines: lines,
                            });
                        }
                    }
                }
            }
        }

        // 3. Character Media (Avatar & Render)
        if let Ok(resp) = state
            .http
            .get(format!(
                "{}/character-media?namespace={}&locale=en_US",
                base_char_url, dc.profile_ns
            ))
            .bearer_auth(&bnet_token)
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(mv) = resp.json::<Value>().await {
                    if let Some(assets) = mv.get("assets").and_then(|x| x.as_array()) {
                        for a in assets {
                            let key = a.get("key").and_then(|x| x.as_str()).unwrap_or("");
                            let val = a.get("value").and_then(|x| x.as_str()).unwrap_or("");
                            if val.is_empty() {
                                continue;
                            }
                            if key == "avatar" {
                                incoming.avatar_url = Some(val.to_string());
                            } else if key == "main-raw" || key == "inset" {
                                if incoming.render_url.is_none() || key == "main-raw" {
                                    incoming.render_url = Some(val.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Specializations / Classic Talent Trees
        if let Ok(resp) = state
            .http
            .get(format!(
                "{}/specializations?namespace={}&locale=en_US",
                base_char_url, dc.profile_ns
            ))
            .bearer_auth(&bnet_token)
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(sv) = resp.json::<Value>().await {
                    if let Some(sp_name) = sv
                        .pointer("/active_specialization/name")
                        .and_then(|x| x.as_str())
                    {
                        incoming.talents.spec_name = sp_name.to_string();
                    }
                    // Classic specialization_groups -> specializations[]
                    if let Some(groups) = sv.get("specialization_groups").and_then(|x| x.as_array())
                    {
                        let active_grp = groups
                            .iter()
                            .find(|g| g.get("is_active").and_then(|b| b.as_bool()) == Some(true))
                            .or_else(|| groups.first());
                        if let Some(grp) = active_grp {
                            if let Some(specs) =
                                grp.get("specializations").and_then(|x| x.as_array())
                            {
                                for sp in specs {
                                    let tname = sp
                                        .get("specialization_name")
                                        .or_else(|| sp.pointer("/specialization/name"))
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    let pts = sp
                                        .get("spent_points")
                                        .and_then(|x| x.as_i64())
                                        .unwrap_or(0);
                                    if !tname.is_empty() {
                                        let ranks = parse_bnet_spec_talent_ranks(sp);
                                        if pts > 0 && ranks.is_empty() {
                                            let talent_count = sp
                                                .get("talents")
                                                .and_then(|x| x.as_array())
                                                .map(|a| a.len())
                                                .unwrap_or(0);
                                            let sample_keys: Vec<String> = sp
                                                .get("talents")
                                                .and_then(|x| x.as_array())
                                                .and_then(|a| a.first())
                                                .and_then(|v| v.as_object())
                                                .map(|o| o.keys().cloned().collect())
                                                .unwrap_or_default();
                                            eprintln!(
                                                "[armory] bnet spec '{}' has {} spent_points but 0 parsed ranks (talents_len={}, sample_keys={:?})",
                                                tname, pts, talent_count, sample_keys
                                            );
                                        }
                                        incoming.talents.trees.push(ArmoryTalentTreeAllocation {
                                            name: tname,
                                            points: pts,
                                            icon: String::new(),
                                            ranks,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5. Character Statistics
        if let Ok(resp) = state
            .http
            .get(format!(
                "{}/statistics?namespace={}&locale=en_US",
                base_char_url, dc.profile_ns
            ))
            .bearer_auth(&bnet_token)
            .timeout(std::time::Duration::from_secs(6))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(stv) = resp.json::<Value>().await {
                    let stat_eff = |k: &str| -> i64 {
                        stv.get(k)
                            .and_then(|o| o.get("effective").or(Some(o)))
                            .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
                            .unwrap_or(0)
                    };
                    incoming.stats.health = stat_eff("health");
                    incoming.stats.power = stat_eff("power");
                    incoming.stats.power_type = stv
                        .pointer("/power_type/name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Mana")
                        .to_string();
                    incoming.stats.strength = stat_eff("strength");
                    incoming.stats.agility = stat_eff("agility");
                    incoming.stats.stamina = stat_eff("stamina");
                    incoming.stats.intellect = stat_eff("intellect");
                    incoming.stats.spirit = stat_eff("spirit");
                    incoming.stats.armor = stat_eff("armor");
                    incoming.stats.attack_power = stat_eff("attack_power");
                    incoming.stats.spell_power = stat_eff("spell_power");
                    incoming.stats.crit_pct = stv
                        .pointer("/melee_crit/value")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0);
                    incoming.stats.spell_crit_pct = stv
                        .pointer("/spell_crit/value")
                        .and_then(|x| x.as_f64())
                        .unwrap_or(0.0);
                }
            }
        }

        // Ingest Battle.net-equipped items into Codex and hydrate missing icons/metadata safely
        let now = now_secs() as i64;
        {
            let mut codex = state.codex_db.lock().expect("codex_db mutex poisoned");
            ingest_armory_equipment_to_codex(
                &mut codex,
                dc.flavor,
                &[&incoming.equipment],
                &battletag,
                now,
            );
            hydrate_equipment_from_codex(&codex, dc.flavor, &mut incoming.equipment);
        }
        {
            let db = state.db.lock().expect("db mutex poisoned");
            if upsert_armory_character(
                &db,
                None,
                user_id,
                &battletag,
                dc.flavor,
                "bnet",
                &incoming,
                now_secs() as i64,
            )
            .unwrap_or(false)
            {
                synced_count += 1;
            }
        }
        codex_db::notify_market_codex_bridge();
    }

    Ok(synced_count)
}

// ============================================================================
// HTTP Handlers: Characters & Sync
// ============================================================================

fn row_to_char_summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<ArmoryCharacterSummary> {
    let raw_bt: String = r.get(15)?;
    Ok(ArmoryCharacterSummary {
        id: r.get(0)?,
        flavor: r.get(1)?,
        region: r.get(2)?,
        realm: r.get(3)?,
        realm_slug: r.get(4)?,
        name: r.get(5)?,
        level: r.get(6)?,
        race: r.get(7)?,
        class_name: r.get(8)?,
        faction: r.get(9)?,
        guild_name: r.get(10)?,
        title: r.get(11)?,
        spec_name: r.get(12)?,
        talent_summary: r.get(13)?,
        avg_item_level: r.get(14)?,
        owner_name: strip_battletag_discriminator(&raw_bt),
        avatar_url: r.get(16)?,
        source: r.get(17)?,
        synced_at: r.get(18)?,
    })
}

pub async fn get_my_armory_characters(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(authed) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to view your synced characters." })),
        )
            .into_response();
    };

    let has_bnet_profile_token: bool = db
        .query_row(
            "SELECT CASE WHEN bnet_access_token IS NOT NULL AND bnet_access_token != ''
                              AND (bnet_token_expires_at = 0 OR bnet_token_expires_at > ?2)
                              AND bnet_token_scope LIKE '%wow.profile%'
                         THEN 1 ELSE 0 END
             FROM users WHERE id = ?1",
            params![authed.id, now_secs() as i64],
            |r| r.get::<_, i64>(0).map(|v| v != 0),
        )
        .unwrap_or(false);

    let characters: Vec<ArmoryCharacterSummary> = db
        .prepare(
            "SELECT id, flavor, region, realm, realm_slug, name, level, race, class_name,
                    faction, guild_name, title, spec_name, talent_summary, avg_item_level,
                    owner_battletag, avatar_url, source, synced_at
             FROM armory_characters
             WHERE owner_user_id = ?1
             ORDER BY CASE flavor
                          WHEN 'forever' THEN 0
                          WHEN 'classic_era' THEN 1
                          WHEN 'classic_anniversary' THEN 2
                          WHEN 'classic' THEN 3
                          ELSE 4
                      END ASC,
                      level DESC, avg_item_level DESC, synced_at DESC
             LIMIT 60",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(params![authed.id], row_to_char_summary)
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "characters": characters,
            "hasBnetProfileScope": has_bnet_profile_token,
        })),
    )
        .into_response()
}

pub async fn trigger_bnet_character_sync(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let authed = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(authed) = authed else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };

    match sync_user_characters_from_bnet(&state, authed.id).await {
        Ok(synced) => {
            let characters: Vec<ArmoryCharacterSummary> = {
                let db = state.db.lock().expect("db mutex poisoned");
                db.prepare(
                    "SELECT id, flavor, region, realm, realm_slug, name, level, race, class_name,
                            faction, guild_name, title, spec_name, talent_summary, avg_item_level,
                            owner_battletag, avatar_url, source, synced_at
                     FROM armory_characters
                     WHERE owner_user_id = ?1
                     ORDER BY CASE flavor
                                  WHEN 'forever' THEN 0
                                  WHEN 'classic_era' THEN 1
                                  WHEN 'classic_anniversary' THEN 2
                                  WHEN 'classic' THEN 3
                                  ELSE 4
                              END ASC,
                              level DESC, avg_item_level DESC, synced_at DESC
                     LIMIT 60",
                )
                .ok()
                .and_then(|mut st| {
                    st.query_map(params![authed.id], row_to_char_summary)
                        .ok()
                        .map(|rows| rows.flatten().collect())
                })
                .unwrap_or_default()
            };
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "ok": true,
                    "syncedCount": synced,
                    "requiresReauth": false,
                    "characters": characters,
                })),
            )
                .into_response()
        }
        Err(e) if e == "REAUTH_REQUIRED" => (
            StatusCode::OK,
            Json(serde_json::json!({
                "ok": false,
                "syncedCount": 0,
                "requiresReauth": true,
                "message": "Authorize Battle.net Character Profile access once to import your WoW characters directly (or log in with LiteForge Companion installed).",
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

pub async fn sync_companion_characters(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(mut req): Json<CompanionArmorySyncRequest>,
) -> impl IntoResponse {
    let authed = {
        let db = state.db.lock().expect("db mutex poisoned");
        packs_auth::authenticate_headers(&db, &headers)
    };
    let Some(authed) = authed else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to sync Companion characters." })),
        )
            .into_response();
    };

    let flavor = sanitize_part(&req.flavor, 24);
    let now = now_secs() as i64;

    // 1. Hydrate against Codex & feed any newly equipped items into Codex so icons/tooltips exist everywhere
    {
        let mut codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        let refs: Vec<&[ArmoryEquippedItem]> = req
            .characters
            .iter()
            .take(40)
            .map(|ch| ch.equipment.as_slice())
            .collect();
        ingest_armory_equipment_to_codex(&mut codex, &flavor, &refs, &authed.battletag, now);
        let rep_names: Vec<String> = req
            .characters
            .iter()
            .take(40)
            .flat_map(|ch| ch.reputations.iter().map(|r| r.name.clone()))
            .collect();
        if !rep_names.is_empty() {
            codex_db::ingest_factions(&mut codex, &flavor, &rep_names, now);
        }
        for ch in req.characters.iter_mut().take(40) {
            hydrate_equipment_from_codex(&codex, &flavor, &mut ch.equipment);
        }
    }

    // 2. Upsert characters into `armory_characters`
    let mut upserted = 0usize;
    {
        let db = state.db.lock().expect("db mutex poisoned");
        for ch in req.characters.iter().take(40) {
            if upsert_armory_character(
                &db,
                None,
                authed.id,
                &authed.battletag,
                &flavor,
                "companion",
                ch,
                now,
            )
            .unwrap_or(false)
            {
                upserted += 1;
            }
        }
    }
    codex_db::notify_market_codex_bridge();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "upserted": upserted,
            "flavor": flavor,
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListArmoryCharactersQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default, rename = "class")]
    pub class_filter: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn list_public_armory_characters(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ListArmoryCharactersQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&query.flavor, 24);
    let all_flavors = flavor.is_empty() || flavor == "all";
    let q_like = format!("%{}%", query.q.trim().to_lowercase());
    let cls_lower = query.class_filter.trim().to_lowercase();
    let lim = query.limit.unwrap_or(36).clamp(1, 100) as i64;

    if let Some(characters) = crate::pg_queries::list_public_armory_characters(
        all_flavors,
        &flavor,
        &q_like,
        &cls_lower,
        lim,
    )
    .await
    {
        return (
            StatusCode::OK,
            [
                (
                    axum::http::header::CACHE_CONTROL,
                    "public, max-age=60, stale-while-revalidate=120",
                ),
                (
                    axum::http::header::HeaderName::from_static("x-liteforge-db"),
                    "postgres",
                ),
            ],
            Json(serde_json::json!({
                "characters": characters,
            })),
        );
    }

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let characters: Vec<ArmoryCharacterSummary> = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            db.prepare_cached(
                "SELECT id, flavor, region, realm, realm_slug, name, level, race, class_name,
                        faction, guild_name, title, spec_name, talent_summary, avg_item_level,
                        owner_battletag, avatar_url, source, synced_at
                 FROM armory_characters
                 WHERE (?1 = 1 OR flavor = ?2)
                   AND (?3 = '%%' OR name_lower LIKE ?3 OR LOWER(realm) LIKE ?3 OR LOWER(guild_name) LIKE ?3)
                   AND (?4 = '' OR LOWER(class_name) = ?4)
                 ORDER BY avg_item_level DESC, level DESC, synced_at DESC
                 LIMIT ?5",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map(
                    params![all_flavors as i64, fl, q_like, cls_lower, lim],
                    row_to_char_summary,
                )
                .ok()
                .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        [
            (
                axum::http::header::CACHE_CONTROL,
                "public, max-age=60, stale-while-revalidate=120",
            ),
            (
                axum::http::header::HeaderName::from_static("x-liteforge-db"),
                "sqlite",
            ),
        ],
        Json(serde_json::json!({
            "characters": characters,
        })),
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterFlavorQuery {
    #[serde(default)]
    pub flavor: String,
}

const LIVE_ARMORY_STALE_SECS: i64 = 30 * 60; // 30 minutes
const PASSIVE_REFRESH_RETRY_SECS: i64 = 120; // 2m retry cooldown per owner

fn is_live_armory_stale(synced_at: i64, now: i64) -> bool {
    now.saturating_sub(synced_at) > LIVE_ARMORY_STALE_SECS
}

fn should_attempt_passive_refresh(owner_user_id: i64, now: i64) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static LAST_ATTEMPT: OnceLock<Mutex<HashMap<i64, i64>>> = OnceLock::new();
    let map = LAST_ATTEMPT.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&prev) = guard.get(&owner_user_id) {
        if now.saturating_sub(prev) < PASSIVE_REFRESH_RETRY_SECS {
            return false;
        }
    }
    guard.insert(owner_user_id, now);
    true
}

pub async fn get_public_armory_character(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath((raw_realm, raw_name)): AxumPath<(String, String)>,
    Query(q): Query<CharacterFlavorQuery>,
) -> impl IntoResponse {
    let realm_slug = slugify_realm(&raw_realm);
    let name_lower = raw_name.trim().to_lowercase();
    let pref_flavor = sanitize_part(&q.flavor, 24);
    let has_pref = !pref_flavor.is_empty() && pref_flavor != "all";

    let query_row = |st: &Arc<AppState>| {
        let db = st.db.lock().expect("db mutex poisoned");
        let viewer = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
        let row = db
            .query_row(
                "SELECT id, owner_user_id, owner_battletag, flavor, region, realm, realm_slug,
                        name, level, race, class_name, faction, guild_name, title,
                        spec_name, talent_summary, avg_item_level, avatar_url, render_url,
                        equipment_json, talents_json, stats_json, professions_json,
                        source, synced_at, reputations_json, pvp_json
                 FROM armory_characters
                 WHERE (realm_slug = ?1 OR LOWER(realm) = ?2 OR (?5 = 'forever' AND ?1 = 'forever'))
                   AND (name_lower = ?3 OR REPLACE(name_lower, ' ', '-') = ?3 OR REPLACE(name_lower, '-', ' ') = ?3)
                   AND (?4 = 0 OR flavor = ?5)
                 ORDER BY CASE WHEN flavor = ?5 THEN 0 ELSE 1 END, synced_at DESC
                 LIMIT 1",
                params![
                    realm_slug,
                    raw_realm.trim().to_lowercase(),
                    name_lower,
                    has_pref as i64,
                    pref_flavor
                ],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, String>(12)?,
                        r.get::<_, String>(13)?,
                        r.get::<_, String>(14)?,
                        r.get::<_, String>(15)?,
                        r.get::<_, i64>(16)?,
                        r.get::<_, String>(17)?,
                        r.get::<_, String>(18)?,
                        r.get::<_, String>(19)?,
                        r.get::<_, String>(20)?,
                        r.get::<_, String>(21)?,
                        r.get::<_, String>(22)?,
                        r.get::<_, String>(23)?,
                        r.get::<_, i64>(24)?,
                        r.get::<_, String>(25)?,
                        r.get::<_, String>(26)?,
                    ))
                },
            )
            .optional()
            .unwrap_or(None);
        (viewer, row)
    };

    let (viewer_id, mut row_opt) = query_row(&state);

    // Passively refresh live character from Battle.net if stale (>30m) before rendering.
    // Saved builds/variants (`get_public_armory_build`) are never touched.
    if let Some(ref existing) = row_opt {
        let now = now_secs() as i64;
        if existing.1 > 0
            && is_live_armory_stale(existing.24, now)
            && should_attempt_passive_refresh(existing.1, now)
        {
            let owner_uid = existing.1;
            if let Ok(Ok(synced)) = tokio::time::timeout(
                std::time::Duration::from_secs(6),
                sync_user_characters_from_bnet(&state, owner_uid),
            )
            .await
            {
                if synced > 0 {
                    let (_, refreshed) = query_row(&state);
                    if refreshed.is_some() {
                        row_opt = refreshed;
                    }
                }
            }
        }
    }

    let Some(row) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Character Armory profile not found." })),
        )
            .into_response();
    };

    let char_flavor = row.3;
    let mut equipment: Vec<ArmoryEquippedItem> =
        serde_json::from_str(&row.19).unwrap_or_default();
    {
        let codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        hydrate_equipment_from_codex(&codex, &char_flavor, &mut equipment);
    }
    let avg_ilvl = if row.16 > 0 {
        row.16
    } else {
        compute_average_ilvl(&equipment)
    };
    let talents: ArmoryTalentsPayload = serde_json::from_str(&row.20).unwrap_or_default();
    let stats: ArmoryStatsPayload = serde_json::from_str(&row.21).unwrap_or_default();
    let professions: Vec<ArmoryProfession> = serde_json::from_str(&row.22).unwrap_or_default();
    let reputations: Vec<ArmoryReputation> = serde_json::from_str(&row.25).unwrap_or_default();
    let pvp: ArmoryPvpSummary = serde_json::from_str(&row.26).unwrap_or_default();

    let detail = ArmoryCharacterDetail {
        id: row.0,
        is_owner: viewer_id == Some(row.1),
        owner_name: strip_battletag_discriminator(&row.2),
        flavor: char_flavor,
        region: row.4,
        realm: row.5,
        realm_slug: row.6,
        name: row.7,
        level: row.8,
        race: row.9,
        class_name: row.10,
        faction: row.11,
        guild_name: row.12,
        title: row.13,
        spec_name: row.14,
        talent_summary: row.15,
        avg_item_level: avg_ilvl,
        avatar_url: row.17,
        render_url: row.18,
        equipment,
        talents,
        stats,
        professions,
        reputations,
        pvp,
        source: row.23,
        synced_at: row.24,
    };

    (StatusCode::OK, Json(detail)).into_response()
}

#[derive(Debug, Deserialize)]
pub struct CraftersQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub profession: String,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub faction: String,
    #[serde(default = "default_crafters_limit")]
    pub limit: i64,
}

fn default_crafters_limit() -> i64 {
    60
}

pub async fn list_crafters(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CraftersQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let search = q.q.trim().to_lowercase();
    let prof = q.profession.trim().to_lowercase();
    let realm = q.realm.trim().to_lowercase();
    let faction = q.faction.trim().to_lowercase();
    let limit = q.limit.clamp(1, 200);

    let pattern = format!("%{search}%");
    let rows_res: Result<Vec<CrafterDirectoryEntry>, String> = {
        let db = state.db.lock().expect("db mutex poisoned");
        db.prepare(
            "SELECT char_name, realm, realm_slug, faction, profession, skill_level,
                    recipe_name, item_id, updated_at, flavor
             FROM crafter_recipes
             WHERE flavor = ?1
               AND (?2 = '' OR recipe_name_lower LIKE ?3 OR char_name_lower LIKE ?3)
               AND (?4 = '' OR LOWER(profession) = ?4)
               AND (?5 = '' OR LOWER(realm) = ?5 OR realm_slug = ?5)
               AND (?6 = '' OR LOWER(faction) = ?6)
             ORDER BY skill_level DESC, updated_at DESC
             LIMIT ?7",
        )
        .map_err(|e| e.to_string())
        .and_then(|mut stmt| {
            let iter = stmt
                .query_map(
                    params![flavor, search, pattern, prof, realm, faction, limit],
                    |r| {
                        Ok(CrafterDirectoryEntry {
                            char_name: r.get(0)?,
                            realm: r.get(1)?,
                            realm_slug: r.get(2)?,
                            faction: r.get(3)?,
                            profession: r.get(4)?,
                            skill_level: r.get(5)?,
                            recipe_name: r.get(6)?,
                            item_id: r.get(7)?,
                            updated_at: r.get(8)?,
                            flavor: r.get(9)?,
                        })
                    },
                )
                .map_err(|e| e.to_string())?;
            Ok(iter.filter_map(Result::ok).collect())
        })
    };

    let rows = match rows_res {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=60, stale-while-revalidate=180")],
        Json(serde_json::json!({
            "flavor": flavor,
            "crafters": rows,
        })),
    )
        .into_response()
}

// ============================================================================
// HTTP Handlers: Standalone Gear & Talent Planner Builds (Public Shareable URLs)
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveArmoryBuildRequest {
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default = "default_forever")]
    pub flavor: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub class_name: String,
    #[serde(default)]
    pub race: String,
    #[serde(default)]
    pub faction: String,
    #[serde(default = "default_level_60")]
    pub level: i64,
    #[serde(default)]
    pub equipment: Vec<ArmoryEquippedItem>,
    #[serde(default)]
    pub talents: ArmoryTalentsPayload,
    #[serde(default)]
    pub stats: ArmoryStatsPayload,
}

fn default_level_60() -> i64 {
    60
}

pub async fn save_armory_build(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SaveArmoryBuildRequest>,
) -> impl IntoResponse {
    let title: String = req.title.trim().chars().take(90).collect();
    let class_name: String = req.class_name.trim().chars().take(32).collect();
    if title.is_empty() || class_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Build title and class are required." })),
        )
            .into_response();
    }
    let flavor = sanitize_part(&req.flavor, 24);
    let notes: String = req.notes.trim().chars().take(1200).collect();
    let race: String = req.race.trim().chars().take(32).collect();
    let faction: String = req.faction.trim().chars().take(24).collect();
    let level = req.level.clamp(1, 100);
    let now = now_secs() as i64;

    let mut equipment: Vec<ArmoryEquippedItem> = req
        .equipment
        .into_iter()
        .filter(|e| (1..=19).contains(&e.slot) && e.item_id > 0)
        .collect();
    equipment.sort_by_key(|e| e.slot);
    equipment.dedup_by_key(|e| e.slot);

    {
        let codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        hydrate_equipment_from_codex(&codex, &flavor, &mut equipment);
    }

    let avg_ilvl = compute_average_ilvl(&equipment);
    let mut clean_talents = req.talents;
    if clean_talents.point_order.len() > 80 {
        clean_talents.point_order.truncate(80);
    }
    if clean_talents.legacy_order.len() > 16 {
        clean_talents.legacy_order.truncate(16);
    }
    if !clean_talents.legacy_trees.is_empty() {
        let mut rem_legacy: i64 = 16;
        for lt in &mut clean_talents.legacy_trees {
            let mut clamped_ranks = HashMap::new();
            let mut tree_sum = 0i64;
            let mut keys: Vec<String> = lt.ranks.keys().cloned().collect();
            keys.sort();
            for k in keys {
                let v = (*lt.ranks.get(&k).unwrap_or(&0)).clamp(0, 5);
                let take = v.min(rem_legacy.max(0));
                if take > 0 {
                    clamped_ranks.insert(k, take);
                    tree_sum += take;
                    rem_legacy -= take;
                }
            }
            lt.ranks = clamped_ranks;
            lt.points = tree_sum;
        }
        let leg_total: i64 = clean_talents.legacy_trees.iter().map(|t| t.points).sum();
        if leg_total > 0 {
            clean_talents.legacy_summary = clean_talents
                .legacy_trees
                .iter()
                .map(|t| t.points.to_string())
                .collect::<Vec<_>>()
                .join(" / ");
        } else {
            clean_talents.legacy_summary.clear();
        }
    }
    let (spec_name, talent_summary) = summarize_talents(&clean_talents);
    let eq_json = serde_json::to_string(&equipment).unwrap_or_else(|_| "[]".into());
    let tal_json = serde_json::to_string(&clean_talents).unwrap_or_else(|_| "{}".into());
    let st_json = serde_json::to_string(&req.stats).unwrap_or_else(|_| "{}".into());

    let db = state.db.lock().expect("db mutex poisoned");
    let authed = packs_auth::authenticate_headers(&db, &headers);
    let author_user_id = authed.as_ref().map(|u| u.id);
    let author_name = authed
        .as_ref()
        .map(|u| strip_battletag_discriminator(&u.battletag))
        .unwrap_or_else(|| "Community Theorycrafter".to_string());

    // Update existing build in-place ONLY when caller owns it
    if let Some(existing_code) = req
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 24)
    {
        if let Some(uid) = author_user_id {
            let existing_owner: Option<(Option<i64>, i64, i64)> = db
                .query_row(
                    "SELECT author_user_id, views, created_at FROM armory_builds WHERE code = ?1",
                    params![existing_code],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .unwrap_or(None);
            if let Some((Some(owner_id), views, created_at)) = existing_owner {
                if owner_id == uid {
                    let _ = db.execute(
                        "UPDATE armory_builds SET
                            flavor = ?1, title = ?2, notes = ?3, class_name = ?4,
                            race = ?5, faction = ?6, level = ?7, spec_name = ?8,
                            talent_summary = ?9, avg_item_level = ?10, equipment_json = ?11,
                            talents_json = ?12, stats_json = ?13, updated_at = ?14
                         WHERE code = ?15",
                        params![
                            flavor,
                            title,
                            notes,
                            class_name,
                            race,
                            faction,
                            level,
                            spec_name,
                            talent_summary,
                            avg_ilvl,
                            eq_json,
                            tal_json,
                            st_json,
                            now,
                            existing_code
                        ],
                    );
                    return (
                        StatusCode::OK,
                        Json(ArmoryBuildDetail {
                            code: existing_code.to_string(),
                            flavor,
                            title,
                            notes,
                            class_name,
                            race,
                            faction,
                            level,
                            spec_name,
                            talent_summary,
                            avg_item_level: avg_ilvl,
                            author_name,
                            is_owner: true,
                            views,
                            created_at,
                            updated_at: now,
                            equipment,
                            talents: clean_talents,
                            stats: req.stats,
                        }),
                    )
                        .into_response();
                }
            }
        }
    }

    let mut code = generate_share_code();
    for _ in 0..5 {
        if !crate::db::armory_repo::build_code_exists(&db, &code) {
            break;
        }
        code = generate_share_code();
    }

    if let Err(e) = db.execute(
        "INSERT INTO armory_builds (
            code, author_user_id, author_name, flavor, title, notes, class_name,
            race, faction, level, spec_name, talent_summary, avg_item_level,
            equipment_json, talents_json, stats_json, views, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0, ?17, ?17)",
        params![
            code,
            author_user_id,
            author_name,
            flavor,
            title,
            notes,
            class_name,
            race,
            faction,
            level,
            spec_name,
            talent_summary,
            avg_ilvl,
            eq_json,
            tal_json,
            st_json,
            now
        ],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving build: {}", e) })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(ArmoryBuildDetail {
            code,
            flavor,
            title,
            notes,
            class_name,
            race,
            faction,
            level,
            spec_name,
            talent_summary,
            avg_item_level: avg_ilvl,
            author_name,
            is_owner: author_user_id.is_some(),
            views: 0,
            created_at: now,
            updated_at: now,
            equipment,
            talents: clean_talents,
            stats: req.stats,
        }),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListArmoryBuildsQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default, rename = "class")]
    pub class_filter: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn list_armory_builds(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListArmoryBuildsQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&query.flavor, 24);
    let all_flavors = flavor.is_empty() || flavor == "all";
    let cls_lower = query.class_filter.trim().to_lowercase();
    let q_like = format!("%{}%", query.q.trim().to_lowercase());
    let lim = query.limit.unwrap_or(24).clamp(1, 80) as i64;

    let db = state.db.lock().expect("db mutex poisoned");
    let viewer = packs_auth::authenticate_headers(&db, &headers);
    let only_mine = query.scope.eq_ignore_ascii_case("mine");
    if only_mine && viewer.is_none() {
        return Json(serde_json::json!({ "builds": Vec::<ArmoryBuildSummary>::new() }));
    }
    let filter_uid = if only_mine {
        viewer.map(|u| u.id).unwrap_or(-1)
    } else {
        -1
    };

    let builds: Vec<ArmoryBuildSummary> = db
        .prepare(
            "SELECT code, flavor, title, notes, class_name, race, faction, level,
                    spec_name, talent_summary, avg_item_level, equipment_json,
                    author_name, views, created_at, updated_at
             FROM armory_builds
             WHERE (?1 = 1 OR flavor = ?2)
               AND (?3 = '' OR LOWER(class_name) = ?3)
               AND (?4 = '%%' OR LOWER(title) LIKE ?4 OR LOWER(spec_name) LIKE ?4 OR LOWER(author_name) LIKE ?4)
               AND (?5 = -1 OR author_user_id = ?5)
             ORDER BY updated_at DESC, views DESC
             LIMIT ?6",
        )
        .ok()
        .and_then(|mut st| {
            st.query_map(
                params![all_flavors as i64, flavor, cls_lower, q_like, filter_uid, lim],
                |r| {
                    let eq_json: String = r.get(11)?;
                    let eq_cnt = serde_json::from_str::<Vec<Value>>(&eq_json)
                        .map(|v| v.len())
                        .unwrap_or(0);
                    Ok(ArmoryBuildSummary {
                        code: r.get(0)?,
                        flavor: r.get(1)?,
                        title: r.get(2)?,
                        notes: r.get(3)?,
                        class_name: r.get(4)?,
                        race: r.get(5)?,
                        faction: r.get(6)?,
                        level: r.get(7)?,
                        spec_name: r.get(8)?,
                        talent_summary: r.get(9)?,
                        avg_item_level: r.get(10)?,
                        equipped_count: eq_cnt,
                        author_name: strip_battletag_discriminator(&r.get::<_, String>(12)?),
                        views: r.get(13)?,
                        created_at: r.get(14)?,
                        updated_at: r.get(15)?,
                    })
                },
            )
            .ok()
            .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    Json(serde_json::json!({ "builds": builds }))
}

pub async fn get_public_armory_build(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let clean_code = code.trim();
    if clean_code.is_empty() || clean_code.len() > 24 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid build code." })),
        )
            .into_response();
    }

    let (viewer_id, row_opt) = {
        let db = state.db.lock().expect("db mutex poisoned");
        let viewer = packs_auth::authenticate_headers(&db, &headers).map(|u| u.id);
        let _ = db.execute(
            "UPDATE armory_builds SET views = views + 1 WHERE code = ?1",
            params![clean_code],
        );
        let row = db
            .query_row(
                "SELECT code, author_user_id, author_name, flavor, title, notes, class_name,
                        race, faction, level, spec_name, talent_summary, avg_item_level,
                        equipment_json, talents_json, stats_json, views, created_at, updated_at
                 FROM armory_builds WHERE code = ?1",
                params![clean_code],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<i64>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, i64>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, i64>(12)?,
                        r.get::<_, String>(13)?,
                        r.get::<_, String>(14)?,
                        r.get::<_, String>(15)?,
                        r.get::<_, i64>(16)?,
                        r.get::<_, i64>(17)?,
                        r.get::<_, i64>(18)?,
                    ))
                },
            )
            .optional()
            .unwrap_or(None);
        (viewer, row)
    };

    let Some(row) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Armory planner build not found." })),
        )
            .into_response();
    };

    let flavor = row.3;
    let mut equipment: Vec<ArmoryEquippedItem> =
        serde_json::from_str(&row.13).unwrap_or_default();
    {
        let codex = state.codex_db.lock().expect("codex_db mutex poisoned");
        hydrate_equipment_from_codex(&codex, &flavor, &mut equipment);
    }
    let avg_ilvl = if row.12 > 0 {
        row.12
    } else {
        compute_average_ilvl(&equipment)
    };
    let talents: ArmoryTalentsPayload = serde_json::from_str(&row.14).unwrap_or_default();
    let stats: ArmoryStatsPayload = serde_json::from_str(&row.15).unwrap_or_default();

    (
        StatusCode::OK,
        Json(ArmoryBuildDetail {
            code: row.0,
            is_owner: viewer_id.is_some() && viewer_id == row.1,
            author_name: strip_battletag_discriminator(&row.2),
            flavor,
            title: row.4,
            notes: row.5,
            class_name: row.6,
            race: row.7,
            faction: row.8,
            level: row.9,
            spec_name: row.10,
            talent_summary: row.11,
            avg_item_level: avg_ilvl,
            equipment,
            talents,
            stats,
            views: row.16,
            created_at: row.17,
            updated_at: row.18,
        }),
    )
        .into_response()
}

pub async fn delete_armory_build(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(code): AxumPath<String>,
) -> impl IntoResponse {
    let db = state.db.lock().expect("db mutex poisoned");
    let Some(authed) = packs_auth::authenticate_headers(&db, &headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net first." })),
        )
            .into_response();
    };
    let deleted = crate::db::armory_repo::delete_build_for_author(&db, code.trim(), authed.id)
        .unwrap_or(0);
    if deleted == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Build not found or not owned by your account." })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn armory_character_sync_hydrates_codex_gear_strips_battletag_and_computes_ilvl() {
        let db = Connection::open_in_memory().unwrap();
        init_armory_tables(&db).unwrap();

        let mut codex = Connection::open_in_memory().unwrap();
        codex_db::init_codex_tables(&mut codex).unwrap();
        let batch = codex_db::CodexIngestPayload {
            flavor: "forever".to_string(),
            items: vec![codex_db::CodexIngestItem {
                id: 19019,
                name: "Thunderfury, Blessed Blade of the Windseeker".to_string(),
                quality: Some(5),
                ilvl: Some(80),
                rlvl: Some(60),
                equip_loc: Some("INVTYPE_WEAPON".to_string()),
                icon: Some("inv_sword_39".to_string()),
                tooltip_lines: vec!["+5 Agility".to_string(), "+8 Stamina".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        };
        codex_db::ingest_codex_payload(&mut codex, &batch, "Kaizoku#11304", "", 1000).unwrap();

        let ch = IncomingSyncCharacter {
            name: "Kaizoku".to_string(),
            realm: "PvP-Horde".to_string(),
            region: Some("us".to_string()),
            level: Some(60),
            race: Some("Orc".to_string()),
            class_name: Some("Shaman".to_string()),
            faction: Some("Horde".to_string()),
            guild_name: Some("Warchiefs Vanguard".to_string()),
            title: Some("High Warlord".to_string()),
            avatar_url: None,
            render_url: None,
            fallback_avg_ilvl: None,
            equipment: vec![ArmoryEquippedItem {
                slot: 16,
                item_id: 19019,
                enchant_text: "Crusader".to_string(),
                ..Default::default()
            }],
            talents: ArmoryTalentsPayload {
                spec_name: String::new(),
                summary: String::new(),
                trees: vec![
                    ArmoryTalentTreeAllocation {
                        name: "Elemental".to_string(),
                        points: 31,
                        icon: String::new(),
                        ranks: HashMap::from([("0:1".to_string(), 5)]),
                    },
                    ArmoryTalentTreeAllocation {
                        name: "Enhancement".to_string(),
                        points: 0,
                        icon: String::new(),
                        ranks: HashMap::new(),
                    },
                    ArmoryTalentTreeAllocation {
                        name: "Restoration".to_string(),
                        points: 20,
                        icon: String::new(),
                        ranks: HashMap::new(),
                    },
                ],
                ..Default::default()
            },
            stats: ArmoryStatsPayload {
                health: 4520,
                power: 5180,
                power_type: "Mana".to_string(),
                intellect: 312,
                stamina: 268,
                ..Default::default()
            },
            professions: vec![ArmoryProfession {
                name: "Engineering".to_string(),
                rank: 300,
                max_rank: 300,
            }],
            reputations: Vec::new(),
            pvp: ArmoryPvpSummary::default(),
            recipes: HashMap::new(),
        };

        assert!(upsert_armory_character(
            &db,
            Some(&codex),
            42,
            "Kaizoku#11304",
            "forever",
            "companion",
            &ch,
            2000
        )
        .unwrap());

        let (slug, owner_bt, spec, summary, ilvl, eq_json): (
            String,
            String,
            String,
            String,
            i64,
            String,
        ) = db
            .query_row(
                "SELECT realm_slug, owner_battletag, spec_name, talent_summary, avg_item_level, equipment_json
                 FROM armory_characters WHERE owner_user_id = 42",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(slug, "pvp-horde");
        assert_eq!(strip_battletag_discriminator(&owner_bt), "Kaizoku");
        assert_eq!(spec, "Elemental");
        assert_eq!(summary, "31 / 0 / 20");
        assert_eq!(ilvl, 80);
        let eq: Vec<ArmoryEquippedItem> = serde_json::from_str(&eq_json).unwrap();
        assert_eq!(eq[0].name, "Thunderfury, Blessed Blade of the Windseeker");
        assert_eq!(eq[0].icon, "inv_sword_39");
        assert_eq!(eq[0].enchant_text, "Crusader");

        // Verify slot-filtered Codex item search returns slot 16 weapons with tooltipLines & equipLoc
        let slot16 = codex_db::query_codex_search_with_slot(
            &codex, "forever", "", "item", "", Some(16), 20,
        );
        assert_eq!(slot16.len(), 1);
        assert_eq!(slot16[0].id, 19019);
        assert_eq!(slot16[0].equip_loc, "INVTYPE_WEAPON");
        assert!(!slot16[0].tooltip_lines.is_empty());

        let slot1_head = codex_db::query_codex_search_with_slot(
            &codex, "forever", "", "item", "", Some(1), 20,
        );
        assert!(slot1_head.is_empty(), "Weapon must not appear in Head slot picker");

        // Verify standalone planner build persistence & share code generation
        let code = generate_share_code();
        assert_eq!(code.len(), 8);
        db.execute(
            "INSERT INTO armory_builds (
                code, author_user_id, author_name, flavor, title, notes, class_name,
                race, faction, level, spec_name, talent_summary, avg_item_level,
                equipment_json, talents_json, stats_json, views, created_at, updated_at
             ) VALUES (?1, NULL, 'Community Theorycrafter', 'forever', 'Phase 3 Fury BiS', 'Hit cap 6%', 'Warrior', 'Orc', 'Horde', 60, 'Fury', '17 / 34 / 0', 80, ?2, '{}', '{}', 0, 2000, 2000)",
            params![code, eq_json],
        )
        .unwrap();
        let stored_title: String = db
            .query_row(
                "SELECT title FROM armory_builds WHERE code = ?1",
                params![code],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_title, "Phase 3 Fury BiS");

        // Verify Forever 16-pt Legacy Trees & Leveling Click Order round-trip serialization
        let forever_talents = ArmoryTalentsPayload {
            spec_name: "Fury".to_string(),
            summary: "17 / 34 / 0".to_string(),
            trees: Vec::new(),
            point_order: vec![
                ArmoryTalentOrderStep {
                    tree_idx: 0,
                    key: "0:1".to_string(),
                },
                ArmoryTalentOrderStep {
                    tree_idx: 0,
                    key: "0:1".to_string(),
                },
            ],
            legacy_summary: "5 / 6 / 5".to_string(),
            legacy_trees: vec![
                ArmoryTalentTreeAllocation {
                    name: "Professions".to_string(),
                    points: 5,
                    icon: "trade_engineering".to_string(),
                    ranks: HashMap::from([("0:2".to_string(), 5)]),
                },
                ArmoryTalentTreeAllocation {
                    name: "Adventure".to_string(),
                    points: 6,
                    icon: "inv_misc_map_01".to_string(),
                    ranks: HashMap::from([("0:0".to_string(), 5), ("1:0".to_string(), 1)]),
                },
                ArmoryTalentTreeAllocation {
                    name: "Resourcefulness".to_string(),
                    points: 5,
                    icon: "inv_misc_coin_01".to_string(),
                    ranks: HashMap::from([("0:2".to_string(), 5)]),
                },
            ],
            legacy_order: vec![ArmoryTalentOrderStep {
                tree_idx: 1,
                key: "0:0".to_string(),
            }],
        };
        let encoded_ft = serde_json::to_string(&forever_talents).unwrap();
        let decoded_ft: ArmoryTalentsPayload = serde_json::from_str(&encoded_ft).unwrap();
        assert_eq!(decoded_ft.point_order.len(), 2);
        assert_eq!(decoded_ft.legacy_summary, "5 / 6 / 5");
        assert_eq!(
            decoded_ft.legacy_trees.iter().map(|t| t.points).sum::<i64>(),
            16
        );
        assert_eq!(decoded_ft.legacy_order.len(), 1);
    }

    #[test]
    fn bnet_forever_realmless_surname_and_ruleset_character_parsing() {
        // 1. Account list payload (`GET /profile/user/wow?namespace=profile-forever-us`)
        //    covering both nested `character` + `ruleset` + `protected_character` and flat entries
        let acct_json = serde_json::json!({
            "wow_accounts": [
                {
                    "id": 1,
                    "characters": [
                        {
                            "character": {
                                "name": "Sylendra",
                                "surname": "Eulenfeld",
                                "id": 987654,
                                "href": "https://us.api.blizzard.com/profile/wow/character/sylendra-eulenfeld?namespace=profile-forever-us"
                            },
                            "protected_character": {
                                "href": "https://us.api.blizzard.com/profile/user/wow/protected-character/1-987654?namespace=profile-forever-us"
                            },
                            "ruleset": {
                                "name": "PvP",
                                "type": "PVP"
                            }
                        },
                        {
                            "name": "Arthas",
                            "surname": "Menethil",
                            "level": 58
                        }
                    ]
                }
            ]
        });

        let parsed = parse_bnet_account_characters(
            "https://us.api.blizzard.com",
            "us",
            "profile-forever-us",
            "forever",
            &acct_json,
        );
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "Sylendra Eulenfeld");
        assert_eq!(parsed[0].char_slug, "sylendra-eulenfeld");
        assert_eq!(parsed[0].realm_name, "PvP");
        assert_eq!(parsed[0].realm_slug, "pvp");
        assert_eq!(
            parsed[0].char_href,
            "https://us.api.blizzard.com/profile/wow/character/sylendra-eulenfeld"
        );
        assert!(!parsed[0].protected_href.is_empty());

        assert_eq!(parsed[1].name, "Arthas Menethil");
        assert_eq!(parsed[1].char_slug, "arthas-menethil");
        assert_eq!(parsed[1].realm_name, "WoW Forever");
        assert_eq!(parsed[1].realm_slug, "wow-forever");

        // 2. Character summary payload (`GET /profile/wow/character/sylendra-eulenfeld?namespace=profile-forever-us`)
        let summary_json = serde_json::json!({
            "name": "Sylendra",
            "surname": "Eulenfeld",
            "level": 60,
            "ruleset": { "name": "PvP", "id": 1 },
            "faction": { "type": "ALLIANCE", "name": "Alliance" },
            "race": { "name": "Night Elf", "id": 4 },
            "character_class": { "name": "Druid", "id": 11 },
            "active_spec": { "name": "Restoration", "id": 1 },
            "equipped_item_level": 78
        });

        let mut incoming = IncomingSyncCharacter {
            name: parsed[0].name.clone(),
            realm: "WoW Forever".to_string(),
            region: Some("us".to_string()),
            level: Some(1),
            race: Some(String::new()),
            class_name: Some(String::new()),
            faction: Some(String::new()),
            guild_name: None,
            title: None,
            avatar_url: None,
            render_url: None,
            fallback_avg_ilvl: None,
            equipment: Vec::new(),
            talents: ArmoryTalentsPayload::default(),
            stats: ArmoryStatsPayload::default(),
            professions: Vec::new(),
            reputations: Vec::new(),
            pvp: ArmoryPvpSummary::default(),
            recipes: HashMap::new(),
        };
        apply_bnet_character_summary_json("forever", &mut incoming, &summary_json);
        assert_eq!(incoming.name, "Sylendra Eulenfeld");
        assert_eq!(incoming.realm, "PvP");
        assert_eq!(incoming.level, Some(60));
        assert_eq!(incoming.race.as_deref(), Some("Night Elf"));
        assert_eq!(incoming.class_name.as_deref(), Some("Druid"));
        assert_eq!(incoming.faction.as_deref(), Some("Alliance"));
        assert_eq!(incoming.talents.spec_name, "Restoration");
        assert_eq!(incoming.fallback_avg_ilvl, Some(78));
    }

    #[test]
    fn parses_bnet_spec_talent_ranks_by_coords_and_name() {
        let spec_json = serde_json::json!({
            "specialization_name": "Fury",
            "spent_points": 8,
            "talents": [
                {
                    "talent": { "id": 100, "name": "Cruelty" },
                    "spell_tooltip": { "spell": { "name": "Cruelty" } },
                    "talent_rank": 5
                },
                {
                    "tier": 1,
                    "column": 2,
                    "talent_rank": 3
                },
                {
                    "talent": { "name": "Zero Rank" },
                    "talent_rank": 0
                }
            ]
        });
        let ranks = parse_bnet_spec_talent_ranks(&spec_json);
        assert_eq!(ranks.get("name:cruelty"), Some(&5));
        assert_eq!(ranks.get("1:2"), Some(&3));
        assert!(!ranks.contains_key("name:zero rank"));
    }

    #[test]
    fn detects_stale_live_armory_threshold_at_30_minutes() {
        let now = 2_000_000i64;
        assert!(!is_live_armory_stale(now - (30 * 60 - 1), now));
        assert!(!is_live_armory_stale(now - 30 * 60, now));
        assert!(is_live_armory_stale(now - (30 * 60 + 1), now));
        assert!(!is_live_armory_stale(now + 100, now));
    }
}
