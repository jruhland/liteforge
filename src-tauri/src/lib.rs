pub mod backup;
pub mod companion;
pub mod deeplink;
pub mod discovery;
pub mod fingerprint;
pub mod installer;
pub mod market;
pub mod models;
pub mod ota_ui;
pub mod providers;
pub mod store;
pub mod toc;
pub mod updater;

use base64::Engine;
use futures_util::StreamExt;
use models::{
    AddonDetails, AddonHealthIssue, AddonProgressEvent, ApiKeyStatus, AppConfig,
    ExportedAddonEntry, ExportedAddonPack, InstalledAddonView, MarketSnapshot, ProviderKind,
    ReleaseChannel, SavedVarItem, SearchResult, TrackedAddon, TradeskillSnapshot, UpdateStatus,
    WowClient,
};
use providers::curseforge::{self, CurseForgeClient, ProxiedCfKey};
use providers::github_catalog;
use providers::open_sources::{self, WowiEntry};
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use store::Store;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State, WindowEvent,
};
use tokio::sync::Mutex;

pub struct AppState {
    http: Client,
    store: Store,
    wowi_cache: Mutex<Option<Vec<WowiEntry>>>,
    cf_proxied_key: Arc<ProxiedCfKey>,
}

impl AppState {
    fn new() -> Result<Self, String> {
        let http = Client::builder()
            .user_agent("LiteForge/0.1.0")
            .build()
            .map_err(|e| format!("Failed creating HTTP client: {}", e))?;
        let store = Store::new()?;
        Ok(Self {
            cf_proxied_key: Arc::new(ProxiedCfKey::new(http.clone())),
            http,
            store,
            wowi_cache: Mutex::new(None),
        })
    }

    async fn get_wowi_catalog(&self) -> Result<Vec<WowiEntry>, String> {
        let mut guard = self.wowi_cache.lock().await;
        if let Some(cached) = guard.as_ref() {
            return Ok(cached.clone());
        }
        let catalog = open_sources::fetch_wowi_catalog(&self.http).await?;
        *guard = Some(catalog.clone());
        Ok(catalog)
    }

    fn cf_client(&self) -> CurseForgeClient {
        CurseForgeClient::with_proxied_key(
            self.http.clone(),
            self.cf_proxied_key.clone(),
            self.store.user_cf_api_key().map(|(k, _)| k),
        )
    }
}

#[tauri::command]
fn discover_wow_clients(state: State<'_, AppState>) -> Vec<WowClient> {
    let cfg = state.store.load_config();
    discovery::discover_clients(&cfg.custom_paths)
}

#[tauri::command]
fn add_custom_wow_path(state: State<'_, AppState>, path: String) -> Result<Vec<WowClient>, String> {
    let mut cfg = state.store.load_config();
    if !cfg.custom_paths.contains(&path) {
        cfg.custom_paths.push(path);
        state.store.save_config(&cfg)?;
    }
    Ok(discovery::discover_clients(&cfg.custom_paths))
}

#[tauri::command]
fn remove_custom_wow_path(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<WowClient>, String> {
    let mut cfg = state.store.load_config();
    cfg.custom_paths.retain(|p| p != &path);
    state.store.save_config(&cfg)?;
    Ok(discovery::discover_clients(&cfg.custom_paths))
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.store.load_config()
}

#[tauri::command]
fn save_config(state: State<'_, AppState>, config: AppConfig) -> Result<(), String> {
    state.store.save_config(&config)
}

#[tauri::command]
fn get_api_key_status(state: State<'_, AppState>) -> ApiKeyStatus {
    state.store.cf_api_key_status()
}

#[tauri::command]
fn get_app_version() -> String {
    ota_ui::active_ui_version()
}

#[tauri::command]
fn get_active_ota_ui() -> Option<ota_ui::OtaUiPayload> {
    ota_ui::get_active_ota_ui()
}

#[tauri::command]
async fn check_ota_ui_update(
    state: State<'_, AppState>,
) -> Result<Option<ota_ui::OtaUiUpdateInfo>, String> {
    ota_ui::check_ota_ui_update(&state.http).await
}

#[tauri::command]
async fn install_ota_ui_update(state: State<'_, AppState>) -> Result<String, String> {
    ota_ui::install_ota_ui_update(&state.http).await
}

#[tauri::command]
fn clear_ota_ui() -> Result<(), String> {
    ota_ui::clear_ota_ui()
}

#[tauri::command]
async fn check_github_app_update(
    state: State<'_, AppState>,
) -> Result<Option<updater::AvailableAppUpdate>, String> {
    updater::check_github_release(&state.http, &ota_ui::active_ui_version()).await
}

#[tauri::command]
fn parse_deeplink_url(url: String) -> Option<deeplink::DeepLinkInstall> {
    deeplink::parse_deeplink(&url)
}

#[tauri::command]
async fn scan_installed_addons(
    state: State<'_, AppState>,
    client: WowClient,
    check_remote: bool,
) -> Result<Vec<InstalledAddonView>, String> {
    let addons_dir = Path::new(&client.addons_path);
    let local_folders = toc::scan_addons_dir(addons_dir, client.flavor);
    let tracked_list = state.store.get_tracked_addons(&client.addons_path);

    let cfg = state.store.load_config();
    let cf_client = Some(state.cf_client());

    let mut folder_by_name: HashMap<String, &toc::LocalAddonFolder> = HashMap::new();
    for f in &local_folders {
        folder_by_name.insert(f.folder_name.to_ascii_lowercase(), f);
    }

    let mut claimed_folders: HashSet<String> = HashSet::new();
    let mut views: Vec<InstalledAddonView> = Vec::new();

    // 1. Reconcile tracked addons that still exist on disk
    let mut cf_mod_ids_to_query: HashSet<u32> = HashSet::new();
    let mut active_tracked: Vec<TrackedAddon> = Vec::new();

    for t in tracked_list {
        let still_exists = t
            .folders
            .iter()
            .any(|f| folder_by_name.contains_key(&f.to_ascii_lowercase()));
        if !still_exists {
            continue;
        }
        for f in &t.folders {
            claimed_folders.insert(f.to_ascii_lowercase());
        }
        if t.provider == ProviderKind::CurseForge {
            if let Ok(mid) = t.external_id.parse::<u32>() {
                cf_mod_ids_to_query.insert(mid);
            }
        }
        active_tracked.push(t);
    }

    // 2. For unclaimed folders, attempt CurseForge fingerprinting when checking remote
    let mut fp_matches_by_folder: HashMap<String, (u32, u32, String)> = HashMap::new();
    if check_remote {
        if let Some(cf) = &cf_client {
            let mut fp_to_folder: HashMap<u32, String> = HashMap::new();
            let mut fps: Vec<u32> = Vec::new();

            for f in &local_folders {
                if claimed_folders.contains(&f.folder_name.to_ascii_lowercase()) {
                    continue;
                }
                if let Some(fp) = fingerprint::compute_folder_fingerprint(&f.path) {
                    fp_to_folder.insert(fp, f.folder_name.clone());
                    fps.push(fp);
                }
            }

            if !fps.is_empty() {
                if let Ok(res) = cf.match_fingerprints(&fps).await {
                    for m in res.exact_matches {
                        for module in &m.file.modules {
                            if let Some(folder_name) = fp_to_folder.get(&(module.fingerprint as u32))
                            {
                                fp_matches_by_folder.insert(
                                    folder_name.to_ascii_lowercase(),
                                    (m.id, m.file.id, m.file.display_name.clone()),
                                );
                                cf_mod_ids_to_query.insert(m.id);
                            }
                        }
                    }
                }
            }
        }
    }

    // Also gather any unclaimed `X-Curse-Project-ID` tags from `.toc`
    for f in &local_folders {
        if !claimed_folders.contains(&f.folder_name.to_ascii_lowercase()) {
            if let Some(cid) = f.curse_project_id {
                cf_mod_ids_to_query.insert(cid);
            }
        }
    }

    // Fetch CurseForge metadata in one batch call
    let mut cf_mods: HashMap<u32, curseforge::CfMod> = HashMap::new();
    let mut cf_vt_id: Option<u32> = client.flavor.default_cf_version_type_id();
    if check_remote {
        if let Some(cf) = &cf_client {
            cf_vt_id = cf.resolve_version_type_id(client.flavor).await.ok();
            let ids: Vec<u32> = cf_mod_ids_to_query.into_iter().collect();
            if let Ok(mods) = cf.get_mods_batch(&ids).await {
                for m in mods {
                    cf_mods.insert(m.id, m);
                }
            }
        }
    }

    // Fetch WoWInterface catalog only if needed
    let needs_wowi = check_remote
        && (active_tracked
            .iter()
            .any(|t| t.provider == ProviderKind::WowInterface)
            || local_folders.iter().any(|f| {
                !claimed_folders.contains(&f.folder_name.to_ascii_lowercase())
                    && f.wowi_id.is_some()
            }));
    let wowi_map: HashMap<String, WowiEntry> = if needs_wowi {
        state
            .get_wowi_catalog()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.id.to_string(), e))
            .collect()
    } else {
        HashMap::new()
    };

    // Build views for tracked addons
    for t in active_tracked {
        let has_rollback =
            backup::has_rollback_snapshot(&client.addons_path, t.provider, &t.external_id);
        let mut view = InstalledAddonView {
            id: format!("{:?}:{}", t.provider, t.external_id),
            provider: t.provider,
            external_id: Some(t.external_id.clone()),
            name: t.name.clone(),
            author: t.author.clone(),
            summary: String::new(),
            installed_version: t.installed_version.clone(),
            latest_version: None,
            latest_file_id: None,
            status: if t.pinned {
                UpdateStatus::Pinned
            } else {
                UpdateStatus::Unknown
            },
            folders: t.folders.clone(),
            website_url: t.website_url.clone(),
            manual_download_url: None,
            thumbnail_url: t.thumbnail_url.clone(),
            game_version: None,
            pinned: t.pinned,
            has_rollback,
        };

        if check_remote {
            match t.provider {
                ProviderKind::CurseForge => {
                    if let Ok(mid) = t.external_id.parse::<u32>() {
                        if let Some(m) = cf_mods.get(&mid) {
                            view.summary = m.summary.clone();
                            view.thumbnail_url =
                                m.logo.as_ref().and_then(|l| l.thumbnail_url.clone());
                            view.website_url =
                                m.links.as_ref().and_then(|l| l.website_url.clone());
                            if let Some(vt) = cf_vt_id {
                                if let Some(best) = curseforge::pick_best_index(
                                    &m.latest_files_indexes,
                                    vt,
                                    client.flavor,
                                    t.release_channel,
                                ) {
                                    view.latest_version = Some(best.filename.clone());
                                    view.latest_file_id = Some(best.file_id.to_string());
                                    view.game_version = Some(best.game_version.clone());
                                    let is_same = t
                                        .installed_file_id
                                        .as_deref()
                                        .map(|id| id == best.file_id.to_string())
                                        .unwrap_or_else(|| {
                                            versions_look_same(&t.installed_version, &best.filename)
                                        });
                                    if is_same {
                                        view.status = UpdateStatus::UpToDate;
                                    } else {
                                        view.status = UpdateStatus::UpdateAvailable;
                                    }
                                }
                            }
                        }
                    }
                }
                ProviderKind::WowInterface => {
                    if let Some(entry) = wowi_map.get(&t.external_id) {
                        view.latest_version = Some(entry.version.clone());
                        view.latest_file_id = Some(entry.version.clone());
                        view.status = if entry.version == t.installed_version {
                            UpdateStatus::UpToDate
                        } else {
                            UpdateStatus::UpdateAvailable
                        };
                    }
                }
                ProviderKind::TukUi => {
                    if let Ok(entry) = open_sources::fetch_tukui_addon(&state.http, &t.external_id).await
                    {
                        view.latest_version = Some(entry.version.clone());
                        view.latest_file_id = Some(entry.version.clone());
                        view.status = if entry.version == t.installed_version {
                            UpdateStatus::UpToDate
                        } else {
                            UpdateStatus::UpdateAvailable
                        };
                    }
                }
                ProviderKind::GitHub => {
                    if let Ok(rel) =
                        open_sources::resolve_github_latest(&state.http, &t.external_id, client.flavor)
                            .await
                    {
                        view.latest_version = Some(rel.version.clone());
                        view.latest_file_id = Some(rel.version.clone());
                        view.status = if rel.version == t.installed_version {
                            UpdateStatus::UpToDate
                        } else {
                            UpdateStatus::UpdateAvailable
                        };
                    }
                }
                ProviderKind::Local => {}
            }
        }

        if t.pinned {
            view.status = UpdateStatus::Pinned;
        }
        views.push(view);
    }

    // 3. Group remaining untracked folders (merge multi-folder CurseForge matches by mod_id)
    let mut grouped_cf: HashMap<u32, Vec<&toc::LocalAddonFolder>> = HashMap::new();
    let mut untracked_singles: Vec<&toc::LocalAddonFolder> = Vec::new();

    for f in &local_folders {
        let key = f.folder_name.to_ascii_lowercase();
        if claimed_folders.contains(&key) {
            continue;
        }
        // Respect the user's preferred provider when an untracked folder advertises multiple IDs
        let prefer_wowi =
            cfg.preferred_provider == ProviderKind::WowInterface && f.wowi_id.is_some();
        if prefer_wowi {
            untracked_singles.push(f);
        } else if let Some((mid, _, _)) = fp_matches_by_folder.get(&key) {
            grouped_cf.entry(*mid).or_default().push(f);
        } else if let Some(mid) = f.curse_project_id {
            // ALWAYS treat folders declaring `## X-Curse-Project-ID` as CurseForge,
            // never misclassify them as Local even when offline or check_remote == false.
            grouped_cf.entry(mid).or_default().push(f);
        } else {
            untracked_singles.push(f);
        }
    }

    for (mid, folders) in grouped_cf {
        let mut folder_names: Vec<String> = folders.iter().map(|f| f.folder_name.clone()).collect();
        // Attach any untracked `X-Part-Of` sub-folders that belong to this addon
        let parent_names: HashSet<String> = folder_names
            .iter()
            .map(|n| n.to_ascii_lowercase())
            .collect();
        for f in &local_folders {
            if let Some(part) = &f.part_of {
                if parent_names.contains(&part.to_ascii_lowercase())
                    && !folder_names.contains(&f.folder_name)
                {
                    folder_names.push(f.folder_name.clone());
                }
            }
        }

        let first = folders[0];
        let matched_file = folders
            .iter()
            .find_map(|f| fp_matches_by_folder.get(&f.folder_name.to_ascii_lowercase()));

        let installed_file_id = matched_file.map(|(_, fid, _)| *fid);
        let installed_ver = matched_file
            .map(|(_, _, name)| name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| first.version.clone());

        let mut view = InstalledAddonView {
            id: format!("cf:{}", mid),
            provider: ProviderKind::CurseForge,
            external_id: Some(mid.to_string()),
            name: first.title.clone(),
            author: first.author.clone(),
            summary: first.notes.clone(),
            installed_version: installed_ver.clone(),
            latest_version: None,
            latest_file_id: None,
            status: UpdateStatus::Unknown,
            folders: folder_names.clone(),
            website_url: None,
            manual_download_url: None,
            thumbnail_url: None,
            game_version: first.interface.clone(),
            pinned: false,
            has_rollback: backup::has_rollback_snapshot(
                &client.addons_path,
                ProviderKind::CurseForge,
                &mid.to_string(),
            ),
        };

        if let Some(m) = cf_mods.get(&mid) {
            view.name = m.name.clone();
            view.author = m
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| first.author.clone());
            view.summary = m.summary.clone();
            view.thumbnail_url = m.logo.as_ref().and_then(|l| l.thumbnail_url.clone());
            view.website_url = m.links.as_ref().and_then(|l| l.website_url.clone());

            if let Some(vt) = cf_vt_id {
                if let Some(best) = curseforge::pick_best_index(
                    &m.latest_files_indexes,
                    vt,
                    client.flavor,
                    cfg.default_channel,
                ) {
                    view.latest_version = Some(best.filename.clone());
                    view.latest_file_id = Some(best.file_id.to_string());
                    view.game_version = Some(best.game_version.clone());
                    let is_same = installed_file_id == Some(best.file_id)
                        || (installed_file_id.is_none()
                            && versions_look_same(&view.installed_version, &best.filename));
                    if is_same {
                        view.status = UpdateStatus::UpToDate;
                    } else if installed_file_id.is_some() || !view.installed_version.is_empty() {
                        view.status = UpdateStatus::UpdateAvailable;
                    } else {
                        view.status = UpdateStatus::Unknown;
                    }
                }
            }
        }

        // Persist reconciled CurseForge addon so LiteForge never loses track of it
        let _ = state.store.upsert_tracked_addon(
            &client.addons_path,
            TrackedAddon {
                provider: ProviderKind::CurseForge,
                external_id: mid.to_string(),
                name: view.name.clone(),
                author: view.author.clone(),
                installed_version: view.installed_version.clone(),
                installed_file_id: installed_file_id.map(|id| id.to_string()),
                folders: folder_names,
                website_url: view.website_url.clone(),
                thumbnail_url: view.thumbnail_url.clone(),
                release_channel: cfg.default_channel,
                pinned: false,
            },
        );
        views.push(view);
    }

    for f in untracked_singles {
        // Skip sub-modules that declare `X-Part-Of` pointing to another installed folder
        if let Some(parent) = &f.part_of {
            if folder_by_name.contains_key(&parent.to_ascii_lowercase()) {
                continue;
            }
        }

        // Check if it's ElvUI / Tukui
        let lower_name = f.folder_name.to_ascii_lowercase();
        if lower_name == "elvui" || lower_name == "tukui" {
            let mut status = UpdateStatus::Unknown;
            let mut latest_ver = None;
            if check_remote {
                if let Ok(entry) = open_sources::fetch_tukui_addon(&state.http, &lower_name).await {
                    status = if entry.version == f.version {
                        UpdateStatus::UpToDate
                    } else {
                        UpdateStatus::UpdateAvailable
                    };
                    latest_ver = Some(entry.version);
                }
            }
            views.push(InstalledAddonView {
                id: format!("tukui:{}", lower_name),
                provider: ProviderKind::TukUi,
                external_id: Some(lower_name),
                name: f.title.clone(),
                author: f.author.clone(),
                summary: f.notes.clone(),
                installed_version: f.version.clone(),
                latest_version: latest_ver.clone(),
                latest_file_id: latest_ver,
                status,
                folders: vec![f.folder_name.clone()],
                website_url: Some("https://www.tukui.org".to_string()),
                manual_download_url: None,
                thumbnail_url: None,
                game_version: f.interface.clone(),
                pinned: false,
                has_rollback: false,
            });
            continue;
        }

        // Check if it has an X-WoWI-ID
        if let Some(wid) = &f.wowi_id {
            let entry = wowi_map.get(wid);
            let latest_ver = entry.map(|e| e.version.clone());
            let status = match &latest_ver {
                Some(lv) if lv == &f.version => UpdateStatus::UpToDate,
                Some(_) => UpdateStatus::UpdateAvailable,
                None => UpdateStatus::Unknown,
            };
            views.push(InstalledAddonView {
                id: format!("wowi:{}", wid),
                provider: ProviderKind::WowInterface,
                external_id: Some(wid.clone()),
                name: f.title.clone(),
                author: f.author.clone(),
                summary: f.notes.clone(),
                installed_version: f.version.clone(),
                latest_version: latest_ver.clone(),
                latest_file_id: latest_ver,
                status,
                folders: vec![f.folder_name.clone()],
                website_url: entry
                    .map(|e| e.file_info_uri.clone())
                    .filter(|s| !s.is_empty()),
                manual_download_url: None,
                thumbnail_url: None,
                game_version: f.interface.clone(),
                pinned: false,
                has_rollback: false,
            });
            continue;
        }

        views.push(InstalledAddonView {
            id: format!("local:{}", f.folder_name),
            provider: ProviderKind::Local,
            external_id: None,
            name: f.title.clone(),
            author: f.author.clone(),
            summary: f.notes.clone(),
            installed_version: f.version.clone(),
            latest_version: None,
            latest_file_id: None,
            status: UpdateStatus::Unknown,
            folders: vec![f.folder_name.clone()],
            website_url: None,
            manual_download_url: None,
            thumbnail_url: None,
            game_version: f.interface.clone(),
            pinned: false,
            has_rollback: false,
        });
    }

    // Sort: Updates available first, then Manual required, then Up to date, then Pinned, then Unknown
    views.sort_by(|a, b| {
        let rank = |s: UpdateStatus| match s {
            UpdateStatus::UpdateAvailable => 0,
            UpdateStatus::ManualDownloadRequired => 1,
            UpdateStatus::UpToDate => 2,
            UpdateStatus::Pinned => 3,
            UpdateStatus::Unknown => 4,
        };
        rank(a.status)
            .cmp(&rank(b.status))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(views)
}

fn normalize_addon_dedupe_key(name: &str) -> String {
    let mut s = name.to_ascii_lowercase();
    for suffix in [
        " bossmods",
        " nameplates",
        " damage meter",
        " - classic",
        " (classic)",
        " - era",
        " - retail",
        " - forever",
        " addon",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.to_string();
        }
    }
    let clean: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if clean == "weakauras2" {
        return "weakauras".to_string();
    }
    clean
}

fn provider_dedupe_rank(p: ProviderKind) -> u8 {
    match p {
        ProviderKind::TukUi => 0,
        ProviderKind::CurseForge => 1,
        ProviderKind::WowInterface => 2,
        ProviderKind::GitHub => 3,
        ProviderKind::Local => 4,
    }
}

fn merge_and_dedupe_search_results(
    results: Vec<SearchResult>,
    query: &str,
    sort_field: u32,
) -> Vec<SearchResult> {
    let mut deduped: HashMap<String, SearchResult> = HashMap::new();
    for item in results {
        let key = normalize_addon_dedupe_key(&item.name);
        if key.is_empty() {
            continue;
        }
        match deduped.get(&key) {
            None => {
                deduped.insert(key, item);
            }
            Some(existing) => {
                // Prefer installed entry, then canonical provider rank, then higher download count
                let replace = (item.installed && !existing.installed)
                    || (item.installed == existing.installed
                        && (provider_dedupe_rank(item.provider)
                            < provider_dedupe_rank(existing.provider)
                            || (provider_dedupe_rank(item.provider)
                                == provider_dedupe_rank(existing.provider)
                                && item.download_count > existing.download_count)));
                if replace {
                    deduped.insert(key, item);
                }
            }
        }
    }

    let q_norm = query.trim().to_ascii_lowercase();
    let mut out: Vec<SearchResult> = deduped.into_values().collect();
    out.sort_by(|a, b| {
        if !q_norm.is_empty() {
            let a_name = a.name.to_ascii_lowercase();
            let b_name = b.name.to_ascii_lowercase();
            let a_rank: u8 = if a_name == q_norm {
                0
            } else if a_name.starts_with(&q_norm) {
                1
            } else if a_name.contains(&q_norm) {
                2
            } else {
                3
            };
            let b_rank: u8 = if b_name == q_norm {
                0
            } else if b_name.starts_with(&q_norm) {
                1
            } else if b_name.contains(&q_norm) {
                2
            } else {
                3
            };
            if a_rank != b_rank {
                return a_rank.cmp(&b_rank);
            }
        }

        if sort_field == 3 {
            b.last_updated
                .cmp(&a.last_updated)
                .then_with(|| b.download_count.cmp(&a.download_count))
        } else {
            b.download_count
                .cmp(&a.download_count)
                .then_with(|| provider_dedupe_rank(a.provider).cmp(&provider_dedupe_rank(b.provider)))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        }
    });
    out
}

#[tauri::command]
async fn search_addons(
    state: State<'_, AppState>,
    client: WowClient,
    query: String,
    provider: String,
    sort_field: u32,
    category_ids: Option<Vec<u32>>,
    page: Option<u32>,
) -> Result<Vec<SearchResult>, String> {
    let page = page.unwrap_or(0);
    let cats = category_ids.unwrap_or_default();
    let installed_ids: HashSet<String> = state
        .store
        .get_tracked_addons(&client.addons_path)
        .into_iter()
        .map(|a| a.external_id)
        .collect();

    let cfg = state.store.load_config();

    // Direct GitHub repo URL or `owner/repo` lookup
    if query.contains('/') && open_sources::parse_github_repo(&query).is_some() {
        let repo = open_sources::parse_github_repo(&query).unwrap();
        let rel = open_sources::resolve_github_latest(&state.http, &repo, client.flavor).await?;
        return Ok(vec![SearchResult {
            provider: ProviderKind::GitHub,
            installed: installed_ids.contains(&repo),
            external_id: repo.clone(),
            name: repo.split('/').nth(1).unwrap_or(&repo).to_string(),
            author: repo.split('/').next().unwrap_or_default().to_string(),
            summary: rel.summary,
            download_count: 0,
            thumbnail_url: None,
            website_url: Some(rel.html_url),
            latest_version: Some(rel.version.clone()),
            latest_file_id: Some(rel.version),
            allow_mod_distribution: true,
            categories: vec!["GitHub".to_string()],
            game_versions: Vec::new(),
            last_updated: None,
            screenshots: Vec::new(),
        }]);
    }

    match provider.as_str() {
        "all" => {
            let cf_cats: Vec<u32> = cats.iter().copied().filter(|&id| id >= 1000).collect();
            let wowi_cats: Vec<u32> = cats.iter().copied().filter(|&id| id < 1000).collect();
            let cf = state.cf_client();

            let cf_fut = cf.search(
                &query,
                client.flavor,
                sort_field,
                &cf_cats,
                page,
                &installed_ids,
                cfg.default_channel,
            );
            let wowi_fut = async {
                match state.get_wowi_catalog().await {
                    Ok(catalog) => open_sources::search_wowi_catalog(
                        &catalog,
                        &query,
                        client.flavor,
                        &wowi_cats,
                        sort_field,
                        page,
                        &installed_ids,
                    ),
                    Err(_) => Vec::new(),
                }
            };
            let tukui_fut = async {
                if page == 0 && cats.is_empty() {
                    open_sources::search_tukui(&state.http, &query, client.flavor, &installed_ids)
                        .await
                } else {
                    Vec::new()
                }
            };
            let gh_fut = async {
                if page == 0 {
                    let mut curated =
                        github_catalog::search_curated_github(&query, &wowi_cats, &installed_ids);
                    if !query.trim().is_empty() && curated.len() < 4 {
                        if let Ok(live) =
                            github_catalog::search_github_live(&state.http, &query, &installed_ids)
                                .await
                        {
                            curated.extend(live);
                        }
                    }
                    curated
                } else {
                    Vec::new()
                }
            };

            let (cf_res, wowi_res, tukui_res, gh_res) =
                tokio::join!(cf_fut, wowi_fut, tukui_fut, gh_fut);

            let mut combined = Vec::new();
            if let Ok(cf_items) = cf_res {
                combined.extend(cf_items);
            }
            combined.extend(wowi_res);
            combined.extend(tukui_res);
            combined.extend(gh_res);

            Ok(merge_and_dedupe_search_results(
                combined, &query, sort_field,
            ))
        }
        "github" => {
            let mut curated =
                github_catalog::search_curated_github(&query, &cats, &installed_ids);
            if !query.trim().is_empty() && curated.len() < 5 {
                if let Ok(live) =
                    github_catalog::search_github_live(&state.http, &query, &installed_ids).await
                {
                    let existing: HashSet<String> = curated
                        .iter()
                        .map(|r| r.external_id.to_ascii_lowercase())
                        .collect();
                    for item in live {
                        if !existing.contains(&item.external_id.to_ascii_lowercase()) {
                            curated.push(item);
                        }
                    }
                }
            }
            Ok(curated)
        }
        "wowinterface" => {
            let catalog = state.get_wowi_catalog().await?;
            Ok(open_sources::search_wowi_catalog(
                &catalog,
                &query,
                client.flavor,
                &cats,
                sort_field,
                page,
                &installed_ids,
            ))
        }
        "tukui" => {
            Ok(open_sources::search_tukui(&state.http, &query, client.flavor, &installed_ids).await)
        }
        _ => {
            let cf = state.cf_client();
            cf.search(
                &query,
                client.flavor,
                sort_field,
                &cats,
                page,
                &installed_ids,
                cfg.default_channel,
            )
            .await
        }
    }
}

#[tauri::command]
async fn get_addon_details(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
) -> Result<AddonDetails, String> {
    let cfg = state.store.load_config();
    match provider {
        ProviderKind::CurseForge => {
            let cf = state.cf_client();
            let mod_id: u32 = external_id
                .parse()
                .map_err(|_| format!("Invalid CurseForge mod ID: {}", external_id))?;
            cf.get_mod_details(mod_id, client.flavor, cfg.default_channel)
                .await
        }
        ProviderKind::WowInterface => open_sources::get_wowi_details(&state.http, &external_id).await,
        ProviderKind::TukUi => {
            let entry = open_sources::fetch_tukui_addon(&state.http, &external_id).await?;
            Ok(AddonDetails {
                provider: ProviderKind::TukUi,
                external_id: external_id.clone(),
                name: entry.name,
                author: entry.author.unwrap_or_else(|| "Tukui".to_string()),
                summary: entry.small_desc.clone().unwrap_or_default(),
                description: entry.desc.or(entry.small_desc).unwrap_or_default(),
                download_count: 0,
                thumbnail_url: None,
                website_url: entry
                    .web_url
                    .or_else(|| Some(format!("https://www.tukui.org/{}", external_id))),
                last_updated: entry.last_update,
                categories: vec!["UI Suite".to_string()],
                game_versions: entry.patch,
                screenshots: Vec::new(),
                allow_mod_distribution: true,
                latest_version: Some(entry.version.clone()),
                latest_file_id: Some(entry.version.clone()),
                files: vec![models::AddonFileInfo {
                    file_id: entry.version.clone(),
                    display_name: format!("v{}", entry.version),
                    game_version: String::new(),
                    release_type: ReleaseChannel::Release,
                }],
            })
        }
        ProviderKind::GitHub => {
            let rel =
                open_sources::resolve_github_latest(&state.http, &external_id, client.flavor)
                    .await?;
            Ok(AddonDetails {
                provider: ProviderKind::GitHub,
                external_id: external_id.clone(),
                name: external_id
                    .split('/')
                    .nth(1)
                    .unwrap_or(&external_id)
                    .to_string(),
                author: external_id.split('/').next().unwrap_or_default().to_string(),
                summary: rel.summary.clone(),
                description: rel.summary,
                download_count: 0,
                thumbnail_url: None,
                website_url: Some(rel.html_url),
                last_updated: None,
                categories: vec!["GitHub".to_string()],
                game_versions: Vec::new(),
                screenshots: Vec::new(),
                allow_mod_distribution: true,
                latest_version: Some(rel.version.clone()),
                latest_file_id: Some(rel.version.clone()),
                files: vec![models::AddonFileInfo {
                    file_id: rel.version.clone(),
                    display_name: rel.version,
                    game_version: client.flavor.display_name().to_string(),
                    release_type: ReleaseChannel::Release,
                }],
            })
        }
        ProviderKind::Local => Err("No remote details available for local-only addons".to_string()),
    }
}

#[tauri::command]
async fn get_addon_changelog(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
    file_id: Option<String>,
) -> Result<String, String> {
    let cfg = state.store.load_config();
    match provider {
        ProviderKind::CurseForge => {
            let cf = state.cf_client();
            let mod_id: u32 = external_id
                .parse()
                .map_err(|_| format!("Invalid CurseForge mod ID: {}", external_id))?;
            let resolved_file_id: u32 = match file_id.and_then(|s| s.parse::<u32>().ok()) {
                Some(id) => id,
                None => {
                    let cf_mod = cf.get_mod(mod_id).await?;
                    let vt_id = cf.resolve_version_type_id(client.flavor).await?;
                    curseforge::pick_best_index(
                        &cf_mod.latest_files_indexes,
                        vt_id,
                        client.flavor,
                        cfg.default_channel,
                    )
                    .map(|i| i.file_id)
                    .ok_or_else(|| "No compatible file found for changelog".to_string())?
                }
            };
            cf.get_file_changelog(mod_id, resolved_file_id).await
        }
        ProviderKind::GitHub => {
            let rel =
                open_sources::resolve_github_latest(&state.http, &external_id, client.flavor)
                    .await?;
            Ok(rel.summary)
        }
        ProviderKind::WowInterface => {
            let d = open_sources::get_wowi_details(&state.http, &external_id).await?;
            Ok(d.description)
        }
        ProviderKind::TukUi => {
            let entry = open_sources::fetch_tukui_addon(&state.http, &external_id).await?;
            Ok(entry.desc.or(entry.small_desc).unwrap_or_default())
        }
        ProviderKind::Local => Ok(String::new()),
    }
}

#[tauri::command]
fn scan_addon_health(
    state: State<'_, AppState>,
    client: WowClient,
) -> Result<Vec<AddonHealthIssue>, String> {
    let addons_dir = Path::new(&client.addons_path);
    if !addons_dir.exists() {
        return Ok(Vec::new());
    }

    let tracked = state.store.get_tracked_addons(&client.addons_path);
    let mut tracked_folders: HashSet<String> = HashSet::new();
    for t in &tracked {
        for f in &t.folders {
            tracked_folders.insert(f.to_ascii_lowercase());
        }
    }

    let mut issues = Vec::new();
    let entries = std::fs::read_dir(addons_dir)
        .map_err(|e| format!("Failed to read AddOns directory: {}", e))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.to_ascii_lowercase().starts_with("blizzard_") {
            continue;
        }

        let mut file_count = 0usize;
        let mut has_toc = false;
        if let Ok(sub) = std::fs::read_dir(&path) {
            for item in sub.flatten() {
                file_count += 1;
                if item
                    .path()
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("toc"))
                    .unwrap_or(false)
                {
                    has_toc = true;
                }
            }
        }

        if file_count == 0 {
            issues.push(AddonHealthIssue {
                folder_name: name,
                kind: "empty_folder".to_string(),
                reason: "Empty directory left behind in Interface/AddOns".to_string(),
            });
        } else if !has_toc && !tracked_folders.contains(&name.to_ascii_lowercase()) {
            issues.push(AddonHealthIssue {
                folder_name: name,
                kind: "missing_toc".to_string(),
                reason: "Untracked folder with no .toc file (WoW cannot load it)".to_string(),
            });
        }
    }

    issues.sort_by(|a, b| a.folder_name.to_lowercase().cmp(&b.folder_name.to_lowercase()));
    Ok(issues)
}

#[tauri::command]
fn clean_addon_folders(client: WowClient, folders: Vec<String>) -> Result<Vec<String>, String> {
    let addons_dir = Path::new(&client.addons_path);
    let mut removed = Vec::new();
    for folder in folders {
        if folder.is_empty()
            || folder.contains('/')
            || folder.contains('\\')
            || folder.contains("..")
            || folder.to_ascii_lowercase().starts_with("blizzard_")
        {
            continue;
        }
        let target = addons_dir.join(&folder);
        if target.is_dir() {
            std::fs::remove_dir_all(&target)
                .map_err(|e| format!("Failed to remove '{}': {}", folder, e))?;
            removed.push(folder);
        }
    }
    Ok(removed)
}

#[tauri::command]
async fn install_addon(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
    file_id: Option<String>,
    progress_key: Option<String>,
) -> Result<InstalledAddonView, String> {
    let cfg = state.store.load_config();
    let addons_dir = Path::new(&client.addons_path);
    let pkey = progress_key.unwrap_or_else(|| format!("{:?}:{}", provider, external_id));

    let emit_progress = |stage: &str, percent: Option<u8>| {
        let _ = app.emit(
            "addon-progress",
            AddonProgressEvent {
                key: pkey.clone(),
                stage: stage.to_string(),
                percent,
            },
        );
    };

    let owned_by_others =
        state
            .store
            .folders_owned_by_others(&client.addons_path, provider, Some(&external_id));
    let existing_tracked = state
        .store
        .get_tracked_addons(&client.addons_path)
        .into_iter()
        .find(|a| a.provider == provider && a.external_id == external_id);
    let was_pinned = existing_tracked.as_ref().map(|a| a.pinned).unwrap_or(false);
    let old_folders: Vec<String> = existing_tracked
        .map(|a| {
            a.folders
                .into_iter()
                .filter(|f| !owned_by_others.contains(&f.to_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default();

    // Save rollback snapshot of currently installed folders before overwriting
    if !old_folders.is_empty() {
        let _ = backup::save_rollback_snapshot(addons_dir, provider, &external_id, &old_folders);
    }

    let result: Result<InstalledAddonView, String> = match provider {
        ProviderKind::CurseForge => {
            let cf = state.cf_client();
            let mod_id: u32 = external_id
                .parse()
                .map_err(|_| format!("Invalid CurseForge mod ID: {}", external_id))?;

            let cf_mod = cf.get_mod(mod_id).await?;
            let vt_id = cf.resolve_version_type_id(client.flavor).await?;
            let resolved_file_id: u32 = match file_id.and_then(|s| s.parse::<u32>().ok()) {
                Some(id) => id,
                None => curseforge::pick_best_index(
                    &cf_mod.latest_files_indexes,
                    vt_id,
                    client.flavor,
                    cfg.default_channel,
                )
                .map(|i| i.file_id)
                .ok_or_else(|| {
                    format!(
                        "No compatible {} file found for '{}' on CurseForge",
                        client.flavor.display_name(),
                        cf_mod.name
                    )
                })?,
            };

            let cf_file = cf.get_file(mod_id, resolved_file_id).await?;
            let Some(download_url) = cf_file.download_url else {
                if let Ok(catalog) = state.get_wowi_catalog().await {
                    let target_name = cf_mod.name.trim().to_ascii_lowercase();
                    if let Some(wowi_match) = catalog.iter().find(|e| {
                        e.title.trim().eq_ignore_ascii_case(&target_name)
                            && (client.flavor.patch_prefixes().is_empty()
                                || e.game_versions
                                    .iter()
                                    .any(|v| client.flavor.matches_game_version(v)))
                    }) {
                        let detail = open_sources::fetch_wowi_file_detail(
                            &state.http,
                            &wowi_match.id.to_string(),
                        )
                        .await?;
                        let bytes =
                            download_bytes_with_progress(&state.http, &detail.download_uri, &emit_progress)
                                .await?;
                        emit_progress("extracting", None);
                        let folders =
                            installer::extract_addon_zip(&bytes, addons_dir, &old_folders)?;
                        let website_url = Some(format!(
                            "https://www.wowinterface.com/downloads/info{}.html",
                            detail.id
                        ));
                        let tracked = TrackedAddon {
                            provider: ProviderKind::WowInterface,
                            external_id: detail.id.to_string(),
                            name: detail.title.clone(),
                            author: detail.author.clone(),
                            installed_version: detail.version.clone(),
                            installed_file_id: Some(detail.version.clone()),
                            folders: folders.clone(),
                            website_url: website_url.clone(),
                            thumbnail_url: None,
                            release_channel: ReleaseChannel::Release,
                            pinned: was_pinned,
                        };
                        state
                            .store
                            .upsert_tracked_addon(&client.addons_path, tracked)?;
                        emit_progress("done", Some(100));
                        return Ok(InstalledAddonView {
                            id: format!("wow_interface:{}", detail.id),
                            provider: ProviderKind::WowInterface,
                            external_id: Some(detail.id.to_string()),
                            name: detail.title,
                            author: detail.author,
                            summary: String::new(),
                            installed_version: detail.version.clone(),
                            latest_version: Some(detail.version.clone()),
                            latest_file_id: Some(detail.version),
                            status: UpdateStatus::UpToDate,
                            folders,
                            website_url,
                            manual_download_url: None,
                            thumbnail_url: None,
                            game_version: None,
                            pinned: was_pinned,
                            has_rollback: !old_folders.is_empty(),
                        });
                    }
                }
                return Err(format!(
                    "'{}' has third-party API downloads disabled by its author on CurseForge and no matching {} mirror was found on WoWInterface.",
                    cf_mod.name,
                    client.flavor.display_name()
                ));
            };

            let bytes =
                download_bytes_with_progress(&state.http, &download_url, &emit_progress).await?;
            emit_progress("extracting", None);
            let folders = installer::extract_addon_zip(&bytes, addons_dir, &old_folders)?;

            let author = cf_mod
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let website_url = cf_mod.links.and_then(|l| l.website_url);
            let thumbnail_url = cf_mod.logo.and_then(|l| l.thumbnail_url);

            let tracked = TrackedAddon {
                provider: ProviderKind::CurseForge,
                external_id: mod_id.to_string(),
                name: cf_mod.name.clone(),
                author: author.clone(),
                installed_version: cf_file.display_name.clone(),
                installed_file_id: Some(resolved_file_id.to_string()),
                folders: folders.clone(),
                website_url: website_url.clone(),
                thumbnail_url: thumbnail_url.clone(),
                release_channel: cfg.default_channel,
                pinned: was_pinned,
            };
            state
                .store
                .upsert_tracked_addon(&client.addons_path, tracked)?;

            // Auto-install missing CurseForge Required Dependencies (relation_type == 3)
            let tracked_cf_ids: HashSet<String> = state
                .store
                .get_tracked_addons(&client.addons_path)
                .into_iter()
                .filter(|a| a.provider == ProviderKind::CurseForge)
                .map(|a| a.external_id)
                .collect();
            let mut installed_deps: Vec<String> = Vec::new();
            for dep in cf_file.dependencies.iter().filter(|d| d.relation_type == 3) {
                if dep.mod_id == mod_id || tracked_cf_ids.contains(&dep.mod_id.to_string()) {
                    continue;
                }
                if let Ok(dep_mod) = cf.get_mod(dep.mod_id).await {
                    if let Some(dep_idx) = curseforge::pick_best_index(
                        &dep_mod.latest_files_indexes,
                        vt_id,
                        client.flavor,
                        cfg.default_channel,
                    ) {
                        if let Ok(dep_file) = cf.get_file(dep.mod_id, dep_idx.file_id).await {
                            if let Some(dep_url) = dep_file.download_url {
                                if let Ok(dep_bytes) = download_bytes_with_progress(
                                    &state.http,
                                    &dep_url,
                                    &|_, _| {},
                                )
                                .await
                                {
                                    if let Ok(dep_folders) =
                                        installer::extract_addon_zip(&dep_bytes, addons_dir, &[])
                                    {
                                        let dep_tracked = TrackedAddon {
                                            provider: ProviderKind::CurseForge,
                                            external_id: dep.mod_id.to_string(),
                                            name: dep_mod.name.clone(),
                                            author: dep_mod
                                                .authors
                                                .first()
                                                .map(|a| a.name.clone())
                                                .unwrap_or_default(),
                                            installed_version: dep_file.display_name,
                                            installed_file_id: Some(dep_idx.file_id.to_string()),
                                            folders: dep_folders,
                                            website_url: dep_mod
                                                .links
                                                .and_then(|l| l.website_url),
                                            thumbnail_url: dep_mod
                                                .logo
                                                .and_then(|l| l.thumbnail_url),
                                            release_channel: cfg.default_channel,
                                            pinned: false,
                                        };
                                        let _ = state.store.upsert_tracked_addon(
                                            &client.addons_path,
                                            dep_tracked,
                                        );
                                        installed_deps.push(dep_mod.name);
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let summary_with_deps = if installed_deps.is_empty() {
                cf_mod.summary
            } else {
                format!(
                    "{} (+ installed dependencies: {})",
                    cf_mod.summary,
                    installed_deps.join(", ")
                )
            };

            Ok(InstalledAddonView {
                id: format!("curse_forge:{}", mod_id),
                provider: ProviderKind::CurseForge,
                external_id: Some(mod_id.to_string()),
                name: cf_mod.name,
                author,
                summary: summary_with_deps,
                installed_version: cf_file.display_name.clone(),
                latest_version: Some(cf_file.display_name),
                latest_file_id: Some(resolved_file_id.to_string()),
                status: UpdateStatus::UpToDate,
                folders,
                website_url,
                manual_download_url: None,
                thumbnail_url,
                game_version: cf_file.game_versions.first().cloned(),
                pinned: was_pinned,
                has_rollback: backup::has_rollback_snapshot(
                    &client.addons_path,
                    ProviderKind::CurseForge,
                    &mod_id.to_string(),
                ),
            })
        }
        ProviderKind::WowInterface => {
            let detail = open_sources::fetch_wowi_file_detail(&state.http, &external_id).await?;
            let bytes =
                download_bytes_with_progress(&state.http, &detail.download_uri, &emit_progress)
                    .await?;
            emit_progress("extracting", None);
            let folders = installer::extract_addon_zip(&bytes, addons_dir, &old_folders)?;
            let website_url = Some(format!(
                "https://www.wowinterface.com/downloads/info{}.html",
                detail.id
            ));

            let tracked = TrackedAddon {
                provider: ProviderKind::WowInterface,
                external_id: detail.id.to_string(),
                name: detail.title.clone(),
                author: detail.author.clone(),
                installed_version: detail.version.clone(),
                installed_file_id: Some(detail.version.clone()),
                folders: folders.clone(),
                website_url: website_url.clone(),
                thumbnail_url: None,
                release_channel: ReleaseChannel::Release,
                pinned: was_pinned,
            };
            state
                .store
                .upsert_tracked_addon(&client.addons_path, tracked)?;

            Ok(InstalledAddonView {
                id: format!("wow_interface:{}", detail.id),
                provider: ProviderKind::WowInterface,
                external_id: Some(detail.id.to_string()),
                name: detail.title,
                author: detail.author,
                summary: String::new(),
                installed_version: detail.version.clone(),
                latest_version: Some(detail.version.clone()),
                latest_file_id: Some(detail.version),
                status: UpdateStatus::UpToDate,
                folders,
                website_url,
                manual_download_url: None,
                thumbnail_url: None,
                game_version: None,
                pinned: was_pinned,
                has_rollback: backup::has_rollback_snapshot(
                    &client.addons_path,
                    ProviderKind::WowInterface,
                    &detail.id.to_string(),
                ),
            })
        }
        ProviderKind::TukUi => {
            let entry = open_sources::fetch_tukui_addon(&state.http, &external_id).await?;
            let bytes =
                download_bytes_with_progress(&state.http, &entry.url, &emit_progress).await?;
            emit_progress("extracting", None);
            let folders = installer::extract_addon_zip(&bytes, addons_dir, &old_folders)?;
            let author = entry.author.unwrap_or_else(|| "Tukui".to_string());
            let website_url = entry
                .web_url
                .or_else(|| Some(format!("https://www.tukui.org/{}", external_id)));

            let tracked = TrackedAddon {
                provider: ProviderKind::TukUi,
                external_id: external_id.clone(),
                name: entry.name.clone(),
                author: author.clone(),
                installed_version: entry.version.clone(),
                installed_file_id: Some(entry.version.clone()),
                folders: folders.clone(),
                website_url: website_url.clone(),
                thumbnail_url: None,
                release_channel: ReleaseChannel::Release,
                pinned: was_pinned,
            };
            state
                .store
                .upsert_tracked_addon(&client.addons_path, tracked)?;

            Ok(InstalledAddonView {
                id: format!("tuk_ui:{}", external_id),
                provider: ProviderKind::TukUi,
                external_id: Some(external_id.clone()),
                name: entry.name,
                author,
                summary: String::new(),
                installed_version: entry.version.clone(),
                latest_version: Some(entry.version.clone()),
                latest_file_id: Some(entry.version),
                status: UpdateStatus::UpToDate,
                folders,
                website_url,
                manual_download_url: None,
                thumbnail_url: None,
                game_version: None,
                pinned: was_pinned,
                has_rollback: backup::has_rollback_snapshot(
                    &client.addons_path,
                    ProviderKind::TukUi,
                    &external_id,
                ),
            })
        }
        ProviderKind::GitHub => {
            let rel =
                open_sources::resolve_github_latest(&state.http, &external_id, client.flavor)
                    .await?;
            let bytes =
                download_bytes_with_progress(&state.http, &rel.download_url, &emit_progress)
                    .await?;
            emit_progress("extracting", None);
            let folders = installer::extract_addon_zip(&bytes, addons_dir, &old_folders)?;
            let name = external_id
                .split('/')
                .nth(1)
                .unwrap_or(&external_id)
                .to_string();
            let author = external_id.split('/').next().unwrap_or_default().to_string();

            let tracked = TrackedAddon {
                provider: ProviderKind::GitHub,
                external_id: external_id.clone(),
                name: name.clone(),
                author: author.clone(),
                installed_version: rel.version.clone(),
                installed_file_id: Some(rel.version.clone()),
                folders: folders.clone(),
                website_url: Some(rel.html_url.clone()),
                thumbnail_url: None,
                release_channel: ReleaseChannel::Release,
                pinned: was_pinned,
            };
            state
                .store
                .upsert_tracked_addon(&client.addons_path, tracked)?;

            Ok(InstalledAddonView {
                id: format!("git_hub:{}", external_id),
                provider: ProviderKind::GitHub,
                external_id: Some(external_id.clone()),
                name,
                author,
                summary: rel.summary,
                installed_version: rel.version.clone(),
                latest_version: Some(rel.version.clone()),
                latest_file_id: Some(rel.version),
                status: UpdateStatus::UpToDate,
                folders,
                website_url: Some(rel.html_url),
                manual_download_url: None,
                thumbnail_url: None,
                game_version: None,
                pinned: was_pinned,
                has_rollback: backup::has_rollback_snapshot(
                    &client.addons_path,
                    ProviderKind::GitHub,
                    &external_id,
                ),
            })
        }
        ProviderKind::Local => Err("Cannot remotely install a local-only addon".to_string()),
    };

    emit_progress("done", Some(100));
    result
}

#[tauri::command]
fn install_local_zip(client: WowClient, zip_path: String) -> Result<Vec<String>, String> {
    let bytes = installer::read_local_zip(Path::new(&zip_path))?;
    installer::extract_addon_zip(&bytes, Path::new(&client.addons_path), &[])
}

#[tauri::command]
fn uninstall_addon(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: Option<String>,
    folders: Vec<String>,
) -> Result<(), String> {
    let owned_by_others =
        state
            .store
            .folders_owned_by_others(&client.addons_path, provider, external_id.as_deref());
    let mut to_remove = folders;
    if let Some(ext_id) = external_id {
        if let Ok(Some(removed)) =
            state
                .store
                .remove_tracked_addon(&client.addons_path, provider, &ext_id)
        {
            for f in removed.folders {
                if !to_remove.contains(&f) {
                    to_remove.push(f);
                }
            }
        }
    }
    let safe_to_remove: Vec<String> = to_remove
        .into_iter()
        .filter(|f| !owned_by_others.contains(&f.to_ascii_lowercase()))
        .collect();
    installer::remove_addon_folders(Path::new(&client.addons_path), &safe_to_remove)
}

#[tauri::command]
fn toggle_pin_addon(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
    pinned: bool,
) -> Result<bool, String> {
    state
        .store
        .set_addon_pinned(&client.addons_path, provider, &external_id, pinned)
}

#[tauri::command]
fn rollback_addon(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
) -> Result<Vec<String>, String> {
    let bytes = backup::read_rollback_snapshot(&client.addons_path, provider, &external_id)?;
    let owned_by_others =
        state
            .store
            .folders_owned_by_others(&client.addons_path, provider, Some(&external_id));
    let old_folders: Vec<String> = state
        .store
        .get_tracked_addons(&client.addons_path)
        .into_iter()
        .find(|a| a.provider == provider && a.external_id == external_id)
        .map(|a| {
            a.folders
                .into_iter()
                .filter(|f| !owned_by_others.contains(&f.to_ascii_lowercase()))
                .collect()
        })
        .unwrap_or_default();

    let folders = installer::extract_addon_zip(&bytes, Path::new(&client.addons_path), &old_folders)?;
    // Pin the rolled-back addon so Auto-Update / Update All doesn't immediately re-apply the broken version
    let _ = state
        .store
        .set_addon_pinned(&client.addons_path, provider, &external_id, true);
    Ok(folders)
}

#[tauri::command]
fn create_wtf_backup(
    client: WowClient,
    label: Option<String>,
) -> Result<backup::BackupInfo, String> {
    backup::create_wtf_backup(&client, label)
}

#[tauri::command]
fn list_wtf_backups(client: WowClient) -> Vec<backup::BackupInfo> {
    backup::list_wtf_backups(&client)
}

#[tauri::command]
fn restore_wtf_backup(client: WowClient, backup_id: String) -> Result<(), String> {
    if is_wow_running() {
        return Err("Close World of Warcraft before restoring a WTF backup.".to_string());
    }
    backup::restore_wtf_backup(&client, &backup_id)
}

#[tauri::command]
fn delete_wtf_backup(backup_id: String) -> Result<(), String> {
    backup::delete_wtf_backup(&backup_id)
}

#[tauri::command]
fn scan_saved_variables(client: WowClient) -> Vec<SavedVarItem> {
    backup::scan_saved_variables(&client)
}

#[tauri::command]
fn reset_saved_variable(
    client: WowClient,
    file_path: String,
    backup_first: bool,
) -> Result<(), String> {
    backup::reset_saved_variable(&client, &file_path, backup_first)
}

#[tauri::command]
fn reveal_in_file_manager(path: String) -> Result<(), String> {
    let target = Path::new(&path);
    if !target.exists() {
        return Err("File or folder no longer exists".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| format!("Failed to reveal in Finder: {}", e))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path))
            .spawn()
            .map_err(|e| format!("Failed to reveal in Explorer: {}", e))?;
    }
    #[cfg(target_os = "linux")]
    {
        let dir = target.parent().unwrap_or(target);
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
fn export_addon_list(state: State<'_, AppState>, client: WowClient) -> Result<String, String> {
    let tracked = state.store.get_tracked_addons(&client.addons_path);
    let entries: Vec<ExportedAddonEntry> = tracked
        .into_iter()
        .filter(|a| a.provider != ProviderKind::Local)
        .map(|a| ExportedAddonEntry {
            provider: a.provider,
            external_id: a.external_id,
            name: a.name,
        })
        .collect();
    let pack = ExportedAddonPack {
        version: 1,
        flavor: client.flavor,
        name: Some(format!("{} Setup", client.name)),
        tagline: None,
        addons: entries,
    };
    encode_addon_pack(pack)
}

#[tauri::command]
fn encode_addon_pack(pack: ExportedAddonPack) -> Result<String, String> {
    let json = serde_json::to_vec(&pack)
        .map_err(|e| format!("Failed serializing addon pack: {}", e))?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(json);
    Ok(format!("LF1:{}", encoded))
}

#[tauri::command]
fn parse_addon_pack(payload: String) -> Result<ExportedAddonPack, String> {
    let trimmed = payload.trim();
    if let Some(b64) = trimmed.strip_prefix("LF1:") {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|e| format!("Invalid LiteForge share code: {}", e))?;
        serde_json::from_slice::<ExportedAddonPack>(&bytes)
            .map_err(|e| format!("Invalid share code contents: {}", e))
    } else {
        serde_json::from_str::<ExportedAddonPack>(trimmed)
            .map_err(|e| format!("Invalid addon pack JSON: {}", e))
    }
}

#[tauri::command]
async fn install_companion_addon(
    state: State<'_, AppState>,
    client: WowClient,
) -> Result<(), String> {
    companion::install_companion_addon(&state.http, &client).await
}

#[tauri::command]
fn read_tradeskill_cooldowns(client: WowClient) -> TradeskillSnapshot {
    companion::read_tradeskill_cooldowns(&client)
}

#[tauri::command]
fn read_market_snapshot(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
    extra_items: Option<Vec<models::MarketListItem>>,
) -> MarketSnapshot {
    let extras = extra_items.unwrap_or_default();
    let cache_dir = state.store.data_dir();
    market::read_market_snapshot(&client, &cache_dir, realm.as_deref(), &extras)
}

#[tauri::command]
fn search_all_market_items(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
    query: String,
    signal_filter: Option<String>,
    sort_by: Option<String>,
    limit: Option<usize>,
) -> models::AllMarketSearchResult {
    let cache_dir = state.store.data_dir();
    market::search_all_market_items(
        &client,
        &cache_dir,
        realm.as_deref(),
        &query,
        signal_filter.as_deref(),
        sort_by.as_deref(),
        limit.unwrap_or(80),
    )
}

#[tauri::command]
async fn resolve_market_item_names(
    state: State<'_, AppState>,
    item_ids: Vec<u32>,
) -> Result<HashMap<u32, String>, String> {
    let cache_dir = state.store.data_dir();
    Ok(market::resolve_item_names_batch(&state.http, &cache_dir, &item_ids).await)
}

#[tauri::command]
fn get_market_catalog() -> Vec<models::MarketListItem> {
    market::catalog_items()
}

#[tauri::command]
async fn resolve_market_item(
    state: State<'_, AppState>,
    input: String,
) -> Result<models::MarketListItem, String> {
    market::resolve_item_by_input(&state.http, &input).await
}

#[tauri::command]
async fn sync_market_to_server(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
) -> Result<models::MarketSyncResult, String> {
    let cfg = state.store.load_config();
    let server_url = cfg
        .market_server_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(models::DEFAULT_MARKET_SERVER_URL);
    let cache_dir = state.store.data_dir();
    market::sync_market_to_server(
        &state.http,
        &client,
        &cache_dir,
        realm.as_deref(),
        server_url,
        &cfg.market_region,
        &cfg.market_ruleset,
    )
    .await
}

#[tauri::command]
async fn get_item_candles(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
    item_id: u32,
    days: Option<u32>,
) -> Result<models::ItemCandlesResponse, String> {
    let cfg = state.store.load_config();
    let server_url = cfg
        .market_server_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(models::DEFAULT_MARKET_SERVER_URL));
    let cache_dir = state.store.data_dir();
    Ok(market::get_item_candles(
        &state.http,
        &client,
        &cache_dir,
        realm.as_deref(),
        item_id,
        days.unwrap_or(30),
        server_url,
        &cfg.market_region,
        &cfg.market_ruleset,
    )
    .await)
}

fn bnet_launch_code(client: &WowClient) -> String {
    let lower_dir = client.flavor_dir.to_ascii_lowercase();
    if lower_dir == "_classic_beta_" {
        return "wow_classic_beta".to_string();
    }
    if lower_dir == "_classic_era_ptr_" {
        return "wow_classic_era_ptr".to_string();
    }
    match client.flavor {
        models::WowFlavor::Retail => "WoW".to_string(),
        models::WowFlavor::Classic => "WoWC".to_string(),
        models::WowFlavor::ClassicEra => "wow_classic_era".to_string(),
        models::WowFlavor::ClassicAnniversary => "wow_anniversary".to_string(),
        models::WowFlavor::Forever => {
            // Check parent .build.info for exact Forever product code if present
            if let Some(parent) = Path::new(&client.path).parent() {
                if let Ok(content) = std::fs::read_to_string(parent.join(".build.info")) {
                    let mut lines = content.lines();
                    if let Some(header) = lines.next() {
                        let cols: Vec<&str> = header.split('|').collect();
                        if let Some(p_idx) = cols.iter().position(|c| c.starts_with("Product!")) {
                            for line in lines {
                                let parts: Vec<&str> = line.split('|').collect();
                                if let Some(prod) = parts.get(p_idx).map(|s| s.trim()) {
                                    if prod.to_ascii_lowercase().contains("forever") {
                                        return prod.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "wow_forever".to_string()
        }
        models::WowFlavor::RetailPtr => "wowt".to_string(),
        models::WowFlavor::RetailBeta => "wow_beta".to_string(),
        models::WowFlavor::ClassicPtr => "wow_classic_ptr".to_string(),
        models::WowFlavor::Unknown => "WoW".to_string(),
    }
}

#[tauri::command]
fn launch_wow_client(client: WowClient) -> Result<String, String> {
    let code = bnet_launch_code(&client);

    #[cfg(target_os = "macos")]
    {
        let exec_arg = format!("--exec=launch {}", code);
        let bnet_app = Path::new("/Applications/Battle.net.app");
        let user_bnet_app = dirs::home_dir().map(|h| h.join("Applications/Battle.net.app"));
        let has_bnet = bnet_app.exists()
            || user_bnet_app.as_ref().map(|p| p.exists()).unwrap_or(false);

        if has_bnet {
            std::process::Command::new("open")
                .args(["-a", "Battle.net", "--args", &exec_arg])
                .spawn()
                .map_err(|e| format!("Failed launching Battle.net: {}", e))?;

            // Hide Battle.net launcher cleanly once it dispatches WoW
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let _ = std::process::Command::new("osascript")
                    .args([
                        "-e",
                        r#"tell application "System Events" to if exists process "Battle.net" then set visible of process "Battle.net" to false"#,
                    ])
                    .output();
            });
            return Ok(format!("Launching {} via Battle.net...", client.name));
        }

        std::process::Command::new("open")
            .arg(format!("battlenet://{}", code))
            .spawn()
            .map_err(|e| format!("Failed opening Battle.net URI: {}", e))?;
        return Ok(format!("Opening Battle.net for {}...", client.name));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        // Battle.net's CLI parser requires literal `--exec="launch <CODE>"` (not `"--exec=launch <CODE>"`)
        let raw_exec = format!(r#"--exec="launch {}""#, code);
        let candidates = [
            Path::new(r"C:\Program Files (x86)\Battle.net\Battle.net.exe").to_path_buf(),
            Path::new(r"C:\Program Files\Battle.net\Battle.net.exe").to_path_buf(),
        ];
        for bnet in candidates {
            if bnet.is_file() {
                std::process::Command::new(&bnet)
                    .raw_arg(&raw_exec)
                    .spawn()
                    .map_err(|e| format!("Failed launching Battle.net: {}", e))?;

                // Minimize Battle.net launcher window silently once WoW starts launching
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    let ps = r#"Add-Type -Name W -Namespace N -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);'; Get-Process 'Battle.net' -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { [N.W]::ShowWindow($_.MainWindowHandle, 6) | Out-Null }"#;
                    let _ = std::process::Command::new("powershell")
                        .creation_flags(CREATE_NO_WINDOW)
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
                        .output();
                });
                return Ok(format!("Launching {} via Battle.net...", client.name));
            }
        }

        // Fallback: World of Warcraft Launcher.exe in parent WoW folder with --productcode
        if let Some(parent) = Path::new(&client.path).parent() {
            let launcher = parent.join("World of Warcraft Launcher.exe");
            if launcher.is_file() {
                std::process::Command::new(&launcher)
                    .arg(format!("--productcode={}", code.to_ascii_lowercase()))
                    .spawn()
                    .map_err(|e| format!("Failed launching WoW Launcher: {}", e))?;
                return Ok(format!("Launching {} via Battle.net...", client.name));
            }
        }

        std::process::Command::new("cmd")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/C", "start", "", &format!("battlenet://{}", code)])
            .spawn()
            .map_err(|e| format!("Failed opening Battle.net URI: {}", e))?;
        return Ok(format!("Opening Battle.net for {}...", client.name));
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(format!("battlenet://{}", code))
            .spawn()
            .map_err(|e| format!("Failed launching Battle.net URI: {}", e))?;
        return Ok(format!("Opening Battle.net for {}...", client.name));
    }
}

#[tauri::command]
fn is_wow_running() -> bool {
    #[cfg(target_os = "windows")]
    {
        for exe in ["Wow.exe", "WowClassic.exe", "WowB.exe", "WowT.exe"] {
            if let Ok(out) = std::process::Command::new("tasklist")
                .args(["/FI", &format!("IMAGENAME eq {}", exe), "/NH"])
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                if text.to_ascii_lowercase().contains(&exe.to_ascii_lowercase()) {
                    return true;
                }
            }
        }
        false
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = std::process::Command::new("pgrep")
            .args(["-i", "World of Warcraft|Wow\\.exe|WowClassic\\.exe"])
            .output()
        {
            return out.status.success();
        }
        false
    }
}

async fn download_bytes_with_progress<F>(
    http: &Client,
    url: &str,
    on_progress: &F,
) -> Result<Vec<u8>, String>
where
    F: Fn(&str, Option<u8>),
{
    on_progress("downloading", Some(0));
    let resp = http
        .get(url)
        .header("User-Agent", "LiteForge/0.4.0")
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Download returned HTTP {}", resp.status()));
    }
    let total = resp.content_length();
    let mut buf = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut stream = resp.bytes_stream();
    let mut last_pct: u8 = 0;

    while let Some(chunk) = stream.next().await {
        let data = chunk.map_err(|e| format!("Failed reading download stream: {}", e))?;
        buf.extend_from_slice(&data);
        if let Some(len) = total.filter(|&l| l > 0) {
            let pct = ((buf.len() as u64 * 100) / len).min(99) as u8;
            if pct >= last_pct.saturating_add(5) || pct == 99 {
                last_pct = pct;
                on_progress("downloading", Some(pct));
            }
        }
    }
    Ok(buf)
}

#[tauri::command]
fn launch_uninstaller(app: tauri::AppHandle) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let nsis_uninstaller = dir.join("uninstall.exe");
                if nsis_uninstaller.is_file() {
                    std::process::Command::new(&nsis_uninstaller)
                        .spawn()
                        .map_err(|e| format!("Failed launching uninstall.exe: {}", e))?;
                    app.exit(0);
                    return Ok("Launched LiteForge uninstaller.".to_string());
                }
            }
        }
        // Fallback for MSI installs: open Windows Apps & Features settings
        std::process::Command::new("cmd")
            .args(["/C", "start", "ms-settings:appsfeatures"])
            .spawn()
            .map_err(|e| format!("Failed opening Windows Apps & Features: {}", e))?;
        return Ok("Opened Windows Apps & Features — select LiteForge to uninstall.".to_string());
    }

    #[cfg(target_os = "macos")]
    {
        let _ = app;
        if let Ok(exe) = std::env::current_exe() {
            // Walk up from `LiteForge.app/Contents/MacOS/liteforge` to `LiteForge.app`
            let bundle = exe
                .ancestors()
                .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
                .unwrap_or(&exe);
            let _ = std::process::Command::new("open")
                .args(["-R", &bundle.to_string_lossy()])
                .spawn();
            return Ok(
                "Revealed LiteForge.app in Finder — drag it to Trash to uninstall.".to_string(),
            );
        }
        return Ok("Drag LiteForge.app from Applications to Trash to uninstall.".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let _ = app;
        if let Ok(appimage) = std::env::var("APPIMAGE") {
            return Ok(format!(
                "LiteForge is running as a portable AppImage. Close the app and delete: {}",
                appimage
            ));
        }
        return Ok(
            "Installed as a system package. Run `sudo apt remove liteforge` to uninstall."
                .to_string(),
        );
    }
}

fn versions_look_same(installed: &str, remote: &str) -> bool {
    let a = installed
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_ascii_lowercase();
    if a.is_empty() {
        return false;
    }
    let b = remote
        .trim()
        .trim_end_matches(".zip")
        .trim_start_matches(['v', 'V'])
        .to_ascii_lowercase();
    a == b || b.contains(&a)
}

fn show_main_window(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.show();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();

        // On Linux (GTK), `window.show()` queues `Visible(true)` onto the glib loop
        // asynchronously, so an immediate `set_focus()` is ignored while `get_visible()`
        // is still false. Re-focus once GTK maps the window so it raises to the front.
        #[cfg(target_os = "linux")]
        {
            let window = window.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                let _ = window.set_focus();
            });
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::new().expect("Failed to initialize LiteForge state");

    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        show_main_window(app);
        for arg in argv {
            if let Some(dl) = deeplink::parse_deeplink(&arg) {
                let _ = app.emit("deep-link-install", dl);
            }
        }
    }));

    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            #[cfg(any(windows, target_os = "linux"))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = app.deep_link().register_all();
            }

            // System tray icon & menu for background mode
            let show_item = MenuItem::with_id(app, "tray_show", "Open LiteForge", true, None::<&str>)?;
            let check_item =
                MenuItem::with_id(app, "tray_check", "Check Addon Updates", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "tray_quit", "Quit LiteForge", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &check_item, &quit_item])?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("LiteForge — WoW Addon Manager")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "tray_show" => {
                        show_main_window(app);
                    }
                    "tray_check" => {
                        show_main_window(app);
                        let _ = app.emit("tray-check-updates", ());
                    }
                    "tray_quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        show_main_window(tray.app_handle());
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            let _ = tray.build(app);

            // Background update check loop (respects `background_check_minutes` and skips when WoW is running)
            let bg_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut elapsed_mins: u32 = 0;
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    let interval = {
                        let st = bg_handle.state::<AppState>();
                        st.store.load_config().background_check_minutes
                    };
                    if interval == 0 {
                        elapsed_mins = 0;
                        continue;
                    }
                    elapsed_mins += 1;
                    if elapsed_mins >= interval {
                        elapsed_mins = 0;
                        let wow_running = is_wow_running();
                        let _ = bg_handle.emit("background-update-tick", wow_running);
                    }
                }
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<AppState>();
                if state.store.load_config().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            discover_wow_clients,
            add_custom_wow_path,
            remove_custom_wow_path,
            get_config,
            save_config,
            get_api_key_status,
            get_app_version,
            get_active_ota_ui,
            check_ota_ui_update,
            install_ota_ui_update,
            clear_ota_ui,
            check_github_app_update,
            parse_deeplink_url,
            scan_installed_addons,
            search_addons,
            get_addon_details,
            get_addon_changelog,
            scan_addon_health,
            clean_addon_folders,
            install_addon,
            install_local_zip,
            uninstall_addon,
            toggle_pin_addon,
            rollback_addon,
            create_wtf_backup,
            list_wtf_backups,
            restore_wtf_backup,
            delete_wtf_backup,
            scan_saved_variables,
            reset_saved_variable,
            reveal_in_file_manager,
            export_addon_list,
            encode_addon_pack,
            parse_addon_pack,
            install_companion_addon,
            read_tradeskill_cooldowns,
            read_market_snapshot,
            search_all_market_items,
            resolve_market_item_names,
            get_market_catalog,
            resolve_market_item,
            sync_market_to_server,
            get_item_candles,
            launch_wow_client,
            is_wow_running,
            launch_uninstaller,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LiteForge")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if matches!(
                _event,
                tauri::RunEvent::Reopen { .. } | tauri::RunEvent::Opened { .. }
            ) {
                show_main_window(_app);
            }
        });
}
