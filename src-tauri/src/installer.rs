use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

/// Safely inspect and extract a WoW addon ZIP archive into `addons_dir`.
///
/// - Protects against Zip-Slip path traversal.
/// - Handles multi-folder addon suites (e.g. `Details/`, `Details_DataStorage/`) as well as
///   single-wrapper archives (e.g. `MyAddon-main/MyAddon/MyAddon.toc`).
/// - Cleans up `old_folders` prior to writing new ones while leaving `WTF/` completely untouched.
/// - Returns the list of installed top-level addon folder names.
pub fn extract_addon_zip(
    zip_bytes: &[u8],
    addons_dir: &Path,
    old_folders: &[String],
) -> Result<Vec<String>, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| format!("Invalid ZIP archive: {}", e))?;

    // 1. Inspect archive entries to detect the prefix depth where `.toc` addon folders live
    let mut toc_parent_paths: Vec<Vec<String>> = Vec::new();
    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry: {}", e))?;
        let Some(enclosed) = file.enclosed_name() else {
            return Err("Unsafe path detected in ZIP archive (zip-slip blocked)".to_string());
        };
        if let Some(ext) = enclosed.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("toc") {
                if let Some(parent) = enclosed.parent() {
                    let comps = path_components(parent);
                    if !comps.is_empty() {
                        toc_parent_paths.push(comps);
                    }
                }
            }
        }
    }

    if toc_parent_paths.is_empty() {
        return Err("ZIP archive does not contain any valid WoW addon (.toc file)".to_string());
    }

    // Determine the shallowest directory depth containing a `.toc` file.
    // Standard addon ZIP: `AddonName/AddonName.toc` -> depth = 1 -> strip_depth = 0.
    // Wrapped GitHub ZIP: `repo-main/AddonName/AddonName.toc` -> depth = 2 -> strip_depth = 1.
    let min_depth = toc_parent_paths
        .iter()
        .map(|c| c.len())
        .min()
        .unwrap_or(1);
    let strip_depth = min_depth.saturating_sub(1);

    // Collect the exact set of top-level addon folders that will be installed
    let mut new_folders: BTreeSet<String> = BTreeSet::new();
    for comps in &toc_parent_paths {
        if comps.len() == min_depth {
            if let Some(folder_name) = comps.get(strip_depth) {
                if !folder_name.starts_with('.') && !folder_name.starts_with("__MACOSX") {
                    new_folders.insert(folder_name.clone());
                }
            }
        }
    }

    if new_folders.is_empty() {
        return Err("Could not determine addon folder names from ZIP".to_string());
    }

    // 2. Remove previously tracked folders + any folders we are about to replace
    fs::create_dir_all(addons_dir)
        .map_err(|e| format!("Failed to create AddOns directory: {}", e))?;

    let mut folders_to_clean: BTreeSet<String> = old_folders.iter().cloned().collect();
    for f in &new_folders {
        folders_to_clean.insert(f.clone());
    }

    for folder in &folders_to_clean {
        if is_safe_folder_name(folder) {
            let target = addons_dir.join(folder);
            if target.exists() {
                fs::remove_dir_all(&target)
                    .map_err(|e| format!("Failed removing old folder {:?}: {}", target, e))?;
            }
        }
    }

    // 3. Extract entries belonging to `new_folders`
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

        let mut dest = PathBuf::from(addons_dir);
        for c in relative_comps {
            dest.push(c);
        }

        if entry.is_dir() {
            fs::create_dir_all(&dest)
                .map_err(|e| format!("Failed creating dir {:?}: {}", dest, e))?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent {:?}: {}", parent, e))?;
            }
            let mut out = File::create(&dest)
                .map_err(|e| format!("Failed creating file {:?}: {}", dest, e))?;
            io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Failed writing file {:?}: {}", dest, e))?;
        }
    }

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
    fn extracts_multi_folder_suite_and_cleans_old() {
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
        ]);

        let installed =
            extract_addon_zip(&zip, &addons_dir, &["OldModule".to_string()]).unwrap();
        assert_eq!(installed, vec!["Details", "Details_DataStorage"]);
        assert!(!addons_dir.join("OldModule").exists());
        assert!(addons_dir.join("Details/core.lua").is_file());
        assert!(addons_dir
            .join("Details_DataStorage/Details_DataStorage.toc")
            .is_file());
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
}
