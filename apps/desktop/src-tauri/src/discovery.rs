use crate::models::{WowClient, WowFlavor};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const KNOWN_FLAVOR_DIRS: &[&str] = &[
    "_retail_",
    "_classic_",
    "_classic_era_",
    "_anniversary_",
    "_classic_anniversary_",
    "_forever_",
    "__forever__",
    "_ptr_",
    "_xptr_",
    "_beta_",
    "_classic_ptr_",
    "_classic_beta_",
    "_classic_era_ptr_",
];

/// Discover all World of Warcraft clients across OS defaults, Battle.net's `product.db`,
/// Linux Wine/Lutris/Proton/Bottles prefixes, and user-configured custom paths.
pub fn discover_clients(custom_paths: &[String]) -> Vec<WowClient> {
    let mut candidate_roots: Vec<(PathBuf, bool)> = Vec::new();

    // 1. User-supplied custom paths (highest priority, flagged manual = true)
    for raw in custom_paths {
        let p = PathBuf::from(raw);
        if p.exists() {
            candidate_roots.push((p, true));
        }
    }

    // 2. OS-specific automatic discovery
    for p in os_default_roots() {
        if p.exists() {
            candidate_roots.push((p, false));
        }
    }

    // 3. Parse Battle.net product.db files for installed WoW paths
    for db_path in product_db_candidates() {
        for extracted in extract_wow_paths_from_product_db(&db_path) {
            if extracted.exists() {
                candidate_roots.push((extracted, false));
            }
        }
    }

    let mut seen_addons: HashSet<PathBuf> = HashSet::new();
    let mut clients: Vec<WowClient> = Vec::new();

    for (root, manual) in candidate_roots {
        collect_clients_from_path(&root, manual, &mut seen_addons, &mut clients);
    }

    clients.sort_by(|a, b| a.name.cmp(&b.name).then(a.path.cmp(&b.path)));
    clients
}

/// Inspect a directory that could be:
/// - A WoW root folder (e.g. `/Applications/World of Warcraft`) containing `_retail_`, `_classic_`, etc.
/// - A specific flavor folder (e.g. `.../_retail_`) containing `Interface/AddOns`
/// - Directly an `AddOns` folder
fn collect_clients_from_path(
    path: &Path,
    manual: bool,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<WowClient>,
) {
    let dir_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();

    // Case A: Path is directly a flavor directory (e.g. `_retail_`)
    if let Some(flavor) = WowFlavor::from_dir_name(dir_name) {
        if let Some(client) = build_client(path, flavor, dir_name, manual, seen) {
            out.push(client);
            return;
        }
    }

    // Case B: Path is a WoW root containing known flavor subdirectories
    // AND any dynamically discovered `_..._` / `__...__` flavor directory (future-proof!)
    let mut found_flavor_child = false;
    let mut checked_dirs: HashSet<String> = HashSet::new();

    for flavor_dir in KNOWN_FLAVOR_DIRS {
        let sub = path.join(flavor_dir);
        if sub.is_dir() {
            checked_dirs.insert(flavor_dir.to_ascii_lowercase());
            if let Some(flavor) = WowFlavor::from_dir_name(flavor_dir) {
                if let Some(client) = build_client(&sub, flavor, flavor_dir, manual, seen) {
                    out.push(client);
                    found_flavor_child = true;
                }
            }
        }
    }

    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let sub = entry.path();
            if !sub.is_dir() {
                continue;
            }
            let Some(name) = sub.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if checked_dirs.contains(&lower) {
                continue;
            }
            // Blizzard flavor directories always wrap their name in underscores (e.g. `_retail_`, `__forever__`)
            if name.len() >= 3 && name.starts_with('_') && name.ends_with('_') {
                let flavor = WowFlavor::from_dir_name(name).unwrap_or(WowFlavor::Unknown);
                if let Some(client) = build_client(&sub, flavor, name, manual, seen) {
                    out.push(client);
                    found_flavor_child = true;
                }
            }
        }
    }
    if found_flavor_child {
        return;
    }

    // Case C: Manual custom path pointing straight at `Interface/AddOns` or an arbitrary folder with `Interface/AddOns`
    if manual {
        let addons = if dir_name.eq_ignore_ascii_case("addons") {
            path.to_path_buf()
        } else {
            path.join("Interface").join("AddOns")
        };
        if addons.is_dir() {
            let canonical = fs::canonicalize(&addons).unwrap_or(addons.clone());
            if seen.insert(canonical.clone()) {
                let id = canonical.to_string_lossy().to_string();
                out.push(WowClient {
                    id,
                    name: format!("Custom ({})", dir_name),
                    flavor: WowFlavor::Unknown,
                    flavor_dir: dir_name.to_string(),
                    path: path.to_string_lossy().to_string(),
                    addons_path: canonical.to_string_lossy().to_string(),
                    manual: true,
                });
            }
        }
    }
}

fn build_client(
    flavor_path: &Path,
    flavor: WowFlavor,
    flavor_dir: &str,
    manual: bool,
    seen: &mut HashSet<PathBuf>,
) -> Option<WowClient> {
    let addons_path = flavor_path.join("Interface").join("AddOns");

    // Ensure it looks like a real WoW flavor install (AddOns/Interface/WTF or a WoW binary)
    let looks_valid = addons_path.is_dir()
        || flavor_path.join("Interface").is_dir()
        || flavor_path.join("WTF").is_dir()
        || flavor_path.join("Wow.exe").is_file()
        || flavor_path.join("WowClassic.exe").is_file()
        || flavor_path.join("WowB.exe").is_file()
        || flavor_path.join("WowT.exe").is_file()
        || flavor_path.join("World of Warcraft.app").exists()
        || flavor_path.join("World of Warcraft Classic.app").exists()
        || flavor_path
            .parent()
            .map(|p| p.join(".build.info").is_file())
            .unwrap_or(false);

    if !looks_valid {
        return None;
    }

    if !addons_path.exists() {
        let _ = fs::create_dir_all(&addons_path);
    }

    let canonical_addons = fs::canonicalize(&addons_path).unwrap_or(addons_path);
    if !seen.insert(canonical_addons.clone()) {
        return None;
    }

    let canonical_flavor = fs::canonicalize(flavor_path).unwrap_or_else(|_| flavor_path.to_path_buf());
    let id = canonical_addons.to_string_lossy().to_string();
    let name = infer_client_display_name(flavor_path, flavor, flavor_dir);

    Some(WowClient {
        id,
        name,
        flavor,
        flavor_dir: flavor_dir.to_string(),
        path: canonical_flavor.to_string_lossy().to_string(),
        addons_path: canonical_addons.to_string_lossy().to_string(),
        manual,
    })
}

/// Produce a clean, human-readable WoW client name without raw `_flavor_` directory clutter,
/// inferring the exact Classic expansion from `.build.info` when available.
fn infer_client_display_name(flavor_path: &Path, flavor: WowFlavor, flavor_dir: &str) -> String {
    let lower_dir = flavor_dir.to_ascii_lowercase();
    if lower_dir == "_classic_beta_" {
        return "Classic Beta".to_string();
    }
    if lower_dir == "_classic_era_ptr_" {
        return "Classic Era PTR".to_string();
    }

    if flavor == WowFlavor::Retail {
        if let Some(exp) = infer_retail_expansion_from_build_info(flavor_path, &["wow"]) {
            return format!("Retail: {}", exp);
        }
        return "Retail: Midnight".to_string();
    }

    if flavor == WowFlavor::RetailPtr {
        if let Some(exp) =
            infer_retail_expansion_from_build_info(flavor_path, &["wowt", "wowxptr"])
        {
            return format!("Retail PTR: {}", exp);
        }
        return "Retail PTR".to_string();
    }

    if flavor == WowFlavor::RetailBeta {
        if let Some(exp) = infer_retail_expansion_from_build_info(flavor_path, &["wow_beta"]) {
            return format!("Retail Beta: {}", exp);
        }
        return "Retail Beta".to_string();
    }

    if flavor == WowFlavor::Classic {
        if let Some(exp) = infer_classic_expansion_from_build_info(flavor_path) {
            return format!("Classic: {}", exp);
        }
        return "Classic: Mists of Pandaria".to_string();
    }

    if flavor == WowFlavor::Unknown {
        let cleaned = flavor_dir.trim_matches('_').replace('_', " ");
        if cleaned.is_empty() {
            return "World of Warcraft".to_string();
        }
        let mut chars = cleaned.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str());
        }
    }

    flavor.display_name().to_string()
}

/// Parse Blizzard's `.build.info` in the parent WoW root to infer the installed Retail expansion
/// (e.g. `12.x` -> `Midnight`, `11.x` -> `The War Within`, `13.x` -> `The Last Titan`).
fn infer_retail_expansion_from_build_info(
    flavor_path: &Path,
    product_codes: &[&str],
) -> Option<&'static str> {
    let build_info_path = flavor_path.parent()?.join(".build.info");
    let content = fs::read_to_string(build_info_path).ok()?;
    let mut lines = content.lines();
    let header = lines.next()?;
    let cols: Vec<&str> = header.split('|').collect();

    let product_idx = cols.iter().position(|c| c.starts_with("Product!"))?;
    let version_idx = cols.iter().position(|c| c.starts_with("Version!"))?;

    for line in lines {
        let parts: Vec<&str> = line.split('|').collect();
        let product = parts.get(product_idx).copied().unwrap_or_default().trim();
        if product_codes.iter().any(|p| p.eq_ignore_ascii_case(product)) {
            let ver = parts.get(version_idx).copied().unwrap_or_default().trim();
            if ver.starts_with("13.") {
                return Some("The Last Titan");
            } else if ver.starts_with("12.") {
                return Some("Midnight");
            } else if ver.starts_with("11.") {
                return Some("The War Within");
            } else if ver.starts_with("10.") {
                return Some("Dragonflight");
            }
        }
    }
    None
}

/// Parse Blizzard's `.build.info` in the parent WoW root to infer the installed Classic expansion
/// (e.g. `5.5.x` -> `Mists of Pandaria`, `4.4.x` -> `Cataclysm`, `3.4.x` -> `Wrath of the Lich King`).
fn infer_classic_expansion_from_build_info(flavor_path: &Path) -> Option<&'static str> {
    let build_info_path = flavor_path.parent()?.join(".build.info");
    let content = fs::read_to_string(build_info_path).ok()?;
    let mut lines = content.lines();
    let header = lines.next()?;
    let cols: Vec<&str> = header.split('|').collect();

    let product_idx = cols.iter().position(|c| c.starts_with("Product!"))?;
    let version_idx = cols.iter().position(|c| c.starts_with("Version!"))?;

    for line in lines {
        let parts: Vec<&str> = line.split('|').collect();
        let product = parts.get(product_idx).copied().unwrap_or_default().trim();
        if product == "wow_classic" {
            let ver = parts.get(version_idx).copied().unwrap_or_default().trim();
            if ver.starts_with("6.") {
                return Some("Warlords of Draenor");
            } else if ver.starts_with("5.") {
                return Some("Mists of Pandaria");
            } else if ver.starts_with("4.") {
                return Some("Cataclysm");
            } else if ver.starts_with("3.") {
                return Some("Wrath of the Lich King");
            } else if ver.starts_with("2.") {
                return Some("Burning Crusade");
            }
        }
    }
    None
}

fn os_default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    #[cfg(target_os = "macos")]
    {
        roots.push(PathBuf::from("/Applications/World of Warcraft"));
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications/World of Warcraft"));
        }
    }

    #[cfg(target_os = "windows")]
    {
        for drive in ["C:", "D:", "E:", "F:", "G:"] {
            roots.push(PathBuf::from(format!(
                "{}\\Program Files (x86)\\World of Warcraft",
                drive
            )));
            roots.push(PathBuf::from(format!(
                "{}\\Program Files\\World of Warcraft",
                drive
            )));
            roots.push(PathBuf::from(format!("{}\\World of Warcraft", drive)));
            roots.push(PathBuf::from(format!("{}\\Games\\World of Warcraft", drive)));
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            // Lutris & standard Wine prefixes
            let prefixes = [
                home.join("Games/battlenet/drive_c"),
                home.join("Games/world-of-warcraft/drive_c"),
                home.join(".wine/drive_c"),
            ];
            for drive_c in prefixes {
                roots.push(drive_c.join("Program Files (x86)/World of Warcraft"));
                roots.push(drive_c.join("Program Files/World of Warcraft"));
            }

            // Steam / Proton compatdata
            let steam_dirs = [
                home.join(".local/share/Steam/steamapps/compatdata"),
                home.join(".steam/steam/steamapps/compatdata"),
                home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/compatdata"),
            ];
            for compat_root in steam_dirs {
                if let Ok(entries) = fs::read_dir(compat_root) {
                    for entry in entries.flatten() {
                        let drive_c = entry.path().join("pfx/drive_c");
                        roots.push(drive_c.join("Program Files (x86)/World of Warcraft"));
                        roots.push(drive_c.join("Program Files/World of Warcraft"));
                    }
                }
            }

            // Bottles (Flatpak & native)
            let bottles_dirs = [
                home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
                home.join(".local/share/bottles/bottles"),
            ];
            for b_root in bottles_dirs {
                if let Ok(entries) = fs::read_dir(b_root) {
                    for entry in entries.flatten() {
                        let drive_c = entry.path().join("drive_c");
                        roots.push(drive_c.join("Program Files (x86)/World of Warcraft"));
                        roots.push(drive_c.join("Program Files/World of Warcraft"));
                    }
                }
            }
        }
    }

    roots
}

fn product_db_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    #[cfg(target_os = "macos")]
    {
        paths.push(PathBuf::from(
            "/Users/Shared/Blizzard Entertainment/Launcher/product.db",
        ));
        paths.push(PathBuf::from("/Users/Shared/Battle.net/Agent/product.db"));
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(program_data) = std::env::var("PROGRAMDATA") {
            let base = PathBuf::from(program_data);
            paths.push(base.join("Blizzard Entertainment\\Launcher\\product.db"));
            paths.push(base.join("Battle.net\\Agent\\product.db"));
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(home) = dirs::home_dir() {
            for drive_c in [
                home.join("Games/battlenet/drive_c"),
                home.join("Games/world-of-warcraft/drive_c"),
                home.join(".wine/drive_c"),
            ] {
                paths.push(drive_c.join("ProgramData/Battle.net/Agent/product.db"));
                paths.push(drive_c.join("ProgramData/Blizzard Entertainment/Launcher/product.db"));
            }
        }
    }

    paths
}

/// Lightweight protobuf-safe scanner for Blizzard's `product.db`.
/// `product.db` stores install paths as UTF-8 strings; scanning printable runs containing
/// "World of Warcraft" avoids brittle dependency on Battle.net's private protobuf schema.
fn extract_wow_paths_from_product_db(db_path: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = fs::read(db_path) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    let mut current = Vec::new();

    for &b in &bytes {
        if b.is_ascii_graphic() || b == b' ' {
            current.push(b);
        } else {
            if current.len() >= 10 {
                if let Ok(s) = std::str::from_utf8(&current) {
                    if s.contains("World of Warcraft") {
                        // Trim trailing flavor or weird prefixes before root path
                        if let Some(cleaned) = clean_extracted_path(s) {
                            found.push(PathBuf::from(cleaned));
                        }
                    }
                }
            }
            current.clear();
        }
    }

    found
}

fn clean_extracted_path(raw: &str) -> Option<String> {
    // macOS / Linux absolute path
    if let Some(idx) = raw.find('/') {
        let candidate = &raw[idx..];
        if candidate.contains("World of Warcraft") {
            return Some(candidate.trim().to_string());
        }
    }
    // Windows drive path (e.g. C:/Program Files (x86)/World of Warcraft)
    let bytes = raw.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (bytes[i + 2] == b'/' || bytes[i + 2] == b'\\')
        {
            return Some(raw[i..].trim().to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn discovers_retail_and_classic_flavors() {
        let tmp = tempdir().unwrap();
        let wow_root = tmp.path().join("World of Warcraft");
        fs::create_dir_all(wow_root.join("_retail_/Interface/AddOns")).unwrap();
        fs::create_dir_all(wow_root.join("_classic_era_/Interface/AddOns")).unwrap();

        let clients = discover_clients(&[wow_root.to_string_lossy().to_string()]);
        let flavors: Vec<WowFlavor> = clients.iter().map(|c| c.flavor).collect();
        assert!(flavors.contains(&WowFlavor::Retail));
        assert!(flavors.contains(&WowFlavor::ClassicEra));
    }

    #[test]
    fn extracts_wow_path_from_product_db_bytes() {
        let tmp = tempdir().unwrap();
        let db = tmp.path().join("product.db");
        let fake_proto = b"\x0a\x10wow\x12\x20/Applications/World of Warcraft\x00\x1a\x04enUS";
        fs::write(&db, fake_proto).unwrap();
        let paths = extract_wow_paths_from_product_db(&db);
        assert_eq!(paths, vec![PathBuf::from("/Applications/World of Warcraft")]);
    }
}
