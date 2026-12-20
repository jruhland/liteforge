use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

use crate::AppState;

const DEFAULT_PUBLIC_ORIGIN: &str = "https://liteforge.gg";

fn resolve_public_origin(headers: &HeaderMap) -> String {
    if let Ok(v) = std::env::var("LITEFORGE_PUBLIC_ORIGIN") {
        let trimmed = v.trim().trim_end_matches('/');
        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
            return trimmed.to_string();
        }
    }
    if let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        let host = host.trim();
        if !host.is_empty() && !host.contains('/') && !host.contains(' ') {
            let proto = headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(',').next().unwrap_or("https").trim())
                .unwrap_or("https");
            let scheme = if proto == "http" && (host.starts_with("127.0.0.1") || host.starts_with("localhost")) {
                "http"
            } else {
                "https"
            };
            return format!("{}://{}", scheme, host);
        }
    }
    DEFAULT_PUBLIC_ORIGIN.to_string()
}

fn xml_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn flavor_to_slug(flavor: &str) -> &'static str {
    match flavor.trim().to_ascii_lowercase().as_str() {
        "forever" => "forever",
        "retail" | "mainline" => "retail",
        "classic" | "classic_era" | "era" | "tbc" | "tbc_classic" | "cataclysm" | "mop" | "mop_classic" => "classic",
        _ => "forever",
    }
}

pub fn build_robots_txt(origin: &str) -> String {
    format!(
        "User-agent: *\n\
Allow: /\n\
Allow: /forever\n\
Allow: /classic\n\
Allow: /retail\n\
Allow: /addons\n\
Allow: /guilds\n\
Allow: /api/v1/og/\n\
Disallow: /api/v1/auth/\n\
Disallow: /api/v1/wtf/\n\
Disallow: /api/v1/upload\n\
Disallow: /_serverFn\n\
\n\
# Explicitly welcome AI search & retrieval crawlers\n\
User-agent: OAI-SearchBot\n\
Allow: /\n\
\n\
User-agent: GPTBot\n\
Allow: /\n\
\n\
User-agent: PerplexityBot\n\
Allow: /\n\
\n\
User-agent: ClaudeBot\n\
Allow: /\n\
\n\
User-agent: Google-Extended\n\
Allow: /\n\
\n\
Sitemap: {origin}/sitemap.xml\n"
    )
}

pub fn build_llms_txt(origin: &str) -> String {
    format!(
        "# LiteForge\n\
\n\
> World of Warcraft Blue Post tracker, crowdsourced Codex encyclopedia, Armory, Raid Logs with Boss Room Replays, Class Builds & Rotations, Interactive Maps, and Desktop Addon Manager.\n\
\n\
LiteForge supports multiple WoW game flavors under clean URL slugs: `/forever` (WoW Forever), `/classic` (Classic Era / Anniversary / Progression), and `/retail` (Modern WoW).\n\
\n\
## Core Sections\n\
\n\
- [News & Blue Post Tracker]({origin}/): Mirrored Blizzard developer Blue Posts categorized by game flavor.\n\
- [WoW Forever Codex]({origin}/forever/codex): Crowdsourced items (with patch revision history), quests (with chain trees), spells, NPCs, drop rates (Wilson 95% confidence intervals), and game objects.\n\
- [Classic Codex]({origin}/classic/codex): Classic items, quests, spells, NPCs, and drop rates.\n\
- [Retail Codex]({origin}/retail/codex): Retail items, quests, spells, NPCs, and drop rates.\n\
- [Class Builds & Rotations]({origin}/forever/guides): Opinionated leveling specs, openers, core rotations, train-vs-skip lists, and dungeon/raid encounter guides.\n\
- [Interactive Zone Maps & Rare Finder]({origin}/forever/maps): Multi-floor dungeon & zone maps with rare spawns, bosses, and notable drops.\n\
- [Armory & Talent Planner]({origin}/forever/armory): Character gear, stats, talent builds, and shareable build links.\n\
- [Raid Logs & Boss Replays]({origin}/forever/logs): Combat log analysis, parse percentiles, speedrun leaderboards, boss room replays, and dungeon run-line minimaps.\n\
- [Guild Progression Rankings]({origin}/forever/guilds): Guild kill rankings, rosters, loot council, and raid event hubs.\n\
- [Auction House Market]({origin}/forever/market): 30-day OHLC buyout candles integrated with Codex item pages.\n\
- [Addon Catalog]({origin}/addons): Searchable WoW addon directory.\n\
- [Community Packs]({origin}/forever/packs): Shared addon and leveling route packs.\n\
\n\
## Public APIs\n\
\n\
- `{origin}/sitemap.xml` — Dynamic XML sitemap covering core routes, Blue Posts, Codex entities, and Guild hubs.\n\
- `{origin}/api/v1/news` — Latest mirrored Blizzard Blue Posts (JSON).\n\
- `{origin}/api/v1/db/stats` — Codex entity counts per game flavor (JSON).\n\
- `{origin}/api/v1/og/codex/{{flavor}}/{{kind}}/{{id}}.png` — Rich 1200x630 OpenGraph PNG tooltip card.\n\
\n\
## Desktop App\n\
\n\
LiteForge Desktop is a fast Tauri-based WoW addon manager with the LiteForge Companion addon suite (Core, Armory, Codex, Cooldowns, Guide, LootCouncil).\n"
    )
}

pub async fn get_robots_txt(headers: HeaderMap) -> Response {
    let origin = resolve_public_origin(&headers);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        build_robots_txt(&origin),
    )
        .into_response()
}

pub async fn get_llms_txt(headers: HeaderMap) -> Response {
    let origin = resolve_public_origin(&headers);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        build_llms_txt(&origin),
    )
        .into_response()
}

pub async fn get_sitemap_xml(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    let origin = resolve_public_origin(&headers);
    let mut urls: Vec<(String, &'static str, &'static str)> = Vec::with_capacity(512);

    // Core landing & section routes
    urls.push((format!("{origin}/"), "hourly", "1.0"));
    urls.push((format!("{origin}/addons"), "daily", "0.8"));
    urls.push((format!("{origin}/guilds"), "daily", "0.7"));

    for fl in ["forever", "classic", "retail"] {
        urls.push((format!("{origin}/{fl}"), "hourly", "0.9"));
        urls.push((format!("{origin}/{fl}/codex"), "daily", "0.9"));
        urls.push((format!("{origin}/{fl}/guides"), "weekly", "0.8"));
        urls.push((format!("{origin}/{fl}/maps"), "daily", "0.8"));
        urls.push((format!("{origin}/{fl}/armory"), "daily", "0.8"));
        urls.push((format!("{origin}/{fl}/logs"), "daily", "0.8"));
        urls.push((format!("{origin}/{fl}/market"), "hourly", "0.8"));
        urls.push((format!("{origin}/{fl}/guilds"), "daily", "0.7"));
        urls.push((format!("{origin}/{fl}/packs"), "daily", "0.7"));
    }

    // Dynamic News / Blue Posts
    if let Ok(db) = state.db.lock() {
        if let Ok(mut stmt) = db.prepare(
            "SELECT flavor, slug FROM news_posts ORDER BY post_id DESC LIMIT 200",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (fl, slug) in rows.flatten() {
                    if !slug.trim().is_empty() {
                        urls.push((
                            format!("{origin}/{}/news/{}", flavor_to_slug(&fl), slug.trim()),
                            "weekly",
                            "0.7",
                        ));
                    }
                }
            }
        }
        // Public Guild hubs
        if let Ok(mut stmt) = db.prepare(
            "SELECT flavor, slug FROM guilds ORDER BY id DESC LIMIT 100",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for (fl, slug) in rows.flatten() {
                    if !slug.trim().is_empty() {
                        urls.push((
                            format!("{origin}/{}/guild/{}", flavor_to_slug(&fl), slug.trim()),
                            "daily",
                            "0.6",
                        ));
                    }
                }
            }
        }
    }

    // Top Codex items
    if let Ok(cdb) = state.codex_db.lock() {
        if let Ok(mut stmt) = cdb.prepare(
            "SELECT flavor, item_id FROM codex_items ORDER BY item_level DESC, item_id DESC LIMIT 250",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            }) {
                for (fl, id) in rows.flatten() {
                    if id > 0 {
                        urls.push((
                            format!("{origin}/{}/codex/item/{id}", flavor_to_slug(&fl)),
                            "weekly",
                            "0.6",
                        ));
                    }
                }
            }
        }
    }

    let mut xml = String::with_capacity(urls.len() * 120 + 160);
    xml.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    xml.push('\n');
    xml.push_str(r#"<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#);
    xml.push('\n');
    for (loc, changefreq, priority) in urls {
        xml.push_str("  <url><loc>");
        xml.push_str(&xml_escape(&loc));
        xml.push_str("</loc><changefreq>");
        xml.push_str(changefreq);
        xml.push_str("</changefreq><priority>");
        xml.push_str(priority);
        xml.push_str("</priority></url>\n");
    }
    xml.push_str("</urlset>\n");

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        xml,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_robots_and_llms_manifests() {
        let robots = build_robots_txt("https://liteforge.gg");
        assert!(robots.contains("Sitemap: https://liteforge.gg/sitemap.xml"));
        assert!(robots.contains("OAI-SearchBot"));
        assert!(robots.contains("ClaudeBot"));
        assert!(robots.contains("Disallow: /api/v1/auth/"));

        let llms = build_llms_txt("https://liteforge.gg");
        assert!(llms.starts_with("# LiteForge"));
        assert!(llms.contains("https://liteforge.gg/forever/codex"));
        assert!(llms.contains("https://liteforge.gg/sitemap.xml"));
    }

    #[test]
    fn escapes_xml_entities_safely() {
        assert_eq!(
            xml_escape("https://liteforge.gg/?a=1&b=<2>"),
            "https://liteforge.gg/?a=1&amp;b=&lt;2&gt;"
        );
    }
}
