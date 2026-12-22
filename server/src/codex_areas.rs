//! Focused submodule for DB2 `AreaTable` lookups (`codex_entries` in Postgres).
//!
//! Provides authoritative zone names, parent/subzone breadcrumbs, and exploration
//! levels served directly from the `deadpool-postgres` pool.

use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    Json,
};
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

/// `GET /api/v1/db/areas?flavor=...&q=...&limit=...`
pub async fn list_codex_areas(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<ListAreasQuery>,
) -> impl IntoResponse {
    let flavor = q.flavor.trim().to_ascii_lowercase();
    let search_like = format!("%{}%", q.q.trim().to_ascii_lowercase());
    let has_search = !q.q.trim().is_empty();
    let limit = q.limit.unwrap_or(100).clamp(1, 250) as i64;

    match crate::pg_queries::list_codex_areas(&flavor, has_search, &search_like, limit).await {
        Some(areas) => (
            StatusCode::OK,
            [
                (
                    header::CACHE_CONTROL,
                    "public, max-age=600, stale-while-revalidate=1800",
                ),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "flavor": flavor, "areas": areas })),
        ),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "error": "Database unavailable", "areas": [] })),
        ),
    }
}
