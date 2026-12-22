//! Unified Postgres query layer for `codex_entries` (`V001`).
//!
//! Uses native Postgres `TSVECTOR` GIN search + `name_lower text_pattern_ops`
//! prefix lookup over the single `codex_entries` table (`866,321+` rows).

use serde::Serialize;

use crate::pg;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexEntryRow {
    pub entry_type: String,
    pub entry_id: i64,
    pub name: String,
    pub icon: String,
    pub zone_name: String,
    pub data: serde_json::Value,
    pub updated_at: i64,
}

/// Fetches a single entry by `(flavor, entry_type, entry_id)` directly from Postgres.
#[allow(dead_code)]
pub async fn get_entry(flavor: &str, entry_type: &str, entry_id: i64) -> Option<CodexEntryRow> {
    let client = pg::get_client().await?;
    let row = client
        .query_opt(
            "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = $2 AND entry_id = $3
             LIMIT 1",
            &[&flavor, &entry_type, &entry_id],
        )
        .await
        .ok()??;
    let data_text: String = row.get(5);
    let data = serde_json::from_str(&data_text).unwrap_or_else(|_| serde_json::json!({}));
    Some(CodexEntryRow {
        entry_type: row.get(0),
        entry_id: row.get(1),
        name: row.get(2),
        icon: row.get(3),
        zone_name: row.get(4),
        data,
        updated_at: row.get(6),
    })
}

/// Searches `codex_entries` using exact ID lookup, B-tree prefix scan, or `TSVECTOR` GIN FTS.
#[allow(dead_code)]
pub async fn search_entries(
    flavor: &str,
    entry_type: Option<&str>,
    raw_query: &str,
    limit: i64,
) -> Option<Vec<CodexEntryRow>> {
    let client = pg::get_client().await?;
    let q = raw_query.trim();
    let lim = limit.clamp(1, 100);
    let filter_type = entry_type
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));

    let rows = if let Ok(id) = q.parse::<i64>() {
        match filter_type {
            Some(et) => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1 AND entry_type = $2 AND entry_id = $3
                         LIMIT $4",
                        &[&flavor, &et, &id, &lim],
                    )
                    .await
                    .ok()?
            }
            None => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1 AND entry_id = $2
                         LIMIT $3",
                        &[&flavor, &id, &lim],
                    )
                    .await
                    .ok()?
            }
        }
    } else if q.is_empty() {
        match filter_type {
            Some(et) => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1 AND entry_type = $2
                         ORDER BY updated_at DESC
                         LIMIT $3",
                        &[&flavor, &et, &lim],
                    )
                    .await
                    .ok()?
            }
            None => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1
                         ORDER BY updated_at DESC
                         LIMIT $2",
                        &[&flavor, &lim],
                    )
                    .await
                    .ok()?
            }
        }
    } else {
        let prefix = format!("{}%", q.to_ascii_lowercase());
        let mut prefix_rows = match filter_type {
            Some(et) => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1 AND entry_type = $2 AND name_lower LIKE $3
                         ORDER BY LENGTH(name), name
                         LIMIT $4",
                        &[&flavor, &et, &prefix, &lim],
                    )
                    .await
                    .ok()?
            }
            None => {
                client
                    .query(
                        "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                         FROM codex_entries
                         WHERE flavor = $1 AND name_lower LIKE $2
                         ORDER BY LENGTH(name), name
                         LIMIT $3",
                        &[&flavor, &prefix, &lim],
                    )
                    .await
                    .ok()?
            }
        };
        if prefix_rows.is_empty() {
            prefix_rows = match filter_type {
                Some(et) => {
                    client
                        .query(
                            "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                             FROM codex_entries
                             WHERE flavor = $1 AND entry_type = $2
                               AND search_tsv @@ plainto_tsquery('english', $3)
                             ORDER BY ts_rank(search_tsv, plainto_tsquery('english', $3)) DESC, updated_at DESC
                             LIMIT $4",
                            &[&flavor, &et, &q, &lim],
                        )
                        .await
                        .ok()?
                }
                None => {
                    client
                        .query(
                            "SELECT entry_type, entry_id, name, icon, zone_name, data::TEXT, updated_at
                             FROM codex_entries
                             WHERE flavor = $1 AND search_tsv @@ plainto_tsquery('english', $2)
                             ORDER BY ts_rank(search_tsv, plainto_tsquery('english', $2)) DESC, updated_at DESC
                             LIMIT $3",
                            &[&flavor, &q, &lim],
                        )
                        .await
                        .ok()?
                }
            };
        }
        prefix_rows
    };

    Some(
        rows.into_iter()
            .map(|r| {
                let data_text: String = r.get(5);
                let data = serde_json::from_str(&data_text).unwrap_or_else(|_| serde_json::json!({}));
                CodexEntryRow {
                    entry_type: r.get(0),
                    entry_id: r.get(1),
                    name: r.get(2),
                    icon: r.get(3),
                    zone_name: r.get(4),
                    data,
                    updated_at: r.get(6),
                }
            })
            .collect(),
    )
}

/// Upserts a Codex entry directly into Postgres (`codex_entries`).
#[allow(dead_code)]
pub async fn upsert_entry(
    flavor: &str,
    entry_type: &str,
    entry_id: i64,
    name: &str,
    icon: &str,
    zone_name: &str,
    data: &serde_json::Value,
    updated_at: i64,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    let name_lower = name.trim().to_ascii_lowercase();
    let data_json = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());
    client
        .execute(
            "INSERT INTO codex_entries (
                flavor, entry_type, entry_id, name, name_lower, icon, zone_name, data, updated_at
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8::text::jsonb,$9)
             ON CONFLICT (flavor, entry_type, entry_id) DO UPDATE SET
                name       = EXCLUDED.name,
                name_lower = EXCLUDED.name_lower,
                icon       = CASE WHEN EXCLUDED.icon <> '' THEN EXCLUDED.icon ELSE codex_entries.icon END,
                zone_name  = CASE WHEN EXCLUDED.zone_name <> '' THEN EXCLUDED.zone_name ELSE codex_entries.zone_name END,
                data       = codex_entries.data || EXCLUDED.data,
                updated_at = EXCLUDED.updated_at",
            &[&flavor, &entry_type, &entry_id, &name, &name_lower, &icon, &zone_name, &data_json, &updated_at],
        )
        .await
        .is_ok()
}
