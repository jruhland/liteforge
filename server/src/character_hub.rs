use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::db::character_hub_repo;
use crate::{now_secs, AppState};

#[derive(Debug, Deserialize)]
pub struct CharHubQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub format: String,
}

#[derive(Debug, Deserialize)]
pub struct ListStringsQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default, rename = "class")]
    pub class_name: String,
    #[serde(default)]
    pub kind: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateUiStringRequest {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub class_name: String,
    #[serde(default)]
    pub spec_name: String,
    #[serde(default)]
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub version: String,
    pub body_text: String,
    #[serde(default)]
    pub visibility: String,
    pub group_id: Option<i64>,
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn strip_bt(raw: &str) -> String {
    raw.split('#').next().unwrap_or(raw).trim().to_string()
}

pub fn format_loot_awards_csv(awards: &[character_hub_repo::CharacterLootAwardRow]) -> String {
    let mut out = String::from("item_id,item_name,boss_name,note,awarded_by,awarded_at\n");
    for a in awards {
        out.push_str(&format!(
            "{},{},{},{},{},{}\n",
            a.item_id,
            csv_escape(&a.item_name),
            csv_escape(&a.boss_name),
            csv_escape(&a.note),
            csv_escape(&a.awarded_by),
            a.awarded_at
        ));
    }
    out
}

/// Idea 1: Per-boss best parse %, kills, fastest kill, and PB report/replay link.
pub async fn get_character_parses(
    State(_state): State<Arc<AppState>>,
    AxumPath((_realm, raw_name)): AxumPath<(String, String)>,
    Query(q): Query<CharHubQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        crate::game_scope::normalize_flavor(&q.flavor).to_string()
    };
    let char_name = raw_name.replace('-', " ");
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let parses = character_hub_repo::load_character_boss_parses(&client, &flavor, &char_name).await;
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "flavor": flavor,
            "character": char_name,
            "parses": parses,
        })),
    )
        .into_response()
}

/// Idea 2: Character received loot history + active Soft Reserves (JSON or CSV export).
pub async fn get_character_loot_and_reserves(
    State(_state): State<Arc<AppState>>,
    AxumPath((_realm, raw_name)): AxumPath<(String, String)>,
    Query(q): Query<CharHubQuery>,
) -> Response {
    let char_name = raw_name.replace('-', " ");
    let now = now_secs() as i64;
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let awards = character_hub_repo::load_character_loot_awards(&client, &char_name).await;
    let active_reserves =
        character_hub_repo::load_character_active_reserves(&client, &char_name, now - 3600).await;
    if q.format.trim().eq_ignore_ascii_case("csv") {
        let csv = format_loot_awards_csv(&awards);
        let safe_name: String = char_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        return (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{}-loot-history.csv\"", safe_name),
                ),
            ],
            csv,
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "character": char_name,
            "awards": awards,
            "activeReserves": active_reserves,
        })),
    )
        .into_response()
}

/// Idea 3: Class/Spec UI, Macro, WeakAura, Plater, ElvUI, and MRT string hub.
pub async fn list_ui_strings(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListStringsQuery>,
) -> impl IntoResponse {
    let viewer = crate::pg_auth::authenticate_headers_pg(&headers)
        .await
        .map(|u| u.id);
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let strings = character_hub_repo::list_ui_strings(
        &client,
        &q.flavor,
        &q.class_name,
        &q.kind,
        viewer,
    )
    .await;
    (StatusCode::OK, Json(serde_json::json!({ "strings": strings }))).into_response()
}

pub async fn create_ui_string(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateUiStringRequest>,
) -> impl IntoResponse {
    let title: String = req.title.trim().chars().take(100).collect();
    let body_text: String = req.body_text.trim().chars().take(16_000).collect();
    if title.len() < 3 || body_text.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Title (3+ chars) and string body are required." })),
        )
            .into_response();
    }
    let flavor = if req.flavor.trim().is_empty() {
        "forever"
    } else {
        crate::game_scope::normalize_flavor(&req.flavor)
    };
    let kind = match req.kind.trim().to_ascii_lowercase().as_str() {
        "weakaura" | "wa" => "weakaura",
        "plater" => "plater",
        "elvui" => "elvui",
        "mrt" | "note" => "mrt",
        _ => "macro",
    };
    let visibility = match req.visibility.trim().to_ascii_lowercase().as_str() {
        "guild" | "group" | "invite_only" | "private" => "invite_only",
        "paid" => "paid",
        _ => "public",
    };
    let version: String = if req.version.trim().is_empty() {
        "1.0.0".to_string()
    } else {
        req.version.trim().chars().take(24).collect()
    };
    let class_name: String = req.class_name.trim().chars().take(32).collect();
    let spec_name: String = req.spec_name.trim().chars().take(32).collect();
    let now = now_secs() as i64;

    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net required." })),
        )
            .into_response();
    };
    if visibility != "public" {
        let Some(gid) = req.group_id else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Select a Group for non-public strings." })),
            )
                .into_response();
        };
        if crate::pg_auth::guild_member_role_pg(gid, user.id)
            .await
            .is_none()
        {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "You must belong to that Group to publish to it." })),
            )
                .into_response();
        }
    }
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(e) => return e.into_response(),
    };
    let author_name = strip_bt(&user.battletag);
    match character_hub_repo::insert_ui_string(
        &client,
        &character_hub_repo::NewUiString {
            author_user_id: user.id,
            author_name: &author_name,
            flavor,
            class_name: &class_name,
            spec_name: &spec_name,
            kind,
            title: &title,
            version: &version,
            body_text: &body_text,
            visibility,
            group_id: if visibility == "public" {
                None
            } else {
                req.group_id
            },
            now,
        },
    )
    .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "ok": true, "id": id })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("Failed saving string: {e}") })),
        )
            .into_response(),
    }
}

pub async fn record_ui_string_copy(
    State(_state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<i64>,
) -> impl IntoResponse {
    if let Some(client) = crate::pg::get_client().await {
        let _ = character_hub_repo::increment_ui_string_downloads(&client, id).await;
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_loot_awards_csv_safely() {
        let rows = vec![character_hub_repo::CharacterLootAwardRow {
            id: 1,
            item_id: 19019,
            item_name: r#"Thunderfury, "Blessed" Blade"#.into(),
            boss_name: "Garr".into(),
            note: "[BIS] Main tank".into(),
            awarded_by: "Leader".into(),
            awarded_at: 1765000000,
        }];
        let csv = format_loot_awards_csv(&rows);
        assert!(csv.contains(
            r#"19019,"Thunderfury, ""Blessed"" Blade",Garr,[BIS] Main tank,Leader,1765000000"#
        ));
    }
}
