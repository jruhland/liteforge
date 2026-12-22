use reqwest::Client;
use serde::{Deserialize, Serialize};

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/jruhland/liteforge/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableAppUpdate {
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub notes: String,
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

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = trimmed.split('-').next().unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn pick_platform_asset(assets: &[GhAsset]) -> Option<String> {
    let target_patterns: &[&str] = if cfg!(target_os = "windows") {
        &["-setup.exe", ".msi", ".exe"]
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            &["aarch64.dmg", ".dmg"]
        } else {
            &["x64.dmg", ".dmg"]
        }
    } else {
        // Linux: prefer .deb for APT systems, fallback to AppImage
        &[".deb", ".appimage"]
    };

    for pat in target_patterns {
        if let Some(a) = assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(pat))
        {
            return Some(a.browser_download_url.clone());
        }
    }
    None
}

pub async fn check_github_release(
    http: &Client,
    current_version: &str,
) -> Result<Option<AvailableAppUpdate>, String> {
    let resp = http
        .get(RELEASES_LATEST_URL)
        .header("User-Agent", format!("LiteForge/{}", current_version))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not check for app updates right now.".to_string())?;

    if !resp.status().is_success() {
        let code = resp.status().as_u16();
        if code == 403 || code == 429 {
            return Err(
                "GitHub rate limit reached. Please wait a minute and try again.".to_string(),
            );
        }
        return Err("Could not check for app updates right now.".to_string());
    }

    let release: GhRelease = resp
        .json()
        .await
        .map_err(|_| "Received an unexpected update response from GitHub.".to_string())?;

    let latest_clean = release
        .tag_name
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();

    if !is_newer_version(current_version, &latest_clean) {
        return Ok(None);
    }

    let download_url = match pick_platform_asset(&release.assets) {
        Some(url) => Some(url),
        // Never advertise an out-of-band update if no binary for this OS exists on the release yet
        // (e.g. while CI is still compiling Windows/macOS builds).
        None => return Ok(None),
    };

    Ok(Some(AvailableAppUpdate {
        current_version: current_version.to_string(),
        latest_version: latest_clean,
        release_url: release.html_url,
        download_url,
        notes: release.body.unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("0.1.0", "0.2.0"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.2.0", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }
}
