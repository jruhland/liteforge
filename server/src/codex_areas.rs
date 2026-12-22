//! Focused submodule for DB2 `AreaTable` lookups (`codex_areas` in `codex.db`).
//!
//! Provides authoritative zone names, parent/subzone breadcrumbs, and exploration
//! levels populated automatically by `wago_sync`.

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAreaRow {
    pub area_id: i64,
    pub zone_key: String,
    pub name: String,
    pub continent_id: i64,
    pub parent_area_id: i64,
    pub parent_name: String,
    pub exploration_level: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListAreasQuery {
    #[serde(default = "default_flavor")]
    pub flavor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_flavor() -> String {
    "classic_era".to_string()
}

/// Resolves a zone/subzone display name (and optional parent zone name) from `codex_areas`.
#[allow(dead_code)]
pub fn lookup_area_breadcrumb(
    conn: &Connection,
    flavor: &str,
    zone_name: &str,
) -> Option<(String, Option<String>, i64)> {
    let trimmed = zone_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let key = trimmed.to_ascii_lowercase();
    let row: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT name, parent_area_id, exploration_level
             FROM codex_areas
             WHERE flavor = ?1 AND (LOWER(name) = ?2 OR zone_key = ?2)
             ORDER BY parent_area_id ASC
             LIMIT 1",
            params![flavor, key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();
    let (name, parent_id, exp_level) = row?;
    let parent_name = if parent_id > 0 {
        conn.query_row(
            "SELECT name FROM codex_areas WHERE flavor = ?1 AND area_id = ?2 LIMIT 1",
            params![flavor, parent_id],
            |r| r.get::<_, String>(0),
        )
        .optional()
        .ok()
        .flatten()
    } else {
        None
    };
    Some((name, parent_name, exp_level))
}

/// `GET /api/v1/db/areas?flavor=...&q=...&limit=...`
pub async fn list_codex_areas(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ListAreasQuery>,
) -> impl IntoResponse {
    let flavor = q.flavor.trim().to_ascii_lowercase();
    let search_like = format!("%{}%", q.q.trim().to_ascii_lowercase());
    let has_search = if q.q.trim().is_empty() { 0i64 } else { 1i64 };
    let limit = q.limit.unwrap_or(100).clamp(1, 250) as i64;

    if let Some(areas) = crate::pg_queries::list_codex_areas(
        &flavor,
        has_search == 1,
        &search_like,
        limit,
    )
    .await
    {
        return (
            StatusCode::OK,
            [
                (header::CACHE_CONTROL, "public, max-age=600, stale-while-revalidate=1800"),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "flavor": flavor, "areas": areas })),
        );
    }

    let st = Arc::clone(&state);
    let fl = flavor.clone();
    let areas: Vec<CodexAreaRow> = tokio::task::spawn_blocking(move || {
        st.codex_readers.with_conn_blocking(&st.codex_db, |conn| {
            let mut out = Vec::new();
            if let Ok(mut stmt) = conn.prepare_cached(
                "SELECT a.area_id, a.zone_key, a.name, a.continent_id, a.parent_area_id,
                        COALESCE(p.name, ''), a.exploration_level
                 FROM codex_areas a
                 LEFT JOIN codex_areas p
                   ON p.flavor = a.flavor AND p.area_id = a.parent_area_id
                 WHERE a.flavor = ?1
                   AND (?2 = 0 OR LOWER(a.name) LIKE ?3 OR a.zone_key LIKE ?3)
                 ORDER BY a.parent_area_id ASC, a.exploration_level ASC, a.name ASC
                 LIMIT ?4",
            ) {
                if let Ok(rows) = stmt.query_map(params![fl, has_search, search_like, limit], |r| {
                    Ok(CodexAreaRow {
                        area_id: r.get(0)?,
                        zone_key: r.get(1)?,
                        name: r.get(2)?,
                        continent_id: r.get(3)?,
                        parent_area_id: r.get(4)?,
                        parent_name: r.get(5)?,
                        exploration_level: r.get(6)?,
                    })
                }) {
                    out = rows.flatten().collect();
                }
            }
            out
        })
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        [
            (
                header::CACHE_CONTROL,
                "public, max-age=300, stale-while-revalidate=600",
            ),
            (header::HeaderName::from_static("x-liteforge-db"), "sqlite"),
        ],
        Json(serde_json::json!({
            "flavor": flavor,
            "areas": areas,
        })),
    )
}
