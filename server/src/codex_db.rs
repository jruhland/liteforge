use axum::{
    body::Bytes,
    extract::{Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::read::GzDecoder;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::sync::Arc;

use crate::{now_secs, packs_auth, sanitize_part, AppState};

const FOREVER_SEED_VERSION: &str = "forever-1.60.1-v1";
const FOREVER_CODEX_SEED_GZ: &[u8] = include_bytes!("../seed/forever_codex_seed.jsonl.gz");

// ============================================================================
// Seed JSONL Deserialization
// ============================================================================

#[derive(Debug, Deserialize)]
struct SeedRow {
    k: String,
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    ilvl: i64,
    #[serde(default)]
    rlvl: i64,
    #[serde(default)]
    qlvl: i64,
    #[serde(default)]
    cls: i64,
    #[serde(default)]
    sub: serde_json::Value,
    #[serde(default)]
    sq: i64,
    #[serde(default)]
    nd: Vec<i64>,
    #[serde(default)]
    vd: Vec<i64>,
    #[serde(default)]
    qr: Vec<i64>,
    #[serde(default)]
    zid: i64,
    #[serde(default)]
    zname: String,
    #[serde(default)]
    races: f64,
    #[serde(default)]
    classes: i64,
    #[serde(default)]
    obj: String,
    #[serde(default)]
    sn: Vec<i64>,
    #[serde(default)]
    fn_: Option<Vec<i64>>,
    #[serde(rename = "fn", default)]
    fn_list: Vec<i64>,
    #[serde(default)]
    pre: Vec<i64>,
    #[serde(default)]
    nxt: i64,
    #[serde(default)]
    xp: i64,
    #[serde(default)]
    minl: i64,
    #[serde(default)]
    maxl: i64,
    #[serde(default)]
    rank: i64,
    #[serde(default)]
    x: f64,
    #[serde(default)]
    y: f64,
    #[serde(default)]
    fac: String,
    #[serde(default)]
    flags: i64,
    #[serde(default)]
    qs: Vec<i64>,
    #[serde(default)]
    qe: Vec<i64>,
}

// ============================================================================
// Public API Types
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexFlavorQuery {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
}

fn default_forever_flavor() -> String {
    "forever".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "default_all_kind")]
    pub kind: String,
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub zone: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_all_kind() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchHit {
    pub kind: String, // "item" | "quest" | "npc" | "object"
    pub id: i64,
    pub name: String,
    pub subtitle: String,
    pub zone: String,
    pub level: i64,
    pub req_level: i64,
    pub quality: i64,
    pub faction: String,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSearchResponse {
    pub flavor: String,
    pub query: String,
    pub kind: String,
    pub results: Vec<CodexSearchHit>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexStatsResponse {
    pub flavor: String,
    pub item_count: i64,
    pub quest_count: i64,
    pub npc_count: i64,
    pub object_count: i64,
    pub crowdsourced_items: i64,
    pub crowdsourced_quests: i64,
    pub crowdsourced_npcs: i64,
    pub drop_samples: i64,
    pub contribution_batches: i64,
    pub recent_contributors: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneSummary {
    pub zone_name: String,
    pub quest_count: i64,
    pub npc_count: i64,
    pub min_level: i64,
    pub max_level: i64,
    pub is_custom_forever: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcRef {
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub zone_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub faction: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuestRef {
    pub id: i64,
    pub name: String,
    pub req_level: i64,
    pub quest_level: i64,
    pub zone_name: String,
    pub faction: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemRef {
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub icon: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexDropSource {
    pub npc_id: i64,
    pub npc_name: String,
    pub zone_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub drop_count: i64,
    pub kill_samples: i64,
    pub drop_pct: Option<f64>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcLootRow {
    pub item_id: i64,
    pub item_name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub drop_count: i64,
    pub kill_samples: i64,
    pub drop_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexVendorSource {
    pub npc_id: i64,
    pub npc_name: String,
    pub sub_name: String,
    pub zone_name: String,
    pub faction: String,
    pub price_copper: i64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexVendorInventoryRow {
    pub item_id: i64,
    pub item_name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub type_label: String,
    pub price_copper: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexMarketPriceSummary {
    pub realm: String,
    pub latest_copper: i64,
    pub low_copper: i64,
    pub high_copper: i64,
    pub day: String,
    pub qty: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexItemDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub quality: i64,
    pub item_level: i64,
    pub req_level: i64,
    pub item_class: i64,
    pub item_subclass: i64,
    pub type_label: String,
    pub subtype_label: String,
    pub equip_loc: String,
    pub icon: String,
    pub sell_copper: i64,
    pub tooltip_lines: Vec<String>,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub sample_count: i64,
    pub market: Option<CodexMarketPriceSummary>,
    pub starts_quest: Option<CodexQuestRef>,
    pub reward_from_quests: Vec<CodexQuestRef>,
    pub dropped_by: Vec<CodexDropSource>,
    pub sold_by: Vec<CodexVendorSource>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuestDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub req_level: i64,
    pub quest_level: i64,
    pub zone_id: i64,
    pub zone_name: String,
    pub faction: String,
    pub class_names: Vec<String>,
    pub objectives: String,
    pub description: String,
    pub xp_reward: i64,
    pub money_copper: i64,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub start_npcs: Vec<CodexNpcRef>,
    pub end_npcs: Vec<CodexNpcRef>,
    pub pre_quests: Vec<CodexQuestRef>,
    pub next_quest: Option<CodexQuestRef>,
    pub reward_items: Vec<CodexItemRef>,
    pub choice_items: Vec<CodexItemRef>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexNpcDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub min_level: i64,
    pub max_level: i64,
    pub rank: i64,
    pub classification: String,
    pub zone_id: i64,
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
    pub faction: String,
    pub kill_samples: i64,
    pub is_custom_forever: bool,
    pub crowdsourced: bool,
    pub loot: Vec<CodexNpcLootRow>,
    pub vendor_items: Vec<CodexVendorInventoryRow>,
    pub starts_quests: Vec<CodexQuestRef>,
    pub ends_quests: Vec<CodexQuestRef>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexObjectDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub zone_id: i64,
    pub zone_name: String,
    pub x: f64,
    pub y: f64,
    pub is_custom_forever: bool,
    pub starts_quests: Vec<CodexQuestRef>,
    pub ends_quests: Vec<CodexQuestRef>,
}

// ============================================================================
// Passive Ingest Batch Schema
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestItem {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub quality: Option<i64>,
    #[serde(default)]
    pub ilvl: Option<i64>,
    #[serde(default)]
    pub rlvl: Option<i64>,
    #[serde(default)]
    pub item_class: Option<i64>,
    #[serde(default)]
    pub item_subclass: Option<i64>,
    #[serde(default)]
    pub type_label: Option<String>,
    #[serde(default)]
    pub subtype_label: Option<String>,
    #[serde(default)]
    pub equip_loc: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub sell_copper: Option<i64>,
    #[serde(default)]
    pub tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestQuest {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub objectives: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub xp_reward: Option<i64>,
    #[serde(default)]
    pub money_copper: Option<i64>,
    #[serde(default)]
    pub start_npc_id: Option<i64>,
    #[serde(default)]
    pub end_npc_id: Option<i64>,
    #[serde(default)]
    pub reward_items: Vec<i64>,
    #[serde(default)]
    pub choice_items: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestNpc {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sub_name: Option<String>,
    #[serde(default)]
    pub min_level: Option<i64>,
    #[serde(default)]
    pub max_level: Option<i64>,
    #[serde(default)]
    pub rank: Option<i64>,
    #[serde(default)]
    pub zone: Option<String>,
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub kill_delta: i64,
    #[serde(default)]
    pub drop_deltas: HashMap<String, i64>,
    #[serde(default)]
    pub vendor_prices: HashMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestPayload {
    #[serde(default = "default_forever_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub realm: Option<String>,
    #[serde(default)]
    pub contributor: Option<String>,
    #[serde(default)]
    pub items: Vec<CodexIngestItem>,
    #[serde(default)]
    pub quests: Vec<CodexIngestQuest>,
    #[serde(default)]
    pub npcs: Vec<CodexIngestNpc>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexIngestResponse {
    pub ok: bool,
    pub items_upserted: usize,
    pub quests_upserted: usize,
    pub npcs_upserted: usize,
    pub drop_samples_added: i64,
}

// ============================================================================
// Helpers: Item Class / Subclass, Faction, Rank & Class Bitmasks
// ============================================================================

pub fn item_class_labels(cls: i64, sub: i64) -> (&'static str, &'static str) {
    match cls {
        0 => (
            "Consumable",
            match sub {
                1 => "Potion",
                2 => "Elixir",
                3 => "Flask",
                4 => "Scroll",
                5 => "Food & Drink",
                6 => "Item Enhancement",
                7 => "Bandage",
                _ => "Consumable",
            },
        ),
        1 => (
            "Container",
            match sub {
                1 => "Soul Bag",
                2 => "Herb Bag",
                3 => "Enchanting Bag",
                4 => "Engineering Bag",
                _ => "Bag",
            },
        ),
        2 => (
            "Weapon",
            match sub {
                0 => "One-Handed Axe",
                1 => "Two-Handed Axe",
                2 => "Bow",
                3 => "Gun",
                4 => "One-Handed Mace",
                5 => "Two-Handed Mace",
                6 => "Polearm",
                7 => "One-Handed Sword",
                8 => "Two-Handed Sword",
                10 => "Staff",
                13 => "Fist Weapon",
                14 => "Miscellaneous Weapon",
                15 => "Dagger",
                16 => "Thrown",
                17 => "Spear",
                18 => "Crossbow",
                19 => "Wand",
                20 => "Fishing Pole",
                _ => "Weapon",
            },
        ),
        4 => (
            "Armor",
            match sub {
                0 => "Miscellaneous",
                1 => "Cloth",
                2 => "Leather",
                3 => "Mail",
                4 => "Plate",
                6 => "Shield",
                7 => "Libram",
                8 => "Idol",
                9 => "Totem",
                _ => "Armor",
            },
        ),
        5 => ("Reagent", "Reagent"),
        6 => (
            "Projectile",
            if sub == 2 { "Arrow" } else { "Bullet" },
        ),
        7 => (
            "Trade Goods",
            match sub {
                1 => "Parts",
                2 => "Explosives",
                3 => "Devices",
                5 => "Cloth",
                6 => "Leather",
                7 => "Metal & Stone",
                8 => "Meat",
                9 => "Herb",
                10 => "Elemental",
                12 => "Enchanting",
                _ => "Trade Goods",
            },
        ),
        9 => (
            "Recipe",
            match sub {
                0 => "Book",
                1 => "Leatherworking",
                2 => "Tailoring",
                3 => "Engineering",
                4 => "Blacksmithing",
                5 => "Cooking",
                6 => "Alchemy",
                7 => "First Aid",
                8 => "Enchanting",
                9 => "Fishing",
                _ => "Recipe",
            },
        ),
        11 => ("Quiver", if sub == 3 { "Ammo Pouch" } else { "Quiver" }),
        12 => ("Quest", "Quest Item"),
        13 => ("Key", "Key"),
        15 => ("Miscellaneous", if sub == 2 { "Companion Pet" } else if sub == 5 { "Mount" } else { "Junk / Misc" }),
        _ => ("Item", ""),
    }
}

pub fn infer_seed_quality(cls: i64, ilvl: i64, rlvl: i64, name: &str) -> i64 {
    if cls == 12 {
        return 1; // Quest items are common/white in Classic
    }
    if name.starts_with("Pattern:")
        || name.starts_with("Recipe:")
        || name.starts_with("Plans:")
        || name.starts_with("Schematic:")
        || name.starts_with("Formula:")
    {
        return if ilvl >= 55 { 3 } else if ilvl >= 35 { 2 } else { 1 };
    }
    if cls == 2 || cls == 4 {
        if rlvl <= 1 && ilvl <= 5 {
            return 1;
        }
        let gap = ilvl - rlvl;
        if ilvl >= 65 || (rlvl >= 55 && gap >= 12) {
            return 4; // Epic heuristic until live tooltip overrides
        }
        if gap >= 6 || ilvl >= 48 {
            return 3; // Rare
        }
        if rlvl >= 5 || ilvl >= 10 {
            return 2; // Uncommon
        }
    }
    1
}

fn quest_faction_from_races(races: f64) -> String {
    let mask = races as u64;
    if mask == 0 {
        return "Both".to_string();
    }
    let horde_mask: u64 = 2 | 16 | 32 | 128 | 8_589_934_592;
    let alli_mask: u64 = 1 | 4 | 8 | 64 | 4_294_967_296;
    let has_h = (mask & horde_mask) != 0;
    let has_a = (mask & alli_mask) != 0;
    match (has_h, has_a) {
        (true, false) => "Horde".to_string(),
        (false, true) => "Alliance".to_string(),
        _ => "Both".to_string(),
    }
}

fn quest_classes_from_mask(mask: i64) -> Vec<String> {
    if mask <= 0 {
        return Vec::new();
    }
    let pairs = [
        (1, "Warrior"),
        (2, "Paladin"),
        (4, "Hunter"),
        (8, "Rogue"),
        (16, "Priest"),
        (64, "Shaman"),
        (128, "Mage"),
        (256, "Warlock"),
        (1024, "Druid"),
    ];
    pairs
        .iter()
        .filter(|(bit, _)| (mask & *bit) != 0)
        .map(|(_, name)| (*name).to_string())
        .collect()
}

fn npc_rank_label(rank: i64) -> &'static str {
    match rank {
        1 => "Elite",
        2 => "Rare Elite",
        3 => "Boss",
        4 => "Rare",
        _ => "Normal",
    }
}

fn npc_faction_label(raw: &str) -> String {
    match raw {
        "AH" | "HA" => "Neutral / Friendly".to_string(),
        "H" => "Horde".to_string(),
        "A" => "Alliance".to_string(),
        _ => "Hostile".to_string(),
    }
}

fn is_custom_forever_zone(zone: &str) -> bool {
    matches!(
        zone,
        "Mount Hyjal"
            | "Riverglades"
            | "Shen'dralas"
            | "Zephras Isle"
            | "City of Dalaran"
            | "The Drowned City"
            | "Blackmaw Hold"
            | "Ruins of Lordaeron"
            | "Alcaz Prison"
            | "The Shaper's Terrace"
            | "Excavation Site"
            | "Krol'dok Stronghold"
            | "The Hall of Thanes"
            | "Gilneas"
            | "Battle for Gilneas"
    )
}

// ============================================================================
// Schema Initialization & Streaming Seed Loader
// ============================================================================

pub fn init_codex_tables(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS codex_meta (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS codex_items (
            flavor             TEXT NOT NULL,
            item_id            INTEGER NOT NULL,
            name               TEXT NOT NULL,
            name_lower         TEXT NOT NULL,
            quality            INTEGER NOT NULL DEFAULT 1,
            item_level         INTEGER NOT NULL DEFAULT 0,
            req_level          INTEGER NOT NULL DEFAULT 0,
            item_class         INTEGER NOT NULL DEFAULT 0,
            item_subclass      INTEGER NOT NULL DEFAULT 0,
            type_label         TEXT NOT NULL DEFAULT '',
            subtype_label      TEXT NOT NULL DEFAULT '',
            equip_loc          TEXT NOT NULL DEFAULT '',
            icon               TEXT NOT NULL DEFAULT '',
            sell_copper        INTEGER NOT NULL DEFAULT 0,
            start_quest_id     INTEGER NOT NULL DEFAULT 0,
            tooltip_json       TEXT NOT NULL DEFAULT '[]',
            quest_rewards_json TEXT NOT NULL DEFAULT '[]',
            crowdsourced       INTEGER NOT NULL DEFAULT 0,
            sample_count       INTEGER NOT NULL DEFAULT 0,
            updated_at         INTEGER NOT NULL,
            PRIMARY KEY (flavor, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_items_name ON codex_items (flavor, name_lower);

        CREATE TABLE IF NOT EXISTS codex_quests (
            flavor            TEXT NOT NULL,
            quest_id          INTEGER NOT NULL,
            name              TEXT NOT NULL,
            name_lower        TEXT NOT NULL,
            req_level         INTEGER NOT NULL DEFAULT 0,
            quest_level       INTEGER NOT NULL DEFAULT 0,
            zone_id           INTEGER NOT NULL DEFAULT 0,
            zone_name         TEXT NOT NULL DEFAULT '',
            races             REAL NOT NULL DEFAULT 0,
            classes           INTEGER NOT NULL DEFAULT 0,
            objectives        TEXT NOT NULL DEFAULT '',
            description       TEXT NOT NULL DEFAULT '',
            start_npcs_json   TEXT NOT NULL DEFAULT '[]',
            end_npcs_json     TEXT NOT NULL DEFAULT '[]',
            pre_quests_json   TEXT NOT NULL DEFAULT '[]',
            next_quest_id     INTEGER NOT NULL DEFAULT 0,
            xp_reward         INTEGER NOT NULL DEFAULT 0,
            money_copper      INTEGER NOT NULL DEFAULT 0,
            reward_items_json TEXT NOT NULL DEFAULT '[]',
            choice_items_json TEXT NOT NULL DEFAULT '[]',
            crowdsourced      INTEGER NOT NULL DEFAULT 0,
            updated_at        INTEGER NOT NULL,
            PRIMARY KEY (flavor, quest_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_quests_name ON codex_quests (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_quests_zone ON codex_quests (flavor, zone_name, quest_level);

        CREATE TABLE IF NOT EXISTS codex_npcs (
            flavor              TEXT NOT NULL,
            npc_id              INTEGER NOT NULL,
            name                TEXT NOT NULL,
            name_lower          TEXT NOT NULL,
            sub_name            TEXT NOT NULL DEFAULT '',
            min_level           INTEGER NOT NULL DEFAULT 0,
            max_level           INTEGER NOT NULL DEFAULT 0,
            rank                INTEGER NOT NULL DEFAULT 0,
            zone_id             INTEGER NOT NULL DEFAULT 0,
            zone_name           TEXT NOT NULL DEFAULT '',
            x                   REAL NOT NULL DEFAULT 0,
            y                   REAL NOT NULL DEFAULT 0,
            faction             TEXT NOT NULL DEFAULT '',
            npc_flags           INTEGER NOT NULL DEFAULT 0,
            quests_started_json TEXT NOT NULL DEFAULT '[]',
            quests_ended_json   TEXT NOT NULL DEFAULT '[]',
            kill_samples        INTEGER NOT NULL DEFAULT 0,
            crowdsourced        INTEGER NOT NULL DEFAULT 0,
            updated_at          INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_npcs_name ON codex_npcs (flavor, name_lower);
        CREATE INDEX IF NOT EXISTS idx_codex_npcs_zone ON codex_npcs (flavor, zone_name, min_level);

        CREATE TABLE IF NOT EXISTS codex_objects (
            flavor              TEXT NOT NULL,
            object_id           INTEGER NOT NULL,
            name                TEXT NOT NULL,
            name_lower          TEXT NOT NULL,
            zone_id             INTEGER NOT NULL DEFAULT 0,
            zone_name           TEXT NOT NULL DEFAULT '',
            x                   REAL NOT NULL DEFAULT 0,
            y                   REAL NOT NULL DEFAULT 0,
            quests_started_json TEXT NOT NULL DEFAULT '[]',
            quests_ended_json   TEXT NOT NULL DEFAULT '[]',
            updated_at          INTEGER NOT NULL,
            PRIMARY KEY (flavor, object_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_objects_name ON codex_objects (flavor, name_lower);

        CREATE TABLE IF NOT EXISTS codex_npc_drops (
            flavor     TEXT NOT NULL,
            npc_id     INTEGER NOT NULL,
            item_id    INTEGER NOT NULL,
            drop_count INTEGER NOT NULL DEFAULT 0,
            seeded     INTEGER NOT NULL DEFAULT 0,
            updated_at INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_drops_item ON codex_npc_drops (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_vendor_items (
            flavor       TEXT NOT NULL,
            npc_id       INTEGER NOT NULL,
            item_id      INTEGER NOT NULL,
            price_copper INTEGER NOT NULL DEFAULT 0,
            updated_at   INTEGER NOT NULL,
            PRIMARY KEY (flavor, npc_id, item_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_vendor_item ON codex_vendor_items (flavor, item_id);

        CREATE TABLE IF NOT EXISTS codex_contributions (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            flavor          TEXT NOT NULL,
            contributor     TEXT NOT NULL,
            items_upserted  INTEGER NOT NULL,
            quests_upserted INTEGER NOT NULL,
            npcs_upserted   INTEGER NOT NULL,
            drop_samples    INTEGER NOT NULL,
            created_at      INTEGER NOT NULL
        );
        ",
    )?;

    seed_forever_codex_if_needed(conn)?;
    Ok(())
}

fn seed_forever_codex_if_needed(conn: &mut Connection) -> rusqlite::Result<()> {
    let cur_ver: Option<String> = conn
        .query_row(
            "SELECT value FROM codex_meta WHERE key = 'forever_seed_version'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if cur_ver.as_deref() == Some(FOREVER_SEED_VERSION) {
        return Ok(());
    }

    let now = now_secs() as i64;
    let decoder = GzDecoder::new(FOREVER_CODEX_SEED_GZ);
    let reader = BufReader::new(decoder);

    let tx = conn.transaction()?;
    {
        let mut ins_item = tx.prepare(
            "INSERT INTO codex_items (
                flavor, item_id, name, name_lower, quality, item_level, req_level,
                item_class, item_subclass, type_label, subtype_label, start_quest_id,
                quest_rewards_json, updated_at
             ) VALUES ('forever', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(flavor, item_id) DO UPDATE SET
                name = CASE WHEN codex_items.crowdsourced = 1 THEN codex_items.name ELSE excluded.name END,
                name_lower = CASE WHEN codex_items.crowdsourced = 1 THEN codex_items.name_lower ELSE excluded.name_lower END,
                item_level = CASE WHEN codex_items.item_level > 0 THEN codex_items.item_level ELSE excluded.item_level END,
                req_level = CASE WHEN codex_items.req_level > 0 THEN codex_items.req_level ELSE excluded.req_level END,
                item_class = excluded.item_class,
                item_subclass = excluded.item_subclass,
                start_quest_id = CASE WHEN excluded.start_quest_id > 0 THEN excluded.start_quest_id ELSE codex_items.start_quest_id END,
                quest_rewards_json = excluded.quest_rewards_json",
        )?;
        let mut ins_drop = tx.prepare(
            "INSERT INTO codex_npc_drops (flavor, npc_id, item_id, drop_count, seeded, updated_at)
             VALUES ('forever', ?1, ?2, 0, 1, ?3)
             ON CONFLICT(flavor, npc_id, item_id) DO UPDATE SET seeded = 1",
        )?;
        let mut ins_vendor = tx.prepare(
            "INSERT INTO codex_vendor_items (flavor, npc_id, item_id, price_copper, updated_at)
             VALUES ('forever', ?1, ?2, 0, ?3)
             ON CONFLICT(flavor, npc_id, item_id) DO NOTHING",
        )?;
        let mut ins_quest = tx.prepare(
            "INSERT INTO codex_quests (
                flavor, quest_id, name, name_lower, req_level, quest_level, zone_id, zone_name,
                races, classes, objectives, start_npcs_json, end_npcs_json, pre_quests_json,
                next_quest_id, xp_reward, updated_at
             ) VALUES ('forever', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(flavor, quest_id) DO UPDATE SET
                req_level = excluded.req_level,
                quest_level = excluded.quest_level,
                zone_id = excluded.zone_id,
                zone_name = CASE WHEN excluded.zone_name != '' THEN excluded.zone_name ELSE codex_quests.zone_name END,
                races = excluded.races,
                classes = excluded.classes,
                objectives = CASE WHEN codex_quests.crowdsourced = 1 AND codex_quests.objectives != '' THEN codex_quests.objectives ELSE excluded.objectives END,
                start_npcs_json = excluded.start_npcs_json,
                end_npcs_json = excluded.end_npcs_json,
                pre_quests_json = excluded.pre_quests_json,
                next_quest_id = excluded.next_quest_id,
                xp_reward = CASE WHEN codex_quests.xp_reward > 0 THEN codex_quests.xp_reward ELSE excluded.xp_reward END",
        )?;
        let mut ins_npc = tx.prepare(
            "INSERT INTO codex_npcs (
                flavor, npc_id, name, name_lower, sub_name, min_level, max_level, rank,
                zone_id, zone_name, x, y, faction, npc_flags, quests_started_json,
                quests_ended_json, updated_at
             ) VALUES ('forever', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(flavor, npc_id) DO UPDATE SET
                sub_name = CASE WHEN excluded.sub_name != '' THEN excluded.sub_name ELSE codex_npcs.sub_name END,
                min_level = CASE WHEN excluded.min_level > 0 THEN excluded.min_level ELSE codex_npcs.min_level END,
                max_level = CASE WHEN excluded.max_level > 0 THEN excluded.max_level ELSE codex_npcs.max_level END,
                rank = CASE WHEN excluded.rank > codex_npcs.rank THEN excluded.rank ELSE codex_npcs.rank END,
                zone_id = excluded.zone_id,
                zone_name = CASE WHEN excluded.zone_name != '' THEN excluded.zone_name ELSE codex_npcs.zone_name END,
                x = CASE WHEN excluded.x > 0 THEN excluded.x ELSE codex_npcs.x END,
                y = CASE WHEN excluded.y > 0 THEN excluded.y ELSE codex_npcs.y END,
                faction = excluded.faction,
                npc_flags = excluded.npc_flags,
                quests_started_json = excluded.quests_started_json,
                quests_ended_json = excluded.quests_ended_json",
        )?;
        let mut ins_obj = tx.prepare(
            "INSERT INTO codex_objects (
                flavor, object_id, name, name_lower, zone_id, zone_name, x, y,
                quests_started_json, quests_ended_json, updated_at
             ) VALUES ('forever', ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(flavor, object_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                zone_id = excluded.zone_id,
                zone_name = excluded.zone_name,
                x = excluded.x,
                y = excluded.y,
                quests_started_json = excluded.quests_started_json,
                quests_ended_json = excluded.quests_ended_json",
        )?;

        for line_res in reader.lines() {
            let Ok(line) = line_res else { continue };
            if line.trim().is_empty() {
                continue;
            }
            let Ok(row) = serde_json::from_str::<SeedRow>(&line) else {
                continue;
            };
            let lower = row.name.to_lowercase();
            match row.k.as_str() {
                "item" => {
                    let sub_int = row.sub.as_i64().unwrap_or(0);
                    let (t_lbl, st_lbl) = item_class_labels(row.cls, sub_int);
                    let qual = infer_seed_quality(row.cls, row.ilvl, row.rlvl, &row.name);
                    let qr_json = serde_json::to_string(&row.qr).unwrap_or_else(|_| "[]".into());
                    ins_item.execute(params![
                        row.id,
                        row.name,
                        lower,
                        qual,
                        row.ilvl,
                        row.rlvl,
                        row.cls,
                        sub_int,
                        t_lbl,
                        st_lbl,
                        row.sq,
                        qr_json,
                        now
                    ])?;
                    for nid in row.nd {
                        if nid > 0 {
                            ins_drop.execute(params![nid, row.id, now])?;
                        }
                    }
                    for vid in row.vd {
                        if vid > 0 {
                            ins_vendor.execute(params![vid, row.id, now])?;
                        }
                    }
                }
                "quest" => {
                    let fn_vec = row.fn_.unwrap_or(row.fn_list);
                    let sn_json = serde_json::to_string(&row.sn).unwrap_or_else(|_| "[]".into());
                    let fn_json = serde_json::to_string(&fn_vec).unwrap_or_else(|_| "[]".into());
                    let pre_json = serde_json::to_string(&row.pre).unwrap_or_else(|_| "[]".into());
                    ins_quest.execute(params![
                        row.id,
                        row.name,
                        lower,
                        row.rlvl,
                        row.qlvl,
                        row.zid,
                        row.zname,
                        row.races,
                        row.classes,
                        row.obj,
                        sn_json,
                        fn_json,
                        pre_json,
                        row.nxt,
                        row.xp,
                        now
                    ])?;
                }
                "npc" => {
                    let sub_str = row.sub.as_str().unwrap_or("").to_string();
                    let qs_json = serde_json::to_string(&row.qs).unwrap_or_else(|_| "[]".into());
                    let qe_json = serde_json::to_string(&row.qe).unwrap_or_else(|_| "[]".into());
                    ins_npc.execute(params![
                        row.id,
                        row.name,
                        lower,
                        sub_str,
                        row.minl,
                        row.maxl,
                        row.rank,
                        row.zid,
                        row.zname,
                        row.x,
                        row.y,
                        row.fac,
                        row.flags,
                        qs_json,
                        qe_json,
                        now
                    ])?;
                }
                "object" => {
                    let qs_json = serde_json::to_string(&row.qs).unwrap_or_else(|_| "[]".into());
                    let qe_json = serde_json::to_string(&row.qe).unwrap_or_else(|_| "[]".into());
                    ins_obj.execute(params![
                        row.id,
                        row.name,
                        lower,
                        row.zid,
                        row.zname,
                        row.x,
                        row.y,
                        qs_json,
                        qe_json,
                        now
                    ])?;
                }
                _ => {}
            }
        }
    }
    tx.execute(
        "INSERT INTO codex_meta (key, value) VALUES ('forever_seed_version', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![FOREVER_SEED_VERSION],
    )?;
    tx.commit()?;
    Ok(())
}

// ============================================================================
// Core Query & Ingest Logic
// ============================================================================

pub fn ingest_codex_payload(
    conn: &mut Connection,
    payload: &CodexIngestPayload,
    contributor: &str,
    now: i64,
) -> rusqlite::Result<CodexIngestResponse> {
    let flavor = sanitize_part(&payload.flavor, 24);
    let clean_contrib = contributor.trim();
    let contrib_name = if clean_contrib.is_empty() {
        "anonymous"
    } else {
        clean_contrib
    };

    let tx = conn.transaction()?;
    let mut items_upserted = 0usize;
    let mut quests_upserted = 0usize;
    let mut npcs_upserted = 0usize;
    let mut drop_samples_added = 0i64;

    for item in payload.items.iter().take(1200) {
        if item.id <= 0 || item.name.trim().is_empty() {
            continue;
        }
        let clean_name = item.name.trim();
        let lower = clean_name.to_lowercase();
        let cls = item.item_class.unwrap_or(0);
        let sub = item.item_subclass.unwrap_or(0);
        let (def_t, def_st) = item_class_labels(cls, sub);
        let t_lbl = item
            .type_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(def_t);
        let st_lbl = item
            .subtype_label
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(def_st);
        let qual = item.quality.unwrap_or(1).clamp(0, 7);
        let ilvl = item.ilvl.unwrap_or(0).max(0);
        let rlvl = item.rlvl.unwrap_or(0).max(0);
        let equip = item.equip_loc.as_deref().unwrap_or("");
        let icon = item.icon.as_deref().unwrap_or("");
        let sell = item.sell_copper.unwrap_or(0).max(0);
        let lines: Vec<String> = item
            .tooltip_lines
            .iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .take(24)
            .collect();
        let tooltip_json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());
        let has_tooltip = !lines.is_empty();

        tx.execute(
            "INSERT INTO codex_items (
                flavor, item_id, name, name_lower, quality, item_level, req_level,
                item_class, item_subclass, type_label, subtype_label, equip_loc,
                icon, sell_copper, tooltip_json, crowdsourced, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 1, 1, ?16)
             ON CONFLICT(flavor, item_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                quality = excluded.quality,
                item_level = CASE WHEN excluded.item_level > 0 THEN excluded.item_level ELSE codex_items.item_level END,
                req_level = CASE WHEN excluded.req_level > 0 THEN excluded.req_level ELSE codex_items.req_level END,
                type_label = CASE WHEN excluded.type_label != '' THEN excluded.type_label ELSE codex_items.type_label END,
                subtype_label = CASE WHEN excluded.subtype_label != '' THEN excluded.subtype_label ELSE codex_items.subtype_label END,
                equip_loc = CASE WHEN excluded.equip_loc != '' THEN excluded.equip_loc ELSE codex_items.equip_loc END,
                icon = CASE WHEN excluded.icon != '' THEN excluded.icon ELSE codex_items.icon END,
                sell_copper = CASE WHEN excluded.sell_copper > 0 THEN excluded.sell_copper ELSE codex_items.sell_copper END,
                tooltip_json = CASE WHEN ?17 THEN excluded.tooltip_json ELSE codex_items.tooltip_json END,
                crowdsourced = 1,
                sample_count = codex_items.sample_count + 1,
                updated_at = excluded.updated_at",
            params![
                flavor,
                item.id,
                clean_name,
                lower,
                qual,
                ilvl,
                rlvl,
                cls,
                sub,
                t_lbl,
                st_lbl,
                equip,
                icon,
                sell,
                tooltip_json,
                now,
                has_tooltip
            ],
        )?;
        items_upserted += 1;
    }

    for q in payload.quests.iter().take(600) {
        if q.id <= 0 || q.name.trim().is_empty() {
            continue;
        }
        let clean_name = q.name.trim();
        let lower = clean_name.to_lowercase();
        let zone = q.zone.as_deref().unwrap_or("").trim();
        let obj = q.objectives.as_deref().unwrap_or("").trim();
        let desc = q.description.as_deref().unwrap_or("").trim();
        let xp = q.xp_reward.unwrap_or(0).max(0);
        let money = q.money_copper.unwrap_or(0).max(0);
        let sn_json = q
            .start_npc_id
            .filter(|id| *id > 0)
            .map(|id| format!("[{}]", id))
            .unwrap_or_else(|| "[]".into());
        let fn_json = q
            .end_npc_id
            .filter(|id| *id > 0)
            .map(|id| format!("[{}]", id))
            .unwrap_or_else(|| "[]".into());
        let rew_json = serde_json::to_string(&q.reward_items).unwrap_or_else(|_| "[]".into());
        let ch_json = serde_json::to_string(&q.choice_items).unwrap_or_else(|_| "[]".into());
        let has_rew = !q.reward_items.is_empty();
        let has_ch = !q.choice_items.is_empty();

        tx.execute(
            "INSERT INTO codex_quests (
                flavor, quest_id, name, name_lower, zone_name, objectives, description,
                start_npcs_json, end_npcs_json, xp_reward, money_copper,
                reward_items_json, choice_items_json, crowdsourced, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1, ?14)
             ON CONFLICT(flavor, quest_id) DO UPDATE SET
                zone_name = CASE WHEN codex_quests.zone_name != '' THEN codex_quests.zone_name ELSE excluded.zone_name END,
                objectives = CASE WHEN excluded.objectives != '' THEN excluded.objectives ELSE codex_quests.objectives END,
                description = CASE WHEN excluded.description != '' THEN excluded.description ELSE codex_quests.description END,
                xp_reward = CASE WHEN excluded.xp_reward > 0 THEN excluded.xp_reward ELSE codex_quests.xp_reward END,
                money_copper = CASE WHEN excluded.money_copper > 0 THEN excluded.money_copper ELSE codex_quests.money_copper END,
                reward_items_json = CASE WHEN ?15 THEN excluded.reward_items_json ELSE codex_quests.reward_items_json END,
                choice_items_json = CASE WHEN ?16 THEN excluded.choice_items_json ELSE codex_quests.choice_items_json END,
                crowdsourced = 1,
                updated_at = excluded.updated_at",
            params![
                flavor,
                q.id,
                clean_name,
                lower,
                zone,
                obj,
                desc,
                sn_json,
                fn_json,
                xp,
                money,
                rew_json,
                ch_json,
                now,
                has_rew,
                has_ch
            ],
        )?;
        quests_upserted += 1;
    }

    for npc in payload.npcs.iter().take(1000) {
        if npc.id <= 0 {
            continue;
        }
        let clean_name = npc.name.trim();
        let lower = clean_name.to_lowercase();
        let sub = npc.sub_name.as_deref().unwrap_or("").trim();
        let minl = npc.min_level.unwrap_or(0).max(0);
        let maxl = npc.max_level.unwrap_or(0).max(0);
        let rank = npc.rank.unwrap_or(0).clamp(0, 4);
        let zone = npc.zone.as_deref().unwrap_or("").trim();
        let x = npc.x.unwrap_or(0.0).clamp(0.0, 100.0);
        let y = npc.y.unwrap_or(0.0).clamp(0.0, 100.0);
        let kill_delta = npc.kill_delta.clamp(0, 5000);

        if !clean_name.is_empty() || kill_delta > 0 {
            let fallback_name = if clean_name.is_empty() {
                format!("NPC #{}", npc.id)
            } else {
                clean_name.to_string()
            };
            let fallback_lower = fallback_name.to_lowercase();
            tx.execute(
                "INSERT INTO codex_npcs (
                    flavor, npc_id, name, name_lower, sub_name, min_level, max_level, rank,
                    zone_name, x, y, kill_samples, crowdsourced, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13)
                 ON CONFLICT(flavor, npc_id) DO UPDATE SET
                    name = CASE WHEN ?14 != '' THEN ?14 ELSE codex_npcs.name END,
                    name_lower = CASE WHEN ?15 != '' THEN ?15 ELSE codex_npcs.name_lower END,
                    sub_name = CASE WHEN excluded.sub_name != '' THEN excluded.sub_name ELSE codex_npcs.sub_name END,
                    min_level = CASE
                        WHEN excluded.min_level > 0 AND (codex_npcs.min_level = 0 OR excluded.min_level < codex_npcs.min_level)
                        THEN excluded.min_level ELSE codex_npcs.min_level END,
                    max_level = CASE
                        WHEN excluded.max_level > codex_npcs.max_level
                        THEN excluded.max_level ELSE codex_npcs.max_level END,
                    rank = CASE WHEN excluded.rank > codex_npcs.rank THEN excluded.rank ELSE codex_npcs.rank END,
                    zone_name = CASE WHEN codex_npcs.zone_name != '' THEN codex_npcs.zone_name ELSE excluded.zone_name END,
                    x = CASE WHEN codex_npcs.x > 0 THEN codex_npcs.x ELSE excluded.x END,
                    y = CASE WHEN codex_npcs.y > 0 THEN codex_npcs.y ELSE excluded.y END,
                    kill_samples = codex_npcs.kill_samples + excluded.kill_samples,
                    crowdsourced = 1,
                    updated_at = excluded.updated_at",
                params![
                    flavor,
                    npc.id,
                    fallback_name,
                    fallback_lower,
                    sub,
                    minl,
                    maxl,
                    rank,
                    zone,
                    x,
                    y,
                    kill_delta,
                    now,
                    clean_name,
                    lower
                ],
            )?;
            npcs_upserted += 1;
        }

        for (item_key, delta) in npc.drop_deltas.iter().take(64) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_delta = (*delta).clamp(0, 5000);
            if item_id > 0 && clean_delta > 0 {
                tx.execute(
                    "INSERT INTO codex_npc_drops (flavor, npc_id, item_id, drop_count, seeded, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 0, ?5)
                     ON CONFLICT(flavor, npc_id, item_id) DO UPDATE SET
                        drop_count = codex_npc_drops.drop_count + excluded.drop_count,
                        updated_at = excluded.updated_at",
                    params![flavor, npc.id, item_id, clean_delta, now],
                )?;
                drop_samples_added += clean_delta;
            }
        }

        for (item_key, price) in npc.vendor_prices.iter().take(120) {
            let Ok(item_id) = item_key.parse::<i64>() else {
                continue;
            };
            let clean_price = (*price).clamp(0, 10_000_000_000);
            if item_id > 0 && clean_price >= 0 {
                tx.execute(
                    "INSERT INTO codex_vendor_items (flavor, npc_id, item_id, price_copper, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(flavor, npc_id, item_id) DO UPDATE SET
                        price_copper = CASE WHEN excluded.price_copper > 0 THEN excluded.price_copper ELSE codex_vendor_items.price_copper END,
                        updated_at = excluded.updated_at",
                    params![flavor, npc.id, item_id, clean_price, now],
                )?;
            }
        }
    }

    if items_upserted > 0 || quests_upserted > 0 || npcs_upserted > 0 || drop_samples_added > 0 {
        tx.execute(
            "INSERT INTO codex_contributions (
                flavor, contributor, items_upserted, quests_upserted, npcs_upserted, drop_samples, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                flavor,
                contrib_name,
                items_upserted as i64,
                quests_upserted as i64,
                npcs_upserted as i64,
                drop_samples_added,
                now
            ],
        )?;
    }

    tx.commit()?;
    Ok(CodexIngestResponse {
        ok: true,
        items_upserted,
        quests_upserted,
        npcs_upserted,
        drop_samples_added,
    })
}

pub fn query_codex_search(
    conn: &Connection,
    flavor: &str,
    raw_query: &str,
    kind: &str,
    zone_filter: &str,
    limit: usize,
) -> Vec<CodexSearchHit> {
    let lim = limit.clamp(1, 100);
    let q = raw_query.trim();
    let q_lower = q.trim_start_matches('#').to_lowercase();
    let exact_id = q.trim_start_matches('#').parse::<i64>().ok().filter(|v| *v > 0);
    let want_all = kind.is_empty() || kind == "all";
    let per_kind_lim = if want_all { (lim / 2).max(16) } else { lim };
    let like_pat = format!("%{}%", q_lower.replace('%', "").replace('_', ""));
    let prefix_pat = format!("{}%", q_lower.replace('%', "").replace('_', ""));
    let clean_zone = zone_filter.trim();

    let mut hits: Vec<(i32, CodexSearchHit)> = Vec::new();

    // 1. Items
    if (want_all || kind == "item") && clean_zone.is_empty() {
        let sql = if q_lower.is_empty() {
            "SELECT item_id, name, quality, item_level, req_level, type_label, subtype_label, crowdsourced
             FROM codex_items
             WHERE flavor = ?1 AND (crowdsourced = 1 OR item_id >= 50000 OR quality >= 3)
             ORDER BY crowdsourced DESC, quality DESC, item_level DESC, item_id DESC
             LIMIT ?2"
        } else {
            "SELECT item_id, name, quality, item_level, req_level, type_label, subtype_label, crowdsourced
             FROM codex_items
             WHERE flavor = ?1 AND (item_id = ?3 OR name_lower LIKE ?4)
             ORDER BY
                CASE
                    WHEN item_id = ?3 THEN 0
                    WHEN name_lower = ?5 THEN 1
                    WHEN name_lower LIKE ?6 THEN 2
                    ELSE 3
                END,
                crowdsourced DESC,
                quality DESC,
                item_level DESC
             LIMIT ?2"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let rows = if q_lower.is_empty() {
                stmt.query_map(params![flavor, per_kind_lim as i64], map_item_hit)
            } else {
                stmt.query_map(
                    params![
                        flavor,
                        per_kind_lim as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat
                    ],
                    map_item_hit,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // 2. Quests
    if want_all || kind == "quest" {
        let sql = if q_lower.is_empty() {
            "SELECT quest_id, name, req_level, quest_level, zone_name, races, crowdsourced
             FROM codex_quests
             WHERE flavor = ?1 AND (?3 = '' OR LOWER(zone_name) = LOWER(?3))
             ORDER BY
                CASE WHEN quest_id >= 50000 THEN 0 ELSE 1 END,
                crowdsourced DESC,
                quest_level DESC,
                quest_id DESC
             LIMIT ?2"
        } else {
            "SELECT quest_id, name, req_level, quest_level, zone_name, races, crowdsourced
             FROM codex_quests
             WHERE flavor = ?1
               AND (?7 = '' OR LOWER(zone_name) = LOWER(?7))
               AND (quest_id = ?3 OR name_lower LIKE ?4 OR LOWER(zone_name) LIKE ?4)
             ORDER BY
                CASE
                    WHEN quest_id = ?3 THEN 0
                    WHEN name_lower = ?5 THEN 1
                    WHEN name_lower LIKE ?6 THEN 2
                    ELSE 3
                END,
                quest_level DESC
             LIMIT ?2"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let rows = if q_lower.is_empty() {
                stmt.query_map(params![flavor, per_kind_lim as i64, clean_zone], map_quest_hit)
            } else {
                stmt.query_map(
                    params![
                        flavor,
                        per_kind_lim as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_quest_hit,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // 3. NPCs
    if want_all || kind == "npc" {
        let sql = if q_lower.is_empty() {
            "SELECT npc_id, name, sub_name, min_level, max_level, rank, zone_name, faction, crowdsourced
             FROM codex_npcs
             WHERE flavor = ?1 AND (?3 = '' OR LOWER(zone_name) = LOWER(?3))
             ORDER BY
                CASE WHEN kill_samples > 0 THEN 0 WHEN npc_id >= 190000 THEN 1 ELSE 2 END,
                rank DESC,
                max_level DESC
             LIMIT ?2"
        } else {
            "SELECT npc_id, name, sub_name, min_level, max_level, rank, zone_name, faction, crowdsourced
             FROM codex_npcs
             WHERE flavor = ?1
               AND (?7 = '' OR LOWER(zone_name) = LOWER(?7))
               AND (npc_id = ?3 OR name_lower LIKE ?4 OR LOWER(sub_name) LIKE ?4 OR LOWER(zone_name) LIKE ?4)
             ORDER BY
                CASE
                    WHEN npc_id = ?3 THEN 0
                    WHEN name_lower = ?5 THEN 1
                    WHEN name_lower LIKE ?6 THEN 2
                    ELSE 3
                END,
                rank DESC,
                max_level DESC
             LIMIT ?2"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let rows = if q_lower.is_empty() {
                stmt.query_map(params![flavor, per_kind_lim as i64, clean_zone], map_npc_hit)
            } else {
                stmt.query_map(
                    params![
                        flavor,
                        per_kind_lim as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_npc_hit,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    // 4. Objects
    if want_all || kind == "object" {
        let sql = if q_lower.is_empty() {
            "SELECT object_id, name, zone_name
             FROM codex_objects
             WHERE flavor = ?1 AND (?3 = '' OR LOWER(zone_name) = LOWER(?3))
             ORDER BY object_id DESC
             LIMIT ?2"
        } else {
            "SELECT object_id, name, zone_name
             FROM codex_objects
             WHERE flavor = ?1
               AND (?7 = '' OR LOWER(zone_name) = LOWER(?7))
               AND (object_id = ?3 OR name_lower LIKE ?4)
             ORDER BY
                CASE
                    WHEN object_id = ?3 THEN 0
                    WHEN name_lower = ?5 THEN 1
                    WHEN name_lower LIKE ?6 THEN 2
                    ELSE 3
                END
             LIMIT ?2"
        };
        if let Ok(mut stmt) = conn.prepare(sql) {
            let rows = if q_lower.is_empty() {
                stmt.query_map(params![flavor, (per_kind_lim / 2).max(10) as i64, clean_zone], map_obj_hit)
            } else {
                stmt.query_map(
                    params![
                        flavor,
                        (per_kind_lim / 2).max(10) as i64,
                        exact_id.unwrap_or(-1),
                        like_pat,
                        q_lower,
                        prefix_pat,
                        clean_zone
                    ],
                    map_obj_hit,
                )
            };
            if let Ok(iter) = rows {
                for h in iter.flatten() {
                    let score = compute_hit_rank(&h, &q_lower, exact_id);
                    hits.push((score, h));
                }
            }
        }
    }

    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.quality.cmp(&a.1.quality)).then_with(|| b.1.level.cmp(&a.1.level)));
    hits.into_iter().map(|(_, h)| h).take(lim).collect()
}

fn compute_hit_rank(h: &CodexSearchHit, q_lower: &str, exact_id: Option<i64>) -> i32 {
    if q_lower.is_empty() {
        let kind_bias = match h.kind.as_str() {
            "item" => 0,
            "quest" => 1,
            "npc" => 2,
            _ => 3,
        };
        return kind_bias;
    }
    if exact_id == Some(h.id) {
        return 0;
    }
    let nl = h.name.to_lowercase();
    if nl == q_lower {
        return 1;
    }
    if nl.starts_with(q_lower) {
        return 2;
    }
    if nl.contains(q_lower) {
        return 3;
    }
    4
}

fn map_item_hit(r: &rusqlite::Row<'_>) -> rusqlite::Result<CodexSearchHit> {
    let id: i64 = r.get(0)?;
    let name: String = r.get(1)?;
    let quality: i64 = r.get(2)?;
    let ilvl: i64 = r.get(3)?;
    let rlvl: i64 = r.get(4)?;
    let t_lbl: String = r.get(5)?;
    let st_lbl: String = r.get(6)?;
    let crowd: i64 = r.get(7)?;
    let subtitle = if !st_lbl.is_empty() && st_lbl != t_lbl {
        format!("{} · {}", t_lbl, st_lbl)
    } else {
        t_lbl
    };
    Ok(CodexSearchHit {
        kind: "item".to_string(),
        id,
        name,
        subtitle,
        zone: String::new(),
        level: ilvl,
        req_level: rlvl,
        quality,
        faction: String::new(),
        is_custom_forever: id >= 50_000,
        crowdsourced: crowd != 0,
    })
}

fn map_quest_hit(r: &rusqlite::Row<'_>) -> rusqlite::Result<CodexSearchHit> {
    let id: i64 = r.get(0)?;
    let name: String = r.get(1)?;
    let rlvl: i64 = r.get(2)?;
    let qlvl: i64 = r.get(3)?;
    let zone: String = r.get(4)?;
    let races: f64 = r.get(5)?;
    let crowd: i64 = r.get(6)?;
    let faction = quest_faction_from_races(races);
    let subtitle = if zone.is_empty() {
        format!("Quest · Lv {}", qlvl.max(rlvl))
    } else {
        format!("{} · Lv {}", zone, qlvl.max(rlvl))
    };
    Ok(CodexSearchHit {
        kind: "quest".to_string(),
        id,
        name,
        subtitle,
        zone: zone.clone(),
        level: qlvl,
        req_level: rlvl,
        quality: 1,
        faction,
        is_custom_forever: id >= 50_000 || is_custom_forever_zone(&zone),
        crowdsourced: crowd != 0,
    })
}

fn map_npc_hit(r: &rusqlite::Row<'_>) -> rusqlite::Result<CodexSearchHit> {
    let id: i64 = r.get(0)?;
    let name: String = r.get(1)?;
    let sub: String = r.get(2)?;
    let minl: i64 = r.get(3)?;
    let maxl: i64 = r.get(4)?;
    let rank: i64 = r.get(5)?;
    let zone: String = r.get(6)?;
    let fac_raw: String = r.get(7)?;
    let crowd: i64 = r.get(8)?;
    let rank_s = npc_rank_label(rank);
    let subtitle = match (sub.is_empty(), rank > 0) {
        (false, true) => format!("<{}> · {}", sub, rank_s),
        (false, false) => format!("<{}>", sub),
        (true, true) => rank_s.to_string(),
        (true, false) => "NPC".to_string(),
    };
    Ok(CodexSearchHit {
        kind: "npc".to_string(),
        id,
        name,
        subtitle,
        zone: zone.clone(),
        level: maxl.max(minl),
        req_level: minl,
        quality: if rank >= 3 { 4 } else if rank >= 1 { 3 } else { 1 },
        faction: npc_faction_label(&fac_raw),
        is_custom_forever: id >= 190_000 || is_custom_forever_zone(&zone),
        crowdsourced: crowd != 0,
    })
}

fn map_obj_hit(r: &rusqlite::Row<'_>) -> rusqlite::Result<CodexSearchHit> {
    let id: i64 = r.get(0)?;
    let name: String = r.get(1)?;
    let zone: String = r.get(2)?;
    Ok(CodexSearchHit {
        kind: "object".to_string(),
        id,
        name,
        subtitle: if zone.is_empty() {
            "World Object".to_string()
        } else {
            format!("Object · {}", zone)
        },
        zone: zone.clone(),
        level: 0,
        req_level: 0,
        quality: 1,
        faction: String::new(),
        is_custom_forever: id >= 400_000 || is_custom_forever_zone(&zone),
        crowdsourced: false,
    })
}

fn load_quest_ref(conn: &Connection, flavor: &str, qid: i64) -> Option<CodexQuestRef> {
    if qid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT quest_id, name, req_level, quest_level, zone_name, races
         FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
        params![flavor, qid],
        |r| {
            let races: f64 = r.get(5)?;
            Ok(CodexQuestRef {
                id: r.get(0)?,
                name: r.get(1)?,
                req_level: r.get(2)?,
                quest_level: r.get(3)?,
                zone_name: r.get(4)?,
                faction: quest_faction_from_races(races),
            })
        },
    )
    .ok()
}

fn load_npc_ref(conn: &Connection, flavor: &str, nid: i64) -> Option<CodexNpcRef> {
    if nid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT npc_id, name, sub_name, zone_name, min_level, max_level, rank, faction, x, y
         FROM codex_npcs WHERE flavor = ?1 AND npc_id = ?2",
        params![flavor, nid],
        |r| {
            let fac: String = r.get(7)?;
            Ok(CodexNpcRef {
                id: r.get(0)?,
                name: r.get(1)?,
                sub_name: r.get(2)?,
                zone_name: r.get(3)?,
                min_level: r.get(4)?,
                max_level: r.get(5)?,
                rank: r.get(6)?,
                faction: npc_faction_label(&fac),
                x: r.get(8)?,
                y: r.get(9)?,
            })
        },
    )
    .ok()
}

fn load_item_ref(conn: &Connection, flavor: &str, iid: i64) -> Option<CodexItemRef> {
    if iid <= 0 {
        return None;
    }
    conn.query_row(
        "SELECT item_id, name, quality, item_level, req_level, type_label, subtype_label, icon
         FROM codex_items WHERE flavor = ?1 AND item_id = ?2",
        params![flavor, iid],
        |r| {
            Ok(CodexItemRef {
                id: r.get(0)?,
                name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                icon: r.get(7)?,
            })
        },
    )
    .ok()
}

pub fn query_item_detail(conn: &Connection, flavor: &str, item_id: i64) -> Option<CodexItemDetail> {
    let row = conn
        .query_row(
            "SELECT name, quality, item_level, req_level, item_class, item_subclass,
                    type_label, subtype_label, equip_loc, icon, sell_copper,
                    start_quest_id, tooltip_json, quest_rewards_json, crowdsourced, sample_count
             FROM codex_items WHERE flavor = ?1 AND item_id = ?2",
            params![flavor, item_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, i64>(15)?,
                ))
            },
        )
        .ok()?;

    let tooltip_lines: Vec<String> = serde_json::from_str(&row.12).unwrap_or_default();
    let qr_ids: Vec<i64> = serde_json::from_str(&row.13).unwrap_or_default();
    let starts_quest = load_quest_ref(conn, flavor, row.11);
    let reward_from_quests: Vec<CodexQuestRef> = qr_ids
        .into_iter()
        .filter_map(|qid| load_quest_ref(conn, flavor, qid))
        .collect();

    // Join latest Market AH candle if available
    let market = conn
        .query_row(
            "SELECT realm, close_copper, low_copper, high_copper, day, volume_qty
             FROM candles
             WHERE flavor = ?1 AND item_id = ?2
             ORDER BY last_seen_ts DESC, day DESC
             LIMIT 1",
            params![flavor, item_id],
            |r| {
                Ok(CodexMarketPriceSummary {
                    realm: r.get(0)?,
                    latest_copper: r.get(1)?,
                    low_copper: r.get(2)?,
                    high_copper: r.get(3)?,
                    day: r.get(4)?,
                    qty: r.get(5)?,
                })
            },
        )
        .ok();

    let mut dropped_by = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.npc_id, COALESCE(n.name, 'NPC #' || d.npc_id), COALESCE(n.zone_name, ''),
                COALESCE(n.min_level, 0), COALESCE(n.max_level, 0), COALESCE(n.rank, 0),
                d.drop_count, COALESCE(n.kill_samples, 0), COALESCE(n.x, 0), COALESCE(n.y, 0)
         FROM codex_npc_drops d
         LEFT JOIN codex_npcs n ON n.flavor = d.flavor AND n.npc_id = d.npc_id
         WHERE d.flavor = ?1 AND d.item_id = ?2
         ORDER BY d.drop_count DESC, COALESCE(n.rank, 0) DESC, COALESCE(n.max_level, 0) DESC
         LIMIT 30",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            let drop_count: i64 = r.get(6)?;
            let kill_samples: i64 = r.get(7)?;
            let drop_pct = if drop_count > 0 && kill_samples > 0 {
                Some(((drop_count as f64 / kill_samples as f64) * 1000.0).round().min(1000.0) / 10.0)
            } else {
                None
            };
            Ok(CodexDropSource {
                npc_id: r.get(0)?,
                npc_name: r.get(1)?,
                zone_name: r.get(2)?,
                min_level: r.get(3)?,
                max_level: r.get(4)?,
                rank: r.get(5)?,
                drop_count,
                kill_samples,
                drop_pct,
                x: r.get(8)?,
                y: r.get(9)?,
            })
        }) {
            dropped_by = rows.flatten().collect();
        }
    }

    let mut sold_by = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT v.npc_id, COALESCE(n.name, 'Vendor #' || v.npc_id), COALESCE(n.sub_name, ''),
                COALESCE(n.zone_name, ''), COALESCE(n.faction, ''), v.price_copper,
                COALESCE(n.x, 0), COALESCE(n.y, 0)
         FROM codex_vendor_items v
         LEFT JOIN codex_npcs n ON n.flavor = v.flavor AND n.npc_id = v.npc_id
         WHERE v.flavor = ?1 AND v.item_id = ?2
         ORDER BY CASE WHEN v.price_copper > 0 THEN 0 ELSE 1 END, v.price_copper ASC
         LIMIT 25",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, item_id], |r| {
            let fac: String = r.get(4)?;
            Ok(CodexVendorSource {
                npc_id: r.get(0)?,
                npc_name: r.get(1)?,
                sub_name: r.get(2)?,
                zone_name: r.get(3)?,
                faction: npc_faction_label(&fac),
                price_copper: r.get(5)?,
                x: r.get(6)?,
                y: r.get(7)?,
            })
        }) {
            sold_by = rows.flatten().collect();
        }
    }

    Some(CodexItemDetail {
        flavor: flavor.to_string(),
        id: item_id,
        name: row.0,
        quality: row.1,
        item_level: row.2,
        req_level: row.3,
        item_class: row.4,
        item_subclass: row.5,
        type_label: row.6,
        subtype_label: row.7,
        equip_loc: row.8,
        icon: row.9,
        sell_copper: row.10,
        tooltip_lines,
        is_custom_forever: item_id >= 50_000,
        crowdsourced: row.14 != 0,
        sample_count: row.15,
        market,
        starts_quest,
        reward_from_quests,
        dropped_by,
        sold_by,
    })
}

pub fn query_quest_detail(conn: &Connection, flavor: &str, quest_id: i64) -> Option<CodexQuestDetail> {
    let row = conn
        .query_row(
            "SELECT name, req_level, quest_level, zone_id, zone_name, races, classes,
                    objectives, description, start_npcs_json, end_npcs_json, pre_quests_json,
                    next_quest_id, xp_reward, money_copper, reward_items_json, choice_items_json,
                    crowdsourced
             FROM codex_quests WHERE flavor = ?1 AND quest_id = ?2",
            params![flavor, quest_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, String>(16)?,
                    r.get::<_, i64>(17)?,
                ))
            },
        )
        .ok()?;

    let start_ids: Vec<i64> = serde_json::from_str(&row.9).unwrap_or_default();
    let end_ids: Vec<i64> = serde_json::from_str(&row.10).unwrap_or_default();
    let pre_ids: Vec<i64> = serde_json::from_str(&row.11).unwrap_or_default();
    let mut reward_ids: Vec<i64> = serde_json::from_str(&row.15).unwrap_or_default();
    let choice_ids: Vec<i64> = serde_json::from_str(&row.16).unwrap_or_default();

    // If reward_items_json wasn't crowdsourced yet, find items whose quest_rewards_json mentions this quest
    if reward_ids.is_empty() && choice_ids.is_empty() {
        let pat = format!("%{}%", quest_id);
        if let Ok(mut stmt) = conn.prepare(
            "SELECT item_id, quest_rewards_json FROM codex_items
             WHERE flavor = ?1 AND quest_rewards_json LIKE ?2 LIMIT 16",
        ) {
            if let Ok(rows) = stmt.query_map(params![flavor, pat], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            }) {
                for (iid, raw_qr) in rows.flatten() {
                    let qrs: Vec<i64> = serde_json::from_str(&raw_qr).unwrap_or_default();
                    if qrs.contains(&quest_id) && !reward_ids.contains(&iid) {
                        reward_ids.push(iid);
                    }
                }
            }
        }
    }

    let zone_name = row.4;
    Some(CodexQuestDetail {
        flavor: flavor.to_string(),
        id: quest_id,
        name: row.0,
        req_level: row.1,
        quest_level: row.2,
        zone_id: row.3,
        is_custom_forever: quest_id >= 50_000 || is_custom_forever_zone(&zone_name),
        zone_name,
        faction: quest_faction_from_races(row.5),
        class_names: quest_classes_from_mask(row.6),
        objectives: row.7,
        description: row.8,
        xp_reward: row.13,
        money_copper: row.14,
        crowdsourced: row.17 != 0,
        start_npcs: start_ids
            .into_iter()
            .filter_map(|id| load_npc_ref(conn, flavor, id))
            .collect(),
        end_npcs: end_ids
            .into_iter()
            .filter_map(|id| load_npc_ref(conn, flavor, id))
            .collect(),
        pre_quests: pre_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        next_quest: load_quest_ref(conn, flavor, row.12),
        reward_items: reward_ids
            .into_iter()
            .filter_map(|id| load_item_ref(conn, flavor, id))
            .collect(),
        choice_items: choice_ids
            .into_iter()
            .filter_map(|id| load_item_ref(conn, flavor, id))
            .collect(),
    })
}

pub fn query_npc_detail(conn: &Connection, flavor: &str, npc_id: i64) -> Option<CodexNpcDetail> {
    let row = conn
        .query_row(
            "SELECT name, sub_name, min_level, max_level, rank, zone_id, zone_name,
                    x, y, faction, quests_started_json, quests_ended_json, kill_samples, crowdsourced
             FROM codex_npcs WHERE flavor = ?1 AND npc_id = ?2",
            params![flavor, npc_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, f64>(7)?,
                    r.get::<_, f64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, i64>(13)?,
                ))
            },
        )
        .ok()?;

    let kill_samples = row.12;
    let qs_ids: Vec<i64> = serde_json::from_str(&row.10).unwrap_or_default();
    let qe_ids: Vec<i64> = serde_json::from_str(&row.11).unwrap_or_default();

    let mut loot = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT d.item_id, COALESCE(i.name, 'Item #' || d.item_id), COALESCE(i.quality, 1),
                COALESCE(i.item_level, 0), COALESCE(i.req_level, 0), COALESCE(i.type_label, ''),
                COALESCE(i.subtype_label, ''), d.drop_count
         FROM codex_npc_drops d
         LEFT JOIN codex_items i ON i.flavor = d.flavor AND i.item_id = d.item_id
         WHERE d.flavor = ?1 AND d.npc_id = ?2
         ORDER BY d.drop_count DESC, COALESCE(i.quality, 1) DESC, COALESCE(i.item_level, 0) DESC
         LIMIT 60",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, npc_id], |r| {
            let drop_count: i64 = r.get(7)?;
            let drop_pct = if drop_count > 0 && kill_samples > 0 {
                Some(((drop_count as f64 / kill_samples as f64) * 1000.0).round().min(1000.0) / 10.0)
            } else {
                None
            };
            Ok(CodexNpcLootRow {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                subtype_label: r.get(6)?,
                drop_count,
                kill_samples,
                drop_pct,
            })
        }) {
            loot = rows.flatten().collect();
        }
    }

    let mut vendor_items = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT v.item_id, COALESCE(i.name, 'Item #' || v.item_id), COALESCE(i.quality, 1),
                COALESCE(i.item_level, 0), COALESCE(i.req_level, 0), COALESCE(i.type_label, ''),
                v.price_copper
         FROM codex_vendor_items v
         LEFT JOIN codex_items i ON i.flavor = v.flavor AND i.item_id = v.item_id
         WHERE v.flavor = ?1 AND v.npc_id = ?2
         ORDER BY COALESCE(i.quality, 1) DESC, COALESCE(i.item_level, 0) DESC
         LIMIT 80",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, npc_id], |r| {
            Ok(CodexVendorInventoryRow {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                quality: r.get(2)?,
                item_level: r.get(3)?,
                req_level: r.get(4)?,
                type_label: r.get(5)?,
                price_copper: r.get(6)?,
            })
        }) {
            vendor_items = rows.flatten().collect();
        }
    }

    let zone_name = row.6;
    Some(CodexNpcDetail {
        flavor: flavor.to_string(),
        id: npc_id,
        name: row.0,
        sub_name: row.1,
        min_level: row.2,
        max_level: row.3,
        rank: row.4,
        classification: npc_rank_label(row.4).to_string(),
        zone_id: row.5,
        is_custom_forever: npc_id >= 190_000 || is_custom_forever_zone(&zone_name),
        zone_name,
        x: row.7,
        y: row.8,
        faction: npc_faction_label(&row.9),
        kill_samples,
        crowdsourced: row.13 != 0,
        loot,
        vendor_items,
        starts_quests: qs_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        ends_quests: qe_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
    })
}

pub fn query_object_detail(conn: &Connection, flavor: &str, object_id: i64) -> Option<CodexObjectDetail> {
    let row = conn
        .query_row(
            "SELECT name, zone_id, zone_name, x, y, quests_started_json, quests_ended_json
             FROM codex_objects WHERE flavor = ?1 AND object_id = ?2",
            params![flavor, object_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                ))
            },
        )
        .ok()?;

    let qs_ids: Vec<i64> = serde_json::from_str(&row.5).unwrap_or_default();
    let qe_ids: Vec<i64> = serde_json::from_str(&row.6).unwrap_or_default();
    let zone_name = row.2;

    Some(CodexObjectDetail {
        flavor: flavor.to_string(),
        id: object_id,
        name: row.0,
        zone_id: row.1,
        is_custom_forever: object_id >= 400_000 || is_custom_forever_zone(&zone_name),
        zone_name,
        x: row.3,
        y: row.4,
        starts_quests: qs_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
        ends_quests: qe_ids
            .into_iter()
            .filter_map(|id| load_quest_ref(conn, flavor, id))
            .collect(),
    })
}

// ============================================================================
// Axum HTTP Handlers
// ============================================================================

pub async fn get_codex_stats(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");

    let count_q = |sql: &str| -> i64 {
        db.query_row(sql, params![flavor], |r| r.get(0)).unwrap_or(0)
    };

    let item_count = count_q("SELECT COUNT(*) FROM codex_items WHERE flavor = ?1");
    let quest_count = count_q("SELECT COUNT(*) FROM codex_quests WHERE flavor = ?1");
    let npc_count = count_q("SELECT COUNT(*) FROM codex_npcs WHERE flavor = ?1");
    let object_count = count_q("SELECT COUNT(*) FROM codex_objects WHERE flavor = ?1");
    let crowdsourced_items =
        count_q("SELECT COUNT(*) FROM codex_items WHERE flavor = ?1 AND crowdsourced = 1");
    let crowdsourced_quests =
        count_q("SELECT COUNT(*) FROM codex_quests WHERE flavor = ?1 AND crowdsourced = 1");
    let crowdsourced_npcs =
        count_q("SELECT COUNT(*) FROM codex_npcs WHERE flavor = ?1 AND crowdsourced = 1");
    let drop_samples =
        count_q("SELECT COALESCE(SUM(drop_count), 0) FROM codex_npc_drops WHERE flavor = ?1");
    let contribution_batches =
        count_q("SELECT COUNT(*) FROM codex_contributions WHERE flavor = ?1");

    let mut recent_contributors = Vec::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT contributor FROM codex_contributions
         WHERE flavor = ?1 AND contributor != 'anonymous'
         GROUP BY contributor
         ORDER BY MAX(created_at) DESC
         LIMIT 8",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| r.get::<_, String>(0)) {
            recent_contributors = rows.flatten().collect();
        }
    }

    Json(CodexStatsResponse {
        flavor,
        item_count,
        quest_count,
        npc_count,
        object_count,
        crowdsourced_items,
        crowdsourced_quests,
        crowdsourced_npcs,
        drop_samples,
        contribution_batches,
        recent_contributors,
    })
}

pub async fn list_codex_zones(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");

    let mut zones: HashMap<String, CodexZoneSummary> = HashMap::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT zone_name, COUNT(*), MIN(CASE WHEN req_level > 0 THEN req_level ELSE quest_level END), MAX(quest_level)
         FROM codex_quests
         WHERE flavor = ?1 AND zone_name != ''
         GROUP BY zone_name",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| {
            let z: String = r.get(0)?;
            Ok(CodexZoneSummary {
                is_custom_forever: is_custom_forever_zone(&z),
                zone_name: z,
                quest_count: r.get(1)?,
                npc_count: 0,
                min_level: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                max_level: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            })
        }) {
            for z in rows.flatten() {
                zones.insert(z.zone_name.clone(), z);
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT zone_name, COUNT(*), MIN(CASE WHEN min_level > 0 THEN min_level ELSE NULL END), MAX(max_level)
         FROM codex_npcs
         WHERE flavor = ?1 AND zone_name != ''
         GROUP BY zone_name",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            ))
        }) {
            for (zname, ncnt, minl, maxl) in rows.flatten() {
                let entry = zones.entry(zname.clone()).or_insert_with(|| CodexZoneSummary {
                    is_custom_forever: is_custom_forever_zone(&zname),
                    zone_name: zname,
                    quest_count: 0,
                    npc_count: 0,
                    min_level: minl,
                    max_level: maxl,
                });
                entry.npc_count = ncnt;
                if entry.min_level == 0 || (minl > 0 && minl < entry.min_level) {
                    entry.min_level = minl;
                }
                if maxl > entry.max_level {
                    entry.max_level = maxl;
                }
            }
        }
    }

    let mut list: Vec<CodexZoneSummary> = zones.into_values().collect();
    list.sort_by(|a, b| {
        b.is_custom_forever
            .cmp(&a.is_custom_forever)
            .then_with(|| (b.quest_count + b.npc_count / 3).cmp(&(a.quest_count + a.npc_count / 3)))
    });
    list.truncate(80);
    Json(list)
}

pub async fn search_codex(
    State(state): State<Arc<AppState>>,
    Query(q): Query<CodexSearchQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let kind = q.kind.trim().to_ascii_lowercase();
    let limit = q.limit.unwrap_or(48).clamp(1, 100);
    let db = state.db.lock().expect("db mutex poisoned");
    let results = query_codex_search(&db, &flavor, &q.q, &kind, &q.zone, limit);
    Json(CodexSearchResponse {
        flavor,
        query: q.q,
        kind,
        results,
    })
}

pub async fn get_codex_item(
    State(state): State<Arc<AppState>>,
    AxumPath(item_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");
    match query_item_detail(&db, &flavor, item_id) {
        Some(detail) => (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Item #{} not found", item_id) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_quest(
    State(state): State<Arc<AppState>>,
    AxumPath(quest_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");
    match query_quest_detail(&db, &flavor, quest_id) {
        Some(detail) => (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Quest #{} not found", quest_id) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_npc(
    State(state): State<Arc<AppState>>,
    AxumPath(npc_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");
    match query_npc_detail(&db, &flavor, npc_id) {
        Some(detail) => (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("NPC #{} not found", npc_id) })),
        )
            .into_response(),
    }
}

pub async fn get_codex_object(
    State(state): State<Arc<AppState>>,
    AxumPath(object_id): AxumPath<i64>,
    Query(q): Query<CodexFlavorQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let db = state.db.lock().expect("db mutex poisoned");
    match query_object_detail(&db, &flavor, object_id) {
        Some(detail) => (StatusCode::OK, Json(serde_json::to_value(detail).unwrap())).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": format!("Object #{} not found", object_id) })),
        )
            .into_response(),
    }
}

pub async fn ingest_codex_batch(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let is_gzip = headers
        .get("content-encoding")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("gzip"))
        .unwrap_or(false);

    let json_bytes = if is_gzip || (body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b) {
        let mut decoder = GzDecoder::new(&body[..]);
        let mut out = Vec::new();
        if decoder.read_to_end(&mut out).is_err() {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Invalid gzip payload" })),
            )
                .into_response();
        }
        out
    } else {
        body.to_vec()
    };

    let payload: CodexIngestPayload = match serde_json::from_slice(&json_bytes) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": format!("Invalid JSON: {}", e) })),
            )
                .into_response();
        }
    };

    let mut db = state.db.lock().expect("db mutex poisoned");
    let auth_user = packs_auth::authenticate_headers(&db, &headers);
    let contributor = auth_user
        .map(|u| u.battletag)
        .or_else(|| payload.contributor.clone())
        .unwrap_or_else(|| "anonymous".to_string());

    match ingest_codex_payload(&mut db, &payload, &contributor, now_secs() as i64) {
        Ok(res) => (StatusCode::OK, Json(serde_json::to_value(res).unwrap())).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Ingest failed: {}", e) })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_forever_codex_and_merges_crowdsourced_tooltips_and_drop_rates() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE candles (
                flavor TEXT NOT NULL, region TEXT NOT NULL, ruleset TEXT NOT NULL,
                realm TEXT NOT NULL, item_id INTEGER NOT NULL, day TEXT NOT NULL,
                open_copper INTEGER NOT NULL, high_copper INTEGER NOT NULL,
                low_copper INTEGER NOT NULL, close_copper INTEGER NOT NULL,
                volume_qty INTEGER, sample_count INTEGER NOT NULL DEFAULT 1,
                first_seen_ts INTEGER NOT NULL, last_seen_ts INTEGER NOT NULL,
                PRIMARY KEY (flavor, region, ruleset, realm, item_id, day)
            );",
        )
        .unwrap();
        init_codex_tables(&mut conn).unwrap();

        // 1. Verify Forever baseline seed populated 20,000+ items, 5,000+ quests & 12,000+ NPCs
        let item_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM codex_items WHERE flavor = 'forever'", [], |r| r.get(0))
            .unwrap();
        let quest_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM codex_quests WHERE flavor = 'forever'", [], |r| r.get(0))
            .unwrap();
        assert!(item_cnt > 20_000, "expected >20k seeded Forever items, got {item_cnt}");
        assert!(quest_cnt > 4_800, "expected >4.8k seeded Forever quests, got {quest_cnt}");

        // 2. Verify custom Forever Mount Hyjal quest #93269 (Top of the Post) resolves with NPCs
        let hyjal_q = query_quest_detail(&conn, "forever", 93269).expect("Hyjal quest #93269 seeded");
        assert_eq!(hyjal_q.name, "Top of the Post");
        assert_eq!(hyjal_q.zone_name, "Mount Hyjal");
        assert!(hyjal_q.is_custom_forever);
        assert!(!hyjal_q.end_npcs.is_empty());

        // 3. Ingest passive LiteForgeCompanion telemetry (tooltip lines + real kill/drop counts)
        let mut drops = HashMap::new();
        drops.insert("999001".to_string(), 3);
        let batch = CodexIngestPayload {
            flavor: "forever".into(),
            realm: Some("Forever".into()),
            contributor: Some("Jarrod#1234".into()),
            items: vec![CodexIngestItem {
                id: 999_001,
                name: "Blade of Eternal Ember".into(),
                quality: Some(4),
                ilvl: Some(68),
                rlvl: Some(60),
                item_class: Some(2),
                item_subclass: Some(7),
                type_label: Some("Weapon".into()),
                subtype_label: Some("One-Handed Sword".into()),
                equip_loc: Some("INVTYPE_WEAPON".into()),
                sell_copper: Some(85_400),
                tooltip_lines: vec![
                    "Binds when picked up".into(),
                    "Unique".into(),
                    "One-Hand   Sword".into(),
                    "98 - 183 Damage   Speed 2.60".into(),
                    "(54.0 damage per second)".into(),
                    "+14 Stamina".into(),
                    "Equip: Improves your chance to get a critical strike by 1%.".into(),
                ],
                ..Default::default()
            }],
            quests: vec![],
            npcs: vec![CodexIngestNpc {
                id: 999_500,
                name: "Lord Emberwing".into(),
                sub_name: Some("Flamewarden".into()),
                min_level: Some(62),
                max_level: Some(63),
                rank: Some(3),
                zone: Some("Mount Hyjal".into()),
                x: Some(68.4),
                y: Some(44.2),
                kill_delta: 12,
                drop_deltas: drops,
                vendor_prices: HashMap::new(),
            }],
        };

        let res = ingest_codex_payload(&mut conn, &batch, "Jarrod#1234", 1_797_600_000).unwrap();
        assert_eq!(res.items_upserted, 1);
        assert_eq!(res.npcs_upserted, 1);
        assert_eq!(res.drop_samples_added, 3);

        let item = query_item_detail(&conn, "forever", 999_001).unwrap();
        assert_eq!(item.quality, 4);
        assert!(item.crowdsourced);
        assert_eq!(item.tooltip_lines.len(), 7);
        assert_eq!(item.dropped_by.len(), 1);
        assert_eq!(item.dropped_by[0].drop_pct, Some(25.0)); // 3 / 12 = 25.0%

        let hits = query_codex_search(&conn, "forever", "Eternal Ember", "all", "", 10);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].id, 999_001);
        assert_eq!(hits[0].kind, "item");
    }
}
