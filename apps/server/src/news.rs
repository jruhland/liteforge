use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderName, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::AppState;

const US_FORUM_HOST: &str = "https://us.forums.blizzard.com";
const EU_FORUM_HOST: &str = "https://eu.forums.blizzard.com";
const BLIZZARD_NEWS_HOST: &str = "https://news.blizzard.com";
const BLIZZARD_NEWS_POST_ID_OFFSET: i64 = 900_000_000;
const PUBLIC_SITE_BASE: &str = "https://lite-forge.app";

/// Flavor-specific official US forum categories polled alongside the global US Blue Tracker.
const FLAVOR_CATEGORY_FEEDS_US: &[(u32, &str, &str)] = &[
    (347, "forever", "WoW Forever General"),
    (352, "forever", "WoW Forever Hotfixes & Issues"),
    (355, "forever", "WoW Forever PTR"),
    (335, "tbc", "Burning Crusade Classic"),
    (354, "tbc", "Burning Crusade PTR"),
    (254, "mop", "Mists of Pandaria Classic"),
    (172, "classic", "WoW Classic Era"),
    (351, "retail", "Retail PTR"),
    (353, "retail", "Retail PTR"),
    (171, "retail", "Retail General"),
];

/// Flavor-specific official EU forum categories polled alongside the global EU Blue Tracker.
const FLAVOR_CATEGORY_FEEDS_EU: &[(u32, &str, &str)] = &[
    (360, "forever", "WoW Forever General"),
    (367, "forever", "WoW Forever PTR"),
    (348, "tbc", "Burning Crusade Classic"),
    (366, "tbc", "Burning Crusade PTR"),
    (288, "mop", "Mists of Pandaria Classic"),
    (265, "classic", "WoW Classic Era"),
    (365, "retail", "Retail PTR"),
    (364, "retail", "Retail PTR"),
    (235, "retail", "Retail General"),
];

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn normalize_news_region(raw: Option<&str>) -> &'static str {
    match raw
        .unwrap_or("us")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "eu" | "europe" => "eu",
        "all" => "all",
        _ => "us",
    }
}

pub fn normalize_news_flavor(raw: Option<&str>) -> &'static str {
    match raw
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "all" => "all",
        "classic" | "classic_era" | "classic-era" | "era" => "classic",
        "tbc" | "bcc" | "anniversary" | "classic_anniversary" | "classic-anniversary" => "tbc",
        "mop" => "mop",
        "retail" => "retail",
        _ => "forever",
    }
}

fn flavor_label(flavor: &str) -> &'static str {
    match flavor {
        "forever" => "WoW Forever",
        "tbc" => "Burning Crusade Classic",
        "mop" => "Mists of Pandaria Classic",
        "classic" => "WoW Classic Era",
        "retail" => "World of Warcraft Retail",
        "all" => "All WoW Editions",
        _ => "WoW Forever",
    }
}

fn flavor_url_slug(flavor: &str) -> &'static str {
    match flavor {
        "forever" => "forever",
        "tbc" => "tbc",
        "mop" => "mop",
        "classic" => "classic",
        "retail" => "retail",
        _ => "forever",
    }
}

fn forum_host_for_region(region: &str) -> &'static str {
    if region.eq_ignore_ascii_case("eu") {
        EU_FORUM_HOST
    } else {
        US_FORUM_HOST
    }
}

fn forum_base_for_region(region: &str) -> String {
    format!("{}/en/wow", forum_host_for_region(region))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsPostSummary {
    pub post_id: i64,
    pub region: String,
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
    pub updated_at: i64,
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
    pub region: String,
    pub total: i64,
    pub posts: Vec<NewsPostSummary>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListNewsQuery {
    pub flavor: Option<String>,
    pub region: Option<String>,
    pub badge: Option<String>,
    pub q: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// Maps Blizzard Discourse category IDs + topic title keywords to LiteForge's 5 game releases,
/// aware of US vs EU category ID differences.
pub fn classify_flavor_and_category(
    region: &str,
    category_id: i64,
    title: &str,
    excerpt: &str,
) -> (&'static str, &'static str) {
    let t = title.to_ascii_lowercase();
    let ex = excerpt.to_ascii_lowercase();

    if region.eq_ignore_ascii_case("eu") {
        match category_id {
            359 | 360 | 361 => return ("forever", "WoW Forever"),
            367 => return ("forever", "WoW Forever PTR"),
            348 => return ("tbc", "Burning Crusade"),
            366 => return ("tbc", "Burning Crusade PTR"),
            288 => return ("mop", "Mists of Pandaria"),
            249 | 250 | 251 | 265 => return ("classic", "Classic Era"),
            311 => return ("classic", "Classic Hardcore"),
            317 => return ("classic", "Season of Discovery"),
            _ => {}
        }
    } else {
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
    }

    if t.contains("forever") || ex.contains("wow forever") || ex.contains("wow: forever") {
        return ("forever", "WoW Forever");
    }
    if t.contains("burning crusade")
        || t.contains("bcca:")
        || t.contains("bcca ")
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

    let label = if region.eq_ignore_ascii_case("eu") {
        match category_id {
            21 | 364 | 365 => "Retail PTR",
            18 => "Retail PvP",
            30 => "Class Tuning",
            47 => "Retail Gameplay",
            10 => "Support & Service",
            _ => "Retail",
        }
    } else {
        match category_id {
            23 | 351 | 353 => "Retail PTR",
            20 => "Retail PvP",
            174 => "Class Tuning",
            36..=42 | 333 | 344 => "Retail Gameplay",
            12 => "Support & Service",
            _ => "Retail",
        }
    };
    ("retail", label)
}

pub fn classify_post_badge(region: &str, category_id: i64, title: &str) -> &'static str {
    let t = title.to_ascii_lowercase();
    let is_ptr_cat = if region.eq_ignore_ascii_case("eu") {
        matches!(category_id, 21 | 364 | 365 | 366 | 367)
    } else {
        matches!(category_id, 23 | 351 | 353 | 354 | 355)
    };
    if t.contains("hotfix") {
        "Hotfixes"
    } else if t.contains("patch") || t.contains("release notes") || t.contains("update notes") {
        "Patch Notes"
    } else if is_ptr_cat || t.contains("ptr") || t.contains("test realm") || t.contains("beta") {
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

fn slugify_news(region: &str, title: &str, post_id: i64) -> String {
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
    let prefix = if region.eq_ignore_ascii_case("eu") {
        "eu-"
    } else {
        ""
    };
    if clean.is_empty() {
        format!("{}blue-post-{}", prefix, post_id)
    } else {
        format!("{}{}-{}", prefix, clean, post_id)
    }
}

fn normalize_avatar_url(region: &str, tpl: &str) -> String {
    let trimmed = tpl.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let host = forum_host_for_region(region);
    let base = forum_base_for_region(region);
    let sized = trimmed.replace("{size}", "96");
    if sized.starts_with("https://") {
        sized
    } else if sized.starts_with("//") {
        format!("https:{}", sized)
    } else if sized.starts_with("/en/wow/") {
        format!("{}{}", host, sized)
    } else if sized.starts_with('/') {
        format!("{}{}", base, sized)
    } else {
        sized
    }
}

/// Deterministic SHA-256 fingerprint of an article's visible content, used to detect real
/// updates for RSS `<pubDate>` and in-place Discord webhook message edits.
pub fn compute_news_content_hash(
    title: &str,
    badge: &str,
    excerpt: &str,
    body_html: &str,
    author_name: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(title.trim().as_bytes());
    hasher.update(b"\n");
    hasher.update(badge.trim().as_bytes());
    hasher.update(b"\n");
    hasher.update(author_name.trim().as_bytes());
    hasher.update(b"\n");
    if !body_html.trim().is_empty() {
        hasher.update(body_html.trim().as_bytes());
    } else {
        hasher.update(excerpt.trim().as_bytes());
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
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

/// Formats Unix epoch seconds into RFC 2822 UTC date string for RSS 2.0 `<pubDate>` / `<lastBuildDate>`.
pub fn format_rfc2822_utc(unix_secs: i64) -> String {
    let secs = unix_secs.max(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    // 1970-01-01 was Thursday (index 4 in Sun=0..Sat=6)
    const WD: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MO: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let wday = WD[((days + 4).rem_euclid(7)) as usize];
    let mon = MO[(month - 1).clamp(0, 11) as usize];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} +0000",
        wday, day, mon, year, hour, min, sec
    )
}

/// Formats Unix epoch seconds into ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) for Discord embed timestamps.
fn format_iso8601_utc(unix_secs: i64) -> String {
    let secs = unix_secs.max(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, min, sec
    )
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn cdata_safe(s: &str) -> String {
    s.replace("]]>", "]]]]><![CDATA[>")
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

fn is_valid_youtube_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Preserves YouTube video references embedded via raw `<iframe>` or Discourse
/// `data-video-id="..."` containers as standard `<a>` links *before* strict HTML
/// sanitization strips `<iframe>` tags, so the client can render safe inline
/// `youtube-nocookie.com` embeds.
fn preserve_youtube_embeds_as_links(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;

    while let Some(iframe_pos) = rest.to_ascii_lowercase().find("<iframe") {
        out.push_str(&rest[..iframe_pos]);
        let after_start = &rest[iframe_pos..];
        let low = after_start.to_ascii_lowercase();
        let end_pos = if let Some(close_idx) = low.find("</iframe>") {
            close_idx + "</iframe>".len()
        } else if let Some(gt_idx) = after_start.find('>') {
            gt_idx + 1
        } else {
            after_start.len()
        };
        let snippet = &after_start[..end_pos];

        // Look for `youtube.com/embed/<ID>` or `youtube-nocookie.com/embed/<ID>`
        let mut extracted_id: Option<&str> = None;
        for marker in [
            "youtube.com/embed/",
            "youtube-nocookie.com/embed/",
            "youtu.be/",
        ] {
            if let Some(mpos) = snippet.to_ascii_lowercase().find(marker) {
                let candidate_start = mpos + marker.len();
                let tail = &snippet[candidate_start..];
                let id_end = tail
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                    .unwrap_or(tail.len());
                let cand = &tail[..id_end];
                if is_valid_youtube_id(cand) {
                    extracted_id = Some(cand);
                    break;
                }
            }
        }
        if let Some(vid) = extracted_id {
            out.push_str(&format!(
                "<p><a href=\"https://www.youtube.com/watch?v={0}\">https://www.youtube.com/watch?v={0}</a></p>",
                vid
            ));
        }
        rest = &after_start[end_pos..];
    }
    out.push_str(rest);

    // Also handle Discourse lazy-video containers (`data-video-id="XXXXXXXXXXX"`)
    // that may omit an explicit inner `<a href="...youtube...">` link.
    let mut final_out = String::with_capacity(out.len());
    let mut scan = out.as_str();
    while let Some(pos) = scan.to_ascii_lowercase().find("data-video-id=\"") {
        let id_start = pos + "data-video-id=\"".len();
        let after = &scan[id_start..];
        let id_end = after.find('"').unwrap_or(0);
        let cand = &after[..id_end];
        if is_valid_youtube_id(cand) {
            if let Some(gt_rel) = after[id_end..].find('>') {
                let tag_close = id_start + id_end + gt_rel + 1;
                final_out.push_str(&scan[..tag_close]);
                // Only inject if the link isn't already present immediately after
                let lookahead = &scan[tag_close..scan.len().min(tag_close + 400)];
                if !lookahead.contains(cand) {
                    final_out.push_str(&format!(
                        "<p><a href=\"https://www.youtube.com/watch?v={0}\">https://www.youtube.com/watch?v={0}</a></p>",
                        cand
                    ));
                }
                scan = &scan[tag_close..];
                continue;
            }
        }
        final_out.push_str(&scan[..id_start]);
        scan = after;
    }
    final_out.push_str(scan);
    final_out
}

/// Strict server-side sanitizer for Discourse `cooked` HTML:
/// - Preserves YouTube iframe video IDs as standard links before stripping untrusted `<iframe>` tags.
/// - Strips dangerous tags/attributes/URIs via `security::sanitize_untrusted_html`.
/// - Rewrites protocol-relative `//...` and forum-relative `/...` URLs using the post's regional Blizzard host.
pub fn sanitize_blue_post_html(region: &str, raw: &str) -> String {
    let base = forum_base_for_region(region);
    let with_yt_links = preserve_youtube_embeds_as_links(raw);
    let normalized = with_yt_links
        .replace("src=\"//", "src=\"https://")
        .replace("href=\"//", "href=\"https://")
        .replace("src=\"/en/wow/", &format!("src=\"{}/", base))
        .replace("href=\"/en/wow/", &format!("href=\"{}/", base))
        .replace("href=\"/t/", &format!("href=\"{}/t/", base))
        .replace("href=\"/u/", &format!("href=\"{}/u/", base));

    crate::security::sanitize_untrusted_html(&normalized)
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

async fn fetch_single_post_cooked(
    http: &reqwest::Client,
    region: &str,
    post_id: i64,
) -> Option<String> {
    let base = forum_base_for_region(region);
    let url = format!("{}/posts/{}.json", base, post_id);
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
        Some(sanitize_blue_post_html(region, &parsed.cooked))
    } else {
        None
    }
}

async fn sync_blizzard_blue_posts_for_region(state: &Arc<AppState>, region: &str) {
    let forum_base = forum_base_for_region(region);
    let tracker_url = format!("{}/groups/blizzard-tracker/posts.json", forum_base);
    let category_feeds = if region.eq_ignore_ascii_case("eu") {
        FLAVOR_CATEGORY_FEEDS_EU
    } else {
        FLAVOR_CATEGORY_FEEDS_US
    };

    let mut before_id: Option<i64> = None;
    let mut to_hydrate: Vec<(i64, String, String, String, String)> = Vec::new();

    // 1. Poll 5 pages of the regional Blizzard Blue Tracker (~100 recent Blue Posts)
    // NOTE: Blizzard Discourse uses `before_post_id=<id>` (NOT `before=<id>`, which returns HTTP 500).
    for page in 0..5 {
        let url = match before_id {
            Some(bid) => format!("{}?before_post_id={}", tracker_url, bid),
            None => tracker_url.clone(),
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

        for (idx, p) in payload.posts.iter().enumerate() {
            if p.title_or_empty().is_empty() {
                continue;
            }
            let excerpt = clean_excerpt_text(&p.excerpt);
            let (flavor, cat_label) =
                classify_flavor_and_category(region, p.category_id, &p.topic_title, &excerpt);
            let badge = classify_post_badge(region, p.category_id, &p.topic_title);
            let pub_ts = parse_iso8601_to_unix(&p.created_at).unwrap_or_else(now_secs);
            let src_url = if p.url.starts_with("http") {
                p.url.clone()
            } else {
                format!("{}{}", forum_base, p.url)
            };
            let role = p
                .user_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Community Manager");
            let avatar = normalize_avatar_url(region, &p.avatar_template);
            let slug = slugify_news(region, &p.topic_title, p.id);
            let cooked = p
                .cooked
                .as_deref()
                .map(|c| sanitize_blue_post_html(region, c))
                .unwrap_or_default();
            let content_hash = compute_news_content_hash(
                &p.topic_title,
                badge,
                &excerpt,
                &cooked,
                &p.username,
            );

            crate::pg_queries::upsert_news_post(
                region,
                p.id,
                &slug,
                flavor,
                p.category_id as i32,
                cat_label,
                badge,
                p.topic_id,
                p.post_number as i32,
                &p.topic_title,
                &excerpt,
                &cooked,
                &p.username,
                role,
                &avatar,
                &src_url,
                (p.posts_count - 1).max(0) as i32,
                false,
                pub_ts,
                now_secs(),
                &content_hash,
            )
            .await;

            // Always refresh full article HTML for the newest posts on page 0 so edited
            // hotfixes / PTR dev notes stay current (and hydrate any uncached posts on later pages).
            if (page == 0 && idx < 12)
                || (page <= 2 && !crate::pg_queries::has_news_body(region, p.id).await)
            {
                to_hydrate.push((
                    p.id,
                    p.topic_title.clone(),
                    badge.to_string(),
                    excerpt,
                    p.username.clone(),
                ));
            }
        }
    }

    // 2. Poll pinned/official announcement topics in each game release's dedicated regional forum category
    for &(cat_id, default_flavor, cat_label) in category_feeds {
        let cat_url = format!("{}/c/{}.json", forum_base, cat_id);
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
            if topic.title.trim().is_empty() || topic.title.starts_with("About the ") {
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

            if crate::pg_queries::has_news_topic_body(region, topic.id).await {
                continue;
            }

            let topic_url = format!("{}/t/{}.json", forum_base, topic.id);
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
            let badge = classify_post_badge(region, cat_id as i64, &topic.title);
            let pub_ts = parse_iso8601_to_unix(&topic.created_at).unwrap_or_else(now_secs);
            let src_url = format!("{}/t/{}/{}/1", forum_base, topic.slug, topic.id);
            let role = first_post
                .user_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Blizzard Entertainment");
            let avatar = normalize_avatar_url(region, &first_post.avatar_template);

            let slug = slugify_news(region, &topic.title, first_post.id);
            let cooked = sanitize_blue_post_html(region, &first_post.cooked);
            let content_hash = compute_news_content_hash(
                &topic.title,
                badge,
                &excerpt,
                &cooked,
                &first_post.username,
            );
            crate::pg_queries::upsert_news_post(
                region,
                first_post.id,
                &slug,
                default_flavor,
                topic.category_id.max(cat_id as i64) as i32,
                cat_label,
                badge,
                topic.id,
                1,
                &topic.title,
                &excerpt,
                &cooked,
                &first_post.username,
                role,
                &avatar,
                &src_url,
                (topic.posts_count - 1).max(0) as i32,
                topic.pinned,
                pub_ts,
                now_secs(),
                &content_hash,
            )
            .await;
        }
    }

    // 3. Hydrate/refresh full HTML bodies for recent Blue Tracker posts
    for (pid, title, badge, excerpt, author) in to_hydrate.into_iter().take(24) {
        if let Some(cooked_clean) = fetch_single_post_cooked(&state.http, region, pid).await {
            let hash = compute_news_content_hash(&title, &badge, &excerpt, &cooked_clean, &author);
            let _ = crate::pg_queries::update_news_body_html(
                region,
                pid,
                &cooked_clean,
                &hash,
                now_secs(),
            )
            .await;
        }
    }

    // 4. Sync official Blizzard News blog articles (news.blizzard.com) for this region
    sync_blizzard_official_news_for_region(state, region).await;
}

#[derive(Deserialize)]
struct BlizzardNewsFeedResponse {
    feed: Option<BlizzardNewsFeedBody>,
}

#[derive(Deserialize)]
struct BlizzardNewsFeedBody {
    #[serde(rename = "contentItems", default)]
    content_items: Vec<BlizzardNewsContentItem>,
}

#[derive(Deserialize)]
struct BlizzardNewsContentItem {
    properties: Option<BlizzardNewsProperties>,
}

#[derive(Deserialize)]
struct BlizzardNewsProperties {
    #[serde(default)]
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    category: String,
    #[serde(rename = "lastUpdated", default)]
    last_updated: String,
    #[serde(default)]
    author: String,
    #[serde(rename = "newsUrl", default)]
    news_url: String,
    #[serde(rename = "newsId", default)]
    news_id: serde_json::Value,
}

/// Extract the clean `<section class="blog">...</section>` prose from a `news.blizzard.com` HTML page.
pub fn extract_blizzard_blog_section_html(raw_html: &str) -> Option<String> {
    let lower = raw_html.to_ascii_lowercase();
    let start_tag = lower.find("<section class=\"blog\"")?;
    let content_start = raw_html[start_tag..].find('>')? + start_tag + 1;
    let tail_lower = &lower[content_start..];
    let end_rel = tail_lower
        .find("</section>")
        .or_else(|| tail_lower.find("</article>"))?;
    let inner = raw_html[content_start..content_start + end_rel].trim();
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

async fn fetch_blizzard_news_body_html(
    http: &reqwest::Client,
    region: &str,
    article_url: &str,
) -> Option<String> {
    let resp = http
        .get(article_url)
        .header("User-Agent", "Mozilla/5.0 (compatible; LiteForge/1.0)")
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let html = resp.text().await.ok()?;
    let section = extract_blizzard_blog_section_html(&html)?;
    let clean = sanitize_blue_post_html(region, &section);
    if clean.trim().is_empty() {
        None
    } else {
        Some(clean)
    }
}

async fn sync_blizzard_official_news_for_region(state: &Arc<AppState>, region: &str) {
    let locale = if region.eq_ignore_ascii_case("eu") {
        "en-gb"
    } else {
        "en-us"
    };
    let feed_url = format!(
        "{}/{}/api/news/world-of-warcraft?pageSize=24",
        BLIZZARD_NEWS_HOST, locale
    );
    let Ok(resp) = state
        .http
        .get(&feed_url)
        .header("Accept", "application/json")
        .timeout(std::time::Duration::from_secs(12))
        .send()
        .await
    else {
        return;
    };
    if !resp.status().is_success() {
        return;
    }
    let Ok(payload) = resp.json::<BlizzardNewsFeedResponse>().await else {
        return;
    };
    let Some(items) = payload.feed.map(|f| f.content_items) else {
        return;
    };

    let mut fetched_bodies = 0usize;
    for item in items {
        let Some(p) = item.properties else {
            continue;
        };
        let title = p.title.trim();
        if title.is_empty() {
            continue;
        }
        // Keep the feed focused on actual game news, patches, events & dev updates (skip store sales)
        let cat_low = p.category.trim().to_ascii_lowercase();
        if cat_low == "shop now" || cat_low == "on sale" {
            continue;
        }
        let news_id = p
            .news_id
            .as_i64()
            .or_else(|| p.news_id.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
            .unwrap_or(0);
        if news_id <= 0 {
            continue;
        }
        let post_id = BLIZZARD_NEWS_POST_ID_OFFSET + news_id;
        let excerpt = clean_excerpt_text(&p.summary);
        let (flavor, cat_label) = classify_flavor_and_category(region, 0, title, &excerpt);
        let badge = if cat_low.contains("content update") {
            "Patch Notes"
        } else if cat_low.contains("this week") {
            "Developer Update"
        } else {
            classify_post_badge(region, 0, title)
        };
        let pub_ts = parse_iso8601_to_unix(&p.last_updated).unwrap_or_else(now_secs);
        let src_url = if p.news_url.starts_with("https://") {
            p.news_url.clone()
        } else {
            format!("{}/{}/article/{}", BLIZZARD_NEWS_HOST, locale, news_id)
        };
        let author = if p.author.trim().is_empty() {
            "Blizzard Entertainment"
        } else {
            p.author.trim()
        };
        let slug = slugify_news(region, title, post_id);

        let needs_body = !crate::pg_queries::has_news_body(region, post_id).await;
        let body_html = if (needs_body || fetched_bodies < 4) && fetched_bodies < 12 {
            fetched_bodies += 1;
            fetch_blizzard_news_body_html(&state.http, region, &src_url)
                .await
                .unwrap_or_default()
        } else {
            String::new()
        };

        let content_hash = compute_news_content_hash(title, badge, &excerpt, &body_html, author);
        crate::pg_queries::upsert_news_post(
            region,
            post_id,
            &slug,
            flavor,
            0,
            cat_label,
            badge,
            post_id,
            1,
            title,
            &excerpt,
            &body_html,
            author,
            "Blizzard Official News",
            "",
            &src_url,
            0,
            false,
            pub_ts,
            now_secs(),
            &content_hash,
        )
        .await;
    }
}

/// Syncs official Blue Posts from BOTH US and EU Blizzard forums, then dispatches
/// in-place Discord channel webhook updates for any subscribed feeds.
pub async fn sync_blizzard_blue_posts(state: &Arc<AppState>) {
    sync_blizzard_blue_posts_for_region(state, "us").await;
    sync_blizzard_blue_posts_for_region(state, "eu").await;
    sync_all_discord_news_feeds(state).await;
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

// ============================================================================
// HTTP Handlers: News JSON & Detail
// ============================================================================

pub async fn list_news_posts(
    State(state): State<Arc<AppState>>,
    Query(q): Query<ListNewsQuery>,
) -> impl IntoResponse {
    let flavor = normalize_news_flavor(q.flavor.as_deref());
    let region = normalize_news_region(q.region.as_deref());
    let all_flavors = flavor == "all";
    let all_regions = region == "all";

    let badge = q
        .badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .unwrap_or("")
        .to_string();
    let search = q.q.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let has_search = !search.is_empty();
    let search_like = format!("%{}%", search);
    let limit = q.limit.unwrap_or(25).clamp(1, 80) as i64;
    let offset = q.offset.unwrap_or(0).min(1000) as i64;

    match crate::pg_queries::list_news_posts(
        all_regions,
        region,
        all_flavors,
        flavor,
        &badge,
        has_search,
        &search_like,
        limit,
        offset,
    )
    .await
    {
        Some((total, posts)) => {
            if total == 0 && badge.is_empty() && !has_search {
                let st = state.clone();
                let reg_owned = region.to_string();
                tokio::spawn(async move {
                    if reg_owned == "all" {
                        sync_blizzard_blue_posts(&st).await;
                    } else {
                        sync_blizzard_blue_posts_for_region(&st, &reg_owned).await;
                    }
                });
            }
            (
                StatusCode::OK,
                [
                    (
                        header::CACHE_CONTROL,
                        "public, max-age=120, stale-while-revalidate=300",
                    ),
                    (HeaderName::from_static("x-liteforge-db"), "postgres"),
                ],
                Json(NewsFeedResponse {
                    flavor: flavor.to_string(),
                    region: region.to_string(),
                    total,
                    posts,
                }),
            )
        }
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::CACHE_CONTROL, "no-store"),
                (HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(NewsFeedResponse {
                flavor: flavor.to_string(),
                region: region.to_string(),
                total: 0,
                posts: Vec::new(),
            }),
        ),
    }
}

pub async fn get_news_post_detail(
    State(state): State<Arc<AppState>>,
    AxumPath(id_or_slug): AxumPath<String>,
) -> impl IntoResponse {
    let clean = id_or_slug.trim();
    let region_hint = if clean.starts_with("eu-") {
        Some("eu")
    } else {
        None
    };
    let parsed_id: Option<i64> = clean
        .parse::<i64>()
        .ok()
        .or_else(|| clean.rsplit('-').next().and_then(|tail| tail.parse::<i64>().ok()));

    let clean_owned = clean.to_string();
    let row_opt =
        crate::pg_queries::get_news_post_detail(parsed_id, region_hint, &clean_owned).await;

    let Some((summary, mut body_html, related)) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            [
                (header::CACHE_CONTROL, "no-store"),
                (HeaderName::from_static("x-liteforge-db"), "postgres"),
            ],
            Json(serde_json::json!({ "error": "Blue post not found" })),
        )
            .into_response();
    };

    if body_html.trim().is_empty() {
        body_html = format!("<p>{}</p>", summary.excerpt);
        let st = state.clone();
        let pid = summary.post_id;
        let reg = summary.region.clone();
        let title = summary.title.clone();
        let badge = summary.badge.clone();
        let excerpt = summary.excerpt.clone();
        let author = summary.author_name.clone();
        let src_url = summary.source_url.clone();
        tokio::spawn(async move {
            let fetched = if pid >= BLIZZARD_NEWS_POST_ID_OFFSET && src_url.starts_with("https://")
            {
                fetch_blizzard_news_body_html(&st.http, &reg, &src_url).await
            } else {
                fetch_single_post_cooked(&st.http, &reg, pid).await
            };
            if let Some(fresh_html) = fetched {
                let hash = compute_news_content_hash(&title, &badge, &excerpt, &fresh_html, &author);
                let _ = crate::pg_queries::update_news_body_html(
                    &reg,
                    pid,
                    &fresh_html,
                    &hash,
                    now_secs(),
                )
                .await;
            }
        });
    }
    body_html = sanitize_blue_post_html(&summary.region, &body_html);

    (
        StatusCode::OK,
        [
            (
                header::CACHE_CONTROL,
                "public, max-age=120, stale-while-revalidate=300",
            ),
            (HeaderName::from_static("x-liteforge-db"), "postgres"),
        ],
        Json(NewsPostDetail {
            post: summary,
            body_html,
            related,
        }),
    )
        .into_response()
}

// ============================================================================
// RSS 2.0 News Feeds (`GET /rss.xml`, `/api/v1/news/rss.xml`, `/{flavor}/rss.xml`)
// ============================================================================

pub fn render_rss_xml(
    flavor: &str,
    region: &str,
    self_url: &str,
    articles: &[(NewsPostSummary, String, String)],
) -> String {
    let reg_label = match region {
        "eu" => "EU",
        "all" => "US & EU",
        _ => "US",
    };
    let channel_title = format!(
        "LiteForge — {} ({}) Blue Tracker & News",
        flavor_label(flavor),
        reg_label
    );
    let channel_link = if flavor == "all" {
        format!("{}/", PUBLIC_SITE_BASE)
    } else {
        format!("{}/{}", PUBLIC_SITE_BASE, flavor_url_slug(flavor))
    };
    let last_build = articles
        .first()
        .map(|(p, _, _)| p.updated_at.max(p.published_at))
        .unwrap_or_else(now_secs);

    let mut xml = String::with_capacity(4096 + articles.len() * 768);
    xml.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    xml.push('\n');
    xml.push_str(
        r#"<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:content="http://purl.org/rss/1.0/modules/content/" xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
    );
    xml.push_str("\n  <channel>\n");
    xml.push_str(&format!("    <title>{}</title>\n", xml_escape(&channel_title)));
    xml.push_str(&format!("    <link>{}</link>\n", xml_escape(&channel_link)));
    xml.push_str(&format!(
        "    <description>Official World of Warcraft Blue Posts, hotfixes, and patch notes for {} ({}). One item per news article, updated in place as threads evolve.</description>\n",
        xml_escape(flavor_label(flavor)),
        xml_escape(reg_label),
    ));
    xml.push_str("    <language>en-us</language>\n");
    xml.push_str(&format!(
        "    <lastBuildDate>{}</lastBuildDate>\n",
        format_rfc2822_utc(last_build)
    ));
    xml.push_str(&format!(
        "    <atom:link href=\"{}\" rel=\"self\" type=\"application/rss+xml\" />\n",
        xml_escape(self_url)
    ));
    xml.push_str("    <ttl>10</ttl>\n");

    for (post, body_html, _hash) in articles {
        let article_url = format!(
            "{}/{}/news/{}",
            PUBLIC_SITE_BASE,
            flavor_url_slug(&post.flavor),
            post.slug
        );
        // Stable per-article GUID so RSS readers update the same item when a thread evolves
        let guid = format!("liteforge-news:{}:topic:{}", post.region, post.topic_id);
        let eff_ts = post.updated_at.max(post.published_at);
        let desc = if post.excerpt.trim().is_empty() {
            post.title.clone()
        } else {
            post.excerpt.clone()
        };
        let encoded_html = if !body_html.trim().is_empty() {
            sanitize_blue_post_html(&post.region, body_html)
        } else {
            format!("<p>{}</p>", xml_escape(&desc))
        };

        xml.push_str("    <item>\n");
        xml.push_str(&format!("      <title>{}</title>\n", xml_escape(&post.title)));
        xml.push_str(&format!("      <link>{}</link>\n", xml_escape(&article_url)));
        xml.push_str(&format!(
            "      <guid isPermaLink=\"false\">{}</guid>\n",
            xml_escape(&guid)
        ));
        xml.push_str(&format!(
            "      <pubDate>{}</pubDate>\n",
            format_rfc2822_utc(eff_ts)
        ));
        xml.push_str(&format!(
            "      <dc:creator>{}</dc:creator>\n",
            xml_escape(&post.author_name)
        ));
        xml.push_str(&format!(
            "      <category>{}</category>\n",
            xml_escape(&post.badge)
        ));
        xml.push_str(&format!(
            "      <category>{}</category>\n",
            xml_escape(&post.region.to_ascii_uppercase())
        ));
        xml.push_str(&format!(
            "      <description>{}</description>\n",
            xml_escape(&desc)
        ));
        xml.push_str(&format!(
            "      <content:encoded><![CDATA[{}]]></content:encoded>\n",
            cdata_safe(&encoded_html)
        ));
        if !post.source_url.is_empty() {
            xml.push_str(&format!(
                "      <comments>{}</comments>\n",
                xml_escape(&post.source_url)
            ));
        }
        xml.push_str("    </item>\n");
    }

    xml.push_str("  </channel>\n</rss>\n");
    xml
}

async fn build_rss_response(
    flavor: &str,
    region: &str,
    badge: &str,
    limit: i64,
    self_path: &str,
) -> impl IntoResponse {
    let articles = crate::pg_queries::list_latest_news_articles(
        region == "all",
        region,
        flavor == "all",
        flavor,
        badge,
        limit,
    )
    .await
    .unwrap_or_default();

    let self_url = format!("{}{}", PUBLIC_SITE_BASE, self_path);
    let xml = render_rss_xml(flavor, region, &self_url, &articles);

    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/rss+xml; charset=utf-8",
            ),
            (
                header::CACHE_CONTROL,
                "public, max-age=120, stale-while-revalidate=300",
            ),
        ],
        xml,
    )
}

pub async fn serve_news_rss(Query(q): Query<ListNewsQuery>) -> impl IntoResponse {
    let flavor = normalize_news_flavor(q.flavor.as_deref());
    let region = normalize_news_region(q.region.as_deref());
    let badge = q
        .badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .unwrap_or("");
    let limit = q.limit.unwrap_or(30).clamp(1, 60) as i64;
    let self_path = format!("/api/v1/news/rss.xml?flavor={}&region={}", flavor, region);
    build_rss_response(flavor, region, badge, limit, &self_path).await
}

pub async fn serve_flavor_news_rss(
    AxumPath(flavor_param): AxumPath<String>,
    Query(q): Query<ListNewsQuery>,
) -> impl IntoResponse {
    let flavor = normalize_news_flavor(Some(&flavor_param));
    let region = normalize_news_region(q.region.as_deref());
    let badge = q
        .badge
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .unwrap_or("");
    let limit = q.limit.unwrap_or(30).clamp(1, 60) as i64;
    let self_path = format!("/{}/rss.xml?region={}", flavor_url_slug(flavor), region);
    build_rss_response(flavor, region, badge, limit, &self_path).await
}

// ============================================================================
// Native Discord Channel News Webhook Sync (1 message/article, PATCH in place)
// ============================================================================

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordNewsFeedView {
    pub id: i64,
    pub name: String,
    pub flavor: String,
    pub region: String,
    pub webhook_masked: String,
    pub enabled: bool,
    pub delivery_count: i64,
    pub last_synced_at: i64,
    pub last_error: String,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateDiscordNewsFeedRequest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub flavor: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    pub webhook_url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDiscordNewsFeedRequest {
    pub name: Option<String>,
    pub flavor: Option<String>,
    pub region: Option<String>,
    pub webhook_url: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone)]
struct DiscordNewsFeedRow {
    id: i64,
    flavor: String,
    region: String,
    webhook_url: String,
}

fn mask_discord_webhook(url: &str) -> String {
    let u = url.trim();
    if u.is_empty() {
        return String::new();
    }
    if let Some((prefix, _)) = u.rsplit_once('/') {
        format!("{prefix}/••••••")
    } else {
        "••••••".into()
    }
}

fn build_discord_news_embed_payload(
    post: &NewsPostSummary,
    is_update: bool,
) -> serde_json::Value {
    let article_url = format!(
        "{}/{}/news/{}",
        PUBLIC_SITE_BASE,
        flavor_url_slug(&post.flavor),
        post.slug
    );
    let accent_color: u32 = match post.badge.to_ascii_lowercase().as_str() {
        "hotfixes" => 0xEF4444,
        "patch notes" => 0xD4A853,
        "ptr" => 0xA855F7,
        "developer update" => 0x38BDF8,
        _ => 0x29B6FF,
    };
    let excerpt_clean: String = post.excerpt.trim().chars().take(1200).collect();
    let mut description = if excerpt_clean.is_empty() {
        format!("Read the full update on [LiteForge]({}).", article_url)
    } else if post.excerpt.trim().chars().count() > 1200 {
        format!("{}…", excerpt_clean)
    } else {
        excerpt_clean
    };
    if !post.source_url.is_empty() {
        description.push_str(&format!(
            "\n\n[Read on LiteForge]({}) · [Official Blizzard Forum]({})",
            article_url, post.source_url
        ));
    } else {
        description.push_str(&format!("\n\n[Read on LiteForge]({})", article_url));
    }

    let reg_up = post.region.to_ascii_uppercase();
    let footer_text = if is_update {
        format!(
            "LiteForge · {} · {} · {} · Updated",
            flavor_label(&post.flavor),
            reg_up,
            post.badge
        )
    } else {
        format!(
            "LiteForge · {} · {} · {}",
            flavor_label(&post.flavor),
            reg_up,
            post.badge
        )
    };
    let eff_ts = post.updated_at.max(post.published_at);

    let mut author_obj = serde_json::json!({
        "name": format!("{} ({})", post.author_name, post.author_role),
    });
    if !post.author_avatar.is_empty() {
        author_obj["icon_url"] = serde_json::json!(post.author_avatar);
    }

    serde_json::json!({
        "username": "LiteForge Blue Tracker",
        "allowed_mentions": { "parse": [] },
        "embeds": [
            {
                "title": post.title.chars().take(250).collect::<String>(),
                "url": article_url,
                "description": description,
                "color": accent_color,
                "author": author_obj,
                "footer": { "text": footer_text },
                "timestamp": format_iso8601_utc(eff_ts),
            }
        ]
    })
}

async fn sync_single_discord_news_feed(
    state: &Arc<AppState>,
    feed: &DiscordNewsFeedRow,
) -> (usize, usize, Option<String>) {
    let Some(client) = crate::pg::get_client().await else {
        return (0, 0, Some("Database unavailable".into()));
    };

    let articles = crate::pg_queries::list_latest_news_articles(
        feed.region == "all",
        &feed.region,
        feed.flavor == "all",
        &feed.flavor,
        "",
        15,
    )
    .await
    .unwrap_or_default();

    if articles.is_empty() {
        let now = now_secs();
        let _ = client
            .execute(
                "UPDATE news_discord_feeds SET last_synced_at = $2, last_error = '' WHERE id = $1",
                &[&feed.id, &now],
            )
            .await;
        return (0, 0, None);
    }

    // Load existing deliveries for this feed so we know which articles to POST vs PATCH in place.
    let existing_rows = client
        .query(
            "SELECT article_key, discord_message_id, content_hash
             FROM news_discord_deliveries
             WHERE feed_id = $1",
            &[&feed.id],
        )
        .await
        .unwrap_or_default();
    let is_first_sync = existing_rows.is_empty();
    let mut existing: std::collections::HashMap<String, (String, String)> =
        std::collections::HashMap::with_capacity(existing_rows.len());
    for r in existing_rows {
        existing.insert(r.get(0), (r.get(1), r.get(2)));
    }

    // On first sync for a brand-new feed, cap initial posts to the 3 newest articles so we
    // don't flood the Discord channel with historical posts. Afterwards, check all 15 recent.
    let mut candidates: Vec<&(NewsPostSummary, String, String)> = if is_first_sync {
        articles.iter().take(3).collect()
    } else {
        articles.iter().collect()
    };
    // Post oldest-to-newest so channel chronological order matches publication order.
    candidates.reverse();

    let webhook_base = feed.webhook_url.trim().trim_end_matches('/');
    let mut posted = 0usize;
    let mut edited = 0usize;
    let mut last_err: Option<String> = None;

    for (post, body_html, stored_hash) in candidates {
        let article_key = format!("{}:topic:{}", post.region, post.topic_id);
        let eff_hash = if stored_hash.trim().is_empty() {
            compute_news_content_hash(
                &post.title,
                &post.badge,
                &post.excerpt,
                body_html,
                &post.author_name,
            )
        } else {
            stored_hash.clone()
        };

        if let Some((msg_id, prev_hash)) = existing.get(&article_key) {
            if prev_hash == &eff_hash {
                continue;
            }
            // Article changed: PATCH the existing Discord message in place!
            let patch_url = format!("{}/messages/{}", webhook_base, msg_id);
            let payload = build_discord_news_embed_payload(post, true);
            match state.http.patch(&patch_url).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let now = now_secs();
                    let _ = client
                        .execute(
                            "UPDATE news_discord_deliveries
                             SET post_id = $3, content_hash = $4, updated_at = $5
                             WHERE feed_id = $1 AND article_key = $2",
                            &[&feed.id, &article_key, &post.post_id, &eff_hash, &now],
                        )
                        .await;
                    edited += 1;
                }
                Ok(resp) if resp.status() == StatusCode::NOT_FOUND => {
                    // Message was manually deleted in Discord — drop delivery row so it isn't retried endlessly.
                    let _ = client
                        .execute(
                            "DELETE FROM news_discord_deliveries WHERE feed_id = $1 AND article_key = $2",
                            &[&feed.id, &article_key],
                        )
                        .await;
                }
                Ok(resp) => {
                    last_err = Some(format!("Discord PATCH HTTP {}", resp.status().as_u16()));
                    break;
                }
                Err(e) => {
                    last_err = Some(format!("Discord PATCH error: {}", e));
                    break;
                }
            }
        } else {
            // Brand new article: POST 1 message with `?wait=true` and persist its Discord message ID.
            let post_url = format!("{}?wait=true", webhook_base);
            let payload = build_discord_news_embed_payload(post, false);
            match state.http.post(&post_url).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(body_json) = resp.json::<serde_json::Value>().await {
                        if let Some(msg_id) = body_json.get("id").and_then(|v| v.as_str()) {
                            let now = now_secs();
                            let _ = client
                                .execute(
                                    "INSERT INTO news_discord_deliveries (
                                        feed_id, article_key, post_id, discord_message_id,
                                        content_hash, posted_at, updated_at
                                     ) VALUES ($1,$2,$3,$4,$5,$6,$6)
                                     ON CONFLICT (feed_id, article_key) DO UPDATE SET
                                        post_id = EXCLUDED.post_id,
                                        discord_message_id = EXCLUDED.discord_message_id,
                                        content_hash = EXCLUDED.content_hash,
                                        updated_at = EXCLUDED.updated_at",
                                    &[
                                        &feed.id,
                                        &article_key,
                                        &post.post_id,
                                        &msg_id,
                                        &eff_hash,
                                        &now,
                                    ],
                                )
                                .await;
                            posted += 1;
                        }
                    }
                }
                Ok(resp) => {
                    last_err = Some(format!("Discord POST HTTP {}", resp.status().as_u16()));
                    break;
                }
                Err(e) => {
                    last_err = Some(format!("Discord POST error: {}", e));
                    break;
                }
            }
        }

        // Polite pacing for Discord webhook rate limits
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }

    let now = now_secs();
    let err_str = last_err.as_deref().unwrap_or("");
    let _ = client
        .execute(
            "UPDATE news_discord_feeds SET last_synced_at = $2, last_error = $3 WHERE id = $1",
            &[&feed.id, &now, &err_str],
        )
        .await;

    (posted, edited, last_err)
}

pub async fn sync_all_discord_news_feeds(state: &Arc<AppState>) {
    let Some(client) = crate::pg::get_client().await else {
        return;
    };
    let rows = client
        .query(
            "SELECT id, flavor, region, webhook_url
             FROM news_discord_feeds
             WHERE enabled = TRUE
             ORDER BY id ASC
             LIMIT 100",
            &[],
        )
        .await
        .unwrap_or_default();

    for r in rows {
        let feed = DiscordNewsFeedRow {
            id: r.get(0),
            flavor: r.get(1),
            region: r.get(2),
            webhook_url: r.get(3),
        };
        if !crate::guild_ops::is_valid_discord_webhook(&feed.webhook_url)
            || feed.webhook_url.trim().is_empty()
        {
            continue;
        }
        let _ = sync_single_discord_news_feed(state, &feed).await;
    }
}

pub async fn list_my_discord_news_feeds(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to manage Discord news webhooks." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let rows = client
        .query(
            "SELECT f.id, f.name, f.flavor, f.region, f.webhook_url, f.enabled,
                    f.last_synced_at, f.last_error, f.created_at,
                    COALESCE((SELECT COUNT(*)::BIGINT FROM news_discord_deliveries d WHERE d.feed_id = f.id), 0)
             FROM news_discord_feeds f
             WHERE f.owner_user_id = $1
             ORDER BY f.created_at DESC
             LIMIT 25",
            &[&user.id],
        )
        .await
        .unwrap_or_default();

    let feeds: Vec<DiscordNewsFeedView> = rows
        .into_iter()
        .map(|r| {
            let raw_url: String = r.get(4);
            DiscordNewsFeedView {
                id: r.get(0),
                name: r.get(1),
                flavor: r.get(2),
                region: r.get(3),
                webhook_masked: mask_discord_webhook(&raw_url),
                enabled: r.get(5),
                last_synced_at: r.get(6),
                last_error: r.get(7),
                created_at: r.get(8),
                delivery_count: r.get(9),
            }
        })
        .collect();

    (StatusCode::OK, Json(serde_json::json!({ "feeds": feeds }))).into_response()
}

pub async fn create_discord_news_feed(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateDiscordNewsFeedRequest>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in with Battle.net to connect a Discord channel." })),
        )
            .into_response();
    };
    let webhook_url = req.webhook_url.trim().to_string();
    if webhook_url.is_empty() || !crate::guild_ops::is_valid_discord_webhook(&webhook_url) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Enter a valid Discord webhook URL (https://discord.com/api/webhooks/...)."
            })),
        )
            .into_response();
    }
    let flavor = normalize_news_flavor(req.flavor.as_deref()).to_string();
    let region = normalize_news_region(req.region.as_deref()).to_string();
    let name: String = req.name.trim().chars().take(60).collect();
    let display_name = if name.is_empty() {
        format!("{} ({})", flavor_label(&flavor), region.to_ascii_uppercase())
    } else {
        name
    };

    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let count: i64 = client
        .query_one(
            "SELECT COUNT(*)::BIGINT FROM news_discord_feeds WHERE owner_user_id = $1",
            &[&user.id],
        )
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
    if count >= 10 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Maximum of 10 Discord news webhooks per account." })),
        )
            .into_response();
    }

    let now = now_secs();
    let row = match client
        .query_one(
            "INSERT INTO news_discord_feeds (
                owner_user_id, name, flavor, region, webhook_url, enabled,
                last_synced_at, last_error, created_at, updated_at
             ) VALUES ($1,$2,$3,$4,$5,TRUE,0,'',$6,$6)
             RETURNING id",
            &[&user.id, &display_name, &flavor, &region, &webhook_url, &now],
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed saving feed: {}", crate::pg::fmt_pg_err(&e)) })),
            )
                .into_response();
        }
    };
    let id: i64 = row.get(0);

    // Kick off initial sync immediately in the background
    let st = state.clone();
    let feed_row = DiscordNewsFeedRow {
        id,
        flavor: flavor.clone(),
        region: region.clone(),
        webhook_url: webhook_url.clone(),
    };
    tokio::spawn(async move {
        let _ = sync_single_discord_news_feed(&st, &feed_row).await;
    });

    (
        StatusCode::CREATED,
        Json(serde_json::json!({
            "feed": DiscordNewsFeedView {
                id,
                name: display_name,
                flavor,
                region,
                webhook_masked: mask_discord_webhook(&webhook_url),
                enabled: true,
                delivery_count: 0,
                last_synced_at: 0,
                last_error: String::new(),
                created_at: now,
            }
        })),
    )
        .into_response()
}

pub async fn update_discord_news_feed(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(feed_id): AxumPath<i64>,
    Json(req): Json<UpdateDiscordNewsFeedRequest>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(existing) = client
        .query_opt(
            "SELECT name, flavor, region, webhook_url, enabled
             FROM news_discord_feeds
             WHERE id = $1 AND owner_user_id = $2",
            &[&feed_id, &user.id],
        )
        .await
        .ok()
        .flatten()
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Discord news feed not found." })),
        )
            .into_response();
    };

    let name: String = req
        .name
        .map(|s| s.trim().chars().take(60).collect())
        .filter(|s: &String| !s.is_empty())
        .unwrap_or_else(|| existing.get(0));
    let flavor = req
        .flavor
        .as_deref()
        .map(|s| normalize_news_flavor(Some(s)).to_string())
        .unwrap_or_else(|| existing.get(1));
    let region = req
        .region
        .as_deref()
        .map(|s| normalize_news_region(Some(s)).to_string())
        .unwrap_or_else(|| existing.get(2));
    let webhook_url = match req.webhook_url.as_deref().map(str::trim) {
        Some(u) if !u.is_empty() => {
            if !crate::guild_ops::is_valid_discord_webhook(u) {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "Invalid Discord webhook URL." })),
                )
                    .into_response();
            }
            u.to_string()
        }
        _ => existing.get(3),
    };
    let enabled: bool = req.enabled.unwrap_or_else(|| existing.get(4));
    let now = now_secs();

    let _ = client
        .execute(
            "UPDATE news_discord_feeds
             SET name = $3, flavor = $4, region = $5, webhook_url = $6, enabled = $7, updated_at = $8
             WHERE id = $1 AND owner_user_id = $2",
            &[&feed_id, &user.id, &name, &flavor, &region, &webhook_url, &enabled, &now],
        )
        .await;

    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn delete_discord_news_feed(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(feed_id): AxumPath<i64>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let deleted = client
        .execute(
            "DELETE FROM news_discord_feeds WHERE id = $1 AND owner_user_id = $2",
            &[&feed_id, &user.id],
        )
        .await
        .unwrap_or(0);
    if deleted == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Discord news feed not found." })),
        )
            .into_response();
    }
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}

pub async fn trigger_discord_news_feed_sync(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(feed_id): AxumPath<i64>,
) -> impl IntoResponse {
    let Some(user) = crate::pg_auth::authenticate_headers_pg(&headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Sign in required." })),
        )
            .into_response();
    };
    let client = match crate::pg::require_client().await {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let Some(row) = client
        .query_opt(
            "SELECT id, flavor, region, webhook_url
             FROM news_discord_feeds
             WHERE id = $1 AND owner_user_id = $2",
            &[&feed_id, &user.id],
        )
        .await
        .ok()
        .flatten()
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Discord news feed not found." })),
        )
            .into_response();
    };
    let feed = DiscordNewsFeedRow {
        id: row.get(0),
        flavor: row.get(1),
        region: row.get(2),
        webhook_url: row.get(3),
    };
    let (posted, edited, err) = sync_single_discord_news_feed(&state, &feed).await;
    if let Some(e) = err {
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "posted": posted,
                "edited": edited,
                "error": e
            })),
        )
            .into_response();
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "posted": posted,
            "edited": edited
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_us_and_eu_categories_sanitizes_html_and_renders_rss() {
        assert_eq!(
            classify_flavor_and_category("us", 347, "A Letter From the WoW Forever Team", ""),
            ("forever", "WoW Forever")
        );
        assert_eq!(
            classify_flavor_and_category("us", 355, "Patch 1.60.2 Test Notes", ""),
            ("forever", "WoW Forever PTR")
        );
        assert_eq!(
            classify_flavor_and_category("eu", 360, "Mage Tuning Incoming - 23 December", ""),
            ("forever", "WoW Forever")
        );
        assert_eq!(
            classify_flavor_and_category("eu", 348, "Season 3 Ends on 5 January", ""),
            ("tbc", "Burning Crusade")
        );
        assert_eq!(
            classify_flavor_and_category("eu", 288, "Throne of Thunder Adjustments", ""),
            ("mop", "Mists of Pandaria")
        );
        assert_eq!(
            classify_flavor_and_category("eu", 265, "Classic Era Realm Maintenance", ""),
            ("classic", "Classic Era")
        );
        assert_eq!(
            classify_flavor_and_category("us", 0, "BCCA: Fury of the Sunwell Arrives January 14", ""),
            ("tbc", "Burning Crusade")
        );
        assert_eq!(
            classify_flavor_and_category(
                "us",
                0,
                "The World of Warcraft: Forever Hardcore Ruleset Goes Live February 4",
                ""
            ),
            ("forever", "WoW Forever")
        );
        let blog_html = r#"<article><header>Top</header><section class="blog"><p>Hardcore launches Feb 4!</p><script>bad()</script></section></article>"#;
        let extracted = extract_blizzard_blog_section_html(blog_html).unwrap();
        assert!(extracted.contains("Hardcore launches Feb 4!"));
        assert!(!sanitize_blue_post_html("us", &extracted).contains("<script"));
        assert_eq!(
            classify_post_badge("us", 347, "Hotfixes: December 18, 2026"),
            "Hotfixes"
        );
        assert_eq!(
            classify_post_badge("eu", 367, "Upcoming Testing"),
            "PTR"
        );

        let dirty = r#"<p onclick="evil()">We’re thrilled — “WoW Forever’s” next patch… 🔥 <a href="/t/foo/123" title="Kaivax’s note">Thread</a> <img src="//cdn.blizzard.com/a.png" onerror='hack()'/></p><script>alert(1)</script><a href="javascript:evil()">bad</a>"#;
        let clean_us = sanitize_blue_post_html("us", dirty);
        assert!(!clean_us.contains("<script"));
        assert!(!clean_us.contains("onclick="));
        assert!(!clean_us.contains("onerror="));
        assert!(!clean_us.contains("javascript:"));
        assert!(clean_us.contains("https://us.forums.blizzard.com/en/wow/t/foo/123"));
        assert!(clean_us.contains("https://cdn.blizzard.com/a.png"));

        let clean_eu = sanitize_blue_post_html("eu", dirty);
        assert!(clean_eu.contains("https://eu.forums.blizzard.com/en/wow/t/foo/123"));

        let yt_dirty = r#"<p>Watch the trailer:</p><iframe src="https://www.youtube.com/embed/dQw4w9WgXcQ?rel=0" onload="evil()"></iframe><iframe src="https://evil.example/phish"></iframe>"#;
        let yt_clean = sanitize_blue_post_html("us", yt_dirty);
        assert!(!yt_clean.contains("<iframe"));
        assert!(!yt_clean.contains("evil.example"));
        assert!(yt_clean.contains("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));

        let ts = parse_iso8601_to_unix("2026-12-19T01:26:25.028Z").unwrap();
        assert!(ts > 1_790_000_000);
        assert_eq!(format_rfc2822_utc(0), "Thu, 01 Jan 1970 00:00:00 +0000");

        assert_eq!(
            slugify_news("us", "A Letter From the WoW Forever Team", 31387426),
            "a-letter-from-the-wow-forever-team-31387426"
        );
        assert_eq!(
            slugify_news("eu", "Mage Tuning Incoming - 23 December", 6606019),
            "eu-mage-tuning-incoming-23-december-6606019"
        );
        assert_eq!(
            normalize_avatar_url("eu", "/en/wow/user_avatar/kaivax/{size}/1.png"),
            "https://eu.forums.blizzard.com/en/wow/user_avatar/kaivax/96/1.png"
        );

        let sample = NewsPostSummary {
            post_id: 6606019,
            region: "eu".into(),
            slug: "eu-mage-tuning-incoming-6606019".into(),
            flavor: "forever".into(),
            category_id: 360,
            category_label: "WoW Forever".into(),
            badge: "Developer Update".into(),
            topic_id: 653001,
            post_number: 1,
            title: "Mage Tuning Incoming - 23 December".into(),
            excerpt: "Adjusting Arcane & Fire tuning.".into(),
            has_full_body: true,
            author_name: "Kaivax".into(),
            author_role: "Community Manager".into(),
            author_avatar: String::new(),
            source_url: "https://eu.forums.blizzard.com/en/wow/t/653001/1".into(),
            reply_count: 12,
            is_pinned: false,
            published_at: 1797960000,
            updated_at: 1797963600,
        };
        let rss = render_rss_xml(
            "forever",
            "eu",
            "https://lite-forge.app/forever/rss.xml?region=eu",
            &[(sample, "<p>Adjusting Arcane &amp; Fire tuning.</p>".into(), "abc".into())],
        );
        assert!(rss.contains("<rss version=\"2.0\""));
        assert!(rss.contains("<guid isPermaLink=\"false\">liteforge-news:eu:topic:653001</guid>"));
        assert!(rss.contains("https://lite-forge.app/forever/news/eu-mage-tuning-incoming-6606019"));
        assert!(rss.contains("WoW Forever (EU) Blue Tracker &amp; News"));
    }
}
