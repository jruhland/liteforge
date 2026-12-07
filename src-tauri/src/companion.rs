use crate::models::{CharacterTradeskills, TradeskillCooldown, TradeskillSnapshot, WowClient};
use crate::ota_ui;
use reqwest::Client;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use walkdir::WalkDir;

const COMPANION_TOC: &str =
    include_str!("../../addon/LiteForgeCompanion/LiteForgeCompanion.toc");
const COMPANION_LUA: &str =
    include_str!("../../addon/LiteForgeCompanion/LiteForgeCompanion.lua");
const COMPANION_ZIP_URL: &str =
    "https://github.com/jruhland/liteforge/releases/latest/download/LiteForgeCompanion.zip";

fn stamp_toc_version(toc: &str, version: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = toc
        .lines()
        .map(|line| {
            if line.starts_with("## Version:") {
                found = true;
                format!("## Version: {}", version)
            } else {
                line.to_string()
            }
        })
        .collect();
    if !found {
        lines.insert(0, format!("## Version: {}", version));
    }
    lines.join("\n") + "\n"
}

pub async fn install_companion_addon(http: &Client, client: &WowClient) -> Result<(), String> {
    let dest = Path::new(&client.addons_path).join("LiteForgeCompanion");
    fs::create_dir_all(&dest)
        .map_err(|e| format!("Failed creating LiteForgeCompanion folder: {}", e))?;

    let app_ver = ota_ui::active_ui_version();

    // Try pulling the latest Companion addon zip from GitHub Releases (allows 20s OTA companion updates);
    // fall back seamlessly to the compile-time embedded copy if offline.
    if let Ok(resp) = http
        .get(COMPANION_ZIP_URL)
        .header("User-Agent", format!("LiteForge/{}", app_ver))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(bytes) = resp.bytes().await {
                if let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(&bytes)) {
                    let mut got_lua = false;
                    let mut toc_text: Option<String> = None;
                    let mut lua_text: Option<String> = None;
                    for i in 0..archive.len() {
                        if let Ok(mut f) = archive.by_index(i) {
                            let fname = Path::new(f.name())
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("");
                            if fname == "LiteForgeCompanion.toc" {
                                let mut s = String::new();
                                if f.read_to_string(&mut s).is_ok() {
                                    toc_text = Some(s);
                                }
                            } else if fname == "LiteForgeCompanion.lua" {
                                let mut s = String::new();
                                if f.read_to_string(&mut s).is_ok() {
                                    lua_text = Some(s);
                                    got_lua = true;
                                }
                            }
                        }
                    }
                    if got_lua {
                        let toc = stamp_toc_version(
                            toc_text.as_deref().unwrap_or(COMPANION_TOC),
                            &app_ver,
                        );
                        fs::write(dest.join("LiteForgeCompanion.toc"), toc)
                            .map_err(|e| format!("Failed writing LiteForgeCompanion.toc: {}", e))?;
                        fs::write(dest.join("LiteForgeCompanion.lua"), lua_text.unwrap())
                            .map_err(|e| format!("Failed writing LiteForgeCompanion.lua: {}", e))?;
                        return Ok(());
                    }
                }
            }
        }
    }

    let toc = stamp_toc_version(COMPANION_TOC, &app_ver);
    fs::write(dest.join("LiteForgeCompanion.toc"), toc)
        .map_err(|e| format!("Failed writing LiteForgeCompanion.toc: {}", e))?;
    fs::write(dest.join("LiteForgeCompanion.lua"), COMPANION_LUA)
        .map_err(|e| format!("Failed writing LiteForgeCompanion.lua: {}", e))?;
    Ok(())
}

pub fn read_tradeskill_cooldowns(client: &WowClient) -> TradeskillSnapshot {
    let companion_installed = Path::new(&client.addons_path)
        .join("LiteForgeCompanion")
        .join("LiteForgeCompanion.toc")
        .is_file();

    let account_root = Path::new(&client.path).join("WTF").join("Account");
    let mut characters: Vec<CharacterTradeskills> = Vec::new();

    if account_root.is_dir() {
        for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy();
            if !fname.eq_ignore_ascii_case("LiteForgeCompanion.lua") {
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
enum LuaVal {
    Table(HashMap<String, LuaVal>),
    Str(String),
    Num(f64),
    #[allow(dead_code)]
    Bool(bool),
}

impl LuaVal {
    fn as_table(&self) -> Option<&HashMap<String, LuaVal>> {
        match self {
            LuaVal::Table(m) => Some(m),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            LuaVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    fn as_u64(&self) -> Option<u64> {
        match self {
            LuaVal::Num(n) if *n >= 0.0 => Some(*n as u64),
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
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == quote {
                return Some(out);
            }
            if b == b'\\' && self.pos < self.bytes.len() {
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => out.push(other as char),
                }
            } else {
                out.push(b as char);
            }
        }
        Some(out)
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

pub fn parse_companion_lua(raw: &str, account: &str) -> Vec<CharacterTradeskills> {
    let Some(idx) = raw.find("LiteForgeCompanionDB") else {
        return Vec::new();
    };
    let after = &raw[idx..];
    let Some(eq) = after.find('=') else {
        return Vec::new();
    };
    let mut parser = Parser::new(&after[eq + 1..]);
    let Some(root) = parser.parse_val() else {
        return Vec::new();
    };
    let Some(root_tbl) = root.as_table() else {
        return Vec::new();
    };
    let Some(chars_tbl) = root_tbl.get("characters").and_then(|v| v.as_table()) else {
        return Vec::new();
    };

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
            .to_string();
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
                let ready_at = t.get("readyAt").and_then(|v| v.as_u64()).unwrap_or(0);
                let duration = t.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
                let recorded_at = t.get("recordedAt").and_then(|v| v.as_u64()).unwrap_or(0);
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
}
