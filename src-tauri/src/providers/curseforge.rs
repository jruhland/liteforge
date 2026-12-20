use crate::models::{AddonDetails, ProviderKind, ReleaseChannel, Screenshot, SearchResult, WowFlavor};
use liteforge_addon_client::{
    cf_mirror_download_url, cf_search_url, parse_curseforge_slug as shared_parse_cf_slug,
    resolve_mirror_cf_base, CfCompatMod,
};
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

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CfLinks {
    pub website_url: Option<String>,
    pub source_url: Option<String>,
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
            .map_err(|_| {
                "Could not reach CurseForge right now. Check your internet connection or add a personal API key in Settings.".to_string()
            })?
            .json()
            .await
            .map_err(|_| "Received an invalid key response while connecting to CurseForge.".to_string())?;
        resp.token
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .ok_or_else(|| "CurseForge key service is temporarily unavailable.".to_string())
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

    /// Route a search query through the self-hosted LiteForge mirror (`/api/v1/cf/mods/search`)
    /// for hybrid FTS5 + typo-tolerant vector search without touching `cf.polymc.org`.
    pub async fn search_via_mirror(
        &self,
        query: &str,
        flavor: WowFlavor,
        page: u32,
        page_size: usize,
        installed_ids: &HashSet<String>,
    ) -> Option<Vec<SearchResult>> {
        let flavor_slug = match flavor {
            WowFlavor::Retail | WowFlavor::RetailPtr | WowFlavor::RetailBeta => "retail",
            WowFlavor::Forever => "forever",
            WowFlavor::ClassicEra => "classic_era",
            WowFlavor::ClassicAnniversary => "tbc_classic",
            WowFlavor::Classic | WowFlavor::ClassicPtr => "mop_classic",
            WowFlavor::Unknown => "",
        };
        let url = cf_search_url(
            &resolve_mirror_cf_base(),
            query,
            flavor_slug,
            (page as usize) * page_size,
            page_size,
        );
        let resp = self
            .http
            .get(&url)
            .header("Accept", "application/json")
            .timeout(Duration::from_millis(2500))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let body: serde_json::Value = resp.json().await.ok()?;
        let arr = body.get("data")?.as_array()?;
        let mut results = Vec::with_capacity(arr.len());
        for item in arr {
            let Ok(m) = serde_json::from_value::<CfCompatMod>(item.clone()) else {
                continue;
            };
            let id_str = m.id.to_string();
            let installed = installed_ids.contains(&id_str);
            let first_file = m.latest_files_indexes.first();
            let latest_version = first_file.map(|f| f.filename.clone());
            let latest_file_id = first_file.map(|f| f.file_id.to_string());
            let game_versions: Vec<String> = m
                .latest_files_indexes
                .iter()
                .map(|f| f.game_version.clone())
                .filter(|v| !v.is_empty())
                .collect();
            results.push(SearchResult {
                provider: ProviderKind::CurseForge,
                external_id: id_str,
                name: m.name,
                author: m
                    .authors
                    .first()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                summary: m.summary,
                download_count: m.download_count.max(0) as u64,
                thumbnail_url: m.logo.map(|l| l.thumbnail_url),
                website_url: m.links.map(|l| l.website_url),
                manual_download_url: None,
                source_url: None,
                latest_version,
                latest_file_id,
                allow_mod_distribution: true,
                installed,
                categories: m.categories.into_iter().map(|c| c.name).collect(),
                game_versions,
                last_updated: m.date_modified,
                screenshots: Vec::new(),
            });
        }
        if results.is_empty() {
            None
        } else {
            Some(results)
        }
    }

    pub fn mirror_download_url(mod_id: u32, file_id: u32) -> String {
        cf_mirror_download_url(&resolve_mirror_cf_base(), mod_id as i64, file_id as i64)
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
                "CurseForge does not list addons for {} yet.",
                flavor.display_name()
            )
        })
    }

    async fn fetch_search_mods(&self, params: &[(&str, String)]) -> Result<Vec<CfMod>, String> {
        let resp = self
            .send(|key| {
                self.http
                    .get(format!("{}/mods/search", CF_API_BASE))
                    .header("x-api-key", key)
                    .header("Accept", "application/json")
                    .query(params)
            })
            .await
            .map_err(|_| {
                "Could not reach CurseForge. Please check your internet connection.".to_string()
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            if is_key_rejected(status) {
                return Err(
                    "CurseForge rejected the API key. Check your CurseForge key in Settings."
                        .to_string(),
                );
            }
            return Err(format!(
                "CurseForge is temporarily unavailable (status {}).",
                status.as_u16()
            ));
        }

        let body: ApiResponse<Vec<CfMod>> = resp
            .json()
            .await
            .map_err(|_| "Received an unexpected response from CurseForge.".to_string())?;
        Ok(body.data)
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
        let trimmed = query.trim();

        // Direct CurseForge addon URL lookup (e.g. https://www.curseforge.com/wow/addons/details)
        if let Some(url_slug) = parse_curseforge_slug(trimmed) {
            let vt_id = self.resolve_version_type_id(flavor).await?;
            let slug_params = vec![
                ("gameId", WOW_GAME_ID.to_string()),
                ("classId", "1".to_string()),
                ("slug", url_slug),
            ];
            let mods = self.fetch_search_mods(&slug_params).await?;
            return Ok(mods
                .into_iter()
                .filter_map(|m| cf_mod_to_search_result(m, vt_id, flavor, channel, installed_ids))
                .collect());
        }

        // Mirror-first: query LiteForge's self-hosted `/api/v1/cf/mods/search` (FTS5 + vector cosine)
        // when no CF numeric category filter is active; falls back transparently to direct CF if empty/unreachable.
        if category_ids.is_empty() && !trimmed.is_empty() && sort_field == 2 {
            if let Some(mirror_hits) = self
                .search_via_mirror(trimmed, flavor, page, 50, installed_ids)
                .await
            {
                return Ok(mirror_hits);
            }
        }

        let vt_id = self.resolve_version_type_id(flavor).await?;

        let page_size: u32 = 50;
        let build_params = |sf: u32, ps: u32, idx: u32, q_str: &str| {
            let mut params = vec![
                ("gameId", WOW_GAME_ID.to_string()),
                ("classId", "1".to_string()),
                ("gameVersionTypeId", vt_id.to_string()),
                ("searchFilter", q_str.to_string()),
                ("sortField", sf.to_string()),
                ("sortOrder", "desc".to_string()),
                ("pageSize", ps.to_string()),
                ("index", idx.to_string()),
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
            params
        };

        let primary_params = build_params(sort_field, page_size, page * page_size, trimmed);

        let all_mods = if page == 0 && !trimmed.is_empty() {
            let rel_fut = async {
                if sort_field != 1 {
                    let rel_params = build_params(1, 25, 0, trimmed);
                    self.fetch_search_mods(&rel_params).await.ok()
                } else {
                    None
                }
            };
            let slug_candidate = candidate_slug_from_query(trimmed);
            let slug_fut = async {
                if category_ids.is_empty() {
                    if let Some(slug) = slug_candidate {
                        let sp = vec![
                            ("gameId", WOW_GAME_ID.to_string()),
                            ("classId", "1".to_string()),
                            ("slug", slug),
                        ];
                        return self.fetch_search_mods(&sp).await.ok();
                    }
                }
                None
            };

            let (primary_res, rel_opt, slug_opt) =
                tokio::join!(self.fetch_search_mods(&primary_params), rel_fut, slug_fut);
            let mut combined = Vec::new();
            let mut seen_ids = HashSet::new();
            if let Some(slug_mods) = slug_opt {
                for m in slug_mods {
                    if seen_ids.insert(m.id) {
                        combined.push(m);
                    }
                }
            }
            for m in primary_res? {
                if seen_ids.insert(m.id) {
                    combined.push(m);
                }
            }
            if let Some(rel_mods) = rel_opt {
                for m in rel_mods {
                    if seen_ids.insert(m.id) {
                        combined.push(m);
                    }
                }
            }
            combined
        } else {
            self.fetch_search_mods(&primary_params).await?
        };

        let results = all_mods
            .into_iter()
            .filter_map(|m| cf_mod_to_search_result(m, vt_id, flavor, channel, installed_ids))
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

        let allow_dist = m.allow_mod_distribution.unwrap_or(true);
        let manual_url = if allow_dist {
            None
        } else {
            best_idx.map(|i| manual_download_url(&m.slug, i.file_id))
        };
        let website_url = m.links.as_ref().and_then(|l| l.website_url.clone());
        let source_url = m.links.and_then(|l| l.source_url);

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
            website_url,
            manual_download_url: manual_url,
            source_url,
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
            allow_mod_distribution: allow_dist,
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
            .map_err(|_| "Could not reach CurseForge to check addon updates.".to_string())?;

        if !resp.status().is_success() {
            return Err("CurseForge update check is temporarily unavailable.".to_string());
        }

        let body: ApiResponse<Vec<CfMod>> = resp
            .json()
            .await
            .map_err(|_| "Received an unexpected response from CurseForge.".to_string())?;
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
            .map_err(|_| "Could not reach CurseForge right now.".to_string())?;

        if !resp.status().is_success() {
            return Err("Could not load addon details from CurseForge.".to_string());
        }

        let body: ApiResponse<CfMod> = resp
            .json()
            .await
            .map_err(|_| "Received invalid addon details from CurseForge.".to_string())?;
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
            .map_err(|_| "Could not reach CurseForge to fetch the addon release.".to_string())?;

        if !resp.status().is_success() {
            return Err("Could not find that addon version on CurseForge.".to_string());
        }

        let body: ApiResponse<CfFile> = resp
            .json()
            .await
            .map_err(|_| "Received invalid release metadata from CurseForge.".to_string())?;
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
            .map_err(|_| "Could not load changelog from CurseForge.".to_string())?;

        if !resp.status().is_success() {
            return Err("Changelog is currently unavailable on CurseForge.".to_string());
        }

        let body: ApiResponse<String> = resp
            .json()
            .await
            .map_err(|_| "Could not read changelog from CurseForge.".to_string())?;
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
            .map_err(|_| "Could not reach CurseForge to match installed addons.".to_string())?;

        if !resp.status().is_success() {
            return Err("CurseForge addon matching is temporarily unavailable.".to_string());
        }

        let body: ApiResponse<CfFingerprintResult> = resp
            .json()
            .await
            .map_err(|_| "Received an invalid addon match response from CurseForge.".to_string())?;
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

pub fn parse_curseforge_slug(input: &str) -> Option<String> {
    let slug = shared_parse_cf_slug(input)?;
    if slug
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Some(slug)
    } else {
        None
    }
}

fn candidate_slug_from_query(query: &str) -> Option<String> {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in query.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch.is_ascii_whitespace() || ch == '-' || ch == '_') && !slug.is_empty() && !prev_dash
        {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.len() >= 2 && slug.len() <= 40 {
        Some(slug)
    } else {
        None
    }
}

pub fn cf_mod_to_search_result(
    m: CfMod,
    vt_id: u32,
    flavor: WowFlavor,
    channel: ReleaseChannel,
    installed_ids: &HashSet<String>,
) -> Option<SearchResult> {
    let best_idx = pick_best_index(&m.latest_files_indexes, vt_id, flavor, channel)?;
    let best_file_id = best_idx.file_id;
    let latest_file_id = Some(best_file_id.to_string());
    let latest_version = Some(best_idx.filename.clone());

    let allow_dist = m.allow_mod_distribution.unwrap_or(true);
    let manual_url = if allow_dist {
        None
    } else {
        Some(manual_download_url(&m.slug, best_file_id))
    };

    // Prioritize versions matching the active WoW flavor first on card badges
    let mut matching_gvs: Vec<String> = Vec::new();
    let mut other_gvs: Vec<String> = Vec::new();
    for idx in &m.latest_files_indexes {
        if idx.game_version_type_id == Some(vt_id)
            || (!flavor.patch_prefixes().is_empty() && flavor.matches_game_version(&idx.game_version))
        {
            if !matching_gvs.contains(&idx.game_version) {
                matching_gvs.push(idx.game_version.clone());
            }
        } else if !other_gvs.contains(&idx.game_version) {
            other_gvs.push(idx.game_version.clone());
        }
    }
    matching_gvs.extend(other_gvs);
    matching_gvs.truncate(4);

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

    let website_url = m.links.as_ref().and_then(|l| l.website_url.clone());
    let source_url = m.links.and_then(|l| l.source_url);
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
        website_url,
        manual_download_url: manual_url,
        source_url,
        latest_version,
        latest_file_id,
        allow_mod_distribution: allow_dist,
        categories,
        game_versions: matching_gvs,
        last_updated: m.date_modified,
        screenshots,
    })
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

    #[test]
    fn restricted_curseforge_mods_remain_visible_in_search_with_manual_url() {
        let m = CfMod {
            id: 61284,
            name: "Details! Damage Meter".to_string(),
            slug: "details".to_string(),
            summary: "Damage meter".to_string(),
            download_count: 382_000_000.0,
            allow_mod_distribution: Some(false),
            links: Some(CfLinks {
                website_url: Some("https://www.curseforge.com/wow/addons/details".to_string()),
                source_url: Some("https://github.com/Tercioo/Details-Damage-Meter".to_string()),
            }),
            logo: None,
            screenshots: Vec::new(),
            categories: Vec::new(),
            date_modified: None,
            authors: vec![CfAuthor {
                name: "Tercioo".to_string(),
            }],
            latest_files: Vec::new(),
            latest_files_indexes: vec![CfFileIndex {
                game_version: "1.60.1".to_string(),
                file_id: 77777,
                filename: "Details-Forever.zip".to_string(),
                release_type: 1,
                game_version_type_id: Some(88568),
            }],
        };

        let res = cf_mod_to_search_result(
            m,
            88568,
            WowFlavor::Forever,
            ReleaseChannel::Release,
            &HashSet::new(),
        )
        .expect("restricted mod must still appear in search");

        assert!(!res.allow_mod_distribution);
        assert_eq!(
            res.manual_download_url.as_deref(),
            Some("https://www.curseforge.com/wow/addons/details/download/77777")
        );
        assert_eq!(
            res.source_url.as_deref(),
            Some("https://github.com/Tercioo/Details-Damage-Meter")
        );
    }

    #[test]
    fn parses_curseforge_addon_urls() {
        assert_eq!(
            parse_curseforge_slug("https://www.curseforge.com/wow/addons/leatrix-plus/files"),
            Some("leatrix-plus".to_string())
        );
        assert_eq!(parse_curseforge_slug("details"), None);
    }
}
