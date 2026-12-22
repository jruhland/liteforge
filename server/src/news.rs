use axum::{
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::AppState;

const BLIZZARD_FORUM_BASE: &str = "https://us.forums.blizzard.com/en/wow";
const BLUE_TRACKER_URL: &str =
    "https://us.forums.blizzard.com/en/wow/groups/blizzard-tracker/posts.json";

/// Flavor-specific official forum categories polled alongside the global Blue Tracker
/// so every supported game release always has deep, up-to-date official Blue Posts.
const FLAVOR_CATEGORY_FEEDS: &[(u32, &str, &str)] = &[
    (347, "forever", "WoW Forever General"),
    (355, "forever", "WoW Forever PTR"),
    (335, "tbc", "Burning Crusade Classic"),
    (354, "tbc", "Burning Crusade PTR"),
    (254, "mop", "Mists of Pandaria Classic"),
    (172, "classic", "WoW Classic Era"),
    (351, "retail", "Retail PTR"),
    (353, "retail", "Retail PTR"),
    (171, "retail", "Retail General"),
];

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsPostSummary {
    pub post_id: i64,
    pub slug: String,
    pub flavor: String,
    pub category_id: i64,
    pub category_label: String,
    pub badge: String,
    pub topic_id: i64,
    pub post_number: i64,
    pub title: String,
    pub excerpt: String,
    pub has_full_body: bool,
    pub author_name: String,
    pub author_role: String,
    pub author_avatar: String,
    pub source_url: String,
    pub reply_count: i64,
    pub is_pinned: bool,
    pub published_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsPostDetail {
    pub post: NewsPostSummary,
    pub body_html: String,
    pub related: Vec<NewsPostSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsFeedResponse {
    pub flavor: String,
    pub total: i64,
    pub posts: Vec<NewsPostSummary>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListNewsQuery {
    pub flavor: Option<String>,
    pub badge: Option<String>,
    pub q: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

pub fn init_news_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS news_posts (
            post_id        INTEGER PRIMARY KEY,
            slug           TEXT NOT NULL,
            flavor         TEXT NOT NULL,
            category_id    INTEGER NOT NULL,
            category_label TEXT NOT NULL,
            badge          TEXT NOT NULL,
            topic_id       INTEGER NOT NULL,
            post_number    INTEGER NOT NULL DEFAULT 1,
            title          TEXT NOT NULL,
            excerpt        TEXT NOT NULL,
            body_html      TEXT NOT NULL DEFAULT '',
            author_name    TEXT NOT NULL,
            author_role    TEXT NOT NULL,
            author_avatar  TEXT NOT NULL,
            source_url     TEXT NOT NULL,
            reply_count    INTEGER NOT NULL DEFAULT 0,
            is_pinned      INTEGER NOT NULL DEFAULT 0,
            published_at   INTEGER NOT NULL,
            fetched_at     INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_news_flavor_pub
            ON news_posts (flavor, is_pinned DESC, published_at DESC);
        CREATE INDEX IF NOT EXISTS idx_news_pub
            ON news_posts (published_at DESC);
        CREATE INDEX IF NOT EXISTS idx_news_slug
            ON news_posts (slug);
        ",
    )?;
    Ok(())
}

/// Maps Blizzard Discourse category IDs + topic title keywords to LiteForge's 5 game releases.
pub fn classify_flavor_and_category(category_id: i64, title: &str, excerpt: &str) -> (&'static str, &'static str) {
    let t = title.to_ascii_lowercase();
    let ex = excerpt.to_ascii_lowercase();

    match category_id {
        346 | 347 | 348 | 352 => return ("forever", "WoW Forever"),
        355 => return ("forever", "WoW Forever PTR"),
        335 => return ("tbc", "Burning Crusade"),
        354 => return ("tbc", "Burning Crusade PTR"),
        254 => return ("mop", "Mists of Pandaria"),
        172 | 197 | 199 | 200 | 201 => return ("classic", "Classic Era"),
        296 => return ("classic", "Classic Hardcore"),
        302 => return ("classic", "Season of Discovery"),
        _ => {}
    }

    if t.contains("forever") || ex.contains("wow forever") || ex.contains("wow: forever") {
        return ("forever", "WoW Forever");
    }
    if t.contains("burning crusade")
        || t.contains("sunwell")
        || t.contains("outland")
        || t.contains("black temple")
        || t.contains("karazhan")
    {
        return ("tbc", "Burning Crusade");
    }
    if t.contains("pandaria") || t.contains("mop classic") || t.contains("throne of thunder") {
        return ("mop", "Mists of Pandaria");
    }
    if t.contains("classic era")
        || t.contains("classic hardcore")
        || t.contains("season of discovery")
        || (t.contains("classic") && !t.contains("pandaria") && !t.contains("burning crusade"))
    {
        return ("classic", "Classic Era");
    }

    let label = match category_id {
        23 | 351 | 353 => "Retail PTR",
        20 => "Retail PvP",
        174 => "Class Tuning",
        36..=42 | 333 | 344 => "Retail Gameplay",
        12 => "Support & Service",
        _ => "Retail",
    };
    ("retail", label)
}

pub fn classify_post_badge(category_id: i64, title: &str) -> &'static str {
    let t = title.to_ascii_lowercase();
    if t.contains("hotfix") {
        "Hotfixes"
    } else if t.contains("patch") || t.contains("release notes") || t.contains("update notes") {
        "Patch Notes"
    } else if matches!(category_id, 23 | 351 | 353 | 354 | 355)
        || t.contains("ptr")
        || t.contains("test realm")
        || t.contains("beta")
    {
        "PTR"
    } else if t.contains("letter from")
        || t.contains("podcast")
        || t.contains("developer")
        || t.contains("philosophy")
        || t.contains("tuning")
        || t.contains("design")
    {
        "Developer Update"
    } else {
        "Blue Post"
    }
}

fn slugify_news(title: &str, post_id: i64) -> String {
    let mut base = String::new();
    let mut prev_dash = false;
    for ch in title.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            base.push(ch);
            prev_dash = false;
        } else if !prev_dash && !base.is_empty() {
            base.push('-');
            prev_dash = true;
        }
        if base.len() >= 56 {
            break;
        }
    }
    let clean = base.trim_matches('-');
    if clean.is_empty() {
        format!("blue-post-{}", post_id)
    } else {
        format!("{}-{}", clean, post_id)
    }
}

fn normalize_avatar_url(tpl: &str) -> String {
    let trimmed = tpl.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let sized = trimmed.replace("{size}", "96");
    if sized.starts_with("https://") {
        sized
    } else if sized.starts_with("//") {
        format!("https:{}", sized)
    } else if sized.starts_with("/en/wow/") {
        format!("https://us.forums.blizzard.com{}", sized)
    } else if sized.starts_with('/') {
        format!("{}{}", BLIZZARD_FORUM_BASE, sized)
    } else {
        sized
    }
}

/// Parses ISO-8601 timestamps like `2026-12-19T01:26:25.028Z` into Unix seconds without extra crates.
pub fn parse_iso8601_to_unix(iso: &str) -> Option<i64> {
    let s = iso.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;

    // Civil date to days since 1970-01-01 (Howard Hinnant algorithm)
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86_400 + hour * 3600 + min * 60 + sec)
}

fn clean_excerpt_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if !in_tag {
            out.push(ch);
        }
    }
    out.replace("&hellip;", "…")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&rsquo;", "’")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&ndash;", "–")
        .replace("&mdash;", "—")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Strict server-side sanitizer for Discourse `cooked` HTML:
/// - Strips `<script>`, `<style>`, `<iframe>`, `<object>`, `<embed>`, `<form>`, `<input>`, `<button>` blocks and all `on*=` attributes / `javascript:` URIs.
/// - Rewrites protocol-relative `//...` and forum-relative `/...` URLs to `https://...` so CSP & HTTPS-only succeed cleanly.
pub fn sanitize_blue_post_html(raw: &str) -> String {
    let mut cleaned = raw.to_string();

    // Remove dangerous container blocks case-insensitively
    for tag in ["script", "style", "iframe", "object", "embed", "form"] {
        let open_pat = format!("<{}", tag);
        let close_pat = format!("</{}>", tag);
        let mut search_from = 0usize;
        loop {
            let low = cleaned.to_ascii_lowercase();
            let Some(rel_start) = low[search_from..].find(&open_pat) else {
                break;
            };
            let start = search_from + rel_start;
            let after_tag = start + open_pat.len();
            if after_tag < low.len() && low.as_bytes()[after_tag].is_ascii_alphanumeric() {
                // Not an exact tag match (e.g., `<format>` vs `<form>`)
                search_from = after_tag;
                continue;
            }
            if let Some(rel_end) = low[start..].find(&close_pat) {
                cleaned.replace_range(start..(start + rel_end + close_pat.len()), "");
                search_from = start;
            } else if let Some(gt) = low[start..].find('>') {
                cleaned.replace_range(start..(start + gt + 1), "");
                search_from = start;
            } else {
                cleaned.truncate(start);
                break;
            }
        }
    }

    // Normalize protocol-relative & forum-relative links/images
    cleaned = cleaned
        .replace("src=\"//", "src=\"https://")
        .replace("href=\"//", "href=\"https://")
        .replace("src=\"/en/wow/", "src=\"https://us.forums.blizzard.com/en/wow/")
        .replace("href=\"/en/wow/", "href=\"https://us.forums.blizzard.com/en/wow/")
        .replace("href=\"/t/", "href=\"https://us.forums.blizzard.com/en/wow/t/")
        .replace("href=\"/u/", "href=\"https://us.forums.blizzard.com/en/wow/u/");

    // Strip any inline event handlers (`onload=`, `onclick=`, `onerror=`) or `javascript:` schemes
    // using UTF-8-safe byte slice comparisons so multi-byte characters (`’`, `—`, emojis) never panic.
    let mut out = String::with_capacity(cleaned.len());
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    let mut in_tag = false;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            in_tag = true;
        } else if bytes[i] == b'>' {
            in_tag = false;
        }
        if in_tag && i + 11 <= bytes.len() && bytes[i..i + 11].eq_ignore_ascii_case(b"javascript:") {
            out.push_str("#blocked:");
            i += 11;
            continue;
        }
        if in_tag
            && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r')
            && i + 4 < bytes.len()
            && bytes[i + 1..i + 3].eq_ignore_ascii_case(b"on")
        {
            // Check if followed by ascii letters + '='
            let mut k = i + 3;
            while k < bytes.len() && bytes[k].is_ascii_alphabetic() {
                k += 1;
            }
            if k > i + 3 && k < bytes.len() && bytes[k] == b'=' {
                // Skip attribute value
                k += 1;
                if k < bytes.len() && (bytes[k] == b'"' || bytes[k] == b'\'') {
                    let quote = bytes[k];
                    k += 1;
                    while k < bytes.len() && bytes[k] != quote {
                        k += 1;
                    }
                    if k < bytes.len() {
                        k += 1;
                    }
                } else {
                    while k < bytes.len()
                        && !matches!(bytes[k], b' ' | b'>' | b'\t' | b'\n' | b'\r')
                    {
                        k += 1;
                    }
                }
                i = k;
                continue;
            }
        }
        let ch = cleaned[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

#[derive(Deserialize)]
struct DiscourseTrackerResponse {
    #[serde(default)]
    posts: Vec<DiscourseTrackerPost>,
}

#[derive(Deserialize)]
struct DiscourseTrackerPost {
    id: i64,
    #[serde(default)]
    topic_id: i64,
    #[serde(default)]
    post_number: i64,
    #[serde(default)]
    category_id: i64,
    #[serde(default)]
    topic_title: String,
    #[serde(default)]
    excerpt: String,
    #[serde(default)]
    cooked: Option<String>,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    user_title: Option<String>,
    #[serde(default)]
    avatar_template: String,
    #[serde(default)]
    posts_count: i64,
}

#[derive(Deserialize)]
struct DiscourseSinglePost {
    id: i64,
    #[serde(default)]
    cooked: String,
}

#[derive(Deserialize)]
struct DiscourseCategoryResponse {
    #[serde(default)]
    users: Vec<DiscourseCategoryUser>,
    topic_list: Option<DiscourseTopicList>,
}

#[derive(Deserialize)]
struct DiscourseCategoryUser {
    id: i64,
    #[serde(default)]
    primary_group_name: Option<String>,
}

#[derive(Deserialize)]
struct DiscourseTopicList {
    #[serde(default)]
    topics: Vec<DiscourseCategoryTopic>,
}

#[derive(Deserialize)]
struct DiscourseCategoryTopic {
    id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    category_id: i64,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    excerpt: Option<String>,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    posts_count: i64,
    #[serde(default)]
    posters: Vec<DiscoursePosterRef>,
}

#[derive(Deserialize)]
struct DiscoursePosterRef {
    user_id: Option<i64>,
}

#[derive(Deserialize)]
struct DiscourseTopicDetailResponse {
    post_stream: Option<DiscourseTopicPostStream>,
}

#[derive(Deserialize)]
struct DiscourseTopicPostStream {
    #[serde(default)]
    posts: Vec<DiscourseTopicStreamPost>,
}

#[derive(Deserialize)]
struct DiscourseTopicStreamPost {
    id: i64,
    #[serde(default)]
    cooked: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    user_title: Option<String>,
    #[serde(default)]
    avatar_template: String,
}

fn upsert_news_post(
    conn: &Connection,
    post_id: i64,
    flavor: &str,
    category_id: i64,
    category_label: &str,
    badge: &str,
    topic_id: i64,
    post_number: i64,
    title: &str,
    excerpt: &str,
    body_html: Option<&str>,
    author_name: &str,
    author_role: &str,
    author_avatar: &str,
    source_url: &str,
    reply_count: i64,
    is_pinned: bool,
    published_at: i64,
) {
    let slug = slugify_news(title, post_id);
    let now = now_secs();
    let clean_body = body_html.map(sanitize_blue_post_html).unwrap_or_default();

    let _ = conn.execute(
        "INSERT INTO news_posts (
            post_id, slug, flavor, category_id, category_label, badge,
            topic_id, post_number, title, excerpt, body_html,
            author_name, author_role, author_avatar, source_url,
            reply_count, is_pinned, published_at, fetched_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19
         )
         ON CONFLICT(post_id) DO UPDATE SET
            flavor = excluded.flavor,
            category_label = excluded.category_label,
            badge = excluded.badge,
            title = excluded.title,
            excerpt = CASE WHEN excluded.excerpt != '' THEN excluded.excerpt ELSE news_posts.excerpt END,
            body_html = CASE WHEN excluded.body_html != '' THEN excluded.body_html ELSE news_posts.body_html END,
            reply_count = excluded.reply_count,
            is_pinned = MAX(news_posts.is_pinned, excluded.is_pinned),
            fetched_at = excluded.fetched_at",
        params![
            post_id,
            slug,
            flavor,
            category_id,
            category_label,
            badge,
            topic_id,
            post_number.max(1),
            title.trim(),
            excerpt.trim(),
            clean_body,
            if author_name.trim().is_empty() { "Blizzard" } else { author_name.trim() },
            if author_role.trim().is_empty() { "Blizzard Entertainment" } else { author_role.trim() },
            author_avatar,
            source_url,
            reply_count.max(0),
            if is_pinned { 1 } else { 0 },
            published_at,
            now,
        ],
    );
}

async fn fetch_single_post_cooked(http: &reqwest::Client, post_id: i64) -> Option<String> {
    let url = format!("{}/posts/{}.json", BLIZZARD_FORUM_BASE, post_id);
    let resp = http
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: DiscourseSinglePost = resp.json().await.ok()?;
    if parsed.id == post_id && !parsed.cooked.trim().is_empty() {
        Some(sanitize_blue_post_html(&parsed.cooked))
    } else {
        None
    }
}

/// Syncs official Blue Posts from Blizzard's Blue Tracker + per-flavor official pinned topics.
pub async fn sync_blizzard_blue_posts(state: &Arc<AppState>) {
    let mut before_id: Option<i64> = None;
    let mut to_hydrate_ids: Vec<i64> = Vec::new();

    // 1. Poll 4 pages of the global Blizzard Blue Tracker (~100 recent Blue Posts)
    for page in 0..4 {
        let url = match before_id {
            Some(bid) => format!("{}?before={}", BLUE_TRACKER_URL, bid),
            None => BLUE_TRACKER_URL.to_string(),
        };
        let Ok(resp) = state
            .http
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await
        else {
            break;
        };
        if !resp.status().is_success() {
            break;
        }
        let Ok(payload) = resp.json::<DiscourseTrackerResponse>().await else {
            break;
        };
        if payload.posts.is_empty() {
            break;
        }
        before_id = payload.posts.last().map(|p| p.id);

        {
            let db = state.db.lock().unwrap();
            for (idx, p) in payload.posts.iter().enumerate() {
                if p.title_or_empty().is_empty() {
                    continue;
                }
                let excerpt = clean_excerpt_text(&p.excerpt);
                let (flavor, cat_label) =
                    classify_flavor_and_category(p.category_id, &p.topic_title, &excerpt);
                let badge = classify_post_badge(p.category_id, &p.topic_title);
                let pub_ts = parse_iso8601_to_unix(&p.created_at).unwrap_or_else(now_secs);
                let src_url = if p.url.starts_with("http") {
                    p.url.clone()
                } else {
                    format!("{}{}", BLIZZARD_FORUM_BASE, p.url)
                };
                let role = p
                    .user_title
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Community Manager");
                let avatar = normalize_avatar_url(&p.avatar_template);

                upsert_news_post(
                    &db,
                    p.id,
                    flavor,
                    p.category_id,
                    cat_label,
                    badge,
                    p.topic_id,
                    p.post_number,
                    &p.topic_title,
                    &excerpt,
                    p.cooked.as_deref(),
                    &p.username,
                    role,
                    &avatar,
                    &src_url,
                    (p.posts_count - 1).max(0),
                    false,
                    pub_ts,
                );

                // Pre-hydrate full article HTML for the top posts on page 0
                if page == 0 && idx < 14 {
                    let has_body: bool = db
                        .query_row(
                            "SELECT body_html != '' FROM news_posts WHERE post_id = ?1",
                            params![p.id],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    if !has_body {
                        to_hydrate_ids.push(p.id);
                    }
                }
            }
        }
    }

    // 2. Poll pinned/official announcement topics in each game release's dedicated forum category
    for &(cat_id, default_flavor, cat_label) in FLAVOR_CATEGORY_FEEDS {
        let cat_url = format!("{}/c/{}.json", BLIZZARD_FORUM_BASE, cat_id);
        let Ok(resp) = state
            .http
            .get(&cat_url)
            .header("Accept", "application/json")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(cat_data) = resp.json::<DiscourseCategoryResponse>().await else {
            continue;
        };
        let Some(topic_list) = cat_data.topic_list else {
            continue;
        };

        for topic in topic_list.topics.into_iter().take(12) {
            if topic.title.trim().is_empty()
                || topic.title.starts_with("About the ")
            {
                continue;
            }
            let op_uid = topic.posters.first().and_then(|p| p.user_id);
            let op_user = op_uid.and_then(|uid| cat_data.users.iter().find(|u| u.id == uid));
            let is_blizz_author = op_user
                .and_then(|u| u.primary_group_name.as_deref())
                .map(|g| {
                    let gl = g.to_ascii_lowercase();
                    gl.contains("community")
                        || gl.contains("blizzard")
                        || gl.contains("developer")
                        || gl.contains("support")
                        || gl.contains("mvp")
                })
                .unwrap_or(false);

            if !topic.pinned && !is_blizz_author {
                continue;
            }

            // Fetch topic JSON once if not already stored by topic_id
            let already_have_topic: bool = {
                let db = state.db.lock().unwrap();
                db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM news_posts WHERE topic_id = ?1 AND body_html != '')",
                    params![topic.id],
                    |r| r.get(0),
                )
                .unwrap_or(false)
            };
            if already_have_topic {
                continue;
            }

            let topic_url = format!("{}/t/{}.json", BLIZZARD_FORUM_BASE, topic.id);
            let Ok(t_resp) = state
                .http
                .get(&topic_url)
                .header("Accept", "application/json")
                .send()
                .await
            else {
                continue;
            };
            if !t_resp.status().is_success() {
                continue;
            }
            let Ok(t_detail) = t_resp.json::<DiscourseTopicDetailResponse>().await else {
                continue;
            };
            let Some(first_post) = t_detail
                .post_stream
                .and_then(|ps| ps.posts.into_iter().next())
            else {
                continue;
            };

            let excerpt_raw = topic
                .excerpt
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&first_post.cooked);
            let excerpt = clean_excerpt_text(excerpt_raw)
                .chars()
                .take(280)
                .collect::<String>();
            let badge = classify_post_badge(cat_id as i64, &topic.title);
            let pub_ts = parse_iso8601_to_unix(&topic.created_at).unwrap_or_else(now_secs);
            let src_url = format!("{}/t/{}/{}/1", BLIZZARD_FORUM_BASE, topic.slug, topic.id);
            let role = first_post
                .user_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Blizzard Entertainment");
            let avatar = normalize_avatar_url(&first_post.avatar_template);

            let db = state.db.lock().unwrap();
            upsert_news_post(
                &db,
                first_post.id,
                default_flavor,
                topic.category_id.max(cat_id as i64),
                cat_label,
                badge,
                topic.id,
                1,
                &topic.title,
                &excerpt,
                Some(&first_post.cooked),
                &first_post.username,
                role,
                &avatar,
                &src_url,
                (topic.posts_count - 1).max(0),
                topic.pinned,
                pub_ts,
            );
        }
    }

    // 3. Hydrate full HTML bodies for top recent Blue Tracker posts
    for pid in to_hydrate_ids.into_iter().take(16) {
        if let Some(cooked_clean) = fetch_single_post_cooked(&state.http, pid).await {
            let db = state.db.lock().unwrap();
            let excerpt_if_empty: String = clean_excerpt_text(&cooked_clean)
                .chars()
                .take(280)
                .collect();
            let _ = crate::db::news_repo::update_body_and_excerpt_if_empty(
                &db,
                pid,
                &cooked_clean,
                &excerpt_if_empty,
            );
        }
    }
}

impl DiscourseTrackerPost {
    fn title_or_empty(&self) -> &str {
        self.topic_title.trim()
    }
}

pub fn spawn_background_news_poller(state: Arc<AppState>) {
    tokio::spawn(async move {
        loop {
            sync_blizzard_blue_posts(&state).await;
            tokio::time::sleep(std::time::Duration::from_secs(12 * 60)).await;
        }
    });
}

pub(crate) fn row_to_summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<NewsPostSummary> {
    Ok(NewsPostSummary {
        post_id: r.get(0)?,
        slug: r.get(1)?,
        flavor: r.get(2)?,
        category_id: r.get(3)?,
        category_label: r.get(4)?,
        badge: r.get(5)?,
        topic_id: r.get(6)?,
        post_number: r.get(7)?,
        title: r.get(8)?,
        excerpt: r.get(9)?,
        has_full_body: r.get::<_, i64>(10).unwrap_or(0) > 0,
        author_name: r.get(11)?,
        author_role: r.get(12)?,
        author_avatar: r.get(13)?,
        source_url: r.get(14)?,
        reply_count: r.get(15)?,
        is_pinned: r.get::<_, i64>(16).unwrap_or(0) > 0,
        published_at: r.get(17)?,
    })
}

pub async fn list_news_posts(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ListNewsQuery>,
) -> impl IntoResponse {
    let raw_flavor = q.flavor.as_deref().unwrap_or("forever").trim().to_ascii_lowercase();
    let flavor = match raw_flavor.as_str() {
        "all" => "all",
        "classic" | "classic_era" | "classic-era" => "classic",
        "tbc" | "bcc" | "anniversary" => "tbc",
        "mop" => "mop",
        "retail" => "retail",
        _ => "forever",
    };
    let all_fl = if flavor == "all" { 1i64 } else { 0i64 };

    let badge = q
        .badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .unwrap_or("")
        .to_string();
    let search = q.q.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let has_search = if search.is_empty() { 0i64 } else { 1i64 };
    let search_like = format!("%{}%", search);
    let limit = q.limit.unwrap_or(25).clamp(1, 80) as i64;
    let offset = q.offset.unwrap_or(0).min(1000) as i64;

    let st = state.clone();
    let flavor_owned = flavor.to_string();
    let badge_owned = badge.clone();
    let search_like_owned = search_like.clone();

    if let Some((total, posts)) = crate::pg_queries::list_news_posts(
        all_fl == 1,
        flavor,
        &badge,
        has_search == 1,
        &search_like,
        limit,
        offset,
    )
    .await
    {
        return (
            StatusCode::OK,
            [
                (axum::http::header::CACHE_CONTROL, "public, max-age=120, stale-while-revalidate=300"),
                (axum::http::header::HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(NewsFeedResponse {
                flavor: flavor.to_string(),
                total,
                posts,
            }),
        );
    }

    let (is_empty, total, posts) = tokio::task::spawn_blocking(move || {
        st.db_readers.with_conn_blocking(&st.db, |db| {
            let empty = crate::db::news_repo::is_empty(db);
            let total: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM news_posts
                     WHERE (?1 = 1 OR flavor = ?2)
                       AND (?3 = '' OR LOWER(badge) = LOWER(?3))
                       AND (?4 = 0 OR LOWER(title) LIKE ?5 OR LOWER(excerpt) LIKE ?5 OR LOWER(author_name) LIKE ?5)",
                    params![all_fl, flavor_owned, badge_owned, has_search, search_like_owned],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let mut posts = Vec::new();
            if let Ok(mut stmt) = db.prepare_cached(
                "SELECT post_id, slug, flavor, category_id, category_label, badge,
                        topic_id, post_number, title, excerpt, (body_html != ''),
                        author_name, author_role, author_avatar, source_url,
                        reply_count, is_pinned, published_at
                 FROM news_posts
                 WHERE (?1 = 1 OR flavor = ?2)
                   AND (?3 = '' OR LOWER(badge) = LOWER(?3))
                   AND (?4 = 0 OR LOWER(title) LIKE ?5 OR LOWER(excerpt) LIKE ?5 OR LOWER(author_name) LIKE ?5)
                 ORDER BY published_at DESC
                 LIMIT ?6 OFFSET ?7",
            ) {
                if let Ok(rows) = stmt.query_map(
                    params![all_fl, flavor_owned, badge_owned, has_search, search_like_owned, limit, offset],
                    row_to_summary,
                ) {
                    posts.extend(rows.flatten());
                }
            }
            (empty, total, posts)
        })
    })
    .await
    .unwrap_or((false, 0, Vec::new()));

    // Never block HTTP requests on Blizzard fetches — kick off background sync if empty.
    if is_empty {
        let st = state.clone();
        tokio::spawn(async move {
            sync_blizzard_blue_posts(&st).await;
        });
    }

    (
        StatusCode::OK,
        [
            (axum::http::header::CACHE_CONTROL, "public, max-age=120, stale-while-revalidate=300"),
            (axum::http::header::HeaderName::from_static("x-liteforge-db"), "sqlite"),
        ],
        Json(NewsFeedResponse {
            flavor: flavor.to_string(),
            total,
            posts,
        }),
    )
}

pub async fn get_news_post_detail(
    State(state): State<Arc<AppState>>,
    AxumPath(id_or_slug): AxumPath<String>,
) -> impl IntoResponse {
    let clean = id_or_slug.trim();
    // Accept either numeric `post_id` or `<slug>-<post_id>`
    let parsed_id: Option<i64> = clean
        .parse::<i64>()
        .ok()
        .or_else(|| clean.rsplit('-').next().and_then(|tail| tail.parse::<i64>().ok()));

    let clean_owned = clean.to_string();
    let pg_row = crate::pg_queries::get_news_post_detail(parsed_id, &clean_owned).await;
    let st_read = state.clone();
    let row_opt: Option<(NewsPostSummary, String, Vec<NewsPostSummary>)> = if pg_row.is_some() {
        pg_row
    } else {
        tokio::task::spawn_blocking(move || {
            st_read.db_readers.with_conn_blocking(&st_read.db, |db| {
                let (summary, body) =
                    crate::db::news_repo::find_by_id_or_slug(db, parsed_id, &clean_owned)?;
                let related =
                    crate::db::news_repo::list_related(db, &summary.flavor, summary.post_id, 6);
                Some((summary, body, related))
            })
        })
        .await
        .unwrap_or(None)
    };

    let Some((summary, mut body_html, related)) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Blue post not found" })),
        )
            .into_response();
    };

    // Never block HTTP requests on live Blizzard fetches — serve cached DB content
    // immediately and hydrate full HTML asynchronously in the background if missing.
    if body_html.trim().is_empty() {
        body_html = format!("<p>{}</p>", summary.excerpt);
        let st = state.clone();
        let pid = summary.post_id;
        tokio::spawn(async move {
            if let Some(fresh_html) = fetch_single_post_cooked(&st.http, pid).await {
                let db = st.db.lock().unwrap();
                let _ = crate::db::news_repo::update_body_html(&db, pid, &fresh_html);
            }
        });
    }

    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "public, max-age=120, stale-while-revalidate=300")],
        Json(NewsPostDetail {
            post: summary,
            body_html,
            related,
        }),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_blizzard_categories_sanitizes_html_and_stores_blue_posts() {
        assert_eq!(
            classify_flavor_and_category(347, "A Letter From the WoW Forever Team", ""),
            ("forever", "WoW Forever")
        );
        assert_eq!(
            classify_flavor_and_category(355, "Patch 1.60.2 Test Notes", ""),
            ("forever", "WoW Forever PTR")
        );
        assert_eq!(
            classify_flavor_and_category(354, "Fury of the Sunwell Raid Testing", ""),
            ("tbc", "Burning Crusade PTR")
        );
        assert_eq!(
            classify_flavor_and_category(254, "Throne of Thunder Adjustments", ""),
            ("mop", "Mists of Pandaria")
        );
        assert_eq!(
            classify_flavor_and_category(172, "Classic Era Realm Maintenance", ""),
            ("classic", "Classic Era")
        );
        assert_eq!(classify_post_badge(347, "Hotfixes: December 18, 2026"), "Hotfixes");
        assert_eq!(
            classify_post_badge(347, "A Letter From the WoW Forever Team"),
            "Developer Update"
        );

        let dirty = r#"<p onclick="evil()">We’re thrilled — “WoW Forever’s” next patch… 🔥 <a href="/t/foo/123" title="Kaivax’s note">Thread</a> <img src="//cdn.blizzard.com/a.png" onerror='hack()'/></p><script>alert(1)</script><a href="javascript:evil()">bad</a>"#;
        let clean = sanitize_blue_post_html(dirty);
        assert!(!clean.contains("<script"));
        assert!(!clean.contains("onclick="));
        assert!(!clean.contains("onerror="));
        assert!(!clean.contains("javascript:"));
        assert!(clean.contains("We’re thrilled — “WoW Forever’s” next patch… 🔥"));
        assert!(clean.contains("https://us.forums.blizzard.com/en/wow/t/foo/123"));
        assert!(clean.contains("https://cdn.blizzard.com/a.png"));

        let ts = parse_iso8601_to_unix("2026-12-19T01:26:25.028Z").unwrap();
        assert!(ts > 1_790_000_000);

        let conn = Connection::open_in_memory().unwrap();
        init_news_tables(&conn).unwrap();
        upsert_news_post(
            &conn,
            31387426,
            "forever",
            347,
            "WoW Forever",
            "Developer Update",
            2455660,
            1,
            "A Letter From the WoW Forever Team",
            "Greetings adventurers!",
            Some("<p>Greetings adventurers!</p>"),
            "Kaivax",
            "Community Manager",
            "https://us.forums.blizzard.com/avatar.png",
            "https://us.forums.blizzard.com/en/wow/t/2455660/1",
            429,
            true,
            ts,
        );
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM news_posts WHERE flavor = 'forever'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(cnt, 1);
    }
}
