use std::collections::HashSet;
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use tokio_postgres::Client;

use crate::{now_secs, packs_auth, pg, pg_auth, sanitize_part, AppState};

fn strip_battletag_discriminator(raw: &str) -> String {
    crate::util::strip_battletag(raw)
}

pub fn is_guide_reviewer(user: &packs_auth::AuthUser) -> bool {
    let raw = std::env::var("LITEFORGE_ADMIN_BATTLETAGS").unwrap_or_default();
    if raw.trim().is_empty() {
        return false;
    }
    let user_bt = user.battletag.trim().to_lowercase();
    let user_name = strip_battletag_discriminator(&user.battletag).to_lowercase();
    raw.split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .any(|adm| adm == user_bt || adm == user_name)
}

fn slugify_guide_title(title: &str, seed: i64) -> String {
    let mut out = String::with_capacity(title.len() + 8);
    let mut prev_dash = false;
    for ch in title.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let clean = out.trim_matches('-');
    let base = if clean.is_empty() { "guide" } else { clean };
    format!("{base}-{}", (seed & 0xFFFFF))
}

fn normalize_category(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "class" => "class",
        "dungeon" => "dungeon",
        "raid" => "raid",
        "reputation" | "rep" => "reputation",
        "pvp" => "pvp",
        "profession" | "professions" => "profession",
        _ => "general",
    }
}

/// Extract `/codex/(items?|spells?|quests?|npcs?|objects?|areas?)/<id>` and `codex:<kind>:<id>` back-links.
pub fn extract_codex_backlinks(text: &str) -> Vec<(String, i64)> {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for needle in ["/codex/", "codex:"] {
        let mut idx = 0;
        while let Some(pos) = lower[idx..].find(needle) {
            let start = idx + pos + needle.len();
            idx = start;
            let rest = &lower[start..];
            let sep = if needle == "/codex/" { '/' } else { ':' };
            let Some(kind_end) = rest.find(sep) else {
                continue;
            };
            let raw_kind = &rest[..kind_end];
            let kind = match raw_kind {
                "item" | "items" => "item",
                "spell" | "spells" => "spell",
                "quest" | "quests" => "quest",
                "npc" | "npcs" => "npc",
                "object" | "objects" => "object",
                "area" | "areas" => "area",
                _ => continue,
            };
            let num_start = start + kind_end + 1;
            let mut num_end = num_start;
            while num_end < bytes.len() && bytes[num_end].is_ascii_digit() {
                num_end += 1;
            }
            if num_end > num_start {
                if let Ok(entity_id) = lower[num_start..num_end].parse::<i64>() {
                    if entity_id > 0 && seen.insert((kind.to_string(), entity_id)) {
                        out.push((kind.to_string(), entity_id));
                    }
                }
            }
        }
    }
    out
}

async fn replace_guide_backlinks(client: &Client, guide_id: i64, summary: &str, body_md: &str) {
    let combined = format!("{summary}\n{body_md}");
    let links = extract_codex_backlinks(&combined);
    crate::db::guides_repo::replace_backlinks(client, guide_id, &links).await;
}

fn can_view_guide_pure(
    viewer: Option<&packs_auth::AuthUser>,
    author_user_id: i64,
    visibility: &str,
    review_status: &str,
    is_guild_member: bool,
) -> bool {
    if visibility == "public" && review_status == "approved" {
        return true;
    }
    let Some(u) = viewer else {
        return false;
    };
    if u.id == author_user_id || is_guide_reviewer(u) {
        return true;
    }
    if visibility == "guild" {
        return is_guild_member;
    }
    false
}

async fn can_view_guide(
    client: &Client,
    viewer: Option<&packs_auth::AuthUser>,
    author_user_id: i64,
    visibility: &str,
    guild_id: Option<i64>,
    review_status: &str,
) -> bool {
    if can_view_guide_pure(viewer, author_user_id, visibility, review_status, false) {
        return true;
    }
    if visibility == "guild" {
        if let (Some(u), Some(gid)) = (viewer, guild_id) {
            return crate::db::guides_repo::is_guild_member(client, gid, u.id).await;
        }
    }
    false
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityGuideSummary {
    pub slug: String,
    pub flavor: String,
    pub author_name: String,
    pub title: String,
    pub category: String,
    pub class_tag: String,
    pub summary: String,
    pub visibility: String,
    pub guild_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_name: Option<String>,
    pub review_status: String,
    pub review_note: String,
    pub is_author: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityGuideDetail {
    #[serde(flatten)]
    pub summary_info: CommunityGuideSummary,
    pub body_md: String,
}

#[derive(Debug, Deserialize)]
pub struct ListGuidesQuery {
    #[serde(default)]
    pub flavor: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub scope: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertGuideRequest {
    #[serde(default)]
    pub flavor: String,
    pub title: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub class_tag: String,
    #[serde(default)]
    pub summary: String,
    pub body_md: String,
    #[serde(default)]
    pub visibility: Option<String>,
    #[serde(default)]
    pub guild_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ReviewGuideRequest {
    pub action: String, // "approve" | "reject"
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct GuidesForEntityQuery {
    #[serde(default)]
    pub flavor: String,
    pub kind: String,
    pub id: i64,
}

pub async fn list_guides(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<ListGuidesQuery>,
) -> impl IntoResponse {
    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };
    let category = q.category.trim().to_lowercase();
    let search = q.q.trim().to_lowercase();
    let scope = q.scope.trim().to_lowercase();

    let viewer = pg_auth::authenticate_headers_pg(&headers).await;
    let viewer_id = viewer.as_ref().map(|u| u.id);
    let viewer_is_reviewer = viewer.as_ref().map(is_guide_reviewer).unwrap_or(false);

    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let my_guilds: HashSet<i64> = match viewer_id {
        Some(uid) => crate::db::guides_repo::user_guild_ids(&client, uid).await,
        None => HashSet::new(),
    };

    let rows = match client
        .query(
            "SELECT g.slug, g.flavor, g.author_user_id, g.author_name, g.title, g.category,
                    g.class_tag, g.summary, g.visibility, g.guild_id, gu.name,
                    g.review_status, g.review_note, g.created_at, g.updated_at
             FROM community_guides g
             LEFT JOIN guilds gu ON gu.id = g.guild_id
             WHERE g.flavor = $1
             ORDER BY g.updated_at DESC
             LIMIT 200",
            &[&flavor],
        )
        .await
    {
        Ok(r) => r,
        Err(_) => {
            return (StatusCode::OK, Json(serde_json::json!({ "guides": [] }))).into_response();
        }
    };

    let mut guides = Vec::new();
    for r in rows {
        let slug: String = r.get(0);
        let fl: String = r.get(1);
        let author_uid: i64 = r.get(2);
        let author_name: String = r.get(3);
        let title: String = r.get(4);
        let cat: String = r.get(5);
        let class_tag: String = r.get(6);
        let summary: String = r.get(7);
        let vis: String = r.get(8);
        let gid: Option<i64> = r.get(9);
        let guild_name: Option<String> = r.get(10);
        let rev_status: String = r.get(11);
        let rev_note: String = r.get(12);
        let created_at: i64 = r.get(13);
        let updated_at: i64 = r.get(14);

        let is_author = viewer_id == Some(author_uid);
        let visible = if vis == "public" && rev_status == "approved" {
            true
        } else if is_author || viewer_is_reviewer {
            true
        } else if vis == "guild" {
            gid.map(|id| my_guilds.contains(&id)).unwrap_or(false)
        } else {
            false
        };
        if !visible {
            continue;
        }
        if scope == "mine" && !is_author {
            continue;
        }
        if scope == "guild" && vis != "guild" {
            continue;
        }
        if !category.is_empty() && category != "all" && cat != category {
            continue;
        }
        if !search.is_empty() {
            let hay = format!("{title} {summary} {author_name} {class_tag}").to_lowercase();
            if !hay.contains(&search) {
                continue;
            }
        }

        guides.push(CommunityGuideSummary {
            slug,
            flavor: fl,
            author_name,
            title,
            category: cat,
            class_tag,
            summary,
            visibility: vis,
            guild_id: gid,
            guild_name,
            review_status: rev_status,
            review_note: rev_note,
            is_author,
            created_at,
            updated_at,
        });
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "flavor": flavor,
            "isReviewer": viewer_is_reviewer,
            "guides": guides,
        })),
    )
        .into_response()
}

pub async fn get_guide(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let viewer = pg_auth::authenticate_headers_pg(&headers).await;
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let clean_slug = slug.trim();
    let row = client
        .query_opt(
            "SELECT g.slug, g.flavor, g.author_user_id, g.author_name, g.title, g.category,
                    g.class_tag, g.summary, g.body_md, g.visibility, g.guild_id, gu.name,
                    g.review_status, g.review_note, g.created_at, g.updated_at
             FROM community_guides g
             LEFT JOIN guilds gu ON gu.id = g.guild_id
             WHERE g.slug = $1",
            &[&clean_slug],
        )
        .await
        .ok()
        .flatten();

    let Some(r) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guide not found." })),
        )
            .into_response();
    };

    let slug: String = r.get(0);
    let flavor: String = r.get(1);
    let author_uid: i64 = r.get(2);
    let author_name: String = r.get(3);
    let title: String = r.get(4);
    let category: String = r.get(5);
    let class_tag: String = r.get(6);
    let summary: String = r.get(7);
    let body_md: String = r.get(8);
    let visibility: String = r.get(9);
    let guild_id: Option<i64> = r.get(10);
    let guild_name: Option<String> = r.get(11);
    let review_status: String = r.get(12);
    let review_note: String = r.get(13);
    let created_at: i64 = r.get(14);
    let updated_at: i64 = r.get(15);

    if !can_view_guide(
        &client,
        viewer.as_ref(),
        author_uid,
        &visibility,
        guild_id,
        &review_status,
    )
    .await
    {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "You do not have access to this guide." })),
        )
            .into_response();
    }

    let detail = CommunityGuideDetail {
        summary_info: CommunityGuideSummary {
            slug,
            flavor,
            author_name,
            title,
            category,
            class_tag,
            summary,
            visibility,
            guild_id,
            guild_name,
            review_status,
            review_note,
            is_author: viewer.as_ref().map(|u| u.id == author_uid).unwrap_or(false),
            created_at,
            updated_at,
        },
        body_md,
    };

    (StatusCode::OK, Json(detail)).into_response()
}

pub async fn create_guide(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<UpsertGuideRequest>,
) -> impl IntoResponse {
    let title = req.title.trim();
    let body = req.body_md.trim();
    if title.is_empty() || title.len() > 120 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Title must be between 1 and 120 characters." })),
        )
            .into_response();
    }
    if body.is_empty() || body.len() > 60_000 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Guide body must be between 1 and 60,000 characters." })),
        )
            .into_response();
    }

    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to create a guide." })),
        )
            .into_response();
    };

    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let flavor = if req.flavor.trim().is_empty() {
        "forever".to_string()
    } else {
        sanitize_part(&req.flavor, 24)
    };
    let visibility = packs_auth::normalize_visibility(req.visibility.as_deref());
    let guild_id = if visibility == "guild" {
        let Some(gid) = req.guild_id else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Select a guild for a guild-scoped guide." })),
            )
                .into_response();
        };
        if !crate::db::guides_repo::is_guild_member(&client, gid, user.id).await {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "You are not a member of that guild." })),
            )
                .into_response();
        }
        Some(gid)
    } else {
        None
    };

    // Public guides ALWAYS require review before going live; private/guild are live immediately.
    let review_status = if visibility == "public" {
        if is_guide_reviewer(&user) {
            "approved"
        } else {
            "pending"
        }
    } else {
        "not_required"
    };

    let now = now_secs() as i64;
    let slug = slugify_guide_title(title, now ^ (user.id.wrapping_mul(31)));
    let author_name = strip_battletag_discriminator(&user.battletag);
    let category = normalize_category(&req.category);
    let class_tag = req.class_tag.trim().chars().take(32).collect::<String>();
    let summary = req.summary.trim().chars().take(280).collect::<String>();

    let row = match client
        .query_one(
            "INSERT INTO community_guides (
                slug, flavor, author_user_id, author_name, title, category, class_tag,
                summary, body_md, visibility, guild_id, review_status, review_note,
                created_at, updated_at
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, '', $13, $13)
             RETURNING id",
            &[
                &slug,
                &flavor,
                &user.id,
                &author_name,
                &title,
                &category,
                &class_tag,
                &summary,
                &body,
                &visibility,
                &guild_id,
                &review_status,
                &now,
            ],
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": pg::fmt_pg_err(&e) })),
            )
                .into_response();
        }
    };
    let guide_id: i64 = row.get(0);
    replace_guide_backlinks(&client, guide_id, &summary, body).await;

    (
        StatusCode::CREATED,
        Json(serde_json::json!({
            "ok": true,
            "slug": slug,
            "visibility": visibility,
            "reviewStatus": review_status,
        })),
    )
        .into_response()
}

pub async fn update_guide(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(req): Json<UpsertGuideRequest>,
) -> impl IntoResponse {
    let title = req.title.trim();
    let body = req.body_md.trim();
    if title.is_empty() || title.len() > 120 || body.is_empty() || body.len() > 60_000 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid guide title or body length." })),
        )
            .into_response();
    }

    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net required." })),
        )
            .into_response();
    };

    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let existing = crate::db::guides_repo::find_id_and_author_by_slug(&client, slug.trim())
        .await
        .ok()
        .flatten();

    let Some((guide_id, author_uid)) = existing else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guide not found." })),
        )
            .into_response();
    };

    if author_uid != user.id && !is_guide_reviewer(&user) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the author can edit this guide." })),
        )
            .into_response();
    }

    let visibility = packs_auth::normalize_visibility(req.visibility.as_deref());
    let guild_id = if visibility == "guild" {
        let Some(gid) = req.guild_id else {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Select a guild for a guild-scoped guide." })),
            )
                .into_response();
        };
        if !crate::db::guides_repo::is_guild_member(&client, gid, user.id).await {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "error": "You are not a member of that guild." })),
            )
                .into_response();
        }
        Some(gid)
    } else {
        None
    };

    let review_status = if visibility == "public" {
        if is_guide_reviewer(&user) {
            "approved"
        } else {
            "pending"
        }
    } else {
        "not_required"
    };

    let now = now_secs() as i64;
    let category = normalize_category(&req.category);
    let class_tag = req.class_tag.trim().chars().take(32).collect::<String>();
    let summary = req.summary.trim().chars().take(280).collect::<String>();

    let _ = crate::db::guides_repo::update_guide(
        &client,
        &crate::db::guides_repo::UpdateGuideFields {
            guide_id,
            title,
            category,
            class_tag: &class_tag,
            summary: &summary,
            body_md: body,
            visibility,
            guild_id,
            review_status,
            now,
        },
    )
    .await;
    replace_guide_backlinks(&client, guide_id, &summary, body).await;

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "slug": slug,
            "visibility": visibility,
            "reviewStatus": review_status,
        })),
    )
        .into_response()
}

pub async fn delete_guide(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let existing = crate::db::guides_repo::find_id_and_author_by_slug(&client, slug.trim())
        .await
        .ok()
        .flatten();
    let Some((guide_id, author_uid)) = existing else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guide not found." })),
        )
            .into_response();
    };
    if author_uid != user.id && !is_guide_reviewer(&user) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Only the author can delete this guide." })),
        )
            .into_response();
    }
    let _ = crate::db::guides_repo::delete_guide_and_backlinks(&client, guide_id).await;
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn list_pending_guides(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !is_guide_reviewer(&user) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Reviewer access required." })),
        )
            .into_response();
    }

    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let guides: Vec<CommunityGuideSummary> = client
        .query(
            "SELECT slug, flavor, author_name, title, category, class_tag,
                    summary, visibility, guild_id, review_status, review_note,
                    created_at, updated_at
             FROM community_guides
             WHERE visibility = 'public' AND review_status = 'pending'
             ORDER BY updated_at ASC
             LIMIT 100",
            &[],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| CommunityGuideSummary {
                    slug: r.get(0),
                    flavor: r.get(1),
                    author_name: r.get(2),
                    title: r.get(3),
                    category: r.get(4),
                    class_tag: r.get(5),
                    summary: r.get(6),
                    visibility: r.get(7),
                    guild_id: r.get(8),
                    guild_name: None,
                    review_status: r.get(9),
                    review_note: r.get(10),
                    is_author: false,
                    created_at: r.get(11),
                    updated_at: r.get(12),
                })
                .collect()
        })
        .unwrap_or_default();

    (StatusCode::OK, Json(serde_json::json!({ "guides": guides }))).into_response()
}

pub async fn review_guide(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(req): Json<ReviewGuideRequest>,
) -> impl IntoResponse {
    let Some(user) = pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    if !is_guide_reviewer(&user) {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Reviewer access required." })),
        )
            .into_response();
    }

    let next_status = match req.action.trim().to_lowercase().as_str() {
        "approve" | "approved" => "approved",
        "reject" | "rejected" => "rejected",
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Action must be 'approve' or 'reject'." })),
            )
                .into_response();
        }
    };

    let client = match pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };

    let note = req.note.trim().chars().take(400).collect::<String>();
    let now = now_secs() as i64;
    let clean_slug = slug.trim();
    let changed = client
        .execute(
            "UPDATE community_guides
             SET review_status = $1, review_note = $2, updated_at = $3
             WHERE slug = $4",
            &[&next_status, &note, &now, &clean_slug],
        )
        .await
        .unwrap_or(0);
    if changed == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Guide not found." })),
        )
            .into_response();
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({ "ok": true, "slug": slug, "reviewStatus": next_status })),
    )
        .into_response()
}

pub async fn guides_for_entity(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<GuidesForEntityQuery>,
) -> impl IntoResponse {
    let kind = q.kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "item" | "spell" | "quest" | "npc" | "object") || q.id <= 0 {
        return (StatusCode::OK, Json(serde_json::json!({ "guides": [] }))).into_response();
    }
    let flavor = if q.flavor.trim().is_empty() || q.flavor == "all" {
        "forever".to_string()
    } else {
        sanitize_part(&q.flavor, 24)
    };

    let viewer = pg_auth::authenticate_headers_pg(&headers).await;
    let viewer_id = viewer.as_ref().map(|u| u.id);
    let is_rev = viewer.as_ref().map(is_guide_reviewer).unwrap_or(false);

    let Some(client) = pg::get_client().await else {
        return (StatusCode::OK, Json(serde_json::json!({ "guides": [] }))).into_response();
    };

    let my_guilds: HashSet<i64> = match viewer_id {
        Some(uid) => crate::db::guides_repo::user_guild_ids(&client, uid).await,
        None => HashSet::new(),
    };

    let rows = client
        .query(
            "SELECT g.slug, g.flavor, g.author_user_id, g.author_name, g.title,
                    g.category, g.class_tag, g.summary, g.visibility, g.guild_id,
                    gu.name, g.review_status, g.review_note, g.created_at, g.updated_at
             FROM community_guide_backlinks b
             JOIN community_guides g ON g.id = b.guide_id
             LEFT JOIN guilds gu ON gu.id = g.guild_id
             WHERE g.flavor = $1 AND b.kind = $2 AND b.entity_id = $3
             ORDER BY g.updated_at DESC
             LIMIT 20",
            &[&flavor, &kind, &q.id],
        )
        .await
        .unwrap_or_default();

    let mut guides = Vec::new();
    for r in rows {
        let slug: String = r.get(0);
        let fl: String = r.get(1);
        let author_uid: i64 = r.get(2);
        let author_name: String = r.get(3);
        let title: String = r.get(4);
        let cat: String = r.get(5);
        let class_tag: String = r.get(6);
        let summary: String = r.get(7);
        let vis: String = r.get(8);
        let gid: Option<i64> = r.get(9);
        let guild_name: Option<String> = r.get(10);
        let rev_status: String = r.get(11);
        let rev_note: String = r.get(12);
        let created_at: i64 = r.get(13);
        let updated_at: i64 = r.get(14);

        let is_author = viewer_id == Some(author_uid);
        let visible = (vis == "public" && rev_status == "approved")
            || is_author
            || is_rev
            || (vis == "guild" && gid.map(|id| my_guilds.contains(&id)).unwrap_or(false));
        if !visible {
            continue;
        }
        guides.push(CommunityGuideSummary {
            slug,
            flavor: fl,
            author_name,
            title,
            category: cat,
            class_tag,
            summary,
            visibility: vis,
            guild_id: gid,
            guild_name,
            review_status: rev_status,
            review_note: rev_note,
            is_author,
            created_at,
            updated_at,
        });
    }

    (StatusCode::OK, Json(serde_json::json!({ "guides": guides }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_codex_backlinks_from_guide_markdown() {
        let md = "Farm [Blackwood Blade](/forever/codex/item/12345) from codex:npc:999, then turn in https://lite-forge.app/forever/codex/quest/42!";
        let refs = extract_codex_backlinks(md);
        assert!(refs.contains(&("item".to_string(), 12345)));
        assert!(refs.contains(&("npc".to_string(), 999)));
        assert!(refs.contains(&("quest".to_string(), 42)));
        assert_eq!(refs.len(), 3);
    }

    #[test]
    fn enforces_review_and_guild_visibility_rules() {
        let author = packs_auth::AuthUser {
            id: 10,
            bnet_sub: "10".into(),
            battletag: "Author#1111".into(),
            created_at: 0,
            has_wow_profile_scope: false,
        };
        let stranger = packs_auth::AuthUser {
            id: 20,
            bnet_sub: "20".into(),
            battletag: "Stranger#2222".into(),
            created_at: 0,
            has_wow_profile_scope: false,
        };

        // Pending public guide is invisible to strangers, visible to author
        assert!(!can_view_guide_pure(Some(&stranger), 10, "public", "pending", false));
        assert!(!can_view_guide_pure(None, 10, "public", "pending", false));
        assert!(can_view_guide_pure(Some(&author), 10, "public", "pending", false));

        // Approved public guide is visible to everyone
        assert!(can_view_guide_pure(None, 10, "public", "approved", false));
        assert!(can_view_guide_pure(Some(&stranger), 10, "public", "approved", false));

        // Private guide is author-only
        assert!(!can_view_guide_pure(Some(&stranger), 10, "private", "not_required", false));
        assert!(can_view_guide_pure(Some(&author), 10, "private", "not_required", false));

        // Guild guide requires membership
        assert!(!can_view_guide_pure(Some(&stranger), 10, "guild", "not_required", false));
        assert!(can_view_guide_pure(Some(&stranger), 10, "guild", "not_required", true));
    }
}
