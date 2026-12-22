pub mod backup;
pub mod codex;
pub mod combat_log;
pub mod community;
pub mod companion;
pub mod deeplink;
pub mod discovery;
pub mod fingerprint;
pub mod game_scope;
pub mod guide;
pub mod installer;
pub mod market;
pub mod models;
pub mod ota_ui;
pub mod providers;
pub mod store;
pub mod toc;
pub mod updater;
pub mod wcl;

use base64::Engine;
use futures_util::StreamExt;
use models::{
    AddonDetails, AddonHealthIssue, AddonProgressEvent, ApiKeyStatus, AppConfig, BnetPollPayload,
    CommunityPackDetailPayload, CommunityPackListPayload, CommunityPackSummary, CustomAddonPack,
    ExportedAddonEntry, ExportedAddonPack, GuideDataset, GuideRouteSettings, GuideStatePayload,
    InstalledAddonView, LevelingPackSummary, LevelingPacksState, LiteForgeAuthStatus,
    MarketSnapshot, ProviderKind, ReleaseChannel, SavedVarItem, SearchResult,
    StartBnetOAuthPayload, TrackedAddon, TradeskillSnapshot, UpdateStatus, WclAuthStatus,
    WclCharacterProfile, WclReportAnalysis, WclSavedReport, WowClient, WowFlavor, WtfCharacter,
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
    wcl: wcl::WclService,
    guide: guide::GuideService,
    oauth: community::DesktopOAuthService,
}

impl AppState {
    fn new() -> Result<Self, String> {
        let http = Client::builder()
            .user_agent("LiteForge/0.1.0")
            .build()
            .map_err(|e| format!("Failed creating HTTP client: {}", e))?;
        let store = Store::new()?;
        let guide = guide::GuideService::new(&store);
        Ok(Self {
            cf_proxied_key: Arc::new(ProxiedCfKey::new(http.clone())),
            http,
            store,
            wowi_cache: Mutex::new(None),
            wcl: wcl::WclService::new(),
            guide,
            oauth: community::DesktopOAuthService::new(),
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
async fn handle_auth_deeplink_url(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<Option<LiteForgeAuthStatus>, String> {
    let Some(cb) = deeplink::parse_auth_deeplink(&url) else {
        return Ok(None);
    };
    let status = community::complete_deeplink_oauth_callback(
        &state.oauth,
        &state.http,
        &state.store,
        cb.code.as_deref(),
        cb.state.as_deref(),
        cb.error.as_deref(),
    )
    .await?;
    show_main_window(&app);
    let _ = app.emit("liteforge-auth-updated", &status);
    Ok(Some(status))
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

    // 2. For unclaimed folders, attempt chunked CurseForge fingerprinting when checking remote
    let mut fp_matches_by_folder: HashMap<String, (u32, u32, String)> = HashMap::new();
    if check_remote {
        if let Some(cf) = &cf_client {
            let mut fp_to_folders: HashMap<u32, Vec<String>> = HashMap::new();
            let mut fps: Vec<u32> = Vec::new();

            for f in &local_folders {
                if claimed_folders.contains(&f.folder_name.to_ascii_lowercase()) {
                    continue;
                }
                if let Some(fp) = fingerprint::compute_folder_fingerprint(&f.path) {
                    let list = fp_to_folders.entry(fp).or_default();
                    if list.is_empty() {
                        fps.push(fp);
                    }
                    list.push(f.folder_name.clone());
                }
            }

            for chunk in fps.chunks(40) {
                if let Ok(res) = cf.match_fingerprints(chunk).await {
                    for m in res.exact_matches {
                        for module in &m.file.modules {
                            if let Some(folders) = fp_to_folders.get(&(module.fingerprint as u32)) {
                                for folder_name in folders {
                                    fp_matches_by_folder.insert(
                                        folder_name.to_ascii_lowercase(),
                                        (m.id, m.file.id, m.file.display_name.clone()),
                                    );
                                }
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
                                        if m.allow_mod_distribution == Some(false)
                                            && github_catalog::find_curated_github_mirror(
                                                &m.name,
                                                client.flavor,
                                            )
                                            .is_none()
                                        {
                                            view.manual_download_url = Some(
                                                curseforge::manual_download_url(
                                                    &m.slug,
                                                    best.file_id,
                                                ),
                                            );
                                        }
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
                        if m.allow_mod_distribution == Some(false)
                            && github_catalog::find_curated_github_mirror(&m.name, client.flavor)
                                .is_none()
                        {
                            view.manual_download_url =
                                Some(curseforge::manual_download_url(&m.slug, best.file_id));
                        }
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

        let mut suite_folders = vec![f.folder_name.clone()];
        let parent_lower = f.folder_name.to_ascii_lowercase();
        for sub in &local_folders {
            if let Some(part) = &sub.part_of {
                if part.eq_ignore_ascii_case(&parent_lower)
                    && !suite_folders.contains(&sub.folder_name)
                {
                    suite_folders.push(sub.folder_name.clone());
                }
            }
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
            folders: suite_folders,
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

fn clean_alnum_lower(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn tokenize_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

fn split_primary_title_and_acronyms(name: &str) -> (String, Vec<String>) {
    let mut acronyms: Vec<String> = Vec::new();
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' || bytes[i] == b'[' {
            let close = if bytes[i] == b'(' { b')' } else { b']' };
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == close) {
                let inside = &name[i + 1..i + 1 + rel_end];
                let clean = clean_alnum_lower(inside);
                if (2..=8).contains(&clean.len())
                    && !matches!(
                        clean.as_str(),
                        "classic" | "retail" | "forever" | "era" | "mop" | "tbc" | "wotlk" | "beta"
                    )
                {
                    acronyms.push(clean);
                }
                i += rel_end + 2;
                continue;
            }
        }
        i += 1;
    }

    let mut primary = name;
    for sep in [
        " - ", " – ", " — ", " | ", ": ", " // ", " (", " [",
    ] {
        if let Some((head, _)) = primary.split_once(sep) {
            if !head.trim().is_empty() {
                primary = head;
            }
        }
    }
    let lower_primary = primary.to_ascii_lowercase();
    for kw in [" for ", " by "] {
        if let Some(idx) = lower_primary.find(kw) {
            let head = &primary[..idx];
            if !head.trim().is_empty() {
                primary = head;
                break;
            }
        }
    }

    let primary_trimmed = primary.trim().trim_end_matches('!').trim().to_string();
    let p_words = tokenize_words(&primary_trimmed);
    if p_words.len() >= 3 {
        let initials: String = p_words
            .iter()
            .filter_map(|w| w.chars().next())
            .collect();
        if (2..=6).contains(&initials.len()) && !acronyms.contains(&initials) {
            acronyms.push(initials);
        }
    }

    (primary_trimmed, acronyms)
}

fn normalize_addon_dedupe_key(name: &str) -> String {
    let mut s = name.trim().to_ascii_lowercase();
    for suffix in [
        " (classic)",
        " - classic",
        " classic",
        " (forever)",
        " - forever",
        " (era)",
        " - era",
        " (retail)",
        " - retail",
        " - mists of pandaria",
        " (dbm)",
        " (mdt)",
        " bossmods",
        " nameplates",
        " damage meter",
        " addon",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            if !stripped.trim().is_empty() {
                s = stripped.trim().to_string();
            }
        }
    }
    let clean = clean_alnum_lower(&s);
    match clean.as_str() {
        "weakauras2" => "weakauras".to_string(),
        "deadlybossmodsdbm" => "deadlybossmods".to_string(),
        "mythicdungeontoolsmdt" => "mythicdungeontools".to_string(),
        _ => clean,
    }
}

fn provider_dedupe_rank(item: &SearchResult) -> u8 {
    match item.provider {
        ProviderKind::TukUi => 0,
        ProviderKind::CurseForge => 1,
        ProviderKind::WowInterface => 2,
        ProviderKind::GitHub => {
            if github_catalog::is_curated_github_repo(&item.external_id) {
                3
            } else {
                5
            }
        }
        ProviderKind::Local => 4,
    }
}

fn is_unverified_github_fork(candidate: &SearchResult, other: &SearchResult) -> bool {
    if candidate.provider != ProviderKind::GitHub {
        return false;
    }
    if github_catalog::is_curated_github_repo(&candidate.external_id) {
        return false;
    }
    if let Some(src_repo) = other
        .source_url
        .as_deref()
        .and_then(open_sources::parse_github_repo)
    {
        if src_repo.eq_ignore_ascii_case(&candidate.external_id) {
            return false;
        }
    }
    matches!(
        other.provider,
        ProviderKind::CurseForge | ProviderKind::WowInterface | ProviderKind::TukUi
    )
}

fn enrich_search_result(winner: &mut SearchResult, other: &SearchResult) {
    if other.download_count > winner.download_count {
        winner.download_count = other.download_count;
    }
    if winner.thumbnail_url.is_none() && other.thumbnail_url.is_some() {
        winner.thumbnail_url = other.thumbnail_url.clone();
    }
    if winner.screenshots.is_empty() && !other.screenshots.is_empty() {
        winner.screenshots = other.screenshots.clone();
    }
    if winner.website_url.is_none() && other.website_url.is_some() {
        winner.website_url = other.website_url.clone();
    }
    if winner.source_url.is_none() && other.source_url.is_some() {
        winner.source_url = other.source_url.clone();
    }
    if winner.last_updated.is_none() && other.last_updated.is_some() {
        winner.last_updated = other.last_updated.clone();
    }
    if winner.categories.is_empty() && !other.categories.is_empty() {
        winner.categories = other.categories.clone();
    }
    if (winner.summary.is_empty() || winner.summary.starts_with("WoWInterface addon"))
        && !other.summary.is_empty()
        && !other.summary.starts_with("WoWInterface addon")
    {
        winner.summary = other.summary.clone();
    }
    if other.installed {
        winner.installed = true;
    }
}

/// Multi-tier search relevance scorer (0 = best, 7 = description-only noise).
fn score_search_relevance(item: &SearchResult, query: &str) -> u8 {
    let q_trim = query.trim().to_ascii_lowercase();
    if q_trim.is_empty() {
        return 0;
    }
    if let Some(slug) = curseforge::parse_curseforge_slug(&q_trim) {
        return score_search_relevance(item, &slug);
    }

    let q_alnum = clean_alnum_lower(&q_trim);
    let q_words = tokenize_words(&q_trim);

    let full_low = item.name.trim().to_ascii_lowercase();
    let full_alnum = clean_alnum_lower(&item.name);
    let full_words = tokenize_words(&item.name);
    let (primary, acronyms) = split_primary_title_and_acronyms(&item.name);
    let primary_low = primary.to_ascii_lowercase();
    let primary_alnum = clean_alnum_lower(&primary);
    let primary_words = tokenize_words(&primary);

    // Tier 0: Exact normalized title, primary title, or canonical acronym (e.g. "dbm", "mdt")
    if full_low == q_trim
        || primary_low == q_trim
        || (!q_alnum.is_empty()
            && (full_alnum == q_alnum
                || primary_alnum == q_alnum
                || acronyms.iter().any(|a| a == &q_alnum)))
    {
        return 0;
    }

    // Tier 1: Exact base name + version number (e.g. "Bartender4", "GatherMate2", "WeakAuras 2")
    // or primary title starts with the exact query word(s) (e.g. "Details! Damage Meter", "Leatrix Plus")
    if !q_alnum.is_empty() {
        if let Some(rest) = primary_alnum.strip_prefix(&q_alnum) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return 1;
            }
        }
    }
    if !q_words.is_empty()
        && primary_words.len() >= q_words.len()
        && primary_words[..q_words.len()] == q_words[..]
    {
        return 1;
    }

    // Tier 2: Primary title starts with query prefix, or all query tokens appear as words/prefixes in primary title
    if primary_low.starts_with(&q_trim)
        || (!q_alnum.is_empty() && primary_alnum.starts_with(&q_alnum))
        || (!q_words.is_empty()
            && q_words
                .iter()
                .all(|qw| primary_words.iter().any(|pw| pw == qw || pw.starts_with(qw))))
    {
        return 2;
    }

    // Tier 3: Primary title contains query substring
    if primary_low.contains(&q_trim)
        || (!q_alnum.is_empty() && primary_alnum.contains(&q_alnum))
    {
        return 3;
    }

    // Tier 4: Full title / subtitle / plugin match (e.g. "Masque: Caith", "DBM - Dungeons")
    if full_low.contains(&q_trim)
        || (!q_alnum.is_empty() && full_alnum.contains(&q_alnum))
        || (!q_words.is_empty()
            && q_words
                .iter()
                .all(|qw| full_words.iter().any(|fw| fw.contains(qw))))
    {
        return 4;
    }

    // Tier 5: Author match
    let author_low = item.author.to_ascii_lowercase();
    if author_low == q_trim || (q_alnum.len() >= 3 && author_low.contains(&q_trim)) {
        return 5;
    }

    // Tier 6: Visible summary match
    let summary_low = item.summary.to_ascii_lowercase();
    if summary_low.contains(&q_trim)
        || (!q_words.is_empty() && q_words.iter().all(|qw| summary_low.contains(qw)))
    {
        return 6;
    }

    // Tier 7: Description-only match (invisible keyword mention in HTML body)
    7
}

fn merge_and_dedupe_search_results(
    results: Vec<SearchResult>,
    query: &str,
    sort_field: u32,
) -> Vec<SearchResult> {
    let mut deduped: HashMap<String, SearchResult> = HashMap::new();
    for mut item in results {
        let key = normalize_addon_dedupe_key(&item.name);
        if key.is_empty() {
            continue;
        }
        match deduped.remove(&key) {
            None => {
                deduped.insert(key, item);
            }
            Some(mut existing) => {
                if is_unverified_github_fork(&item, &existing) {
                    // Never allow an uncurated GitHub repo/fork to overwrite or pollute an official provider card
                    deduped.insert(key, existing);
                    continue;
                }
                if is_unverified_github_fork(&existing, &item) {
                    deduped.insert(key, item);
                    continue;
                }

                let replace = (item.installed && !existing.installed)
                    || (item.installed == existing.installed
                        && (provider_dedupe_rank(&item) < provider_dedupe_rank(&existing)
                            || (provider_dedupe_rank(&item) == provider_dedupe_rank(&existing)
                                && item.download_count > existing.download_count)));
                if replace {
                    enrich_search_result(&mut item, &existing);
                    deduped.insert(key, item);
                } else {
                    enrich_search_result(&mut existing, &item);
                    deduped.insert(key, existing);
                }
            }
        }
    }

    let has_query = !query.trim().is_empty();
    let mut scored: Vec<(SearchResult, u8)> = deduped
        .into_values()
        .map(|item| {
            let tier = if has_query {
                score_search_relevance(&item, query)
            } else {
                0
            };
            (item, tier)
        })
        .collect();

    if has_query {
        let head_matches = scored.iter().filter(|(_, t)| *t <= 1).count();
        let visible_matches = scored.iter().filter(|(_, t)| *t <= 6).count();
        if head_matches >= 1 || visible_matches >= 3 {
            scored.retain(|(_, t)| *t <= 6);
        }
    }

    scored.sort_by(|(a, a_tier), (b, b_tier)| {
        if has_query && a_tier != b_tier {
            return a_tier.cmp(b_tier);
        }

        if sort_field == 3 {
            b.last_updated
                .cmp(&a.last_updated)
                .then_with(|| b.download_count.cmp(&a.download_count))
        } else {
            b.download_count
                .cmp(&a.download_count)
                .then_with(|| provider_dedupe_rank(a).cmp(&provider_dedupe_rank(b)))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        }
    });

    scored.into_iter().map(|(item, _)| item).collect()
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

    // Direct GitHub repo URL or `owner/repo` lookup (excluding CurseForge URLs)
    if query.contains('/')
        && curseforge::parse_curseforge_slug(&query).is_none()
        && open_sources::parse_github_repo(&query).is_some()
    {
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
            website_url: Some(rel.html_url.clone()),
            manual_download_url: None,
            source_url: Some(format!("https://github.com/{}", repo)),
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

            let cf_fut = async {
                if !cats.is_empty() && cf_cats.is_empty() {
                    Ok(Vec::new())
                } else {
                    cf.search(
                        &query,
                        client.flavor,
                        sort_field,
                        &cf_cats,
                        page,
                        &installed_ids,
                        cfg.default_channel,
                    )
                    .await
                }
            };
            let wowi_fut = async {
                if (!cats.is_empty() && wowi_cats.is_empty())
                    || curseforge::parse_curseforge_slug(&query).is_some()
                {
                    return Vec::new();
                }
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
                if page == 0 && cats.is_empty() && curseforge::parse_curseforge_slug(&query).is_none()
                {
                    open_sources::search_tukui(&state.http, &query, client.flavor, &installed_ids)
                        .await
                } else {
                    Vec::new()
                }
            };
            let gh_fut = async {
                if page == 0 && curseforge::parse_curseforge_slug(&query).is_none() {
                    let mut curated = github_catalog::search_curated_github(
                        &query,
                        client.flavor,
                        &cats,
                        &installed_ids,
                    );
                    if cats.is_empty() && !query.trim().is_empty() && curated.is_empty() {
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
                github_catalog::search_curated_github(&query, client.flavor, &cats, &installed_ids);
            if cats.is_empty() && !query.trim().is_empty() && curated.len() < 5 {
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
                .map_err(|_| "Could not look up that CurseForge addon.".to_string())?;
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
                manual_download_url: None,
                source_url: None,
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
                manual_download_url: None,
                source_url: Some(format!("https://github.com/{}", external_id)),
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
        ProviderKind::Local => Err("Details aren't available for local-only addons.".to_string()),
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
                .map_err(|_| "Could not load release notes for that addon.".to_string())?;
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
                    .ok_or_else(|| "No release notes found for this WoW version.".to_string())?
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

async fn extract_zip_blocking(
    bytes: Vec<u8>,
    addons_path: String,
    old_folders: Vec<String>,
) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        installer::extract_addon_zip(&bytes, Path::new(&addons_path), &old_folders)
    })
    .await
    .map_err(|_| "Could not finish extracting the addon archive.".to_string())?
}

async fn save_rollback_blocking(
    addons_path: String,
    provider: ProviderKind,
    external_id: String,
    old_folders: Vec<String>,
) {
    let _ = tokio::task::spawn_blocking(move || {
        let _ = backup::save_rollback_snapshot(
            Path::new(&addons_path),
            provider,
            &external_id,
            &old_folders,
        );
    })
    .await;
}

fn snapshot_downloads_dir(dir: &Path) -> HashMap<std::path::PathBuf, (u64, Option<std::time::SystemTime>)> {
    let mut map = HashMap::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_zip = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("zip"))
                .unwrap_or(false);
            if is_zip {
                if let Ok(meta) = entry.metadata() {
                    map.insert(path, (meta.len(), meta.modified().ok()));
                }
            }
        }
    }
    map
}

/// Watches the user's Downloads folder after opening an official CurseForge download page in their browser,
/// automatically reading and returning the newly saved `.zip` once the browser finishes writing it.
async fn wait_for_browser_downloaded_zip(
    download_dir: &Path,
    before: &HashMap<std::path::PathBuf, (u64, Option<std::time::SystemTime>)>,
    expected_filename: &str,
    slug: &str,
) -> Option<Vec<u8>> {
    let expected_stem = expected_filename
        .strip_suffix(".zip")
        .or_else(|| expected_filename.strip_suffix(".ZIP"))
        .unwrap_or(expected_filename);
    let expected_alnum = clean_alnum_lower(expected_stem);
    let slug_alnum = clean_alnum_lower(slug);

    let mut observed_sizes: HashMap<std::path::PathBuf, u64> = HashMap::new();

    for _ in 0..180 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let Ok(entries) = std::fs::read_dir(download_dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let is_zip = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("zip"))
                .unwrap_or(false);
            if !is_zip {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let len = meta.len();
            if len == 0 {
                continue;
            }
            let mtime = meta.modified().ok();
            if let Some(&(old_len, old_mtime)) = before.get(&path) {
                if old_len == len && old_mtime == mtime {
                    continue;
                }
            }

            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            let stem_alnum = clean_alnum_lower(stem);
            let name_matches = (!expected_alnum.is_empty()
                && stem_alnum.starts_with(&expected_alnum))
                || (slug_alnum.len() >= 4 && stem_alnum.starts_with(&slug_alnum));
            if !name_matches {
                continue;
            }

            // Skip if an active browser partial-download file is still present alongside it
            let raw_path = path.to_string_lossy();
            if Path::new(&format!("{}.crdownload", raw_path)).exists()
                || Path::new(&format!("{}.part", raw_path)).exists()
                || Path::new(&format!("{}.download", raw_path)).exists()
            {
                continue;
            }

            // Wait for file size to stabilize across two consecutive 500ms polls
            let prev_len = observed_sizes.insert(path.clone(), len);
            if prev_len != Some(len) {
                continue;
            }

            let candidate = path.clone();
            let verified = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
                let bytes = installer::read_local_zip(&candidate).ok()?;
                let _ = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).ok()?;
                Some(bytes)
            })
            .await
            .ok()
            .flatten();

            if let Some(bytes) = verified {
                return Some(bytes);
            }
        }
    }
    None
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

    // Save rollback snapshot of currently installed folders on blocking thread pool before overwriting
    if !old_folders.is_empty() {
        save_rollback_blocking(
            client.addons_path.clone(),
            provider,
            external_id.clone(),
            old_folders.clone(),
        )
        .await;
    }

    let result: Result<InstalledAddonView, String> = match provider {
        ProviderKind::CurseForge => {
            let cf = state.cf_client();
            let mod_id: u32 = external_id
                .parse()
                .map_err(|_| "Could not look up that CurseForge addon.".to_string())?;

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
                        "{} does not have a compatible release for {} yet.",
                        cf_mod.name,
                        client.flavor.display_name(),
                    )
                })?,
            };

            let cf_file = cf.get_file(mod_id, resolved_file_id).await?;
            let bytes: Vec<u8> = if let Some(download_url) = cf_file.download_url.as_deref() {
                download_bytes_with_progress(&state.http, download_url, &emit_progress).await?
            } else {
                // 1. Try official GitHub Release mirror (author's linked sourceUrl or curated open-source mirror)
                let mut mirrored_bytes: Option<Vec<u8>> = None;
                let mut gh_candidates: Vec<String> = Vec::new();
                if let Some(repo) = cf_mod
                    .links
                    .as_ref()
                    .and_then(|l| l.source_url.as_deref())
                    .and_then(open_sources::parse_github_repo)
                {
                    gh_candidates.push(repo);
                }
                if let Some(curated_repo) =
                    github_catalog::find_curated_github_mirror(&cf_mod.name, client.flavor)
                {
                    if !gh_candidates
                        .iter()
                        .any(|r| r.eq_ignore_ascii_case(curated_repo))
                    {
                        gh_candidates.push(curated_repo.to_string());
                    }
                }
                for repo in gh_candidates {
                    if let Ok(rel) =
                        open_sources::resolve_github_latest(&state.http, &repo, client.flavor).await
                    {
                        if let Ok(b) = download_bytes_with_progress(
                            &state.http,
                            &rel.download_url,
                            &emit_progress,
                        )
                        .await
                        {
                            mirrored_bytes = Some(b);
                            break;
                        }
                    }
                }

                // 2. Try official WoWInterface mirror matching normalized addon title + WoW flavor
                if mirrored_bytes.is_none() {
                    if let Ok(catalog) = state.get_wowi_catalog().await {
                        let target_key = normalize_addon_dedupe_key(&cf_mod.name);
                        if let Some(wowi_match) = catalog.iter().find(|e| {
                            !target_key.is_empty()
                                && normalize_addon_dedupe_key(&e.title) == target_key
                                && (client.flavor.patch_prefixes().is_empty()
                                    || e.game_versions
                                        .iter()
                                        .any(|v| client.flavor.matches_game_version(v)))
                        }) {
                            if let Ok(detail) = open_sources::fetch_wowi_file_detail(
                                &state.http,
                                &wowi_match.id.to_string(),
                            )
                            .await
                            {
                                if let Ok(b) = download_bytes_with_progress(
                                    &state.http,
                                    &detail.download_uri,
                                    &emit_progress,
                                )
                                .await
                                {
                                    mirrored_bytes = Some(b);
                                }
                            }
                        }
                    }
                }

                // 3. Official CurseForge browser download + automatic ~/Downloads watcher
                match mirrored_bytes {
                    Some(b) => b,
                    None => {
                        let manual_url =
                            curseforge::manual_download_url(&cf_mod.slug, resolved_file_id);
                        let dl_dir = dirs::download_dir();
                        let before = dl_dir
                            .as_deref()
                            .map(snapshot_downloads_dir)
                            .unwrap_or_default();

                        emit_progress("browser_download", None);
                        {
                            use tauri_plugin_opener::OpenerExt;
                            app.opener()
                                .open_url(&manual_url, None::<&str>)
                                .map_err(|_| {
                                    format!(
                                        "Could not open your browser to download {}.",
                                        cf_mod.name
                                    )
                                })?;
                        }

                        let watched = match dl_dir.as_deref() {
                            Some(dir) => {
                                wait_for_browser_downloaded_zip(
                                    dir,
                                    &before,
                                    &cf_file.file_name,
                                    &cf_mod.slug,
                                )
                                .await
                            }
                            None => None,
                        };

                        match watched {
                            Some(b) => b,
                            None => {
                                emit_progress("done", Some(100));
                                return Err(format!(
                                    "Opened {} in your browser to download. Once it finishes, add it via Tools → Install from .zip.",
                                    cf_mod.name
                                ));
                            }
                        }
                    }
                }
            };

            emit_progress("extracting", None);
            let folders =
                extract_zip_blocking(bytes, client.addons_path.clone(), old_folders.clone())
                    .await?;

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
                                    if let Ok(dep_folders) = extract_zip_blocking(
                                        dep_bytes,
                                        client.addons_path.clone(),
                                        Vec::new(),
                                    )
                                    .await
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
            let folders =
                extract_zip_blocking(bytes, client.addons_path.clone(), old_folders).await?;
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
            let folders =
                extract_zip_blocking(bytes, client.addons_path.clone(), old_folders).await?;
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
            let folders =
                extract_zip_blocking(bytes, client.addons_path.clone(), old_folders).await?;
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
        ProviderKind::Local => Err("Local-only addons cannot be updated online.".to_string()),
    };

    emit_progress("done", Some(100));
    result
}

#[tauri::command]
async fn install_local_zip(client: WowClient, zip_path: String) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        let bytes = installer::read_local_zip(Path::new(&zip_path))?;
        installer::extract_addon_zip(&bytes, Path::new(&client.addons_path), &[])
    })
    .await
    .map_err(|_| "Could not finish extracting the .zip file.".to_string())?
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
async fn rollback_addon(
    state: State<'_, AppState>,
    client: WowClient,
    provider: ProviderKind,
    external_id: String,
) -> Result<Vec<String>, String> {
    let addons_path = client.addons_path.clone();
    let ext_clone = external_id.clone();
    let bytes = tokio::task::spawn_blocking(move || {
        backup::read_rollback_snapshot(&addons_path, provider, &ext_clone)
    })
    .await
    .map_err(|_| "Could not read the previous version backup.".to_string())??;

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

    let folders = extract_zip_blocking(bytes, client.addons_path.clone(), old_folders).await?;
    // Pin the rolled-back addon so Auto-Update / Update All doesn't immediately re-apply the broken version
    let _ = state
        .store
        .set_addon_pinned(&client.addons_path, provider, &external_id, true);
    Ok(folders)
}

#[tauri::command]
async fn create_wtf_backup(
    state: State<'_, AppState>,
    client: WowClient,
    label: Option<String>,
) -> Result<backup::BackupInfo, String> {
    let client_for_zip = client.clone();
    let mut info =
        tokio::task::spawn_blocking(move || backup::create_wtf_backup(&client_for_zip, label))
            .await
            .map_err(|_| "Could not finish creating the WTF backup.".to_string())??;

    // Automatically store new snapshots in LiteForge Cloud when signed into Battle.net
    let cfg = state.store.load_config();
    let signed_in = cfg
        .auth_session
        .as_ref()
        .map(|s| !s.token.trim().is_empty())
        .unwrap_or(false);
    if signed_in && cfg.cloud_sync_wtf_backups {
        if let Ok(cloud) =
            backup::upload_wtf_backup_to_cloud(&state.http, &state.store, &client, &info.id).await
        {
            info.cloud_id = Some(cloud.id);
        }
    }

    Ok(info)
}

#[tauri::command]
fn get_machine_info() -> backup::MachineInfo {
    backup::detect_machine_info()
}

#[tauri::command]
async fn list_cloud_wtf_backups(
    state: State<'_, AppState>,
    flavor: Option<String>,
) -> Result<backup::CloudWtfBackupListResponse, String> {
    backup::list_cloud_wtf_backups(&state.http, &state.store, flavor.as_deref()).await
}

#[tauri::command]
async fn upload_wtf_backup_to_cloud(
    state: State<'_, AppState>,
    client: WowClient,
    backup_id: String,
) -> Result<backup::CloudWtfBackupSummary, String> {
    backup::upload_wtf_backup_to_cloud(&state.http, &state.store, &client, &backup_id).await
}

#[tauri::command]
async fn restore_cloud_wtf_backup(
    state: State<'_, AppState>,
    client: WowClient,
    cloud_backup: backup::CloudWtfBackupSummary,
    restore_now: Option<bool>,
) -> Result<backup::BackupInfo, String> {
    let should_restore = restore_now.unwrap_or(true);
    if should_restore && is_wow_running() {
        return Err("Close World of Warcraft before restoring a WTF backup.".to_string());
    }
    backup::download_and_restore_cloud_wtf_backup(
        &state.http,
        &state.store,
        &client,
        &cloud_backup,
        should_restore,
    )
    .await
}

#[tauri::command]
async fn delete_cloud_wtf_backup(
    state: State<'_, AppState>,
    cloud_backup_id: String,
) -> Result<(), String> {
    backup::delete_cloud_wtf_backup(&state.http, &state.store, &cloud_backup_id).await
}

#[tauri::command]
fn list_wtf_backups(client: WowClient) -> Vec<backup::BackupInfo> {
    backup::list_wtf_backups(&client)
}

#[tauri::command]
async fn restore_wtf_backup(client: WowClient, backup_id: String) -> Result<(), String> {
    if is_wow_running() {
        return Err("Close World of Warcraft before restoring a WTF backup.".to_string());
    }
    tokio::task::spawn_blocking(move || backup::restore_wtf_backup(&client, &backup_id))
        .await
        .map_err(|_| "Could not finish restoring the WTF backup.".to_string())?
}

#[tauri::command]
fn delete_wtf_backup(backup_id: String) -> Result<(), String> {
    backup::delete_wtf_backup(&backup_id)
}

#[tauri::command]
async fn scan_saved_variables(client: WowClient) -> Vec<SavedVarItem> {
    tokio::task::spawn_blocking(move || backup::scan_saved_variables(&client))
        .await
        .unwrap_or_default()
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
        .map_err(|_| "Could not create a share code for this addon list.".to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(json);
    Ok(format!("LF1:{}", encoded))
}

#[tauri::command]
fn parse_addon_pack(payload: String) -> Result<ExportedAddonPack, String> {
    let trimmed = payload.trim();
    if let Some(b64) = trimmed.strip_prefix("LF1:") {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| {
                "That share code looks incomplete or damaged. Try copying it again.".to_string()
            })?;
        serde_json::from_slice::<ExportedAddonPack>(&bytes).map_err(|_| {
            "That share code could not be read. Make sure you copied the full code.".to_string()
        })
    } else {
        serde_json::from_str::<ExportedAddonPack>(trimmed).map_err(|_| {
            "Could not read that share code. Paste a valid LiteForge share code and try again."
                .to_string()
        })
    }
}

#[tauri::command]
async fn install_companion_addon(
    state: State<'_, AppState>,
    client: WowClient,
) -> Result<(), String> {
    companion::install_companion_addon(&state.http, &client).await?;
    let dest = companion::companion_guide_dir(&client);
    state.guide.write_companion_guide_files(&dest, &state.store)?;
    Ok(())
}

#[tauri::command]
fn read_tradeskill_cooldowns(client: WowClient) -> TradeskillSnapshot {
    companion::read_tradeskill_cooldowns(&client)
}

#[tauri::command]
async fn read_market_snapshot(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
    extra_items: Option<Vec<models::MarketListItem>>,
) -> Result<MarketSnapshot, String> {
    let extras = extra_items.unwrap_or_default();
    let cfg = state.store.load_config();
    let server_url = cfg
        .market_server_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(models::DEFAULT_MARKET_SERVER_URL));
    let pref_realm = realm
        .as_deref()
        .or_else(|| cfg.market_selected_realms.get(&client.id).map(String::as_str));
    let cache_dir = state.store.data_dir();
    Ok(market::read_market_snapshot(
        &state.http,
        &client,
        &cache_dir,
        pref_realm,
        &extras,
        server_url,
        &cfg.market_region,
        &cfg.market_ruleset,
    )
    .await)
}

#[tauri::command]
async fn search_all_market_items(
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
    query: String,
    signal_filter: Option<String>,
    sort_by: Option<String>,
    limit: Option<usize>,
) -> Result<models::AllMarketSearchResult, String> {
    let cfg = state.store.load_config();
    let server_url = cfg
        .market_server_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(Some(models::DEFAULT_MARKET_SERVER_URL));
    let pref_realm = realm
        .as_deref()
        .or_else(|| cfg.market_selected_realms.get(&client.id).map(String::as_str));
    let cache_dir = state.store.data_dir();
    Ok(market::search_all_market_items(
        &state.http,
        &client,
        &cache_dir,
        pref_realm,
        &query,
        signal_filter.as_deref(),
        sort_by.as_deref(),
        limit.unwrap_or(80),
        server_url,
        &cfg.market_region,
        &cfg.market_ruleset,
    )
    .await)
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
    let pref_realm = realm
        .as_deref()
        .or_else(|| cfg.market_selected_realms.get(&client.id).map(String::as_str));
    let cache_dir = state.store.data_dir();
    market::sync_market_to_server(
        &state.http,
        &client,
        &cache_dir,
        pref_realm,
        server_url,
        &cfg.market_region,
        &cfg.market_ruleset,
        cfg.auth_session.as_ref(),
    )
    .await
}

#[tauri::command]
async fn check_market_auto_sync(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    client: WowClient,
    realm: Option<String>,
) -> Result<models::MarketAutoSyncResult, String> {
    let cfg = state.store.load_config();
    let server_url = cfg
        .market_server_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(models::DEFAULT_MARKET_SERVER_URL);
    let pref_realm = realm
        .as_deref()
        .or_else(|| cfg.market_selected_realms.get(&client.id).map(String::as_str));
    let cache_dir = state.store.data_dir();
    let res = market::check_and_auto_sync_client(
        &state.http,
        &client,
        &cache_dir,
        pref_realm,
        server_url,
        &cfg.market_region,
        cfg.auth_session.as_ref(),
    )
    .await?;
    if res.uploaded {
        let _ = app.emit("market-auto-uploaded", &res);
    }
    Ok(res)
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
    let pref_realm = realm
        .as_deref()
        .or_else(|| cfg.market_selected_realms.get(&client.id).map(String::as_str));
    let cache_dir = state.store.data_dir();
    Ok(market::get_item_candles(
        &state.http,
        &client,
        &cache_dir,
        pref_realm,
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
        .map_err(|_| "Could not download the addon archive. Check your internet connection.".to_string())?;
    if !resp.status().is_success() {
        return Err("The addon download link is temporarily unavailable. Please try again.".to_string());
    }
    let total = resp.content_length();
    let mut buf = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut stream = resp.bytes_stream();
    let mut last_pct: u8 = 0;

    while let Some(chunk) = stream.next().await {
        let data = chunk
            .map_err(|_| "The download was interrupted before finishing. Please try again.".to_string())?;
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

#[tauri::command]
async fn get_wcl_auth_status(
    state: State<'_, AppState>,
    flavor: WowFlavor,
    verify: bool,
) -> Result<WclAuthStatus, String> {
    let creds = state.store.wcl_credentials();
    Ok(state
        .wcl
        .check_auth_status(&state.http, creds, flavor, verify)
        .await)
}

#[tauri::command]
async fn save_wcl_credentials(
    state: State<'_, AppState>,
    client_id: Option<String>,
    client_secret: Option<String>,
    flavor: WowFlavor,
) -> Result<WclAuthStatus, String> {
    let mut cfg = state.store.load_config();
    cfg.wcl_client_id = client_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    cfg.wcl_client_secret = client_secret
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    state.store.save_config(&cfg)?;
    state.wcl.clear_token().await;

    let creds = state.store.wcl_credentials();
    let should_verify = creds.is_some();
    Ok(state
        .wcl
        .check_auth_status(&state.http, creds, flavor, should_verify)
        .await)
}

#[tauri::command]
fn discover_wtf_characters(state: State<'_, AppState>, client: WowClient) -> Vec<WtfCharacter> {
    let cfg = state.store.load_config();
    wcl::discover_wtf_characters(&client, &cfg.wcl_linked_characters)
}

#[tauri::command]
async fn fetch_wcl_character_profile(
    state: State<'_, AppState>,
    client: WowClient,
    character_id: Option<u64>,
    name: Option<String>,
    realm: Option<String>,
    region: Option<String>,
    zone_id: Option<u32>,
) -> Result<WclCharacterProfile, String> {
    let (cid, csec, _) = state.store.wcl_credentials().ok_or_else(|| {
        "Connect your Warcraft Logs API client first (click (?) for the 30-second setup guide)."
            .to_string()
    })?;
    let token = state.wcl.get_token(&state.http, &cid, &csec).await?;
    let mut cfg = state.store.load_config();
    let (profile, linked_rec) = wcl::fetch_character_profile(
        &state.wcl,
        &state.http,
        &token,
        client.flavor,
        character_id,
        name.as_deref(),
        realm.as_deref(),
        region.as_deref(),
        zone_id,
        &cfg.wcl_linked_characters,
    )
    .await?;

    if let Some(existing) = cfg
        .wcl_linked_characters
        .iter_mut()
        .find(|c| c.id == linked_rec.id)
    {
        *existing = linked_rec;
    } else {
        cfg.wcl_linked_characters.push(linked_rec);
    }
    let _ = state.store.save_config(&cfg);

    Ok(profile)
}

#[tauri::command]
async fn analyze_wcl_report(
    state: State<'_, AppState>,
    client: WowClient,
    report_input: String,
    player_name: Option<String>,
) -> Result<WclReportAnalysis, String> {
    let (cid, csec, _) = state.store.wcl_credentials().ok_or_else(|| {
        "Connect your Warcraft Logs API client first (click (?) for the 30-second setup guide)."
            .to_string()
    })?;
    let token = state.wcl.get_token(&state.http, &cid, &csec).await?;
    let mut cfg = state.store.load_config();
    let wtf_chars = wcl::discover_wtf_characters(&client, &cfg.wcl_linked_characters);

    let (analysis, new_links) = wcl::analyze_report(
        &state.wcl,
        &state.http,
        &token,
        client.flavor,
        &report_input,
        player_name.as_deref(),
        &wtf_chars,
    )
    .await?;

    // Persist newly discovered character IDs and add report to recent history
    for nl in new_links {
        if let Some(existing) = cfg.wcl_linked_characters.iter_mut().find(|c| c.id == nl.id) {
            *existing = nl;
        } else {
            cfg.wcl_linked_characters.push(nl);
        }
    }
    cfg.wcl_recent_reports
        .retain(|r| !r.code.eq_ignore_ascii_case(&analysis.code));
    cfg.wcl_recent_reports.insert(
        0,
        WclSavedReport {
            code: analysis.code.clone(),
            title: analysis.title.clone(),
            zone_name: analysis.zone_name.clone(),
            start_time: analysis.start_time,
            web_url: analysis.web_url.clone(),
            player_name: Some(analysis.selected_player.name.clone()),
        },
    );
    cfg.wcl_recent_reports.truncate(12);
    let _ = state.store.save_config(&cfg);

    Ok(analysis)
}

// ============================================================================
// Leveling Guide Commands
// ============================================================================

#[tauri::command]
fn get_leveling_guide_dataset(state: State<'_, AppState>) -> GuideDataset {
    state.guide.get_dataset().0
}

#[tauri::command]
async fn refresh_leveling_guide(
    state: State<'_, AppState>,
    client: Option<WowClient>,
) -> Result<GuideDataset, String> {
    state
        .guide
        .refresh_live_guide(&state.http, &state.store, client.as_ref())
        .await
}

#[tauri::command]
fn get_guide_state(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    catch_up_character_id: Option<String>,
) -> Result<GuideStatePayload, String> {
    state.guide.sync_and_read_state(
        &state.store,
        client.as_ref(),
        catch_up_character_id.as_deref(),
    )
}

#[tauri::command]
fn select_guide_character(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .select_character(&state.store, client.as_ref(), &character_id)
}

#[tauri::command]
fn add_guide_character(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    name: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .add_character(&state.store, client.as_ref(), &name)
}

#[tauri::command]
fn rename_guide_character(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    name: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .rename_character(&state.store, client.as_ref(), &character_id, &name)
}

#[tauri::command]
fn delete_guide_character(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .delete_character(&state.store, client.as_ref(), &character_id)
}

#[tauri::command]
fn update_guide_route_settings(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    settings: GuideRouteSettings,
) -> Result<GuideStatePayload, String> {
    state.guide.update_route_settings(
        &state.store,
        client.as_ref(),
        &character_id,
        settings,
    )
}

#[tauri::command]
fn set_guide_step_status(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    step_id: String,
    status: Option<String>,
) -> Result<GuideStatePayload, String> {
    state.guide.set_step_status(
        &state.store,
        client.as_ref(),
        &character_id,
        &step_id,
        status.as_deref(),
    )
}

#[tauri::command]
fn set_guide_active_step(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    step_id: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .set_active_step(&state.store, client.as_ref(), &character_id, &step_id)
}

#[tauri::command]
fn set_guide_step_note(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    step_id: String,
    note: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .set_step_note(&state.store, client.as_ref(), &character_id, &step_id, &note)
}

#[tauri::command]
fn undo_guide_progress(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .undo_progress(&state.store, client.as_ref(), &character_id)
}

#[tauri::command]
fn redo_guide_progress(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .redo_progress(&state.store, client.as_ref(), &character_id)
}

#[tauri::command]
fn catch_up_guide_by_level(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    character_id: String,
    override_level: Option<u32>,
) -> Result<GuideStatePayload, String> {
    state.guide.catch_up_by_level(
        &state.store,
        client.as_ref(),
        &character_id,
        override_level,
    )
}

#[tauri::command]
fn export_guide_backup(state: State<'_, AppState>) -> Result<String, String> {
    state.guide.export_backup_json(&state.store)
}

#[tauri::command]
fn import_guide_backup(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    raw_json: String,
) -> Result<GuideStatePayload, String> {
    state
        .guide
        .import_backup_json(&state.store, client.as_ref(), &raw_json)
}

// ============================================================================
// Battle.net OAuth Account & Community Packs (Addon Packs + Leveling Packs)
// ============================================================================

#[tauri::command]
async fn get_liteforge_auth_status(
    state: State<'_, AppState>,
    verify: bool,
) -> Result<LiteForgeAuthStatus, String> {
    Ok(community::get_auth_status(&state.http, &state.store, verify).await)
}

#[tauri::command]
async fn start_bnet_oauth_login(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<StartBnetOAuthPayload, String> {
    let app_handle = app.clone();
    community::start_bnet_oauth(&state.oauth, &state.http, &state.store, move |status| {
        show_main_window(&app_handle);
        let _ = app_handle.emit("liteforge-auth-updated", &status);
    })
    .await
}

#[tauri::command]
async fn poll_bnet_oauth_login(
    state: State<'_, AppState>,
    poll_token: String,
) -> Result<BnetPollPayload, String> {
    community::poll_bnet_oauth(&state.oauth, &state.http, &state.store, &poll_token).await
}

#[tauri::command]
fn cancel_bnet_oauth_login(state: State<'_, AppState>) {
    community::cancel_bnet_oauth(&state.oauth);
}

#[tauri::command]
async fn logout_liteforge_account(
    state: State<'_, AppState>,
) -> Result<LiteForgeAuthStatus, String> {
    community::logout_account(&state.http, &state.store).await
}

#[tauri::command]
async fn get_authenticated_web_url(
    state: State<'_, AppState>,
    rel_path: Option<String>,
) -> Result<String, String> {
    Ok(community::build_authenticated_web_url(
        &state.http,
        &state.store,
        rel_path.as_deref(),
    )
    .await)
}

#[tauri::command]
async fn search_community_packs(
    state: State<'_, AppState>,
    kind: Option<String>,
    flavor: Option<String>,
    faction: Option<String>,
    query: String,
    sort: String,
    mine_only: bool,
) -> Result<CommunityPackListPayload, String> {
    community::search_community_packs(
        &state.http,
        &state.store,
        kind,
        flavor,
        faction,
        query,
        sort,
        mine_only,
    )
    .await
}

#[tauri::command]
async fn fetch_community_pack(
    state: State<'_, AppState>,
    pack_id: String,
    preview: bool,
) -> Result<CommunityPackDetailPayload, String> {
    community::fetch_community_pack(&state.http, &state.store, &pack_id, preview).await
}

#[tauri::command]
async fn publish_addon_pack_to_server(
    state: State<'_, AppState>,
    local_pack_id: Option<String>,
    server_pack_id: Option<String>,
    name: String,
    tagline: String,
    description: String,
    flavor: WowFlavor,
    version: String,
    tags: Vec<String>,
    addons: Vec<ExportedAddonEntry>,
) -> Result<CommunityPackSummary, String> {
    community::publish_addon_pack(
        &state.http,
        &state.store,
        local_pack_id,
        server_pack_id,
        name,
        tagline,
        description,
        flavor,
        version,
        tags,
        addons,
    )
    .await
}

#[tauri::command]
async fn pull_community_addon_pack(
    state: State<'_, AppState>,
    server_pack_id: String,
) -> Result<CustomAddonPack, String> {
    community::pull_community_addon_pack(&state.http, &state.store, &server_pack_id).await
}

#[tauri::command]
async fn publish_leveling_pack_to_server(
    state: State<'_, AppState>,
    local_pack_id: String,
    name: String,
    tagline: String,
    description: String,
    flavor: String,
    faction: String,
    version: String,
    tags: Vec<String>,
) -> Result<CommunityPackSummary, String> {
    community::publish_leveling_pack(
        &state.http,
        &state.store,
        &state.guide,
        local_pack_id,
        name,
        tagline,
        description,
        flavor,
        faction,
        version,
        tags,
    )
    .await
}

#[tauri::command]
async fn pull_community_leveling_pack(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    server_pack_id: String,
    activate: bool,
) -> Result<LevelingPackSummary, String> {
    community::pull_community_leveling_pack(
        &state.http,
        &state.store,
        &state.guide,
        client.as_ref(),
        &server_pack_id,
        activate,
    )
    .await
}

#[tauri::command]
async fn delete_community_pack(
    state: State<'_, AppState>,
    server_pack_id: String,
) -> Result<(), String> {
    community::delete_server_pack(&state.http, &state.store, &server_pack_id).await
}

#[tauri::command]
fn list_leveling_packs(state: State<'_, AppState>) -> LevelingPacksState {
    state.guide.list_packs(&state.store)
}

#[tauri::command]
fn activate_leveling_pack(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    pack_id: String,
) -> Result<LevelingPacksState, String> {
    state
        .guide
        .activate_pack(&state.store, client.as_ref(), &pack_id)
}

#[tauri::command]
fn export_leveling_pack_json(
    state: State<'_, AppState>,
    pack_id: Option<String>,
) -> Result<String, String> {
    state
        .guide
        .export_pack_json(&state.store, pack_id.as_deref())
}

#[tauri::command]
fn encode_leveling_pack_share_code(
    state: State<'_, AppState>,
    pack_id: Option<String>,
) -> Result<String, String> {
    state
        .guide
        .encode_pack_share_code(&state.store, pack_id.as_deref())
}

#[tauri::command]
fn import_leveling_pack_input(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    raw_input: String,
    activate: bool,
) -> Result<LevelingPackSummary, String> {
    state
        .guide
        .import_pack_input(&state.store, client.as_ref(), &raw_input, activate)
}

#[tauri::command]
fn delete_local_leveling_pack(
    state: State<'_, AppState>,
    client: Option<WowClient>,
    pack_id: String,
) -> Result<LevelingPacksState, String> {
    state
        .guide
        .delete_local_pack(&state.store, client.as_ref(), &pack_id)
}

#[tauri::command]
async fn sync_codex_from_client(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    client: WowClient,
) -> Result<codex::CodexSyncSummary, String> {
    let res = codex::sync_client_codex(&state.http, &state.store, &client).await?;
    if res.uploaded_any() {
        let _ = app.emit("codex-auto-uploaded", &res);
    }
    Ok(res)
}

#[tauri::command]
async fn codex_fetch_json(
    state: State<'_, AppState>,
    rel_path_and_query: String,
) -> Result<serde_json::Value, String> {
    codex::fetch_codex_json(&state.http, &state.store, &rel_path_and_query).await
}

#[tauri::command]
async fn codex_post_comment(
    state: State<'_, AppState>,
    flavor: String,
    kind: String,
    id: i64,
    body: String,
) -> Result<serde_json::Value, String> {
    codex::post_codex_comment(&state.http, &state.store, &flavor, &kind, id, &body).await
}

#[tauri::command]
async fn codex_delete_comment(
    state: State<'_, AppState>,
    comment_id: i64,
) -> Result<serde_json::Value, String> {
    codex::delete_codex_comment(&state.http, &state.store, comment_id).await
}

#[tauri::command]
fn inspect_local_combat_logs(client: WowClient) -> combat_log::ClientLoggingStatus {
    combat_log::inspect_client_combat_logs(&client)
}

#[tauri::command]
fn enable_client_advanced_logging(client: WowClient) -> Result<bool, String> {
    combat_log::enable_advanced_combat_logging(&client)
}

#[tauri::command]
async fn upload_local_combat_log(
    state: State<'_, AppState>,
    client: WowClient,
    log_path: String,
    title: Option<String>,
    visibility: Option<String>,
    guild_id: Option<i64>,
    archive_after_upload: Option<bool>,
    report_code: Option<String>,
    auto_merge: Option<bool>,
) -> Result<serde_json::Value, String> {
    combat_log::parse_and_upload_combat_log(
        &state.http,
        &state.store,
        &client,
        &log_path,
        title.as_deref(),
        visibility.as_deref(),
        guild_id,
        archive_after_upload.unwrap_or(true),
        report_code.as_deref(),
        auto_merge,
    )
    .await
}

#[tauri::command]
fn archive_local_combat_log(
    client: WowClient,
    log_path: String,
    rotate_original: Option<bool>,
) -> Result<combat_log::LocalArchivedLogFile, String> {
    combat_log::archive_local_combat_log(&client, &log_path, rotate_original.unwrap_or(true))
}

#[tauri::command]
fn delete_local_combat_log_file(client: WowClient, file_path: String) -> Result<bool, String> {
    combat_log::delete_local_combat_log_file(&client, &file_path)
}

#[tauri::command]
async fn preview_local_combat_log(
    client: WowClient,
    log_path: String,
    title: Option<String>,
) -> Result<combat_log::LocalCombatLogPreview, String> {
    combat_log::preview_local_combat_log(&client, &log_path, title.as_deref()).await
}

#[tauri::command]
async fn query_local_combat_log_events(
    log_path: String,
    start_line: Option<u64>,
    end_line: Option<u64>,
    event_type: Option<String>,
    actor: Option<String>,
    q: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<liteforge_combat_log::RawEventsPage, String> {
    combat_log::query_local_combat_log_events(
        &log_path,
        start_line,
        end_line,
        event_type.unwrap_or_else(|| "all".to_string()),
        actor.unwrap_or_default(),
        q.unwrap_or_default(),
        offset.unwrap_or(0),
        limit.unwrap_or(150),
    )
    .await
}

#[tauri::command]
async fn logs_fetch_json(
    state: State<'_, AppState>,
    rel_path_and_query: String,
) -> Result<serde_json::Value, String> {
    combat_log::fetch_logs_json(&state.http, &state.store, &rel_path_and_query).await
}

#[tauri::command]
async fn server_api_request(
    state: State<'_, AppState>,
    method: String,
    rel_path_and_query: String,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    combat_log::authed_server_request(
        &state.http,
        &state.store,
        &method,
        &rel_path_and_query,
        body,
    )
    .await
}

#[tauri::command]
async fn logs_delete_report(
    state: State<'_, AppState>,
    code: String,
) -> Result<serde_json::Value, String> {
    combat_log::delete_logs_report(&state.http, &state.store, &code).await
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
            if let Some(auth_cb) = deeplink::parse_auth_deeplink(&arg) {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let st = handle.state::<AppState>();
                    if let Ok(status) = community::complete_deeplink_oauth_callback(
                        &st.oauth,
                        &st.http,
                        &st.store,
                        auth_cb.code.as_deref(),
                        auth_cb.state.as_deref(),
                        auth_cb.error.as_deref(),
                    )
                    .await
                    {
                        let _ = handle.emit("liteforge-auth-updated", &status);
                    }
                });
            } else if let Some(dl) = deeplink::parse_deeplink(&arg) {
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

            // Automatic 10-minute background uploader for Market AH scans & Companion Codex discoveries:
            // hashes local Auctionator / Auctioneer scan files and LiteForgeCompanion.lua (SHA-256 +
            // per-entity content hashing) on startup and every 10 minutes, uploading only newly logged
            // entries under the user's verified Battle.net BattleTag (or spooling to local disk offline).
            let market_bg_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(8)).await;
                loop {
                    let (http, store, cache_dir, cfg, clients) = {
                        let st = market_bg_handle.state::<AppState>();
                        let cfg = st.store.load_config();
                        let clients = discovery::discover_clients(&cfg.custom_paths);
                        (
                            st.http.clone(),
                            st.store.clone(),
                            st.store.data_dir(),
                            cfg,
                            clients,
                        )
                    };
                    let server_url = cfg
                        .market_server_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(models::DEFAULT_MARKET_SERVER_URL)
                        .to_string();
                    for client in clients {
                        let pref_realm = cfg.market_selected_realms.get(&client.id).map(String::as_str);
                        if let Ok(res) = market::check_and_auto_sync_client(
                            &http,
                            &client,
                            &cache_dir,
                            pref_realm,
                            &server_url,
                            &cfg.market_region,
                            cfg.auth_session.as_ref(),
                        )
                        .await
                        {
                            if res.uploaded {
                                let _ = market_bg_handle.emit("market-auto-uploaded", &res);
                            }
                        }

                        if let Ok(codex_res) =
                            codex::sync_client_codex(&http, &store, &client).await
                        {
                            if codex_res.uploaded_any() {
                                let _ =
                                    market_bg_handle.emit("codex-auto-uploaded", &codex_res);
                            }
                        }

                        if let Ok(lc_count) =
                            companion::sync_loot_council_awards(&http, &store, &client).await
                        {
                            if lc_count > 0 {
                                let _ =
                                    market_bg_handle.emit("loot-council-auto-uploaded", lc_count);
                            }
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(10 * 60)).await;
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
            handle_auth_deeplink_url,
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
            get_machine_info,
            list_wtf_backups,
            restore_wtf_backup,
            delete_wtf_backup,
            list_cloud_wtf_backups,
            upload_wtf_backup_to_cloud,
            restore_cloud_wtf_backup,
            delete_cloud_wtf_backup,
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
            check_market_auto_sync,
            get_item_candles,
            launch_wow_client,
            is_wow_running,
            launch_uninstaller,
            get_wcl_auth_status,
            save_wcl_credentials,
            discover_wtf_characters,
            fetch_wcl_character_profile,
            analyze_wcl_report,
            get_leveling_guide_dataset,
            refresh_leveling_guide,
            get_guide_state,
            select_guide_character,
            add_guide_character,
            rename_guide_character,
            delete_guide_character,
            update_guide_route_settings,
            set_guide_step_status,
            set_guide_active_step,
            set_guide_step_note,
            undo_guide_progress,
            redo_guide_progress,
            catch_up_guide_by_level,
            export_guide_backup,
            import_guide_backup,
            get_liteforge_auth_status,
            start_bnet_oauth_login,
            poll_bnet_oauth_login,
            cancel_bnet_oauth_login,
            logout_liteforge_account,
            get_authenticated_web_url,
            search_community_packs,
            fetch_community_pack,
            publish_addon_pack_to_server,
            pull_community_addon_pack,
            publish_leveling_pack_to_server,
            pull_community_leveling_pack,
            delete_community_pack,
            list_leveling_packs,
            activate_leveling_pack,
            export_leveling_pack_json,
            encode_leveling_pack_share_code,
            import_leveling_pack_input,
            delete_local_leveling_pack,
            sync_codex_from_client,
            codex_fetch_json,
            codex_post_comment,
            codex_delete_comment,
            inspect_local_combat_logs,
            enable_client_advanced_logging,
            upload_local_combat_log,
            preview_local_combat_log,
            query_local_combat_log_events,
            archive_local_combat_log,
            delete_local_combat_log_file,
            logs_fetch_json,
            server_api_request,
            logs_delete_report,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_result(
        provider: ProviderKind,
        external_id: &str,
        name: &str,
        author: &str,
        summary: &str,
        download_count: u64,
    ) -> SearchResult {
        SearchResult {
            provider,
            external_id: external_id.to_string(),
            name: name.to_string(),
            author: author.to_string(),
            summary: summary.to_string(),
            download_count,
            thumbnail_url: None,
            website_url: None,
            manual_download_url: None,
            source_url: None,
            latest_version: Some("1.0.0".to_string()),
            latest_file_id: Some("1".to_string()),
            allow_mod_distribution: true,
            installed: false,
            categories: Vec::new(),
            game_versions: vec!["1.60.1".to_string()],
            last_updated: None,
            screenshots: Vec::new(),
        }
    }

    #[test]
    fn relevance_ranks_primary_addon_ahead_of_plugins_and_drops_description_noise() {
        let items = vec![
            // High-download unrelated addon that only matched "TomTom" inside HTML description on CurseForge
            mock_result(
                ProviderKind::CurseForge,
                "99999",
                "Kaliel's Tracker",
                "Kaliel",
                "Quest and world quest objective tracker",
                45_000_000,
            ),
            // Plugin mentioning TomTom in subtitle
            mock_result(
                ProviderKind::CurseForge,
                "22222",
                "HandyNotes: TomTom Waypoints",
                "Someone",
                "Adds TomTom waypoints from HandyNotes pins",
                2_000_000,
            ),
            // Primary addon
            mock_result(
                ProviderKind::CurseForge,
                "11111",
                "TomTom",
                "Cladhaire",
                "Your personal navigation assistant in World of Warcraft",
                32_000_000,
            ),
        ];

        let ranked = merge_and_dedupe_search_results(items, "tomtom", 2);
        assert_eq!(ranked.len(), 2, "Description-only noise should be filtered out");
        assert_eq!(ranked[0].name, "TomTom");
        assert_eq!(ranked[1].name, "HandyNotes: TomTom Waypoints");
    }

    #[test]
    fn keeps_masque_and_masque_skin_plugins_distinct_while_ranking_masque_first() {
        let items = vec![
            mock_result(
                ProviderKind::CurseForge,
                "13592",
                "Masque: Caith",
                "StormFX",
                "Caith skin for Masque",
                9_000_000,
            ),
            mock_result(
                ProviderKind::CurseForge,
                "13588",
                "Masque",
                "StormFX",
                "Button skinning engine for World of Warcraft",
                25_000_000,
            ),
            mock_result(
                ProviderKind::CurseForge,
                "13600",
                "Masque: Shadow",
                "StormFX",
                "Shadow skin for Masque",
                3_000_000,
            ),
        ];

        let ranked = merge_and_dedupe_search_results(items, "masque", 2);
        assert_eq!(ranked.len(), 3);
        assert_eq!(ranked[0].name, "Masque");
        assert_eq!(ranked[1].name, "Masque: Caith");
        assert_eq!(ranked[2].name, "Masque: Shadow");
    }

    #[test]
    fn matches_acronyms_and_numbered_titles_cleanly() {
        let items = vec![
            mock_result(
                ProviderKind::CurseForge,
                "3358",
                "Deadly Boss Mods (DBM)",
                "MysticalOS",
                "Ultimate boss encounter alerts",
                120_000_000,
            ),
            mock_result(
                ProviderKind::CurseForge,
                "9001",
                "DBM - Dungeons, Delves, Events",
                "MysticalOS",
                "Dungeon boss module",
                20_000_000,
            ),
        ];
        let dbm_ranked = merge_and_dedupe_search_results(items, "dbm", 2);
        assert_eq!(dbm_ranked[0].name, "Deadly Boss Mods (DBM)");

        let bt_items = vec![
            mock_result(
                ProviderKind::CurseForge,
                "13501",
                "Bartender4",
                "Nevcairiel",
                "Full action bar replacement mod",
                65_000_000,
            ),
            mock_result(
                ProviderKind::CurseForge,
                "88888",
                "My Bartender Helper",
                "Someone",
                "Extra profile helper",
                50_000,
            ),
        ];
        let bt_ranked = merge_and_dedupe_search_results(bt_items, "bartender", 2);
        assert_eq!(bt_ranked[0].name, "Bartender4");
    }

    #[test]
    fn blocks_unverified_github_forks_from_hijacking_official_provider_cards() {
        let mut cf_details = mock_result(
            ProviderKind::CurseForge,
            "61284",
            "Details! Damage Meter",
            "Tercioo",
            "Comprehensive combat analysis",
            95_000_000,
        );
        cf_details.allow_mod_distribution = false;
        cf_details.thumbnail_url = Some("https://media.forgecdn.net/details.png".to_string());

        let fork = mock_result(
            ProviderKind::GitHub,
            "random-forker/Details-Damage-Meter",
            "Details! Damage Meter",
            "random-forker",
            "My personal fork",
            0,
        );

        let merged = merge_and_dedupe_search_results(vec![fork, cf_details], "details", 2);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].provider, ProviderKind::CurseForge);
        assert_eq!(merged[0].external_id, "61284");
        assert_eq!(merged[0].download_count, 95_000_000);
    }
}
