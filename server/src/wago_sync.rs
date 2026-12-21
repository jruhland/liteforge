//! Automated server-side `wago.tools` DB2 sync worker.
//!
//! Periodically polls `https://wago.tools/api/builds/{product}/latest` (every 6 hours),
//! skips unchanged builds using `wago_sync_state`, and reconciles `ItemSparse` +
//! `SpellName` CSV tables into `codex_items` / `codex_spells` while recording
//! patch-tagged diffs in `codex_item_revisions`.
//!
//! - Zero desktop app bloat or end-user game-file access.
//! - Zero manual patch-day chores for solo maintenance.
//! - Preserves crowdsourced Companion fields (drop rates, spawn coords, tooltips, icons).

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

use crate::{codex_db, now_secs, AppState};

const POLL_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 hours
const INITIAL_DELAY_SECS: u64 = 45;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WagoSyncStateRow {
    pub product: String,
    pub flavor: String,
    pub last_build: String,
    pub items_synced: i64,
    pub spells_synced: i64,
    pub synced_at: i64,
}

pub fn init_wago_sync_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS wago_sync_state (
            product       TEXT PRIMARY KEY,
            flavor        TEXT NOT NULL,
            last_build    TEXT NOT NULL DEFAULT '',
            items_synced  INTEGER NOT NULL DEFAULT 0,
            spells_synced INTEGER NOT NULL DEFAULT 0,
            synced_at     INTEGER NOT NULL DEFAULT 0
        );",
    )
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

    let tx = conn.transaction()?;
    let mut synced = 0i64;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        let item_id = col_i64(&fields, &idx, "id");
        let name = col_str(&fields, &idx, "display_lang");
        if item_id <= 0 || name.is_empty() {
            continue;
        }
        let name_lower = name.to_ascii_lowercase();
        let quality = col_i64(&fields, &idx, "overallqualityid").clamp(0, 8);
        let item_level = col_i64(&fields, &idx, "itemlevel").max(0);
        let req_level = col_i64(&fields, &idx, "requiredlevel").max(0);
        let sell_copper = col_i64(&fields, &idx, "sellprice").max(0);

        tx.execute(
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
            params![
                flavor,
                item_id,
                name,
                name_lower,
                quality,
                item_level,
                req_level,
                sell_copper,
                now
            ],
        )?;
        codex_db::record_item_revision_if_changed(&tx, flavor, item_id, Some(build_tag), now);
        synced += 1;
    }
    tx.commit()?;
    Ok(synced)
}

/// Reconciles a `wago.tools` `SpellName` CSV into `codex_spells`, preserving rich fields.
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

    let tx = conn.transaction()?;
    let mut synced = 0i64;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        let spell_id = col_i64(&fields, &idx, "id");
        let name = col_str(&fields, &idx, "name_lang");
        if spell_id <= 0 || name.is_empty() {
            continue;
        }
        let name_lower = name.to_ascii_lowercase();
        tx.execute(
            "INSERT INTO codex_spells (
                flavor, spell_id, name, name_lower, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(flavor, spell_id) DO UPDATE SET
                name = excluded.name,
                name_lower = excluded.name_lower,
                updated_at = excluded.updated_at",
            params![flavor, spell_id, name, name_lower, now],
        )?;
        synced += 1;
    }
    tx.commit()?;
    Ok(synced)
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
        let last_build: Option<String> = {
            let db = state.codex_db.lock().expect("codex_db mutex poisoned");
            let _ = init_wago_sync_table(&db);
            db.query_row(
                "SELECT last_build FROM wago_sync_state WHERE product = ?1",
                params![product],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        };
        if last_build.as_deref() == Some(latest_build.as_str()) {
            continue;
        }

        let now = now_secs() as i64;
        let mut items_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "ItemSparse", &product, &latest_build).await {
            let st = Arc::clone(state);
            let fl = flavor.clone();
            let bld = latest_build.clone();
            items_synced = tokio::task::spawn_blocking(move || {
                let mut db = st.codex_db.lock().expect("codex_db mutex poisoned");
                reconcile_item_sparse_csv(&mut db, &fl, &bld, &csv, now).unwrap_or(0)
            })
            .await
            .unwrap_or(0);
        }
        let mut spells_synced = 0i64;
        if let Some(csv) = fetch_db2_csv(&state.http, "SpellName", &product, &latest_build).await {
            let st = Arc::clone(state);
            let fl = flavor.clone();
            spells_synced = tokio::task::spawn_blocking(move || {
                let mut db = st.codex_db.lock().expect("codex_db mutex poisoned");
                reconcile_spell_name_csv(&mut db, &fl, &csv, now).unwrap_or(0)
            })
            .await
            .unwrap_or(0);
        }

        if items_synced > 0 || spells_synced > 0 {
            let db = state.codex_db.lock().expect("codex_db mutex poisoned");
            let _ = db.execute(
                "INSERT INTO wago_sync_state (product, flavor, last_build, items_synced, spells_synced, synced_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(product) DO UPDATE SET
                    flavor = excluded.flavor,
                    last_build = excluded.last_build,
                    items_synced = excluded.items_synced,
                    spells_synced = excluded.spells_synced,
                    synced_at = excluded.synced_at",
                params![product, flavor, latest_build, items_synced, spells_synced, now],
            );
            eprintln!(
                "[wago-sync] {product} ({flavor}) build {latest_build}: {items_synced} items, {spells_synced} spells reconciled"
            );
        }
    }
}

pub fn spawn_background_wago_poller(state: Arc<AppState>) {
    // Full DB2 CSV ingestion (ItemSparse/SpellName across Classic + Retail) is very
    // CPU/RAM intensive on small VMs and can starve SQLite locks for minutes.
    // Require explicit opt-in via LITEFORGE_WAGO_SYNC=1.
    let enabled = std::env::var("LITEFORGE_WAGO_SYNC")
        .map(|v| v.trim() == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if !enabled {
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

pub async fn get_wago_sync_status(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let db = state.codex_db.lock().expect("codex_db mutex poisoned");
    let _ = init_wago_sync_table(&db);
    let rows: Vec<WagoSyncStateRow> = db
        .prepare(
            "SELECT product, flavor, last_build, items_synced, spells_synced, synced_at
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
                })
            })
            .ok()
            .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();
    (StatusCode::OK, Json(serde_json::json!({ "products": rows })))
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
}
