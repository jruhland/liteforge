use crate::models::{
    CharacterTradeskills, TradeskillCooldown, TradeskillSnapshot, WowClient,
    DEFAULT_MARKET_SERVER_URL,
};
use crate::ota_ui;
use crate::store::Store;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const COMPANION_CORE_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion/LiteForgeCompanion.toc");
const COMPANION_CORE_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion/LiteForgeCompanion.lua");

const COMPANION_COOLDOWNS_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion_Cooldowns/LiteForgeCompanion_Cooldowns.toc");
const COMPANION_COOLDOWNS_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion_Cooldowns/Cooldowns.lua");

const COMPANION_GUIDE_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion_Guide/LiteForgeCompanion_Guide.toc");
const COMPANION_GUIDE_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion_Guide/Guide.lua");

const COMPANION_CODEX_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion_Codex/LiteForgeCompanion_Codex.toc");
const COMPANION_CODEX_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion_Codex/Codex.lua");

const COMPANION_ARMORY_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion_Armory/LiteForgeCompanion_Armory.toc");
const COMPANION_ARMORY_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion_Armory/Armory.lua");

const COMPANION_LC_TOC: &str =
    include_str!("../../../addon/LiteForgeCompanion_LootCouncil/LiteForgeCompanion_LootCouncil.toc");
const COMPANION_LC_LUA: &str =
    include_str!("../../../addon/LiteForgeCompanion_LootCouncil/LootCouncil.lua");

const COMPANION_ZIP_URL: &str =
    "https://downloads.lite-forge.app/latest/download/LiteForgeCompanion.zip";
const MAX_COOLDOWN_SECS: u64 = 14 * 86_400; // 14 days max valid tradeskill cooldown
const UINT32_WRAP_SECS: u64 = 4_294_967; // 2^32 ms in seconds (WoW GetTime() uint32 underflow)

pub const COMPANION_SUITE_FOLDERS: &[&str] = &[
    "LiteForgeCompanion",
    "LiteForgeCompanion_Cooldowns",
    "LiteForgeCompanion_Guide",
    "LiteForgeCompanion_Codex",
    "LiteForgeCompanion_Armory",
    "LiteForgeCompanion_LootCouncil",
];

pub fn companion_guide_dir(client: &WowClient) -> PathBuf {
    Path::new(&client.addons_path).join("LiteForgeCompanion_Guide")
}

fn extract_toc_version(toc: &str) -> Option<String> {
    toc.lines().find_map(|line| {
        line.strip_prefix("## Version:")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    })
}

fn sanitize_ready_at(ready_at: u64, ref_time: u64) -> u64 {
    if ready_at == 0 {
        return 0;
    }
    if ref_time > 0 && ready_at > ref_time.saturating_add(MAX_COOLDOWN_SECS) {
        if let Some(unwrapped) = ready_at.checked_sub(UINT32_WRAP_SECS) {
            if unwrapped >= ref_time.saturating_sub(90 * 86_400)
                && unwrapped <= ref_time.saturating_add(MAX_COOLDOWN_SECS)
            {
                return unwrapped;
            }
        }
        return ref_time;
    }
    ready_at
}

fn stamp_toc_version(toc: &str, version: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = Vec::new();
    for line in toc.lines() {
        if line.starts_with("## Version:") {
            found = true;
            lines.push(format!("## Version: {}", version));
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.insert(0, format!("## Version: {}", version));
    }
    lines.join("\n") + "\n"
}

fn write_bundled_companion_suite(addons_root: &Path, app_ver: &str) -> Result<(), String> {
    let files: &[(&str, &str, &str, bool)] = &[
        (
            "LiteForgeCompanion",
            "LiteForgeCompanion.toc",
            COMPANION_CORE_TOC,
            true,
        ),
        (
            "LiteForgeCompanion",
            "LiteForgeCompanion.lua",
            COMPANION_CORE_LUA,
            false,
        ),
        (
            "LiteForgeCompanion_Cooldowns",
            "LiteForgeCompanion_Cooldowns.toc",
            COMPANION_COOLDOWNS_TOC,
            true,
        ),
        (
            "LiteForgeCompanion_Cooldowns",
            "Cooldowns.lua",
            COMPANION_COOLDOWNS_LUA,
            false,
        ),
        (
            "LiteForgeCompanion_Guide",
            "LiteForgeCompanion_Guide.toc",
            COMPANION_GUIDE_TOC,
            true,
        ),
        (
            "LiteForgeCompanion_Guide",
            "Guide.lua",
            COMPANION_GUIDE_LUA,
            false,
        ),
        (
            "LiteForgeCompanion_Codex",
            "LiteForgeCompanion_Codex.toc",
            COMPANION_CODEX_TOC,
            true,
        ),
        (
            "LiteForgeCompanion_Codex",
            "Codex.lua",
            COMPANION_CODEX_LUA,
            false,
        ),
        (
            "LiteForgeCompanion_Armory",
            "LiteForgeCompanion_Armory.toc",
            COMPANION_ARMORY_TOC,
            true,
        ),
        (
            "LiteForgeCompanion_Armory",
            "Armory.lua",
            COMPANION_ARMORY_LUA,
            false,
        ),
        (
            "LiteForgeCompanion_LootCouncil",
            "LiteForgeCompanion_LootCouncil.toc",
            COMPANION_LC_TOC,
            true,
        ),
        (
            "LiteForgeCompanion_LootCouncil",
            "LootCouncil.lua",
            COMPANION_LC_LUA,
            false,
        ),
    ];

    for (dir_name, file_name, raw_content, is_toc) in files {
        let dir = addons_root.join(dir_name);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating {} folder: {}", dir_name, e))?;
        let content = if *is_toc {
            stamp_toc_version(raw_content, app_ver)
        } else {
            (*raw_content).to_string()
        };
        fs::write(dir.join(file_name), content)
            .map_err(|e| format!("Failed writing {}/{}: {}", dir_name, file_name, e))?;
    }

    // Ensure stub guide data/sync files exist in LiteForgeCompanion_Guide before GuideService overwrites them
    let guide_dir = addons_root.join("LiteForgeCompanion_Guide");
    let data_stub = guide_dir.join("LiteForgeGuideData.lua");
    if !data_stub.is_file() {
        let _ = fs::write(
            &data_stub,
            "LiteForgeGuideData = LiteForgeGuideData or nil\n",
        );
    }
    let sync_stub = guide_dir.join("LiteForgeGuideSync.lua");
    if !sync_stub.is_file() {
        let _ = fs::write(
            &sync_stub,
            "LiteForgeDesktopSync = LiteForgeDesktopSync or nil\n",
        );
    }

    // Ensure stub Codex back-scan queue file exists in LiteForgeCompanion_Codex before Codex sync populates it
    let codex_dir = addons_root.join("LiteForgeCompanion_Codex");
    let queue_stub = codex_dir.join("LiteForgeCodexQueue.lua");
    if !queue_stub.is_file() {
        let _ = fs::write(
            &queue_stub,
            "LiteForgeCodexQueue = LiteForgeCodexQueue or nil\n",
        );
    }

    // Clean up legacy <= 0.34.0 guide files inside the Core folder
    let core_dir = addons_root.join("LiteForgeCompanion");
    let _ = fs::remove_file(core_dir.join("LiteForgeGuideData.lua"));
    let _ = fs::remove_file(core_dir.join("LiteForgeGuideSync.lua"));
    Ok(())
}

pub async fn install_companion_addon(http: &Client, client: &WowClient) -> Result<(), String> {
    let addons_root = Path::new(&client.addons_path);
    fs::create_dir_all(addons_root)
        .map_err(|e| format!("Failed creating AddOns directory: {}", e))?;

    let app_ver = ota_ui::active_ui_version();
    let bundled_ver = env!("CARGO_PKG_VERSION");

    // Try pulling a newer modular Companion addon zip from GitHub Releases (allows 20s OTA companion updates);
    // never downgrade if the compile-time embedded Companion is equal or newer, and fall back seamlessly offline.
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let zip_url = format!("{}?t={}", COMPANION_ZIP_URL, ts);
    if let Ok(resp) = http
        .get(&zip_url)
        .header("User-Agent", format!("LiteForge/{}", app_ver))
        .header("Cache-Control", "no-cache")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(bytes) = resp.bytes().await {
                if let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) {
                    let mut entries: Vec<(String, String, String)> = Vec::new();
                    let mut core_toc_ver: Option<String> = None;
                    let mut has_modular_children = false;

                    for i in 0..archive.len() {
                        if let Ok(mut f) = archive.by_index(i) {
                            if f.is_dir() {
                                continue;
                            }
                            let p = Path::new(f.name());
                            let comps: Vec<String> = p
                                .components()
                                .filter_map(|c| c.as_os_str().to_str().map(str::to_string))
                                .collect();
                            if comps.len() == 2
                                && COMPANION_SUITE_FOLDERS.contains(&comps[0].as_str())
                            {
                                let mut s = String::new();
                                if f.read_to_string(&mut s).is_ok() {
                                    if comps[0] == "LiteForgeCompanion"
                                        && comps[1] == "LiteForgeCompanion.toc"
                                    {
                                        core_toc_ver = extract_toc_version(&s);
                                    }
                                    if comps[0] == "LiteForgeCompanion_Guide" {
                                        has_modular_children = true;
                                    }
                                    entries.push((comps[0].clone(), comps[1].clone(), s));
                                }
                            }
                        }
                    }

                    let remote_is_newer = core_toc_ver
                        .as_deref()
                        .map(|rv| crate::updater::is_newer_version(bundled_ver, rv))
                        .unwrap_or(false);

                    if has_modular_children && remote_is_newer {
                        for (folder, fname, body) in entries {
                            let dir = addons_root.join(&folder);
                            fs::create_dir_all(&dir).map_err(|e| {
                                format!("Failed creating {} folder: {}", folder, e)
                            })?;
                            let out = if fname.ends_with(".toc") {
                                stamp_toc_version(&body, &app_ver)
                            } else {
                                body
                            };
                            fs::write(dir.join(&fname), out).map_err(|e| {
                                format!("Failed writing {}/{}: {}", folder, fname, e)
                            })?;
                        }
                        let core_dir = addons_root.join("LiteForgeCompanion");
                        let _ = fs::remove_file(core_dir.join("LiteForgeGuideData.lua"));
                        let _ = fs::remove_file(core_dir.join("LiteForgeGuideSync.lua"));
                        return Ok(());
                    }
                }
            }
        }
    }

    write_bundled_companion_suite(addons_root, &app_ver)
}

/// Resolves all candidate `WTF/Account` roots for a WoW client, supporting both standard flavor roots
/// (`<client.path>/WTF/Account`) and custom folders pointing directly at `Interface/AddOns` or `Interface`.
pub(crate) fn client_wtf_account_roots(client: &WowClient) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut push_candidate = |p: PathBuf| {
        if p.is_dir() {
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if seen.insert(canon) {
                roots.push(p);
            }
        }
    };

    push_candidate(Path::new(&client.path).join("WTF").join("Account"));
    if let Some(via_addons) = Path::new(&client.addons_path)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("WTF").join("Account"))
    {
        push_candidate(via_addons);
    }
    let client_path = Path::new(&client.path);
    if client_path
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("interface"))
        .unwrap_or(false)
    {
        if let Some(parent) = client_path.parent() {
            push_candidate(parent.join("WTF").join("Account"));
        }
    }
    roots
}

/// If `LiteForgeCompanion` is already installed in `client`, automatically upgrades the modular
/// Core + 3 child addons whenever the bundled binary is newer or child folders are missing.
pub fn sync_installed_companion_if_needed(client: &WowClient) -> bool {
    let addons_root = Path::new(&client.addons_path);
    let dest = addons_root.join("LiteForgeCompanion");
    let toc_path = dest.join("LiteForgeCompanion.toc");
    if !toc_path.is_file() {
        return false;
    }
    let raw_toc = fs::read_to_string(&toc_path).unwrap_or_default();
    let installed_ver = extract_toc_version(&raw_toc);
    let has_lua = dest.join("LiteForgeCompanion.lua").is_file();
    let has_children = addons_root
        .join("LiteForgeCompanion_Cooldowns")
        .join("Cooldowns.lua")
        .is_file()
        && addons_root
            .join("LiteForgeCompanion_Guide")
            .join("Guide.lua")
            .is_file()
        && addons_root
            .join("LiteForgeCompanion_Codex")
            .join("Codex.lua")
            .is_file();
    let bundled_ver = env!("CARGO_PKG_VERSION");
    let needs_upgrade = !has_lua
        || !has_children
        || installed_ver
            .as_deref()
            .map(|iv| crate::updater::is_newer_version(iv, bundled_ver))
            .unwrap_or(true);

    if !needs_upgrade {
        return false;
    }
    let app_ver = ota_ui::active_ui_version();
    let _ = write_bundled_companion_suite(addons_root, &app_ver);
    true
}

pub fn read_tradeskill_cooldowns(client: &WowClient) -> TradeskillSnapshot {
    let companion_installed = Path::new(&client.addons_path)
        .join("LiteForgeCompanion")
        .join("LiteForgeCompanion.toc")
        .is_file();

    let mut characters: Vec<CharacterTradeskills> = Vec::new();
    let mut seen_files: HashSet<PathBuf> = HashSet::new();

    for account_root in client_wtf_account_roots(client) {
        for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy();
            if !fname.eq_ignore_ascii_case("LiteForgeCompanion.lua") {
                continue;
            }
            let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            if !seen_files.insert(canon) {
                continue;
            }
            let account = path
                .strip_prefix(&account_root)
                .ok()
                .and_then(|rel| rel.components().next())
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .unwrap_or_else(|| "Account".to_string());

            if let Ok(raw) = fs::read_to_string(path) {
                let mut parsed = parse_companion_lua(&raw, &account);
                characters.append(&mut parsed);
            }
        }
    }

    // Deduplicate same-character records where one has an empty/Unknown realm or older sync
    // (e.g. legacy " - Salve" alongside "Forever - Salve" on the same account).
    let mut deduped: std::collections::HashMap<(String, String, String), CharacterTradeskills> =
        std::collections::HashMap::new();
    for ch in characters {
        let realm_norm = ch.realm.trim().to_ascii_lowercase();
        let realm_bucket = if realm_norm.is_empty() || realm_norm == "unknown" {
            String::new()
        } else {
            realm_norm
        };
        let key = (
            ch.account.to_ascii_lowercase(),
            ch.name.trim().to_ascii_lowercase(),
            realm_bucket,
        );
        deduped
            .entry(key)
            .and_modify(|existing| {
                let ch_has_class = !ch.class_file.eq_ignore_ascii_case("unknown")
                    && !ch.class_file.trim().is_empty();
                let ex_has_class = !existing.class_file.eq_ignore_ascii_case("unknown")
                    && !existing.class_file.trim().is_empty();
                if (ch_has_class && !ex_has_class) || (ch_has_class == ex_has_class && ch.last_seen > existing.last_seen) {
                    *existing = ch.clone();
                }
            })
            .or_insert(ch);
    }
    // If an account+character has BOTH a real realm record AND an empty-realm record, drop the empty-realm ghost.
    let named_realm_chars: HashSet<(String, String)> = deduped
        .keys()
        .filter(|(_, _, r)| !r.is_empty())
        .map(|(a, n, _)| (a.clone(), n.clone()))
        .collect();
    characters = deduped
        .into_iter()
        .filter(|((a, n, r), _)| !r.is_empty() || !named_realm_chars.contains(&(a.clone(), n.clone())))
        .map(|(_, ch)| ch)
        .collect();

    // Deduplicate cooldowns per character by lowercased name (preferring active/highest readyAt),
    // then sort by soonest readyAt first
    for ch in &mut characters {
        let mut by_name: std::collections::HashMap<String, TradeskillCooldown> =
            std::collections::HashMap::new();
        for cd in ch.cooldowns.drain(..) {
            let k = cd.name.trim().to_ascii_lowercase();
            by_name
                .entry(k)
                .and_modify(|existing| {
                    if cd.ready_at > existing.ready_at {
                        *existing = cd.clone();
                    }
                })
                .or_insert(cd);
        }
        ch.cooldowns = by_name.into_values().collect();
        ch.cooldowns.sort_by(|a, b| {
            a.ready_at
                .cmp(&b.ready_at)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    // Keep characters with cooldowns first, then alphabetical
    characters.sort_by(|a, b| {
        b.cooldowns
            .is_empty()
            .cmp(&a.cooldowns.is_empty())
            .reverse()
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let has_data = characters.iter().any(|c| !c.cooldowns.is_empty());

    TradeskillSnapshot {
        companion_installed,
        has_data,
        characters,
    }
}

// --- Tiny, safe recursive-descent Lua table parser for SavedVariables ---

#[derive(Debug, Clone)]
pub(crate) enum LuaVal {
    Table(HashMap<String, LuaVal>),
    Str(String),
    Num(f64),
    Bool(bool),
}

impl LuaVal {
    pub(crate) fn as_table(&self) -> Option<&HashMap<String, LuaVal>> {
        match self {
            LuaVal::Table(m) => Some(m),
            _ => None,
        }
    }
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            LuaVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub(crate) fn as_u64(&self) -> Option<u64> {
        match self {
            LuaVal::Num(n) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }
    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            LuaVal::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            LuaVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else if b == b'-' && self.bytes.get(self.pos + 1) == Some(&b'-') {
                // Skip Lua line comment
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_string(&mut self) -> Option<String> {
        self.skip_ws();
        let quote = *self.bytes.get(self.pos)?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        self.pos += 1;
        let mut out = Vec::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == quote {
                return Some(String::from_utf8_lossy(&out).into_owned());
            }
            if b == b'\\' && self.pos < self.bytes.len() {
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    other => out.push(other),
                }
            } else {
                out.push(b);
            }
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn parse_number(&mut self) -> Option<f64> {
        self.skip_ws();
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || b == b'.' || b == b'e' || b == b'E' || b == b'+' || b == b'-'
            {
                if (b == b'+' || b == b'-') && self.pos > start {
                    let prev = self.bytes[self.pos - 1];
                    if prev != b'e' && prev != b'E' {
                        break;
                    }
                }
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        slice.parse::<f64>().ok()
    }

    fn parse_ident(&mut self) -> Option<String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()
            .map(|s| s.to_string())
    }

    fn parse_val(&mut self) -> Option<LuaVal> {
        let b = self.peek()?;
        match b {
            b'{' => self.parse_table(),
            b'"' | b'\'' => self.parse_string().map(LuaVal::Str),
            b'0'..=b'9' | b'-' => self.parse_number().map(LuaVal::Num),
            _ => {
                let ident = self.parse_ident()?;
                match ident.as_str() {
                    "true" => Some(LuaVal::Bool(true)),
                    "false" => Some(LuaVal::Bool(false)),
                    _ => None,
                }
            }
        }
    }

    fn parse_table(&mut self) -> Option<LuaVal> {
        if self.peek()? != b'{' {
            return None;
        }
        self.pos += 1;
        let mut map = HashMap::new();
        let mut array_idx = 1usize;

        loop {
            let b = self.peek()?;
            if b == b'}' {
                self.pos += 1;
                break;
            }
            if b == b',' || b == b';' {
                self.pos += 1;
                continue;
            }

            let key = if b == b'[' {
                self.pos += 1;
                let k = match self.peek()? {
                    b'"' | b'\'' => self.parse_string()?,
                    _ => self.parse_number().map(|n| (n as i64).to_string())?,
                };
                if self.peek()? == b']' {
                    self.pos += 1;
                }
                if self.peek()? == b'=' {
                    self.pos += 1;
                }
                k
            } else if b.is_ascii_alphabetic() || b == b'_' {
                let saved = self.pos;
                let ident = self.parse_ident()?;
                if self.peek() == Some(b'=') {
                    self.pos += 1;
                    ident
                } else {
                    self.pos = saved;
                    let k = array_idx.to_string();
                    array_idx += 1;
                    k
                }
            } else {
                let k = array_idx.to_string();
                array_idx += 1;
                k
            };

            if let Some(val) = self.parse_val() {
                map.insert(key, val);
            } else {
                break;
            }
        }

        Some(LuaVal::Table(map))
    }
}

pub(crate) fn parse_lua_global_table(raw: &str, global_name: &str) -> Option<HashMap<String, LuaVal>> {
    let idx = raw.find(global_name)?;
    let after = &raw[idx + global_name.len()..];
    let eq = after.find('=')?;
    let mut parser = Parser::new(&after[eq + 1..]);
    match parser.parse_val()? {
        LuaVal::Table(m) => Some(m),
        _ => None,
    }
}

pub fn parse_companion_lua(raw: &str, account: &str) -> Vec<CharacterTradeskills> {
    let Some(root_tbl) = parse_lua_global_table(raw, "LiteForgeCompanionDB") else {
        return Vec::new();
    };
    let Some(chars_tbl) = root_tbl.get("characters").and_then(|v| v.as_table()) else {
        return Vec::new();
    };

    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut out = Vec::new();
    for (char_key, val) in chars_tbl {
        let Some(c_tbl) = val.as_table() else {
            continue;
        };
        let name = c_tbl
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(char_key)
            .to_string();
        let realm = c_tbl
            .get("realm")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        if name.trim().is_empty()
            || name.eq_ignore_ascii_case("unknown")
            || char_key.ends_with(" - Unknown")
            || char_key.starts_with("Unknown - ")
            || realm.eq_ignore_ascii_case("unknown")
        {
            continue;
        }
        let class_file = c_tbl
            .get("class")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        let level = c_tbl
            .get("level")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let last_seen = c_tbl
            .get("lastSeen")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        // If armory.professions was captured for this character, cross-check each cooldown's
        // profession against the character's actual learned professions so dropped or leaked
        // professions are immediately filtered out even before the next in-game login.
        let mut learned_profs: HashSet<String> = HashSet::new();
        if let Some(prof_tbl) = c_tbl
            .get("armory")
            .and_then(|v| v.as_table())
            .and_then(|a| a.get("professions"))
            .and_then(|v| v.as_table())
        {
            for p_val in prof_tbl.values() {
                if let Some(p_name) = p_val
                    .as_table()
                    .and_then(|t| t.get("name"))
                    .and_then(|v| v.as_str())
                {
                    let low = p_name.trim().to_ascii_lowercase();
                    if !low.is_empty() {
                        learned_profs.insert(low);
                    }
                }
            }
        }
        const KNOWN_PROFS: &[&str] = &[
            "alchemy",
            "blacksmithing",
            "enchanting",
            "engineering",
            "herbalism",
            "inscription",
            "jewelcrafting",
            "leatherworking",
            "mining",
            "skinning",
            "tailoring",
            "cooking",
            "first aid",
            "fishing",
            "archaeology",
        ];

        let mut cooldowns = Vec::new();
        if let Some(cds_tbl) = c_tbl.get("cooldowns").and_then(|v| v.as_table()) {
            for (cd_key, cd_val) in cds_tbl {
                let Some(t) = cd_val.as_table() else {
                    continue;
                };
                let cd_name = t
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or(cd_key)
                    .to_string();
                let profession = t
                    .get("profession")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Trade Skill")
                    .to_string();
                let prof_low = profession.trim().to_ascii_lowercase();
                if !learned_profs.is_empty()
                    && KNOWN_PROFS.contains(&prof_low.as_str())
                    && !learned_profs.contains(&prof_low)
                {
                    continue;
                }
                let raw_ready_at = t.get("readyAt").and_then(|v| v.as_u64()).unwrap_or(0);
                let duration = t
                    .get("duration")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    .min(MAX_COOLDOWN_SECS);
                let recorded_at = t.get("recordedAt").and_then(|v| v.as_u64()).unwrap_or(0);
                let ref_time = if recorded_at > 0 {
                    recorded_at
                } else if last_seen > 0 {
                    last_seen
                } else {
                    now_unix
                };
                let ready_at = sanitize_ready_at(raw_ready_at, ref_time);
                if ready_at > 0 {
                    cooldowns.push(TradeskillCooldown {
                        id: cd_key.clone(),
                        name: cd_name,
                        profession,
                        ready_at,
                        duration,
                        recorded_at,
                    });
                }
            }
        }

        out.push(CharacterTradeskills {
            key: char_key.clone(),
            name,
            realm,
            class_file,
            level,
            account: account.to_string(),
            last_seen,
            cooldowns,
        });
    }
    out
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LootCouncilAward {
    pub item_id: i64,
    pub item_name: String,
    pub boss_name: String,
    pub awarded_to: String,
    pub response: String,
    pub note: String,
    pub awarded_by: String,
    pub realm: String,
    pub ts: i64,
}

impl LootCouncilAward {
    fn dedup_key(&self) -> String {
        let mut h = Sha256::new();
        h.update(format!(
            "{}|{}|{}|{}|{}",
            self.item_id, self.item_name, self.awarded_to, self.realm, self.ts
        ));
        format!("{:x}", h.finalize())
    }
}

pub fn parse_loot_council_awards(raw: &str) -> Vec<LootCouncilAward> {
    let Some(root) = parse_lua_global_table(raw, "LiteForgeCompanionDB") else {
        return Vec::new();
    };
    let Some(lc) = root.get("lootCouncil").and_then(|v| v.as_table()) else {
        return Vec::new();
    };
    let Some(awards) = lc.get("awards").and_then(|v| v.as_table()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in awards.values() {
        let Some(t) = entry.as_table() else {
            continue;
        };
        let item_name = t
            .get("itemName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let awarded_to = t
            .get("awardedTo")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if item_name.is_empty() || awarded_to.is_empty() {
            continue;
        }
        let item_id = t.get("itemId").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
        let boss_name = t
            .get("bossName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let response = t
            .get("response")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let note = t
            .get("note")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let awarded_by = t
            .get("awardedBy")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let realm = t
            .get("realm")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let ts = t.get("ts").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
        out.push(LootCouncilAward {
            item_id: item_id.max(0),
            item_name,
            boss_name,
            awarded_to,
            response,
            note,
            awarded_by,
            realm,
            ts,
        });
    }
    out.sort_by_key(|a| a.ts);
    out
}

pub fn read_loot_council_awards(client: &WowClient) -> Vec<LootCouncilAward> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for account_dir in client_wtf_account_roots(client) {
        let sv_dir = account_dir.join("SavedVariables");
        if !sv_dir.is_dir() {
            continue;
        }
        let sv_file = sv_dir.join("LiteForgeCompanion.lua");
        let Ok(raw) = fs::read_to_string(&sv_file) else {
            continue;
        };
        for award in parse_loot_council_awards(&raw) {
            if seen.insert(award.dedup_key()) {
                out.push(award);
            }
        }
    }
    out
}

fn loot_council_sync_state_path(store: &Store) -> PathBuf {
    store.data_dir().join("loot_council_synced.json")
}

fn load_synced_loot_keys(store: &Store) -> HashSet<String> {
    let path = loot_council_sync_state_path(store);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn save_synced_loot_keys(store: &Store, keys: &HashSet<String>) {
    let path = loot_council_sync_state_path(store);
    let mut list: Vec<&String> = keys.iter().collect();
    list.sort();
    // Cap history so state file stays tiny
    if list.len() > 2000 {
        list = list.split_off(list.len() - 2000);
    }
    if let Ok(json) = serde_json::to_string(&list) {
        let _ = fs::write(path, json);
    }
}

/// Syncs unsent `LiteForgeCompanionDB.lootCouncil.awards` to the authenticated user's
/// matching guild via `POST /api/v1/guilds/{id}/loot-awards`. Leaves awards on local disk
/// until the user signs in with Battle.net and belongs to a guild.
pub async fn sync_loot_council_awards(
    http: &Client,
    store: &Store,
    client: &WowClient,
) -> Result<usize, String> {
    let cfg = store.load_config();
    let Some(sess) = cfg.auth_session.filter(|s| !s.token.trim().is_empty()) else {
        return Ok(0);
    };
    let awards = read_loot_council_awards(client);
    if awards.is_empty() {
        return Ok(0);
    }
    let mut synced = load_synced_loot_keys(store);
    let pending: Vec<LootCouncilAward> = awards
        .into_iter()
        .filter(|a| !synced.contains(&a.dedup_key()))
        .collect();
    if pending.is_empty() {
        return Ok(0);
    }

    let server_url = cfg
        .market_server_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_MARKET_SERVER_URL)
        .trim_end_matches('/');

    let guilds_resp = http
        .get(format!("{server_url}/api/v1/guilds"))
        .bearer_auth(&sess.token)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch guilds for loot council sync: {e}"))?;
    if !guilds_resp.status().is_success() {
        return Ok(0);
    }
    let guilds_json: serde_json::Value = guilds_resp
        .json()
        .await
        .map_err(|e| format!("Invalid guilds JSON: {e}"))?;
    let Some(guilds) = guilds_json.get("guilds").and_then(|v| v.as_array()) else {
        return Ok(0);
    };
    if guilds.is_empty() {
        return Ok(0);
    }

    let mut uploaded = 0usize;
    for award in pending {
        let award_scope =
            crate::game_scope::GameScope::from_client(client.flavor, &cfg.market_region, "", &award.realm);
        let parsed_guilds: Vec<(i64, crate::game_scope::GameScope)> = guilds
            .iter()
            .filter_map(|g| {
                let id = g.get("id")?.as_i64()?;
                let gf = g.get("flavor").and_then(|v| v.as_str()).unwrap_or("");
                let grs = g.get("ruleset").and_then(|v| v.as_str()).unwrap_or("");
                let grlm = g.get("realm").and_then(|v| v.as_str()).unwrap_or("");
                Some((
                    id,
                    crate::game_scope::GameScope::from_parts(gf, &cfg.market_region, grs, grlm),
                ))
            })
            .collect();
        let target_guild_id = parsed_guilds
            .iter()
            .find(|(_, gs)| gs.matches_partition(&award_scope))
            .or_else(|| parsed_guilds.iter().find(|(_, gs)| gs.flavor == award_scope.flavor))
            .or_else(|| parsed_guilds.first())
            .map(|(id, _)| *id);

        let Some(guild_id) = target_guild_id else {
            continue;
        };
        let payload = serde_json::json!({
            "item_id": award.item_id,
            "item_name": award.item_name,
            "boss_name": award.boss_name,
            "awarded_to": award.awarded_to,
            "response": award.response,
            "note": award.note,
            "awarded_at": award.ts,
        });
        let resp = http
            .post(format!("{server_url}/api/v1/guilds/{guild_id}/loot-awards"))
            .bearer_auth(&sess.token)
            .json(&payload)
            .send()
            .await;
        if let Ok(r) = resp {
            if r.status().is_success() {
                synced.insert(award.dedup_key());
                uploaded += 1;
            }
        }
    }
    if uploaded > 0 {
        save_synced_loot_keys(store, &synced);
    }
    Ok(uploaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_companion_saved_variables_lua() {
        let sample = r#"
LiteForgeCompanionDB = {
  ["schemaVersion"] = 1,
  ["characters"] = {
    ["Area 52 - Thrall"] = {
      ["name"] = "Thrall",
      ["realm"] = "Area 52",
      ["class"] = "SHAMAN",
      ["level"] = 80,
      ["lastSeen"] = 1765000000,
      ["cooldowns"] = {
        ["spell:114780"] = {
          ["name"] = "Transmute: Living Steel",
          ["profession"] = "Alchemy",
          ["readyAt"] = 1765086400,
          ["duration"] = 86400,
          ["recordedAt"] = 1765000000,
        },
        ["item:15846"] = {
          ["name"] = "Salt Shaker",
          ["profession"] = "Leatherworking",
          ["readyAt"] = 1765259200,
          ["duration"] = 259200,
          ["recordedAt"] = 1765000000,
        },
      },
    },
  },
}
"#;
        let chars = parse_companion_lua(sample, "12345#1");
        assert_eq!(chars.len(), 1);
        assert_eq!(chars[0].name, "Thrall");
        assert_eq!(chars[0].class_file, "SHAMAN");
        assert_eq!(chars[0].cooldowns.len(), 2);
        assert!(chars[0]
            .cooldowns
            .iter()
            .any(|c| c.name == "Transmute: Living Steel" && c.profession == "Alchemy"));
    }

    #[test]
    fn heals_uint32_wrapped_ready_timestamps_and_skips_unknown_chars() {
        let last_seen = 1_797_400_000u64;
        let true_arcanite_ready = last_seen + 108_000; // 30h remaining
        let wrapped_arcanite_ready = true_arcanite_ready + UINT32_WRAP_SECS; // +49.71d bug
        let bogus_far_future = last_seen + 99_999_999;

        let sample = format!(
            r#"
LiteForgeCompanionDB = {{
  ["schemaVersion"] = 1,
  ["characters"] = {{
    ["Forever - Unknown"] = {{
      ["name"] = "Unknown",
      ["realm"] = "Forever",
      ["lastSeen"] = {last_seen},
      ["cooldowns"] = {{
        ["cd:mooncloth"] = {{ ["name"] = "Mooncloth", ["profession"] = "Tailoring", ["readyAt"] = {true_arcanite_ready} }},
      }},
    }},
    ["Forever - Ärthas"] = {{
      ["name"] = "Ärthas",
      ["realm"] = "Forever",
      ["class"] = "PALADIN",
      ["level"] = 60,
      ["lastSeen"] = {last_seen},
      ["cooldowns"] = {{
        ["cd:transmute: arcanite"] = {{
          ["name"] = "Transmute: Arcanite",
          ["profession"] = "Alchemy",
          ["readyAt"] = {wrapped_arcanite_ready},
        }},
        ["cd:mooncloth"] = {{
          ["name"] = "Mooncloth",
          ["profession"] = "Tailoring",
          ["readyAt"] = {bogus_far_future},
        }},
      }},
    }},
  }},
}}
"#
        );

        let chars = parse_companion_lua(&sample, "ACC1");
        assert_eq!(chars.len(), 1);
        assert_eq!(chars[0].name, "Ärthas");

        let arcanite = chars[0]
            .cooldowns
            .iter()
            .find(|c| c.name == "Transmute: Arcanite")
            .expect("Arcanite present");
        assert_eq!(arcanite.ready_at, true_arcanite_ready);

        let mooncloth = chars[0]
            .cooldowns
            .iter()
            .find(|c| c.name == "Mooncloth")
            .expect("Mooncloth present");
        assert_eq!(mooncloth.ready_at, last_seen);
    }

    #[test]
    fn filters_unknown_realm_ghosts_and_dropped_profession_cooldowns() {
        let sample = r#"
LiteForgeCompanionDB = {
  ["schemaVersion"] = 3,
  ["characters"] = {
    ["Unknown - Salve"] = {
      ["name"] = "Salve",
      ["realm"] = "Unknown",
      ["class"] = "UNKNOWN",
      ["level"] = 30,
      ["lastSeen"] = 1797960000,
      ["cooldowns"] = {
        ["cd:salt shaker"] = { ["name"] = "Salt Shaker", ["profession"] = "Leatherworking", ["readyAt"] = 1797950000 },
        ["cd:transmute: arcanite"] = { ["name"] = "Transmute: Arcanite", ["profession"] = "Alchemy", ["readyAt"] = 1797950000 },
      },
    },
    ["Forever - Salve"] = {
      ["name"] = "Salve",
      ["realm"] = "Forever",
      ["class"] = "DRUID",
      ["level"] = 60,
      ["lastSeen"] = 1797965000,
      ["armory"] = {
        ["professions"] = {
          [1] = { ["name"] = "Herbalism", ["rank"] = 300, ["maxRank"] = 300 },
          [2] = { ["name"] = "Alchemy", ["rank"] = 300, ["maxRank"] = 300 },
        },
      },
      ["cooldowns"] = {
        ["cd:salt shaker"] = { ["name"] = "Salt Shaker", ["profession"] = "Leatherworking", ["readyAt"] = 1797950000 },
        ["cd:transmute: arcanite"] = { ["name"] = "Transmute: Arcanite", ["profession"] = "Alchemy", ["readyAt"] = 1797960000 },
      },
    },
  },
}
"#;
        let chars = parse_companion_lua(sample, "ACC1");
        assert_eq!(chars.len(), 1);
        assert_eq!(chars[0].name, "Salve");
        assert_eq!(chars[0].realm, "Forever");
        assert_eq!(chars[0].class_file, "DRUID");
        // Salt Shaker (Leatherworking) was dropped and must be pruned; Alchemy stays
        assert_eq!(chars[0].cooldowns.len(), 1);
        assert_eq!(chars[0].cooldowns[0].name, "Transmute: Arcanite");
    }

    #[test]
    fn parses_loot_council_awards_from_saved_variables() {
        let sample = r#"
LiteForgeCompanionDB = {
  ["schemaVersion"] = 3,
  ["lootCouncil"] = {
    ["awards"] = {
      [1] = {
        ["itemId"] = 19019,
        ["itemName"] = "Thunderfury, Blessed Blade of the Windseeker",
        ["bossName"] = "Garr",
        ["awardedTo"] = "Maintank",
        ["response"] = "BIS",
        ["note"] = "Main tank prio",
        ["awardedBy"] = "Raidlead",
        ["realm"] = "Crusader Strike",
        ["ts"] = 1765001234,
      },
    },
  },
}
"#;
        let awards = parse_loot_council_awards(sample);
        assert_eq!(awards.len(), 1);
        assert_eq!(awards[0].item_id, 19019);
        assert_eq!(awards[0].awarded_to, "Maintank");
        assert_eq!(awards[0].response, "BIS");
        assert_eq!(awards[0].ts, 1765001234);
    }
}
