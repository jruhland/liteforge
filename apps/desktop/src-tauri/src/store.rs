use crate::models::{
    canonicalize_custom_server_url, resolve_market_server_url, ApiKeyStatus, AppConfig,
    PersistedState, TrackedAddon, CURRENT_CONFIG_VERSION,
};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Store {
    config_path: PathBuf,
    state_path: PathBuf,
    state_write_lock: Arc<Mutex<()>>,
}

impl Store {
    pub fn new() -> Result<Self, String> {
        let base = dirs::config_dir()
            .or_else(dirs::data_local_dir)
            .ok_or_else(|| "Could not locate OS config directory".to_string())?
            .join("liteforge");

        fs::create_dir_all(&base)
            .map_err(|e| format!("Failed to create config directory {:?}: {}", base, e))?;

        Ok(Self {
            config_path: base.join("config.json"),
            state_path: base.join("state.json"),
            state_write_lock: Arc::new(Mutex::new(())),
        })
    }

    #[cfg(test)]
    pub fn with_dir(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            config_path: dir.join("config.json"),
            state_path: dir.join("state.json"),
            state_write_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn data_dir(&self) -> PathBuf {
        self.config_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Runs deterministic schema migrations and canonicalizes override fields so
    /// built-in defaults (like `DEFAULT_MARKET_SERVER_URL`) are never frozen into `config.json`.
    /// Returns `true` if `cfg` was modified and should be persisted back to disk.
    fn migrate_config(cfg: &mut AppConfig) -> bool {
        let mut changed = false;

        if cfg.config_version < CURRENT_CONFIG_VERSION {
            // v0/v1 -> v2: Previous versions materialized the default server URL
            // (`https://liteforge-market.fly.dev` / `https://lite-forge.app`) into `config.json`.
            // Clear any built-in or retired LiteForge host back to `None` so future default
            // URL updates always apply consistently without pinning stale hosts.
            let canonical_url = canonicalize_custom_server_url(cfg.market_server_url.as_deref());
            if cfg.market_server_url != canonical_url {
                cfg.market_server_url = canonical_url;
            }
            cfg.config_version = CURRENT_CONFIG_VERSION;
            changed = true;
        }

        // Always enforce canonical override representation even on current schema versions.
        let canonical_url = canonicalize_custom_server_url(cfg.market_server_url.as_deref());
        if cfg.market_server_url != canonical_url {
            cfg.market_server_url = canonical_url;
            changed = true;
        }

        changed
    }

    pub fn load_config(&self) -> AppConfig {
        let raw = fs::read_to_string(&self.config_path).ok();
        let existed = raw.is_some();
        let mut cfg: AppConfig = raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if Self::migrate_config(&mut cfg) && existed {
            let _ = self.save_config(&cfg);
        }
        cfg
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), String> {
        let mut normalized_cfg = config.clone();
        Self::migrate_config(&mut normalized_cfg);
        let data = serde_json::to_string_pretty(&normalized_cfg)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;
        let tmp = self.config_path.with_extension("json.tmp");
        fs::write(&tmp, data).map_err(|e| format!("Failed to write config: {}", e))?;
        fs::rename(&tmp, &self.config_path).map_err(|e| format!("Failed to write config: {}", e))
    }

    /// Single authoritative LiteForge server base URL for all Desktop backend requests
    /// (Market, Combat Logs, Codex, Cloud Backups, Loot Council, Community Packs, OAuth).
    pub fn effective_server_url(&self) -> String {
        let cfg = self.load_config();
        resolve_market_server_url(cfg.market_server_url.as_deref())
    }

    pub fn load_state(&self) -> PersistedState {
        fs::read_to_string(&self.state_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_state(&self, state: &PersistedState) -> Result<(), String> {
        let data = serde_json::to_string_pretty(state)
            .map_err(|e| format!("Failed to serialize state: {}", e))?;
        // Write-then-rename so concurrent readers never see a truncated file and fall back to empty state.
        let tmp = self.state_path.with_extension("json.tmp");
        fs::write(&tmp, data).map_err(|e| format!("Failed to write state: {}", e))?;
        fs::rename(&tmp, &self.state_path).map_err(|e| format!("Failed to write state: {}", e))
    }

    pub fn normalize_client_key(addons_path: &str) -> String {
        let stripped = addons_path
            .trim()
            .trim_start_matches(r"\\?\")
            .trim_end_matches(['/', '\\']);
        #[cfg(target_os = "windows")]
        {
            stripped.replace('/', r"\").to_ascii_lowercase()
        }
        #[cfg(not(target_os = "windows"))]
        {
            stripped.to_string()
        }
    }

    pub fn get_tracked_addons(&self, addons_path: &str) -> Vec<TrackedAddon> {
        let state = self.load_state();
        let norm = Self::normalize_client_key(addons_path);
        if let Some(list) = state.clients.get(&norm) {
            return list.clone();
        }
        if let Some(list) = state.clients.get(addons_path) {
            return list.clone();
        }
        // Fallback: match any legacy un-normalized key
        for (k, v) in &state.clients {
            if Self::normalize_client_key(k) == norm {
                return v.clone();
            }
        }
        Vec::new()
    }

    pub fn upsert_tracked_addon(
        &self,
        addons_path: &str,
        addon: TrackedAddon,
    ) -> Result<(), String> {
        let _guard = self.state_write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.load_state();
        let key = Self::normalize_client_key(addons_path);
        // Migrate any legacy un-normalized key into the normalized key
        let legacy_keys: Vec<String> = state
            .clients
            .keys()
            .filter(|k| *k != &key && Self::normalize_client_key(k) == key)
            .cloned()
            .collect();
        for lk in legacy_keys {
            if let Some(mut old) = state.clients.remove(&lk) {
                state.clients.entry(key.clone()).or_default().append(&mut old);
            }
        }

        let list = state.clients.entry(key).or_default();

        // Cross-provider handoff: if another tracked addon previously owned any of these folders,
        // transfer ownership cleanly so there are never duplicate entries for the same addon.
        let new_folder_set: std::collections::HashSet<String> = addon
            .folders
            .iter()
            .map(|f| f.to_ascii_lowercase())
            .collect();
        if !new_folder_set.is_empty() {
            list.retain_mut(|other| {
                if other.provider == addon.provider && other.external_id == addon.external_id {
                    return true;
                }
                other
                    .folders
                    .retain(|f| !new_folder_set.contains(&f.to_ascii_lowercase()));
                !other.folders.is_empty()
            });
        }

        if let Some(existing) = list
            .iter_mut()
            .find(|a| a.provider == addon.provider && a.external_id == addon.external_id)
        {
            *existing = addon;
        } else {
            list.push(addon);
        }
        self.save_state(&state)
    }

    /// Returns the set of folder names (lowercased) owned by OTHER tracked addons
    /// in this client, so updating or uninstalling one addon never deletes folders owned by another.
    pub fn folders_owned_by_others(
        &self,
        addons_path: &str,
        exclude_provider: crate::models::ProviderKind,
        exclude_external_id: Option<&str>,
    ) -> std::collections::HashSet<String> {
        self.get_tracked_addons(addons_path)
            .into_iter()
            .filter(|a| {
                !(a.provider == exclude_provider
                    && exclude_external_id == Some(a.external_id.as_str()))
            })
            .flat_map(|a| a.folders.into_iter().map(|f| f.to_ascii_lowercase()))
            .collect()
    }

    pub fn remove_tracked_addon(
        &self,
        addons_path: &str,
        provider: crate::models::ProviderKind,
        external_id: &str,
    ) -> Result<Option<TrackedAddon>, String> {
        let _guard = self.state_write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.load_state();
        let norm = Self::normalize_client_key(addons_path);
        let mut removed = None;
        for (k, list) in state.clients.iter_mut() {
            if Self::normalize_client_key(k) == norm {
                if let Some(idx) = list
                    .iter()
                    .position(|a| a.provider == provider && a.external_id == external_id)
                {
                    removed = Some(list.remove(idx));
                    break;
                }
            }
        }
        self.save_state(&state)?;
        Ok(removed)
    }

    pub fn set_addon_pinned(
        &self,
        addons_path: &str,
        provider: crate::models::ProviderKind,
        external_id: &str,
        pinned: bool,
    ) -> Result<bool, String> {
        let _guard = self.state_write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = self.load_state();
        let norm = Self::normalize_client_key(addons_path);
        for (k, list) in state.clients.iter_mut() {
            if Self::normalize_client_key(k) == norm {
                if let Some(a) = list
                    .iter_mut()
                    .find(|a| a.provider == provider && a.external_id == external_id)
                {
                    a.pinned = pinned;
                    self.save_state(&state)?;
                    return Ok(pinned);
                }
            }
        }
        Err("Addon is not tracked yet".to_string())
    }

    /// The user's own CurseForge key (Settings, then `CURSEFORGE_API_KEY` env var),
    /// used as a fallback when the cf.polymc.org proxied key is unavailable or rejected.
    pub fn user_cf_api_key(&self) -> Option<(String, &'static str)> {
        let cfg = self.load_config();
        if let Some(k) = cfg.curseforge_api_key {
            let trimmed = k.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), "settings"));
            }
        }
        if let Ok(k) = std::env::var("CURSEFORGE_API_KEY") {
            let trimmed = k.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), "env"));
            }
        }
        None
    }

    pub fn cf_api_key_status(&self) -> ApiKeyStatus {
        let source = match self.user_cf_api_key() {
            Some((_, "settings")) => "your personal API key".to_string(),
            Some((_, _)) => "environment variable".to_string(),
            None => "built-in key".to_string(),
        };
        ApiKeyStatus {
            configured: true,
            source,
        }
    }

    /// Resolves Warcraft Logs OAuth2 Client ID & Secret from Settings first, then `WCL_CLIENT_ID` / `WCL_CLIENT_SECRET` env vars.
    pub fn wcl_credentials(&self) -> Option<(String, String, &'static str)> {
        let cfg = self.load_config();
        if let (Some(cid), Some(sec)) = (cfg.wcl_client_id.as_deref(), cfg.wcl_client_secret.as_deref()) {
            let cid = cid.trim();
            let sec = sec.trim();
            if !cid.is_empty() && !sec.is_empty() {
                return Some((cid.to_string(), sec.to_string(), "settings"));
            }
        }
        if let (Ok(cid), Ok(sec)) = (std::env::var("WCL_CLIENT_ID"), std::env::var("WCL_CLIENT_SECRET")) {
            let cid = cid.trim();
            let sec = sec.trim();
            if !cid.is_empty() && !sec.is_empty() {
                return Some((cid.to_string(), sec.to_string(), "env"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ProviderKind, ReleaseChannel};
    use tempfile::tempdir;

    #[test]
    fn parallel_update_all_keeps_every_installed_addon_tracked() {
        let tmp = tempdir().unwrap();
        let store = std::sync::Arc::new(Store::with_dir(tmp.path().to_path_buf()));
        let handles: Vec<_> = (0..16)
            .map(|i| {
                let store = store.clone();
                std::thread::spawn(move || {
                    let addon = TrackedAddon {
                        provider: ProviderKind::CurseForge,
                        external_id: i.to_string(),
                        name: format!("Addon {i}"),
                        author: String::new(),
                        installed_version: "1.0".to_string(),
                        installed_file_id: None,
                        folders: vec![format!("Addon{i}")],
                        website_url: None,
                        thumbnail_url: None,
                        release_channel: ReleaseChannel::Release,
                        pinned: false,
                    };
                    store.upsert_tracked_addon("/wow/AddOns", addon).unwrap();
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(store.get_tracked_addons("/wow/AddOns").len(), 16);
    }

    #[test]
    fn tracked_addons_survive_unc_prefix_and_trailing_slash_differences() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let addon = TrackedAddon {
            provider: ProviderKind::CurseForge,
            external_id: "61284".to_string(),
            name: "Details!".to_string(),
            author: "Tercioo".to_string(),
            installed_version: "1.0".to_string(),
            installed_file_id: Some("12345".to_string()),
            folders: vec!["Details".to_string()],
            website_url: None,
            thumbnail_url: None,
            release_channel: ReleaseChannel::Release,
            pinned: false,
        };
        store
            .upsert_tracked_addon(r"\\?\C:\Games\WoW\__forever__\Interface\AddOns\", addon)
            .unwrap();

        let loaded = store.get_tracked_addons(r"C:\Games\WoW\__forever__\Interface\AddOns");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].external_id, "61284");
    }

    #[test]
    fn cross_provider_install_hands_off_folder_ownership_cleanly() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let path = "/WoW/_retail_/Interface/AddOns";

        // 1. Install BigWigs from GitHub
        store
            .upsert_tracked_addon(
                path,
                TrackedAddon {
                    provider: ProviderKind::GitHub,
                    external_id: "BigWigsMods/BigWigs".to_string(),
                    name: "BigWigs".to_string(),
                    author: "BigWigsMods".to_string(),
                    installed_version: "v429".to_string(),
                    installed_file_id: Some("v429".to_string()),
                    folders: vec!["BigWigs".to_string(), "BigWigs_Core".to_string()],
                    website_url: None,
                    thumbnail_url: None,
                    release_channel: ReleaseChannel::Release,
                    pinned: false,
                },
            )
            .unwrap();

        // 2. Later reinstall BigWigs from CurseForge -> should cleanly replace GitHub entry
        store
            .upsert_tracked_addon(
                path,
                TrackedAddon {
                    provider: ProviderKind::CurseForge,
                    external_id: "2382".to_string(),
                    name: "BigWigs Bossmods".to_string(),
                    author: "Funkydude".to_string(),
                    installed_version: "v430".to_string(),
                    installed_file_id: Some("99999".to_string()),
                    folders: vec!["BigWigs".to_string(), "BigWigs_Core".to_string()],
                    website_url: None,
                    thumbnail_url: None,
                    release_channel: ReleaseChannel::Release,
                    pinned: false,
                },
            )
            .unwrap();

        let loaded = store.get_tracked_addons(path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].provider, ProviderKind::CurseForge);
        assert_eq!(loaded[0].external_id, "2382");
    }

    #[test]
    fn migrates_legacy_market_server_urls_and_omits_default_from_disk() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let cfg_path = tmp.path().join("config.json");

        for legacy in [
            "https://liteforge-market.fly.dev",
            "https://liteforge-market.fly.dev/",
            "https://liteforge.fly.dev",
            "https://liteforge.gg",
            "https://www.liteforge.gg/",
            "http://lite-forge.app/",
            "https://www.lite-forge.app",
            "https://lite-forge.app",
            "",
        ] {
            // Simulate an unversioned (v0) config.json with a frozen server URL
            let mut raw = AppConfig::default();
            raw.config_version = 0;
            raw.market_server_url = Some(legacy.to_string());
            fs::write(&cfg_path, serde_json::to_string_pretty(&raw).unwrap()).unwrap();

            let loaded = store.load_config();
            assert_eq!(loaded.config_version, CURRENT_CONFIG_VERSION);
            assert_eq!(
                loaded.market_server_url, None,
                "default/retired url should clear to None so future defaults apply automatically: {legacy}"
            );
            assert_eq!(store.effective_server_url(), "https://lite-forge.app");

            // Verify config.json on disk was rewritten with configVersion=2 and no frozen marketServerUrl
            let raw_disk = fs::read_to_string(&cfg_path).unwrap();
            assert!(
                !raw_disk.contains("marketServerUrl"),
                "default server URL must not be materialized into config.json: {raw_disk}"
            );
            let persisted: AppConfig = serde_json::from_str(&raw_disk).unwrap();
            assert_eq!(persisted.config_version, CURRENT_CONFIG_VERSION);
            assert_eq!(persisted.market_server_url, None);
        }

        // Preserve genuine custom overrides (loopback / self-hosted) with trailing slash trimmed
        let mut custom = AppConfig::default();
        custom.market_server_url = Some("http://127.0.0.1:18080/".to_string());
        store.save_config(&custom).unwrap();
        assert_eq!(
            store.load_config().market_server_url.as_deref(),
            Some("http://127.0.0.1:18080")
        );
        assert_eq!(store.effective_server_url(), "http://127.0.0.1:18080");

        // Saving the canonical default URL clears the override back to None
        let mut reset = store.load_config();
        reset.market_server_url = Some("https://lite-forge.app".to_string());
        store.save_config(&reset).unwrap();
        assert_eq!(store.load_config().market_server_url, None);
        assert_eq!(store.effective_server_url(), "https://lite-forge.app");
    }
}
