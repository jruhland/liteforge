use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);
static SWAP_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn swap_mutex() -> &'static Mutex<()> {
    SWAP_LOCK.get_or_init(|| Mutex::new(()))
}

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
    let mut archive = ZipArchive::new(reader)
        .map_err(|_| "Downloaded file was not a valid .zip archive. Please try again.".to_string())?;

    // 1. Single-pass inspection of archive entries for path safety and `.toc` locations
    let mut toc_parent_paths: Vec<Vec<String>> = Vec::new();
    let mut top_level_dirs: BTreeSet<String> = BTreeSet::new();
    let mut raw_entries: Vec<(usize, bool, Vec<String>)> = Vec::with_capacity(archive.len());

    for i in 0..archive.len() {
        let file = archive
            .by_index_raw(i)
            .map_err(|_| "Could not read files inside the addon .zip archive.".to_string())?;
        let Some(enclosed) = file.enclosed_name() else {
            return Err(
                "This .zip archive contains unsafe file paths and cannot be installed.".to_string(),
            );
        };
        let is_dir = file.is_dir();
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
        raw_entries.push((i, is_dir, comps));
    }

    if toc_parent_paths.is_empty() {
        return Err(
            "This .zip file doesn't appear to be a valid World of Warcraft addon.".to_string(),
        );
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
    for (_, is_dir, comps) in &raw_entries {
        if comps.len() <= strip_depth + 1 && !*is_dir {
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
        return Err("Could not find any addon folders inside the .zip archive.".to_string());
    }

    fs::create_dir_all(addons_dir)
        .map_err(|_| "Could not access your World of Warcraft AddOns folder.".to_string())?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let stage_dir = addons_dir.join(format!(".liteforge-stage-{}-{}", stamp, seq));
    let backup_dir = addons_dir.join(format!(".liteforge-backup-{}-{}", stamp, seq));

    fs::create_dir_all(&stage_dir)
        .map_err(|_| "Could not create temporary folder inside AddOns (check folder permissions).".to_string())?;

    // Build deduplicated directory list and file extraction worklist
    let mut dirs_to_create: BTreeSet<PathBuf> = BTreeSet::new();
    let mut file_jobs: Vec<(usize, PathBuf)> = Vec::with_capacity(raw_entries.len());

    for (idx, is_dir, comps) in raw_entries {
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
        if is_dir {
            dirs_to_create.insert(dest);
        } else {
            if let Some(parent) = dest.parent() {
                dirs_to_create.insert(parent.to_path_buf());
            }
            file_jobs.push((idx, dest));
        }
    }

    // 2. Extract into staging directory first (existing AddOns untouched!), decompressing in parallel across cores
    let stage_result: Result<(), String> = (|| {
        for dir in &dirs_to_create {
            fs::create_dir_all(dir)
                .map_err(|_| "Could not create addon folders on disk.".to_string())?;
        }

        if file_jobs.len() >= 24 {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(2, 8)
                .min(file_jobs.len());
            let chunk_size = file_jobs.len().div_ceil(workers);
            std::thread::scope(|scope| -> Result<(), String> {
                let mut handles = Vec::with_capacity(workers);
                for chunk in file_jobs.chunks(chunk_size) {
                    handles.push(scope.spawn(move || -> Result<(), String> {
                        let mut local_arch = ZipArchive::new(Cursor::new(zip_bytes))
                            .map_err(|_| "Could not read addon .zip archive.".to_string())?;
                        for (idx, dest) in chunk {
                            let mut entry = local_arch
                                .by_index(*idx)
                                .map_err(|_| "Could not extract a file from the addon archive.".to_string())?;
                            let mut out = File::create(dest)
                                .map_err(|_| "Could not write addon files to disk.".to_string())?;
                            io::copy(&mut entry, &mut out)
                                .map_err(|_| "Failed while writing addon files to disk.".to_string())?;
                        }
                        Ok(())
                    }));
                }
                for h in handles {
                    match h.join() {
                        Ok(res) => res?,
                        Err(_) => return Err("Unexpected error while extracting addon files.".to_string()),
                    }
                }
                Ok(())
            })?;
        } else {
            for (idx, dest) in &file_jobs {
                let mut entry = archive
                    .by_index(*idx)
                    .map_err(|_| "Could not extract a file from the addon archive.".to_string())?;
                let mut out = File::create(dest)
                    .map_err(|_| "Could not write addon files to disk.".to_string())?;
                io::copy(&mut entry, &mut out)
                    .map_err(|_| "Failed while writing addon files to disk.".to_string())?;
            }
        }
        Ok(())
    })();

    if let Err(e) = stage_result {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(e);
    }

    // 3. Atomically swap staged folders into AddOns/ with rollback safety
    let _swap_guard = swap_mutex().lock().unwrap_or_else(|e| e.into_inner());
    let mut folders_to_backup: BTreeSet<String> = old_folders.iter().cloned().collect();
    for f in &new_folders {
        folders_to_backup.insert(f.clone());
    }

    let mut backed_up: Vec<String> = Vec::new();
    let mut swapped_in: Vec<String> = Vec::new();

    let swap_result: Result<(), String> = (|| {
        fs::create_dir_all(&backup_dir)
            .map_err(|_| "Could not prepare temporary backup folder.".to_string())?;

        for folder in &folders_to_backup {
            if !is_safe_folder_name(folder) {
                continue;
            }
            let src = addons_dir.join(folder);
            if src.exists() {
                let dst = backup_dir.join(folder);
                fs::rename(&src, &dst).map_err(|_| {
                    format!(
                        "Could not replace '{}' — close World of Warcraft if it is using the file, then try again.",
                        folder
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
                fs::rename(&src, &dst).map_err(|_| {
                    format!("Could not move '{}' into your AddOns folder.", folder)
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
        return Err(err);
    }
    drop(_swap_guard);

    // 5. Cleanup temp staging & backup directories only after full success
    let _ = fs::remove_dir_all(&stage_dir);
    let _ = fs::remove_dir_all(&backup_dir);

    Ok(new_folders.into_iter().collect())
}

pub fn remove_addon_folders(addons_dir: &Path, folders: &[String]) -> Result<(), String> {
    let _swap_guard = swap_mutex().lock().unwrap_or_else(|e| e.into_inner());
    for folder in folders {
        if !is_safe_folder_name(folder) {
            continue;
        }
        let target = addons_dir.join(folder);
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|_| {
                format!(
                    "Could not delete '{}' — close World of Warcraft if it is open and try again.",
                    folder
                )
            })?;
        }
    }
    Ok(())
}

pub fn read_local_zip(path: &Path) -> Result<Vec<u8>, String> {
    let mut file =
        File::open(path).map_err(|_| "Could not open the selected .zip file.".to_string())?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|_| "Could not read the selected .zip file.".to_string())?;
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

    #[test]
    fn parallel_extracts_large_multi_file_archives_and_concurrent_addons() {
        let tmp = tempdir().unwrap();
        let addons_dir = tmp.path().join("AddOns");

        // 1. Single large archive (>24 files) triggers multi-threaded scoped extraction
        let mut owned_entries: Vec<(String, String)> = Vec::new();
        owned_entries.push(("BigAddon/BigAddon.toc".into(), "## Title: BigAddon\n".into()));
        for i in 0..80 {
            owned_entries.push((
                format!("BigAddon/modules/mod_{}/file_{}.lua", i % 8, i),
                format!("return {}", i),
            ));
        }
        let borrowed: Vec<(&str, &str)> = owned_entries
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let big_zip = make_zip(&borrowed);
        let folders = extract_addon_zip(&big_zip, &addons_dir, &[]).unwrap();
        assert_eq!(folders, vec!["BigAddon"]);
        for i in 0..80 {
            assert_eq!(
                fs::read_to_string(
                    addons_dir.join(format!("BigAddon/modules/mod_{}/file_{}.lua", i % 8, i))
                )
                .unwrap(),
                format!("return {}", i)
            );
        }

        // 2. 8 concurrent addon ZIP extractions into the same AddOns directory never collide
        std::thread::scope(|s| {
            for a in 0..8 {
                let dir = addons_dir.clone();
                s.spawn(move || {
                    let toc = format!("Concurrent{a}/Concurrent{a}.toc");
                    let lua = format!("Concurrent{a}/core.lua");
                    let z = make_zip(&[(&toc, "## Title: Test\n"), (&lua, "return true")]);
                    let res = extract_addon_zip(&z, &dir, &[]).unwrap();
                    assert_eq!(res, vec![format!("Concurrent{a}")]);
                });
            }
        });
        for a in 0..8 {
            assert!(addons_dir.join(format!("Concurrent{a}/core.lua")).is_file());
        }
    }
}
