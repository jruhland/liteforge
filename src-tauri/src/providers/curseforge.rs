use crate::models::{AddonDetails, ProviderKind, ReleaseChannel, Screenshot, SearchResult, WowFlavor};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Deserializer};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

fn de_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

const CF_API_BASE: &str = "https://api.curseforge.com/v1";
const WOW_GAME_ID: u32 = 1;

#[derive(Debug, Deserialize)]
struct ApiResponse<T> {
    data: T,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfMod {
    pub id: u32,
    pub name: String,
    pub slug: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub summary: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub download_count: f64,
    #[serde(default)]
    pub allow_mod_distribution: Option<bool>,
    #[serde(default)]
    pub links: Option<CfLinks>,
    #[serde(default)]
    pub logo: Option<CfLogo>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub screenshots: Vec<CfScreenshot>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub categories: Vec<CfCategory>,
    #[serde(default)]
    pub date_modified: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub authors: Vec<CfAuthor>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub latest_files: Vec<CfFile>,
    #[serde(default, deserialize_with = "de_null_default")]
    pub latest_files_indexes: Vec<CfFileIndex>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfScreenshot {
    #[serde(default, deserialize_with = "de_null_default")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub thumbnail_url: String,
    #[serde(default, deserialize_with = "de_null_default")]
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub struct CfCategory {
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLinks {
    pub website_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfLogo {
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CfAuthor {
    pub name: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CfDependency {
    pub mod_id: u32,
    /// CurseForge FileRelationType: 1=EmbeddedLibrary, 2=OptionalDependency, 3=RequiredDependency
    pub relation_type: u32,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CfFile {
    pub id: u32,
    pub mod_id: u32,
    pub display_name: String,
    pub file_name: String,
    pub release_type: u32,
    pub download_url: Option<String>,
    pub file_date: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub modules: Vec<CfModule>,
    #[serde(default)]
    pub dependencies: Vec<CfDependency>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CfModule {
    pub name: String,
    pub fingerprint: u64,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CfFileIndex {
    pub game_version: String,
    pub file_id: u32,
    pub filename: String,
    pub release_type: u32,
    pub game_version_type_id: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFingerprintResult {
    #[serde(default)]
    pub exact_matches: Vec<CfFingerprintMatch>,
    #[serde(default)]
    pub partial_matches: Vec<CfFingerprintMatch>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfFingerprintMatch {
    pub id: u32,
    pub file: CfFile,
    #[serde(default)]
    pub latest_files: Vec<CfFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CfVersionType {
    pub id: u32,
    pub slug: String,
    pub name: String,
}

const PROXIED_KEY_URL: &str = "https://cf.polymc.org/api";
const PROXIED_KEY_TTL: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Deserialize)]
struct ProxiedKeyResponse {
    token: Option<String>,
}

/// Shared CurseForge API key published by cf.polymc.org, cached until it expires or CurseForge rejects it.
pub struct ProxiedCfKey {
    http: Client,
    cached: Mutex<Option<(String, Instant)>>,
}

impl ProxiedCfKey {
    pub fn new(http: Client) -> Self {
        Self {
            http,
            cached: Mutex::new(None),
        }
    }

    async fn get(&self) -> Result<String, String> {
        let mut cached = self.cached.lock().await;
        if let Some((key, fetched_at)) = cached.as_ref() {
            if fetched_at.elapsed() < PROXIED_KEY_TTL {
                return Ok(key.clone());
            }
        }
        let key = self.fetch().await?;
        *cached = Some((key.clone(), Instant::now()));
        Ok(key)
    }

    async fn refresh_rejected(&self, rejected: &str) -> Result<String, String> {
        let mut cached = self.cached.lock().await;
        if let Some((key, fetched_at)) = cached.as_ref() {
            // Another request may already have refreshed it while we waited on the lock.
            if key != rejected && fetched_at.elapsed() < PROXIED_KEY_TTL {
                return Ok(key.clone());
            }
        }
        *cached = None;
        let key = self.fetch().await?;
        *cached = Some((key.clone(), Instant::now()));
        Ok(key)
    }

    async fn fetch(&self) -> Result<String, String> {
        let resp: ProxiedKeyResponse = self
            .http
            .get(PROXIED_KEY_URL)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| {
                format!(
                    "Failed fetching CurseForge API key from cf.polymc.org: {}",
                    e
                )
            })?
            .json()
            .await
            .map_err(|e| format!("Invalid key response from cf.polymc.org: {}", e))?;
        resp.token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| "cf.polymc.org returned no CurseForge API key".to_string())
    }
}

fn is_key_rejected(status: StatusCode) -> bool {
    status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN
}

pub struct CurseForgeClient {
    http: Client,
    proxied_key: Option<Arc<ProxiedCfKey>>,
    user_key: Option<String>,
}

impl CurseForgeClient {
    pub fn new(http: Client, api_key: String) -> Self {
        Self {
            http,
            proxied_key: None,
            user_key: Some(api_key),
        }
    }

    /// Prefers the proxied key; falls back to the user's own key when the proxy is
    /// unreachable or CurseForge rejects even a freshly fetched proxied key.
    pub fn with_proxied_key(
        http: Client,
        proxied_key: Arc<ProxiedCfKey>,
        user_key: Option<String>,
    ) -> Self {
        Self {
            http,
            proxied_key: Some(proxied_key),
            user_key,
        }
    }

    async fn send(&self, build: impl Fn(&str) -> RequestBuilder) -> Result<Response, String> {
        let mut rejected: Option<Response> = None;
        if let Some(proxied) = &self.proxied_key {
            match proxied.get().await {
                Ok(key) => {
                    let resp = build(&key).send().await.map_err(|e| e.to_string())?;
                    if !is_key_rejected(resp.status()) {
                        return Ok(resp);
                    }
                    rejected = Some(resp);
                    if let Ok(fresh) = proxied.refresh_rejected(&key).await {
                        if fresh != key {
                            let resp = build(&fresh).send().await.map_err(|e| e.to_string())?;
                            if !is_key_rejected(resp.status()) {
                                return Ok(resp);
                            }
                            rejected = Some(resp);
                        }
                    }
                }
                Err(e) if self.user_key.is_none() => return Err(e),
                Err(_) => {}
            }
        }
        match (&self.user_key, rejected) {
            (Some(key), _) => build(key).send().await.map_err(|e| e.to_string()),
            (None, Some(resp)) => Ok(resp),
            (None, None) => Err("No CurseForge API key available".to_string()),
        }
    }

    pub async fn resolve_version_type_id(&self, flavor: WowFlavor) -> Result<u32, String> {
        let url = format!("{}/games/{}/version-types", CF_API_BASE, WOW_GAME_ID);
        if let Ok(resp) = self
            .send(|key| {
                self.http
                    .get(&url)
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
            })
            .await
        {
            if let Ok(parsed) = resp.json::<ApiResponse<Vec<CfVersionType>>>().await {
                let target_slugs: &[&str] = match flavor {
                    WowFlavor::Retail | WowFlavor::RetailPtr | WowFlavor::RetailBeta => {
                        &["game", "wow-retail", "wow_retail"]
                    }
                    WowFlavor::Forever => &["wow-forever", "wow_forever"],
                    WowFlavor::ClassicEra => &["wow-classic", "wow_classic"],
                    WowFlavor::ClassicAnniversary => &[
                        "wow-burning-crusade-classic",
                        "wow_burning_crusade",
                        "wow-classic",
                    ],
                    WowFlavor::Classic | WowFlavor::ClassicPtr => &[
                        "wow-mists-of-pandaria-classic",
                        "wow-cataclysm-classic",
                        "wow-wrath-classic",
                    ],
                    WowFlavor::Unknown => &["game"],
                };
                for slug in target_slugs {
                    if let Some(vt) = parsed
                        .data
                        .iter()
                        .find(|v| v.slug.eq_ignore_ascii_case(slug))
                    {
                        return Ok(vt.id);
                    }
                }
                if flavor == WowFlavor::Forever {
                    if let Some(vt) = parsed.data.iter().find(|v| {
                        v.slug.to_ascii_lowercase().contains("forever")
                            || v.name.to_ascii_lowercase().contains("forever")
                    }) {
                        return Ok(vt.id);
                    }
                }
            }
        }
        flavor.default_cf_version_type_id().ok_or_else(|| {
            format!(
                "Could not resolve CurseForge version type ID for {} (refusing to fall back to another WoW flavor)",
                flavor.display_name()
            )
        })
    }

    pub async fn search(
        &self,
        query: &str,
        flavor: WowFlavor,
        sort_field: u32,
        category_ids: &[u32],
        page: u32,
        installed_ids: &HashSet<String>,
        channel: ReleaseChannel,
    ) -> Result<Vec<SearchResult>, String> {
        let vt_id = self.resolve_version_type_id(flavor).await?;
        let page_size: u32 = 24;
        let mut params = vec![
            ("gameId", WOW_GAME_ID.to_string()),
            ("gameVersionTypeId", vt_id.to_string()),
            ("searchFilter", query.to_string()),
            ("sortField", sort_field.to_string()),
            ("sortOrder", "desc".to_string()),
            ("pageSize", page_size.to_string()),
            ("index", (page * page_size).to_string()),
        ];
        if category_ids.len() == 1 {
            params.push(("categoryId", category_ids[0].to_string()));
        } else if category_ids.len() > 1 {
            let joined = category_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            params.push(("categoryIds", format!("[{}]", joined)));
        }

        let resp = self
            .send(|key| {
                self.http
                    .get(format!("{}/mods/search", CF_API_BASE))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
                    .query(&params)
            })
            .await
            .map_err(|e| format!("CurseForge request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!(
                "CurseForge API returned HTTP {} (check your API key)",
                resp.status()
            ));
        }

        let body: ApiResponse<Vec<CfMod>> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse CurseForge search response: {}", e))?;

        let results = body
            .data
            .into_iter()
            .filter(|m| m.allow_mod_distribution != Some(false))
            .filter_map(|m| {
                let best_idx = pick_best_index(&m.latest_files_indexes, vt_id, flavor, channel)?;
                let latest_file_id = Some(best_idx.file_id.to_string());
                let latest_version = Some(best_idx.filename.clone());
                let mut game_versions: Vec<String> = m
                    .latest_files_indexes
                    .iter()
                    .map(|i| i.game_version.clone())
                    .collect();
                game_versions.sort();
                game_versions.dedup();
                game_versions.truncate(4);

                let screenshots = m
                    .screenshots
                    .into_iter()
                    .filter(|s| !s.url.is_empty())
                    .map(|s| Screenshot {
                        title: s.title,
                        thumbnail_url: if s.thumbnail_url.is_empty() {
                            s.url.clone()
                        } else {
                            s.thumbnail_url
                        },
                        url: s.url,
                    })
                    .collect();

                let categories = m
                    .categories
                    .into_iter()
                    .map(|c| c.name)
                    .take(3)
                    .collect();

                let ext_id = m.id.to_string();
                Some(SearchResult {
                    provider: ProviderKind::CurseForge,
                    installed: installed_ids.contains(&ext_id),
                    external_id: ext_id,
                    name: m.name,
                    author: m
                        .authors
                        .first()
                        .map(|a| a.name.clone())
                        .unwrap_or_default(),
                    summary: m.summary,
                    download_count: m.download_count as u64,
                    thumbnail_url: m.logo.and_then(|l| l.thumbnail_url),
                    website_url: m.links.and_then(|l| l.website_url),
                    latest_version,
                    latest_file_id,
                    allow_mod_distribution: true,
                    categories,
                    game_versions,
                    last_updated: m.date_modified,
                    screenshots,
                })
            })
            .collect();

        Ok(results)
    }

    pub async fn get_mod_details(
        &self,
        mod_id: u32,
        flavor: WowFlavor,
        channel: ReleaseChannel,
    ) -> Result<AddonDetails, String> {
        let m = self.get_mod(mod_id).await?;
        let vt_id = self.resolve_version_type_id(flavor).await?;
        let desc_resp = self
            .send(|key| {
                self.http
                    .get(format!("{}/mods/{}/description", CF_API_BASE, mod_id))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
            })
            .await;

        let html_desc = match desc_resp {
            Ok(r) if r.status().is_success() => r
                .json::<ApiResponse<String>>()
                .await
                .map(|b| b.data)
                .unwrap_or_else(|_| m.summary.clone()),
            _ => m.summary.clone(),
        };

        let best_idx = pick_best_index(&m.latest_files_indexes, vt_id, flavor, channel);
        let mut game_versions: Vec<String> = m
            .latest_files_indexes
            .iter()
            .map(|i| i.game_version.clone())
            .collect();
        game_versions.sort();
        game_versions.dedup();

        let mut seen_file_ids = HashSet::new();
        let mut files: Vec<crate::models::AddonFileInfo> = m
            .latest_files_indexes
            .iter()
            .filter(|i| i.game_version_type_id == Some(vt_id))
            .filter(|i| seen_file_ids.insert(i.file_id))
            .map(|i| crate::models::AddonFileInfo {
                file_id: i.file_id.to_string(),
                display_name: i.filename.clone(),
                game_version: i.game_version.clone(),
                release_type: match i.release_type {
                    2 => ReleaseChannel::Beta,
                    3 => ReleaseChannel::Alpha,
                    _ => ReleaseChannel::Release,
                },
            })
            .collect();
        if files.is_empty() {
            for i in &m.latest_files_indexes {
                if seen_file_ids.insert(i.file_id) {
                    files.push(crate::models::AddonFileInfo {
                        file_id: i.file_id.to_string(),
                        display_name: i.filename.clone(),
                        game_version: i.game_version.clone(),
                        release_type: match i.release_type {
                            2 => ReleaseChannel::Beta,
                            3 => ReleaseChannel::Alpha,
                            _ => ReleaseChannel::Release,
                        },
                    });
                }
            }
        }

        Ok(AddonDetails {
            provider: ProviderKind::CurseForge,
            external_id: m.id.to_string(),
            name: m.name,
            author: m
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            summary: m.summary,
            description: html_desc,
            download_count: m.download_count as u64,
            thumbnail_url: m.logo.and_then(|l| l.thumbnail_url),
            website_url: m.links.and_then(|l| l.website_url),
            last_updated: m.date_modified,
            categories: m.categories.into_iter().map(|c| c.name).collect(),
            game_versions,
            screenshots: m
                .screenshots
                .into_iter()
                .filter(|s| !s.url.is_empty())
                .map(|s| Screenshot {
                    title: s.title,
                    thumbnail_url: if s.thumbnail_url.is_empty() {
                        s.url.clone()
                    } else {
                        s.thumbnail_url
                    },
                    url: s.url,
                })
                .collect(),
            allow_mod_distribution: m.allow_mod_distribution.unwrap_or(true),
            latest_version: best_idx.map(|i| i.filename.clone()),
            latest_file_id: best_idx.map(|i| i.file_id.to_string()),
            files,
        })
    }

    pub async fn get_mods_batch(&self, mod_ids: &[u32]) -> Result<Vec<CfMod>, String> {
        if mod_ids.is_empty() {
            return Ok(Vec::new());
        }
        let resp = self
            .send(|key| {
                self.http
                    .post(format!("{}/mods", CF_API_BASE))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
                    .json(&serde_json::json!({ "modIds": mod_ids }))
            })
            .await
            .map_err(|e| format!("CurseForge batch mods failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("CurseForge batch mods HTTP {}", resp.status()));
        }

        let body: ApiResponse<Vec<CfMod>> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse batch mods: {}", e))?;
        Ok(body.data)
    }

    pub async fn get_mod(&self, mod_id: u32) -> Result<CfMod, String> {
        let resp = self
            .send(|key| {
                self.http
                    .get(format!("{}/mods/{}", CF_API_BASE, mod_id))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
            })
            .await
            .map_err(|e| format!("CurseForge get_mod failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("CurseForge get_mod HTTP {}", resp.status()));
        }

        let body: ApiResponse<CfMod> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse mod: {}", e))?;
        Ok(body.data)
    }

    pub async fn get_file(&self, mod_id: u32, file_id: u32) -> Result<CfFile, String> {
        let resp = self
            .send(|key| {
                self.http
                    .get(format!("{}/mods/{}/files/{}", CF_API_BASE, mod_id, file_id))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
            })
            .await
            .map_err(|e| format!("CurseForge get_file failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("CurseForge get_file HTTP {}", resp.status()));
        }

        let body: ApiResponse<CfFile> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse file: {}", e))?;
        Ok(body.data)
    }

    pub async fn get_file_changelog(&self, mod_id: u32, file_id: u32) -> Result<String, String> {
        let resp = self
            .send(|key| {
                self.http
                    .get(format!(
                        "{}/mods/{}/files/{}/changelog",
                        CF_API_BASE, mod_id, file_id
                    ))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
            })
            .await
            .map_err(|e| format!("CurseForge changelog request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("CurseForge changelog HTTP {}", resp.status()));
        }

        let body: ApiResponse<String> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse changelog: {}", e))?;
        Ok(body.data)
    }

    pub async fn match_fingerprints(
        &self,
        fingerprints: &[u32],
    ) -> Result<CfFingerprintResult, String> {
        if fingerprints.is_empty() {
            return Ok(CfFingerprintResult {
                exact_matches: Vec::new(),
                partial_matches: Vec::new(),
            });
        }
        let resp = self
            .send(|key| {
                self.http
                    .post(format!("{}/fingerprints/{}", CF_API_BASE, WOW_GAME_ID))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
                    .json(&serde_json::json!({ "fingerprints": fingerprints }))
            })
            .await
            .map_err(|e| format!("CurseForge fingerprint lookup failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!(
                "CurseForge fingerprint lookup HTTP {}",
                resp.status()
            ));
        }

        let body: ApiResponse<CfFingerprintResult> = resp
            .json()
            .await
            .map_err(|e| format!("Failed to parse fingerprint matches: {}", e))?;
        Ok(body.data)
    }
}

/// Strictly selects the latest file matching the requested WoW flavor (`version_type_id` OR
/// matching patch prefix such as `1.60.` for WoW Forever).
/// Never falls back to a different flavor (e.g. installing a Retail file into WoW Forever).
pub fn pick_best_index(
    indexes: &[CfFileIndex],
    version_type_id: u32,
    flavor: WowFlavor,
    channel: ReleaseChannel,
) -> Option<&CfFileIndex> {
    let max_release_type = channel.cf_release_type();
    let matches_flavor = |i: &&CfFileIndex| {
        i.game_version_type_id == Some(version_type_id)
            || (!flavor.patch_prefixes().is_empty() && flavor.matches_game_version(&i.game_version))
    };

    // 1. Exact flavor + preferred release channel (Release / Beta / Alpha)
    if let Some(found) = indexes
        .iter()
        .find(|i| matches_flavor(i) && i.release_type <= max_release_type)
    {
        return Some(found);
    }
    // 2. Exact flavor with any release type (e.g., Forever addon currently in Beta)
    indexes.iter().find(matches_flavor)
}

pub fn manual_download_url(slug: &str, file_id: u32) -> String {
    format!(
        "https://www.curseforge.com/wow/addons/{}/download/{}",
        slug, file_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "live network: cf.polymc.org + api.curseforge.com"]
    async fn rejected_cached_proxied_key_is_refetched_and_request_retried() {
        let http = Client::new();
        let proxied = Arc::new(ProxiedCfKey::new(http.clone()));
        *proxied.cached.lock().await = Some(("revoked-key".to_string(), Instant::now()));
        let cf = CurseForgeClient::with_proxied_key(http, proxied.clone(), None);

        let details = cf.get_mod(61284).await.expect("retry with refetched key failed");

        assert_eq!(details.id, 61284);
        let cached = proxied.cached.lock().await.clone().unwrap().0;
        assert_ne!(cached, "revoked-key");
    }

    #[test]
    fn pick_best_index_never_falls_back_to_wrong_flavor() {
        let indexes = vec![CfFileIndex {
            game_version: "12.1.5".to_string(),
            file_id: 999,
            filename: "Addon-Retail.zip".to_string(),
            release_type: 1,
            game_version_type_id: Some(517), // Retail only
        }];

        // Asking for Retail (517) succeeds
        assert_eq!(
            pick_best_index(&indexes, 517, WowFlavor::Retail, ReleaseChannel::Release)
                .map(|i| i.file_id),
            Some(999)
        );
        // Asking for Forever MUST return None, never Retail!
        assert!(
            pick_best_index(&indexes, 99999, WowFlavor::Forever, ReleaseChannel::Release).is_none()
        );
    }
}
