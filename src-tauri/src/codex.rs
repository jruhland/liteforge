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
use walkdir::WalkDir;

const CODEX_LEDGER_FILE: &str = "codex_sync_ledger.json";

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
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutgoingSpawnPin {
    zone: String,
    x: f64,
    y: f64,
    count: i64,
}

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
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

#[derive(Debug, Serialize)]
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
    if let Ok(json) = serde_json::to_string_pretty(ledger) {
        let _ = fs::write(p, json);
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
    let mut ledger = load_ledger(store);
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

    if out_items.is_empty()
        && out_quests.is_empty()
        && out_npcs.is_empty()
        && out_objects.is_empty()
        && out_spells.is_empty()
    {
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
        });
    }

    let cfg = store.load_config();
    let auth_session = cfg.auth_session;
    let contributor = auth_session.as_ref().map(|s| s.user.battletag.clone());

    let payload = OutgoingIngestPayload {
        flavor: batch_flavor,
        realm: batch_realm,
        contributor,
        items: out_items,
        quests: out_quests,
        npcs: out_npcs,
        objects: out_objects,
        spells: out_spells,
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

    let url = format!("{}/api/v1/db/ingest", effective_server_url(store));
    let mut req = http
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Content-Encoding", "gzip")
        .body(gz_bytes);
    if let Some(sess) = auth_session {
        if !sess.token.trim().is_empty() {
            req = req.bearer_auth(sess.token.trim());
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed uploading Codex discoveries: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Codex server returned HTTP {}", resp.status().as_u16()));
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
    let parsed: IngestResp = resp
        .json()
        .await
        .map_err(|e| format!("Invalid Codex server response: {}", e))?;

    ledger = proposed_ledger;
    save_ledger(store, &ledger);

    Ok(CodexSyncSummary {
        local_items_tracked: local_items,
        local_quests_tracked: local_quests,
        local_npcs_tracked: local_npcs,
        local_objects_tracked: local_objects,
        local_spells_tracked: local_spells,
        uploaded_items: parsed.items_upserted,
        uploaded_quests: parsed.quests_upserted,
        uploaded_npcs: parsed.npcs_upserted,
        uploaded_objects: parsed.objects_upserted,
        uploaded_spells: parsed.spells_upserted,
        uploaded_drop_samples: parsed.drop_samples_added,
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
