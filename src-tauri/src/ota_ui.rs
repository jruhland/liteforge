use crate::updater::is_newer_version;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Increment this whenever Rust Tauri commands or payload schemas change in a way
/// that requires a native binary update (Tier 2 Tauri updater) instead of a UI-only OTA bundle.
pub const BACKEND_API_VERSION: u32 = 10;

const UI_MANIFEST_URL: &str =
    "https://github.com/jruhland/liteforge/releases/latest/download/ui-manifest.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaUiManifest {
    pub ui_version: String,
    pub backend_api_version: u32,
    pub sha256: String,
    pub bundle_url: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaUiPayload {
    pub version: String,
    pub js: String,
    pub css: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtaUiUpdateInfo {
    pub version: String,
    pub notes: String,
    pub backend_api_version: u32,
}

fn ota_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LiteForge")
        .join("ota-ui")
}

fn current_dir() -> PathBuf {
    ota_dir().join("current")
}

pub fn active_ui_version() -> String {
    let bundled = env!("CARGO_PKG_VERSION").to_string();
    let manifest_path = current_dir().join("manifest.json");
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(m) = serde_json::from_str::<OtaUiManifest>(&raw) {
            if m.backend_api_version == BACKEND_API_VERSION
                && is_newer_version(&bundled, &m.ui_version)
            {
                return m.ui_version;
            }
        }
    }
    bundled
}

pub fn get_active_ota_ui() -> Option<OtaUiPayload> {
    let cur = current_dir();
    let manifest_raw = fs::read_to_string(cur.join("manifest.json")).ok()?;
    let manifest: OtaUiManifest = serde_json::from_str(&manifest_raw).ok()?;

    let bundled = env!("CARGO_PKG_VERSION");
    if manifest.backend_api_version != BACKEND_API_VERSION
        || !is_newer_version(bundled, &manifest.ui_version)
    {
        // Stale or incompatible OTA UI (e.g. native binary was upgraded); clean it up.
        let _ = fs::remove_dir_all(&cur);
        return None;
    }

    let js = fs::read_to_string(cur.join("ui-bundle.js")).ok()?;
    let css = fs::read_to_string(cur.join("ui-bundle.css")).unwrap_or_default();
    Some(OtaUiPayload {
        version: manifest.ui_version,
        js,
        css,
    })
}

pub fn clear_ota_ui() -> Result<(), String> {
    let cur = current_dir();
    if cur.exists() {
        fs::remove_dir_all(&cur).map_err(|e| format!("Failed to clear OTA UI: {}", e))?;
    }
    Ok(())
}

async fn fetch_manifest(http: &Client) -> Result<Option<OtaUiManifest>, String> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let url = format!("{}?t={}", UI_MANIFEST_URL, ts);
    let resp = http
        .get(&url)
        .header("User-Agent", "LiteForge")
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|e| format!("OTA UI manifest request failed: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("OTA UI manifest HTTP {}", resp.status()));
    }

    let manifest: OtaUiManifest = resp
        .json()
        .await
        .map_err(|e| format!("Invalid OTA UI manifest: {}", e))?;
    Ok(Some(manifest))
}

pub async fn check_ota_ui_update(http: &Client) -> Result<Option<OtaUiUpdateInfo>, String> {
    let Some(manifest) = fetch_manifest(http).await? else {
        return Ok(None);
    };

    if manifest.backend_api_version != BACKEND_API_VERSION {
        return Ok(None);
    }

    let current = active_ui_version();
    if !is_newer_version(&current, &manifest.ui_version) {
        return Ok(None);
    }

    Ok(Some(OtaUiUpdateInfo {
        version: manifest.ui_version,
        notes: manifest.notes,
        backend_api_version: manifest.backend_api_version,
    }))
}

pub async fn install_ota_ui_update(http: &Client) -> Result<String, String> {
    let manifest = fetch_manifest(http)
        .await?
        .ok_or_else(|| "No OTA UI manifest published yet".to_string())?;

    if manifest.backend_api_version != BACKEND_API_VERSION {
        return Err(format!(
            "OTA UI requires backend API v{} (running v{}); use native binary update instead",
            manifest.backend_api_version, BACKEND_API_VERSION
        ));
    }

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sep = if manifest.bundle_url.contains('?') { "&" } else { "?" };
    let bundle_url = format!("{}{}t={}", manifest.bundle_url, sep, ts);
    let resp = http
        .get(&bundle_url)
        .header("User-Agent", "LiteForge")
        .header("Cache-Control", "no-cache")
        .send()
        .await
        .map_err(|e| format!("Failed to download OTA UI bundle: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("OTA UI bundle HTTP {}", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read OTA UI bundle: {}", e))?;

    // Verify SHA-256 integrity
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual_hex = format!("{:x}", hasher.finalize());
    if !actual_hex.eq_ignore_ascii_case(manifest.sha256.trim()) {
        return Err(format!(
            "OTA UI SHA-256 mismatch (expected {}, got {})",
            manifest.sha256, actual_hex
        ));
    }

    // Extract into staging directory and atomically swap
    let base = ota_dir();
    fs::create_dir_all(&base).map_err(|e| format!("Failed to create ota-ui dir: {}", e))?;
    let staging = base.join(format!("staging-{}", std::process::id()));
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging).map_err(|e| format!("Failed to create staging dir: {}", e))?;

    extract_bundle_zip(&bytes, &staging)?;

    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|e| format!("Failed to serialize manifest: {}", e))?;
    fs::write(staging.join("manifest.json"), manifest_json)
        .map_err(|e| format!("Failed to write manifest.json: {}", e))?;

    let cur = current_dir();
    if cur.exists() {
        let _ = fs::remove_dir_all(&cur);
    }
    fs::rename(&staging, &cur).map_err(|e| format!("Failed to activate OTA UI bundle: {}", e))?;

    Ok(manifest.ui_version)
}

fn extract_bundle_zip(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| format!("Invalid OTA UI zip: {}", e))?;

    let mut found_js = false;
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Failed to read zip entry: {}", e))?;
        let name = file.name().to_string();
        let file_name = Path::new(&name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");

        if file_name == "ui-bundle.js" || file_name == "ui-bundle.css" {
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)
                .map_err(|e| format!("Failed to extract {}: {}", file_name, e))?;
            fs::write(dest.join(file_name), buf)
                .map_err(|e| format!("Failed to write {}: {}", file_name, e))?;
            if file_name == "ui-bundle.js" {
                found_js = true;
            }
        }
    }

    if !found_js {
        return Err("OTA UI bundle zip is missing ui-bundle.js".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_ui_bundle_zip_cleanly() {
        let mut buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("ui-bundle.js", opts).unwrap();
            zip.write_all(b"console.log('ota');").unwrap();
            zip.start_file("ui-bundle.css", opts).unwrap();
            zip.write_all(b"body{color:#fff;}").unwrap();
            zip.finish().unwrap();
        }
        let dir = std::env::temp_dir().join(format!("lf-ota-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        extract_bundle_zip(&buf, &dir).unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("ui-bundle.js")).unwrap(),
            "console.log('ota');"
        );
        assert_eq!(
            fs::read_to_string(dir.join("ui-bundle.css")).unwrap(),
            "body{color:#fff;}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
