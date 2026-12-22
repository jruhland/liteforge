//! Automated server-side `wago.tools` DB2 sync worker (Managed Postgres).
//!
//! Periodically polls `https://wago.tools/api/builds/{product}/latest` (every 6 hours),
//! skips unchanged builds matching `WAGO_SCHEMA_VERSION` using `wago_sync_state`, and
//! reconciles `ItemSparse`, `Item`, `SpellName`, `SpellMisc`, `SpellLevels`,
//! `SkillLineAbility`, `AreaTable`, `SpellEffect`, and `SpellReagents` CSV tables
//! directly into Postgres `codex_entries` + `codex_edges` + `wago_sync_state` using
//! batched 100-row multi-row upserts with a 20ms pause between chunks so Managed
//! Postgres (`dev-256`) stays responsive for HTTP reads.
//!
//! - Zero desktop app bloat or end-user game-file access.
//! - Zero manual patch-day chores.
//! - Preserves crowdsourced Companion fields (drop rates, spawn coords, tooltips, text icons).

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tokio_postgres::types::ToSql;

use crate::{codex_db, now_secs, pg, AppState};

const POLL_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 hours
const INITIAL_DELAY_SECS: u64 = 60;
const CHUNK_SIZE: usize = 100;
const CHUNK_SLEEP_MS: u64 = 100;
/// Bump when adding new DB2 tables so existing builds re-enrich automatically.
const WAGO_SCHEMA_VERSION: i32 = 5;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WagoSyncStateRow {
    pub product: String,
    pub flavor: String,
    pub last_build: String,
    pub items_synced: i64,
    pub spells_synced: i64,
    pub synced_at: i64,
    pub schema_version: i64,
}

pub fn is_wago_sync_enabled() -> bool {
    match std::env::var("LITEFORGE_WAGO_SYNC") {
        Ok(v) => {
            let trimmed = v.trim();
            !(trimmed == "0" || trimmed.eq_ignore_ascii_case("false"))
        }
        Err(_) => true,
    }
}

fn configured_products() -> Vec<(String, String)> {
    let forever_prod = std::env::var("LITEFORGE_WAGO_FOREVER_PRODUCT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "wowf".to_string());
    vec![
        (forever_prod, "forever".to_string()),
        ("wow_classic_era".to_string(), "classic_era".to_string()),
        ("wow_classic".to_string(), "classic".to_string()),
        ("wow".to_string(), "retail".to_string()),
    ]
}

/// Minimal RFC-4180-compatible CSV line parser (handles quoted fields and escaped `""`).
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' => {
                in_quotes = true;
            }
            ',' if !in_quotes => {
                fields.push(cur);
                cur = String::new();
            }
            '\r' => {}
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

fn header_index(headers: &[String]) -> HashMap<String, usize> {
    let mut map = HashMap::with_capacity(headers.len());
    for (i, h) in headers.iter().enumerate() {
        map.insert(h.trim().to_ascii_lowercase(), i);
    }
    map
}

fn col_str<'a>(fields: &'a [String], idx: &HashMap<String, usize>, name: &str) -> &'a str {
    idx.get(name)
        .and_then(|&i| fields.get(i))
        .map(String::as_str)
        .unwrap_or("")
        .trim()
}

fn col_i64(fields: &[String], idx: &HashMap<String, usize>, name: &str) -> i64 {
    col_str(fields, idx, name).parse::<i64>().unwrap_or(0)
}

/// Maps WoW DB2 `ClassMask` bitmask (from `SkillLineAbility.csv`) to a player class name.
/// Returns empty string for multi-class/profession/non-class abilities.
fn class_name_from_mask(mask: i64) -> &'static str {
    match mask {
        1 => "Warrior",
        2 => "Paladin",
        4 => "Hunter",
        8 => "Rogue",
        16 => "Priest",
        32 => "Death Knight",
        64 => "Shaman",
        128 => "Mage",
        256 => "Warlock",
        512 => "Monk",
        1024 => "Druid",
        2048 => "Demon Hunter",
        4096 => "Evoker",
        _ => "",
    }
}

/// Returns `true` for unambiguous Blizzard internal/dev/QA/monster/placeholder DB2
/// entries so Wago DB2 sync never pollutes the Codex with unobtainable dev garbage.
pub fn is_dev_placeholder_name(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "test" | "placeholder" | "unused" | "nyi") {
        return true;
    }
    const CONTAINS_MARKERS: &[&str] = &[
        "[ph]",
        "[dnt]",
        "(ph)",
        "(dnt)",
        "(test)",
        "(nyi)",
        "(deprecated)",
        "(old)",
        "do not use",
        "donotuse",
    ];
    if CONTAINS_MARKERS.iter().any(|m| lower.contains(m)) {
        return true;
    }
    const PREFIX_MARKERS: &[&str] = &[
        "zzold",
        "monster - ",
        "npc - ",
        "qa - ",
        "qa_",
        "test - ",
        "old - ",
        "deprecated",
        "debug ",
    ];
    PREFIX_MARKERS.iter().any(|p| lower.starts_with(p))
}

fn parse_csv_header_and_offsets(
    csv: &str,
    required_cols: &[&str],
) -> Option<(HashMap<String, usize>, Vec<(usize, usize)>)> {
    let header_end = csv.find('\n')?;
    let header_line = csv[..header_end].trim_end_matches('\r');
    let idx = header_index(&parse_csv_line(header_line));
    if required_cols.iter().any(|c| !idx.contains_key(*c)) {
        return None;
    }

    let mut offsets: Vec<(usize, usize)> = Vec::new();
    let bytes = csv.as_bytes();
    let mut start = header_end + 1;
    while start < bytes.len() {
        let end = bytes[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|rel| start + rel)
            .unwrap_or(bytes.len());
        let trimmed_end = if end > start && bytes[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        if trimmed_end > start {
            offsets.push((start, trimmed_end));
        }
        start = end + 1;
    }
    Some((idx, offsets))
}

/// Reconciles `ItemSparse` CSV into Postgres `codex_entries` (`entry_type = 'item'`)
/// in 100-row multi-row upserts, preserving crowdsourced fields and recording patch revisions.
async fn reconcile_item_sparse_csv_pg(
    flavor: &str,
    build_tag: &str,
    csv: &str,
    now: i64,
) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id", "display_lang"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, (String, String, String)> =
            HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let item_id = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "display_lang");
            if item_id <= 0 || name.is_empty() || is_dev_placeholder_name(name) {
                continue;
            }
            let name_lower = name.to_ascii_lowercase();
            let quality = col_i64(&fields, &idx, "overallqualityid").clamp(0, 8);
            let item_level = col_i64(&fields, &idx, "itemlevel").max(0);
            let req_level = col_i64(&fields, &idx, "requiredlevel").max(0);
            let sell_copper = col_i64(&fields, &idx, "sellprice").max(0);
            let buy_copper = col_i64(&fields, &idx, "buyprice").max(0);
            let bonding = col_i64(&fields, &idx, "bonding").max(0);
            let stackable = col_i64(&fields, &idx, "stackable").max(1);
            let inv_type = col_i64(&fields, &idx, "inventorytype").max(0);
            let item_set = col_i64(&fields, &idx, "itemset").max(0);
            let start_quest_id = col_i64(&fields, &idx, "startquestid").max(0);
            let description = col_str(&fields, &idx, "description_lang");
            let data_json = serde_json::json!({
                "quality": quality,
                "item_level": item_level,
                "req_level": req_level,
                "sell_copper": sell_copper,
                "buy_copper": buy_copper,
                "bonding": bonding,
                "stackable": stackable,
                "inventory_type": inv_type,
                "item_set_id": item_set,
                "start_quest_id": start_quest_id,
                "description": description,
                "crowdsourced": false,
                "sample_count": 1
            })
            .to_string();
            dedup.insert(item_id, (name.to_string(), name_lower, data_json));
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String, String, String)> = dedup
            .into_iter()
            .map(|(id, (n, nl, d))| (id, n, nl, d))
            .collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 4);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, name, name_lower, data_json)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 4;
            sql.push_str(&format!(
                "($1,'item',${},${},${},'','',${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3
            ));
            params.push(id);
            params.push(name);
            params.push(name_lower);
            params.push(data_json);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                data       = codex_entries.data || jsonb_strip_nulls(jsonb_build_object(
                    'quality',        CASE WHEN COALESCE((EXCLUDED.data->>'quality')::bigint, 0) > 0 THEN EXCLUDED.data->'quality' ELSE NULL END,
                    'item_level',     CASE WHEN COALESCE((EXCLUDED.data->>'item_level')::bigint, 0) > 0 THEN EXCLUDED.data->'item_level' ELSE NULL END,
                    'req_level',      CASE WHEN COALESCE((EXCLUDED.data->>'req_level')::bigint, 0) > 0 THEN EXCLUDED.data->'req_level' ELSE NULL END,
                    'sell_copper',    CASE WHEN COALESCE((EXCLUDED.data->>'sell_copper')::bigint, 0) > 0 THEN EXCLUDED.data->'sell_copper' ELSE NULL END,
                    'buy_copper',     CASE WHEN COALESCE((EXCLUDED.data->>'buy_copper')::bigint, 0) > 0 THEN EXCLUDED.data->'buy_copper' ELSE NULL END,
                    'bonding',        CASE WHEN COALESCE((EXCLUDED.data->>'bonding')::bigint, 0) > 0 THEN EXCLUDED.data->'bonding' ELSE NULL END,
                    'stackable',      CASE WHEN COALESCE((EXCLUDED.data->>'stackable')::bigint, 0) > 1 THEN EXCLUDED.data->'stackable' ELSE NULL END,
                    'inventory_type', CASE WHEN COALESCE((EXCLUDED.data->>'inventory_type')::bigint, 0) > 0 THEN EXCLUDED.data->'inventory_type' ELSE NULL END,
                    'item_set_id',    CASE WHEN COALESCE((EXCLUDED.data->>'item_set_id')::bigint, 0) > 0 THEN EXCLUDED.data->'item_set_id' ELSE NULL END,
                    'start_quest_id', CASE WHEN COALESCE((EXCLUDED.data->>'start_quest_id')::bigint, 0) > 0 THEN EXCLUDED.data->'start_quest_id' ELSE NULL END,
                    'description',    CASE WHEN COALESCE(EXCLUDED.data->>'description', '') <> '' THEN EXCLUDED.data->'description' ELSE NULL END
                )),
                updated_at = EXCLUDED.updated_at
            WHERE codex_entries.name IS DISTINCT FROM EXCLUDED.name
               OR codex_entries.name_lower IS DISTINCT FROM EXCLUDED.name_lower
               OR codex_entries.data IS DISTINCT FROM (
                   codex_entries.data || jsonb_strip_nulls(jsonb_build_object(
                       'quality',        CASE WHEN COALESCE((EXCLUDED.data->>'quality')::bigint, 0) > 0 THEN EXCLUDED.data->'quality' ELSE NULL END,
                       'item_level',     CASE WHEN COALESCE((EXCLUDED.data->>'item_level')::bigint, 0) > 0 THEN EXCLUDED.data->'item_level' ELSE NULL END,
                       'req_level',      CASE WHEN COALESCE((EXCLUDED.data->>'req_level')::bigint, 0) > 0 THEN EXCLUDED.data->'req_level' ELSE NULL END,
                       'sell_copper',    CASE WHEN COALESCE((EXCLUDED.data->>'sell_copper')::bigint, 0) > 0 THEN EXCLUDED.data->'sell_copper' ELSE NULL END,
                       'buy_copper',     CASE WHEN COALESCE((EXCLUDED.data->>'buy_copper')::bigint, 0) > 0 THEN EXCLUDED.data->'buy_copper' ELSE NULL END,
                       'bonding',        CASE WHEN COALESCE((EXCLUDED.data->>'bonding')::bigint, 0) > 0 THEN EXCLUDED.data->'bonding' ELSE NULL END,
                       'stackable',      CASE WHEN COALESCE((EXCLUDED.data->>'stackable')::bigint, 0) > 1 THEN EXCLUDED.data->'stackable' ELSE NULL END,
                       'inventory_type', CASE WHEN COALESCE((EXCLUDED.data->>'inventory_type')::bigint, 0) > 0 THEN EXCLUDED.data->'inventory_type' ELSE NULL END,
                       'item_set_id',    CASE WHEN COALESCE((EXCLUDED.data->>'item_set_id')::bigint, 0) > 0 THEN EXCLUDED.data->'item_set_id' ELSE NULL END,
                       'start_quest_id', CASE WHEN COALESCE((EXCLUDED.data->>'start_quest_id')::bigint, 0) > 0 THEN EXCLUDED.data->'start_quest_id' ELSE NULL END,
                       'description',    CASE WHEN COALESCE(EXCLUDED.data->>'description', '') <> '' THEN EXCLUDED.data->'description' ELSE NULL END
                   ))
               )",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(affected) => {
                if affected > 0 {
                    let ids: Vec<i64> = rows.iter().map(|(id, ..)| *id).collect();
                    codex_db::record_item_revisions_batch(&client, flavor, &ids, Some(build_tag), now)
                        .await;
                    // Record item --starts--> quest edges directly into codex_edges
                    let _ = client
                        .execute(
                            "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                             SELECT flavor, 'item', entry_id, 'starts', 'quest', (data->>'start_quest_id')::bigint, 1, 0, '{}'::jsonb, $3
                             FROM codex_entries
                             WHERE flavor = $1 AND entry_type = 'item' AND entry_id = ANY($2)
                               AND COALESCE((data->>'start_quest_id')::bigint, 0) > 0
                             ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO NOTHING",
                            &[&flavor, &ids, &now],
                        )
                        .await;
                }
                total += rows.len() as i64;
            }
            Err(e) => {
                eprintln!("[wago-sync] ItemSparse chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Enriches existing `codex_entries` (`entry_type = 'item'`) with `IconFileDataID`,
/// `ClassID`, and `SubclassID` from the `wago.tools` `Item` DB2 CSV without overwriting
/// crowdsourced icons/metadata.
async fn reconcile_item_meta_csv_pg(flavor: &str, csv: &str) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, (String, i64, i64, String, String)> =
            HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let item_id = col_i64(&fields, &idx, "id");
            if item_id <= 0 {
                continue;
            }
            let icon_fdid = col_i64(&fields, &idx, "iconfiledataid");
            let icon_str = if icon_fdid > 0 {
                icon_fdid.to_string()
            } else {
                String::new()
            };
            let class_id = col_i64(&fields, &idx, "classid").max(0);
            let subclass_id = col_i64(&fields, &idx, "subclassid").max(0);
            if icon_str.is_empty() && class_id == 0 && subclass_id == 0 {
                continue;
            }
            let (t_lbl, st_lbl) = codex_db::item_class_labels(class_id, subclass_id);
            dedup.insert(
                item_id,
                (
                    icon_str,
                    class_id,
                    subclass_id,
                    t_lbl.to_string(),
                    st_lbl.to_string(),
                ),
            );
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String, i64, i64, String, String)> = dedup
            .into_iter()
            .map(|(id, (ic, cl, sc, tl, stl))| (id, ic, cl, sc, tl, stl))
            .collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "UPDATE codex_entries AS c
             SET icon = CASE WHEN c.icon = '' AND v.icon <> '' THEN v.icon ELSE c.icon END,
                 data = c.data || jsonb_strip_nulls(jsonb_build_object(
                    'item_class',    CASE WHEN COALESCE((c.data->>'item_class')::bigint, 0) = 0 AND v.item_class > 0 THEN to_jsonb(v.item_class) ELSE NULL END,
                    'item_subclass', CASE WHEN COALESCE((c.data->>'item_subclass')::bigint, 0) = 0 AND v.item_subclass > 0 THEN to_jsonb(v.item_subclass) ELSE NULL END,
                    'type_label',    CASE WHEN COALESCE(c.data->>'type_label', '') = '' AND v.type_label <> '' THEN to_jsonb(v.type_label) ELSE NULL END,
                    'subtype_label', CASE WHEN COALESCE(c.data->>'subtype_label', '') = '' AND v.subtype_label <> '' THEN to_jsonb(v.subtype_label) ELSE NULL END
                 ))
             FROM (VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(1 + rows.len() * 6);
        params.push(&flavor);
        for (i, (id, icon, cls, sub, tl, stl)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 2 + i * 6;
            sql.push_str(&format!(
                "(${}::bigint,${}::text,${}::bigint,${}::bigint,${}::text,${}::text)",
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4,
                base + 5
            ));
            params.push(id);
            params.push(icon);
            params.push(cls);
            params.push(sub);
            params.push(tl);
            params.push(stl);
        }
        sql.push_str(
            ") AS v(entry_id, icon, item_class, item_subclass, type_label, subtype_label)
             WHERE c.flavor = $1 AND c.entry_type = 'item' AND c.entry_id = v.entry_id
               AND (
                    (c.icon = '' AND v.icon <> '')
                 OR (COALESCE((c.data->>'item_class')::bigint, 0) = 0 AND v.item_class > 0)
                 OR (COALESCE((c.data->>'item_subclass')::bigint, 0) = 0 AND v.item_subclass > 0)
               )",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(n) => total += n as i64,
            Err(e) => {
                eprintln!("[wago-sync] Item meta chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `SpellName` CSV into Postgres `codex_entries` (`entry_type = 'spell'`).
async fn reconcile_spell_name_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id", "name_lang"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, (String, String)> =
            HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "name_lang");
            if spell_id <= 0 || name.is_empty() || is_dev_placeholder_name(name) {
                continue;
            }
            dedup.insert(spell_id, (name.to_string(), name.to_ascii_lowercase()));
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String, String)> = dedup
            .into_iter()
            .map(|(id, (n, nl))| (id, n, nl))
            .collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 3);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, name, name_lower)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 3;
            sql.push_str(&format!(
                "($1,'spell',${},${},${},'','','{{\"crowdsourced\":false}}'::jsonb,$2)",
                base,
                base + 1,
                base + 2
            ));
            params.push(id);
            params.push(name);
            params.push(name_lower);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                updated_at = EXCLUDED.updated_at
            WHERE codex_entries.name IS DISTINCT FROM EXCLUDED.name
               OR codex_entries.name_lower IS DISTINCT FROM EXCLUDED.name_lower",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(_) => {
                total += rows.len() as i64;
            }
            Err(e) => {
                eprintln!("[wago-sync] SpellName chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Enriches existing spells with `SpellIconFileDataID` from `SpellMisc` DB2 CSV.
async fn reconcile_spell_misc_csv_pg(flavor: &str, csv: &str) -> i64 {
    let Some((idx, offsets)) =
        parse_csv_header_and_offsets(csv, &["spellid", "spelliconfiledataid"])
    else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, String> = HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, &idx, "spellid");
            let icon_fdid = col_i64(&fields, &idx, "spelliconfiledataid");
            if spell_id <= 0 || icon_fdid <= 0 {
                continue;
            }
            dedup.entry(spell_id).or_insert_with(|| icon_fdid.to_string());
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String)> = dedup.into_iter().collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "UPDATE codex_entries AS c
             SET icon = v.icon
             FROM (VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(1 + rows.len() * 2);
        params.push(&flavor);
        for (i, (id, icon)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 2 + i * 2;
            sql.push_str(&format!("(${}::bigint,${}::text)", base, base + 1));
            params.push(id);
            params.push(icon);
        }
        sql.push_str(
            ") AS v(entry_id, icon)
             WHERE c.flavor = $1 AND c.entry_type = 'spell' AND c.entry_id = v.entry_id AND c.icon = ''",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(n) => total += n as i64,
            Err(e) => {
                eprintln!("[wago-sync] SpellMisc chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Enriches existing spells with `req_level` from `SpellLevels` DB2 CSV.
async fn reconcile_spell_levels_csv_pg(flavor: &str, csv: &str) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["spellid"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, i64> = HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, &idx, "spellid");
            let base_lvl = col_i64(&fields, &idx, "baselevel");
            let spell_lvl = col_i64(&fields, &idx, "spelllevel");
            let req = if base_lvl > 0 { base_lvl } else { spell_lvl };
            if spell_id <= 0 || req <= 0 {
                continue;
            }
            dedup.entry(spell_id).or_insert(req);
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, i64)> = dedup.into_iter().collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "UPDATE codex_entries AS c
             SET data = c.data || jsonb_build_object('req_level', v.req_level)
             FROM (VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(1 + rows.len() * 2);
        params.push(&flavor);
        for (i, (id, req)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 2 + i * 2;
            sql.push_str(&format!("(${}::bigint,${}::bigint)", base, base + 1));
            params.push(id);
            params.push(req);
        }
        sql.push_str(
            ") AS v(entry_id, req_level)
             WHERE c.flavor = $1 AND c.entry_type = 'spell' AND c.entry_id = v.entry_id
               AND COALESCE((c.data->>'req_level')::bigint, 0) = 0",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(n) => total += n as i64,
            Err(e) => {
                eprintln!("[wago-sync] SpellLevels chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Tags player class spells in `codex_entries` (`entry_type = 'spell'`) from `SkillLineAbility`.
async fn reconcile_skill_line_ability_csv_pg(flavor: &str, csv: &str) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["spell", "classmask"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, String> = HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, &idx, "spell");
            let class_mask = col_i64(&fields, &idx, "classmask");
            let class_name = class_name_from_mask(class_mask);
            if spell_id <= 0 || class_name.is_empty() {
                continue;
            }
            dedup
                .entry(spell_id)
                .or_insert_with(|| class_name.to_string());
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String)> = dedup.into_iter().collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "UPDATE codex_entries AS c
             SET data = c.data || jsonb_build_object('class_name', v.class_name)
             FROM (VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(1 + rows.len() * 2);
        params.push(&flavor);
        for (i, (id, cname)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 2 + i * 2;
            sql.push_str(&format!("(${}::bigint,${}::text)", base, base + 1));
            params.push(id);
            params.push(cname);
        }
        sql.push_str(
            ") AS v(entry_id, class_name)
             WHERE c.flavor = $1 AND c.entry_type = 'spell' AND c.entry_id = v.entry_id
               AND COALESCE(c.data->>'class_name', '') = ''",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(n) => total += n as i64,
            Err(e) => {
                eprintln!(
                    "[wago-sync] SkillLineAbility chunk failed ({flavor}): {}",
                    pg::fmt_pg_err(&e)
                );
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `AreaTable` DB2 CSV into Postgres `codex_entries` (`entry_type = 'area'`).
async fn reconcile_area_table_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id", "areaname_lang"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, (String, String, String, String)> =
            HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let area_id = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "areaname_lang");
            if area_id <= 0 || name.is_empty() {
                continue;
            }
            let zone_key = col_str(&fields, &idx, "zonename").to_ascii_lowercase();
            let continent_id = col_i64(&fields, &idx, "continentid");
            let parent_area_id = col_i64(&fields, &idx, "parentareaid").max(0);
            let exp_level = col_i64(&fields, &idx, "explorationlevel").max(0);
            let data_json = serde_json::json!({
                "continent_id": continent_id,
                "parent_area_id": parent_area_id,
                "exploration_level": exp_level
            })
            .to_string();
            dedup.insert(
                area_id,
                (name.to_string(), name.to_ascii_lowercase(), zone_key, data_json),
            );
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String, String, String, String)> = dedup
            .into_iter()
            .map(|(id, (n, nl, zk, d))| (id, n, nl, zk, d))
            .collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };

        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 5);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, name, name_lower, zone_key, data_json)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 5;
            sql.push_str(&format!(
                "($1,'area',${},${},${},'',${},${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4
            ));
            params.push(id);
            params.push(name);
            params.push(name_lower);
            params.push(zone_key);
            params.push(data_json);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                zone_name  = EXCLUDED.zone_name,
                data       = codex_entries.data || EXCLUDED.data,
                updated_at = EXCLUDED.updated_at
            WHERE codex_entries.name IS DISTINCT FROM EXCLUDED.name
               OR codex_entries.zone_name IS DISTINCT FROM EXCLUDED.zone_name
               OR codex_entries.data IS DISTINCT FROM (codex_entries.data || EXCLUDED.data)",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(affected) => {
                if affected > 0 {
                    let ids: Vec<i64> = rows.iter().map(|(id, ..)| *id).collect();
                    // Write area --child_of--> area and area --in_map--> map graph edges
                    let _ = client
                        .execute(
                            "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                             SELECT flavor, 'area', entry_id, 'child_of', 'area', (data->>'parent_area_id')::bigint, 1, 0, '{}'::jsonb, $3
                             FROM codex_entries
                             WHERE flavor = $1 AND entry_type = 'area' AND entry_id = ANY($2)
                               AND COALESCE((data->>'parent_area_id')::bigint, 0) > 0
                             ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO NOTHING",
                            &[&flavor, &ids, &now],
                        )
                        .await;
                    let _ = client
                        .execute(
                            "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                             SELECT flavor, 'area', entry_id, 'in_map', 'map', (data->>'continent_id')::bigint, 1, 0, '{}'::jsonb, $3
                             FROM codex_entries
                             WHERE flavor = $1 AND entry_type = 'area' AND entry_id = ANY($2)
                               AND (data->>'continent_id') IS NOT NULL
                             ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO NOTHING",
                            &[&flavor, &ids, &now],
                        )
                        .await;
                }
                total += rows.len() as i64;
            }
            Err(e) => {
                eprintln!("[wago-sync] AreaTable chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `SpellEffect` DB2 CSV (`Effect == 24`, CREATE_ITEM) into Postgres
/// `codex_edges` (`spell --creates--> item`).
async fn reconcile_spell_effect_recipes_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) =
        parse_csv_header_and_offsets(csv, &["spellid", "effect", "effectitemtype"])
    else {
        return 0;
    };
    let i_spell = idx["spellid"];
    let i_eff = idx["effect"];
    let i_item = idx["effectitemtype"];
    let i_bp = idx
        .get("effectbasepointsf")
        .or_else(|| idx.get("effectbasepoints"))
        .copied();

    // Collect only Effect == 24 rows first so every 100-row Postgres batch is dense.
    let mut recipe_edges: HashMap<(i64, i64), i64> = HashMap::new();
    for &(s, e) in &offsets {
        let Some(line) = csv.get(s..e) else { continue };
        let cols = parse_csv_line(line);
        let eff: i64 = cols.get(i_eff).and_then(|v| v.parse().ok()).unwrap_or(0);
        if eff != 24 {
            continue;
        }
        let spell_id: i64 = cols.get(i_spell).and_then(|v| v.parse().ok()).unwrap_or(0);
        let item_id: i64 = cols.get(i_item).and_then(|v| v.parse().ok()).unwrap_or(0);
        if spell_id <= 0 || item_id <= 0 {
            continue;
        }
        let raw_bp: i64 = i_bp
            .and_then(|c| cols.get(c))
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v.round() as i64)
            .unwrap_or(0);
        let output_count = (raw_bp + 1).max(1);
        recipe_edges
            .entry((spell_id, item_id))
            .and_modify(|c| {
                if output_count > *c {
                    *c = output_count;
                }
            })
            .or_insert(output_count);
    }

    let all_rows: Vec<(i64, i64, i64)> = recipe_edges
        .into_iter()
        .map(|((sid, iid), cnt)| (sid, iid, cnt))
        .collect();
    let mut total = 0i64;
    for chunk in all_rows.chunks(CHUNK_SIZE) {
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "INSERT INTO codex_edges (
                flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 3);
        params.push(&flavor);
        params.push(&now);
        for (i, (sid, iid, cnt)) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 3;
            sql.push_str(&format!(
                "($1,'spell',${},'creates','item',${},${},0,'{{}}'::jsonb,$2)",
                base,
                base + 1,
                base + 2
            ));
            params.push(sid);
            params.push(iid);
            params.push(cnt);
        }
        sql.push_str(
            " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                count      = GREATEST(codex_edges.count, EXCLUDED.count),
                updated_at = EXCLUDED.updated_at",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(_) => total += chunk.len() as i64,
            Err(e) => {
                eprintln!("[wago-sync] SpellEffect chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `SpellReagents` DB2 CSV into Postgres `codex_edges` (`spell --reagent--> item`).
async fn reconcile_spell_reagents_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["spellid", "reagent_0"]) else {
        return 0;
    };
    let i_spell = idx["spellid"];
    let mut pairs: Vec<(usize, Option<usize>)> = Vec::new();
    for slot in 0..8 {
        if let Some(&ri) = idx.get(&format!("reagent_{slot}")) {
            let ci = idx.get(&format!("reagentcount_{slot}")).copied();
            pairs.push((ri, ci));
        }
    }
    if pairs.is_empty() {
        return 0;
    }

    let mut reagent_edges: HashMap<(i64, i64), i64> = HashMap::new();
    for &(s, e) in &offsets {
        let Some(line) = csv.get(s..e) else { continue };
        let cols = parse_csv_line(line);
        let spell_id: i64 = cols.get(i_spell).and_then(|v| v.parse().ok()).unwrap_or(0);
        if spell_id <= 0 {
            continue;
        }
        for &(ri, ci) in &pairs {
            let item_id: i64 = cols.get(ri).and_then(|v| v.parse().ok()).unwrap_or(0);
            if item_id <= 0 {
                continue;
            }
            let count: i64 = ci
                .and_then(|c| cols.get(c))
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .max(1);
            reagent_edges
                .entry((spell_id, item_id))
                .and_modify(|c| {
                    if count > *c {
                        *c = count;
                    }
                })
                .or_insert(count);
        }
    }

    let all_rows: Vec<(i64, i64, i64)> = reagent_edges
        .into_iter()
        .map(|((sid, iid), cnt)| (sid, iid, cnt))
        .collect();
    let mut total = 0i64;
    for chunk in all_rows.chunks(CHUNK_SIZE) {
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "INSERT INTO codex_edges (
                flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 3);
        params.push(&flavor);
        params.push(&now);
        for (i, (sid, iid, cnt)) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 3;
            sql.push_str(&format!(
                "($1,'spell',${},'reagent','item',${},${},0,'{{}}'::jsonb,$2)",
                base,
                base + 1,
                base + 2
            ));
            params.push(sid);
            params.push(iid);
            params.push(cnt);
        }
        sql.push_str(
            " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                count      = GREATEST(codex_edges.count, EXCLUDED.count),
                updated_at = EXCLUDED.updated_at",
        );

        match client.execute(sql.as_str(), &params).await {
            Ok(_) => total += chunk.len() as i64,
            Err(e) => {
                eprintln!("[wago-sync] SpellReagents chunk failed ({flavor}): {}", pg::fmt_pg_err(&e));
            }
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Enriches existing spells with rank subtext, tooltip description, and aura text from `Spell.csv`.
async fn reconcile_spell_text_csv_pg(flavor: &str, csv: &str) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut dedup: HashMap<i64, (String, String, String)> =
            HashMap::with_capacity(chunk_offsets.len());
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, &idx, "id");
            if spell_id <= 0 {
                continue;
            }
            let rank_text = col_str(&fields, &idx, "namesubtext_lang");
            let desc = col_str(&fields, &idx, "description_lang");
            let aura = col_str(&fields, &idx, "auradescription_lang");
            if rank_text.is_empty() && desc.is_empty() && aura.is_empty() {
                continue;
            }
            dedup.insert(
                spell_id,
                (rank_text.to_string(), desc.to_string(), aura.to_string()),
            );
        }
        if dedup.is_empty() {
            continue;
        }
        let rows: Vec<(i64, String, String, String)> = dedup
            .into_iter()
            .map(|(id, (r, d, a))| (id, r, d, a))
            .collect();
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "UPDATE codex_entries AS c
             SET data = c.data || jsonb_strip_nulls(jsonb_build_object(
                'rank_text',        CASE WHEN COALESCE(c.data->>'rank_text', '') = '' AND v.rank_text <> '' THEN to_jsonb(v.rank_text) ELSE NULL END,
                'description',      CASE WHEN COALESCE(c.data->>'description', '') = '' AND v.description <> '' THEN to_jsonb(v.description) ELSE NULL END,
                'aura_description', CASE WHEN COALESCE(c.data->>'aura_description', '') = '' AND v.aura_description <> '' THEN to_jsonb(v.aura_description) ELSE NULL END
             ))
             FROM (VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(1 + rows.len() * 4);
        params.push(&flavor);
        for (i, (id, r, d, a)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 2 + i * 4;
            sql.push_str(&format!(
                "(${}::bigint,${}::text,${}::text,${}::text)",
                base,
                base + 1,
                base + 2,
                base + 3
            ));
            params.push(id);
            params.push(r);
            params.push(d);
            params.push(a);
        }
        sql.push_str(
            ") AS v(entry_id, rank_text, description, aura_description)
             WHERE c.flavor = $1 AND c.entry_type = 'spell' AND c.entry_id = v.entry_id",
        );
        if let Ok(n) = client.execute(sql.as_str(), &params).await {
            total += n as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `ItemEffect.csv` + `ItemXItemEffect.csv` into Postgres `codex_edges`:
/// - TriggerType 6 -> `item --teaches--> spell` (recipes/patterns/tomes)
/// - TriggerType 0 -> `item --on_use--> spell`
/// - TriggerType 1 -> `item --on_equip--> spell`
/// - TriggerType 2 -> `item --chance_on_hit--> spell`
async fn reconcile_item_effects_csv_pg(
    flavor: &str,
    item_effect_csv: &str,
    item_x_effect_csv: &str,
    now: i64,
) -> i64 {
    let Some((ef_idx, ef_offsets)) =
        parse_csv_header_and_offsets(item_effect_csv, &["id", "spellid"])
    else {
        return 0;
    };
    let Some((xe_idx, xe_offsets)) =
        parse_csv_header_and_offsets(item_x_effect_csv, &["itemeffectid", "itemid"])
    else {
        return 0;
    };

    // Map ItemEffectID -> (SpellID, TriggerType, CooldownMSec)
    let mut effects: HashMap<i64, (i64, i64, i64)> = HashMap::with_capacity(ef_offsets.len());
    for &(s, e) in &ef_offsets {
        let Some(line) = item_effect_csv.get(s..e) else { continue };
        let fields = parse_csv_line(line);
        let eid = col_i64(&fields, &ef_idx, "id");
        let spell_id = col_i64(&fields, &ef_idx, "spellid");
        if eid <= 0 || spell_id <= 0 {
            continue;
        }
        let trigger = col_i64(&fields, &ef_idx, "triggertype");
        let cd_ms = col_i64(&fields, &ef_idx, "cooldownmsec").max(0);
        effects.insert(eid, (spell_id, trigger, cd_ms));
    }

    let mut edges: HashMap<(i64, &'static str, i64), String> = HashMap::new();
    for &(s, e) in &xe_offsets {
        let Some(line) = item_x_effect_csv.get(s..e) else { continue };
        let fields = parse_csv_line(line);
        let item_id = col_i64(&fields, &xe_idx, "itemid");
        let effect_id = col_i64(&fields, &xe_idx, "itemeffectid");
        let Some(&(spell_id, trigger, cd_ms)) = effects.get(&effect_id) else {
            continue;
        };
        if item_id <= 0 || spell_id <= 0 {
            continue;
        }
        let rel: &'static str = match trigger {
            6 => "teaches",
            0 => "on_use",
            1 => "on_equip",
            2 => "chance_on_hit",
            _ => "spell_effect",
        };
        let meta = if cd_ms > 0 {
            format!(r#"{{"cooldown_ms":{cd_ms}}}"#)
        } else {
            "{}".to_string()
        };
        edges.entry((item_id, rel, spell_id)).or_insert(meta);
    }

    let all_rows: Vec<(i64, &str, i64, String)> = edges
        .into_iter()
        .map(|((iid, rel, sid), meta)| (iid, rel, sid, meta))
        .collect();
    let mut total = 0i64;
    for chunk in all_rows.chunks(CHUNK_SIZE) {
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "INSERT INTO codex_edges (
                flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 4);
        params.push(&flavor);
        params.push(&now);
        for (i, (iid, rel, sid, meta)) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 4;
            sql.push_str(&format!(
                "($1,'item',${},${},'spell',${},1,0,${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3
            ));
            params.push(iid);
            params.push(rel);
            params.push(sid);
            params.push(meta);
        }
        sql.push_str(
            " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                meta       = CASE WHEN EXCLUDED.meta <> '{}'::jsonb THEN codex_edges.meta || EXCLUDED.meta ELSE codex_edges.meta END,
                updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            total += chunk.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `ItemSet.csv` + `ItemSetSpell.csv` into `codex_entries` (`entry_type = 'item_set'`)
/// and `codex_edges` (`item --part_of--> item_set` + `item_set --grants--> spell`).
async fn reconcile_item_sets_csv_pg(
    flavor: &str,
    set_csv: &str,
    set_spell_csv: Option<&str>,
    now: i64,
) -> (i64, i64) {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(set_csv, &["id", "name_lang"]) else {
        return (0, 0);
    };
    let mut sets_synced = 0i64;
    let mut edges_synced = 0i64;
    let mut piece_edges: Vec<(i64, i64)> = Vec::new();

    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut rows: Vec<(i64, String, String, String)> = Vec::new();
        for &(s, e) in chunk_offsets {
            let Some(line) = set_csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let set_id = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "name_lang");
            if set_id <= 0 || name.is_empty() {
                continue;
            }
            let req_skill = col_i64(&fields, &idx, "requiredskill").max(0);
            let req_rank = col_i64(&fields, &idx, "requiredskillrank").max(0);
            for slot in 0..17 {
                let item_id = col_i64(&fields, &idx, &format!("itemid_{slot}"));
                if item_id > 0 {
                    piece_edges.push((item_id, set_id));
                }
            }
            let data_json = serde_json::json!({
                "required_skill": req_skill,
                "required_skill_rank": req_rank
            })
            .to_string();
            rows.push((set_id, name.to_string(), name.to_ascii_lowercase(), data_json));
        }
        if rows.is_empty() {
            continue;
        }
        let Some(client) = pg::get_client().await else {
            return (sets_synced, edges_synced);
        };
        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 4);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, nm, nl, dj)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 4;
            sql.push_str(&format!(
                "($1,'item_set',${},${},${},'','',${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3
            ));
            params.push(id);
            params.push(nm);
            params.push(nl);
            params.push(dj);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name = EXCLUDED.name, name_lower = EXCLUDED.name_lower,
                data = codex_entries.data || EXCLUDED.data, updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            sets_synced += rows.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }

    // Write item --part_of--> item_set edges
    piece_edges.sort_unstable();
    piece_edges.dedup();
    for chunk in piece_edges.chunks(CHUNK_SIZE) {
        let Some(client) = pg::get_client().await else {
            return (sets_synced, edges_synced);
        };
        let mut sql = String::from(
            "INSERT INTO codex_edges (
                flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 2);
        params.push(&flavor);
        params.push(&now);
        for (i, (iid, sid)) in chunk.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 2;
            sql.push_str(&format!(
                "($1,'item',${},'part_of','item_set',${},1,0,'{{}}'::jsonb,$2)",
                base,
                base + 1
            ));
            params.push(iid);
            params.push(sid);
        }
        sql.push_str(
            " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            edges_synced += chunk.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }

    // Write item_set --grants--> spell bonus edges
    if let Some(ss_csv) = set_spell_csv {
        if let Some((ss_idx, ss_offsets)) =
            parse_csv_header_and_offsets(ss_csv, &["itemsetid", "spellid"])
        {
            let mut bonus_edges: HashMap<(i64, i64), i64> = HashMap::new();
            for &(s, e) in &ss_offsets {
                let Some(line) = ss_csv.get(s..e) else { continue };
                let fields = parse_csv_line(line);
                let set_id = col_i64(&fields, &ss_idx, "itemsetid");
                let spell_id = col_i64(&fields, &ss_idx, "spellid");
                let threshold = col_i64(&fields, &ss_idx, "threshold").max(1);
                if set_id > 0 && spell_id > 0 {
                    bonus_edges.entry((set_id, spell_id)).or_insert(threshold);
                }
            }
            let all_bonuses: Vec<(i64, i64, i64)> = bonus_edges
                .into_iter()
                .map(|((set_id, spell_id), th)| (set_id, spell_id, th))
                .collect();
            for chunk in all_bonuses.chunks(CHUNK_SIZE) {
                let Some(client) = pg::get_client().await else {
                    break;
                };
                let mut sql = String::from(
                    "INSERT INTO codex_edges (
                        flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                     ) VALUES ",
                );
                let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 3);
                params.push(&flavor);
                params.push(&now);
                for (i, (set_id, spell_id, th)) in chunk.iter().enumerate() {
                    if i > 0 {
                        sql.push(',');
                    }
                    let base = 3 + i * 3;
                    sql.push_str(&format!(
                        "($1,'item_set',${},'grants','spell',${},${},0,'{{}}'::jsonb,$2)",
                        base,
                        base + 1,
                        base + 2
                    ));
                    params.push(set_id);
                    params.push(spell_id);
                    params.push(th);
                }
                sql.push_str(
                    " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        count = EXCLUDED.count, updated_at = EXCLUDED.updated_at",
                );
                if client.execute(sql.as_str(), &params).await.is_ok() {
                    edges_synced += chunk.len() as i64;
                }
                drop(client);
                tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
            }
        }
    }

    (sets_synced, edges_synced)
}

/// Reconciles `Faction.csv` into `codex_entries` (`entry_type = 'faction'`)
/// and `codex_edges` (`faction --child_of--> faction`).
async fn reconcile_factions_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id", "name_lang"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut rows: Vec<(i64, String, String, String)> = Vec::new();
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let fid = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "name_lang");
            if fid <= 0 || name.is_empty() {
                continue;
            }
            let desc = col_str(&fields, &idx, "description_lang");
            let parent_id = col_i64(&fields, &idx, "parentfactionid").max(0);
            let rep_idx = col_i64(&fields, &idx, "reputationindex");
            let data_json = serde_json::json!({
                "description": desc,
                "parent_faction_id": parent_id,
                "reputation_index": rep_idx
            })
            .to_string();
            rows.push((fid, name.to_string(), name.to_ascii_lowercase(), data_json));
        }
        if rows.is_empty() {
            continue;
        }
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 4);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, nm, nl, dj)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 4;
            sql.push_str(&format!(
                "($1,'faction',${},${},${},'','',${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3
            ));
            params.push(id);
            params.push(nm);
            params.push(nl);
            params.push(dj);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name = EXCLUDED.name, name_lower = EXCLUDED.name_lower,
                data = codex_entries.data || EXCLUDED.data, updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            let ids: Vec<i64> = rows.iter().map(|(id, ..)| *id).collect();
            let _ = client
                .execute(
                    "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                     SELECT flavor, 'faction', entry_id, 'child_of', 'faction', (data->>'parent_faction_id')::bigint, 1, 0, '{}'::jsonb, $3
                     FROM codex_entries
                     WHERE flavor = $1 AND entry_type = 'faction' AND entry_id = ANY($2)
                       AND COALESCE((data->>'parent_faction_id')::bigint, 0) > 0
                     ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET updated_at = EXCLUDED.updated_at",
                    &[&flavor, &ids, &now],
                )
                .await;
            total += rows.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `Map.csv` (continents, dungeons, raids, battlegrounds) into `codex_entries` (`entry_type = 'map'`).
async fn reconcile_maps_csv_pg(flavor: &str, csv: &str, now: i64) -> i64 {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(csv, &["id", "mapname_lang"]) else {
        return 0;
    };
    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut rows: Vec<(i64, String, String, String, String)> = Vec::new();
        for &(s, e) in chunk_offsets {
            let Some(line) = csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let map_id = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "mapname_lang");
            if map_id < 0 || name.is_empty() {
                continue;
            }
            let dir = col_str(&fields, &idx, "directory").to_ascii_lowercase();
            let inst_type = col_i64(&fields, &idx, "instancetype");
            let max_players = col_i64(&fields, &idx, "maxplayers").max(0);
            let desc0 = col_str(&fields, &idx, "mapdescription0_lang");
            let data_json = serde_json::json!({
                "instance_type": inst_type,
                "max_players": max_players,
                "description": desc0
            })
            .to_string();
            rows.push((map_id, name.to_string(), name.to_ascii_lowercase(), dir, data_json));
        }
        if rows.is_empty() {
            continue;
        }
        let Some(client) = pg::get_client().await else {
            return total;
        };
        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 5);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, nm, nl, dir, dj)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 5;
            sql.push_str(&format!(
                "($1,'map',${},${},${},'',${},${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4
            ));
            params.push(id);
            params.push(nm);
            params.push(nl);
            params.push(dir);
            params.push(dj);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name = EXCLUDED.name, name_lower = EXCLUDED.name_lower,
                zone_name = EXCLUDED.zone_name, data = codex_entries.data || EXCLUDED.data,
                updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            total += rows.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }
    total
}

/// Reconciles `SkillLine.csv` into `codex_entries` (`entry_type = 'skill'`), and writes
/// `spell --in_skill--> skill` edges from `SkillLineAbility.csv`.
async fn reconcile_skills_and_links_csv_pg(
    flavor: &str,
    skill_csv: &str,
    ability_csv: Option<&str>,
    now: i64,
) -> (i64, i64) {
    let Some((idx, offsets)) = parse_csv_header_and_offsets(skill_csv, &["id", "displayname_lang"])
    else {
        return (0, 0);
    };
    let mut skills_synced = 0i64;
    let mut edges_synced = 0i64;

    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let mut rows: Vec<(i64, String, String, String, String)> = Vec::new();
        for &(s, e) in chunk_offsets {
            let Some(line) = skill_csv.get(s..e) else { continue };
            let fields = parse_csv_line(line);
            let sid = col_i64(&fields, &idx, "id");
            let name = col_str(&fields, &idx, "displayname_lang");
            if sid <= 0 || name.is_empty() {
                continue;
            }
            let cat_id = col_i64(&fields, &idx, "categoryid");
            let icon_fdid = col_i64(&fields, &idx, "spelliconfileid");
            let icon = if icon_fdid > 0 {
                icon_fdid.to_string()
            } else {
                String::new()
            };
            let desc = col_str(&fields, &idx, "description_lang");
            let data_json = serde_json::json!({
                "category_id": cat_id,
                "description": desc
            })
            .to_string();
            rows.push((sid, name.to_string(), name.to_ascii_lowercase(), icon, data_json));
        }
        if rows.is_empty() {
            continue;
        }
        let Some(client) = pg::get_client().await else {
            return (skills_synced, edges_synced);
        };
        let mut sql = String::from(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ",
        );
        let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + rows.len() * 5);
        params.push(&flavor);
        params.push(&now);
        for (i, (id, nm, nl, ic, dj)) in rows.iter().enumerate() {
            if i > 0 {
                sql.push(',');
            }
            let base = 3 + i * 5;
            sql.push_str(&format!(
                "($1,'skill',${},${},${},${},'',${}::text::jsonb,$2)",
                base,
                base + 1,
                base + 2,
                base + 3,
                base + 4
            ));
            params.push(id);
            params.push(nm);
            params.push(nl);
            params.push(ic);
            params.push(dj);
        }
        sql.push_str(
            " ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name = EXCLUDED.name, name_lower = EXCLUDED.name_lower,
                icon = CASE WHEN EXCLUDED.icon <> '' THEN EXCLUDED.icon ELSE codex_entries.icon END,
                data = codex_entries.data || EXCLUDED.data, updated_at = EXCLUDED.updated_at",
        );
        if client.execute(sql.as_str(), &params).await.is_ok() {
            skills_synced += rows.len() as i64;
        }
        drop(client);
        tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
    }

    if let Some(ab_csv) = ability_csv {
        if let Some((ab_idx, ab_offsets)) =
            parse_csv_header_and_offsets(ab_csv, &["spell", "skillline"])
        {
            let mut links: HashMap<(i64, i64), i64> = HashMap::new();
            for &(s, e) in &ab_offsets {
                let Some(line) = ab_csv.get(s..e) else { continue };
                let fields = parse_csv_line(line);
                let spell_id = col_i64(&fields, &ab_idx, "spell");
                let skill_id = col_i64(&fields, &ab_idx, "skillline");
                let min_rank = col_i64(&fields, &ab_idx, "minskilllinerank").max(0);
                if spell_id > 0 && skill_id > 0 {
                    links.entry((spell_id, skill_id)).or_insert(min_rank);
                }
            }
            let all_links: Vec<(i64, i64, i64)> = links
                .into_iter()
                .map(|((sp, sk), rk)| (sp, sk, rk))
                .collect();
            for chunk in all_links.chunks(CHUNK_SIZE) {
                let Some(client) = pg::get_client().await else {
                    break;
                };
                let mut sql = String::from(
                    "INSERT INTO codex_edges (
                        flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
                     ) VALUES ",
                );
                let mut params: Vec<&(dyn ToSql + Sync)> = Vec::with_capacity(2 + chunk.len() * 3);
                params.push(&flavor);
                params.push(&now);
                for (i, (sp, sk, rk)) in chunk.iter().enumerate() {
                    if i > 0 {
                        sql.push(',');
                    }
                    let base = 3 + i * 3;
                    sql.push_str(&format!(
                        "($1,'spell',${},'in_skill','skill',${},${},0,'{{}}'::jsonb,$2)",
                        base,
                        base + 1,
                        base + 2
                    ));
                    params.push(sp);
                    params.push(sk);
                    params.push(rk);
                }
                sql.push_str(
                    " ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        count = EXCLUDED.count, updated_at = EXCLUDED.updated_at",
                );
                if client.execute(sql.as_str(), &params).await.is_ok() {
                    edges_synced += chunk.len() as i64;
                }
                drop(client);
                tokio::time::sleep(std::time::Duration::from_millis(CHUNK_SLEEP_MS)).await;
            }
        }
    }

    (skills_synced, edges_synced)
}

async fn fetch_latest_build(http: &reqwest::Client, product: &str) -> Option<String> {
    let url = format!("https://wago.tools/api/builds/{product}/latest");
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    val.get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

async fn fetch_db2_csv(
    http: &reqwest::Client,
    table: &str,
    product: &str,
    build: &str,
) -> Option<String> {
    let url = format!("https://wago.tools/db2/{table}/csv?product={product}&build={build}");
    let resp = http
        .get(&url)
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.text().await.ok()
}

pub async fn sync_all_wago_products(state: &Arc<AppState>) {
    for (product, flavor) in configured_products() {
        let Some(latest_build) = fetch_latest_build(&state.http, &product).await else {
            continue;
        };
        let (last_build, last_schema): (Option<String>, i32) = match pg::get_client().await {
            Some(client) => client
                .query_opt(
                    "SELECT last_build, schema_version FROM wago_sync_state WHERE product = $1",
                    &[&product],
                )
                .await
                .ok()
                .flatten()
                .map(|r| (Some(r.get::<_, String>(0)), r.get::<_, i32>(1)))
                .unwrap_or((None, 0)),
            None => continue,
        };
        if last_build.as_deref() == Some(latest_build.as_str())
            && last_schema >= WAGO_SCHEMA_VERSION
        {
            continue;
        }

        let now = now_secs() as i64;
        let mut items_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "ItemSparse", &product, &latest_build).await {
            items_synced = reconcile_item_sparse_csv_pg(&flavor, &latest_build, &csv, now).await;
        }
        let mut item_meta_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "Item", &product, &latest_build).await {
            item_meta_updated = reconcile_item_meta_csv_pg(&flavor, &csv).await;
        }

        let mut spells_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellName", &product, &latest_build).await {
            spells_synced = reconcile_spell_name_csv_pg(&flavor, &csv, now).await;
        }
        let mut spell_icons_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellMisc", &product, &latest_build).await {
            spell_icons_updated = reconcile_spell_misc_csv_pg(&flavor, &csv).await;
        }
        let mut spell_levels_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellLevels", &product, &latest_build).await
        {
            spell_levels_updated = reconcile_spell_levels_csv_pg(&flavor, &csv).await;
        }
        let mut spell_text_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "Spell", &product, &latest_build).await {
            spell_text_updated = reconcile_spell_text_csv_pg(&flavor, &csv).await;
        }
        let skill_ability_csv =
            fetch_db2_csv(&state.http, "SkillLineAbility", &product, &latest_build).await;
        let mut skill_line_tagged = 0i64;
        if let Some(ref csv) = skill_ability_csv {
            skill_line_tagged = reconcile_skill_line_ability_csv_pg(&flavor, csv).await;
        }
        if skill_line_tagged > 0 {
            eprintln!("[wago-sync] {product}: tagged {skill_line_tagged} player class spells via SkillLineAbility");
        }
        let mut skills_synced = 0i64;
        let mut skill_edges = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SkillLine", &product, &latest_build).await {
            (skills_synced, skill_edges) = reconcile_skills_and_links_csv_pg(
                &flavor,
                &csv,
                skill_ability_csv.as_deref(),
                now,
            )
            .await;
        }
        let mut maps_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "Map", &product, &latest_build).await {
            maps_synced = reconcile_maps_csv_pg(&flavor, &csv, now).await;
        }
        let mut areas_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "AreaTable", &product, &latest_build).await {
            areas_synced = reconcile_area_table_csv_pg(&flavor, &csv, now).await;
        }
        let mut factions_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "Faction", &product, &latest_build).await {
            factions_synced = reconcile_factions_csv_pg(&flavor, &csv, now).await;
        }
        let mut sets_synced = 0i64;
        let mut set_edges = 0i64;
        if let Some(set_csv) = fetch_db2_csv(&state.http, "ItemSet", &product, &latest_build).await
        {
            let ss_csv = fetch_db2_csv(&state.http, "ItemSetSpell", &product, &latest_build).await;
            (sets_synced, set_edges) =
                reconcile_item_sets_csv_pg(&flavor, &set_csv, ss_csv.as_deref(), now).await;
        }
        let mut item_effect_edges = 0i64;
        if let Some(ef_csv) =
            fetch_db2_csv(&state.http, "ItemEffect", &product, &latest_build).await
        {
            if let Some(xe_csv) =
                fetch_db2_csv(&state.http, "ItemXItemEffect", &product, &latest_build).await
            {
                item_effect_edges =
                    reconcile_item_effects_csv_pg(&flavor, &ef_csv, &xe_csv, now).await;
            }
        }
        let mut recipes_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellEffect", &product, &latest_build).await
        {
            recipes_synced = reconcile_spell_effect_recipes_csv_pg(&flavor, &csv, now).await;
        }
        let mut reagents_synced = 0i64;
        if let Some(csv) =
            fetch_db2_csv(&state.http, "SpellReagents", &product, &latest_build).await
        {
            reagents_synced = reconcile_spell_reagents_csv_pg(&flavor, &csv, now).await;
        }

        if items_synced > 0
            || spells_synced > 0
            || areas_synced > 0
            || maps_synced > 0
            || factions_synced > 0
            || sets_synced > 0
            || skills_synced > 0
            || recipes_synced > 0
            || reagents_synced > 0
            || item_effect_edges > 0
        {
            if let Some(client) = pg::get_client().await {
                let _ = client
                    .execute(
                        "INSERT INTO wago_sync_state (
                            product, flavor, last_build, items_synced, spells_synced, synced_at, schema_version
                         ) VALUES ($1, $2, $3, $4, $5, $6, $7)
                         ON CONFLICT (product) DO UPDATE SET
                            flavor         = EXCLUDED.flavor,
                            last_build     = EXCLUDED.last_build,
                            items_synced   = EXCLUDED.items_synced,
                            spells_synced  = EXCLUDED.spells_synced,
                            synced_at      = EXCLUDED.synced_at,
                            schema_version = EXCLUDED.schema_version",
                        &[
                            &product,
                            &flavor,
                            &latest_build,
                            &items_synced,
                            &spells_synced,
                            &now,
                            &WAGO_SCHEMA_VERSION,
                        ],
                    )
                    .await;
                let _ = client.execute("ANALYZE codex_entries", &[]).await;
                let _ = client.execute("ANALYZE codex_edges", &[]).await;
            }
            eprintln!(
                "[wago-sync] {product} ({flavor}) build {latest_build} (v{WAGO_SCHEMA_VERSION}): \
                 {items_synced} items (+{item_meta_updated} meta, +{item_effect_edges} effect edges), \
                 {spells_synced} spells (+{spell_icons_updated} icons, +{spell_levels_updated} lvls, +{spell_text_updated} text), \
                 {areas_synced} areas, {maps_synced} maps, {factions_synced} factions, \
                 {sets_synced} sets (+{set_edges} edges), {skills_synced} skills (+{skill_edges} edges), \
                 {recipes_synced} recipes, {reagents_synced} reagents"
            );
        }
    }
}

pub fn spawn_background_wago_poller(state: Arc<AppState>) {
    if !is_wago_sync_enabled() {
        eprintln!("[wago-sync] disabled via LITEFORGE_WAGO_SYNC");
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(INITIAL_DELAY_SECS)).await;
        // Never compete with startup refinery schema migrations for locks on `codex_entries`.
        while !pg::migrations_ready() {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
        loop {
            sync_all_wago_products(&state).await;
            tokio::time::sleep(std::time::Duration::from_secs(POLL_INTERVAL_SECS)).await;
        }
    });
}

#[allow(dead_code)]
pub async fn get_wago_sync_status(State(_state): State<Arc<AppState>>) -> impl IntoResponse {
    let rows: Vec<WagoSyncStateRow> = match pg::get_client().await {
        Some(client) => client
            .query(
                "SELECT product, flavor, last_build, items_synced, spells_synced, synced_at,
                        COALESCE(schema_version, 1)
                 FROM wago_sync_state
                 ORDER BY product ASC",
                &[],
            )
            .await
            .ok()
            .map(|rs| {
                rs.into_iter()
                    .map(|r| WagoSyncStateRow {
                        product: r.get(0),
                        flavor: r.get(1),
                        last_build: r.get(2),
                        items_synced: r.get(3),
                        spells_synced: r.get(4),
                        synced_at: r.get(5),
                        schema_version: r.get::<_, i32>(6) as i64,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };

    let configured: Vec<String> = configured_products()
        .into_iter()
        .map(|(p, f)| format!("{p}:{f}"))
        .collect();

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=30, stale-while-revalidate=60",
        )],
        Json(serde_json::json!({
            "enabled": is_wago_sync_enabled(),
            "schemaVersion": WAGO_SCHEMA_VERSION,
            "configuredProducts": configured,
            "missingForeverProduct": false,
            "foreverNote": "",
            "products": rows,
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_csv_fields_with_commas_and_escaped_quotes() {
        let row = parse_csv_line(r#"19019,"Thunderfury, ""Blessed"" Blade",5,80,60,123456"#);
        assert_eq!(row.len(), 6);
        assert_eq!(row[0], "19019");
        assert_eq!(row[1], r#"Thunderfury, "Blessed" Blade"#);
        assert_eq!(row[5], "123456");
    }

    #[test]
    fn maps_class_masks_and_csv_headers() {
        assert_eq!(class_name_from_mask(1), "Warrior");
        assert_eq!(class_name_from_mask(128), "Mage");
        assert_eq!(class_name_from_mask(1024), "Druid");
        assert_eq!(class_name_from_mask(3), "");
        assert_eq!(class_name_from_mask(0), "");

        let csv = "ID,Display_lang,OverallQualityID\n19019,Thunderfury,5\n";
        let (idx, offsets) =
            parse_csv_header_and_offsets(csv, &["id", "display_lang"]).unwrap();
        assert_eq!(offsets.len(), 1);
        let fields = parse_csv_line(&csv[offsets[0].0..offsets[0].1]);
        assert_eq!(col_i64(&fields, &idx, "id"), 19019);
        assert_eq!(col_str(&fields, &idx, "display_lang"), "Thunderfury");
        assert_eq!(col_i64(&fields, &idx, "overallqualityid"), 5);
    }

    #[test]
    fn filters_dev_placeholders_without_touching_real_wow_names() {
        assert!(is_dev_placeholder_name("[PH] Epic Sword"));
        assert!(is_dev_placeholder_name("Monster - Shadowfang Axe"));
        assert!(is_dev_placeholder_name("zzOLD_WarriorTier"));
        assert!(is_dev_placeholder_name("Spell (DNT)"));
        assert!(is_dev_placeholder_name("QA - Test Ring"));
        assert!(is_dev_placeholder_name("DO NOT USE Sword"));
        assert!(is_dev_placeholder_name("DEPRECATED Flask"));
        // Real WoW names must never be filtered
        assert!(!is_dev_placeholder_name("Old Crafty"));
        assert!(!is_dev_placeholder_name("Old Ironjaw"));
        assert!(!is_dev_placeholder_name("Old Blanchy's Feed Pouch"));
        assert!(!is_dev_placeholder_name("Monster Omelette"));
        assert!(!is_dev_placeholder_name("Test of Faith"));
        assert!(!is_dev_placeholder_name("Black Lotus"));
    }
}
