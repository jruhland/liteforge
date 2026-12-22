use crate::community::{effective_server_url, flavor_to_wire};
use crate::models::{ProviderKind, WowClient};
use crate::store::Store;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_WTF_BACKUPS: usize = 10;
const BACKUPS_META_FILE: &str = "backups_meta.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    pub machine_name: String,
    pub machine_os: String,
    pub machine_arch: String,
    pub machine_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredBackupMeta {
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    machine_name: String,
    #[serde(default)]
    machine_os: String,
    #[serde(default)]
    machine_arch: String,
    #[serde(default)]
    machine_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cloud_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub label: String,
    pub flavor_dir: String,
    pub created_at: u64,
    pub size_bytes: u64,
    pub path: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub machine_name: String,
    #[serde(default)]
    pub machine_os: String,
    #[serde(default)]
    pub machine_arch: String,
    #[serde(default)]
    pub machine_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudWtfBackupSummary {
    pub id: String,
    pub flavor: String,
    pub flavor_dir: String,
    pub client_name: String,
    pub label: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub machine_name: String,
    pub machine_os: String,
    pub machine_arch: String,
    pub machine_id: String,
    pub app_version: String,
    pub original_ts: i64,
    pub uploaded_at: i64,
    #[serde(default)]
    pub deduplicated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudWtfBackupListResponse {
    pub backups: Vec<CloudWtfBackupSummary>,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub max_backups_per_flavor: usize,
    #[serde(default)]
    pub max_bytes_per_backup: usize,
}

static MACHINE_INFO_CACHE: OnceLock<MachineInfo> = OnceLock::new();

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn friendly_os_name() -> String {
    match std::env::consts::OS {
        "macos" => "macOS".to_string(),
        "windows" => "Windows".to_string(),
        "linux" => "Linux".to_string(),
        other => other.to_string(),
    }
}

fn probe_computer_name() -> String {
    #[cfg(target_os = "macos")]
    {
        for key in ["ComputerName", "LocalHostName"] {
            if let Ok(out) = std::process::Command::new("scutil")
                .args(["--get", key])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
        }
    }

    for var in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }

    if let Ok(raw) = fs::read_to_string("/etc/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    if let Ok(out) = std::process::Command::new("hostname").output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }

    "Desktop".to_string()
}

pub fn detect_machine_info() -> MachineInfo {
    MACHINE_INFO_CACHE
        .get_or_init(|| {
            let raw_name = probe_computer_name();
            let stripped = raw_name
                .trim()
                .strip_suffix(".local")
                .unwrap_or(raw_name.trim());
            let clean_name: String = stripped
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect();
            let machine_name = if clean_name.is_empty() {
                "Desktop".to_string()
            } else {
                clean_name
            };
            let machine_os = friendly_os_name();
            let machine_arch = std::env::consts::ARCH.to_string();
            let cfg_seed = dirs::config_dir()
                .or_else(dirs::data_local_dir)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let id_hash = sha256_hex(
                format!(
                    "{}:{}:{}:{}",
                    machine_name.to_lowercase(),
                    machine_os,
                    machine_arch,
                    cfg_seed
                )
                .as_bytes(),
            );
            let machine_id = id_hash.chars().take(12).collect();

            MachineInfo {
                machine_name,
                machine_os,
                machine_arch,
                machine_id,
            }
        })
        .clone()
}

fn data_root() -> Result<PathBuf, String> {
    let base = dirs::config_dir()
        .or_else(dirs::data_local_dir)
        .ok_or_else(|| "Could not locate OS config directory".to_string())?
        .join("liteforge");
    fs::create_dir_all(&base).map_err(|e| format!("Failed creating data dir: {}", e))?;
    Ok(base)
}

fn wtf_backups_dir() -> Result<PathBuf, String> {
    let dir = data_root()?.join("backups");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating backups dir: {}", e))?;
    Ok(dir)
}

fn rollback_dir() -> Result<PathBuf, String> {
    let dir = data_root()?.join("rollback");
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating rollback dir: {}", e))?;
    Ok(dir)
}

fn load_backups_meta(backups_dir: &Path) -> HashMap<String, StoredBackupMeta> {
    let p = backups_dir.join(BACKUPS_META_FILE);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_backups_meta(backups_dir: &Path, map: &HashMap<String, StoredBackupMeta>) {
    let p = backups_dir.join(BACKUPS_META_FILE);
    if let Ok(json) = serde_json::to_string_pretty(map) {
        let _ = fs::write(p, json);
    }
}

fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Failed opening {:?}: {}", path, e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Failed reading {:?}: {}", path, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    Ok(out)
}

fn sanitize_slug(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn client_key_hash(addons_path: &str) -> u64 {
    // Simple deterministic FNV-1a 64-bit hash for rollback filenames
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in addons_path.to_ascii_lowercase().bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn rollback_zip_path(
    addons_path: &str,
    provider: ProviderKind,
    external_id: &str,
) -> Result<PathBuf, String> {
    let key = format!(
        "{:016x}_{:?}_{}.zip",
        client_key_hash(addons_path),
        provider,
        sanitize_slug(external_id)
    );
    Ok(rollback_dir()?.join(key))
}

pub fn has_rollback_snapshot(
    addons_path: &str,
    provider: ProviderKind,
    external_id: &str,
) -> bool {
    rollback_zip_path(addons_path, provider, external_id)
        .map(|p| p.is_file())
        .unwrap_or(false)
}

/// Snapshot an addon's existing folders in `AddOns/` into a rollback ZIP before updating.
pub fn save_rollback_snapshot(
    addons_dir: &Path,
    provider: ProviderKind,
    external_id: &str,
    folders: &[String],
) -> Result<(), String> {
    let existing: Vec<&String> = folders
        .iter()
        .filter(|f| addons_dir.join(f).is_dir())
        .collect();
    if existing.is_empty() {
        return Ok(());
    }

    let dest = rollback_zip_path(&addons_dir.to_string_lossy(), provider, external_id)?;
    let file = File::create(&dest).map_err(|e| format!("Failed creating rollback zip: {}", e))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for folder in existing {
        let root = addons_dir.join(folder);
        for entry in WalkDir::new(&root).into_iter().flatten() {
            let path = entry.path();
            let rel = path
                .strip_prefix(addons_dir)
                .map_err(|e| format!("Path strip failed: {}", e))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                let _ = zip.add_directory(format!("{}/", rel_str), opts);
            } else if path.is_file() {
                zip.start_file(&rel_str, opts)
                    .map_err(|e| format!("Rollback zip start_file failed: {}", e))?;
                let mut f = File::open(path)
                    .map_err(|e| format!("Rollback zip read failed: {}", e))?;
                io::copy(&mut f, &mut zip)
                    .map_err(|e| format!("Rollback zip write failed: {}", e))?;
            }
        }
    }

    zip.finish()
        .map_err(|e| format!("Rollback zip finish failed: {}", e))?;
    Ok(())
}

pub fn read_rollback_snapshot(
    addons_path: &str,
    provider: ProviderKind,
    external_id: &str,
) -> Result<Vec<u8>, String> {
    let path = rollback_zip_path(addons_path, provider, external_id)?;
    if !path.is_file() {
        return Err("No rollback snapshot available for this addon".to_string());
    }
    let mut f = File::open(&path).map_err(|e| format!("Failed opening rollback zip: {}", e))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading rollback zip: {}", e))?;
    Ok(buf)
}

/// Create a timestamped ZIP backup of `{client.path}/WTF` tagged with this computer's info.
pub fn create_wtf_backup(client: &WowClient, label: Option<String>) -> Result<BackupInfo, String> {
    let backups_dir = wtf_backups_dir()?;
    create_wtf_backup_in_dir(&backups_dir, client, label, &detect_machine_info())
}

fn create_wtf_backup_in_dir(
    backups_dir: &Path,
    client: &WowClient,
    label: Option<String>,
    machine: &MachineInfo,
) -> Result<BackupInfo, String> {
    let wtf_dir = Path::new(&client.path).join("WTF");
    if !wtf_dir.is_dir() {
        return Err(
            "No WTF settings folder found yet — log into World of Warcraft once first.".to_string(),
        );
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let flavor_slug = sanitize_slug(&client.flavor_dir);
    let label_clean = label
        .map(|l| sanitize_slug(l.trim()))
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "snapshot".to_string());
    let id = format!("{}__{}__{}.zip", flavor_slug, now, label_clean);
    fs::create_dir_all(backups_dir)
        .map_err(|e| format!("Failed creating backups dir: {}", e))?;
    let dest = backups_dir.join(&id);

    let file = File::create(&dest).map_err(|e| format!("Failed creating WTF backup: {}", e))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for entry in WalkDir::new(&wtf_dir).into_iter().flatten() {
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(&wtf_dir) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            let _ = zip.add_directory(format!("{}/", rel_str), opts);
        } else if path.is_file() {
            zip.start_file(&rel_str, opts)
                .map_err(|e| format!("Failed adding {:?} to backup: {}", rel, e))?;
            let mut f = File::open(path)
                .map_err(|e| format!("Failed reading {:?}: {}", path, e))?;
            io::copy(&mut f, &mut zip)
                .map_err(|e| format!("Failed writing {:?} to backup: {}", rel, e))?;
        }
    }

    let mut finished = zip
        .finish()
        .map_err(|e| format!("Failed finalizing WTF backup: {}", e))?;
    let _ = finished.flush();
    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let sha256 = compute_file_sha256(&dest).unwrap_or_default();

    let mut meta_map = load_backups_meta(backups_dir);
    meta_map.insert(
        id.clone(),
        StoredBackupMeta {
            sha256: sha256.clone(),
            machine_name: machine.machine_name.clone(),
            machine_os: machine.machine_os.clone(),
            machine_arch: machine.machine_arch.clone(),
            machine_id: machine.machine_id.clone(),
            cloud_id: None,
        },
    );

    // Prune older snapshots for this flavor beyond MAX_WTF_BACKUPS
    prune_old_backups(backups_dir, &flavor_slug, &mut meta_map);
    save_backups_meta(backups_dir, &meta_map);

    Ok(BackupInfo {
        id,
        label: label_clean,
        flavor_dir: client.flavor_dir.clone(),
        created_at: now,
        size_bytes,
        path: dest.to_string_lossy().to_string(),
        sha256,
        machine_name: machine.machine_name.clone(),
        machine_os: machine.machine_os.clone(),
        machine_arch: machine.machine_arch.clone(),
        machine_id: machine.machine_id.clone(),
        cloud_id: None,
    })
}

fn prune_old_backups(
    backups_dir: &Path,
    flavor_slug: &str,
    meta_map: &mut HashMap<String, StoredBackupMeta>,
) {
    let prefix = format!("{}__", flavor_slug);
    let mut matches: Vec<(u64, String, PathBuf)> = fs::read_dir(backups_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with(&prefix) || !name.ends_with(".zip") {
                return None;
            }
            let ts = name
                .split("__")
                .nth(1)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            Some((ts, name, e.path()))
        })
        .collect();

    matches.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_name, old_path) in matches.into_iter().skip(MAX_WTF_BACKUPS) {
        let _ = fs::remove_file(old_path);
        meta_map.remove(&old_name);
    }
}

pub fn list_wtf_backups(client: &WowClient) -> Vec<BackupInfo> {
    let Ok(dir) = wtf_backups_dir() else {
        return Vec::new();
    };
    list_wtf_backups_in_dir(&dir, client)
}

fn list_wtf_backups_in_dir(dir: &Path, client: &WowClient) -> Vec<BackupInfo> {
    let prefix = format!("{}__", sanitize_slug(&client.flavor_dir));
    let mut out = Vec::new();
    let machine = detect_machine_info();
    let mut meta_map = load_backups_meta(dir);
    let mut meta_dirty = false;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(&prefix) || !name.ends_with(".zip") {
                continue;
            }
            let stem = name.trim_end_matches(".zip");
            let mut parts = stem.splitn(3, "__");
            let _flavor = parts.next();
            let created_at = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let label = parts.next().unwrap_or("snapshot").to_string();
            let path = entry.path();
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);

            let meta = match meta_map.get(&name).cloned() {
                Some(mut existing) => {
                    if existing.sha256.is_empty() {
                        existing.sha256 = compute_file_sha256(&path).unwrap_or_default();
                        meta_map.insert(name.clone(), existing.clone());
                        meta_dirty = true;
                    }
                    existing
                }
                None => {
                    let backfill = StoredBackupMeta {
                        sha256: compute_file_sha256(&path).unwrap_or_default(),
                        machine_name: machine.machine_name.clone(),
                        machine_os: machine.machine_os.clone(),
                        machine_arch: machine.machine_arch.clone(),
                        machine_id: machine.machine_id.clone(),
                        cloud_id: None,
                    };
                    meta_map.insert(name.clone(), backfill.clone());
                    meta_dirty = true;
                    backfill
                }
            };

            out.push(BackupInfo {
                id: name,
                label,
                flavor_dir: client.flavor_dir.clone(),
                created_at,
                size_bytes,
                path: path.to_string_lossy().to_string(),
                sha256: meta.sha256,
                machine_name: if meta.machine_name.is_empty() {
                    machine.machine_name.clone()
                } else {
                    meta.machine_name
                },
                machine_os: if meta.machine_os.is_empty() {
                    machine.machine_os.clone()
                } else {
                    meta.machine_os
                },
                machine_arch: if meta.machine_arch.is_empty() {
                    machine.machine_arch.clone()
                } else {
                    meta.machine_arch
                },
                machine_id: if meta.machine_id.is_empty() {
                    machine.machine_id.clone()
                } else {
                    meta.machine_id
                },
                cloud_id: meta.cloud_id,
            });
        }
    }

    if meta_dirty {
        save_backups_meta(dir, &meta_map);
    }

    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

/// Safely restore a WTF backup archive into `{client.path}/WTF` using staging + rollback.
pub fn restore_wtf_backup(client: &WowClient, backup_id: &str) -> Result<(), String> {
    let backups_dir = wtf_backups_dir()?;
    restore_wtf_backup_from_dir(&backups_dir, client, backup_id)
}

fn restore_wtf_backup_from_dir(
    backups_dir: &Path,
    client: &WowClient,
    backup_id: &str,
) -> Result<(), String> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err("Invalid backup ID".to_string());
    }
    let backup_path = backups_dir.join(backup_id);
    if !backup_path.is_file() {
        return Err("Backup file not found".to_string());
    }

    let file = File::open(&backup_path).map_err(|e| format!("Failed opening backup: {}", e))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Corrupt backup archive: {}", e))?;

    let client_root = Path::new(&client.path);
    let wtf_dir = client_root.join("WTF");
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage_dir = client_root.join(format!(".liteforge-wtf-stage-{}", stamp));
    let prev_dir = client_root.join(format!(".liteforge-wtf-prev-{}", stamp));

    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating WTF staging dir: {}", e))?;

    let stage_res: Result<(), String> = (|| {
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Failed reading backup entry: {}", e))?;
            let Some(enclosed) = entry.enclosed_name() else {
                return Err("Unsafe path in backup archive".to_string());
            };
            let dest = stage_dir.join(enclosed);
            if entry.is_dir() {
                fs::create_dir_all(&dest)
                    .map_err(|e| format!("Failed creating dir {:?}: {}", dest, e))?;
            } else {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed creating parent {:?}: {}", parent, e))?;
                }
                let mut out = File::create(&dest)
                    .map_err(|e| format!("Failed writing {:?}: {}", dest, e))?;
                io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Failed extracting {:?}: {}", dest, e))?;
            }
        }
        Ok(())
    })();

    if let Err(e) = stage_res {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    let had_existing = wtf_dir.exists();
    if had_existing {
        if let Err(_) = fs::rename(&wtf_dir, &prev_dir) {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(
                "Could not replace your WTF folder — close World of Warcraft and try again."
                    .to_string(),
            );
        }
    }

    if let Err(e) = fs::rename(&stage_dir, &wtf_dir) {
        if had_existing {
            let _ = fs::rename(&prev_dir, &wtf_dir);
        }
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Failed swapping restored WTF: {}", e));
    }

    if had_existing {
        let _ = fs::remove_dir_all(&prev_dir);
    }
    Ok(())
}

pub fn delete_wtf_backup(backup_id: &str) -> Result<(), String> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err("Invalid backup ID".to_string());
    }
    let dir = wtf_backups_dir()?;
    let path = dir.join(backup_id);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Failed deleting backup: {}", e))?;
    }
    let mut meta_map = load_backups_meta(&dir);
    if meta_map.remove(backup_id).is_some() {
        save_backups_meta(&dir, &meta_map);
    }
    Ok(())
}

// ============================================================================
// Private Cloud WTF Backup Sync (Tied to Battle.net Login + Computer Info)
// ============================================================================

fn require_bnet_token(store: &Store) -> Result<String, String> {
    store
        .load_config()
        .auth_session
        .map(|s| s.token.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            "Sign in with Battle.net first to store or restore Cloud WTF Backups.".to_string()
        })
}

pub async fn list_cloud_wtf_backups(
    http: &Client,
    store: &Store,
    flavor: Option<&str>,
) -> Result<CloudWtfBackupListResponse, String> {
    let token = require_bnet_token(store)?;
    let mut url = url::Url::parse(&format!(
        "{}/api/v1/wtf-backups",
        effective_server_url(store)
    ))
    .map_err(|e| format!("Invalid server URL: {}", e))?;
    if let Some(fl) = flavor.map(str::trim).filter(|s| !s.is_empty()) {
        url.query_pairs_mut().append_pair("flavor", fl);
    }

    let resp = http
        .get(url)
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge Cloud Backups: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!(
            "Cloud WTF Backups returned HTTP {}",
            status.as_u16()
        ));
    }

    let parsed = resp
        .json::<CloudWtfBackupListResponse>()
        .await
        .map_err(|e| format!("Invalid Cloud WTF Backups response: {}", e))?;

    // Reconcile matching SHA-256 hashes against local backups_meta.json so UI badges stay accurate
    let is_full_list = flavor.map(str::trim).filter(|s| !s.is_empty()).is_none();
    if let Ok(dir) = wtf_backups_dir() {
        reconcile_cloud_ids_in_dir(&dir, &parsed.backups, is_full_list);
    }

    Ok(parsed)
}

fn reconcile_cloud_ids_in_dir(
    dir: &Path,
    cloud_backups: &[CloudWtfBackupSummary],
    is_full_list: bool,
) {
    let mut meta_map = load_backups_meta(dir);
    if meta_map.is_empty() {
        return;
    }
    let sha_to_cloud_id: HashMap<&str, &str> = cloud_backups
        .iter()
        .filter(|b| !b.sha256.is_empty())
        .map(|b| (b.sha256.as_str(), b.id.as_str()))
        .collect();

    let mut changed = false;
    for entry in meta_map.values_mut() {
        if entry.sha256.is_empty() {
            continue;
        }
        let matched = sha_to_cloud_id
            .get(entry.sha256.as_str())
            .map(|s| (*s).to_string());
        if (matched.is_some() || is_full_list) && entry.cloud_id != matched {
            entry.cloud_id = matched;
            changed = true;
        }
    }
    if changed {
        save_backups_meta(dir, &meta_map);
    }
}

pub async fn upload_wtf_backup_to_cloud(
    http: &Client,
    store: &Store,
    client: &WowClient,
    backup_id: &str,
) -> Result<CloudWtfBackupSummary, String> {
    let dir = wtf_backups_dir()?;
    upload_wtf_backup_from_dir(http, store, &dir, client, backup_id).await
}

async fn upload_wtf_backup_from_dir(
    http: &Client,
    store: &Store,
    backups_dir: &Path,
    client: &WowClient,
    backup_id: &str,
) -> Result<CloudWtfBackupSummary, String> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err("Invalid backup ID".to_string());
    }
    let token = require_bnet_token(store)?;
    let path = backups_dir.join(backup_id);
    if !path.is_file() {
        return Err("Local WTF backup archive not found.".to_string());
    }

    let zip_bytes =
        fs::read(&path).map_err(|e| format!("Failed reading local WTF backup: {}", e))?;

    let stem = backup_id.trim_end_matches(".zip");
    let mut parts = stem.splitn(3, "__");
    let _flavor_slug = parts.next();
    let created_at = parts.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let label = parts.next().unwrap_or("snapshot").to_string();

    let machine = detect_machine_info();
    let meta_map = load_backups_meta(backups_dir);
    let meta = meta_map.get(backup_id);

    let m_name = meta
        .map(|m| m.machine_name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&machine.machine_name);
    let m_os = meta
        .map(|m| m.machine_os.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&machine.machine_os);
    let m_arch = meta
        .map(|m| m.machine_arch.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&machine.machine_arch);
    let m_id = meta
        .map(|m| m.machine_id.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&machine.machine_id);

    let mut url = url::Url::parse(&format!(
        "{}/api/v1/wtf-backups/upload",
        effective_server_url(store)
    ))
    .map_err(|e| format!("Invalid server URL: {}", e))?;
    {
        let mut qp = url.query_pairs_mut();
        qp.append_pair("flavor", flavor_to_wire(client.flavor));
        qp.append_pair("flavorDir", &client.flavor_dir);
        qp.append_pair("clientName", &client.name);
        qp.append_pair("label", &label);
        if created_at > 0 {
            qp.append_pair("originalTs", &created_at.to_string());
        }
        qp.append_pair("machineName", m_name);
        qp.append_pair("machineOs", m_os);
        qp.append_pair("machineArch", m_arch);
        qp.append_pair("machineId", m_id);
        qp.append_pair("appVersion", env!("CARGO_PKG_VERSION"));
    }

    let resp = http
        .post(url)
        .bearer_auth(&token)
        .header("Content-Type", "application/zip")
        .body(zip_bytes)
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .map_err(|e| format!("Failed uploading WTF backup to LiteForge Cloud: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!(
            "Cloud WTF Backup upload failed (HTTP {})",
            status.as_u16()
        ));
    }

    let summary = resp
        .json::<CloudWtfBackupSummary>()
        .await
        .map_err(|e| format!("Invalid Cloud WTF Backup upload response: {}", e))?;

    let mut updated_map = load_backups_meta(backups_dir);
    let entry = updated_map.entry(backup_id.to_string()).or_default();
    if entry.sha256.is_empty() {
        entry.sha256 = summary.sha256.clone();
    }
    if entry.machine_name.is_empty() {
        entry.machine_name = summary.machine_name.clone();
        entry.machine_os = summary.machine_os.clone();
        entry.machine_arch = summary.machine_arch.clone();
        entry.machine_id = summary.machine_id.clone();
    }
    entry.cloud_id = Some(summary.id.clone());
    save_backups_meta(backups_dir, &updated_map);

    Ok(summary)
}

pub async fn download_and_restore_cloud_wtf_backup(
    http: &Client,
    store: &Store,
    client: &WowClient,
    cloud_backup: &CloudWtfBackupSummary,
    restore_now: bool,
) -> Result<BackupInfo, String> {
    let dir = wtf_backups_dir()?;
    download_and_restore_cloud_wtf_backup_in_dir(
        http,
        store,
        &dir,
        client,
        cloud_backup,
        restore_now,
    )
    .await
}

async fn download_and_restore_cloud_wtf_backup_in_dir(
    http: &Client,
    store: &Store,
    backups_dir: &Path,
    client: &WowClient,
    cloud_backup: &CloudWtfBackupSummary,
    restore_now: bool,
) -> Result<BackupInfo, String> {
    let token = require_bnet_token(store)?;
    let url = format!(
        "{}/api/v1/wtf-backups/{}/download",
        effective_server_url(store),
        url::form_urlencoded::byte_serialize(cloud_backup.id.trim().as_bytes()).collect::<String>()
    );

    let resp = http
        .get(&url)
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(90))
        .send()
        .await
        .map_err(|e| format!("Failed downloading Cloud WTF backup: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!(
            "Cloud WTF backup download failed (HTTP {})",
            status.as_u16()
        ));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Interrupted downloading Cloud WTF backup: {}", e))?;
    if bytes.len() < 22 || (!bytes.starts_with(b"PK\x03\x04") && !bytes.starts_with(b"PK\x05\x06"))
    {
        return Err("Downloaded Cloud WTF archive is not a valid ZIP file.".to_string());
    }

    let actual_sha = sha256_hex(&bytes);
    if !cloud_backup.sha256.trim().is_empty()
        && !actual_sha.eq_ignore_ascii_case(cloud_backup.sha256.trim())
    {
        return Err(
            "Cloud WTF backup checksum mismatch — aborting to protect your local WTF settings."
                .to_string(),
        );
    }

    fs::create_dir_all(backups_dir)
        .map_err(|e| format!("Failed creating local backups dir: {}", e))?;
    let flavor_slug = sanitize_slug(&client.flavor_dir);
    let ts = if cloud_backup.original_ts > 0 {
        cloud_backup.original_ts as u64
    } else {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    };
    let clean_label = {
        let s = sanitize_slug(cloud_backup.label.trim());
        if s.is_empty() {
            "cloud_snapshot".to_string()
        } else {
            s
        }
    };
    let local_id = format!("{}__{}__{}.zip", flavor_slug, ts, clean_label);
    let dest = backups_dir.join(&local_id);
    fs::write(&dest, &bytes)
        .map_err(|e| format!("Failed saving downloaded WTF backup: {}", e))?;

    // Preserve the original computer metadata where the backup was created!
    let mut meta_map = load_backups_meta(backups_dir);
    meta_map.insert(
        local_id.clone(),
        StoredBackupMeta {
            sha256: actual_sha.clone(),
            machine_name: cloud_backup.machine_name.clone(),
            machine_os: cloud_backup.machine_os.clone(),
            machine_arch: cloud_backup.machine_arch.clone(),
            machine_id: cloud_backup.machine_id.clone(),
            cloud_id: Some(cloud_backup.id.clone()),
        },
    );
    save_backups_meta(backups_dir, &meta_map);

    if restore_now {
        restore_wtf_backup_from_dir(backups_dir, client, &local_id)?;
    }

    Ok(BackupInfo {
        id: local_id,
        label: clean_label,
        flavor_dir: client.flavor_dir.clone(),
        created_at: ts,
        size_bytes: bytes.len() as u64,
        path: dest.to_string_lossy().to_string(),
        sha256: actual_sha,
        machine_name: cloud_backup.machine_name.clone(),
        machine_os: cloud_backup.machine_os.clone(),
        machine_arch: cloud_backup.machine_arch.clone(),
        machine_id: cloud_backup.machine_id.clone(),
        cloud_id: Some(cloud_backup.id.clone()),
    })
}

pub async fn delete_cloud_wtf_backup(
    http: &Client,
    store: &Store,
    cloud_backup_id: &str,
) -> Result<(), String> {
    let token = require_bnet_token(store)?;
    let url = format!(
        "{}/api/v1/wtf-backups/{}",
        effective_server_url(store),
        url::form_urlencoded::byte_serialize(cloud_backup_id.trim().as_bytes()).collect::<String>()
    );
    let resp = http
        .delete(&url)
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed reaching LiteForge Cloud Backups: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        if let Ok(v) = resp.json::<serde_json::Value>().await {
            if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
                return Err(err.to_string());
            }
        }
        return Err(format!(
            "Failed deleting Cloud WTF backup (HTTP {})",
            status.as_u16()
        ));
    }

    if let Ok(dir) = wtf_backups_dir() {
        let mut meta_map = load_backups_meta(&dir);
        let mut changed = false;
        for entry in meta_map.values_mut() {
            if entry.cloud_id.as_deref() == Some(cloud_backup_id.trim()) {
                entry.cloud_id = None;
                changed = true;
            }
        }
        if changed {
            save_backups_meta(&dir, &meta_map);
        }
    }

    Ok(())
}

/// 5 MiB threshold where large SavedVariables Lua files begin noticeably slowing WoW load times.
const BLOAT_THRESHOLD_BYTES: u64 = 5 * 1024 * 1024;

pub fn scan_saved_variables(client: &WowClient) -> Vec<crate::models::SavedVarItem> {
    let account_root = Path::new(&client.path).join("WTF").join("Account");
    if !account_root.is_dir() {
        return Vec::new();
    }

    let mut out = Vec::new();
    for entry in WalkDir::new(&account_root).max_depth(5).into_iter().flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let parent_name = path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if !parent_name.eq_ignore_ascii_case("SavedVariables") {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let lower = file_name.to_ascii_lowercase();
        if !lower.ends_with(".lua") && !lower.ends_with(".lua.bak") {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let addon_name = file_name
            .trim_end_matches(".bak")
            .trim_end_matches(".BAK")
            .trim_end_matches(".lua")
            .trim_end_matches(".LUA")
            .to_string();

        // Build readable scope: "Account (MYACCT)" or "Realm / Character"
        let rel = path.strip_prefix(&account_root).unwrap_or(path);
        let comps: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        let scope = if comps.len() >= 5 {
            // <Account>/<Realm>/<Character>/SavedVariables/<file>
            format!("{} / {}", comps[1], comps[2])
        } else if !comps.is_empty() {
            format!("Account ({})", comps[0])
        } else {
            "Account".to_string()
        };

        out.push(crate::models::SavedVarItem {
            addon_name,
            file_name,
            path: path.to_string_lossy().to_string(),
            scope,
            size_bytes,
            is_bloated: size_bytes >= BLOAT_THRESHOLD_BYTES,
        });
    }

    out.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.addon_name.to_lowercase().cmp(&b.addon_name.to_lowercase()))
    });
    out
}

pub fn reset_saved_variable(
    client: &WowClient,
    file_path: &str,
    backup_first: bool,
) -> Result<(), String> {
    let wtf_dir = Path::new(&client.path)
        .join("WTF")
        .canonicalize()
        .map_err(|_| "WTF folder does not exist for this client".to_string())?;
    let target = Path::new(file_path)
        .canonicalize()
        .map_err(|_| "SavedVariables file not found".to_string())?;

    if !target.starts_with(&wtf_dir) || !target.is_file() {
        return Err("Refusing to remove file outside this client's WTF directory".to_string());
    }
    let lower = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !lower.ends_with(".lua") && !lower.ends_with(".lua.bak") {
        return Err("Only .lua / .lua.bak SavedVariables files can be reset".to_string());
    }

    if backup_first {
        let _ = create_wtf_backup(client, Some("pre-sv-reset".to_string()));
    }

    fs::remove_file(&target).map_err(|_| {
        "Could not reset that SavedVariables file — close World of Warcraft first.".to_string()
    })?;

    // Also remove paired .lua.bak if user reset the primary .lua file
    if lower.ends_with(".lua") {
        let bak = PathBuf::from(format!("{}.bak", target.to_string_lossy()));
        if bak.is_file() {
            let _ = fs::remove_file(bak);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LiteForgeAuthSession, LiteForgeAuthUser, WowFlavor};
    use std::sync::{Arc, Mutex};
    use tempfile::tempdir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn scans_and_resets_saved_variables_safely() {
        let tmp = tempdir().unwrap();
        let client_root = tmp.path().join("_retail_");
        let acct_sv = client_root.join("WTF/Account/12345#1/SavedVariables");
        let char_sv = client_root.join("WTF/Account/12345#1/Area 52/Thrall/SavedVariables");
        fs::create_dir_all(&acct_sv).unwrap();
        fs::create_dir_all(&char_sv).unwrap();
        fs::write(acct_sv.join("TradeSkillMaster.lua"), vec![b'x'; 2048]).unwrap();
        fs::write(char_sv.join("Details.lua"), vec![b'y'; 512]).unwrap();

        let client = WowClient {
            id: "sv-test".to_string(),
            name: "Retail".to_string(),
            flavor: WowFlavor::Retail,
            flavor_dir: "_retail_sv_test_".to_string(),
            path: client_root.to_string_lossy().to_string(),
            addons_path: client_root.join("Interface/AddOns").to_string_lossy().to_string(),
            manual: true,
        };

        let found = scan_saved_variables(&client);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].addon_name, "TradeSkillMaster");
        assert_eq!(found[0].size_bytes, 2048);
        assert_eq!(found[1].scope, "Area 52 / Thrall");

        reset_saved_variable(&client, &found[0].path, false).unwrap();
        assert!(!acct_sv.join("TradeSkillMaster.lua").exists());
    }

    #[test]
    fn wtf_backup_and_restore_roundtrip() {
        let tmp = tempdir().unwrap();
        let backups_dir = tmp.path().join("backups");
        let client_root = tmp.path().join("_retail_");
        let wtf_dir = client_root.join("WTF/Account/TEST/SavedVariables");
        fs::create_dir_all(&wtf_dir).unwrap();
        fs::write(wtf_dir.join("Details.lua"), "DetailsDB = { v = 1 }").unwrap();

        let client = WowClient {
            id: "test".to_string(),
            name: "Retail".to_string(),
            flavor: WowFlavor::Retail,
            flavor_dir: "_retail_test_roundtrip_".to_string(),
            path: client_root.to_string_lossy().to_string(),
            addons_path: client_root.join("Interface/AddOns").to_string_lossy().to_string(),
            manual: true,
        };

        let machine = detect_machine_info();
        assert!(!machine.machine_name.is_empty());
        assert!(!machine.machine_os.is_empty());
        assert_eq!(machine.machine_id.len(), 12);

        let info =
            create_wtf_backup_in_dir(&backups_dir, &client, Some("pre-patch".to_string()), &machine)
                .unwrap();
        assert!(info.size_bytes > 0);
        assert_eq!(info.sha256.len(), 64);
        assert_eq!(info.machine_name, machine.machine_name);

        // Mutate WTF and verify restore brings back original SavedVariables
        fs::write(wtf_dir.join("Details.lua"), "DetailsDB = { v = 999 }").unwrap();
        restore_wtf_backup_from_dir(&backups_dir, &client, &info.id).unwrap();

        let restored = fs::read_to_string(wtf_dir.join("Details.lua")).unwrap();
        assert_eq!(restored, "DetailsDB = { v = 1 }");
    }

    #[tokio::test]
    async fn cloud_wtf_upload_and_cross_machine_restore_preserve_original_computer_info() {
        let tmp = tempdir().unwrap();

        // PC 1 ("Gaming-Rig", Windows) creates a WTF snapshot and uploads it to Cloud
        let pc1_backups = tmp.path().join("pc1_backups");
        let pc1_wow = tmp.path().join("pc1_forever");
        let pc1_wtf = pc1_wow.join("WTF/Account/HERO/SavedVariables");
        fs::create_dir_all(&pc1_wtf).unwrap();
        fs::write(pc1_wtf.join("ElvUI.lua"), "ElvDB = { profile = 'MainTank' }").unwrap();

        let pc1_client = WowClient {
            id: "pc1-forever".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: pc1_wow.to_string_lossy().to_string(),
            addons_path: pc1_wow.join("Interface/AddOns").to_string_lossy().to_string(),
            manual: true,
        };
        let pc1_machine = MachineInfo {
            machine_name: "Gaming-Rig".to_string(),
            machine_os: "Windows".to_string(),
            machine_arch: "x86_64".to_string(),
            machine_id: "win_rig_0001".to_string(),
        };
        let local_snap = create_wtf_backup_in_dir(
            &pc1_backups,
            &pc1_client,
            Some("raid-ui".to_string()),
            &pc1_machine,
        )
        .unwrap();

        // Mock Cloud Server holding the uploaded bytes & query params
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let stored_zip: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_query: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let zip_clone = stored_zip.clone();
        let q_clone = captured_query.clone();
        let expected_sha = local_snap.sha256.clone();

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let mut expected_len: Option<usize> = None;
                let mut header_end: Option<usize> = None;
                loop {
                    let Ok(n) = stream.read(&mut buf).await else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let hdr = String::from_utf8_lossy(&raw[..pos]);
                            for line in hdr.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        expected_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    let target_len = expected_len.unwrap_or(0);
                    if let Some(he) = header_end {
                        if raw.len() >= he + target_len {
                            break;
                        }
                    }
                }
                let he = header_end.unwrap_or(raw.len());
                let hdr_str = String::from_utf8_lossy(&raw[..he]);
                let req_line = hdr_str.lines().next().unwrap_or("");
                if req_line.starts_with("POST /api/v1/wtf-backups/upload") {
                    *q_clone.lock().unwrap() = req_line.to_string();
                    let body = &raw[he..];
                    *zip_clone.lock().unwrap() = body.to_vec();
                    let resp_json = serde_json::json!({
                        "id": "wtf_cloud_123",
                        "flavor": "forever",
                        "flavorDir": "_forever_",
                        "clientName": "WoW Forever",
                        "label": "raid-ui",
                        "sha256": expected_sha,
                        "sizeBytes": body.len(),
                        "machineName": "Gaming-Rig",
                        "machineOs": "Windows",
                        "machineArch": "x86_64",
                        "machineId": "win_rig_0001",
                        "appVersion": "0.44.0",
                        "originalTs": 1797700000,
                        "uploadedAt": 1797700050
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        resp_json.len(),
                        resp_json
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                } else if req_line.starts_with("GET /api/v1/wtf-backups/wtf_cloud_123/download") {
                    let bytes = zip_clone.lock().unwrap().clone();
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes()).await;
                    let _ = stream.write_all(&bytes).await;
                }
            }
        });

        let store = Store::with_dir(tmp.path().join("store"));
        let mut cfg = store.load_config();
        cfg.market_server_url = Some(format!("http://127.0.0.1:{}", port));
        cfg.auth_session = Some(LiteForgeAuthSession {
            token: "tok_wtf_cloud".to_string(),
            user: LiteForgeAuthUser {
                id: 55,
                bnet_sub: "bnet_55".to_string(),
                battletag: "Jarrod#1234".to_string(),
                created_at: 1_797_700_000,
            },
            logged_in_at: 1_797_700_000,
        });
        store.save_config(&cfg).unwrap();

        let http = Client::new();
        let cloud_summary = upload_wtf_backup_from_dir(
            &http,
            &store,
            &pc1_backups,
            &pc1_client,
            &local_snap.id,
        )
        .await
        .unwrap();
        assert_eq!(cloud_summary.id, "wtf_cloud_123");
        assert!(captured_query.lock().unwrap().contains("machineName=Gaming-Rig"));
        assert!(captured_query.lock().unwrap().contains("machineOs=Windows"));

        // PC 2 (fresh install on macOS) downloads & restores the Cloud snapshot
        let pc2_backups = tmp.path().join("pc2_backups");
        let pc2_wow = tmp.path().join("pc2_forever");
        fs::create_dir_all(&pc2_wow).unwrap();
        let pc2_client = WowClient {
            id: "pc2-forever".to_string(),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: pc2_wow.to_string_lossy().to_string(),
            addons_path: pc2_wow.join("Interface/AddOns").to_string_lossy().to_string(),
            manual: true,
        };

        let restored_info = download_and_restore_cloud_wtf_backup_in_dir(
            &http,
            &store,
            &pc2_backups,
            &pc2_client,
            &cloud_summary,
            true,
        )
        .await
        .unwrap();

        // Restored local copy preserves PC 1's original computer metadata ("Gaming-Rig", "Windows")!
        assert_eq!(restored_info.machine_name, "Gaming-Rig");
        assert_eq!(restored_info.machine_os, "Windows");
        assert_eq!(restored_info.cloud_id.as_deref(), Some("wtf_cloud_123"));
        let list_on_pc2 = list_wtf_backups_in_dir(&pc2_backups, &pc2_client);
        assert_eq!(list_on_pc2[0].machine_name, "Gaming-Rig");
        assert_eq!(list_on_pc2[0].machine_os, "Windows");

        let restored_elv =
            fs::read_to_string(pc2_wow.join("WTF/Account/HERO/SavedVariables/ElvUI.lua")).unwrap();
        assert_eq!(restored_elv, "ElvDB = { profile = 'MainTank' }");
    }
}
