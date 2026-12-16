use crate::models::{AddonDetails, ProviderKind, Screenshot, SearchResult, WowFlavor};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Deserializer};
use std::collections::HashSet;
use std::sync::OnceLock;

fn de_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

const WOWI_FILELIST_URL: &str = "https://api.mmoui.com/v4/game/WOW/filelist.json";
const WOWI_FILEDETAILS_BASE: &str = "https://api.mmoui.com/v4/game/WOW/filedetails";
const TUKUI_API_BASE: &str = "https://api.tukui.org/v1/addon";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WowiEntry {
    pub id: u64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub category_id: u32,
    #[serde(default, deserialize_with = "de_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub author: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub version: String,
    #[serde(default)]
    pub last_update: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub file_info_uri: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub downloads: u64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub game_versions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WowiFileDetail {
    pub id: u64,
    #[serde(default, deserialize_with = "de_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub author: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub version: String,
    pub download_uri: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub description: String,
    #[serde(default)]
    pub last_update: Option<i64>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub images: Vec<WowiImage>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WowiImage {
    #[serde(default, deserialize_with = "de_null_default")]
    pub thumb_url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub image_url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub description: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TukuiEntry {
    pub name: String,
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub web_url: Option<String>,
    #[serde(default)]
    pub small_desc: Option<String>,
    #[serde(default)]
    pub desc: Option<String>,
    #[serde(default)]
    pub last_update: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub patch: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct PackagerReleaseJson {
    #[serde(default)]
    releases: Vec<PackagerReleaseEntry>,
}

#[derive(Debug, Deserialize)]
struct PackagerReleaseEntry {
    filename: String,
    #[serde(default)]
    nolib: bool,
    #[serde(default)]
    metadata: Vec<PackagerMetadata>,
}

#[derive(Debug, Deserialize)]
struct PackagerMetadata {
    flavor: String,
}

pub async fn fetch_wowi_catalog(http: &Client) -> Result<Vec<WowiEntry>, String> {
    let resp = http
        .get(WOWI_FILELIST_URL)
        .header("User-Agent", "LiteForge/0.1")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| "Could not reach WoWInterface right now.".to_string())?;

    if !resp.status().is_success() {
        return Err("WoWInterface is temporarily unavailable.".to_string());
    }

    resp.json::<Vec<WowiEntry>>()
        .await
        .map_err(|_| "Received an unexpected catalog response from WoWInterface.".to_string())
}

pub async fn fetch_wowi_file_detail(http: &Client, id: &str) -> Result<WowiFileDetail, String> {
    let url = format!("{}/{}.json", WOWI_FILEDETAILS_BASE, id);
    let resp = http
        .get(&url)
        .header("User-Agent", "LiteForge/0.1")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| "Could not reach WoWInterface to load addon details.".to_string())?;

    if !resp.status().is_success() {
        return Err("Could not load addon details from WoWInterface.".to_string());
    }

    let mut list: Vec<WowiFileDetail> = resp
        .json()
        .await
        .map_err(|_| "Received invalid addon details from WoWInterface.".to_string())?;
    list.pop()
        .ok_or_else(|| "Addon was not found on WoWInterface.".to_string())
}

pub fn wowi_category_name(id: u32) -> Option<&'static str> {
    match id {
        17 | 27 => Some("UI"),
        18 => Some("Quests"),
        19 => Some("Action Bars"),
        20 => Some("Bags & Inventory"),
        21 => Some("Unit Frames"),
        22 => Some("Buffs & Debuffs"),
        24 => Some("Map & Minimap"),
        25 => Some("Combat"),
        26 => Some("Boss Encounters"),
        40 => Some("Professions"),
        112 => Some("Casting Bars"),
        160 => Some("Classic"),
        _ => None,
    }
}

fn clean_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn search_wowi_catalog(
    catalog: &[WowiEntry],
    query: &str,
    flavor: WowFlavor,
    category_ids: &[u32],
    sort_field: u32,
    page: u32,
    installed_ids: &HashSet<String>,
) -> Vec<SearchResult> {
    let q = query.trim().to_ascii_lowercase();
    let q_alnum = clean_alnum(&q);
    let q_tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();

    let mut matches: Vec<(&WowiEntry, u8)> = catalog
        .iter()
        .filter_map(|e| {
            let flavor_ok = flavor.patch_prefixes().is_empty()
                || e.game_versions.iter().any(|v| flavor.matches_game_version(v));
            let cat_ok = category_ids.is_empty() || category_ids.contains(&e.category_id);
            if !flavor_ok || !cat_ok {
                return None;
            }
            if q.is_empty() {
                return Some((e, 0));
            }
            let title_low = e.title.to_ascii_lowercase();
            let title_alnum = clean_alnum(&e.title);
            let author_low = e.author.to_ascii_lowercase();

            let rank = if title_low == q || (!q_alnum.is_empty() && title_alnum == q_alnum) {
                0
            } else if title_low.starts_with(&q)
                || (!q_alnum.is_empty() && title_alnum.starts_with(&q_alnum))
            {
                1
            } else if title_low.contains(&q)
                || (!q_alnum.is_empty() && title_alnum.contains(&q_alnum))
                || (!q_tokens.is_empty() && q_tokens.iter().all(|tok| title_low.contains(tok)))
            {
                2
            } else if author_low.contains(&q)
                || (!q_tokens.is_empty()
                    && q_tokens
                        .iter()
                        .all(|tok| title_low.contains(tok) || author_low.contains(tok)))
            {
                3
            } else {
                return None;
            };
            Some((e, rank))
        })
        .collect();

    matches.sort_by(|(a, ra), (b, rb)| {
        ra.cmp(rb).then_with(|| {
            if sort_field == 3 {
                b.last_update.cmp(&a.last_update)
            } else {
                b.downloads.cmp(&a.downloads)
            }
        })
    });

    let page_size = 24usize;
    let skip = (page as usize) * page_size;

    matches
        .into_iter()
        .skip(skip)
        .take(page_size)
        .map(|(e, _)| {
            let ext_id = e.id.to_string();
            let categories = wowi_category_name(e.category_id)
                .map(|c| vec![c.to_string()])
                .unwrap_or_default();
            let last_updated = e.last_update.map(|ms| format!("ms:{}", ms));
            SearchResult {
                provider: ProviderKind::WowInterface,
                installed: installed_ids.contains(&ext_id),
                external_id: ext_id,
                name: e.title.clone(),
                author: e.author.clone(),
                summary: format!("WoWInterface addon — v{}", e.version),
                download_count: e.downloads,
                thumbnail_url: None,
                website_url: if e.file_info_uri.is_empty() {
                    None
                } else {
                    Some(e.file_info_uri.clone())
                },
                manual_download_url: None,
                source_url: None,
                latest_version: Some(e.version.clone()),
                latest_file_id: Some(e.version.clone()),
                allow_mod_distribution: true,
                categories,
                game_versions: e.game_versions.iter().take(4).cloned().collect(),
                last_updated,
                screenshots: Vec::new(),
            }
        })
        .collect()
}

pub async fn get_wowi_details(http: &Client, id: &str) -> Result<AddonDetails, String> {
    let detail = fetch_wowi_file_detail(http, id).await?;
    let screenshots = detail
        .images
        .into_iter()
        .filter(|img| !img.image_url.is_empty())
        .map(|img| Screenshot {
            title: img.description,
            thumbnail_url: if img.thumb_url.is_empty() {
                img.image_url.clone()
            } else {
                img.thumb_url
            },
            url: img.image_url,
        })
        .collect();

    Ok(AddonDetails {
        provider: ProviderKind::WowInterface,
        external_id: detail.id.to_string(),
        name: detail.title,
        author: detail.author,
        summary: format!("WoWInterface addon — v{}", detail.version),
        description: bbcode_to_html(&detail.description),
        download_count: 0,
        thumbnail_url: None,
        website_url: Some(format!(
            "https://www.wowinterface.com/downloads/info{}.html",
            detail.id
        )),
        manual_download_url: None,
        source_url: None,
        last_updated: detail.last_update.map(|ms| format!("ms:{}", ms)),
        categories: Vec::new(),
        game_versions: Vec::new(),
        screenshots,
        allow_mod_distribution: true,
        latest_version: Some(detail.version.clone()),
        latest_file_id: Some(detail.version.clone()),
        files: vec![crate::models::AddonFileInfo {
            file_id: detail.version.clone(),
            display_name: format!("v{}", detail.version),
            game_version: String::new(),
            release_type: crate::models::ReleaseChannel::Release,
        }],
    })
}

fn bbcode_to_html(input: &str) -> String {
    static URL_NAMED: OnceLock<Regex> = OnceLock::new();
    static URL_PLAIN: OnceLock<Regex> = OnceLock::new();
    static IMG_RE: OnceLock<Regex> = OnceLock::new();
    static SIMPLE_RE: OnceLock<Regex> = OnceLock::new();
    static UNKNOWN_RE: OnceLock<Regex> = OnceLock::new();

    let mut out = input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    // [url=https://...]label[/url]
    let url_named = URL_NAMED.get_or_init(|| {
        Regex::new(r"(?is)\[url=([^\]]+)\](.*?)\[/url\]").unwrap()
    });
    out = url_named
        .replace_all(&out, |caps: &regex::Captures| {
            let href = caps[1].trim().trim_matches('"');
            let label = &caps[2];
            format!("<a href=\"{}\">{}</a>", href, label)
        })
        .into_owned();

    // [url]https://...[/url]
    let url_plain = URL_PLAIN.get_or_init(|| {
        Regex::new(r"(?is)\[url\](.*?)\[/url\]").unwrap()
    });
    out = url_plain
        .replace_all(&out, |caps: &regex::Captures| {
            let href = caps[1].trim();
            format!("<a href=\"{}\">{}</a>", href, href)
        })
        .into_owned();

    // [img]https://...[/img]
    let img_re = IMG_RE.get_or_init(|| {
        Regex::new(r"(?is)\[img\](.*?)\[/img\]").unwrap()
    });
    out = img_re
        .replace_all(&out, |caps: &regex::Captures| {
            let src = caps[1].trim();
            format!("<img src=\"{}\" alt=\"\" />", src)
        })
        .into_owned();

    // Common formatting tags
    let simple_re = SIMPLE_RE.get_or_init(|| {
        Regex::new(r"(?i)\[(/?)(b|i|u|s|code|quote|list|\*)(=[^\]]*)?\]").unwrap()
    });
    out = simple_re
        .replace_all(&out, |caps: &regex::Captures| {
            let closing = !caps[1].is_empty();
            let tag = caps[2].to_ascii_lowercase();
            match (tag.as_str(), closing) {
                ("b", false) => "<strong>",
                ("b", true) => "</strong>",
                ("i", false) => "<em>",
                ("i", true) => "</em>",
                ("u", false) => "<u>",
                ("u", true) => "</u>",
                ("s", false) => "<del>",
                ("s", true) => "</del>",
                ("code", false) => "<pre><code>",
                ("code", true) => "</code></pre>",
                ("quote", false) => "<blockquote>",
                ("quote", true) => "</blockquote>",
                ("list", false) => "<ul>",
                ("list", true) => "</ul>",
                ("*", false) => "<li>",
                ("*", true) => "</li>",
                _ => "",
            }
        })
        .into_owned();

    // Strip any remaining unknown BBCode tags like [color=...], [size=...], [center]
    let unknown_re = UNKNOWN_RE.get_or_init(|| {
        Regex::new(r"\[/?[a-zA-Z0-9*]+(?:=[^\]]*)?\]").unwrap()
    });
    out = unknown_re.replace_all(&out, "").into_owned();

    // Preserve line breaks
    out.trim().replace("\r\n", "\n").replace('\n', "<br />")
}

pub async fn fetch_tukui_addon(http: &Client, slug: &str) -> Result<TukuiEntry, String> {
    let resp = http
        .get(format!("{}/{}", TUKUI_API_BASE, slug))
        .header("User-Agent", "LiteForge/0.1")
        .send()
        .await
        .map_err(|_| "Could not reach Tukui.org right now.".to_string())?;

    if !resp.status().is_success() {
        return Err("Tukui.org is temporarily unavailable.".to_string());
    }

    resp.json::<TukuiEntry>()
        .await
        .map_err(|_| "Received an invalid addon response from Tukui.org.".to_string())
}

pub async fn search_tukui(
    http: &Client,
    query: &str,
    flavor: WowFlavor,
    installed_ids: &HashSet<String>,
) -> Vec<SearchResult> {
    let q = query.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    for slug in ["elvui", "tukui"] {
        if q.is_empty() || slug.contains(&q) || q.contains(slug) {
            if let Ok(entry) = fetch_tukui_addon(http, slug).await {
                let flavor_ok = flavor.patch_prefixes().is_empty()
                    || entry.patch.is_empty()
                    || entry.patch.iter().any(|v| flavor.matches_game_version(v));
                if !flavor_ok {
                    continue;
                }
                out.push(SearchResult {
                    provider: ProviderKind::TukUi,
                    external_id: slug.to_string(),
                    name: entry.name,
                    author: entry.author.unwrap_or_else(|| "Tukui".to_string()),
                    summary: entry
                        .small_desc
                        .unwrap_or_else(|| "Official UI replacement from Tukui.org".to_string()),
                    download_count: 0,
                    thumbnail_url: None,
                    website_url: entry
                        .web_url
                        .or_else(|| Some(format!("https://www.tukui.org/{}", slug))),
                    manual_download_url: None,
                    source_url: None,
                    latest_version: Some(entry.version.clone()),
                    latest_file_id: Some(entry.version),
                    allow_mod_distribution: true,
                    installed: installed_ids.contains(slug),
                    categories: vec!["UI Suite".to_string()],
                    game_versions: entry.patch.into_iter().take(4).collect(),
                    last_updated: entry.last_update,
                    screenshots: Vec::new(),
                });
            }
        }
    }
    out
}

/// Normalize `https://github.com/owner/repo` or `owner/repo` into `"owner/repo"`.
pub fn parse_github_repo(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_end_matches('/').trim_end_matches(".git");
    let stripped = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);

    let parts: Vec<&str> = stripped.split('/').collect();
    if parts.len() == 2
        && !parts[0].is_empty()
        && !parts[1].is_empty()
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    {
        Some(format!("{}/{}", parts[0], parts[1]))
    } else {
        None
    }
}

pub struct ResolvedGitHubRelease {
    pub repo: String,
    pub version: String,
    pub download_url: String,
    pub html_url: String,
    pub summary: String,
}

/// Resolve the latest WoW addon ZIP from a GitHub repo's latest release.
/// Supports `BigWigsMods/packager`'s `release.json` manifest for exact flavor matching,
/// falling back to the best `.zip` asset.
pub async fn resolve_github_latest(
    http: &Client,
    repo: &str,
    flavor: WowFlavor,
) -> Result<ResolvedGitHubRelease, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let resp = http
        .get(&url)
        .header("User-Agent", "LiteForge/0.1")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub right now.".to_string())?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        if code == 403 || code == 429 {
            return Err("GitHub rate limit reached. Please wait a minute and try again.".to_string());
        }
        return Err(format!("No published releases found on GitHub for '{}'.", repo));
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|_| "Received an invalid release response from GitHub.".to_string())?;

    // 1. Check for BigWigsMods/packager `release.json`
    if let Some(rj_asset) = release.assets.iter().find(|a| a.name == "release.json") {
        if let Ok(rj_resp) = http
            .get(&rj_asset.browser_download_url)
            .header("User-Agent", "LiteForge/0.1")
            .send()
            .await
        {
            if let Ok(manifest) = rj_resp.json::<PackagerReleaseJson>().await {
                let target_flavors = flavor.packager_flavor_keys();
                // Strictly match the requested flavor when release.json declares flavors
                let has_flavor_metadata = manifest
                    .releases
                    .iter()
                    .any(|r| !r.metadata.is_empty());

                let chosen = manifest
                    .releases
                    .iter()
                    .find(|r| {
                        !r.nolib
                            && r.metadata.iter().any(|m| {
                                target_flavors
                                    .iter()
                                    .any(|tf| m.flavor.eq_ignore_ascii_case(tf))
                            })
                    })
                    .or_else(|| {
                        manifest.releases.iter().find(|r| {
                            r.metadata.iter().any(|m| {
                                target_flavors
                                    .iter()
                                    .any(|tf| m.flavor.eq_ignore_ascii_case(tf))
                            })
                        })
                    })
                    .or_else(|| {
                        if has_flavor_metadata {
                            None
                        } else {
                            manifest
                                .releases
                                .iter()
                                .find(|r| !r.nolib)
                                .or_else(|| manifest.releases.first())
                        }
                    });

                if has_flavor_metadata && chosen.is_none() {
                    return Err(format!(
                        "'{}' does not include a build for {} in its latest release.",
                        repo,
                        flavor.display_name()
                    ));
                }

                if let Some(entry) = chosen {
                    if let Some(asset) = release.assets.iter().find(|a| a.name == entry.filename) {
                        return Ok(ResolvedGitHubRelease {
                            repo: repo.to_string(),
                            version: release.tag_name,
                            download_url: asset.browser_download_url.clone(),
                            html_url: release.html_url,
                            summary: release
                                .body
                                .unwrap_or_default()
                                .lines()
                                .next()
                                .unwrap_or("GitHub Release")
                                .to_string(),
                        });
                    }
                }
            }
        }
    }

    // 2. Fallback: pick first non-nolib `.zip` asset
    let zip_asset = release
        .assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".zip") && !lower.contains("nolib")
        })
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
        })
        .ok_or_else(|| format!("No downloadable addon .zip was found in the latest release of '{}'.", repo))?;

    Ok(ResolvedGitHubRelease {
        repo: repo.to_string(),
        version: release.tag_name,
        download_url: zip_asset.browser_download_url.clone(),
        html_url: release.html_url,
        summary: release
            .body
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or("GitHub Release")
            .to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_wowi_filelist_and_details_schema() {
        let filelist_json = r#"[{"id":3826,"version":"11.0.2.3","title":"CTMod","author":"DahkCeles","fileInfoUri":"https://www.wowinterface.com/downloads/info3826-CTMod.html","downloads":598763}]"#;
        let entries: Vec<WowiEntry> = serde_json::from_str(filelist_json).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, 3826);
        assert_eq!(entries[0].downloads, 598763);

        let detail_json = r#"[{"id":3826,"version":"11.0.2.3","title":"CTMod","author":"DahkCeles","downloadUri":"https://cdn.wowinterface.com/downloads/getfile.php?id=3826&d=1724089877&minion"}]"#;
        let details: Vec<WowiFileDetail> = serde_json::from_str(detail_json).unwrap();
        assert_eq!(details.len(), 1);
        assert!(details[0].download_uri.starts_with("https://cdn.wowinterface.com/"));
    }

    #[test]
    fn parses_github_repo_formats() {
        assert_eq!(
            parse_github_repo("https://github.com/BigWigsMods/BigWigs"),
            Some("BigWigsMods/BigWigs".to_string())
        );
        assert_eq!(
            parse_github_repo("BigWigsMods/BigWigs"),
            Some("BigWigsMods/BigWigs".to_string())
        );
        assert_eq!(parse_github_repo("not a repo"), None);
    }
}
