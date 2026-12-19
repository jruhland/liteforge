use crate::community::{effective_server_url, flavor_to_wire};
use crate::companion::{client_wtf_account_roots, parse_lua_global_table, LuaVal};
use crate::models::{WowClient, WowFlavor};
use crate::store::Store;
use flate2::{write::GzEncoder, Compression};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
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
    item_ts: HashMap<String, u64>,
    #[serde(default)]
    quest_ts: HashMap<String, u64>,
    #[serde(default)]
    npc_ts: HashMap<String, u64>,
    #[serde(default)]
    npc_kills: HashMap<String, i64>,
    #[serde(default)]
    npc_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    object_ts: HashMap<String, u64>,
    #[serde(default)]
    object_opens: HashMap<String, i64>,
    #[serde(default)]
    object_drops: HashMap<String, HashMap<String, i64>>,
    #[serde(default)]
    spell_ts: HashMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CodexSyncLedger {
    #[serde(default)]
    files: HashMap<String, FileSyncCursor>,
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
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    drop_deltas: HashMap<String, i64>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    vendor_prices: HashMap<String, i64>,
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
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    drop_deltas: HashMap<String, i64>,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpooledFlavorBatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    realm: Option<String>,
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
}

impl SpooledFlavorBatch {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.quests.is_empty()
            && self.npcs.is_empty()
            && self.objects.is_empty()
            && self.spells.is_empty()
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
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingIngestPayload {
    flavor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    realm: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contributor: Option<String>,
    items: Vec<OutgoingIngestItem>,
    quests: Vec<OutgoingIngestQuest>,
    npcs: Vec<OutgoingIngestNpc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    objects: Vec<OutgoingIngestObject>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    spells: Vec<OutgoingIngestSpell>,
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
                for (dk, dv) in n.drop_deltas {
                    if dv > 0 {
                        *prev.drop_deltas.entry(dk).or_insert(0) += dv;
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
                for (dk, dv) in o.drop_deltas {
                    if dv > 0 {
                        *prev.drop_deltas.entry(dk).or_insert(0) += dv;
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

    for sv_path in sv_files {
        let Ok(raw) = fs::read_to_string(&sv_path) else {
            continue;
        };
        let Some(root) = parse_lua_global_table(&raw, "LiteForgeCompanionDB") else {
            continue;
        };
        let Some(codex) = root.get("codex").and_then(|v| v.as_table()) else {
            continue;
        };

        if let Some(fl) = val_str(codex.get("flavor")) {
            batch_flavor = normalize_codex_flavor(client.flavor, Some(&fl));
        }
        if batch_realm.is_none() {
            batch_realm = val_str(codex.get("realm"));
        }

        let file_key = sv_path.to_string_lossy().to_string();
        let cursor = proposed_ledger.files.entry(file_key).or_default();

        if let Some(items_obj) = codex.get("items").and_then(|v| v.as_table()) {
            local_items += items_obj.len();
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
                let prev_ts = cursor.item_ts.get(ik).copied().unwrap_or(0);
                if ts <= prev_ts {
                    continue;
                }
                cursor.item_ts.insert(ik.clone(), ts);
                out_items.push(OutgoingIngestItem {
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
                });
            }
        }

        if let Some(quests_obj) = codex.get("quests").and_then(|v| v.as_table()) {
            local_quests += quests_obj.len();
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
                let prev_ts = cursor.quest_ts.get(qk).copied().unwrap_or(0);
                if ts <= prev_ts {
                    continue;
                }
                cursor.quest_ts.insert(qk.clone(), ts);
                out_quests.push(OutgoingIngestQuest {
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
                    reward_items: val_i64_vec(obj.get("rewards")),
                    choice_items: val_i64_vec(obj.get("choices")),
                });
            }
        }

        if let Some(npcs_obj) = codex.get("npcs").and_then(|v| v.as_table()) {
            local_npcs += npcs_obj.len();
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

                let mut drop_deltas: HashMap<String, i64> = HashMap::new();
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

                let mut vendor_prices: HashMap<String, i64> = HashMap::new();
                let mut spawns = Vec::new();
                if ts > prev_ts {
                    spawns = val_spawns_vec(obj.get("spawns"));
                    if let Some(vend_obj) = obj.get("vendor").and_then(|v| v.as_table()) {
                        for (vk, vv) in vend_obj {
                            if let Some(p) = val_i64(Some(vv)) {
                                if p > 0 {
                                    vendor_prices.insert(vk.clone(), p);
                                }
                            }
                        }
                    }
                }

                if ts <= prev_ts
                    && kill_delta == 0
                    && drop_deltas.is_empty()
                    && vendor_prices.is_empty()
                {
                    continue;
                }
                cursor.npc_ts.insert(nk.clone(), ts);
                out_npcs.push(OutgoingIngestNpc {
                    id,
                    name,
                    sub_name: val_str(obj.get("sub")),
                    creature_type: val_str(obj.get("ctype")),
                    max_health: val_i64(obj.get("maxHp")),
                    faction: val_str(obj.get("fac")),
                    min_level: val_i64(obj.get("minL")),
                    max_level: val_i64(obj.get("maxL")),
                    rank: val_i64(obj.get("rank")),
                    zone: val_str(obj.get("zone")),
                    x: obj.get("x").and_then(|v| v.as_f64()),
                    y: obj.get("y").and_then(|v| v.as_f64()),
                    spawns,
                    kill_delta,
                    drop_deltas,
                    vendor_prices,
                });
            }
        }

        if let Some(objs_obj) = codex.get("objects").and_then(|v| v.as_table()) {
            local_objects += objs_obj.len();
            for (ok, ov) in objs_obj {
                let Some(obj) = ov.as_table() else { continue };
                let id = val_i64(obj.get("id"))
                    .or_else(|| ok.parse::<i64>().ok())
                    .unwrap_or(0);
                if id <= 0 {
                    continue;
                }
                let name = val_str(obj.get("name")).unwrap_or_default();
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

                let mut drop_deltas: HashMap<String, i64> = HashMap::new();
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

                let spawns = if ts > prev_ts {
                    val_spawns_vec(obj.get("spawns"))
                } else {
                    Vec::new()
                };

                if ts <= prev_ts && open_delta == 0 && drop_deltas.is_empty() {
                    continue;
                }
                cursor.object_ts.insert(ok.clone(), ts);
                out_objects.push(OutgoingIngestObject {
                    id,
                    name,
                    zone: val_str(obj.get("zone")),
                    x: obj.get("x").and_then(|v| v.as_f64()),
                    y: obj.get("y").and_then(|v| v.as_f64()),
                    spawns,
                    open_delta,
                    drop_deltas,
                });
            }
        }

        if let Some(spells_obj) = codex.get("spells").and_then(|v| v.as_table()) {
            local_spells += spells_obj.len();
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
                let prev_ts = cursor.spell_ts.get(sk).copied().unwrap_or(0);
                if ts <= prev_ts {
                    continue;
                }
                cursor.spell_ts.insert(sk.clone(), ts);
                out_spells.push(OutgoingIngestSpell {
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
                });
            }
        }
    }

    // Stage 1: Persist any newly harvested Companion SavedVariables observations into LiteForge's
    // durable local disk spool (`codex_local_spool.json`) before attempting any Cloud upload.
    let mut spool = load_local_spool(store);
    let harvested_any = !out_items.is_empty()
        || !out_quests.is_empty()
        || !out_npcs.is_empty()
        || !out_objects.is_empty()
        || !out_spells.is_empty();

    if harvested_any {
        let entry = spool.flavors.entry(batch_flavor.clone()).or_default();
        merge_into_spooled_batch(
            entry,
            batch_realm,
            out_items,
            out_quests,
            out_npcs,
            out_objects,
            out_spells,
        );
        save_local_spool(store, &spool)?;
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
        });
    };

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
        let payload = OutgoingIngestPayload {
            flavor: fl.clone(),
            realm: spooled.realm,
            contributor: Some(sess.user.battletag.clone()),
            items: spooled.items.into_values().collect(),
            quests: spooled.quests.into_values().collect(),
            npcs: spooled.npcs.into_values().collect(),
            objects: spooled.objects.into_values().collect(),
            spells: spooled.spells.into_values().collect(),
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
    })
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
    }
}
