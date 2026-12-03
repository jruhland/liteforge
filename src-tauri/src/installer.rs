use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Component, Path};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

/// Transactionally inspect, stage, validate, and swap a WoW addon ZIP archive into `addons_dir`.
///
/// Safety guarantees:
/// - Protects against Zip-Slip path traversal.
/// - Preserves ALL sibling folders at the addon root (including companion data/media folders).
/// - Extracts into a temporary staging directory FIRST and validates `.toc` presence before
///   touching any existing installed folders.
/// - Moves existing folders to a temporary backup directory before moving staged folders in,
///   and automatically rolls back the backup if any filesystem operation fails.
/// - Never touches `WTF/`.
pub fn extract_addon_zip(
    zip_bytes: &[u8],
    addons_dir: &Path,
    old_folders: &[String],
) -> Result<Vec<String>, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| format!("Invalid ZIP archive: {}", e))?;

    // 1. Inspect archive entries for safety and `.toc` locations
    let mut toc_parent_paths: Vec<Vec<String>> = Vec::new();
    let mut top_level_dirs: BTreeSet<String> = BTreeSet::new();

    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry: {}", e))?;
        let Some(enclosed) = file.enclosed_name() else {
            return Err("Unsafe path detected in ZIP archive (zip-slip blocked)".to_string());
        };
        let comps = path_components(&enclosed);
        if let Some(first) = comps.first() {
            if !first.starts_with('.') && !first.starts_with("__MACOSX") {
                top_level_dirs.insert(first.clone());
            }
        }
        if let Some(ext) = enclosed.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("toc") {
                if let Some(parent) = enclosed.parent() {
                    let p_comps = path_components(parent);
                    if !p_comps.is_empty() {
                        toc_parent_paths.push(p_comps);
                    }
                }
            }
        }
    }

    if toc_parent_paths.is_empty() {
        return Err("ZIP archive does not contain any valid WoW addon (.toc file)".to_string());
    }

    // Standard addon ZIP: `AddonName/AddonName.toc` -> min_depth = 1 -> strip_depth = 0.
    // Wrapped GitHub ZIP: `repo-main/AddonName/AddonName.toc` -> min_depth = 2 -> strip_depth = 1
    // (only strip when all entries live under a single wrapper directory).
    let min_depth = toc_parent_paths
        .iter()
        .map(|c| c.len())
        .min()
        .unwrap_or(1);
    let strip_depth = if min_depth > 1 && top_level_dirs.len() == 1 {
        min_depth - 1
    } else {
        0
    };

    // Collect ALL non-hidden directories at `strip_depth` (preserves companion data/media folders!)
    let mut new_folders: BTreeSet<String> = BTreeSet::new();
    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry: {}", e))?;
        let Some(enclosed) = file.enclosed_name() else {
            continue;
        };
        let comps = path_components(&enclosed);
        if comps.len() <= strip_depth + 1 && !file.is_dir() {
            // Skip stray root-level README/LICENSE files outside addon folders
            continue;
        }
        if let Some(folder_name) = comps.get(strip_depth) {
            if is_safe_folder_name(folder_name) && !folder_name.starts_with("__MACOSX") {
                new_folders.insert(folder_name.clone());
            }
        }
    }

    if new_folders.is_empty() {
        return Err("Could not determine addon folder names from ZIP".to_string());
    }

    fs::create_dir_all(addons_dir)
        .map_err(|e| format!("Failed to create AddOns directory: {}", e))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage_dir = addons_dir.join(format!(".liteforge-stage-{}", stamp));
    let backup_dir = addons_dir.join(format!(".liteforge-backup-{}", stamp));

    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating staging directory: {}", e))?;

    // 2. Extract into staging directory first (existing AddOns untouched!)
    let stage_result: Result<(), String> = (|| {
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Failed reading ZIP entry: {}", e))?;
            let Some(enclosed) = entry.enclosed_name() else {
                return Err("Unsafe path detected in ZIP archive".to_string());
            };

            let comps = path_components(&enclosed);
            if comps.len() <= strip_depth {
                continue;
            }
            let relative_comps = &comps[strip_depth..];
            let Some(top_folder) = relative_comps.first() else {
                continue;
            };
            if !new_folders.contains(top_folder) {
                continue;
            }

            let mut dest = stage_dir.clone();
            for c in relative_comps {
                dest.push(c);
            }

            if entry.is_dir() {
                fs::create_dir_all(&dest)
                    .map_err(|e| format!("Failed creating staged dir {:?}: {}", dest, e))?;
            } else {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed creating staged parent {:?}: {}", parent, e))?;
                }
                let mut out = File::create(&dest)
                    .map_err(|e| format!("Failed creating staged file {:?}: {}", dest, e))?;
                io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("Failed writing staged file {:?}: {}", dest, e))?;
            }
        }
        Ok(())
    })();

    if let Err(e) = stage_result {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    // 3. Move existing target folders into backup_dir (do NOT delete yet!)
    let mut folders_to_backup: BTreeSet<String> = old_folders.iter().cloned().collect();
    for f in &new_folders {
        folders_to_backup.insert(f.clone());
    }

    let mut backed_up: Vec<String> = Vec::new();
    let mut swapped_in: Vec<String> = Vec::new();

    let swap_result: Result<(), String> = (|| {
        fs::create_dir_all(&backup_dir)
            .map_err(|e| format!("Failed creating backup directory: {}", e))?;

        for folder in &folders_to_backup {
            if !is_safe_folder_name(folder) {
                continue;
            }
            let src = addons_dir.join(folder);
            if src.exists() {
                let dst = backup_dir.join(folder);
                fs::rename(&src, &dst).map_err(|e| {
                    format!(
                        "Failed backing up existing folder '{}' (is WoW locking it?): {}",
                        folder, e
                    )
                })?;
                backed_up.push(folder.clone());
            }
        }

        // 4. Move staged folders into AddOns/
        for folder in &new_folders {
            let src = stage_dir.join(folder);
            if src.exists() {
                let dst = addons_dir.join(folder);
                fs::rename(&src, &dst).map_err(|e| {
                    format!("Failed moving staged folder '{}' into AddOns: {}", folder, e)
                })?;
                swapped_in.push(folder.clone());
            }
        }

        Ok(())
    })();

    if let Err(err) = swap_result {
        // Automatic rollback: remove any partially swapped new folders and restore backups
        for folder in &swapped_in {
            let _ = fs::remove_dir_all(addons_dir.join(folder));
        }
        for folder in &backed_up {
            let _ = fs::rename(backup_dir.join(folder), addons_dir.join(folder));
        }
        let _ = fs::remove_dir_all(&stage_dir);
        let _ = fs::remove_dir_all(&backup_dir);
        return Err(format!("Install rolled back safely: {}", err));
    }

    // 5. Cleanup temp staging & backup directories only after full success
    let _ = fs::remove_dir_all(&stage_dir);
    let _ = fs::remove_dir_all(&backup_dir);

    Ok(new_folders.into_iter().collect())
}

pub fn remove_addon_folders(addons_dir: &Path, folders: &[String]) -> Result<(), String> {
    for folder in folders {
        if !is_safe_folder_name(folder) {
            continue;
        }
        let target = addons_dir.join(folder);
        if target.exists() {
            fs::remove_dir_all(&target)
                .map_err(|e| format!("Failed deleting addon folder {:?}: {}", target, e))?;
        }
    }
    Ok(())
}

pub fn read_local_zip(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed opening {:?}: {}", path, e))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {:?}: {}", path, e))?;
    Ok(buf)
}

fn path_components(p: &Path) -> Vec<String> {
    p.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect()
}

fn is_safe_folder_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.starts_with('.')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for (name, content) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(content.as_bytes()).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn extracts_multi_folder_suite_including_companion_folders_and_cleans_old() {
        let tmp = tempdir().unwrap();
        let addons_dir = tmp.path().join("AddOns");
        fs::create_dir_all(addons_dir.join("OldModule")).unwrap();

        let zip = make_zip(&[
            ("Details/Details.toc", "## Title: Details\ncore.lua\n"),
            ("Details/core.lua", "print('ok')"),
            (
                "Details_DataStorage/Details_DataStorage.toc",
                "## Title: Details Data\n",
            ),
            ("Details_Media/font.ttf", "binary-font-data"),
        ]);

        let installed =
            extract_addon_zip(&zip, &addons_dir, &["OldModule".to_string()]).unwrap();
        assert_eq!(
            installed,
            vec!["Details", "Details_DataStorage", "Details_Media"]
        );
        assert!(!addons_dir.join("OldModule").exists());
        assert!(addons_dir.join("Details/core.lua").is_file());
        assert!(addons_dir.join("Details_Media/font.ttf").is_file());
    }

    #[test]
    fn unwraps_single_root_github_zip() {
        let tmp = tempdir().unwrap();
        let addons_dir = tmp.path().join("AddOns");
        let zip = make_zip(&[
            ("myrepo-main/MyAddon/MyAddon.toc", "## Title: MyAddon\n"),
            ("myrepo-main/MyAddon/init.lua", "return 1"),
        ]);

        let installed = extract_addon_zip(&zip, &addons_dir, &[]).unwrap();
        assert_eq!(installed, vec!["MyAddon"]);
        assert!(addons_dir.join("MyAddon/init.lua").is_file());
    }

    #[test]
    fn invalid_zip_never_deletes_existing_addon() {
        let tmp = tempdir().unwrap();
        let addons_dir = tmp.path().join("AddOns");
        fs::create_dir_all(addons_dir.join("MyAddon")).unwrap();
        fs::write(addons_dir.join("MyAddon/MyAddon.toc"), "## Title: Safe\n").unwrap();

        let bad_zip = make_zip(&[("NotAnAddon/readme.txt", "no toc here")]);
        let res = extract_addon_zip(&bad_zip, &addons_dir, &["MyAddon".to_string()]);
        assert!(res.is_err());
        // Existing working addon MUST still be intact!
        assert!(addons_dir.join("MyAddon/MyAddon.toc").is_file());
    }
}
