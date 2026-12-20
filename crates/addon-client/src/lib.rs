use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const WOW_CF_GAME_ID: u32 = 1;
pub const CF_UPSTREAM_API_BASE: &str = "https://api.curseforge.com";
pub const DEFAULT_MIRROR_CF_BASE: &str = "https://liteforge-market.fly.dev/api/v1/cf";

/// Resolve the LiteForge self-hosted addon mirror base URL (`/api/v1/cf`).
/// Checks `LITEFORGE_CF_MIRROR_URL` (override) and falls back to `DEFAULT_MIRROR_CF_BASE`.
pub fn resolve_mirror_cf_base() -> String {
    std::env::var("LITEFORGE_CF_MIRROR_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_MIRROR_CF_BASE.to_string())
}

/// Resolve the upstream CurseForge API base URL (`https://api.curseforge.com`).
pub fn resolve_cf_upstream_base() -> String {
    std::env::var("CURSEFORGE_API_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| CF_UPSTREAM_API_BASE.to_string())
}

/// Minimal percent-encoder for URL query parameters (avoids pulling an extra crate).
pub fn encode_query_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Enforce HTTPS for upstream download URLs (except when explicitly pointed at a local test server).
pub fn is_allowed_upstream_url(url: &str, api_base: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return true;
    }
    let base_lower = api_base.to_ascii_lowercase();
    (base_lower.starts_with("http://127.0.0.1") || base_lower.starts_with("http://localhost"))
        && (lower.starts_with("http://127.0.0.1") || lower.starts_with("http://localhost"))
}

/// Extract a CurseForge WoW addon slug from a full URL like
/// `https://www.curseforge.com/wow/addons/leatrix-plus/files`.
pub fn parse_curseforge_slug(raw: &str) -> Option<String> {
    let lower = raw.trim().to_ascii_lowercase();
    let idx = lower.find("curseforge.com/wow/addons/")?;
    let rest = &lower[idx + "curseforge.com/wow/addons/".len()..];
    let slug = rest.split(['/', '?', '#']).next()?.trim();
    if slug.is_empty() {
        None
    } else {
        Some(slug.to_string())
    }
}

/// Map CurseForge `gameVersionTypeId` to canonical LiteForge flavor slugs.
pub fn map_cf_game_version_type_to_flavor(type_id: u64) -> Option<&'static str> {
    match type_id {
        517 => Some("retail"),
        67408 => Some("classic_era"),
        73246 => Some("mop_classic"),
        73713 => Some("tbc_classic"),
        79434 => Some("cataclysm"),
        77522 => Some("classic_era"),
        _ => None,
    }
}

/// Shared normalized addon metadata used by server indexing and desktop clients.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedAddonMeta {
    pub mod_id: i64,
    #[serde(default = "default_cf_provider")]
    pub provider: String,
    #[serde(default)]
    pub external_id: String,
    #[serde(default)]
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub flavors: Vec<String>,
    #[serde(default)]
    pub download_count: i64,
    pub thumbnail_url: Option<String>,
    pub website_url: Option<String>,
    pub latest_version: Option<String>,
    pub latest_file_id: Option<i64>,
    pub last_updated: Option<String>,
}

fn default_cf_provider() -> String {
    "curseforge".to_string()
}

/// Convert a raw CurseForge v1 mod JSON object into a normalized `NormalizedAddonMeta`.
pub fn parse_cf_mod_to_normalized(val: &serde_json::Value) -> Option<NormalizedAddonMeta> {
    let mod_id = val.get("id")?.as_i64()?;
    let name = val.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let slug = val
        .get("slug")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let summary = val
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let download_count = val
        .get("downloadCount")
        .and_then(|v| v.as_i64())
        .or_else(|| val.get("downloadCount").and_then(|v| v.as_f64()).map(|f| f as i64))
        .unwrap_or(0);

    let author = val
        .get("authors")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("")
        .to_string();

    let categories: Vec<String> = val
        .get("categories")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|c| c.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut flavor_set: HashSet<String> = HashSet::new();
    let mut latest_file_id: Option<i64> = None;
    let mut latest_version: Option<String> = None;

    if let Some(files) = val.get("latestFilesIndexes").and_then(|v| v.as_array()) {
        for f in files {
            if latest_file_id.is_none() {
                latest_file_id = f.get("fileId").and_then(|v| v.as_i64());
                latest_version = f
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
            }
            if let Some(tid) = f.get("gameVersionTypeId").and_then(|v| v.as_u64()) {
                if let Some(fl) = map_cf_game_version_type_to_flavor(tid) {
                    flavor_set.insert(fl.to_string());
                }
            }
        }
    }
    if latest_file_id.is_none() {
        if let Some(files) = val.get("latestFiles").and_then(|v| v.as_array()) {
            if let Some(f) = files.first() {
                latest_file_id = f.get("id").and_then(|v| v.as_i64());
                latest_version = f
                    .get("displayName")
                    .or_else(|| f.get("fileName"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
            }
        }
    }

    let mut flavors: Vec<String> = flavor_set.into_iter().collect();
    flavors.sort();

    let thumbnail_url = val
        .get("logo")
        .and_then(|l| l.get("thumbnailUrl"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());
    let website_url = val
        .get("links")
        .and_then(|l| l.get("websiteUrl"))
        .and_then(|u| u.as_str())
        .map(|s| s.to_string());
    let last_updated = val
        .get("dateModified")
        .and_then(|d| d.as_str())
        .map(|s| s.to_string());

    Some(NormalizedAddonMeta {
        mod_id,
        provider: "curseforge".to_string(),
        external_id: mod_id.to_string(),
        slug,
        name,
        author,
        summary,
        categories,
        flavors,
        download_count,
        thumbnail_url,
        website_url,
        latest_version,
        latest_file_id,
        last_updated,
    })
}

// ============================================================================
// CurseForge-Compatible Wire Types (Shared between Server `/api/v1/cf/*` & Desktop)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatCategory {
    pub id: u32,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatAuthor {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatLogo {
    pub thumbnail_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatLinks {
    pub website_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatFileIndex {
    pub game_version: String,
    pub file_id: i64,
    pub filename: String,
    pub release_type: i64,
    pub game_version_type_id: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatMod {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub summary: String,
    pub download_count: i64,
    #[serde(default)]
    pub authors: Vec<CfCompatAuthor>,
    #[serde(default)]
    pub categories: Vec<CfCompatCategory>,
    pub logo: Option<CfCompatLogo>,
    pub links: Option<CfCompatLinks>,
    pub date_modified: Option<String>,
    #[serde(default)]
    pub latest_files_indexes: Vec<CfCompatFileIndex>,
    #[serde(default)]
    pub search_score: f32,
    #[serde(default = "default_cf_provider")]
    pub provider: String,
    #[serde(default)]
    pub mirrored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfCompatPagination {
    pub index: usize,
    pub page_size: usize,
    pub result_count: usize,
    pub total_count: usize,
}

// ============================================================================
// URL Builders for Both Mirror (`/api/v1/cf`) & Upstream (`api.curseforge.com/v1`)
// ============================================================================

pub fn cf_search_url(base: &str, search_filter: &str, flavor: &str, index: usize, page_size: usize) -> String {
    let clean = base.trim_end_matches('/');
    let mut url = format!(
        "{clean}/mods/search?gameId={WOW_CF_GAME_ID}&index={index}&pageSize={page_size}&sortField=2&sortOrder=desc"
    );
    let sf = search_filter.trim();
    if !sf.is_empty() {
        url.push_str("&searchFilter=");
        url.push_str(&encode_query_component(sf));
    }
    let fl = flavor.trim();
    if !fl.is_empty() {
        url.push_str("&flavor=");
        url.push_str(&encode_query_component(fl));
    }
    url
}

pub fn cf_mod_url(base: &str, mod_id: i64) -> String {
    format!("{}/mods/{}", base.trim_end_matches('/'), mod_id)
}

pub fn cf_mods_batch_url(base: &str) -> String {
    format!("{}/mods", base.trim_end_matches('/'))
}

pub fn cf_fingerprints_url(base: &str, game_id: u32) -> String {
    format!("{}/fingerprints/{}", base.trim_end_matches('/'), game_id)
}

pub fn cf_mirror_download_url(mirror_base: &str, mod_id: i64, file_id: i64) -> String {
    format!(
        "{}/mods/{}/files/{}/download",
        mirror_base.trim_end_matches('/'),
        mod_id,
        file_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_curseforge_mod_and_slug_and_flavor_mapping() {
        assert_eq!(
            parse_curseforge_slug("https://www.curseforge.com/wow/addons/leatrix-plus/files"),
            Some("leatrix-plus".to_string())
        );
        assert_eq!(map_cf_game_version_type_to_flavor(67408), Some("classic_era"));
        assert_eq!(map_cf_game_version_type_to_flavor(517), Some("retail"));

        let raw = serde_json::json!({
            "id": 9942,
            "name": "Questie",
            "slug": "questie",
            "summary": "Standalone Classic QuestHelper",
            "downloadCount": 42000000,
            "authors": [{ "name": "AeroScripts" }],
            "categories": [{ "name": "Quests & Leveling" }],
            "latestFilesIndexes": [
                { "fileId": 88101, "filename": "Questie-v10.5.0.zip", "gameVersionTypeId": 67408 },
                { "fileId": 88102, "filename": "Questie-v10.5.0-tbc.zip", "gameVersionTypeId": 73713 }
            ]
        });
        let norm = parse_cf_mod_to_normalized(&raw).unwrap();
        assert_eq!(norm.mod_id, 9942);
        assert_eq!(norm.author, "AeroScripts");
        assert_eq!(norm.flavors, vec!["classic_era", "tbc_classic"]);
        assert_eq!(norm.latest_file_id, Some(88101));
    }

    #[test]
    fn builds_mirror_urls_and_enforces_https() {
        assert_eq!(
            cf_mirror_download_url("https://liteforge-market.fly.dev/api/v1/cf/", 123, 456),
            "https://liteforge-market.fly.dev/api/v1/cf/mods/123/files/456/download"
        );
        assert!(cf_search_url(DEFAULT_MIRROR_CF_BASE, "bags & bank", "forever", 0, 20)
            .contains("searchFilter=bags%20%26%20bank"));
        assert!(is_allowed_upstream_url(
            "https://edge.forgecdn.net/files/123/addon.zip",
            CF_UPSTREAM_API_BASE
        ));
        assert!(!is_allowed_upstream_url(
            "http://edge.forgecdn.net/files/123/addon.zip",
            CF_UPSTREAM_API_BASE
        ));
        assert!(is_allowed_upstream_url(
            "http://127.0.0.1:9999/addon.zip",
            "http://127.0.0.1:9999"
        ));
    }
}
