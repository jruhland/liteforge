use crate::models::WowFlavor;
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct LocalAddonFolder {
    pub folder_name: String,
    pub path: PathBuf,
    pub toc_path: PathBuf,
    pub title: String,
    pub version: String,
    pub author: String,
    pub notes: String,
    pub interface: Option<String>,
    pub curse_project_id: Option<u32>,
    pub wowi_id: Option<String>,
    pub wago_id: Option<String>,
    pub part_of: Option<String>,
    pub referenced_files: Vec<String>,
}

/// Scan an `Interface/AddOns` directory and parse every installed addon folder's `.toc`.
pub fn scan_addons_dir(addons_dir: &Path, flavor: WowFlavor) -> Vec<LocalAddonFolder> {
    let Ok(entries) = fs::read_dir(addons_dir) else {
        return Vec::new();
    };

    let mut addons = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if folder_name.starts_with('.') || folder_name.starts_with("Blizzard_") {
            continue;
        }
        if let Some(toc_path) = resolve_toc_file(&path, folder_name, flavor) {
            if let Ok(mut parsed) = parse_toc_file(&path, folder_name, &toc_path) {
                backfill_from_sibling_tocs(&path, &toc_path, &mut parsed);
                addons.push(parsed);
            }
        }
    }

    addons.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    addons
}

/// Many multi-flavor WoW addons only put `## X-Curse-Project-ID:`, `## X-WoWI-ID:`,
/// `## X-Wago-ID:`, `## X-Part-Of:`, or `## Version:` in their base `.toc` file rather than
/// repeating them in every flavor-specific `_Vanilla.toc` / `_Classic.toc` / `_Mainline.toc`.
/// Backfill any missing fields from sibling `.toc` files in the same folder.
fn backfill_from_sibling_tocs(folder: &Path, primary_toc: &Path, out: &mut LocalAddonFolder) {
    let needs_any = out.curse_project_id.is_none()
        || out.wowi_id.is_none()
        || out.wago_id.is_none()
        || out.part_of.is_none()
        || out.version.is_empty();
    if !needs_any {
        return;
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut siblings: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p != primary_toc
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("toc"))
                    .unwrap_or(false)
        })
        .collect();
    siblings.sort();
    for sib in siblings {
        if let Ok(s) = parse_toc_file(folder, &out.folder_name, &sib) {
            if out.curse_project_id.is_none() {
                out.curse_project_id = s.curse_project_id;
            }
            if out.wowi_id.is_none() {
                out.wowi_id = s.wowi_id;
            }
            if out.wago_id.is_none() {
                out.wago_id = s.wago_id;
            }
            if out.part_of.is_none() {
                out.part_of = s.part_of;
            }
            if out.version.is_empty() && !s.version.is_empty() {
                out.version = s.version;
            }
        }
    }
}

/// Find the most appropriate `.toc` file for the given WoW flavor.
pub fn resolve_toc_file(folder: &Path, folder_name: &str, flavor: WowFlavor) -> Option<PathBuf> {
    // 1. Flavor-specific suffixed TOC (e.g. `MyAddon_Mainline.toc`, `MyAddon-Classic.toc`)
    for suffix in flavor.toc_flavor_suffixes() {
        let candidate = folder.join(format!("{}{}.toc", folder_name, suffix));
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // 2. Exact folder-name TOC (`MyAddon.toc`)
    let standard = folder.join(format!("{}.toc", folder_name));
    if standard.is_file() {
        return Some(standard);
    }

    // 3. Case-insensitive fallback scan of `.toc` files in the folder
    let entries = fs::read_dir(folder).ok()?;
    let lower_folder = folder_name.to_ascii_lowercase();
    let mut fallback: Option<PathBuf> = None;

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".toc") {
            continue;
        }
        if lower == format!("{}.toc", lower_folder) {
            return Some(p);
        }
        if fallback.is_none() {
            fallback = Some(p);
        }
    }

    fallback
}

pub fn parse_toc_file(
    folder: &Path,
    folder_name: &str,
    toc_path: &Path,
) -> Result<LocalAddonFolder, String> {
    let raw = fs::read(toc_path)
        .map_err(|e| format!("Failed to read {:?}: {}", toc_path, e))?;
    let text = String::from_utf8_lossy(&raw);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

    let mut tags: HashMap<String, String> = HashMap::new();
    let mut referenced_files: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(meta) = line.strip_prefix("##") {
            if let Some((k, v)) = meta.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim().to_string();
                tags.entry(key).or_insert(val);
            }
        } else if !line.starts_with('#') {
            referenced_files.push(line.replace('\\', "/"));
        }
    }

    let raw_title = tags
        .get("title")
        .cloned()
        .unwrap_or_else(|| folder_name.to_string());
    let title = strip_wow_escape_codes(&raw_title);
    let notes = tags
        .get("notes")
        .map(|s| strip_wow_escape_codes(s))
        .unwrap_or_default();
    let version = tags.get("version").cloned().unwrap_or_default();
    let author = tags
        .get("author")
        .map(|s| strip_wow_escape_codes(s))
        .unwrap_or_default();
    let interface = tags.get("interface").cloned();
    let curse_project_id = tags
        .get("x-curse-project-id")
        .and_then(|s| s.trim().parse::<u32>().ok());
    let wowi_id = tags.get("x-wowi-id").cloned().filter(|s| !s.is_empty());
    let wago_id = tags.get("x-wago-id").cloned().filter(|s| !s.is_empty());
    let part_of = tags.get("x-part-of").cloned().filter(|s| !s.is_empty());

    Ok(LocalAddonFolder {
        folder_name: folder_name.to_string(),
        path: folder.to_path_buf(),
        toc_path: toc_path.to_path_buf(),
        title: if title.is_empty() {
            folder_name.to_string()
        } else {
            title
        },
        version,
        author,
        notes,
        interface,
        curse_project_id,
        wowi_id,
        wago_id,
        part_of,
        referenced_files,
    })
}

/// Strips WoW UI color and texture escape sequences (e.g. `|cffffd200Title|r`, `|Ticon:0|t`).
pub fn strip_wow_escape_codes(input: &str) -> String {
    static COLOR_RE: OnceLock<Regex> = OnceLock::new();
    static TEXTURE_RE: OnceLock<Regex> = OnceLock::new();

    let color_re = COLOR_RE.get_or_init(|| Regex::new(r"\|c[0-9a-fA-F]{8}|\|r").unwrap());
    let texture_re = TEXTURE_RE.get_or_init(|| Regex::new(r"\|T[^|]*\|t").unwrap());

    let no_tex = texture_re.replace_all(input, "");
    let no_color = color_re.replace_all(&no_tex, "");
    no_color.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_multi_flavor_toc_and_strips_colors() {
        let tmp = tempdir().unwrap();
        let addon_dir = tmp.path().join("Details");
        fs::create_dir_all(&addon_dir).unwrap();
        let toc = addon_dir.join("Details_Mainline.toc");
        fs::write(
            &toc,
            "## Interface: 110100\n## Title: |cFFFFAA00Details!|r Damage Meter\n## Author: Tercioo\n## Version: 11.1.0.13500\n## X-Curse-Project-ID: 61284\n## X-WoWI-ID: 23056\n\ncore.lua\nui.xml\n",
        )
        .unwrap();

        let scanned = scan_addons_dir(tmp.path(), WowFlavor::Retail);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].title, "Details! Damage Meter");
        assert_eq!(scanned[0].curse_project_id, Some(61284));
        assert_eq!(scanned[0].wowi_id.as_deref(), Some("23056"));
        assert_eq!(scanned[0].referenced_files, vec!["core.lua", "ui.xml"]);
    }

    #[test]
    fn backfills_metadata_from_sibling_toc_files() {
        let tmp = tempdir().unwrap();
        let addon_dir = tmp.path().join("MyMultiAddon");
        fs::create_dir_all(&addon_dir).unwrap();
        // Flavor-specific TOC omits X-Curse-Project-ID and Version
        fs::write(
            addon_dir.join("MyMultiAddon_Vanilla.toc"),
            "## Interface: 11505\n## Title: MyMultiAddon\n\ncore.lua\n",
        )
        .unwrap();
        // Base TOC carries the CurseForge ID and Version
        fs::write(
            addon_dir.join("MyMultiAddon.toc"),
            "## Interface: 110100\n## Title: MyMultiAddon\n## Version: 2.4.1\n## X-Curse-Project-ID: 987654\n\ncore.lua\n",
        )
        .unwrap();

        let scanned = scan_addons_dir(tmp.path(), WowFlavor::ClassicEra);
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].curse_project_id, Some(987654));
        assert_eq!(scanned[0].version, "2.4.1");
    }
}
