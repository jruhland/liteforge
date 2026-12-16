use crate::models::{ProviderKind, WowClient};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_WTF_BACKUPS: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub label: String,
    pub flavor_dir: String,
    pub created_at: u64,
    pub size_bytes: u64,
    pub path: String,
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

/// Create a timestamped ZIP backup of `{client.path}/WTF`.
pub fn create_wtf_backup(client: &WowClient, label: Option<String>) -> Result<BackupInfo, String> {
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
    let backups_dir = wtf_backups_dir()?;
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

    // Prune older snapshots for this flavor beyond MAX_WTF_BACKUPS
    prune_old_backups(&backups_dir, &flavor_slug);

    Ok(BackupInfo {
        id,
        label: label_clean,
        flavor_dir: client.flavor_dir.clone(),
        created_at: now,
        size_bytes,
        path: dest.to_string_lossy().to_string(),
    })
}

fn prune_old_backups(backups_dir: &Path, flavor_slug: &str) {
    let prefix = format!("{}__", flavor_slug);
    let mut matches: Vec<(u64, PathBuf)> = fs::read_dir(backups_dir)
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
            Some((ts, e.path()))
        })
        .collect();

    matches.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old_path) in matches.into_iter().skip(MAX_WTF_BACKUPS) {
        let _ = fs::remove_file(old_path);
    }
}

pub fn list_wtf_backups(client: &WowClient) -> Vec<BackupInfo> {
    let Ok(dir) = wtf_backups_dir() else {
        return Vec::new();
    };
    let prefix = format!("{}__", sanitize_slug(&client.flavor_dir));
    let mut out = Vec::new();

    if let Ok(entries) = fs::read_dir(&dir) {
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
            let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(BackupInfo {
                id: name,
                label,
                flavor_dir: client.flavor_dir.clone(),
                created_at,
                size_bytes,
                path: entry.path().to_string_lossy().to_string(),
            });
        }
    }

    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

/// Safely restore a WTF backup archive into `{client.path}/WTF` using staging + rollback.
pub fn restore_wtf_backup(client: &WowClient, backup_id: &str) -> Result<(), String> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err("Invalid backup ID".to_string());
    }
    let backup_path = wtf_backups_dir()?.join(backup_id);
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
    let path = wtf_backups_dir()?.join(backup_id);
    if path.is_file() {
        fs::remove_file(&path).map_err(|e| format!("Failed deleting backup: {}", e))?;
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
    use crate::models::WowFlavor;
    use tempfile::tempdir;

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

        let info = create_wtf_backup(&client, Some("pre-patch".to_string())).unwrap();
        assert!(info.size_bytes > 0);

        // Mutate WTF and verify restore brings back original SavedVariables
        fs::write(wtf_dir.join("Details.lua"), "DetailsDB = { v = 999 }").unwrap();
        restore_wtf_backup(&client, &info.id).unwrap();

        let restored = fs::read_to_string(wtf_dir.join("Details.lua")).unwrap();
        assert_eq!(restored, "DetailsDB = { v = 1 }");

        // Cleanup test backup file
        delete_wtf_backup(&info.id).unwrap();
    }
}
