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

/// First-level resolved knowledge graph edge from Postgres `codex_edges` joined
/// with `codex_entries` so any detail page (`item`, `spell`, `quest`, `npc`, `object`)
/// can render every relation tab from a single query.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexResolvedEdge {
    pub direction: String,
    pub rel: String,
    pub entity_type: String,
    pub entity_id: i64,
    pub name: String,
    pub icon: String,
    pub zone_name: String,
    pub quality: Option<i64>,
    pub crowdsourced: bool,
    pub count: i64,
    pub samples: i64,
    pub meta: serde_json::Value,
}

/// Fetches all outgoing + incoming 1st-level edges for `(flavor, entry_type, entry_id)`
/// directly from Postgres (`codex_edges` + `codex_entries`).
pub async fn get_first_level_edges(
    flavor: &str,
    entry_type: &str,
    entry_id: i64,
    limit: i64,
) -> Vec<CodexResolvedEdge> {
    let Some(client) = pg::get_client().await else {
        return Vec::new();
    };
    let lim = limit.clamp(1, 200);
    let rows = match client
        .query(
            "(SELECT 'out'::TEXT AS direction, e.rel, e.to_type AS entity_type, e.to_id AS entity_id,
                     COALESCE(n.name, e.to_type || ' #' || e.to_id) AS name,
                     COALESCE(n.icon, '') AS icon,
                     COALESCE(n.zone_name, '') AS zone_name,
                     (n.data->>'quality')::BIGINT AS quality,
                     (COALESCE(n.data->>'crowdsourced', '') IN ('true', '1') OR e.samples > 0) AS crowdsourced,
                     e.count, e.samples, e.meta::TEXT AS meta_text
              FROM codex_edges e
              LEFT JOIN codex_entries n
                ON n.flavor = e.flavor AND n.entry_type = e.to_type AND n.entry_id = e.to_id
              WHERE e.flavor = $1 AND e.from_type = $2 AND e.from_id = $3
              ORDER BY e.rel ASC,
                       (COALESCE(n.data->>'crowdsourced', '') IN ('true', '1') OR e.samples > 0) DESC,
                       e.count DESC, e.to_id ASC
              LIMIT $4)
             UNION ALL
             (SELECT 'in'::TEXT AS direction, e.rel, e.from_type AS entity_type, e.from_id AS entity_id,
                     COALESCE(n.name, e.from_type || ' #' || e.from_id) AS name,
                     COALESCE(n.icon, '') AS icon,
                     COALESCE(n.zone_name, '') AS zone_name,
                     (n.data->>'quality')::BIGINT AS quality,
                     (COALESCE(n.data->>'crowdsourced', '') IN ('true', '1') OR e.samples > 0) AS crowdsourced,
                     e.count, e.samples, e.meta::TEXT AS meta_text
              FROM codex_edges e
              LEFT JOIN codex_entries n
                ON n.flavor = e.flavor AND n.entry_type = e.from_type AND n.entry_id = e.from_id
              WHERE e.flavor = $1 AND e.to_type = $2 AND e.to_id = $3
              ORDER BY e.rel ASC,
                       (COALESCE(n.data->>'crowdsourced', '') IN ('true', '1') OR e.samples > 0) DESC,
                       e.count DESC, e.from_id ASC
              LIMIT $4)",
            &[&flavor, &entry_type, &entry_id, &lim],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };

    rows.into_iter()
        .map(|r| {
            let meta_text: String = r.get(11);
            let meta = serde_json::from_str(&meta_text).unwrap_or_else(|_| serde_json::json!({}));
            CodexResolvedEdge {
                direction: r.get(0),
                rel: r.get(1),
                entity_type: r.get(2),
                entity_id: r.get(3),
                name: r.get(4),
                icon: r.get(5),
                zone_name: r.get(6),
                quality: r.get(7),
                crowdsourced: r.get(8),
                count: r.get(9),
                samples: r.get(10),
                meta,
            }
        })
        .collect()
}

/// Upserts a directed edge directly into Postgres (`codex_edges`).
#[allow(dead_code, clippy::too_many_arguments)]
pub async fn upsert_edge(
    flavor: &str,
    from_type: &str,
    from_id: i64,
    rel: &str,
    to_type: &str,
    to_id: i64,
    count: i64,
    samples: i64,
    meta: &serde_json::Value,
    updated_at: i64,
) -> bool {
    let Some(client) = pg::get_client().await else {
        return false;
    };
    let meta_json = serde_json::to_string(meta).unwrap_or_else(|_| "{}".to_string());
    client
        .execute(
            "INSERT INTO codex_edges (
                flavor, from_type, from_id, rel, to_type, to_id, count, samples, meta, updated_at
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9::text::jsonb,$10)
             ON CONFLICT (flavor, from_type, from_id, rel, to_type, to_id) DO UPDATE SET
                count      = GREATEST(codex_edges.count, EXCLUDED.count),
                samples    = GREATEST(codex_edges.samples, EXCLUDED.samples),
                meta       = CASE WHEN EXCLUDED.meta <> '{}'::jsonb THEN codex_edges.meta || EXCLUDED.meta ELSE codex_edges.meta END,
                updated_at = EXCLUDED.updated_at",
            &[
                &flavor, &from_type, &from_id, &rel, &to_type, &to_id, &count, &samples,
                &meta_json, &updated_at,
            ],
        )
        .await
        .is_ok()
}

#[derive(Debug, serde::Deserialize)]
pub struct CodexEdgesQuery {
    pub flavor: Option<String>,
    pub limit: Option<i64>,
}

/// `GET /api/v1/db/edges/{kind}/{id}?flavor=forever&limit=100`
pub async fn get_codex_edges(
    axum::extract::Path((kind, id)): axum::extract::Path<(String, i64)>,
    axum::extract::Query(q): axum::extract::Query<CodexEdgesQuery>,
) -> impl axum::response::IntoResponse {
    let flavor = q.flavor.unwrap_or_else(|| "forever".to_string());
    let clean_kind = kind.trim().to_ascii_lowercase();
    let limit = q.limit.unwrap_or(100);
    let edges = get_first_level_edges(&flavor, &clean_kind, id, limit).await;
    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=60, stale-while-revalidate=300",
        )],
        axum::Json(serde_json::json!({
            "flavor": flavor,
            "entityType": clean_kind,
            "entityId": id,
            "edges": edges,
        })),
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAreaPin {
    pub kind: String,
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub category: String,
    pub rank: i64,
    pub faction: String,
    pub min_level: i64,
    pub max_level: i64,
    pub x: f64,
    pub y: f64,
    pub seen_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAreaSubzoneRef {
    pub id: i64,
    pub name: String,
    pub exploration_level: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAreaEntityRef {
    pub kind: String,
    pub id: i64,
    pub name: String,
    pub sub_name: String,
    pub zone_name: String,
    pub rank: i64,
    pub min_level: i64,
    pub max_level: i64,
    pub faction: String,
    pub object_type: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAreaDetail {
    pub flavor: String,
    pub id: i64,
    pub name: String,
    pub zone_key: String,
    pub continent_id: i64,
    pub parent_area_id: i64,
    pub parent_name: String,
    pub exploration_level: i64,
    pub sub_zones: Vec<CodexAreaSubzoneRef>,
    pub pins: Vec<CodexAreaPin>,
    pub npcs: Vec<CodexAreaEntityRef>,
    pub objects: Vec<CodexAreaEntityRef>,
    pub quests: Vec<CodexAreaEntityRef>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexZoneSpawnGroup {
    pub zone_name: String,
    pub area_id: Option<i64>,
    pub pins: Vec<CodexAreaPin>,
}

fn json_i64(v: &serde_json::Value, keys: &[&str]) -> i64 {
    for k in keys {
        if let Some(n) = v.get(*k).and_then(|x| x.as_i64()) {
            return n;
        }
        if let Some(f) = v.get(*k).and_then(|x| x.as_f64()) {
            return f.round() as i64;
        }
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if let Ok(n) = s.parse::<i64>() {
                return n;
            }
        }
    }
    0
}

fn json_f64(v: &serde_json::Value, keys: &[&str]) -> f64 {
    for k in keys {
        if let Some(f) = v.get(*k).and_then(|x| x.as_f64()) {
            return f;
        }
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if let Ok(f) = s.parse::<f64>() {
                return f;
            }
        }
    }
    0.0
}

fn json_str<'a>(v: &'a serde_json::Value, keys: &[&str]) -> &'a str {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(|x| x.as_str()) {
            if !s.is_empty() {
                return s;
            }
        }
    }
    ""
}

fn extract_spawns_from_entry(
    entry_type: &str,
    entry_id: i64,
    name: &str,
    fallback_zone: &str,
    data: &serde_json::Value,
) -> Vec<(String, CodexAreaPin)> {
    let rank = json_i64(data, &["rank"]);
    let min_level = json_i64(data, &["min_level", "minLevel"]);
    let max_level = json_i64(data, &["max_level", "maxLevel"]);
    let sub_name = json_str(data, &["sub_name", "subName"]).to_string();
    let faction = json_str(data, &["faction"]).to_string();
    let is_vendor = data.get("is_vendor").and_then(|x| x.as_bool()).unwrap_or(false)
        || !sub_name.is_empty() && sub_name.to_ascii_lowercase().contains("vendor");
    let category = if entry_type == "object" {
        "object".to_string()
    } else if rank >= 3 {
        "boss".to_string()
    } else if rank == 2 || rank == 4 {
        "rare".to_string()
    } else if is_vendor {
        "vendor".to_string()
    } else {
        "npc".to_string()
    };

    let mut out = Vec::new();
    if let Some(arr) = data.get("spawns").and_then(|x| x.as_array()) {
        for sp in arr {
            let x = json_f64(sp, &["x"]);
            let y = json_f64(sp, &["y"]);
            let z = {
                let sz = json_str(sp, &["zone_name", "zoneName", "zone"]);
                if !sz.is_empty() {
                    sz.to_string()
                } else {
                    fallback_zone.to_string()
                }
            };
            if z.is_empty() {
                continue;
            }
            if x > 0.0 && y > 0.0 {
                out.push((
                    z,
                    CodexAreaPin {
                        kind: entry_type.to_string(),
                        id: entry_id,
                        name: name.to_string(),
                        sub_name: sub_name.clone(),
                        category: category.clone(),
                        rank,
                        faction: faction.clone(),
                        min_level,
                        max_level,
                        x,
                        y,
                        seen_count: json_i64(sp, &["seen_count", "seenCount", "count"]).max(1),
                    },
                ));
            }
        }
    }

    if out.is_empty() && !fallback_zone.is_empty() {
        let x = json_f64(data, &["x"]);
        let y = json_f64(data, &["y"]);
        if x > 0.0 && y > 0.0 {
            out.push((
                fallback_zone.to_string(),
                CodexAreaPin {
                    kind: entry_type.to_string(),
                    id: entry_id,
                    name: name.to_string(),
                    sub_name,
                    category,
                    rank,
                    faction,
                    min_level,
                    max_level,
                    x,
                    y,
                    seen_count: 1,
                },
            ));
        }
    }
    out
}

/// Fetches a full Zone / Dungeon Codex detail directly from Postgres (`codex_entries` + `codex_edges`).
pub async fn load_area_detail(flavor: &str, area_id: i64) -> Option<CodexAreaDetail> {
    let client = pg::get_client().await?;
    // Lookup the area in requested flavor, falling back to classic_era for shared DB2 AreaTable rows
    let mut area_flavor = flavor.to_string();
    let area_row = match client
        .query_opt(
            "SELECT entry_id, name, data::TEXT
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'area' AND entry_id = $2
             LIMIT 1",
            &[&flavor, &area_id],
        )
        .await
        .ok()?
    {
        Some(r) => r,
        None if flavor == "forever" => {
            area_flavor = "classic_era".to_string();
            client
                .query_opt(
                    "SELECT entry_id, name, data::TEXT
                     FROM codex_entries
                     WHERE flavor = 'classic_era' AND entry_type = 'area' AND entry_id = $1
                     LIMIT 1",
                    &[&area_id],
                )
                .await
                .ok()??
        }
        None => return None,
    };

    let area_name: String = area_row.get(1);
    let data_text: String = area_row.get(2);
    let data: serde_json::Value =
        serde_json::from_str(&data_text).unwrap_or_else(|_| serde_json::json!({}));
    let zone_key = json_str(&data, &["zone_key", "zoneKey"]).to_string();
    let continent_id = json_i64(&data, &["continent_id", "continentId"]);
    let parent_area_id = json_i64(&data, &["parent_area_id", "parentAreaId"]);
    let exploration_level = json_i64(&data, &["exploration_level", "explorationLevel"]);

    let parent_name = if parent_area_id > 0 {
        client
            .query_opt(
                "SELECT name FROM codex_entries
                 WHERE flavor = $1 AND entry_type = 'area' AND entry_id = $2 LIMIT 1",
                &[&area_flavor, &parent_area_id],
            )
            .await
            .ok()
            .flatten()
            .map(|r| r.get::<_, String>(0))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let sub_rows = client
        .query(
            "SELECT entry_id, name, COALESCE((data->>'exploration_level')::BIGINT, 0)
             FROM codex_entries
             WHERE flavor = $1 AND entry_type = 'area'
               AND (data->>'parent_area_id')::BIGINT = $2
             ORDER BY name ASC
             LIMIT 60",
            &[&area_flavor, &area_id],
        )
        .await
        .unwrap_or_default();

    let mut sub_zones = Vec::with_capacity(sub_rows.len());
    let mut zone_names_lower: Vec<String> = vec![area_name.to_ascii_lowercase()];
    for r in sub_rows {
        let sub_name: String = r.get(1);
        let sub_low = sub_name.to_ascii_lowercase();
        if !zone_names_lower.contains(&sub_low) {
            zone_names_lower.push(sub_low);
        }
        sub_zones.push(CodexAreaSubzoneRef {
            id: r.get(0),
            name: sub_name,
            exploration_level: r.get(2),
        });
    }

    // Fetch all NPCs, Objects/Herbs, and Quests located in this zone or any of its sub-zones
    // (matching both zone_name on codex_entries AND explicit codex_edges pointing to ('area', area_id)).
    let entity_rows = client
        .query(
            "SELECT DISTINCT ON (e.entry_type, e.entry_id)
                    e.entry_type, e.entry_id, e.name, e.zone_name, e.data::TEXT
             FROM codex_entries e
             WHERE e.flavor = $1
               AND e.entry_type IN ('npc', 'object', 'quest')
               AND (
                   LOWER(e.zone_name) = ANY($2)
                   OR EXISTS (
                       SELECT 1 FROM codex_edges ed
                       WHERE ed.flavor = e.flavor
                         AND ed.from_type = e.entry_type
                         AND ed.from_id = e.entry_id
                         AND ed.to_type = 'area'
                         AND ed.to_id = $3
                   )
               )
             ORDER BY e.entry_type, e.entry_id
             LIMIT 400",
            &[&flavor, &zone_names_lower, &area_id],
        )
        .await
        .unwrap_or_default();

    let mut npcs = Vec::new();
    let mut objects = Vec::new();
    let mut quests = Vec::new();
    let mut pins = Vec::new();

    for r in entity_rows {
        let etype: String = r.get(0);
        let eid: i64 = r.get(1);
        let ename: String = r.get(2);
        let zname: String = r.get(3);
        let edata_text: String = r.get(4);
        let edata: serde_json::Value =
            serde_json::from_str(&edata_text).unwrap_or_else(|_| serde_json::json!({}));

        let rank = json_i64(&edata, &["rank"]);
        let min_level = json_i64(&edata, &["min_level", "minLevel", "req_level", "reqLevel"]);
        let max_level = json_i64(&edata, &["max_level", "maxLevel", "quest_level", "questLevel"]);
        let sub_name = json_str(&edata, &["sub_name", "subName"]).to_string();
        let faction = json_str(&edata, &["faction"]).to_string();
        let object_type = json_str(&edata, &["object_type", "objectType"]).to_string();
        let x = json_f64(&edata, &["x"]);
        let y = json_f64(&edata, &["y"]);

        if etype == "npc" || etype == "object" {
            for (_pin_zone, pin) in extract_spawns_from_entry(&etype, eid, &ename, &zname, &edata) {
                if pins.len() < 350 {
                    pins.push(pin);
                }
            }
        }

        let item_ref = CodexAreaEntityRef {
            kind: etype.clone(),
            id: eid,
            name: ename,
            sub_name,
            zone_name: zname,
            rank,
            min_level,
            max_level,
            faction,
            object_type,
            x,
            y,
        };
        match etype.as_str() {
            "npc" => npcs.push(item_ref),
            "object" => objects.push(item_ref),
            "quest" => quests.push(item_ref),
            _ => {}
        }
    }

    // Sort bosses & rares first for NPCs, alphabetical within rank
    npcs.sort_by(|a, b| b.rank.cmp(&a.rank).then_with(|| a.name.cmp(&b.name)));
    objects.sort_by(|a, b| a.name.cmp(&b.name));
    quests.sort_by(|a, b| a.max_level.cmp(&b.max_level).then_with(|| a.name.cmp(&b.name)));

    Some(CodexAreaDetail {
        flavor: flavor.to_string(),
        id: area_id,
        name: area_name,
        zone_key,
        continent_id,
        parent_area_id,
        parent_name,
        exploration_level,
        sub_zones,
        pins,
        npcs,
        objects,
        quests,
    })
}

#[derive(Debug, serde::Deserialize)]
pub struct CodexFlavorQuery {
    pub flavor: Option<String>,
}

/// `GET /api/v1/db/area/{area_id}?flavor=forever`
pub async fn get_codex_area_detail(
    axum::extract::Path(area_id): axum::extract::Path<i64>,
    axum::extract::Query(q): axum::extract::Query<CodexFlavorQuery>,
) -> impl axum::response::IntoResponse {
    let flavor = q.flavor.unwrap_or_else(|| "forever".to_string());
    match load_area_detail(&flavor, area_id).await {
        Some(detail) => (
            axum::http::StatusCode::OK,
            [(
                axum::http::header::CACHE_CONTROL,
                "public, max-age=120, stale-while-revalidate=600",
            )],
            axum::Json(serde_json::to_value(detail).unwrap_or_else(|_| serde_json::json!({}))),
        ),
        None => (
            axum::http::StatusCode::NOT_FOUND,
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({ "error": "Area not found" })),
        ),
    }
}

/// `GET /api/v1/db/spawns/{kind}/{id}?flavor=forever`
/// Returns multi-zone spawn pin groups for any Codex entity (`item`, `object`, `npc`)
/// directly from Postgres `codex_entries` + `codex_edges`, with `areaId` links resolved.
pub async fn get_codex_entity_spawns(
    axum::extract::Path((kind, id)): axum::extract::Path<(String, i64)>,
    axum::extract::Query(q): axum::extract::Query<CodexFlavorQuery>,
) -> impl axum::response::IntoResponse {
    let flavor = q.flavor.unwrap_or_else(|| "forever".to_string());
    let clean_kind = kind.trim().to_ascii_lowercase();
    let Some(client) = pg::get_client().await else {
        return (
            axum::http::StatusCode::OK,
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({ "flavor": flavor, "zones": [] })),
        );
    };

    let mut zone_map: std::collections::BTreeMap<String, Vec<CodexAreaPin>> =
        std::collections::BTreeMap::new();

    if clean_kind == "object" || clean_kind == "npc" {
        if let Ok(Some(r)) = client
            .query_opt(
                "SELECT name, zone_name, data::TEXT FROM codex_entries
                 WHERE flavor = $1 AND entry_type = $2 AND entry_id = $3 LIMIT 1",
                &[&flavor, &clean_kind, &id],
            )
            .await
        {
            let name: String = r.get(0);
            let zone_name: String = r.get(1);
            let data_text: String = r.get(2);
            let data: serde_json::Value =
                serde_json::from_str(&data_text).unwrap_or_else(|_| serde_json::json!({}));
            for (z, pin) in extract_spawns_from_entry(&clean_kind, id, &name, &zone_name, &data) {
                zone_map.entry(z).or_default().push(pin);
            }
        }
    } else if clean_kind == "item" {
        // 1) All objects/NPCs linked via codex_edges (contains, drops, sells)
        let linked = client
            .query(
                "SELECT n.entry_type, n.entry_id, n.name, n.zone_name, n.data::TEXT
                 FROM codex_edges e
                 JOIN codex_entries n
                   ON n.flavor = e.flavor AND n.entry_type = e.from_type AND n.entry_id = e.from_id
                 WHERE e.flavor = $1 AND e.to_type = 'item' AND e.to_id = $2
                   AND e.rel IN ('contains', 'drops', 'sells')
                   AND n.entry_type IN ('object', 'npc')
                 LIMIT 120",
                &[&flavor, &id],
            )
            .await
            .unwrap_or_default();
        for r in linked {
            let et: String = r.get(0);
            let eid: i64 = r.get(1);
            let nm: String = r.get(2);
            let zn: String = r.get(3);
            let dt: String = r.get(4);
            let data: serde_json::Value =
                serde_json::from_str(&dt).unwrap_or_else(|_| serde_json::json!({}));
            for (z, pin) in extract_spawns_from_entry(&et, eid, &nm, &zn, &data) {
                zone_map.entry(z).or_default().push(pin);
            }
        }

        // 2) Same-named world objects (e.g., item "Black Lotus" -> herb node "Black Lotus")
        let same_name_objs = client
            .query(
                "SELECT o.entry_id, o.name, o.zone_name, o.data::TEXT
                 FROM codex_entries i
                 JOIN codex_entries o
                   ON o.flavor = i.flavor AND o.entry_type = 'object' AND o.name_lower = i.name_lower
                 WHERE i.flavor = $1 AND i.entry_type = 'item' AND i.entry_id = $2
                 LIMIT 40",
                &[&flavor, &id],
            )
            .await
            .unwrap_or_default();
        for r in same_name_objs {
            let eid: i64 = r.get(0);
            let nm: String = r.get(1);
            let zn: String = r.get(2);
            let dt: String = r.get(3);
            let data: serde_json::Value =
                serde_json::from_str(&dt).unwrap_or_else(|_| serde_json::json!({}));
            for (z, pin) in extract_spawns_from_entry("object", eid, &nm, &zn, &data) {
                zone_map.entry(z).or_default().push(pin);
            }
        }
    }

    // Resolve each zone_name to its Postgres area_id (if present) so UI tabs link to /codex/area/{id}
    let zone_names_low: Vec<String> = zone_map
        .keys()
        .map(|z| z.to_ascii_lowercase())
        .collect();
    let mut area_id_by_name: std::collections::HashMap<String, i64> =
        std::collections::HashMap::new();
    if !zone_names_low.is_empty() {
        let area_flavor = if flavor == "forever" { "classic_era" } else { flavor.as_str() };
        if let Ok(rows) = client
            .query(
                "SELECT name_lower, entry_id FROM codex_entries
                 WHERE flavor IN ($1, $2) AND entry_type = 'area' AND name_lower = ANY($3)
                 ORDER BY CASE WHEN flavor = $1 THEN 0 ELSE 1 END, entry_id ASC",
                &[&flavor, &area_flavor, &zone_names_low],
            )
            .await
        {
            for r in rows {
                let nl: String = r.get(0);
                let aid: i64 = r.get(1);
                area_id_by_name.entry(nl).or_insert(aid);
            }
        }
    }

    let mut zones: Vec<CodexZoneSpawnGroup> = zone_map
        .into_iter()
        .map(|(zone_name, pins)| {
            let area_id = area_id_by_name.get(&zone_name.to_ascii_lowercase()).copied();
            CodexZoneSpawnGroup {
                zone_name,
                area_id,
                pins,
            }
        })
        .collect();
    zones.sort_by(|a, b| b.pins.len().cmp(&a.pins.len()).then_with(|| a.zone_name.cmp(&b.zone_name)));

    (
        axum::http::StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=120, stale-while-revalidate=600",
        )],
        axum::Json(serde_json::json!({
            "flavor": flavor,
            "entityType": clean_kind,
            "entityId": id,
            "zones": zones,
        })),
    )
}
