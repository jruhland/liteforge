//! Automated server-side `wago.tools` DB2 sync worker.
//!
//! Periodically polls `https://wago.tools/api/builds/{product}/latest` (every 6 hours),
//! skips unchanged builds matching `WAGO_SCHEMA_VERSION` using `wago_sync_state`, and
//! reconciles `ItemSparse`, `Item`, `SpellName`, `SpellMisc`, and `SpellLevels` CSV
//! tables into `codex_items` / `codex_spells` in small chunked transactions (releasing
//! the SQLite write lock between chunks so HTTP requests and reads never stall).
//!
//! - Zero desktop app bloat or end-user game-file access.
//! - Zero manual patch-day chores.
//! - Preserves crowdsourced Companion fields (drop rates, spawn coords, tooltips, text icons).

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

use crate::{codex_db, now_secs, AppState};

const POLL_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 hours
const INITIAL_DELAY_SECS: u64 = 60;
const CHUNK_SIZE: usize = 500;
/// Bump when adding new DB2 tables so existing builds re-enrich automatically.
const WAGO_SCHEMA_VERSION: i64 = 4;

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

pub fn init_wago_sync_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS wago_sync_state (
            product        TEXT PRIMARY KEY,
            flavor         TEXT NOT NULL,
            last_build     TEXT NOT NULL DEFAULT '',
            items_synced   INTEGER NOT NULL DEFAULT 0,
            spells_synced  INTEGER NOT NULL DEFAULT 0,
            synced_at      INTEGER NOT NULL DEFAULT 0,
            schema_version INTEGER NOT NULL DEFAULT 1
        );",
    )?;
    // Backwards-compatible migration for existing DBs created before schema_version existed.
    let _ = conn.execute(
        "ALTER TABLE wago_sync_state ADD COLUMN schema_version INTEGER NOT NULL DEFAULT 1",
        [],
    );
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS codex_areas (
            flavor            TEXT NOT NULL,
            area_id           INTEGER NOT NULL,
            zone_key          TEXT NOT NULL DEFAULT '',
            name              TEXT NOT NULL,
            continent_id      INTEGER NOT NULL DEFAULT 0,
            parent_area_id    INTEGER NOT NULL DEFAULT 0,
            exploration_level INTEGER NOT NULL DEFAULT 0,
            updated_at        INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, area_id)
        );
        CREATE INDEX IF NOT EXISTS idx_codex_areas_name ON codex_areas (flavor, name);",
    )?;
    Ok(())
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
    let mut out = vec![
        ("wow_classic_era".to_string(), "classic_era".to_string()),
        ("wow_classic".to_string(), "classic".to_string()),
        ("wow".to_string(), "retail".to_string()),
    ];
    if let Ok(forever_prod) = std::env::var("LITEFORGE_WAGO_FOREVER_PRODUCT") {
        let p = forever_prod.trim().to_string();
        if !p.is_empty() {
            out.push((p, "forever".to_string()));
        }
    }
    out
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

/// Reconciles a `wago.tools` `ItemSparse` CSV into `codex_items`, preserving crowdsourced
/// fields and recording patch-tagged revisions whenever core stats/names change.
#[cfg_attr(not(test), allow(dead_code))]
pub fn reconcile_item_sparse_csv(
    conn: &mut Connection,
    flavor: &str,
    build_tag: &str,
    csv: &str,
    now: i64,
) -> rusqlite::Result<i64> {
    let mut lines = csv.lines();
    let Some(header_line) = lines.next() else {
        return Ok(0);
    };
    let idx = header_index(&parse_csv_line(header_line));
    if !idx.contains_key("id") || !idx.contains_key("display_lang") {
        return Ok(0);
    }
    let rows: Vec<&str> = lines.filter(|l| !l.trim().is_empty()).collect();
    let mut synced = 0i64;
    for chunk in rows.chunks(CHUNK_SIZE) {
        synced += reconcile_item_sparse_chunk(conn, flavor, build_tag, &idx, chunk, now)?;
    }
    Ok(synced)
}

fn reconcile_item_sparse_chunk(
    conn: &mut Connection,
    flavor: &str,
    build_tag: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
    now: i64,
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut synced = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO codex_items (
                flavor, item_id, name, name_lower, quality, item_level, req_level,
                sell_copper, crowdsourced, sample_count, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 1, ?9)
             ON CONFLICT(flavor, item_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                quality = CASE WHEN excluded.quality > 0 THEN excluded.quality ELSE codex_items.quality END,
                item_level = CASE WHEN excluded.item_level > 0 THEN excluded.item_level ELSE codex_items.item_level END,
                req_level = CASE WHEN excluded.req_level > 0 THEN excluded.req_level ELSE codex_items.req_level END,
                sell_copper = CASE WHEN excluded.sell_copper > 0 THEN excluded.sell_copper ELSE codex_items.sell_copper END,
                updated_at = excluded.updated_at",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let item_id = col_i64(&fields, idx, "id");
            let name = col_str(&fields, idx, "display_lang");
            if item_id <= 0 || name.is_empty() {
                continue;
            }
            let name_lower = name.to_ascii_lowercase();
            let quality = col_i64(&fields, idx, "overallqualityid").clamp(0, 8);
            let item_level = col_i64(&fields, idx, "itemlevel").max(0);
            let req_level = col_i64(&fields, idx, "requiredlevel").max(0);
            let sell_copper = col_i64(&fields, idx, "sellprice").max(0);
            stmt.execute(params![
                flavor,
                item_id,
                name,
                name_lower,
                quality,
                item_level,
                req_level,
                sell_copper,
                now
            ])?;
            codex_db::record_item_revision_if_changed(&tx, flavor, item_id, Some(build_tag), now);
            synced += 1;
        }
    }
    tx.commit()?;
    Ok(synced)
}

/// Enriches existing `codex_items` with `IconFileDataID`, `ClassID`, and `SubclassID`
/// from the `wago.tools` `Item` DB2 CSV without overwriting crowdsourced icons/metadata.
fn reconcile_item_meta_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut updated = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE codex_items
             SET icon = CASE WHEN icon = '' AND ?3 != '' THEN ?3 ELSE icon END,
                 item_class = CASE WHEN item_class = 0 AND ?4 > 0 THEN ?4 ELSE item_class END,
                 item_subclass = CASE WHEN item_subclass = 0 AND ?5 > 0 THEN ?5 ELSE item_subclass END
             WHERE flavor = ?1 AND item_id = ?2
               AND ((icon = '' AND ?3 != '') OR (item_class = 0 AND ?4 > 0) OR (item_subclass = 0 AND ?5 > 0))",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let item_id = col_i64(&fields, idx, "id");
            if item_id <= 0 {
                continue;
            }
            let icon_fdid = col_i64(&fields, idx, "iconfiledataid");
            let icon_str = if icon_fdid > 0 {
                icon_fdid.to_string()
            } else {
                String::new()
            };
            let class_id = col_i64(&fields, idx, "classid").max(0);
            let subclass_id = col_i64(&fields, idx, "subclassid").max(0);
            if icon_str.is_empty() && class_id == 0 && subclass_id == 0 {
                continue;
            }
            updated += stmt.execute(params![flavor, item_id, icon_str, class_id, subclass_id])? as i64;
        }
    }
    tx.commit()?;
    Ok(updated)
}

/// Reconciles a `wago.tools` `SpellName` CSV into `codex_spells`, preserving rich fields.
#[cfg_attr(not(test), allow(dead_code))]
pub fn reconcile_spell_name_csv(
    conn: &mut Connection,
    flavor: &str,
    csv: &str,
    now: i64,
) -> rusqlite::Result<i64> {
    let mut lines = csv.lines();
    let Some(header_line) = lines.next() else {
        return Ok(0);
    };
    let idx = header_index(&parse_csv_line(header_line));
    if !idx.contains_key("id") || !idx.contains_key("name_lang") {
        return Ok(0);
    }
    let rows: Vec<&str> = lines.filter(|l| !l.trim().is_empty()).collect();
    let mut synced = 0i64;
    for chunk in rows.chunks(CHUNK_SIZE) {
        synced += reconcile_spell_name_chunk(conn, flavor, &idx, chunk, now)?;
    }
    Ok(synced)
}

fn reconcile_spell_name_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
    now: i64,
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut synced = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO codex_spells (
                flavor, spell_id, name, name_lower, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(flavor, spell_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                updated_at = excluded.updated_at",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, idx, "id");
            let name = col_str(&fields, idx, "name_lang");
            if spell_id <= 0 || name.is_empty() {
                continue;
            }
            let name_lower = name.to_ascii_lowercase();
            stmt.execute(params![flavor, spell_id, name, name_lower, now])?;
            synced += 1;
        }
    }
    tx.commit()?;
    Ok(synced)
}

/// Enriches existing `codex_spells` with `SpellIconFileDataID` from `SpellMisc` DB2 CSV.
fn reconcile_spell_misc_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut updated = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE codex_spells
             SET icon = ?3
             WHERE flavor = ?1 AND spell_id = ?2 AND icon = ''",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, idx, "spellid");
            let icon_fdid = col_i64(&fields, idx, "spelliconfiledataid");
            if spell_id <= 0 || icon_fdid <= 0 {
                continue;
            }
            let icon_str = icon_fdid.to_string();
            updated += stmt.execute(params![flavor, spell_id, icon_str])? as i64;
        }
    }
    tx.commit()?;
    Ok(updated)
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

/// Tags player class spells in `codex_spells` from `SkillLineAbility` DB2 CSV so player
/// ranks are cleanly distinguished from NPC/creature spells sharing the same name.
fn reconcile_skill_line_ability_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut updated = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE codex_spells
             SET class_name = ?3
             WHERE flavor = ?1 AND spell_id = ?2 AND class_name = ''",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, idx, "spell");
            let class_mask = col_i64(&fields, idx, "classmask");
            let class_name = class_name_from_mask(class_mask);
            if spell_id <= 0 || class_name.is_empty() {
                continue;
            }
            updated += stmt.execute(params![flavor, spell_id, class_name])? as i64;
        }
    }
    tx.commit()?;
    Ok(updated)
}

/// Enriches existing `codex_spells` with `req_level` from `SpellLevels` DB2 CSV.
fn reconcile_spell_levels_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut updated = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE codex_spells
             SET req_level = ?3
             WHERE flavor = ?1 AND spell_id = ?2 AND req_level = 0",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let spell_id = col_i64(&fields, idx, "spellid");
            let base_lvl = col_i64(&fields, idx, "baselevel");
            let spell_lvl = col_i64(&fields, idx, "spelllevel");
            let req = if base_lvl > 0 { base_lvl } else { spell_lvl };
            if spell_id <= 0 || req <= 0 {
                continue;
            }
            updated += stmt.execute(params![flavor, spell_id, req])? as i64;
        }
    }
    tx.commit()?;
    Ok(updated)
}

/// Reconciles `AreaTable` DB2 CSV into `codex_areas` for authoritative zone names & hierarchy.
fn reconcile_area_table_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    chunk: &[&str],
    now: i64,
) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mut synced = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO codex_areas (
                flavor, area_id, zone_key, name, continent_id, parent_area_id,
                exploration_level, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(flavor, area_id) DO UPDATE SET
                zone_key = excluded.zone_key,
                name = excluded.name,
                continent_id = excluded.continent_id,
                parent_area_id = excluded.parent_area_id,
                exploration_level = excluded.exploration_level,
                updated_at = excluded.updated_at",
        )?;
        for line in chunk {
            let fields = parse_csv_line(line);
            let area_id = col_i64(&fields, idx, "id");
            let name = col_str(&fields, idx, "areaname_lang");
            if area_id <= 0 || name.is_empty() {
                continue;
            }
            let zone_key = col_str(&fields, idx, "zonename").to_ascii_lowercase();
            let continent_id = col_i64(&fields, idx, "continentid");
            let parent_area_id = col_i64(&fields, idx, "parentareaid").max(0);
            let exp_level = col_i64(&fields, idx, "explorationlevel").max(0);
            stmt.execute(params![
                flavor,
                area_id,
                zone_key,
                name,
                continent_id,
                parent_area_id,
                exp_level,
                now
            ])?;
            synced += 1;
        }
    }
    tx.commit()?;
    Ok(synced)
}

async fn run_chunked_csv<F>(
    state: &Arc<AppState>,
    csv: String,
    required_cols: &[&str],
    apply_chunk: F,
) -> i64
where
    F: Fn(&mut Connection, &HashMap<String, usize>, &[&str]) -> rusqlite::Result<i64>
        + Send
        + Sync
        + 'static,
{
    let csv = Arc::new(csv);
    let apply_chunk = Arc::new(apply_chunk);

    // Parse header and collect line byte ranges without cloning every line.
    let mut header_end = match csv.find('\n') {
        Some(pos) => pos,
        None => return 0,
    };
    let header_line = csv[..header_end].trim_end_matches('\r');
    let idx = Arc::new(header_index(&parse_csv_line(header_line)));
    if required_cols.iter().any(|c| !idx.contains_key(*c)) {
        return 0;
    }

    let mut offsets: Vec<(usize, usize)> = Vec::new();
    let bytes = csv.as_bytes();
    header_end += 1;
    let mut start = header_end;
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

    let mut total = 0i64;
    for chunk_offsets in offsets.chunks(CHUNK_SIZE) {
        let st = Arc::clone(state);
        let csv_c = Arc::clone(&csv);
        let idx_c = Arc::clone(&idx);
        let fn_c = Arc::clone(&apply_chunk);
        let range_vec: Vec<(usize, usize)> = chunk_offsets.to_vec();
        let n = tokio::task::spawn_blocking(move || {
            let chunk_lines: Vec<&str> = range_vec
                .iter()
                .filter_map(|&(s, e)| csv_c.get(s..e))
                .collect();
            let mut db = st.codex_db.lock().expect("codex_db mutex poisoned");
            fn_c(&mut db, &idx_c, &chunk_lines).unwrap_or(0)
        })
        .await
        .unwrap_or(0);
        total += n;
        // Release the write lock and sleep briefly between chunks so HTTP requests and
        // /health probes always get CPU headroom on single-vCPU shared VMs.
        tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    }
    total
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
        let (last_build, last_schema): (Option<String>, i64) = {
            let db = state.codex_db.lock().expect("codex_db mutex poisoned");
            let _ = init_wago_sync_table(&db);
            db.query_row(
                "SELECT last_build, schema_version FROM wago_sync_state WHERE product = ?1",
                params![product],
                |r| Ok((Some(r.get::<_, String>(0)?), r.get::<_, i64>(1).unwrap_or(1))),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or((None, 0))
        };
        if last_build.as_deref() == Some(latest_build.as_str())
            && last_schema >= WAGO_SCHEMA_VERSION
        {
            continue;
        }

        let now = now_secs() as i64;
        let mut items_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "ItemSparse", &product, &latest_build).await {
            let fl = flavor.clone();
            let bld = latest_build.clone();
            items_synced = run_chunked_csv(
                state,
                csv,
                &["id", "display_lang"],
                move |db, idx, chunk| reconcile_item_sparse_chunk(db, &fl, &bld, idx, chunk, now),
            )
            .await;
        }
        let mut item_meta_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "Item", &product, &latest_build).await {
            let fl = flavor.clone();
            item_meta_updated =
                run_chunked_csv(state, csv, &["id"], move |db, idx, chunk| {
                    reconcile_item_meta_chunk(db, &fl, idx, chunk)
                })
                .await;
        }

        let mut spells_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellName", &product, &latest_build).await {
            let fl = flavor.clone();
            spells_synced =
                run_chunked_csv(state, csv, &["id", "name_lang"], move |db, idx, chunk| {
                    reconcile_spell_name_chunk(db, &fl, idx, chunk, now)
                })
                .await;
        }
        let mut spell_icons_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellMisc", &product, &latest_build).await {
            let fl = flavor.clone();
            spell_icons_updated = run_chunked_csv(
                state,
                csv,
                &["spellid", "spelliconfiledataid"],
                move |db, idx, chunk| reconcile_spell_misc_chunk(db, &fl, idx, chunk),
            )
            .await;
        }
        let mut spell_levels_updated = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellLevels", &product, &latest_build).await
        {
            let fl = flavor.clone();
            spell_levels_updated =
                run_chunked_csv(state, csv, &["spellid"], move |db, idx, chunk| {
                    reconcile_spell_levels_chunk(db, &fl, idx, chunk)
                })
                .await;
        }
        let mut skill_line_tagged = 0i64;
        if let Some(csv) =
            fetch_db2_csv(&state.http, "SkillLineAbility", &product, &latest_build).await
        {
            let fl = flavor.clone();
            skill_line_tagged = run_chunked_csv(
                state,
                csv,
                &["spell", "classmask"],
                move |db, idx, chunk| reconcile_skill_line_ability_chunk(db, &fl, idx, chunk),
            )
            .await;
        }
        if skill_line_tagged > 0 {
            eprintln!("[wago-sync] {product}: tagged {skill_line_tagged} player class spells via SkillLineAbility");
        }
        let mut areas_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "AreaTable", &product, &latest_build).await {
            let fl = flavor.clone();
            areas_synced = run_chunked_csv(
                state,
                csv,
                &["id", "areaname_lang"],
                move |db, idx, chunk| reconcile_area_table_chunk(db, &fl, idx, chunk, now),
            )
            .await;
        }
        let mut recipes_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellEffect", &product, &latest_build).await {
            let fl = flavor.clone();
            recipes_synced = run_chunked_csv(
                state,
                csv,
                &["spellid", "effect", "effectitemtype"],
                move |db, idx, chunk| reconcile_spell_effect_recipes_chunk(db, &fl, idx, chunk, now),
            )
            .await;
        }
        let mut reagents_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellReagents", &product, &latest_build).await {
            let fl = flavor.clone();
            reagents_synced = run_chunked_csv(
                state,
                csv,
                &["spellid", "reagent_0"],
                move |db, idx, chunk| reconcile_spell_reagents_chunk(db, &fl, idx, chunk),
            )
            .await;
        }

        if items_synced > 0 || spells_synced > 0 || areas_synced > 0 || recipes_synced > 0 || reagents_synced > 0 {
            let db = state.codex_db.lock().expect("codex_db mutex poisoned");
            let _ = db.execute(
                "INSERT INTO wago_sync_state (product, flavor, last_build, items_synced, spells_synced, synced_at, schema_version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(product) DO UPDATE SET
                    flavor = excluded.flavor,
                    last_build = excluded.last_build,
                    items_synced = excluded.items_synced,
                    spells_synced = excluded.spells_synced,
                    synced_at = excluded.synced_at,
                    schema_version = excluded.schema_version",
                params![
                    product,
                    flavor,
                    latest_build,
                    items_synced,
                    spells_synced,
                    now,
                    WAGO_SCHEMA_VERSION
                ],
            );
            eprintln!(
                "[wago-sync] {product} ({flavor}) build {latest_build} (v{WAGO_SCHEMA_VERSION}): \
                 {items_synced} items (+{item_meta_updated} meta), \
                 {spells_synced} spells (+{spell_icons_updated} icons, +{spell_levels_updated} levels), \
                 {areas_synced} areas, {recipes_synced} recipes, {reagents_synced} reagents"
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
        loop {
            sync_all_wago_products(&state).await;
            tokio::time::sleep(std::time::Duration::from_secs(POLL_INTERVAL_SECS)).await;
        }
    });
}

#[allow(dead_code)]
pub async fn get_wago_sync_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let st = Arc::clone(&state);
    let rows: Vec<WagoSyncStateRow> = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |db| {
            db.prepare(
                "SELECT product, flavor, last_build, items_synced, spells_synced, synced_at,
                        COALESCE(schema_version, 1)
                 FROM wago_sync_state ORDER BY product ASC",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map([], |r| {
                    Ok(WagoSyncStateRow {
                        product: r.get(0)?,
                        flavor: r.get(1)?,
                        last_build: r.get(2)?,
                        items_synced: r.get(3)?,
                        spells_synced: r.get(4)?,
                        synced_at: r.get(5)?,
                        schema_version: r.get(6)?,
                    })
                })
                .ok()
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default()
        })
    })
    .await
    .unwrap_or_default();

    let configured: Vec<String> = configured_products()
        .into_iter()
        .map(|(p, f)| format!("{p}:{f}"))
        .collect();
    let missing_forever = std::env::var("LITEFORGE_WAGO_FOREVER_PRODUCT")
        .map(|v| v.trim().is_empty())
        .unwrap_or(true);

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
            "missingForeverProduct": missing_forever,
            "foreverNote": if missing_forever {
                "wago.tools does not publish a WoW Forever product yet; set LITEFORGE_WAGO_FOREVER_PRODUCT when available."
            } else {
                ""
            },
            "products": rows,
        })),
    )
}

/// Reconciles `SpellEffect` DB2 CSV (`Effect == 24` CREATE_ITEM) into `codex_recipes`.
pub fn reconcile_spell_effect_recipes_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    lines: &[&str],
    now: i64,
) -> rusqlite::Result<i64> {
    let i_spell = match idx.get("spellid") {
        Some(&i) => i,
        None => return Ok(0),
    };
    let i_eff = match idx.get("effect") {
        Some(&i) => i,
        None => return Ok(0),
    };
    let i_item = match idx.get("effectitemtype") {
        Some(&i) => i,
        None => return Ok(0),
    };
    let i_bp = idx
        .get("effectbasepointsf")
        .or_else(|| idx.get("effectbasepoints"))
        .copied();

    let tx = conn.transaction()?;
    let mut synced = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO codex_recipes (flavor, spell_id, name, profession, output_item_id, output_count, updated_at)
             VALUES (
                ?1, ?2,
                COALESCE((SELECT name FROM codex_spells WHERE flavor = ?1 AND spell_id = ?2 LIMIT 1), 'Recipe #' || ?2),
                '',
                ?3,
                ?4,
                ?5
             )
             ON CONFLICT(flavor, spell_id) DO UPDATE SET
                output_item_id = CASE WHEN excluded.output_item_id > 0 THEN excluded.output_item_id ELSE codex_recipes.output_item_id END,
                output_count = CASE WHEN excluded.output_count > 0 THEN excluded.output_count ELSE codex_recipes.output_count END,
                updated_at = excluded.updated_at",
        )?;
        for line in lines {
            let cols = parse_csv_line(line);
            let eff: i64 = cols.get(i_eff).and_then(|s| s.parse().ok()).unwrap_or(0);
            if eff != 24 {
                continue;
            }
            let spell_id: i64 = cols.get(i_spell).and_then(|s| s.parse().ok()).unwrap_or(0);
            let item_id: i64 = cols.get(i_item).and_then(|s| s.parse().ok()).unwrap_or(0);
            if spell_id <= 0 || item_id <= 0 {
                continue;
            }
            let raw_bp: i64 = i_bp
                .and_then(|c| cols.get(c))
                .and_then(|s| s.parse::<f64>().ok())
                .map(|v| v.round() as i64)
                .unwrap_or(0);
            let output_count = (raw_bp + 1).max(1);
            stmt.execute(params![flavor, spell_id, item_id, output_count, now])?;
            let _ = tx.execute(
                "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                 VALUES (?1, 'spell', ?2, 'creates', 'item', ?3, ?4, 0, '{}', ?5)
                 ON CONFLICT(flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                    count = MAX(codex_edges.count, excluded.count),
                    updated_at = excluded.updated_at",
                params![flavor, spell_id, item_id, output_count, now],
            );
            synced += 1;
        }
    }
    tx.commit()?;
    Ok(synced)
}

/// Reconciles `SpellReagents` DB2 CSV into `codex_recipe_reagents`.
pub fn reconcile_spell_reagents_chunk(
    conn: &mut Connection,
    flavor: &str,
    idx: &HashMap<String, usize>,
    lines: &[&str],
) -> rusqlite::Result<i64> {
    let i_spell = match idx.get("spellid") {
        Some(&i) => i,
        None => return Ok(0),
    };
    let mut pairs: Vec<(usize, Option<usize>)> = Vec::new();
    for slot in 0..8 {
        if let Some(&ri) = idx.get(&format!("reagent_{slot}")) {
            let ci = idx.get(&format!("reagentcount_{slot}")).copied();
            pairs.push((ri, ci));
        }
    }
    if pairs.is_empty() {
        return Ok(0);
    }

    let tx = conn.transaction()?;
    let mut synced = 0i64;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO codex_recipe_reagents (flavor, spell_id, item_id, count)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(flavor, spell_id, item_id) DO UPDATE SET
                count = excluded.count",
        )?;
        for line in lines {
            let cols = parse_csv_line(line);
            let spell_id: i64 = cols.get(i_spell).and_then(|s| s.parse().ok()).unwrap_or(0);
            if spell_id <= 0 {
                continue;
            }
            for &(ri, ci) in &pairs {
                let item_id: i64 = cols.get(ri).and_then(|s| s.parse().ok()).unwrap_or(0);
                if item_id <= 0 {
                    continue;
                }
                let count: i64 = ci
                    .and_then(|c| cols.get(c))
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1)
                    .max(1);
                stmt.execute(params![flavor, spell_id, item_id, count])?;
                let _ = tx.execute(
                    "INSERT INTO codex_edges (flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at)
                     VALUES (?1, 'spell', ?2, 'reagent', 'item', ?3, ?4, 0, '{}', ?5)
                     ON CONFLICT(flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                        count = MAX(codex_edges.count, excluded.count),
                        updated_at = excluded.updated_at",
                    params![flavor, spell_id, item_id, count, now_secs()],
                );
                synced += 1;
            }
        }
    }
    tx.commit()?;
    Ok(synced)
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
    fn reconciles_item_sparse_csv_and_records_patch_revisions() {
        let mut conn = Connection::open_in_memory().unwrap();
        codex_db::init_codex_tables(&mut conn).unwrap();

        let csv_v1 = "ID,Display_lang,OverallQualityID,ItemLevel,RequiredLevel,SellPrice\n\
                      19019,\"Thunderfury, Blessed Blade of the Windseeker\",5,80,60,250000\n";
        let n1 = reconcile_item_sparse_csv(&mut conn, "classic_era", "1.15.6.100", csv_v1, 1000)
            .unwrap();
        assert_eq!(n1, 1);

        let rev_count_1: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM codex_item_revisions WHERE flavor = 'classic_era' AND item_id = 19019",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rev_count_1, 1);

        // Re-running identical build does not add a duplicate revision
        reconcile_item_sparse_csv(&mut conn, "classic_era", "1.15.6.100", csv_v1, 1100).unwrap();
        let rev_count_same: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM codex_item_revisions WHERE flavor = 'classic_era' AND item_id = 19019",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rev_count_same, 1);

        // Patched item creates revision 2 with the new build tag
        let csv_v2 = "ID,Display_lang,OverallQualityID,ItemLevel,RequiredLevel,SellPrice\n\
                      19019,\"Thunderfury, Blessed Blade of the Windseeker\",5,84,60,250000\n";
        reconcile_item_sparse_csv(&mut conn, "classic_era", "1.15.7.200", csv_v2, 2000).unwrap();
        let rev_count_2: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM codex_item_revisions WHERE flavor = 'classic_era' AND item_id = 19019",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rev_count_2, 2);
    }

    #[test]
    fn enriches_item_meta_and_spell_misc_without_overwriting_existing() {
        let mut conn = Connection::open_in_memory().unwrap();
        codex_db::init_codex_tables(&mut conn).unwrap();

        let items_csv = "ID,Display_lang,OverallQualityID,ItemLevel,RequiredLevel,SellPrice\n\
                         19019,Thunderfury,5,80,60,250000\n";
        reconcile_item_sparse_csv(&mut conn, "classic_era", "1.15.9", items_csv, 1000).unwrap();

        let item_idx = header_index(&parse_csv_line("ID,IconFileDataID,ClassID,SubclassID"));
        let n_meta = reconcile_item_meta_chunk(
            &mut conn,
            "classic_era",
            &item_idx,
            &["19019,135349,2,7"],
        )
        .unwrap();
        assert_eq!(n_meta, 1);

        let (icon, cls, sub): (String, i64, i64) = conn
            .query_row(
                "SELECT icon, item_class, item_subclass FROM codex_items WHERE flavor='classic_era' AND item_id=19019",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(icon, "135349");
        assert_eq!(cls, 2);
        assert_eq!(sub, 7);

        // Existing non-empty icon must not be overwritten
        let n_meta_2 = reconcile_item_meta_chunk(
            &mut conn,
            "classic_era",
            &item_idx,
            &["19019,999999,2,7"],
        )
        .unwrap();
        assert_eq!(n_meta_2, 0);

        let spells_csv = "ID,Name_lang\n25780,Righteous Fury\n";
        reconcile_spell_name_csv(&mut conn, "classic_era", spells_csv, 1000).unwrap();
        let misc_idx = header_index(&parse_csv_line("ID,SpellID,SpellIconFileDataID"));
        let n_misc = reconcile_spell_misc_chunk(
            &mut conn,
            "classic_era",
            &misc_idx,
            &["1,25780,135962"],
        )
        .unwrap();
        assert_eq!(n_misc, 1);
        let lvl_idx = header_index(&parse_csv_line("ID,SpellID,BaseLevel,SpellLevel"));
        let n_lvl = reconcile_spell_levels_chunk(
            &mut conn,
            "classic_era",
            &lvl_idx,
            &["1,25780,16,16"],
        )
        .unwrap();
        assert_eq!(n_lvl, 1);
        let (sp_icon, sp_req): (String, i64) = conn
            .query_row(
                "SELECT icon, req_level FROM codex_spells WHERE flavor='classic_era' AND spell_id=25780",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(sp_icon, "135962");
        assert_eq!(sp_req, 16);
    }
}
