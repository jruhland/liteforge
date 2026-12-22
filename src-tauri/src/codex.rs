use crate::community::{effective_server_url, flavor_to_wire};
use crate::companion::{client_wtf_account_roots, parse_lua_global_table, LuaVal};
use crate::models::{WowClient, WowFlavor};
use crate::store::Store;
use flate2::{write::GzEncoder, Compression};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const CODEX_LEDGER_FILE: &str = "codex_sync_ledger.json";
const CODEX_LOCAL_SPOOL_FILE: &str = "codex_local_spool.json";

static CODEX_SYNC_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn codex_sync_lock() -> &'static tokio::sync::Mutex<()> {
    CODEX_SYNC_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct FileSyncCursor {
    #[serde(default)]
    last_file_sha256: String,
    #[serde(default)]
    cached_flavor: String,
    #[serde(default)]
    cached_local_items: usize,
    #[serde(default)]
    cached_local_quests: usize,
    #[serde(default)]
    cached_local_npcs: usize,
    #[serde(default)]
    cached_local_objects: usize,
    #[serde(default)]
    cached_local_spells: usize,
    #[serde(default)]
    item_ts: HashMap<String, u64>,
    #[serde(default)]
    item_hashes: HashMap<String, String>,
    #[serde(default)]
    quest_ts: HashMap<String, u64>,
    #[serde(default)]
    quest_hashes: HashMap<String, String>,
    #[serde(default)]
    npc_ts: HashMap<String, u64>,
    #[serde(default)]
    npc_hashes: HashMap<String, String>,
    #[serde(default)]
    npc_spawn_cells: HashMap<String, HashSet<String>>,
    #[serde(default)]
    npc_kills: HashMap<String, i64>,
    #[serde(default)]
    npc_q_kills: HashMap<String, i64>,
    #[serde(default)]
    npc_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    npc_q_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    object_ts: HashMap<String, u64>,
    #[serde(default)]
    object_hashes: HashMap<String, String>,
    #[serde(default)]
    object_spawn_cells: HashMap<String, HashSet<String>>,
    #[serde(default)]
    object_opens: HashMap<String, i64>,
    #[serde(default)]
    object_q_opens: HashMap<String, i64>,
    #[serde(default)]
    object_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    object_q_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    spell_ts: HashMap<String, u64>,
    #[serde(default)]
    spell_hashes: HashMap<String, String>,
    #[serde(default)]
    recipe_hashes: HashMap<String, String>,
    #[serde(default)]
    zone_map_hashes: HashMap<String, String>,
    #[serde(default)]
    armory_char_hashes: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CodexSyncLedger {
    #[serde(default)]
    files: HashMap<String, FileSyncCursor>,
    #[serde(default)]
    last_uploaded_batch_sha256: HashMap<String, String>,
    #[serde(default)]
    last_uploaded_at: HashMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexSyncSummary {
    pub local_items_tracked: usize,
    pub local_quests_tracked: usize,
    pub local_npcs_tracked: usize,
    pub local_objects_tracked: usize,
    pub local_spells_tracked: usize,
    pub uploaded_items: usize,
    pub uploaded_quests: usize,
    pub uploaded_npcs: usize,
    pub uploaded_objects: usize,
    pub uploaded_spells: usize,
    pub uploaded_drop_samples: i64,
    #[serde(default)]
    pub requires_auth: bool,
    #[serde(default)]
    pub pending_items: usize,
    #[serde(default)]
    pub pending_quests: usize,
    #[serde(default)]
    pub pending_npcs: usize,
    #[serde(default)]
    pub pending_objects: usize,
    #[serde(default)]
    pub pending_spells: usize,
    #[serde(default)]
    pub pending_drop_samples: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_uploaded_at: Option<u64>,
}

impl CodexSyncSummary {
    pub fn uploaded_any(&self) -> bool {
        self.uploaded_items > 0
            || self.uploaded_quests > 0
            || self.uploaded_npcs > 0
            || self.uploaded_objects > 0
            || self.uploaded_spells > 0
            || self.uploaded_drop_samples > 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingSpawnPin {
    zone: String,
    x: f64,
    y: f64,
    count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestItem {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quality: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ilvl: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rlvl: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_class: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    item_subclass: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    type_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtype_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    equip_loc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sell_copper: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestQuest {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quest_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    req_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    objectives: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    xp_reward: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    money_copper: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_npc_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_npc_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_object_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_object_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reward_items: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    choice_items: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestNpc {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    sub_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    creature_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_health: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rank: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spawns: Vec<OutgoingSpawnPin>,
    kill_delta: i64,
    #[serde(default)]
    quest_kill_delta: i64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    drop_deltas: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    quest_drop_deltas: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    vendor_prices: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    casts: Vec<i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    teaches: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    starts_quests: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ends_quests: Vec<i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    currency_costs: BTreeMap<String, BTreeMap<String, i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestObject {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spawns: Vec<OutgoingSpawnPin>,
    open_delta: i64,
    #[serde(default)]
    quest_open_delta: i64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    drop_deltas: BTreeMap<String, i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    quest_drop_deltas: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestRecipe {
    spell_id: i64,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    profession: Option<String>,
    #[serde(default)]
    output_item_id: i64,
    #[serde(default)]
    output_count: i64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    reagents: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestSpell {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    rank_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    range_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cast_time_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cooldown_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestZoneMap {
    zone: String,
    ui_map_id: i64,
    layer_width: i64,
    layer_height: i64,
    tile_width: i64,
    tile_height: i64,
    tiles: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryEquippedItem {
    slot: i64,
    item_id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    quality: i64,
    #[serde(default)]
    item_level: i64,
    #[serde(default)]
    req_level: i64,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    equip_loc: String,
    #[serde(default)]
    type_label: String,
    #[serde(default)]
    subtype_label: String,
    #[serde(default)]
    enchant_id: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    enchant_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tooltip_lines: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryTalentTree {
    name: String,
    #[serde(default)]
    points: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    icon: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    ranks: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryTalents {
    #[serde(default)]
    spec_name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    trees: Vec<OutgoingArmoryTalentTree>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryStats {
    #[serde(default)]
    health: i64,
    #[serde(default)]
    power: i64,
    #[serde(default)]
    power_type: String,
    #[serde(default)]
    armor: i64,
    #[serde(default)]
    strength: i64,
    #[serde(default)]
    agility: i64,
    #[serde(default)]
    stamina: i64,
    #[serde(default)]
    intellect: i64,
    #[serde(default)]
    spirit: i64,
    #[serde(default)]
    attack_power: i64,
    #[serde(default)]
    spell_power: i64,
    #[serde(default)]
    healing_power: i64,
    #[serde(default)]
    crit_pct: f64,
    #[serde(default)]
    spell_crit_pct: f64,
    #[serde(default)]
    dodge_pct: f64,
    #[serde(default)]
    parry_pct: f64,
    #[serde(default)]
    block_pct: f64,
    #[serde(default)]
    defense: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryProfession {
    name: String,
    #[serde(default)]
    rank: i64,
    #[serde(default)]
    max_rank: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryReputation {
    name: String,
    #[serde(default)]
    standing_id: i64,
    #[serde(default)]
    bar_min: i64,
    #[serde(default)]
    bar_max: i64,
    #[serde(default)]
    bar_value: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryPvpSummary {
    #[serde(default)]
    rank: i64,
    #[serde(default)]
    rank_name: String,
    #[serde(default)]
    rank_progress: f64,
    #[serde(default)]
    lifetime_kills: i64,
    #[serde(default)]
    lifetime_highest_rank: i64,
    #[serde(default)]
    yesterday_kills: i64,
    #[serde(default)]
    yesterday_honor: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryRecipeItem {
    name: String,
    #[serde(default)]
    item_id: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryRecipeBook {
    #[serde(default)]
    skill: i64,
    #[serde(default)]
    updated_at: i64,
    #[serde(default)]
    items: Vec<OutgoingArmoryRecipeItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingArmoryCharacter {
    name: String,
    realm: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    race: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    class_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    faction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guild_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    equipment: Vec<OutgoingArmoryEquippedItem>,
    #[serde(default)]
    talents: OutgoingArmoryTalents,
    #[serde(default)]
    stats: OutgoingArmoryStats,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    professions: Vec<OutgoingArmoryProfession>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reputations: Vec<OutgoingArmoryReputation>,
    #[serde(default)]
    pvp: OutgoingArmoryPvpSummary,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    recipes: BTreeMap<String, OutgoingArmoryRecipeBook>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpooledFlavorBatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    realm: Option<String>,
    #[serde(default)]
    source_watermarks: Vec<String>,
    #[serde(default)]
    items: HashMap<String, OutgoingIngestItem>,
    #[serde(default)]
    quests: HashMap<String, OutgoingIngestQuest>,
    #[serde(default)]
    npcs: HashMap<String, OutgoingIngestNpc>,
    #[serde(default)]
    objects: HashMap<String, OutgoingIngestObject>,
    #[serde(default)]
    spells: HashMap<String, OutgoingIngestSpell>,
    #[serde(default)]
    recipes: HashMap<String, OutgoingIngestRecipe>,
    #[serde(default)]
    zone_maps: HashMap<String, OutgoingIngestZoneMap>,
}

impl SpooledFlavorBatch {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.quests.is_empty()
            && self.npcs.is_empty()
            && self.objects.is_empty()
            && self.spells.is_empty()
            && self.recipes.is_empty()
            && self.zone_maps.is_empty()
    }

    fn total_drop_samples(&self) -> i64 {
        let npc_samples: i64 = self
            .npcs
            .values()
            .flat_map(|n| n.drop_deltas.values().copied())
            .sum();
        let obj_samples: i64 = self
            .objects
            .values()
            .flat_map(|o| o.drop_deltas.values().copied())
            .sum();
        npc_samples + obj_samples
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexLocalSpool {
    #[serde(default)]
    flavors: HashMap<String, SpooledFlavorBatch>,
    /// Keyed by `flavor` -> (`realm:name_lower` -> `OutgoingArmoryCharacter`)
    #[serde(default)]
    armory_by_flavor: HashMap<String, HashMap<String, OutgoingArmoryCharacter>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestPayload {
    flavor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    realm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contributor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    batch_sha256: Option<String>,
    items: Vec<OutgoingIngestItem>,
    quests: Vec<OutgoingIngestQuest>,
    npcs: Vec<OutgoingIngestNpc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objects: Vec<OutgoingIngestObject>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spells: Vec<OutgoingIngestSpell>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recipes: Vec<OutgoingIngestRecipe>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    zone_maps: Vec<OutgoingIngestZoneMap>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn json_sha256<T: Serialize>(val: &T) -> String {
    serde_json::to_vec(val)
        .map(|b| sha256_hex(&b))
        .unwrap_or_default()
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn spawn_cell_key(zone: &str, x: f64, y: f64) -> String {
    let gx = (x * 2.0).round() as i64;
    let gy = (y * 2.0).round() as i64;
    format!("{}:{}:{}", zone.trim().to_ascii_lowercase(), gx, gy)
}

fn normalize_codex_flavor(client_flavor: WowFlavor, lua_flavor: Option<&str>) -> String {
    if client_flavor != WowFlavor::Unknown {
        return flavor_to_wire(client_flavor).to_string();
    }
    match lua_flavor.unwrap_or("forever").trim().to_ascii_lowercase().as_str() {
        "forever" => "forever".to_string(),
        "retail" | "retail_ptr" | "retail_beta" => "retail".to_string(),
        "mop" | "cata" | "wotlk" | "classic" => "classic".to_string(),
        "tbc" | "classic_anniversary" => "classic_anniversary".to_string(),
        "classic_era" | "vanilla" => "classic_era".to_string(),
        other => other.to_string(),
    }
}

fn load_ledger(store: &Store) -> CodexSyncLedger {
    let p = store.data_dir().join(CODEX_LEDGER_FILE);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_ledger(store: &Store, ledger: &CodexSyncLedger) {
    let p = store.data_dir().join(CODEX_LEDGER_FILE);
    let _ = fs::create_dir_all(store.data_dir());
    if let Ok(json) = serde_json::to_string_pretty(ledger) {
        let _ = fs::write(p, json);
    }
}

fn load_local_spool(store: &Store) -> CodexLocalSpool {
    let p = store.data_dir().join(CODEX_LOCAL_SPOOL_FILE);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_local_spool(store: &Store, spool: &CodexLocalSpool) -> Result<(), String> {
    let dir = store.data_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating Codex spool dir: {}", e))?;
    let p = dir.join(CODEX_LOCAL_SPOOL_FILE);
    let json = serde_json::to_string_pretty(spool)
        .map_err(|e| format!("Failed serializing local Codex spool: {}", e))?;
    fs::write(p, json).map_err(|e| format!("Failed saving local Codex spool: {}", e))
}

fn merge_spawns(dst: &mut Vec<OutgoingSpawnPin>, incoming: Vec<OutgoingSpawnPin>) {
    for pin in incoming {
        if let Some(existing) = dst.iter_mut().find(|e| {
            e.zone.eq_ignore_ascii_case(&pin.zone)
                && (e.x - pin.x).abs() < 0.6
                && (e.y - pin.y).abs() < 0.6
        }) {
            existing.count = existing.count.max(pin.count);
        } else if dst.len() < 24 {
            dst.push(pin);
        }
    }
}

fn merge_into_spooled_batch(
    batch: &mut SpooledFlavorBatch,
    realm: Option<String>,
    items: Vec<OutgoingIngestItem>,
    quests: Vec<OutgoingIngestQuest>,
    npcs: Vec<OutgoingIngestNpc>,
    objects: Vec<OutgoingIngestObject>,
    spells: Vec<OutgoingIngestSpell>,
    recipes: Vec<OutgoingIngestRecipe>,
    zone_maps: Vec<OutgoingIngestZoneMap>,
) {
    if batch.realm.is_none() {
        batch.realm = realm;
    }
    for it in items {
        let key = it.id.to_string();
        match batch.items.get_mut(&key) {
            Some(prev) => {
                if !it.name.is_empty() {
                    prev.name = it.name;
                }
                if it.quality.is_some() {
                    prev.quality = it.quality;
                }
                if it.ilvl.is_some() {
                    prev.ilvl = it.ilvl;
                }
                if it.rlvl.is_some() {
                    prev.rlvl = it.rlvl;
                }
                if it.item_class.is_some() {
                    prev.item_class = it.item_class;
                }
                if it.item_subclass.is_some() {
                    prev.item_subclass = it.item_subclass;
                }
                if it.type_label.is_some() {
                    prev.type_label = it.type_label;
                }
                if it.subtype_label.is_some() {
                    prev.subtype_label = it.subtype_label;
                }
                if it.equip_loc.is_some() {
                    prev.equip_loc = it.equip_loc;
                }
                if it.icon.is_some() {
                    prev.icon = it.icon;
                }
                if it.sell_copper.is_some() {
                    prev.sell_copper = it.sell_copper;
                }
                if !it.tooltip_lines.is_empty() {
                    prev.tooltip_lines = it.tooltip_lines;
                }
            }
            None => {
                batch.items.insert(key, it);
            }
        }
    }

    for q in quests {
        let key = q.id.to_string();
        match batch.quests.get_mut(&key) {
            Some(prev) => {
                if !q.name.is_empty() {
                    prev.name = q.name;
                }
                if q.quest_level.is_some() {
                    prev.quest_level = q.quest_level;
                }
                if q.req_level.is_some() {
                    prev.req_level = q.req_level;
                }
                if q.zone.is_some() {
                    prev.zone = q.zone;
                }
                if q.objectives.is_some() {
                    prev.objectives = q.objectives;
                }
                if q.description.is_some() {
                    prev.description = q.description;
                }
                if q.xp_reward.is_some() {
                    prev.xp_reward = q.xp_reward;
                }
                if q.money_copper.is_some() {
                    prev.money_copper = q.money_copper;
                }
                if q.start_npc_id.is_some() {
                    prev.start_npc_id = q.start_npc_id;
                }
                if q.end_npc_id.is_some() {
                    prev.end_npc_id = q.end_npc_id;
                }
                if q.start_object_id.is_some() {
                    prev.start_object_id = q.start_object_id;
                }
                if q.end_object_id.is_some() {
                    prev.end_object_id = q.end_object_id;
                }
                if !q.reward_items.is_empty() {
                    prev.reward_items = q.reward_items;
                }
                if !q.choice_items.is_empty() {
                    prev.choice_items = q.choice_items;
                }
            }
            None => {
                batch.quests.insert(key, q);
            }
        }
    }

    for n in npcs {
        let key = n.id.to_string();
        match batch.npcs.get_mut(&key) {
            Some(prev) => {
                if !n.name.is_empty() {
                    prev.name = n.name;
                }
                if n.sub_name.is_some() {
                    prev.sub_name = n.sub_name;
                }
                if n.creature_type.is_some() {
                    prev.creature_type = n.creature_type;
                }
                if let Some(hp) = n.max_health {
                    prev.max_health = Some(prev.max_health.unwrap_or(0).max(hp));
                }
                if n.faction.is_some() {
                    prev.faction = n.faction;
                }
                if let Some(min_l) = n.min_level {
                    prev.min_level = Some(
                        prev.min_level
                            .filter(|&v| v > 0)
                            .map(|v| v.min(min_l))
                            .unwrap_or(min_l),
                    );
                }
                if let Some(max_l) = n.max_level {
                    prev.max_level = Some(prev.max_level.unwrap_or(0).max(max_l));
                }
                if let Some(rk) = n.rank {
                    prev.rank = Some(prev.rank.unwrap_or(0).max(rk));
                }
                if n.zone.is_some() {
                    prev.zone = n.zone;
                }
                if n.x.is_some() {
                    prev.x = n.x;
                }
                if n.y.is_some() {
                    prev.y = n.y;
                }
                merge_spawns(&mut prev.spawns, n.spawns);
                prev.kill_delta += n.kill_delta.max(0);
                prev.quest_kill_delta += n.quest_kill_delta.max(0);
                for (dk, dv) in n.drop_deltas {
                    if dv > 0 {
                        *prev.drop_deltas.entry(dk).or_insert(0) += dv;
                    }
                }
                for (dk, dv) in n.quest_drop_deltas {
                    if dv > 0 {
                        *prev.quest_drop_deltas.entry(dk).or_insert(0) += dv;
                    }
                }
                for (vk, vv) in n.vendor_prices {
                    if vv > 0 {
                        prev.vendor_prices.insert(vk, vv);
                    }
                }
            }
            None => {
                batch.npcs.insert(key, n);
            }
        }
    }

    for o in objects {
        let key = o.id.to_string();
        match batch.objects.get_mut(&key) {
            Some(prev) => {
                if !o.name.is_empty() {
                    prev.name = o.name;
                }
                if o.zone.is_some() {
                    prev.zone = o.zone;
                }
                if o.x.is_some() {
                    prev.x = o.x;
                }
                if o.y.is_some() {
                    prev.y = o.y;
                }
                merge_spawns(&mut prev.spawns, o.spawns);
                prev.open_delta += o.open_delta.max(0);
                prev.quest_open_delta += o.quest_open_delta.max(0);
                for (dk, dv) in o.drop_deltas {
                    if dv > 0 {
                        *prev.drop_deltas.entry(dk).or_insert(0) += dv;
                    }
                }
                for (dk, dv) in o.quest_drop_deltas {
                    if dv > 0 {
                        *prev.quest_drop_deltas.entry(dk).or_insert(0) += dv;
                    }
                }
            }
            None => {
                batch.objects.insert(key, o);
            }
        }
    }

    for sp in spells {
        let key = sp.id.to_string();
        match batch.spells.get_mut(&key) {
            Some(prev) => {
                if !sp.name.is_empty() {
                    prev.name = sp.name;
                }
                if sp.rank_text.is_some() {
                    prev.rank_text = sp.rank_text;
                }
                if sp.icon.is_some() {
                    prev.icon = sp.icon;
                }
                if sp.class_name.is_some() {
                    prev.class_name = sp.class_name;
                }
                if sp.cost_text.is_some() {
                    prev.cost_text = sp.cost_text;
                }
                if sp.range_text.is_some() {
                    prev.range_text = sp.range_text;
                }
                if sp.cast_time_text.is_some() {
                    prev.cast_time_text = sp.cast_time_text;
                }
                if sp.cooldown_text.is_some() {
                    prev.cooldown_text = sp.cooldown_text;
                }
                if !sp.tooltip_lines.is_empty() {
                    prev.tooltip_lines = sp.tooltip_lines;
                }
            }
            None => {
                batch.spells.insert(key, sp);
            }
        }
    }

    for rec in recipes {
        let key = rec.spell_id.to_string();
        batch.recipes.insert(key, rec);
    }

    for zm in zone_maps {
        if !zm.zone.is_empty() && !zm.tiles.is_empty() {
            let key = zm.zone.to_ascii_lowercase();
            batch.zone_maps.insert(key, zm);
        }
    }
}

fn val_i64(v: Option<&LuaVal>) -> Option<i64> {
    v.and_then(|x| x.as_f64().map(|f| f as i64))
}

fn val_u64(v: Option<&LuaVal>) -> u64 {
    v.and_then(|x| x.as_u64()).unwrap_or(0)
}

fn val_str(v: Option<&LuaVal>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn val_i64_vec(v: Option<&LuaVal>) -> Vec<i64> {
    let Some(tbl) = v.and_then(|x| x.as_table()) else {
        return Vec::new();
    };
    let mut pairs: Vec<(usize, i64)> = tbl
        .iter()
        .filter_map(|(k, x)| {
            let idx = k.parse::<usize>().ok()?;
            let id = x.as_f64().map(|f| f as i64)?;
            (id > 0).then_some((idx, id))
        })
        .collect();
    pairs.sort_by_key(|p| p.0);
    pairs.into_iter().map(|p| p.1).collect()
}

fn val_str_vec(v: Option<&LuaVal>) -> Vec<String> {
    let Some(tbl) = v.and_then(|x| x.as_table()) else {
        return Vec::new();
    };
    let mut pairs: Vec<(usize, String)> = tbl
        .iter()
        .filter_map(|(k, x)| {
            let idx = k.parse::<usize>().ok()?;
            let s = x.as_str()?.trim().to_string();
            (!s.is_empty()).then_some((idx, s))
        })
        .collect();
    pairs.sort_by_key(|p| p.0);
    pairs.into_iter().map(|p| p.1).collect()
}

fn val_spawns_vec(v: Option<&LuaVal>) -> Vec<OutgoingSpawnPin> {
    let Some(tbl) = v.and_then(|x| x.as_table()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_, sv) in tbl.iter().take(24) {
        let Some(sobj) = sv.as_table() else { continue };
        let Some(zone) = val_str(sobj.get("zone")) else {
            continue;
        };
        let Some(x) = sobj.get("x").and_then(|v| v.as_f64()) else {
            continue;
        };
        let Some(y) = sobj.get("y").and_then(|v| v.as_f64()) else {
            continue;
        };
        let count = val_i64(sobj.get("c")).unwrap_or(1).max(1);
        if x > 0.0 && y > 0.0 {
            out.push(OutgoingSpawnPin { zone, x, y, count });
        }
    }
    out
}

fn canonical_wow_class_name(raw: &str) -> Option<String> {
    let cleaned = raw.trim();
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case("UNKNOWN") {
        return None;
    }
    let key = cleaned
        .to_ascii_uppercase()
        .replace(' ', "")
        .replace('_', "");
    let mapped = match key.as_str() {
        "WARRIOR" => "Warrior",
        "PALADIN" => "Paladin",
        "HUNTER" => "Hunter",
        "ROGUE" => "Rogue",
        "PRIEST" => "Priest",
        "DEATHKNIGHT" => "Death Knight",
        "SHAMAN" => "Shaman",
        "MAGE" => "Mage",
        "WARLOCK" => "Warlock",
        "MONK" => "Monk",
        "DRUID" => "Druid",
        "DEMONHUNTER" => "Demon Hunter",
        "EVOKER" => "Evoker",
        _ => return Some(cleaned.to_string()),
    };
    Some(mapped.to_string())
}

fn infer_faction_from_race(race: Option<&str>) -> Option<String> {
    let r = race?.trim().to_ascii_lowercase().replace(' ', "");
    match r.as_str() {
        "human" | "dwarf" | "nightelf" | "gnome" | "draenei" | "worgen" | "skyborne" => {
            Some("Alliance".to_string())
        }
        "orc" | "undead" | "scourge" | "forsaken" | "tauren" | "troll" | "bloodelf" | "goblin" => {
            Some("Horde".to_string())
        }
        _ => None,
    }
}

fn parse_lua_armory_character(
    char_key: &str,
    rec_tbl: &HashMap<String, LuaVal>,
    fallback_realm: Option<&str>,
) -> Option<OutgoingArmoryCharacter> {
    let arm_tbl = rec_tbl.get("armory").and_then(|v| v.as_table());

    let (fallback_k_realm, fallback_k_name) = char_key
        .split_once(" - ")
        .map(|(r, n)| (Some(r.trim()), Some(n.trim())))
        .unwrap_or((None, None));

    let name = arm_tbl
        .and_then(|a| val_str(a.get("name")))
        .or_else(|| val_str(rec_tbl.get("name")))
        .or_else(|| fallback_k_name.map(|s| s.to_string()))?;
    if name.is_empty() || name.eq_ignore_ascii_case("unknown") {
        return None;
    }

    let realm = arm_tbl
        .and_then(|a| val_str(a.get("realm")))
        .or_else(|| val_str(rec_tbl.get("realm")))
        .or_else(|| fallback_k_realm.map(|s| s.to_string()))
        .or_else(|| fallback_realm.map(|s| s.to_string()))
        .unwrap_or_else(|| "Forever".to_string());
    if realm.is_empty() || realm.eq_ignore_ascii_case("unknown") {
        return None;
    }

    let level = arm_tbl
        .and_then(|a| val_i64(a.get("level")))
        .or_else(|| val_i64(rec_tbl.get("level")))
        .filter(|&l| l > 0);

    let class_name = arm_tbl
        .and_then(|a| val_str(a.get("className")).or_else(|| val_str(a.get("classFile"))))
        .or_else(|| val_str(rec_tbl.get("class")))
        .and_then(|c| canonical_wow_class_name(&c));

    let race = arm_tbl
        .and_then(|a| val_str(a.get("raceName")))
        .or_else(|| val_str(rec_tbl.get("race")));

    let faction = arm_tbl
        .and_then(|a| val_str(a.get("faction")))
        .or_else(|| infer_faction_from_race(race.as_deref()));

    let guild_name = arm_tbl.and_then(|a| val_str(a.get("guild")));
    let title = arm_tbl.and_then(|a| val_str(a.get("title")));

    let mut equipment = Vec::new();
    let mut talents = OutgoingArmoryTalents::default();
    let mut stats = OutgoingArmoryStats::default();
    let mut professions = Vec::new();
    let mut reputations = Vec::new();
    let mut pvp = OutgoingArmoryPvpSummary::default();
    let mut recipes: BTreeMap<String, OutgoingArmoryRecipeBook> = BTreeMap::new();

    if let Some(arm) = arm_tbl {
        if let Some(eq_tbl) = arm.get("equipment").and_then(|v| v.as_table()) {
            let mut eq_rows: Vec<(usize, OutgoingArmoryEquippedItem)> = Vec::new();
            for (ek, ev) in eq_tbl {
                let Some(eobj) = ev.as_table() else { continue };
                let slot = val_i64(eobj.get("slot")).unwrap_or(0);
                let item_id = val_i64(eobj.get("id"))
                    .or_else(|| val_i64(eobj.get("itemId")))
                    .unwrap_or(0);
                if !(1..=19).contains(&slot) || item_id <= 0 {
                    continue;
                }
                let idx = ek.parse::<usize>().unwrap_or(slot as usize);
                eq_rows.push((
                    idx,
                    OutgoingArmoryEquippedItem {
                        slot,
                        item_id,
                        name: val_str(eobj.get("name")).unwrap_or_default(),
                        quality: val_i64(eobj.get("q"))
                            .or_else(|| val_i64(eobj.get("quality")))
                            .unwrap_or(1)
                            .clamp(0, 7),
                        item_level: val_i64(eobj.get("ilvl")).unwrap_or(0).max(0),
                        req_level: val_i64(eobj.get("rlvl")).unwrap_or(0).max(0),
                        icon: val_str(eobj.get("icon")).unwrap_or_default(),
                        equip_loc: val_str(eobj.get("equipLoc")).unwrap_or_default(),
                        type_label: val_str(eobj.get("type")).unwrap_or_default(),
                        subtype_label: val_str(eobj.get("subType")).unwrap_or_default(),
                        enchant_id: val_i64(eobj.get("enchantId")).unwrap_or(0).max(0),
                        enchant_text: val_str(eobj.get("enchantText")).unwrap_or_default(),
                        tooltip_lines: val_str_vec(eobj.get("lines")),
                    },
                ));
            }
            eq_rows.sort_by_key(|p| (p.1.slot, p.0));
            equipment = eq_rows.into_iter().map(|p| p.1).collect();
        }

        if let Some(tal_tbl) = arm.get("talents").and_then(|v| v.as_table()) {
            talents.spec_name = val_str(tal_tbl.get("specName")).unwrap_or_default();
            talents.summary = val_str(tal_tbl.get("summary")).unwrap_or_default();
            if let Some(trees_tbl) = tal_tbl.get("trees").and_then(|v| v.as_table()) {
                let mut tree_rows: Vec<(usize, OutgoingArmoryTalentTree)> = Vec::new();
                for (tk, tv) in trees_tbl {
                    let Some(tobj) = tv.as_table() else { continue };
                    let Some(tname) = val_str(tobj.get("name")) else {
                        continue;
                    };
                    let idx = tk.parse::<usize>().unwrap_or(0);
                    let mut ranks = BTreeMap::new();
                    if let Some(r_tbl) = tobj.get("ranks").and_then(|v| v.as_table()) {
                        for (rk, rv) in r_tbl {
                            if let Some(pts) = val_i64(Some(rv)).filter(|&p| p > 0) {
                                ranks.insert(rk.clone(), pts);
                            }
                        }
                    }
                    tree_rows.push((
                        idx,
                        OutgoingArmoryTalentTree {
                            name: tname,
                            points: val_i64(tobj.get("points")).unwrap_or(0).max(0),
                            icon: val_str(tobj.get("icon")).unwrap_or_default(),
                            ranks,
                        },
                    ));
                }
                tree_rows.sort_by_key(|p| p.0);
                talents.trees = tree_rows.into_iter().map(|p| p.1).collect();
            }
        }

        if let Some(st_tbl) = arm.get("stats").and_then(|v| v.as_table()) {
            let f64_field = |k: &str| st_tbl.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
            stats = OutgoingArmoryStats {
                health: val_i64(st_tbl.get("health")).unwrap_or(0).max(0),
                power: val_i64(st_tbl.get("power")).unwrap_or(0).max(0),
                power_type: val_str(st_tbl.get("powerType")).unwrap_or_default(),
                armor: val_i64(st_tbl.get("armor")).unwrap_or(0).max(0),
                strength: val_i64(st_tbl.get("strength")).unwrap_or(0).max(0),
                agility: val_i64(st_tbl.get("agility")).unwrap_or(0).max(0),
                stamina: val_i64(st_tbl.get("stamina")).unwrap_or(0).max(0),
                intellect: val_i64(st_tbl.get("intellect")).unwrap_or(0).max(0),
                spirit: val_i64(st_tbl.get("spirit")).unwrap_or(0).max(0),
                attack_power: val_i64(st_tbl.get("attackPower")).unwrap_or(0).max(0),
                spell_power: val_i64(st_tbl.get("spellPower")).unwrap_or(0).max(0),
                healing_power: val_i64(st_tbl.get("healingPower")).unwrap_or(0).max(0),
                crit_pct: f64_field("critPct"),
                spell_crit_pct: f64_field("spellCritPct"),
                dodge_pct: f64_field("dodgePct"),
                parry_pct: f64_field("parryPct"),
                block_pct: f64_field("blockPct"),
                defense: val_i64(st_tbl.get("defense")).unwrap_or(0).max(0),
            };
        }

        if let Some(prof_tbl) = arm.get("professions").and_then(|v| v.as_table()) {
            let mut prof_rows: Vec<(usize, OutgoingArmoryProfession)> = Vec::new();
            for (pk, pv) in prof_tbl {
                let Some(pobj) = pv.as_table() else { continue };
                let Some(pname) = val_str(pobj.get("name")) else {
                    continue;
                };
                let idx = pk.parse::<usize>().unwrap_or(0);
                prof_rows.push((
                    idx,
                    OutgoingArmoryProfession {
                        name: pname,
                        rank: val_i64(pobj.get("rank")).unwrap_or(0).max(0),
                        max_rank: val_i64(pobj.get("maxRank")).unwrap_or(0).max(0),
                    },
                ));
            }
            prof_rows.sort_by_key(|p| p.0);
            professions = prof_rows.into_iter().map(|p| p.1).collect();
        }

        if let Some(rep_tbl) = arm.get("reputations").and_then(|v| v.as_table()) {
            let mut rep_rows: Vec<(usize, OutgoingArmoryReputation)> = Vec::new();
            for (rk, rv) in rep_tbl {
                let Some(robj) = rv.as_table() else { continue };
                let Some(rname) = val_str(robj.get("name")) else {
                    continue;
                };
                let idx = rk.parse::<usize>().unwrap_or(0);
                rep_rows.push((
                    idx,
                    OutgoingArmoryReputation {
                        name: rname,
                        standing_id: val_i64(robj.get("standingId")).unwrap_or(4),
                        bar_min: val_i64(robj.get("barMin")).unwrap_or(0),
                        bar_max: val_i64(robj.get("barMax")).unwrap_or(0),
                        bar_value: val_i64(robj.get("barValue")).unwrap_or(0),
                    },
                ));
            }
            rep_rows.sort_by_key(|p| p.0);
            reputations = rep_rows.into_iter().map(|p| p.1).collect();
        }

        if let Some(pvp_tbl) = arm.get("pvp").and_then(|v| v.as_table()) {
            pvp = OutgoingArmoryPvpSummary {
                rank: val_i64(pvp_tbl.get("rank")).unwrap_or(0).max(0),
                rank_name: val_str(pvp_tbl.get("rankName")).unwrap_or_default(),
                rank_progress: pvp_tbl
                    .get("rankProgress")
                    .and_then(|v| match v {
                        LuaVal::Num(n) => Some(*n),
                        _ => None,
                    })
                    .unwrap_or(0.0),
                lifetime_kills: val_i64(pvp_tbl.get("lifetimeKills")).unwrap_or(0).max(0),
                lifetime_highest_rank: val_i64(pvp_tbl.get("lifetimeHighestRank"))
                    .unwrap_or(0)
                    .max(0),
                yesterday_kills: val_i64(pvp_tbl.get("yesterdayKills")).unwrap_or(0).max(0),
                yesterday_honor: val_i64(pvp_tbl.get("yesterdayHonor")).unwrap_or(0).max(0),
            };
        }

        if let Some(rec_map) = arm.get("recipes").and_then(|v| v.as_table()) {
            for (prof_name, book_val) in rec_map {
                let Some(bobj) = book_val.as_table() else {
                    continue;
                };
                let skill = val_i64(bobj.get("skill")).unwrap_or(0).max(0);
                let updated_at = val_i64(bobj.get("updatedAt")).unwrap_or(0).max(0);
                let mut items = Vec::new();
                if let Some(it_tbl) = bobj.get("items").and_then(|v| v.as_table()) {
                    for (_, iv) in it_tbl {
                        let Some(iobj) = iv.as_table() else { continue };
                        let Some(iname) = val_str(iobj.get("name")) else {
                            continue;
                        };
                        items.push(OutgoingArmoryRecipeItem {
                            name: iname,
                            item_id: val_i64(iobj.get("itemId")).unwrap_or(0).max(0),
                        });
                    }
                }
                if !items.is_empty() {
                    recipes.insert(
                        prof_name.clone(),
                        OutgoingArmoryRecipeBook {
                            skill,
                            updated_at,
                            items,
                        },
                    );
                }
            }
        }
    }

    Some(OutgoingArmoryCharacter {
        name,
        realm,
        level,
        race,
        class_name,
        faction,
        guild_name,
        title,
        equipment,
        talents,
        stats,
        professions,
        reputations,
        pvp,
        recipes,
    })
}

pub async fn sync_client_codex(
    http: &Client,
    store: &Store,
    client: &WowClient,
) -> Result<CodexSyncSummary, String> {
    let _sync_guard = codex_sync_lock().lock().await;
    let ledger = load_ledger(store);
    let mut proposed_ledger = ledger.clone();

    let mut seen_files: HashSet<PathBuf> = HashSet::new();
    let mut sv_files: Vec<PathBuf> = Vec::new();
    for account_root in client_wtf_account_roots(client) {
        for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
            let p = entry.path();
            if p.is_file()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("LiteForgeCompanion.lua")
            {
                let canon = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                if seen_files.insert(canon.clone()) {
                    sv_files.push(canon);
                }
            }
        }
    }

    sv_files.sort();

    let mut batch_flavor = normalize_codex_flavor(client.flavor, None);
    let mut batch_realm: Option<String> = None;

    let mut local_items = 0usize;
    let mut local_quests = 0usize;
    let mut local_npcs = 0usize;
    let mut local_objects = 0usize;
    let mut local_spells = 0usize;

    let mut out_items: Vec<OutgoingIngestItem> = Vec::new();
    let mut out_quests: Vec<OutgoingIngestQuest> = Vec::new();
    let mut out_npcs: Vec<OutgoingIngestNpc> = Vec::new();
    let mut out_objects: Vec<OutgoingIngestObject> = Vec::new();
    let mut out_spells: Vec<OutgoingIngestSpell> = Vec::new();
    let mut out_recipes: Vec<OutgoingIngestRecipe> = Vec::new();
    let mut out_zone_maps: Vec<OutgoingIngestZoneMap> = Vec::new();
    let mut out_armory_chars: Vec<OutgoingArmoryCharacter> = Vec::new();

    let mut combined_hasher = Sha256::new();
    let mut hashed_any_file = false;
    let mut changed_file_watermarks: Vec<String> = Vec::new();
    let mut ledger_dirty = false;

    for sv_path in sv_files {
        let Ok(raw_bytes) = fs::read(&sv_path) else {
            continue;
        };
        let file_key = sv_path.to_string_lossy().to_string();
        let file_sha = sha256_hex(&raw_bytes);
        combined_hasher.update(file_key.as_bytes());
        combined_hasher.update(b":");
        combined_hasher.update(&raw_bytes);
        combined_hasher.update(b"\n");
        hashed_any_file = true;

        // Layer 1 fast-path: skip Lua parsing entirely when LiteForgeCompanion.lua SHA-256 is unchanged
        if let Some(existing) = proposed_ledger.files.get(&file_key) {
            if !existing.last_file_sha256.is_empty() && existing.last_file_sha256 == file_sha {
                local_items += existing.cached_local_items;
                local_quests += existing.cached_local_quests;
                local_npcs += existing.cached_local_npcs;
                local_objects += existing.cached_local_objects;
                local_spells += existing.cached_local_spells;
                if !existing.cached_flavor.is_empty() {
                    batch_flavor = existing.cached_flavor.clone();
                }
                continue;
            }
        }

        let raw = String::from_utf8_lossy(&raw_bytes);
        let Some(root) = parse_lua_global_table(&raw, "LiteForgeCompanionDB") else {
            continue;
        };
        let codex_opt = root.get("codex").and_then(|v| v.as_table());
        let chars_opt = root.get("characters").and_then(|v| v.as_table());
        if codex_opt.is_none() && chars_opt.is_none() {
            continue;
        }

        if let Some(codex) = codex_opt {
            if let Some(fl) = val_str(codex.get("flavor")) {
                batch_flavor = normalize_codex_flavor(client.flavor, Some(&fl));
            }
            if batch_realm.is_none() {
                batch_realm = val_str(codex.get("realm"));
            }
        }

        let cursor = proposed_ledger.files.entry(file_key).or_default();
        cursor.last_file_sha256 = file_sha.clone();
        cursor.cached_flavor = batch_flavor.clone();
        cursor.cached_local_items = 0;
        cursor.cached_local_quests = 0;
        cursor.cached_local_npcs = 0;
        cursor.cached_local_objects = 0;
        cursor.cached_local_spells = 0;
        changed_file_watermarks.push(file_sha);
        ledger_dirty = true;

        if let Some(chars_obj) = chars_opt {
            for (ck, cv) in chars_obj {
                let Some(c_tbl) = cv.as_table() else { continue };
                let Some(arm_char) =
                    parse_lua_armory_character(ck, c_tbl, batch_realm.as_deref())
                else {
                    continue;
                };
                let char_hash = json_sha256(&arm_char);
                if cursor
                    .armory_char_hashes
                    .get(ck)
                    .map(|prev| prev == &char_hash)
                    .unwrap_or(false)
                {
                    continue;
                }
                cursor.armory_char_hashes.insert(ck.clone(), char_hash);
                out_armory_chars.push(arm_char);
            }
        }

        let Some(codex) = codex_opt else {
            continue;
        };

        if let Some(items_obj) = codex.get("items").and_then(|v| v.as_table()) {
            local_items += items_obj.len();
            cursor.cached_local_items = items_obj.len();
            for (ik, iv) in items_obj {
                let Some(obj) = iv.as_table() else { continue };
                let id = val_i64(obj.get("id"))
                    .or_else(|| ik.parse::<i64>().ok())
                    .unwrap_or(0);
                let Some(name) = val_str(obj.get("name")) else {
                    continue;
                };
                if id <= 0 {
                    continue;
                }
                let ts = val_u64(obj.get("ts")).max(1);
                let candidate = OutgoingIngestItem {
                    id,
                    name,
                    quality: val_i64(obj.get("quality")),
                    ilvl: val_i64(obj.get("ilvl")),
                    rlvl: val_i64(obj.get("rlvl")),
                    item_class: val_i64(obj.get("cls")),
                    item_subclass: val_i64(obj.get("sub")),
                    type_label: val_str(obj.get("type")),
                    subtype_label: val_str(obj.get("subType")),
                    equip_loc: val_str(obj.get("equipLoc")),
                    icon: val_str(obj.get("icon")),
                    sell_copper: val_i64(obj.get("sell")),
                    tooltip_lines: val_str_vec(obj.get("lines")),
                };
                // Layer 2 per-entity SHA-256 content dedupe: ignore repeat scans with identical item data
                let content_hash = json_sha256(&candidate);
                let prev_ts = cursor.item_ts.get(ik).copied().unwrap_or(0);
                let is_unchanged = match cursor.item_hashes.get(ik) {
                    Some(prev_h) => prev_h == &content_hash,
                    None => prev_ts > 0 && ts <= prev_ts,
                };
                cursor.item_ts.insert(ik.clone(), ts);
                cursor.item_hashes.insert(ik.clone(), content_hash);
                if is_unchanged {
                    continue;
                }
                out_items.push(candidate);
            }
        }

        if let Some(quests_obj) = codex.get("quests").and_then(|v| v.as_table()) {
            local_quests += quests_obj.len();
            cursor.cached_local_quests = quests_obj.len();
            for (qk, qv) in quests_obj {
                let Some(obj) = qv.as_table() else { continue };
                let id = val_i64(obj.get("id"))
                    .or_else(|| qk.parse::<i64>().ok())
                    .unwrap_or(0);
                let Some(name) = val_str(obj.get("name")) else {
                    continue;
                };
                if id <= 0 {
                    continue;
                }
                let ts = val_u64(obj.get("ts")).max(1);
                let candidate = OutgoingIngestQuest {
                    id,
                    name,
                    quest_level: val_i64(obj.get("qlvl")),
                    req_level: val_i64(obj.get("rlvl")),
                    zone: val_str(obj.get("zone")),
                    objectives: val_str(obj.get("obj")),
                    description: val_str(obj.get("desc")),
                    xp_reward: val_i64(obj.get("xp")),
                    money_copper: val_i64(obj.get("money")),
                    start_npc_id: val_i64(obj.get("startNpcId")),
                    end_npc_id: val_i64(obj.get("endNpcId")),
                    start_object_id: val_i64(obj.get("startObjectId")),
                    end_object_id: val_i64(obj.get("endObjectId")),
                    reward_items: val_i64_vec(obj.get("rewards")),
                    choice_items: val_i64_vec(obj.get("choices")),
                };
                let content_hash = json_sha256(&candidate);
                let prev_ts = cursor.quest_ts.get(qk).copied().unwrap_or(0);
                let is_unchanged = match cursor.quest_hashes.get(qk) {
                    Some(prev_h) => prev_h == &content_hash,
                    None => prev_ts > 0 && ts <= prev_ts,
                };
                cursor.quest_ts.insert(qk.clone(), ts);
                cursor.quest_hashes.insert(qk.clone(), content_hash);
                if is_unchanged {
                    continue;
                }
                out_quests.push(candidate);
            }
        }

        if let Some(npcs_obj) = codex.get("npcs").and_then(|v| v.as_table()) {
            local_npcs += npcs_obj.len();
            cursor.cached_local_npcs = npcs_obj.len();
            for (nk, nv) in npcs_obj {
                let Some(obj) = nv.as_table() else { continue };
                let id = val_i64(obj.get("id"))
                    .or_else(|| nk.parse::<i64>().ok())
                    .unwrap_or(0);
                if id <= 0 {
                    continue;
                }
                let name = val_str(obj.get("name")).unwrap_or_default();
                let ts = val_u64(obj.get("ts")).max(1);
                let prev_ts = cursor.npc_ts.get(nk).copied().unwrap_or(0);

                let cur_kills = val_i64(obj.get("kills")).unwrap_or(0).max(0);
                let prev_kills = cursor.npc_kills.get(nk).copied().unwrap_or(0);
                let kill_delta = if cur_kills >= prev_kills {
                    cur_kills - prev_kills
                } else {
                    cur_kills
                };
                cursor.npc_kills.insert(nk.clone(), cur_kills);

                let cur_q_kills = val_i64(obj.get("qKills")).unwrap_or(0).max(0);
                let prev_q_kills = cursor.npc_q_kills.get(nk).copied().unwrap_or(0);
                let quest_kill_delta = if cur_q_kills >= prev_q_kills {
                    cur_q_kills - prev_q_kills
                } else {
                    cur_q_kills
                };
                cursor.npc_q_kills.insert(nk.clone(), cur_q_kills);

                let mut drop_deltas: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(drops_obj) = obj.get("drops").and_then(|v| v.as_table()) {
                    let prev_map = cursor.npc_drops.entry(nk.clone()).or_default();
                    for (dk, dv) in drops_obj {
                        let cur_d = val_i64(Some(dv)).unwrap_or(0).max(0);
                        let prev_d = prev_map.get(dk).copied().unwrap_or(0);
                        let delta = if cur_d >= prev_d {
                            cur_d - prev_d
                        } else {
                            cur_d
                        };
                        prev_map.insert(dk.clone(), cur_d);
                        if delta > 0 {
                            drop_deltas.insert(dk.clone(), delta);
                        }
                    }
                }

                let mut quest_drop_deltas: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(qdrops_obj) = obj.get("qDrops").and_then(|v| v.as_table()) {
                    let prev_map = cursor.npc_q_drops.entry(nk.clone()).or_default();
                    for (dk, dv) in qdrops_obj {
                        let cur_d = val_i64(Some(dv)).unwrap_or(0).max(0);
                        let prev_d = prev_map.get(dk).copied().unwrap_or(0);
                        let delta = if cur_d >= prev_d {
                            cur_d - prev_d
                        } else {
                            cur_d
                        };
                        prev_map.insert(dk.clone(), cur_d);
                        if delta > 0 {
                            quest_drop_deltas.insert(dk.clone(), delta);
                        }
                    }
                }

                let mut all_vendor_prices: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(vend_obj) = obj.get("vendor").and_then(|v| v.as_table()) {
                    for (vk, vv) in vend_obj {
                        if let Some(p) = val_i64(Some(vv)) {
                            if p > 0 {
                                all_vendor_prices.insert(vk.clone(), p);
                            }
                        }
                    }
                }

                let sub_name = val_str(obj.get("sub"));
                let creature_type = val_str(obj.get("ctype"));
                let max_health = val_i64(obj.get("maxHp"));
                let faction = val_str(obj.get("fac"));
                let min_level =
                    val_i64(obj.get("minL")).or_else(|| val_i64(obj.get("minLvl")));
                let max_level =
                    val_i64(obj.get("maxL")).or_else(|| val_i64(obj.get("maxLvl")));
                let rank = val_i64(obj.get("rank"));
                let zone = val_str(obj.get("zone"));
                let raw_x = obj.get("x").and_then(|v| v.as_f64());
                let raw_y = obj.get("y").and_then(|v| v.as_f64());

                let mut raw_spawns = val_spawns_vec(obj.get("spawns"));
                if let (Some(z), Some(px), Some(py)) = (zone.as_deref(), raw_x, raw_y) {
                    if px > 0.0 && py > 0.0 {
                        raw_spawns.push(OutgoingSpawnPin {
                            zone: z.to_string(),
                            x: px,
                            y: py,
                            count: 1,
                        });
                    }
                }
                let seen_cells = cursor.npc_spawn_cells.entry(nk.clone()).or_default();
                let is_legacy_unseeded_cells = seen_cells.is_empty() && prev_ts > 0 && ts <= prev_ts;
                let mut new_spawns: Vec<OutgoingSpawnPin> = Vec::new();
                for sp in raw_spawns {
                    if sp.x <= 0.0 || sp.y <= 0.0 || sp.zone.trim().is_empty() {
                        continue;
                    }
                    let cell_key = spawn_cell_key(&sp.zone, sp.x, sp.y);
                    if seen_cells.insert(cell_key) && !is_legacy_unseeded_cells && new_spawns.len() < 24 {
                        new_spawns.push(OutgoingSpawnPin {
                            zone: sp.zone,
                            x: sp.x,
                            y: sp.y,
                            count: 1,
                        });
                    }
                }

                let meta_hash = json_sha256(&(
                    id,
                    &name,
                    &sub_name,
                    &creature_type,
                    max_health,
                    &faction,
                    min_level,
                    max_level,
                    rank,
                    &zone,
                    &all_vendor_prices,
                ));
                let meta_changed = match cursor.npc_hashes.get(nk) {
                    Some(prev_h) => prev_h != &meta_hash,
                    None => prev_ts == 0 || ts > prev_ts,
                };
                cursor.npc_ts.insert(nk.clone(), ts);
                cursor.npc_hashes.insert(nk.clone(), meta_hash);

                if !meta_changed
                    && new_spawns.is_empty()
                    && kill_delta == 0
                    && quest_kill_delta == 0
                    && drop_deltas.is_empty()
                    && quest_drop_deltas.is_empty()
                {
                    continue;
                }

                let vendor_prices = if meta_changed {
                    all_vendor_prices
                } else {
                    BTreeMap::new()
                };
                let mut casts: Vec<i64> = Vec::new();
                if meta_changed {
                    if let Some(ct) = obj.get("casts").and_then(|v| v.as_table()) {
                        for k in ct.keys() {
                            if let Ok(sid) = k.parse::<i64>() {
                                if sid > 0 {
                                    casts.push(sid);
                                }
                            }
                        }
                        casts.sort_unstable();
                    }
                }
                let mut teaches: BTreeMap<String, i64> = BTreeMap::new();
                if meta_changed {
                    if let Some(tt) = obj.get("teaches").and_then(|v| v.as_table()) {
                        for (tk, tv) in tt {
                            if let Ok(sid) = tk.parse::<i64>() {
                                if sid > 0 {
                                    teaches.insert(sid.to_string(), val_i64(Some(tv)).unwrap_or(0).max(0));
                                }
                            }
                        }
                    }
                }
                let mut starts_quests: Vec<i64> = Vec::new();
                let mut ends_quests: Vec<i64> = Vec::new();
                if meta_changed {
                    if let Some(st) = obj.get("startsQuests").and_then(|v| v.as_table()) {
                        for k in st.keys() {
                            if let Ok(qid) = k.parse::<i64>() {
                                if qid > 0 {
                                    starts_quests.push(qid);
                                }
                            }
                        }
                        starts_quests.sort_unstable();
                    }
                    if let Some(et) = obj.get("endsQuests").and_then(|v| v.as_table()) {
                        for k in et.keys() {
                            if let Ok(qid) = k.parse::<i64>() {
                                if qid > 0 {
                                    ends_quests.push(qid);
                                }
                            }
                        }
                        ends_quests.sort_unstable();
                    }
                }
                let mut currency_costs: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
                if meta_changed {
                    if let Some(cc) = obj.get("currencyCosts").and_then(|v| v.as_table()) {
                        for (ik, iv) in cc {
                            if ik.parse::<i64>().map(|n| n > 0).unwrap_or(false) {
                                if let Some(inner) = iv.as_table() {
                                    let mut costs = BTreeMap::new();
                                    for (ck, cv) in inner {
                                        if ck.parse::<i64>().map(|n| n > 0).unwrap_or(false) {
                                            costs.insert(ck.clone(), val_i64(Some(cv)).unwrap_or(1).max(1));
                                        }
                                    }
                                    if !costs.is_empty() {
                                        currency_costs.insert(ik.clone(), costs);
                                    }
                                }
                            }
                        }
                    }
                }
                out_npcs.push(OutgoingIngestNpc {
                    id,
                    name,
                    sub_name,
                    creature_type,
                    max_health,
                    faction,
                    min_level,
                    max_level,
                    rank,
                    zone,
                    x: if new_spawns.is_empty() { None } else { raw_x },
                    y: if new_spawns.is_empty() { None } else { raw_y },
                    spawns: new_spawns,
                    kill_delta,
                    quest_kill_delta,
                    drop_deltas,
                    quest_drop_deltas,
                    vendor_prices,
                    casts,
                    teaches,
                    starts_quests,
                    ends_quests,
                    currency_costs,
                });
            }
        }

        if let Some(objs_obj) = codex.get("objects").and_then(|v| v.as_table()) {
            local_objects += objs_obj.len();
            cursor.cached_local_objects = objs_obj.len();
            for (ok, ov) in objs_obj {
                let Some(obj) = ov.as_table() else { continue };
                let name = val_str(obj.get("name")).unwrap_or_default();
                let mut id = val_i64(obj.get("id"))
                    .or_else(|| ok.parse::<i64>().ok())
                    .unwrap_or(0);
                if id <= 0 {
                    // Preserve named world objects (herbs/veins/chests captured via UNIT_SPELLCAST_SENT)
                    let trimmed = name.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let mut h: u32 = 2166136261;
                    for b in trimmed.to_ascii_lowercase().as_bytes() {
                        h ^= *b as u32;
                        h = h.wrapping_mul(16777619);
                    }
                    id = 900_000_000 + (h as i64 % 99_000_000);
                }
                let ts = val_u64(obj.get("ts")).max(1);
                let prev_ts = cursor.object_ts.get(ok).copied().unwrap_or(0);

                let cur_opens = val_i64(obj.get("opens")).unwrap_or(0).max(0);
                let prev_opens = cursor.object_opens.get(ok).copied().unwrap_or(0);
                let open_delta = if cur_opens >= prev_opens {
                    cur_opens - prev_opens
                } else {
                    cur_opens
                };
                cursor.object_opens.insert(ok.clone(), cur_opens);

                let cur_q_opens = val_i64(obj.get("qOpens")).unwrap_or(0).max(0);
                let prev_q_opens = cursor.object_q_opens.get(ok).copied().unwrap_or(0);
                let quest_open_delta = if cur_q_opens >= prev_q_opens {
                    cur_q_opens - prev_q_opens
                } else {
                    cur_q_opens
                };
                cursor.object_q_opens.insert(ok.clone(), cur_q_opens);

                let mut drop_deltas: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(drops_obj) = obj.get("drops").and_then(|v| v.as_table()) {
                    let prev_map = cursor.object_drops.entry(ok.clone()).or_default();
                    for (dk, dv) in drops_obj {
                        let cur_d = val_i64(Some(dv)).unwrap_or(0).max(0);
                        let prev_d = prev_map.get(dk).copied().unwrap_or(0);
                        let delta = if cur_d >= prev_d {
                            cur_d - prev_d
                        } else {
                            cur_d
                        };
                        prev_map.insert(dk.clone(), cur_d);
                        if delta > 0 {
                            drop_deltas.insert(dk.clone(), delta);
                        }
                    }
                }

                let mut quest_drop_deltas: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(qdrops_obj) = obj.get("qDrops").and_then(|v| v.as_table()) {
                    let prev_map = cursor.object_q_drops.entry(ok.clone()).or_default();
                    for (dk, dv) in qdrops_obj {
                        let cur_d = val_i64(Some(dv)).unwrap_or(0).max(0);
                        let prev_d = prev_map.get(dk).copied().unwrap_or(0);
                        let delta = if cur_d >= prev_d {
                            cur_d - prev_d
                        } else {
                            cur_d
                        };
                        prev_map.insert(dk.clone(), cur_d);
                        if delta > 0 {
                            quest_drop_deltas.insert(dk.clone(), delta);
                        }
                    }
                }

                let zone = val_str(obj.get("zone"));
                let raw_x = obj.get("x").and_then(|v| v.as_f64());
                let raw_y = obj.get("y").and_then(|v| v.as_f64());
                let mut raw_spawns = val_spawns_vec(obj.get("spawns"));
                if let (Some(z), Some(px), Some(py)) = (zone.as_deref(), raw_x, raw_y) {
                    if px > 0.0 && py > 0.0 {
                        raw_spawns.push(OutgoingSpawnPin {
                            zone: z.to_string(),
                            x: px,
                            y: py,
                            count: 1,
                        });
                    }
                }
                let seen_cells = cursor.object_spawn_cells.entry(ok.clone()).or_default();
                let is_legacy_unseeded_cells = seen_cells.is_empty() && prev_ts > 0 && ts <= prev_ts;
                let mut new_spawns: Vec<OutgoingSpawnPin> = Vec::new();
                for sp in raw_spawns {
                    if sp.x <= 0.0 || sp.y <= 0.0 || sp.zone.trim().is_empty() {
                        continue;
                    }
                    let cell_key = spawn_cell_key(&sp.zone, sp.x, sp.y);
                    if seen_cells.insert(cell_key) && !is_legacy_unseeded_cells && new_spawns.len() < 24 {
                        new_spawns.push(OutgoingSpawnPin {
                            zone: sp.zone,
                            x: sp.x,
                            y: sp.y,
                            count: 1,
                        });
                    }
                }

                let meta_hash = json_sha256(&(id, &name, &zone));
                let meta_changed = match cursor.object_hashes.get(ok) {
                    Some(prev_h) => prev_h != &meta_hash,
                    None => prev_ts == 0 || ts > prev_ts,
                };
                cursor.object_ts.insert(ok.clone(), ts);
                cursor.object_hashes.insert(ok.clone(), meta_hash);

                if !meta_changed
                    && new_spawns.is_empty()
                    && open_delta == 0
                    && quest_open_delta == 0
                    && drop_deltas.is_empty()
                    && quest_drop_deltas.is_empty()
                {
                    continue;
                }
                out_objects.push(OutgoingIngestObject {
                    id,
                    name,
                    zone,
                    x: if new_spawns.is_empty() { None } else { raw_x },
                    y: if new_spawns.is_empty() { None } else { raw_y },
                    spawns: new_spawns,
                    open_delta,
                    quest_open_delta,
                    drop_deltas,
                    quest_drop_deltas,
                });
            }
        }

        if let Some(spells_obj) = codex.get("spells").and_then(|v| v.as_table()) {
            local_spells += spells_obj.len();
            cursor.cached_local_spells = spells_obj.len();
            for (sk, sv) in spells_obj {
                let Some(obj) = sv.as_table() else { continue };
                let id = val_i64(obj.get("id"))
                    .or_else(|| sk.parse::<i64>().ok())
                    .unwrap_or(0);
                let Some(name) = val_str(obj.get("name")) else {
                    continue;
                };
                if id <= 0 {
                    continue;
                }
                let ts = val_u64(obj.get("ts")).max(1);
                let candidate = OutgoingIngestSpell {
                    id,
                    name,
                    rank_text: val_str(obj.get("rank")),
                    icon: val_str(obj.get("icon")),
                    class_name: val_str(obj.get("cls")),
                    cost_text: val_str(obj.get("cost")),
                    range_text: val_str(obj.get("range")),
                    cast_time_text: val_str(obj.get("cast")),
                    cooldown_text: val_str(obj.get("cd")),
                    tooltip_lines: val_str_vec(obj.get("lines")),
                };
                let content_hash = json_sha256(&candidate);
                let prev_ts = cursor.spell_ts.get(sk).copied().unwrap_or(0);
                let is_unchanged = match cursor.spell_hashes.get(sk) {
                    Some(prev_h) => prev_h == &content_hash,
                    None => prev_ts > 0 && ts <= prev_ts,
                };
                cursor.spell_ts.insert(sk.clone(), ts);
                cursor.spell_hashes.insert(sk.clone(), content_hash);
                if is_unchanged {
                    continue;
                }
                out_spells.push(candidate);
            }
        }

        if let Some(recipes_obj) = codex.get("recipes").and_then(|v| v.as_table()) {
            for (rk, rv) in recipes_obj {
                let Some(obj) = rv.as_table() else { continue };
                let spell_id = val_i64(obj.get("id"))
                    .or_else(|| rk.parse::<i64>().ok())
                    .unwrap_or(0);
                let Some(name) = val_str(obj.get("name")) else {
                    continue;
                };
                if spell_id <= 0 {
                    continue;
                }
                let mut reagents: BTreeMap<String, i64> = BTreeMap::new();
                if let Some(re_tbl) = obj.get("reagents").and_then(|v| v.as_table()) {
                    for (ik, iv) in re_tbl {
                        if let Some(cnt) = val_i64(Some(iv)) {
                            if cnt > 0 {
                                reagents.insert(ik.clone(), cnt);
                            }
                        }
                    }
                }
                let candidate = OutgoingIngestRecipe {
                    spell_id,
                    name,
                    profession: val_str(obj.get("prof")),
                    output_item_id: val_i64(obj.get("outId")).unwrap_or(0).max(0),
                    output_count: val_i64(obj.get("outCnt")).unwrap_or(1).max(1),
                    reagents,
                };
                let content_hash = json_sha256(&candidate);
                if cursor.recipe_hashes.get(rk).map(|h| h == &content_hash).unwrap_or(false) {
                    continue;
                }
                cursor.recipe_hashes.insert(rk.clone(), content_hash);
                out_recipes.push(candidate);
            }
        }

        if let Some(zmaps_obj) = codex.get("zoneMaps").and_then(|v| v.as_table()) {
            for (zk, zv) in zmaps_obj {
                let Some(obj) = zv.as_table() else { continue };
                let Some(zone) = val_str(obj.get("zone")) else {
                    continue;
                };
                let tiles = val_i64_vec(obj.get("tiles"));
                if tiles.is_empty() {
                    continue;
                }
                let ui_map_id = val_i64(obj.get("id"))
                    .or_else(|| zk.parse::<i64>().ok())
                    .unwrap_or(0);
                let candidate = OutgoingIngestZoneMap {
                    zone,
                    ui_map_id,
                    layer_width: val_i64(obj.get("lw")).unwrap_or(1002),
                    layer_height: val_i64(obj.get("lh")).unwrap_or(668),
                    tile_width: val_i64(obj.get("tw")).unwrap_or(256),
                    tile_height: val_i64(obj.get("th")).unwrap_or(256),
                    tiles,
                };
                let content_hash = json_sha256(&candidate);
                if cursor.zone_map_hashes.get(zk) == Some(&content_hash) {
                    continue;
                }
                cursor.zone_map_hashes.insert(zk.clone(), content_hash);
                out_zone_maps.push(candidate);
            }
        }
    }

    let combined_file_sha256 = if hashed_any_file {
        let digest = combined_hasher.finalize();
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{:02x}", b));
        }
        Some(hex)
    } else {
        None
    };

    // Stage 1: Persist any newly harvested Companion SavedVariables observations into LiteForge's
    // durable local disk spool (`codex_local_spool.json`) before attempting any Cloud upload.
    let mut spool = load_local_spool(store);
    let harvested_codex = !out_items.is_empty()
        || !out_quests.is_empty()
        || !out_npcs.is_empty()
        || !out_objects.is_empty()
        || !out_spells.is_empty()
        || !out_recipes.is_empty()
        || !out_zone_maps.is_empty();
    let harvested_armory = !out_armory_chars.is_empty();

    if harvested_codex {
        let entry = spool.flavors.entry(batch_flavor.clone()).or_default();
        for wm in changed_file_watermarks {
            if !entry.source_watermarks.contains(&wm) {
                entry.source_watermarks.push(wm);
                if entry.source_watermarks.len() > 32 {
                    entry.source_watermarks.remove(0);
                }
            }
        }
        merge_into_spooled_batch(
            entry,
            batch_realm,
            out_items,
            out_quests,
            out_npcs,
            out_objects,
            out_spells,
            out_recipes,
            out_zone_maps,
        );
    }
    if harvested_armory {
        let arm_map = spool
            .armory_by_flavor
            .entry(batch_flavor.clone())
            .or_default();
        for ch in out_armory_chars {
            let key = format!(
                "{}:{}",
                ch.realm.trim().to_ascii_lowercase(),
                ch.name.trim().to_ascii_lowercase()
            );
            arm_map.insert(key, ch);
        }
    }

    if harvested_codex || harvested_armory {
        save_local_spool(store, &spool)?;
        save_ledger(store, &proposed_ledger);
    } else if ledger_dirty {
        // Persist updated file SHA-256 and per-entity hashes even when all changes were deduped
        save_ledger(store, &proposed_ledger);
    }

    let pending_summary = |sp: &CodexLocalSpool| -> (usize, usize, usize, usize, usize, i64) {
        let mut p_items = 0usize;
        let mut p_quests = 0usize;
        let mut p_npcs = 0usize;
        let mut p_objs = 0usize;
        let mut p_spells = 0usize;
        let mut p_drops = 0i64;
        for b in sp.flavors.values() {
            p_items += b.items.len();
            p_quests += b.quests.len();
            p_npcs += b.npcs.len();
            p_objs += b.objects.len();
            p_spells += b.spells.len();
            p_drops += b.total_drop_samples();
        }
        (p_items, p_quests, p_npcs, p_objs, p_spells, p_drops)
    };

    // Keep `LiteForgeCodexQueue.lua` refreshed with uncataloged Market & local Auctionator item IDs
    // so the in-game Companion addon back-scans live client tooltips & icons automatically.
    refresh_companion_codex_queue_file(http, store, client, &batch_flavor, &proposed_ledger).await;

    // Stage 2: Require Battle.net login to upload Codex discoveries to the server.
    // While logged out, observations stay safely queued on local disk so signing in catches up!
    let cfg = store.load_config();
    let Some(sess) = cfg.auth_session.filter(|s| !s.token.trim().is_empty()) else {
        let (p_items, p_quests, p_npcs, p_objs, p_spells, p_drops) = pending_summary(&spool);
        return Ok(CodexSyncSummary {
            local_items_tracked: local_items,
            local_quests_tracked: local_quests,
            local_npcs_tracked: local_npcs,
            local_objects_tracked: local_objects,
            local_spells_tracked: local_spells,
            uploaded_items: 0,
            uploaded_quests: 0,
            uploaded_npcs: 0,
            uploaded_objects: 0,
            uploaded_spells: 0,
            uploaded_drop_samples: 0,
            requires_auth: true,
            pending_items: p_items,
            pending_quests: p_quests,
            pending_npcs: p_npcs,
            pending_objects: p_objs,
            pending_spells: p_spells,
            pending_drop_samples: p_drops,
            client_id: Some(client.id.clone()),
            file_sha256: combined_file_sha256,
            batch_sha256: proposed_ledger
                .last_uploaded_batch_sha256
                .get(&batch_flavor)
                .cloned(),
            last_uploaded_at: proposed_ledger.last_uploaded_at.get(&batch_flavor).copied(),
        });
    };

    // Flush any queued Companion Armory character snapshots under the signed-in Battle.net account
    if !spool.armory_by_flavor.is_empty() {
        let armory_url = format!(
            "{}/api/v1/armory/sync-companion",
            effective_server_url(store)
        );
        let arm_flavors: Vec<String> = spool.armory_by_flavor.keys().cloned().collect();
        let mut arm_spool_changed = false;
        for afl in arm_flavors {
            let chars: Vec<OutgoingArmoryCharacter> = spool
                .armory_by_flavor
                .get(&afl)
                .map(|m| m.values().cloned().collect())
                .unwrap_or_default();
            if chars.is_empty() {
                spool.armory_by_flavor.remove(&afl);
                arm_spool_changed = true;
                continue;
            }
            let body = serde_json::json!({
                "flavor": afl,
                "characters": chars,
            });
            if let Ok(resp) = http
                .post(&armory_url)
                .bearer_auth(sess.token.trim())
                .json(&body)
                .timeout(std::time::Duration::from_secs(12))
                .send()
                .await
            {
                if resp.status().is_success() {
                    spool.armory_by_flavor.remove(&afl);
                    arm_spool_changed = true;
                }
            }
        }
        if arm_spool_changed {
            let _ = save_local_spool(store, &spool);
        }
    }

    // Collect all non-empty spooled flavor batches (prioritizing the active client flavor first)
    let mut flavors_to_flush: Vec<String> = Vec::new();
    if spool
        .flavors
        .get(&batch_flavor)
        .map(|b| !b.is_empty())
        .unwrap_or(false)
    {
        flavors_to_flush.push(batch_flavor.clone());
    }
    for (fl, b) in &spool.flavors {
        if !b.is_empty() && !flavors_to_flush.contains(fl) {
            flavors_to_flush.push(fl.clone());
        }
    }

    if flavors_to_flush.is_empty() {
        return Ok(CodexSyncSummary {
            local_items_tracked: local_items,
            local_quests_tracked: local_quests,
            local_npcs_tracked: local_npcs,
            local_objects_tracked: local_objects,
            local_spells_tracked: local_spells,
            uploaded_items: 0,
            uploaded_quests: 0,
            uploaded_npcs: 0,
            uploaded_objects: 0,
            uploaded_spells: 0,
            uploaded_drop_samples: 0,
            requires_auth: false,
            pending_items: 0,
            pending_quests: 0,
            pending_npcs: 0,
            pending_objects: 0,
            pending_spells: 0,
            pending_drop_samples: 0,
            client_id: Some(client.id.clone()),
            file_sha256: combined_file_sha256,
            batch_sha256: proposed_ledger
                .last_uploaded_batch_sha256
                .get(&batch_flavor)
                .cloned(),
            last_uploaded_at: proposed_ledger.last_uploaded_at.get(&batch_flavor).copied(),
        });
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct IngestResp {
        items_upserted: usize,
        quests_upserted: usize,
        npcs_upserted: usize,
        #[serde(default)]
        objects_upserted: usize,
        #[serde(default)]
        spells_upserted: usize,
        drop_samples_added: i64,
    }

    let url = format!("{}/api/v1/db/ingest", effective_server_url(store));
    let mut total_up_items = 0usize;
    let mut total_up_quests = 0usize;
    let mut total_up_npcs = 0usize;
    let mut total_up_objs = 0usize;
    let mut total_up_spells = 0usize;
    let mut total_up_drops = 0i64;
    let mut first_err: Option<String> = None;

    for fl in flavors_to_flush {
        let Some(spooled) = spool.flavors.get(&fl).cloned() else {
            continue;
        };
        let mut items: Vec<OutgoingIngestItem> = spooled.items.into_values().collect();
        let mut quests: Vec<OutgoingIngestQuest> = spooled.quests.into_values().collect();
        let mut npcs: Vec<OutgoingIngestNpc> = spooled.npcs.into_values().collect();
        let mut objects: Vec<OutgoingIngestObject> = spooled.objects.into_values().collect();
        let mut spells: Vec<OutgoingIngestSpell> = spooled.spells.into_values().collect();
        let mut recipes: Vec<OutgoingIngestRecipe> = spooled.recipes.into_values().collect();
        let mut zone_maps: Vec<OutgoingIngestZoneMap> = spooled.zone_maps.into_values().collect();
        items.sort_by_key(|x| x.id);
        quests.sort_by_key(|x| x.id);
        npcs.sort_by_key(|x| x.id);
        objects.sort_by_key(|x| x.id);
        spells.sort_by_key(|x| x.id);
        recipes.sort_by_key(|x| x.spell_id);
        zone_maps.sort_by(|a, b| a.zone.cmp(&b.zone));

        // Layer 3 batch SHA-256 dedupe: deterministic digest over sorted entities + source watermarks
        let batch_sha = json_sha256(&(
            &fl,
            &spooled.realm,
            &items,
            &quests,
            &npcs,
            &objects,
            &spells,
            &recipes,
            &zone_maps,
            &spooled.source_watermarks,
        ));
        if proposed_ledger
            .last_uploaded_batch_sha256
            .get(&fl)
            .map(|prev| prev == &batch_sha)
            .unwrap_or(false)
        {
            spool.flavors.remove(&fl);
            save_local_spool(store, &spool)?;
            continue;
        }

        let payload = OutgoingIngestPayload {
            flavor: fl.clone(),
            realm: spooled.realm,
            contributor: Some(sess.user.battletag.clone()),
            batch_sha256: Some(batch_sha.clone()),
            items,
            quests,
            npcs,
            objects,
            spells,
            recipes,
            zone_maps,
        };

        let json_bytes = serde_json::to_vec(&payload)
            .map_err(|e| format!("Failed serializing Codex batch: {}", e))?;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&json_bytes)
            .map_err(|e| format!("Failed compressing Codex batch: {}", e))?;
        let gz_bytes = encoder
            .finish()
            .map_err(|e| format!("Failed finishing Codex gzip: {}", e))?;

        let resp_res = http
            .post(&url)
            .header("Content-Type", "application/json")
            .header("Content-Encoding", "gzip")
            .bearer_auth(sess.token.trim())
            .body(gz_bytes)
            .send()
            .await;

        match resp_res {
            Ok(resp) if resp.status().is_success() => {
                let parsed: IngestResp = resp
                    .json()
                    .await
                    .map_err(|e| format!("Invalid Codex server response: {}", e))?;
                total_up_items += parsed.items_upserted;
                total_up_quests += parsed.quests_upserted;
                total_up_npcs += parsed.npcs_upserted;
                total_up_objs += parsed.objects_upserted;
                total_up_spells += parsed.spells_upserted;
                total_up_drops += parsed.drop_samples_added;
                proposed_ledger
                    .last_uploaded_batch_sha256
                    .insert(fl.clone(), batch_sha);
                proposed_ledger
                    .last_uploaded_at
                    .insert(fl.clone(), now_unix_secs());
                save_ledger(store, &proposed_ledger);
                spool.flavors.remove(&fl);
                save_local_spool(store, &spool)?;
            }
            Ok(resp) => {
                if first_err.is_none() {
                    first_err = Some(format!(
                        "Codex server returned HTTP {}",
                        resp.status().as_u16()
                    ));
                }
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(format!("Failed uploading Codex discoveries: {}", e));
                }
            }
        }
    }

    if let Some(err) = first_err {
        if total_up_items == 0
            && total_up_quests == 0
            && total_up_npcs == 0
            && total_up_objs == 0
            && total_up_spells == 0
            && total_up_drops == 0
        {
            return Err(err);
        }
    }

    let (p_items, p_quests, p_npcs, p_objs, p_spells, p_drops) = pending_summary(&spool);

    Ok(CodexSyncSummary {
        local_items_tracked: local_items,
        local_quests_tracked: local_quests,
        local_npcs_tracked: local_npcs,
        local_objects_tracked: local_objects,
        local_spells_tracked: local_spells,
        uploaded_items: total_up_items,
        uploaded_quests: total_up_quests,
        uploaded_npcs: total_up_npcs,
        uploaded_objects: total_up_objs,
        uploaded_spells: total_up_spells,
        uploaded_drop_samples: total_up_drops,
        requires_auth: false,
        pending_items: p_items,
        pending_quests: p_quests,
        pending_npcs: p_npcs,
        pending_objects: p_objs,
        pending_spells: p_spells,
        pending_drop_samples: p_drops,
        client_id: Some(client.id.clone()),
        file_sha256: combined_file_sha256,
        batch_sha256: proposed_ledger
            .last_uploaded_batch_sha256
            .get(&batch_flavor)
            .cloned(),
        last_uploaded_at: proposed_ledger.last_uploaded_at.get(&batch_flavor).copied(),
    })
}

async fn refresh_companion_codex_queue_file(
    http: &Client,
    store: &Store,
    client: &WowClient,
    flavor: &str,
    ledger: &CodexSyncLedger,
) {
    let codex_addon_dir = std::path::Path::new(&client.addons_path).join("LiteForgeCompanion_Codex");
    if !codex_addon_dir.is_dir() {
        return;
    }

    let mut candidate_ids: std::collections::BTreeSet<u32> =
        crate::market::collect_local_ah_item_ids(client, &store.data_dir())
            .into_iter()
            .collect();

    let missing_url = format!(
        "{}/api/v1/db/missing-market-items?flavor={}&limit=15000",
        effective_server_url(store),
        flavor
    );
    if let Ok(resp) = http
        .get(&missing_url)
        .timeout(std::time::Duration::from_secs(4))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(arr) = val.get("itemIds").and_then(|v| v.as_array()) {
                    for id_val in arr {
                        if let Some(id) = id_val.as_u64() {
                            if id > 0 && id < 5_000_000 {
                                candidate_ids.insert(id as u32);
                            }
                        }
                    }
                }
            }
        }
    }

    let mut already_local: HashSet<u32> = HashSet::new();
    for cursor in ledger.files.values() {
        if cursor.cached_flavor == flavor || cursor.cached_flavor.is_empty() {
            for k in cursor.item_hashes.keys() {
                if let Ok(id) = k.parse::<u32>() {
                    already_local.insert(id);
                }
            }
        }
    }

    let queued: Vec<u32> = candidate_ids
        .into_iter()
        .filter(|id| !already_local.contains(id))
        .take(20_000)
        .collect();

    let ids_csv = queued
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let lua_body = format!(
        "LiteForgeCodexQueue = {{ flavor = {:?}, count = {}, itemIds = {{{}}} }}\n",
        flavor,
        queued.len(),
        ids_csv
    );

    let queue_path = codex_addon_dir.join("LiteForgeCodexQueue.lua");
    let unchanged = fs::read_to_string(&queue_path)
        .map(|prev| prev == lua_body)
        .unwrap_or(false);
    if !unchanged {
        let _ = fs::write(&queue_path, lua_body);
    }
}

pub async fn fetch_codex_json(
    http: &Client,
    store: &Store,
    rel_path_and_query: &str,
) -> Result<Value, String> {
    let url = format!("{}{}", effective_server_url(store), rel_path_and_query);
    let mut req = http.get(&url);
    if let Some(sess) = store.load_config().auth_session {
        if !sess.token.trim().is_empty() {
            req = req.bearer_auth(sess.token.trim());
        }
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge DB server: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("LiteForge DB returned HTTP {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid LiteForge DB JSON: {}", e))
}

pub async fn post_codex_comment(
    http: &Client,
    store: &Store,
    flavor: &str,
    kind: &str,
    id: i64,
    body: &str,
) -> Result<Value, String> {
    let sess = store
        .load_config()
        .auth_session
        .filter(|s| !s.token.trim().is_empty())
        .ok_or_else(|| "Sign in with Battle.net to post Codex comments.".to_string())?;
    let url = format!("{}/api/v1/db/comments", effective_server_url(store));
    let resp = http
        .post(&url)
        .bearer_auth(sess.token.trim())
        .json(&serde_json::json!({
            "flavor": flavor,
            "kind": kind,
            "id": id,
            "body": body,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge DB server: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("LiteForge DB returned HTTP {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid LiteForge DB JSON: {}", e))
}

pub async fn delete_codex_comment(
    http: &Client,
    store: &Store,
    comment_id: i64,
) -> Result<Value, String> {
    let sess = store
        .load_config()
        .auth_session
        .filter(|s| !s.token.trim().is_empty())
        .ok_or_else(|| "Authentication required.".to_string())?;
    let url = format!(
        "{}/api/v1/db/comments/{}",
        effective_server_url(store),
        comment_id
    );
    let resp = http
        .delete(&url)
        .bearer_auth(sess.token.trim())
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge DB server: {}", e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!("LiteForge DB returned HTTP {}", status.as_u16()));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid LiteForge DB JSON: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LiteForgeAuthSession, LiteForgeAuthUser};
    use flate2::read::GzDecoder;
    use std::io::Read;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn spools_companion_discoveries_to_local_disk_until_bnet_login_catches_up() {
        let tmp = tempfile::tempdir().unwrap();
        let wow_dir = tmp.path().join("WoWForever");
        let addons_dir = wow_dir.join("Interface").join("AddOns");
        let sv_dir = wow_dir
            .join("WTF")
            .join("Account")
            .join("HERO")
            .join("SavedVariables");
        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(&sv_dir).unwrap();

        let sv_path = sv_dir.join("LiteForgeCompanion.lua");
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["codex"] = {
    ["flavor"] = "forever",
    ["realm"] = "PvP-Horde",
    ["items"] = {
      ["19019"] = {
        ["id"] = 19019,
        ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 80,
        ["ts"] = 100,
      },
    },
    ["quests"] = {
      ["7786"] = {
        ["id"] = 7786,
        ["name"] = "Thunderaan the Windseeker",
        ["qlvl"] = 60,
        ["ts"] = 100,
      },
    },
    ["npcs"] = {
      ["14435"] = {
        ["id"] = 14435,
        ["name"] = "Prince Thunderaan",
        ["minLvl"] = 63,
        ["maxLvl"] = 63,
        ["kills"] = 2,
        ["drops"] = {
          ["19019"] = 1,
        },
        ["ts"] = 100,
      },
    },
  },
}
"#,
        )
        .unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received: Arc<Mutex<Vec<(Option<String>, Value)>>> = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = received.clone();

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let mut expected_len: Option<usize> = None;
                let mut header_end: Option<usize> = None;
                loop {
                    let Ok(n) = stream.read(&mut buf).await else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        expected_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, expected_len) {
                        if raw.len() >= he + cl {
                            break;
                        }
                    }
                }
                if let Some(he) = header_end {
                    let hdr_str = String::from_utf8_lossy(&raw[..he]);
                    let mut auth_hdr = None;
                    for line in hdr_str.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("authorization") {
                                auth_hdr = Some(v.trim().to_string());
                            }
                        }
                    }
                    let body = &raw[he..];
                    let mut dec = GzDecoder::new(body);
                    let mut json_bytes = Vec::new();
                    if dec.read_to_end(&mut json_bytes).is_ok() {
                        if let Ok(val) = serde_json::from_slice::<Value>(&json_bytes) {
                            rec_clone.lock().unwrap().push((auth_hdr, val));
                        }
                    }
                }
                let resp_body = r#"{"itemsUpserted":1,"questsUpserted":1,"npcsUpserted":1,"objectsUpserted":0,"spellsUpserted":0,"dropSamplesAdded":2}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let store_dir = tmp.path().join("store");
        let store = Store::with_dir(store_dir.clone());
        let mut cfg = store.load_config();
        cfg.market_server_url = Some(format!("http://127.0.0.1:{}", port));
        cfg.auth_session = None;
        store.save_config(&cfg).unwrap();

        let client = WowClient {
            id: "test-forever-codex".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: wow_dir.to_string_lossy().to_string(),
            addons_path: addons_dir.to_string_lossy().to_string(),
            manual: true,
        };
        let http = Client::new();

        // 1. Logged out: harvests Companion SavedVariables to codex_local_spool.json with zero HTTP calls
        let s1 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(s1.requires_auth);
        assert_eq!(s1.uploaded_items, 0);
        assert_eq!(s1.pending_items, 1);
        assert_eq!(s1.pending_quests, 1);
        assert_eq!(s1.pending_npcs, 1);
        assert_eq!(s1.pending_drop_samples, 1);
        assert_eq!(received.lock().unwrap().len(), 0);
        assert!(store_dir.join(CODEX_LOCAL_SPOOL_FILE).is_file());

        // 2. Additional kills & drops while still logged out accumulate into local disk spool
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["codex"] = {
    ["flavor"] = "forever",
    ["realm"] = "PvP-Horde",
    ["items"] = {
      ["19019"] = {
        ["id"] = 19019,
        ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 80,
        ["ts"] = 100,
      },
    },
    ["quests"] = {
      ["7786"] = {
        ["id"] = 7786,
        ["name"] = "Thunderaan the Windseeker",
        ["qlvl"] = 60,
        ["ts"] = 100,
      },
    },
    ["npcs"] = {
      ["14435"] = {
        ["id"] = 14435,
        ["name"] = "Prince Thunderaan",
        ["minLvl"] = 63,
        ["maxLvl"] = 63,
        ["kills"] = 5,
        ["drops"] = {
          ["19019"] = 2,
        },
        ["ts"] = 200,
      },
    },
  },
}
"#,
        )
        .unwrap();

        let s2 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(s2.requires_auth);
        assert_eq!(s2.pending_npcs, 1);
        assert_eq!(s2.pending_drop_samples, 2);
        assert_eq!(received.lock().unwrap().len(), 0);

        // 3. Signing in with Battle.net flushes the accumulated local disk spool in a single catch-up sync
        cfg.auth_session = Some(LiteForgeAuthSession {
            token: "tok_bnet_codex_999".to_string(),
            user: LiteForgeAuthUser {
                id: 42,
                bnet_sub: "bnet_42".to_string(),
                battletag: "Kaizoku#11304".to_string(),
                created_at: 1_797_600_000,
            },
            logged_in_at: 1_797_600_000,
        });
        store.save_config(&cfg).unwrap();

        let s3 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(!s3.requires_auth);
        assert_eq!(s3.uploaded_items, 1);
        assert_eq!(s3.uploaded_quests, 1);
        assert_eq!(s3.uploaded_npcs, 1);
        assert_eq!(s3.uploaded_drop_samples, 2);
        assert_eq!(s3.pending_items, 0);
        assert_eq!(s3.pending_npcs, 0);
        assert_eq!(s3.pending_drop_samples, 0);

        let calls = received.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0.as_deref(), Some("Bearer tok_bnet_codex_999"));
        assert_eq!(calls[0].1["contributor"], "Kaizoku#11304");
        assert_eq!(calls[0].1["flavor"], "forever");
        assert_eq!(calls[0].1["npcs"][0]["killDelta"], 5);
        assert_eq!(calls[0].1["npcs"][0]["dropDeltas"]["19019"], 2);
        assert_eq!(
            calls[0].1["batchSha256"].as_str().map(str::len),
            Some(64),
            "Outgoing payload must include 64-char SHA-256 batch hash"
        );
    }

    #[tokio::test]
    async fn hashes_saved_variables_and_entity_contents_to_prevent_duplicate_uploads() {
        let tmp = tempfile::tempdir().unwrap();
        let wow_dir = tmp.path().join("WoWForever");
        let addons_dir = wow_dir.join("Interface").join("AddOns");
        let sv_dir = wow_dir
            .join("WTF")
            .join("Account")
            .join("HERO")
            .join("SavedVariables");
        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(&sv_dir).unwrap();

        let sv_path = sv_dir.join("LiteForgeCompanion.lua");
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["codex"] = {
    ["flavor"] = "forever",
    ["realm"] = "PvP-Horde",
    ["items"] = {
      ["19019"] = {
        ["id"] = 19019,
        ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 80,
        ["ts"] = 100,
      },
    },
    ["npcs"] = {
      ["14435"] = {
        ["id"] = 14435,
        ["name"] = "Prince Thunderaan",
        ["minL"] = 63,
        ["maxL"] = 63,
        ["zone"] = "Silithus",
        ["spawns"] = {
          ["Silithus:44:38"] = { ["zone"] = "Silithus", ["x"] = 22.1, ["y"] = 19.0, ["c"] = 1 },
        },
        ["kills"] = 1,
        ["drops"] = {},
        ["ts"] = 100,
      },
    },
  },
}
"#,
        )
        .unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
        let rec_clone = received.clone();

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let mut expected_len: Option<usize> = None;
                let mut header_end: Option<usize> = None;
                loop {
                    let Ok(n) = stream.read(&mut buf).await else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        expected_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, expected_len) {
                        if raw.len() >= he + cl {
                            break;
                        }
                    }
                }
                if let Some(he) = header_end {
                    let body = &raw[he..];
                    let mut dec = GzDecoder::new(body);
                    let mut json_bytes = Vec::new();
                    if dec.read_to_end(&mut json_bytes).is_ok() {
                        if let Ok(val) = serde_json::from_slice::<Value>(&json_bytes) {
                            rec_clone.lock().unwrap().push(val);
                        }
                    }
                }
                let resp_body = r#"{"itemsUpserted":1,"questsUpserted":0,"npcsUpserted":1,"objectsUpserted":0,"spellsUpserted":0,"dropSamplesAdded":0}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let store = Store::with_dir(tmp.path().join("store"));
        let mut cfg = store.load_config();
        cfg.market_server_url = Some(format!("http://127.0.0.1:{}", port));
        cfg.auth_session = Some(LiteForgeAuthSession {
            token: "tok_hash_test".to_string(),
            user: LiteForgeAuthUser {
                id: 7,
                bnet_sub: "bnet_7".to_string(),
                battletag: "Kaizoku#11304".to_string(),
                created_at: 1_797_600_000,
            },
            logged_in_at: 1_797_600_000,
        });
        store.save_config(&cfg).unwrap();

        let client = WowClient {
            id: "test-forever-hash".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: wow_dir.to_string_lossy().to_string(),
            addons_path: addons_dir.to_string_lossy().to_string(),
            manual: true,
        };
        let http = Client::new();

        // 1. Initial upload succeeds and records file SHA-256 + batch SHA-256
        let r1 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(r1.uploaded_any());
        assert_eq!(received.lock().unwrap().len(), 1);
        let sha_a = r1.file_sha256.clone().expect("file sha256 recorded");
        let batch_a = r1.batch_sha256.clone().expect("batch sha256 recorded");

        // 2. Unchanged file SHA-256 on next 10-minute poll performs zero uploads (Layer 1 fast-path)
        let r2 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(!r2.uploaded_any());
        assert_eq!(r2.file_sha256.as_deref(), Some(sha_a.as_str()));
        assert_eq!(r2.local_items_tracked, 1);
        assert_eq!(r2.local_npcs_tracked, 1);
        assert_eq!(received.lock().unwrap().len(), 1);

        // 3. Re-hovering the same item & NPC bumps Lua `ts` and `spawns.c` (changing file SHA-256)
        //    without any new metadata or kills -> Layer 2 entity content hash skips 100% of duplicates!
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["codex"] = {
    ["flavor"] = "forever",
    ["realm"] = "PvP-Horde",
    ["items"] = {
      ["19019"] = {
        ["id"] = 19019,
        ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 80,
        ["ts"] = 950,
      },
    },
    ["npcs"] = {
      ["14435"] = {
        ["id"] = 14435,
        ["name"] = "Prince Thunderaan",
        ["minL"] = 63,
        ["maxL"] = 63,
        ["zone"] = "Silithus",
        ["spawns"] = {
          ["Silithus:44:38"] = { ["zone"] = "Silithus", ["x"] = 22.1, ["y"] = 19.0, ["c"] = 14 },
        },
        ["kills"] = 1,
        ["drops"] = {},
        ["ts"] = 950,
      },
    },
  },
}
"#,
        )
        .unwrap();

        let r3 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(!r3.uploaded_any(), "Must not re-upload unchanged entities on ts bump");
        assert_ne!(r3.file_sha256.as_deref(), Some(sha_a.as_str()));
        assert_eq!(received.lock().unwrap().len(), 1);

        // 4. Logging a newly discovered item + enriching 19019 with tooltip lines uploads ONLY the new/changed items!
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["codex"] = {
    ["flavor"] = "forever",
    ["realm"] = "PvP-Horde",
    ["items"] = {
      ["19019"] = {
        ["id"] = 19019,
        ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 80,
        ["lines"] = { [1] = "Chance on hit: Blasts your enemy with lightning." },
        ["ts"] = 1200,
      },
      ["18564"] = {
        ["id"] = 18564,
        ["name"] = "Bindings of the Windseeker",
        ["quality"] = 5,
        ["ilvl"] = 70,
        ["ts"] = 1200,
      },
    },
    ["npcs"] = {
      ["14435"] = {
        ["id"] = 14435,
        ["name"] = "Prince Thunderaan",
        ["minL"] = 63,
        ["maxL"] = 63,
        ["zone"] = "Silithus",
        ["spawns"] = {
          ["Silithus:44:38"] = { ["zone"] = "Silithus", ["x"] = 22.1, ["y"] = 19.0, ["c"] = 15 },
        },
        ["kills"] = 1,
        ["drops"] = {},
        ["ts"] = 1200,
      },
    },
  },
}
"#,
        )
        .unwrap();

        let r4 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(r4.uploaded_any());
        assert_ne!(r4.batch_sha256.as_deref(), Some(batch_a.as_str()));
        let calls = received.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1]["items"].as_array().unwrap().len(), 2);
        assert_eq!(
            calls[1]["npcs"].as_array().unwrap().len(),
            0,
            "Unchanged NPC must not be re-uploaded alongside new items"
        );
    }

    #[tokio::test]
    async fn syncs_companion_character_armory_gear_talents_and_stats_on_bnet_login() {
        let tmp = tempfile::tempdir().unwrap();
        let wow_dir = tmp.path().join("WoWForever");
        let addons_dir = wow_dir.join("Interface").join("AddOns");
        let sv_dir = wow_dir
            .join("WTF")
            .join("Account")
            .join("HERO")
            .join("SavedVariables");
        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(&sv_dir).unwrap();

        let sv_path = sv_dir.join("LiteForgeCompanion.lua");
        fs::write(
            &sv_path,
            r#"LiteForgeCompanionDB = {
  ["characters"] = {
    ["Forever - Thrall"] = {
      ["name"] = "Thrall",
      ["realm"] = "Forever",
      ["class"] = "SHAMAN",
      ["race"] = "Orc",
      ["level"] = 60,
      ["armory"] = {
        ["name"] = "Thrall",
        ["realm"] = "Forever",
        ["level"] = 60,
        ["className"] = "Shaman",
        ["raceName"] = "Orc",
        ["faction"] = "Horde",
        ["guild"] = "Warchiefs",
        ["equipment"] = {
          [1] = {
            ["slot"] = 16,
            ["id"] = 19019,
            ["name"] = "Thunderfury, Blessed Blade of the Windseeker",
            ["q"] = 5,
            ["ilvl"] = 80,
            ["rlvl"] = 60,
            ["icon"] = "inv_sword_39",
            ["equipLoc"] = "INVTYPE_WEAPON",
            ["enchantId"] = 1900,
            ["enchantText"] = "Crusader",
            ["lines"] = { [1] = "One-Hand   Sword", [2] = "+5 Agility" },
          },
        },
        ["talents"] = {
          ["specName"] = "Elemental",
          ["summary"] = "31 / 0 / 20",
          ["trees"] = {
            [1] = {
              ["name"] = "Elemental",
              ["points"] = 31,
              ["icon"] = "spell_nature_lightning",
              ["ranks"] = { ["0:1"] = 5 },
            },
          },
        },
        ["stats"] = {
          ["health"] = 4820,
          ["power"] = 5610,
          ["powerType"] = "Mana",
          ["armor"] = 3450,
          ["intellect"] = 290,
          ["spellPower"] = 412,
        },
        ["professions"] = {
          [1] = { ["name"] = "Alchemy", ["rank"] = 300, ["maxRank"] = 300 },
        },
      },
    },
  },
}
"#,
        )
        .unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let armory_calls: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
        let rec_arm = armory_calls.clone();

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let mut expected_len: Option<usize> = None;
                let mut header_end: Option<usize> = None;
                loop {
                    let Ok(n) = stream.read(&mut buf).await else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        expected_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, expected_len) {
                        if raw.len() >= he + cl {
                            break;
                        }
                    }
                }
                if let Some(he) = header_end {
                    let hdr_str = String::from_utf8_lossy(&raw[..he]);
                    let req_line = hdr_str.lines().next().unwrap_or("").to_string();
                    let body = &raw[he..];
                    if let Ok(val) = serde_json::from_slice::<Value>(body) {
                        rec_arm.lock().unwrap().push((req_line, val));
                    }
                }
                let resp_body = r#"{"ok":true,"upserted":1}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let store = Store::with_dir(tmp.path().join("store"));
        let mut cfg = store.load_config();
        cfg.market_server_url = Some(format!("http://127.0.0.1:{}", port));
        cfg.auth_session = None;
        store.save_config(&cfg).unwrap();

        let client = WowClient {
            id: "test-forever-armory".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: wow_dir.to_string_lossy().to_string(),
            addons_path: addons_dir.to_string_lossy().to_string(),
            manual: true,
        };
        let http = Client::new();

        // Logged out: spools armory character to local disk without network calls
        let s1 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(s1.requires_auth);
        assert_eq!(armory_calls.lock().unwrap().len(), 0);

        // Logged in: uploads spooled armory snapshot to POST /api/v1/armory/sync-companion
        cfg.auth_session = Some(LiteForgeAuthSession {
            token: "tok_armory_sync".to_string(),
            user: LiteForgeAuthUser {
                id: 9,
                bnet_sub: "bnet_9".to_string(),
                battletag: "Thrall#1337".to_string(),
                created_at: 1_797_600_000,
            },
            logged_in_at: 1_797_600_000,
        });
        store.save_config(&cfg).unwrap();

        let s2 = sync_client_codex(&http, &store, &client).await.unwrap();
        assert!(!s2.requires_auth);
        let calls = armory_calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].0.contains("POST /api/v1/armory/sync-companion"));
        assert_eq!(calls[0].1["flavor"], "forever");
        assert_eq!(calls[0].1["characters"][0]["name"], "Thrall");
        assert_eq!(calls[0].1["characters"][0]["className"], "Shaman");
        assert_eq!(calls[0].1["characters"][0]["equipment"][0]["itemId"], 19019);
        assert_eq!(calls[0].1["characters"][0]["equipment"][0]["enchantText"], "Crusader");
        assert_eq!(calls[0].1["characters"][0]["talents"]["summary"], "31 / 0 / 20");
        assert_eq!(calls[0].1["characters"][0]["stats"]["spellPower"], 412);
    }
}
