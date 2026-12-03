use crate::models::{ApiKeyStatus, AppConfig, PersistedState, TrackedAddon};
use std::fs;
use std::path::PathBuf;

/// Build-time CurseForge API key injected during release builds (Prism Launcher pattern).
const BUILD_TIME_CF_KEY: Option<&str> = option_env!("CURSEFORGE_API_KEY");

pub struct Store {
    config_path: PathBuf,
    state_path: PathBuf,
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
        })
    }

    #[cfg(test)]
    pub fn with_dir(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        Self {
            config_path: dir.join("config.json"),
            state_path: dir.join("state.json"),
        }
    }

    pub fn load_config(&self) -> AppConfig {
        fs::read_to_string(&self.config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), String> {
        let data = serde_json::to_string_pretty(config)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;
        fs::write(&self.config_path, data)
            .map_err(|e| format!("Failed to write config: {}", e))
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
        fs::write(&self.state_path, data)
            .map_err(|e| format!("Failed to write state: {}", e))
    }

    pub fn upsert_tracked_addon(
        &self,
        addons_path: &str,
        addon: TrackedAddon,
    ) -> Result<(), String> {
        let mut state = self.load_state();
        let list = state.clients.entry(addons_path.to_string()).or_default();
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

    pub fn remove_tracked_addon(
        &self,
        addons_path: &str,
        provider: crate::models::ProviderKind,
        external_id: &str,
    ) -> Result<Option<TrackedAddon>, String> {
        let mut state = self.load_state();
        let removed = if let Some(list) = state.clients.get_mut(addons_path) {
            if let Some(idx) = list
                .iter()
                .position(|a| a.provider == provider && a.external_id == external_id)
            {
                Some(list.remove(idx))
            } else {
                None
            }
        } else {
            None
        };
        self.save_state(&state)?;
        Ok(removed)
    }

    /// Resolves the CurseForge API key in order:
    /// 1. User-provided key in Settings
    /// 2. Runtime `CURSEFORGE_API_KEY` environment variable
    /// 3. Compile-time `CURSEFORGE_API_KEY` embedded during official release builds
    pub fn resolve_cf_api_key(&self) -> Option<(String, &'static str)> {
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
        if let Some(k) = BUILD_TIME_CF_KEY {
            let trimmed = k.trim();
            if !trimmed.is_empty() {
                return Some((trimmed.to_string(), "builtin"));
            }
        }
        None
    }

    pub fn cf_api_key_status(&self) -> ApiKeyStatus {
        match self.resolve_cf_api_key() {
            Some((_, src)) => ApiKeyStatus {
                configured: true,
                source: src.to_string(),
            },
            None => ApiKeyStatus {
                configured: false,
                source: "none".to_string(),
            },
        }
    }
}
