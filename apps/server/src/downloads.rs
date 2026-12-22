use axum::{
    extract::{Path as AxumPath, State},
    http::{header, StatusCode},
    response::{IntoResponse, Redirect, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::AppState;

const GITHUB_RELEASES_URL: &str =
    "https://api.github.com/repos/jruhland/liteforge/releases?per_page=10";
const DOWNLOADS_BASE_URL: &str = "https://downloads.lite-forge.app";
const FALLBACK_RELEASES_PAGE: &str = "https://lite-forge.app/downloads";
const CACHE_TTL: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadArtifact {
    pub platform: String,
    pub label: String,
    pub version: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub direct_url: String,
    pub download_url: String,
    pub published_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestDownloadsResponse {
    pub latest_version: String,
    pub published_at: String,
    pub release_url: String,
    pub windows: Option<DownloadArtifact>,
    pub windows_msi: Option<DownloadArtifact>,
    pub macos_arm64: Option<DownloadArtifact>,
    pub macos_x64: Option<DownloadArtifact>,
    pub linux_deb: Option<DownloadArtifact>,
    pub linux_app_image: Option<DownloadArtifact>,
    pub companion: Option<DownloadArtifact>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

struct DownloadsCache {
    value: Option<(LatestDownloadsResponse, Instant)>,
}

fn cache() -> &'static Mutex<DownloadsCache> {
    static CELL: OnceLock<Mutex<DownloadsCache>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(DownloadsCache { value: None }))
}

fn classify_asset(name: &str) -> Option<(&'static str, &'static str)> {
    let low = name.to_ascii_lowercase();
    if low.ends_with(".sig") || low.ends_with(".json") || low.ends_with(".tar.gz") {
        return None;
    }
    if low == "liteforgecompanion.zip" {
        return Some(("companion", "LiteForge Companion Addon Suite (.zip)"));
    }
    if low.ends_with("-setup.exe") || low.ends_with(".exe") {
        return Some(("windows", "Windows 64-bit Installer (.exe)"));
    }
    if low.ends_with(".msi") {
        return Some(("windows-msi", "Windows Installer (.msi)"));
    }
    if low.ends_with(".dmg") {
        if low.contains("aarch64") || low.contains("arm64") {
            return Some(("macos-arm64", "macOS Apple Silicon (.dmg)"));
        }
        return Some(("macos-x64", "macOS Intel (.dmg)"));
    }
    if low.ends_with(".deb") {
        return Some(("linux-deb", "Debian / Ubuntu (.deb)"));
    }
    if low.ends_with(".appimage") {
        return Some(("linux-appimage", "Linux Universal (.AppImage)"));
    }
    None
}

fn build_downloads_from_releases(releases: &[GhRelease]) -> LatestDownloadsResponse {
    let published: Vec<&GhRelease> = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .collect();

    let newest = published.first().copied();
    let mut out = LatestDownloadsResponse {
        latest_version: newest
            .map(|r| r.tag_name.trim_start_matches('v').to_string())
            .unwrap_or_default(),
        published_at: newest
            .and_then(|r| r.published_at.clone())
            .unwrap_or_default(),
        release_url: newest
            .map(|r| r.html_url.clone())
            .unwrap_or_else(|| FALLBACK_RELEASES_PAGE.to_string()),
        windows: None,
        windows_msi: None,
        macos_arm64: None,
        macos_x64: None,
        linux_deb: None,
        linux_app_image: None,
        companion: None,
    };

    for rel in published {
        let ver = rel.tag_name.trim_start_matches('v').to_string();
        let pub_at = rel.published_at.clone().unwrap_or_default();
        for asset in &rel.assets {
            let Some((platform, label)) = classify_asset(&asset.name) else {
                continue;
            };
            let artifact = DownloadArtifact {
                platform: platform.to_string(),
                label: label.to_string(),
                version: ver.clone(),
                file_name: asset.name.clone(),
                size_bytes: asset.size,
                direct_url: format!("{}/latest/{}", DOWNLOADS_BASE_URL, platform),
                download_url: format!("{}/v{}/{}", DOWNLOADS_BASE_URL, ver, asset.name),
                published_at: pub_at.clone(),
            };
            match platform {
                "windows" if out.windows.is_none() => out.windows = Some(artifact),
                "windows-msi" if out.windows_msi.is_none() => out.windows_msi = Some(artifact),
                "macos-arm64" if out.macos_arm64.is_none() => out.macos_arm64 = Some(artifact),
                "macos-x64" if out.macos_x64.is_none() => out.macos_x64 = Some(artifact),
                "linux-deb" if out.linux_deb.is_none() => out.linux_deb = Some(artifact),
                "linux-appimage" if out.linux_app_image.is_none() => {
                    out.linux_app_image = Some(artifact)
                }
                "companion" if out.companion.is_none() => out.companion = Some(artifact),
                _ => {}
            }
        }
    }

    out
}

async fn resolve_latest_downloads(http: &reqwest::Client) -> LatestDownloadsResponse {
    {
        let guard = cache().lock().unwrap();
        if let Some((ref cached, ts)) = guard.value {
            if ts.elapsed() < CACHE_TTL {
                return cached.clone();
            }
        }
    }

    let mut req = http
        .get(GITHUB_RELEASES_URL)
        .header("User-Agent", "LiteForge-Server/1.0")
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8));
    if let Ok(tok) = std::env::var("GITHUB_TOKEN") {
        let t = tok.trim();
        if !t.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", t));
        }
    }

    let fetched = match req.send().await {
        Ok(resp) if resp.status().is_success() => resp.json::<Vec<GhRelease>>().await.ok(),
        _ => None,
    };

    if let Some(releases) = fetched {
        let built = build_downloads_from_releases(&releases);
        let mut guard = cache().lock().unwrap();
        guard.value = Some((built.clone(), Instant::now()));
        return built;
    }

    // Fallback to stale cache if GitHub is momentarily unavailable
    let guard = cache().lock().unwrap();
    if let Some((ref cached, _)) = guard.value {
        return cached.clone();
    }

    LatestDownloadsResponse {
        latest_version: String::new(),
        published_at: String::new(),
        release_url: FALLBACK_RELEASES_PAGE.to_string(),
        windows: None,
        windows_msi: None,
        macos_arm64: None,
        macos_x64: None,
        linux_deb: None,
        linux_app_image: None,
        companion: Some(DownloadArtifact {
            platform: "companion".to_string(),
            label: "LiteForge Companion Addon Suite (.zip)".to_string(),
            version: String::new(),
            file_name: "LiteForgeCompanion.zip".to_string(),
            size_bytes: 0,
            direct_url: format!("{}/latest/companion", DOWNLOADS_BASE_URL),
            download_url: format!(
                "{}/latest/download/LiteForgeCompanion.zip",
                DOWNLOADS_BASE_URL
            ),
            published_at: String::new(),
        }),
    }
}

pub async fn get_latest_downloads(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let payload = resolve_latest_downloads(&state.http).await;
    (
        StatusCode::OK,
        [(
            header::CACHE_CONTROL,
            "public, max-age=180, stale-while-revalidate=600",
        )],
        Json(payload),
    )
}

pub async fn redirect_latest_download(
    State(state): State<Arc<AppState>>,
    AxumPath(platform): AxumPath<String>,
) -> Response {
    let data = resolve_latest_downloads(&state.http).await;
    let target = match platform.trim().to_ascii_lowercase().as_str() {
        "windows" | "win" | "exe" => data
            .windows
            .as_ref()
            .or(data.windows_msi.as_ref())
            .map(|a| a.download_url.as_str()),
        "windows-msi" | "msi" => data
            .windows_msi
            .as_ref()
            .or(data.windows.as_ref())
            .map(|a| a.download_url.as_str()),
        "macos-arm64" | "mac-arm64" | "macos" | "mac" => data
            .macos_arm64
            .as_ref()
            .or(data.macos_x64.as_ref())
            .map(|a| a.download_url.as_str()),
        "macos-x64" | "mac-intel" | "macos-intel" => data
            .macos_x64
            .as_ref()
            .or(data.macos_arm64.as_ref())
            .map(|a| a.download_url.as_str()),
        "linux-deb" | "deb" | "linux" => data
            .linux_deb
            .as_ref()
            .or(data.linux_app_image.as_ref())
            .map(|a| a.download_url.as_str()),
        "linux-appimage" | "appimage" => data
            .linux_app_image
            .as_ref()
            .or(data.linux_deb.as_ref())
            .map(|a| a.download_url.as_str()),
        "companion" | "addon" => data.companion.as_ref().map(|a| a.download_url.as_str()),
        _ => None,
    };

    let url = target.unwrap_or(&data.release_url);
    Redirect::temporary(url).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_release_assets_and_falls_back_across_releases() {
        let releases = vec![
            GhRelease {
                tag_name: "v0.107.0".into(),
                html_url: "https://github.com/jruhland/liteforge/releases/tag/v0.107.0".into(),
                draft: false,
                prerelease: false,
                published_at: Some("2026-12-22T22:00:00Z".into()),
                assets: vec![
                    GhAsset {
                        name: "LiteForge_0.107.0_x64-setup.exe".into(),
                        size: 12_000_000,
                        browser_download_url: "https://example.com/win.exe".into(),
                    },
                    GhAsset {
                        name: "LiteForge_0.107.0_x64-setup.exe.sig".into(),
                        size: 512,
                        browser_download_url: "https://example.com/win.exe.sig".into(),
                    },
                ],
            },
            GhRelease {
                tag_name: "v0.106.9".into(),
                html_url: "https://github.com/jruhland/liteforge/releases/tag/v0.106.9".into(),
                draft: false,
                prerelease: false,
                published_at: Some("2026-12-22T20:00:00Z".into()),
                assets: vec![
                    GhAsset {
                        name: "LiteForge_0.106.9_aarch64.dmg".into(),
                        size: 14_000_000,
                        browser_download_url: "https://example.com/mac-arm64.dmg".into(),
                    },
                    GhAsset {
                        name: "LiteForge_0.106.9_x64.dmg".into(),
                        size: 14_500_000,
                        browser_download_url: "https://example.com/mac-x64.dmg".into(),
                    },
                    GhAsset {
                        name: "LiteForge_0.106.9_amd64.deb".into(),
                        size: 11_000_000,
                        browser_download_url: "https://example.com/linux.deb".into(),
                    },
                    GhAsset {
                        name: "LiteForgeCompanion.zip".into(),
                        size: 180_000,
                        browser_download_url: "https://example.com/companion.zip".into(),
                    },
                ],
            },
        ];

        let out = build_downloads_from_releases(&releases);
        assert_eq!(out.latest_version, "0.107.0");
        assert_eq!(out.windows.as_ref().unwrap().version, "0.107.0");
        assert_eq!(
            out.windows.as_ref().unwrap().download_url,
            "https://downloads.lite-forge.app/v0.107.0/LiteForge_0.107.0_x64-setup.exe"
        );
        assert_eq!(out.macos_arm64.as_ref().unwrap().version, "0.106.9");
        assert_eq!(out.macos_x64.as_ref().unwrap().version, "0.106.9");
        assert_eq!(out.linux_deb.as_ref().unwrap().version, "0.106.9");
        assert_eq!(out.companion.as_ref().unwrap().file_name, "LiteForgeCompanion.zip");
    }
}
