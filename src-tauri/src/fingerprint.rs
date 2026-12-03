use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

const MULTIPLEX: u32 = 1_540_483_477; // 0x5BD1E995

#[inline]
fn is_whitespace_byte(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | b'\r' | b' ')
}

/// CurseForge's whitespace-normalized 32-bit MurmurHash2 (seed = 1).
pub fn murmur2_normalized(data: &[u8]) -> u32 {
    let normalized_len = data.iter().filter(|&&b| !is_whitespace_byte(b)).count() as u32;
    let mut h: u32 = 1 ^ normalized_len;
    let mut k: u32 = 0;
    let mut shift: u32 = 0;

    for &b in data {
        if is_whitespace_byte(b) {
            continue;
        }
        k |= (b as u32) << shift;
        shift += 8;
        if shift == 32 {
            let mut m = k.wrapping_mul(MULTIPLEX);
            m ^= m >> 24;
            m = m.wrapping_mul(MULTIPLEX);
            h = h.wrapping_mul(MULTIPLEX) ^ m;
            k = 0;
            shift = 0;
        }
    }

    if shift > 0 {
        h ^= k;
        h = h.wrapping_mul(MULTIPLEX);
    }

    h ^= h >> 13;
    h = h.wrapping_mul(MULTIPLEX);
    h ^= h >> 15;
    h
}

/// Compute the CurseForge composite fingerprint for a WoW addon directory.
///
/// Follows the official CurseForge / Ajour / WowUp algorithm:
/// 1. Collect all `.toc` files in the addon folder, plus all files referenced from `.toc`
///    and recursively via `<Include file="..."/>` / `<Script file="..."/>` inside `.xml` files.
/// 2. Compute `murmur2_normalized` for each unique file.
/// 3. Sort the resulting `u32` hashes numerically ascending, concatenate their ASCII decimal
///    representations, and run `murmur2_normalized` over the combined string.
pub fn compute_folder_fingerprint(folder: &Path) -> Option<u32> {
    let mut to_visit: Vec<PathBuf> = Vec::new();
    let mut visited: HashSet<PathBuf> = HashSet::new();

    // Seed with all `.toc` files and `Bindings.xml` in the addon root
    for entry in WalkDir::new(folder).max_depth(1).into_iter().flatten() {
        let p = entry.path();
        if p.is_file() {
            let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            let is_toc = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("toc"))
                .unwrap_or(false);
            if is_toc || fname.eq_ignore_ascii_case("bindings.xml") {
                to_visit.push(p.to_path_buf());
            }
        }
    }

    let mut file_hashes: Vec<u32> = Vec::new();

    while let Some(current) = to_visit.pop() {
        let canonical = fs::canonicalize(&current).unwrap_or_else(|_| current.clone());
        if !visited.insert(canonical) {
            continue;
        }
        let Ok(bytes) = fs::read(&current) else {
            continue;
        };

        file_hashes.push(murmur2_normalized(&bytes));

        let Some(ext) = current.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let parent = current.parent().unwrap_or(folder);

        if ext.eq_ignore_ascii_case("toc") {
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let rel = trimmed.replace('\\', "/");
                if let Some(child) = resolve_case_insensitive(parent, &rel) {
                    to_visit.push(child);
                }
            }
        } else if ext.eq_ignore_ascii_case("xml") {
            let text = String::from_utf8_lossy(&bytes);
            for rel in extract_xml_file_refs(&text) {
                let rel_norm = rel.replace('\\', "/");
                if let Some(child) = resolve_case_insensitive(parent, &rel_norm) {
                    to_visit.push(child);
                }
            }
        }
    }

    if file_hashes.is_empty() {
        return None;
    }

    file_hashes.sort_unstable();
    let mut combined = String::with_capacity(file_hashes.len() * 10);
    for h in file_hashes {
        combined.push_str(&h.to_string());
    }

    Some(murmur2_normalized(combined.as_bytes()))
}

fn resolve_case_insensitive(base: &Path, rel: &str) -> Option<PathBuf> {
    let direct = base.join(rel);
    if direct.is_file() {
        return Some(direct);
    }
    let mut current = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            current.pop();
            continue;
        }
        let next = current.join(part);
        if next.exists() {
            current = next;
            continue;
        }
        let found = fs::read_dir(&current).ok()?.flatten().find(|e| {
            e.file_name()
                .to_str()
                .map(|n| n.eq_ignore_ascii_case(part))
                .unwrap_or(false)
        })?;
        current = found.path();
    }
    current.is_file().then_some(current)
}

fn extract_xml_file_refs(xml: &str) -> Vec<String> {
    static XML_REF_RE: OnceLock<Regex> = OnceLock::new();
    let re = XML_REF_RE.get_or_init(|| {
        Regex::new(r#"(?i)<(?:Include|Script)\s+[^>]*file\s*=\s*["']([^"']+)["']"#).unwrap()
    });
    re.captures_iter(xml)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn whitespace_normalization_is_invariant() {
        let a = murmur2_normalized(b"local x = 1\r\nlocal y = 2\n");
        let b = murmur2_normalized(b"localx=1localy=2");
        assert_eq!(a, b);
    }

    #[test]
    fn deterministic_folder_fingerprint_follows_toc_and_xml() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("TestAddon.toc"), "## Title: Test\nmain.xml\n").unwrap();
        fs::write(
            dir.join("main.xml"),
            r#"<Ui><Script file="core.lua"/></Ui>"#,
        )
        .unwrap();
        fs::write(dir.join("core.lua"), "print('hello world')").unwrap();

        let fp1 = compute_folder_fingerprint(dir).unwrap();
        // Adding whitespace to core.lua must NOT change the fingerprint
        fs::write(dir.join("core.lua"), "print('hello world')\r\n   \t\n").unwrap();
        let fp2 = compute_folder_fingerprint(dir).unwrap();
        assert_eq!(fp1, fp2);

        // Changing actual code MUST change the fingerprint
        fs::write(dir.join("core.lua"), "print('hello v2')").unwrap();
        let fp3 = compute_folder_fingerprint(dir).unwrap();
        assert_ne!(fp1, fp3);
    }
}
