use crate::models::{
    AllMarketSearchResult, CooldownProfit, ItemCandlesResponse, LiteForgeAuthSession,
    MarketAutoSyncResult, MarketItemTrend, MarketListItem, MarketPricePoint, MarketSnapshot,
    MarketSyncResult, OhlcCandle, WowClient, WowFlavor,
};
use flate2::{write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const AUCTIONATOR_EPOCH_SECS: i64 = 1_577_836_800;
const REMOTE_MARKET_TTL: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedMarketItem {
    id: u32,
    c: u64,
    a7: u64,
    a30: u64,
    mn: u64,
    mx: u64,
    pct: f64,
    sig: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    q: Option<u32>,
    #[serde(default)]
    h: Vec<(u32, u64)>,
    /// Daily (day, low_copper, high_copper) for OHLC candlestick charts & server upload
    #[serde(default)]
    hl: Vec<(u32, u64, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MarketCacheFile {
    /// Fingerprint of all source SavedVariables files (Auctionator + Auctioneer)
    source_path: String,
    #[serde(default)]
    source_sha256: String,
    mtime: u64,
    file_size: u64,
    realms: Vec<String>,
    by_realm: HashMap<String, Vec<CachedMarketItem>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteRealmEntry {
    region: String,
    ruleset: String,
    realm: String,
    item_count: usize,
    last_updated: u64,
    is_full_dump: bool,
    #[serde(default)]
    queried_ids: HashSet<u32>,
    items: Vec<CachedMarketItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RemoteFlavorCache {
    server_url: String,
    flavor: String,
    #[serde(default)]
    all_realm_names: Vec<String>,
    realms: Vec<RemoteRealmEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClientUploadRecord {
    file_sha256: String,
    #[serde(default)]
    realm_hashes: HashMap<String, String>,
    server_url: String,
    region: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    uploader_battletag: Option<String>,
    last_uploaded_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedMarketUploadState {
    #[serde(default)]
    clients: HashMap<String, ClientUploadRecord>,
}

static MEM_MARKET_CACHE: OnceLock<Mutex<HashMap<String, MarketCacheFile>>> = OnceLock::new();
static MEM_REMOTE_CACHE: OnceLock<Mutex<HashMap<String, (Instant, RemoteFlavorCache)>>> =
    OnceLock::new();
static MEM_NAME_CACHE: OnceLock<Mutex<Option<HashMap<u32, String>>>> = OnceLock::new();
static AUTO_SYNC_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn auto_sync_lock() -> &'static tokio::sync::Mutex<()> {
    AUTO_SYNC_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn mem_market_cache() -> &'static Mutex<HashMap<String, MarketCacheFile>> {
    MEM_MARKET_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mem_remote_cache() -> &'static Mutex<HashMap<String, (Instant, RemoteFlavorCache)>> {
    MEM_REMOTE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mem_name_cache() -> &'static Mutex<Option<HashMap<u32, String>>> {
    MEM_NAME_CACHE.get_or_init(|| Mutex::new(None))
}

fn load_item_name_cache(cache_dir: &Path) -> HashMap<u32, String> {
    if let Ok(guard) = mem_name_cache().lock() {
        if let Some(ref map) = *guard {
            return map.clone();
        }
    }
    let path = cache_dir.join("item-names-cache.json");
    let map: HashMap<u32, String> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Ok(mut guard) = mem_name_cache().lock() {
        *guard = Some(map.clone());
    }
    map
}

fn merge_into_item_name_cache(cache_dir: &Path, new_entries: &HashMap<u32, String>) {
    if new_entries.is_empty() {
        return;
    }
    let mut map = load_item_name_cache(cache_dir);
    let mut changed = false;
    for (&id, name) in new_entries {
        if !name.trim().is_empty() && map.get(&id) != Some(name) {
            map.insert(id, name.clone());
            changed = true;
        }
    }
    if changed {
        if let Ok(mut guard) = mem_name_cache().lock() {
            *guard = Some(map.clone());
        }
        let _ = fs::create_dir_all(cache_dir);
        if let Ok(json) = serde_json::to_string(&map) {
            let _ = fs::write(cache_dir.join("item-names-cache.json"), json);
        }
    }
}

fn lookup_item_name(id: u32, name_cache: &HashMap<u32, String>) -> (String, &'static str) {
    if let Some(def) = FOREVER_ITEMS.iter().find(|d| d.id == id) {
        return (def.name.to_string(), def.category);
    }
    if let Some(def) = EXTRA_CLASSIC_CATALOG.iter().find(|d| d.id == id) {
        return (def.name.to_string(), def.category);
    }
    if let Some(name) = name_cache.get(&id) {
        return (name.clone(), "AH");
    }
    (format!("Item #{}", id), "AH")
}

fn cached_item_to_trend(
    item: &CachedMarketItem,
    name: String,
    category: String,
) -> MarketItemTrend {
    MarketItemTrend {
        item_id: item.id,
        name,
        category,
        current_copper: item.c,
        avg_7d_copper: item.a7,
        avg_30d_copper: item.a30,
        min_30d_copper: item.mn,
        max_30d_copper: item.mx,
        pct_vs_avg: item.pct,
        signal: item.sig.clone(),
        available_qty: item.q,
        history: item
            .h
            .iter()
            .map(|&(day, copper)| MarketPricePoint { day, copper })
            .collect(),
    }
}

fn build_cached_item(id: u32, rec: &RawItemRecord) -> CachedMarketItem {
    let mut pts = rec.history.clone();
    pts.sort_by_key(|(d, _)| *d);
    if pts.len() > 30 {
        pts = pts[pts.len() - 30..].to_vec();
    }
    let current = if rec.current > 0 {
        rec.current
    } else {
        pts.last().map(|(_, p)| *p).unwrap_or(0)
    };
    let avg_30d = if pts.is_empty() {
        current
    } else {
        pts.iter().map(|(_, p)| *p).sum::<u64>() / (pts.len() as u64)
    };
    let last_7 = if pts.len() > 7 {
        &pts[pts.len() - 7..]
    } else {
        &pts[..]
    };
    let avg_7d = if last_7.is_empty() {
        current
    } else {
        last_7.iter().map(|(_, p)| *p).sum::<u64>() / (last_7.len() as u64)
    };
    let min_30d = pts.iter().map(|(_, p)| *p).min().unwrap_or(current);
    let max_30d = pts.iter().map(|(_, p)| *p).max().unwrap_or(current);
    let pct_vs_avg = if avg_30d > 0 {
        (((current as f64) - (avg_30d as f64)) / (avg_30d as f64)) * 100.0
    } else {
        0.0
    };
    let sig = if pct_vs_avg <= -10.0 {
        "buy"
    } else if pct_vs_avg >= 15.0 {
        "sell"
    } else {
        "fair"
    };
    let mut hl = rec.history_lh.clone();
    hl.sort_by_key(|(d, _, _)| *d);
    if hl.len() > 90 {
        hl = hl[hl.len() - 90..].to_vec();
    }
    CachedMarketItem {
        id,
        c: current,
        a7: avg_7d,
        a30: avg_30d,
        mn: min_30d,
        mx: max_30d,
        pct: (pct_vs_avg * 10.0).round() / 10.0,
        sig: sig.to_string(),
        q: rec.available,
        h: pts,
        hl,
    }
}

#[derive(Debug, Clone)]
struct AhSourceFile {
    kind: AhSourceKind,
    path: std::path::PathBuf,
    mtime: u64,
    size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AhSourceKind {
    Auctionator,
    AucStatSimple,
    AucStatStdDev,
}

fn find_all_ah_source_files(client: &WowClient) -> Vec<AhSourceFile> {
    let mut candidate_roots: Vec<PathBuf> = Vec::new();
    let direct = Path::new(&client.path).join("WTF").join("Account");
    if direct.is_dir() {
        candidate_roots.push(direct);
    }
    if let Some(via_addons) = Path::new(&client.addons_path)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("WTF").join("Account"))
    {
        if via_addons.is_dir() && !candidate_roots.contains(&via_addons) {
            candidate_roots.push(via_addons);
        }
    }
    if candidate_roots.is_empty() {
        return Vec::new();
    }

    let mut seen_paths = HashSet::new();
    let mut files = Vec::new();
    for account_root in candidate_roots {
        for entry in WalkDir::new(&account_root).max_depth(6).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy();
            let kind = if fname.eq_ignore_ascii_case("Auctionator.lua") {
                AhSourceKind::Auctionator
            } else if fname.eq_ignore_ascii_case("Auc-Stat-Simple.lua") {
                AhSourceKind::AucStatSimple
            } else if fname.eq_ignore_ascii_case("Auc-Stat-StdDev.lua") {
                AhSourceKind::AucStatStdDev
            } else {
                continue;
            };
            if !seen_paths.insert(path.to_path_buf()) {
                continue;
            }
            let meta = entry.metadata().ok();
            let mtime = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            if size < 32 {
                continue;
            }
            files.push(AhSourceFile {
                kind,
                path: path.to_path_buf(),
                mtime,
                size,
            });
        }
    }
    // Sort oldest -> newest so newer scans win when merging overlapping items
    files.sort_by_key(|f| (f.mtime, f.size));
    files
}

/// Normalize realm keys across Auctionator ("Whitemane Alliance", "Whitemane-Alliance")
/// and Auctioneer ("Whitemane" + "Alliance", "Whitemane-Alliance") into a single canonical key.
fn normalize_realm_key(raw_realm: &str, faction: Option<&str>) -> String {
    let r = raw_realm.trim();
    if let Some(f) = faction.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let f_cap = match f.to_ascii_lowercase().as_str() {
            "alliance" => "Alliance",
            "horde" => "Horde",
            "neutral" => "Neutral",
            _ => f,
        };
        if r.to_ascii_lowercase().ends_with(&f_cap.to_ascii_lowercase()) {
            return r.replace(' ', "-");
        }
        return format!("{}-{}", r, f_cap);
    }
    for suffix in [" Alliance", " Horde", " Neutral"] {
        if r.len() > suffix.len()
            && r[r.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
        {
            let base = r[..r.len() - suffix.len()].trim();
            let fac = suffix.trim();
            return format!("{}-{}", base, fac);
        }
    }
    r.to_string()
}

fn find_global_lua_table<'a>(raw: &'a str, var_name: &str) -> Option<&'a str> {
    let mut search_from = 0usize;
    while let Some(rel) = raw[search_from..].find(var_name) {
        let idx = search_from + rel;
        let at_line_start = idx == 0 || matches!(raw.as_bytes()[idx - 1], b'\n' | b'\r');
        let after = &raw[idx + var_name.len()..];
        let trimmed = after.trim_start_matches([' ', '\t']);
        if at_line_start && trimmed.starts_with('=') {
            return Some(&trimmed[1..]);
        }
        search_from = idx + var_name.len();
    }
    None
}

/// Returns `(item_id, is_plain_base_key)`.
/// Plain numeric keys (`"12360"`) represent exact base items; `"g:<id>:..."` / `"gr:<id>:..."`
/// represent gear/enchant variants and fold using minimum price without overwriting an exact base key.
fn parse_auctionator_item_key_with_kind(
    item_key: &str,
    name_to_id: &HashMap<String, u32>,
) -> Option<(u32, bool)> {
    let trimmed = item_key.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("p:")
        || trimmed.starts_with("__")
        || trimmed == "version"
        || trimmed == "serialized"
    {
        return None;
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(id) = trimmed.parse::<u32>() {
            if id > 0 {
                return Some((id, true));
            }
        }
    }
    let stripped = trimmed
        .strip_prefix("gr:")
        .or_else(|| trimmed.strip_prefix("g:"))
        .or_else(|| trimmed.strip_prefix("s:"))
        .or_else(|| trimmed.strip_prefix("i:"))
        .or_else(|| trimmed.strip_prefix("item:"))
        .unwrap_or(trimmed);
    let numeric_part = stripped.split(':').next().unwrap_or("");
    if !numeric_part.is_empty() && numeric_part.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(id) = numeric_part.parse::<u32>() {
            if id > 0 {
                return Some((id, !stripped.contains(':')));
            }
        }
    }
    name_to_id
        .get(&trimmed.to_ascii_lowercase())
        .copied()
        .map(|id| (id, true))
}

/// Folds multiple keys within the SAME Auctionator realm scan:
/// - Exact plain keys (`"12360"`) always take precedence over gear variants (`"g:12360:..."`).
/// - Multiple gear variants for the same item ID fold by keeping the lowest buyout floor.
fn fold_within_scan_item(
    scan_items: &mut HashMap<u32, (bool, RawItemRecord)>,
    id: u32,
    is_plain: bool,
    rec: RawItemRecord,
) {
    if rec.current == 0 && rec.history.is_empty() {
        return;
    }
    match scan_items.get_mut(&id) {
        None => {
            scan_items.insert(id, (is_plain, rec));
        }
        Some((existing_plain, existing)) => {
            if *existing_plain && !is_plain {
                // Exact plain base item already present; don't let a gear suffix variant clobber it
                return;
            }
            if is_plain && !*existing_plain {
                *existing_plain = true;
                *existing = rec;
                return;
            }
            // Same specificity (e.g. two gear variants, or two chunks): prefer minimum non-zero floor price
            if rec.current > 0 {
                if existing.current == 0 || rec.current < existing.current {
                    existing.current = rec.current;
                }
            }
            if let Some(q) = rec.available {
                existing.available = Some(existing.available.unwrap_or(0).saturating_add(q));
            }
            if !rec.history.is_empty() {
                let mut by_day: HashMap<u32, (u64, u64, u64)> = HashMap::new();
                for &(d, lo, hi) in &existing.history_lh {
                    by_day.insert(d, (lo, lo, hi));
                }
                for &(d, p) in &existing.history {
                    by_day.entry(d).or_insert((p, p, p));
                }
                for &(d, lo, hi) in &rec.history_lh {
                    by_day
                        .entry(d)
                        .and_modify(|e| {
                            e.0 = e.0.min(lo);
                            e.1 = e.1.min(lo);
                            e.2 = e.2.max(hi);
                        })
                        .or_insert((lo, lo, hi));
                }
                for &(d, p) in &rec.history {
                    by_day
                        .entry(d)
                        .and_modify(|e| {
                            e.0 = e.0.min(p);
                            e.1 = e.1.min(p);
                            e.2 = e.2.max(p);
                        })
                        .or_insert((p, p, p));
                }
                existing.history = by_day.iter().map(|(&d, &(p, _, _))| (d, p)).collect();
                existing.history_lh = by_day
                    .iter()
                    .map(|(&d, &(_, lo, hi))| (d, lo, hi))
                    .collect();
            }
        }
    }
}

fn commit_scan_items(
    realm_items: &mut HashMap<u32, RawItemRecord>,
    scan_items: HashMap<u32, (bool, RawItemRecord)>,
) {
    for (id, (_, rec)) in scan_items {
        merge_raw_item(realm_items, id, rec);
    }
}

fn merge_raw_item(
    realm_items: &mut HashMap<u32, RawItemRecord>,
    id: u32,
    rec: RawItemRecord,
) {
    if rec.current == 0 && rec.history.is_empty() {
        return;
    }
    realm_items
        .entry(id)
        .and_modify(|existing| {
            if rec.current > 0 {
                existing.current = rec.current;
            }
            if rec.available.is_some() {
                existing.available = rec.available;
            }
            if !rec.history.is_empty() {
                let mut by_day: HashMap<u32, (u64, u64, u64)> = HashMap::new();
                for &(d, lo, hi) in &existing.history_lh {
                    by_day.insert(d, (lo, lo, hi));
                }
                for &(d, p) in &existing.history {
                    by_day.entry(d).or_insert((p, p, p));
                }
                for &(d, lo, hi) in &rec.history_lh {
                    by_day
                        .entry(d)
                        .and_modify(|e| {
                            e.1 = e.1.min(lo);
                            e.2 = e.2.max(hi);
                        })
                        .or_insert((lo, lo, hi));
                }
                for &(d, p) in &rec.history {
                    by_day
                        .entry(d)
                        .and_modify(|e| {
                            e.0 = p;
                            e.1 = e.1.min(p);
                            e.2 = e.2.max(p);
                        })
                        .or_insert((p, p, p));
                }
                existing.history = by_day.iter().map(|(&d, &(p, _, _))| (d, p)).collect();
                existing.history_lh = by_day
                    .iter()
                    .map(|(&d, &(_, lo, hi))| (d, lo, hi))
                    .collect();
            }
        })
        .or_insert(rec);
}

fn find_global_lua_table_bytes<'a>(raw: &'a [u8], var_name: &[u8]) -> Option<&'a [u8]> {
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
    if var_name.is_empty() || raw.len() < var_name.len() {
        return None;
    }
    let mut i = 0usize;
    while i + var_name.len() <= raw.len() {
        if &raw[i..i + var_name.len()] == var_name {
            let at_line_start = i == 0 || matches!(raw[i - 1], b'\n' | b'\r');
            if at_line_start {
                let mut j = i + var_name.len();
                while j < raw.len() && matches!(raw[j], b' ' | b'\t') {
                    j += 1;
                }
                if j < raw.len() && raw[j] == b'=' {
                    return Some(&raw[j + 1..]);
                }
            }
            i += var_name.len();
        } else {
            i += 1;
        }
    }
    None
}

fn decode_f16(bits: u16) -> f64 {
    let sign = if (bits & 0x8000) != 0 { -1.0 } else { 1.0 };
    let exp = ((bits >> 10) & 0x1f) as i32;
    let frac = (bits & 0x03ff) as u32;
    if exp == 0 {
        if frac == 0 {
            0.0 * sign
        } else {
            sign * (frac as f64) * 2f64.powi(-24)
        }
    } else if exp == 31 {
        if frac == 0 {
            sign * f64::INFINITY
        } else {
            f64::NAN
        }
    } else {
        sign * ((1024 + frac) as f64) * 2f64.powi(exp - 25)
    }
}

// --- Zero-dependency RFC 8949 CBOR decoder for Auctionator __dbversion >= 8 ---

struct CborReader<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> CborReader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, p: 0 }
    }

    fn read_byte(&mut self) -> Option<u8> {
        let v = *self.b.get(self.p)?;
        self.p += 1;
        Some(v)
    }

    fn read_arg(&mut self, ai: u8) -> Option<u64> {
        match ai {
            0..=23 => Some(ai as u64),
            24 => Some(self.read_byte()? as u64),
            25 => {
                let slice = self.b.get(self.p..self.p + 2)?;
                self.p += 2;
                Some(u16::from_be_bytes([slice[0], slice[1]]) as u64)
            }
            26 => {
                let slice = self.b.get(self.p..self.p + 4)?;
                self.p += 4;
                Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as u64)
            }
            27 => {
                let slice = self.b.get(self.p..self.p + 8)?;
                self.p += 8;
                Some(u64::from_be_bytes([
                    slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
                ]))
            }
            _ => None,
        }
    }

    fn read_string(&mut self) -> Option<String> {
        let saved = self.p;
        let res = (|| -> Option<String> {
            let mut head = self.read_byte()?;
            while (head >> 5) == 6 {
                let _ = self.read_arg(head & 0x1f)?;
                head = self.read_byte()?;
            }
            let major = head >> 5;
            let ai = head & 0x1f;
            if major != 2 && major != 3 {
                return None;
            }
            if ai == 31 {
                let mut combined = Vec::new();
                while *self.b.get(self.p)? != 0xff {
                    let chunk_head = self.read_byte()?;
                    let cm = chunk_head >> 5;
                    let cai = chunk_head & 0x1f;
                    if cm != major || cai == 31 {
                        return None;
                    }
                    let len = self.read_arg(cai)? as usize;
                    let slice = self.b.get(self.p..self.p + len)?;
                    self.p += len;
                    combined.extend_from_slice(slice);
                }
                self.p += 1;
                return Some(String::from_utf8_lossy(&combined).into_owned());
            }
            let len = self.read_arg(ai)? as usize;
            let slice = self.b.get(self.p..self.p + len)?;
            self.p += len;
            Some(String::from_utf8_lossy(slice).into_owned())
        })();
        if res.is_none() {
            self.p = saved;
        }
        res
    }

    fn read_u64(&mut self) -> Option<u64> {
        let saved = self.p;
        let res = (|| -> Option<u64> {
            let mut head = self.read_byte()?;
            while (head >> 5) == 6 {
                let _ = self.read_arg(head & 0x1f)?;
                head = self.read_byte()?;
            }
            let major = head >> 5;
            let ai = head & 0x1f;
            match major {
                0 => self.read_arg(ai),
                7 => match ai {
                    25 => {
                        let s = self.b.get(self.p..self.p + 2)?;
                        self.p += 2;
                        let f = decode_f16(u16::from_be_bytes([s[0], s[1]]));
                        if f >= 0.0 && f.is_finite() {
                            Some(f.round() as u64)
                        } else {
                            None
                        }
                    }
                    26 => {
                        let s = self.b.get(self.p..self.p + 4)?;
                        self.p += 4;
                        let f = f32::from_be_bytes([s[0], s[1], s[2], s[3]]) as f64;
                        if f >= 0.0 && f.is_finite() {
                            Some(f.round() as u64)
                        } else {
                            None
                        }
                    }
                    27 => {
                        let s = self.b.get(self.p..self.p + 8)?;
                        self.p += 8;
                        let f = f64::from_be_bytes([
                            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
                        ]);
                        if f >= 0.0 && f.is_finite() {
                            Some(f.round() as u64)
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            }
        })();
        if res.is_none() {
            self.p = saved;
        }
        res
    }

    fn read_key_string(&mut self) -> Option<String> {
        self.read_string()
            .or_else(|| self.read_u64().map(|n| n.to_string()))
    }

    fn skip_value(&mut self) -> Option<()> {
        let head = self.read_byte()?;
        let major = head >> 5;
        let ai = head & 0x1f;
        match major {
            0 | 1 => {
                let _ = self.read_arg(ai)?;
            }
            2 | 3 => {
                if ai == 31 {
                    while *self.b.get(self.p)? != 0xff {
                        self.skip_value()?;
                    }
                    self.p += 1;
                } else {
                    let len = self.read_arg(ai)? as usize;
                    if self.p + len > self.b.len() {
                        return None;
                    }
                    self.p += len;
                }
            }
            4 => {
                if ai == 31 {
                    while *self.b.get(self.p)? != 0xff {
                        self.skip_value()?;
                    }
                    self.p += 1;
                } else {
                    let count = self.read_arg(ai)?;
                    for _ in 0..count {
                        self.skip_value()?;
                    }
                }
            }
            5 => {
                if ai == 31 {
                    while *self.b.get(self.p)? != 0xff {
                        self.skip_value()?;
                        self.skip_value()?;
                    }
                    self.p += 1;
                } else {
                    let count = self.read_arg(ai)?;
                    for _ in 0..count {
                        self.skip_value()?;
                        self.skip_value()?;
                    }
                }
            }
            6 => {
                let _ = self.read_arg(ai)?;
                self.skip_value()?;
            }
            7 => match ai {
                0..=23 | 31 => {}
                24 => {
                    self.p = self.p.checked_add(1)?;
                }
                25 => {
                    self.p = self.p.checked_add(2)?;
                }
                26 => {
                    self.p = self.p.checked_add(4)?;
                }
                27 => {
                    self.p = self.p.checked_add(8)?;
                }
                _ => return None,
            },
            _ => return None,
        }
        Some(())
    }

    fn read_day_map(&mut self) -> Vec<(u32, u64)> {
        let mut out = Vec::new();
        let saved = self.p;
        let Some(mut head) = self.read_byte() else {
            return out;
        };
        while (head >> 5) == 6 {
            if self.read_arg(head & 0x1f).is_none() {
                self.p = saved;
                let _ = self.skip_value();
                return out;
            }
            let Some(next) = self.read_byte() else {
                return out;
            };
            head = next;
        }
        let major = head >> 5;
        let ai = head & 0x1f;
        if major != 5 {
            // Empty Lua tables serialize as CBOR empty array 0x80 (major 4, len 0)
            self.p = saved;
            let _ = self.skip_value();
            return out;
        }
        let count = if ai == 31 {
            usize::MAX
        } else {
            match self.read_arg(ai) {
                Some(n) => n as usize,
                None => return out,
            }
        };
        for _ in 0..count {
            if ai == 31 && self.b.get(self.p) == Some(&0xff) {
                self.p += 1;
                break;
            }
            let key_opt = self.read_key_string();
            if key_opt.is_none() && self.skip_value().is_none() {
                break;
            }
            let val_opt = self.read_u64();
            if val_opt.is_none() && self.skip_value().is_none() {
                break;
            }
            if let (Some(k), Some(val)) = (key_opt, val_opt) {
                if let Ok(day) = k.parse::<u32>() {
                    out.push((day, val));
                }
            }
        }
        out
    }

    fn read_item_record(&mut self) -> Option<RawItemRecord> {
        let saved = self.p;
        let mut head = self.read_byte()?;
        while (head >> 5) == 6 {
            let _ = self.read_arg(head & 0x1f)?;
            head = self.read_byte()?;
        }
        let major = head >> 5;
        let ai = head & 0x1f;
        if major != 5 {
            self.p = saved;
            self.skip_value()?;
            return None;
        }
        let count = if ai == 31 {
            usize::MAX
        } else {
            self.read_arg(ai)? as usize
        };
        let mut rec = RawItemRecord::default();
        let mut high_map: HashMap<u32, u64> = HashMap::new();
        let mut low_map: HashMap<u32, u64> = HashMap::new();
        let mut avail_map: Vec<(u32, u64)> = Vec::new();

        for _ in 0..count {
            if ai == 31 && self.b.get(self.p) == Some(&0xff) {
                self.p += 1;
                break;
            }
            let Some(k) = self.read_key_string() else {
                self.skip_value()?;
                self.skip_value()?;
                continue;
            };
            match k.as_str() {
                "m" | "mr" => {
                    if let Some(v) = self.read_u64() {
                        rec.current = v;
                    } else {
                        self.skip_value()?;
                    }
                }
                "h" => {
                    for (d, v) in self.read_day_map() {
                        high_map.insert(d, v);
                    }
                }
                "l" => {
                    for (d, v) in self.read_day_map() {
                        low_map.insert(d, v);
                    }
                }
                "a" => {
                    avail_map = self.read_day_map();
                }
                other if other.starts_with('H') => {
                    if let (Ok(d), Some(v)) = (other[1..].parse::<u32>(), self.read_u64()) {
                        high_map.insert(d, v);
                    } else {
                        self.skip_value()?;
                    }
                }
                other if other.starts_with('L') => {
                    if let (Ok(d), Some(v)) = (other[1..].parse::<u32>(), self.read_u64()) {
                        low_map.insert(d, v);
                    } else {
                        self.skip_value()?;
                    }
                }
                _ => {
                    self.skip_value()?;
                }
            }
        }

        let mut all_days: HashSet<u32> = high_map.keys().copied().collect();
        all_days.extend(low_map.keys().copied());
        for d in all_days {
            let lo = low_map.get(&d).copied();
            let hi = high_map.get(&d).copied();
            if let Some(v) = lo.or(hi) {
                rec.history.push((d, v));
                let low_val = lo.unwrap_or(v);
                let high_val = hi.unwrap_or(low_val).max(low_val);
                rec.history_lh.push((d, low_val, high_val));
            }
        }
        if let Some((_, qty)) = avail_map.into_iter().max_by_key(|(d, _)| *d) {
            rec.available = Some(qty as u32);
        }
        Some(rec)
    }
}

fn parse_cbor_realm_chunk(
    chunk: &[u8],
    name_to_id: &HashMap<String, u32>,
    scan_items: &mut HashMap<u32, (bool, RawItemRecord)>,
) {
    let mut rd = CborReader::new(chunk);
    let Some(mut head) = rd.read_byte() else {
        return;
    };
    while (head >> 5) == 6 {
        if rd.read_arg(head & 0x1f).is_none() {
            return;
        }
        let Some(next) = rd.read_byte() else { return };
        head = next;
    }
    let major = head >> 5;
    let ai = head & 0x1f;
    if major != 5 {
        return;
    }
    let count = if ai == 31 {
        usize::MAX
    } else {
        match rd.read_arg(ai) {
            Some(n) => n as usize,
            None => return,
        }
    };

    for _ in 0..count {
        if ai == 31 && rd.b.get(rd.p) == Some(&0xff) {
            break;
        }
        let Some(item_key) = rd.read_key_string() else {
            if rd.skip_value().is_none() || rd.skip_value().is_none() {
                break;
            }
            continue;
        };
        if let Some((id, is_plain)) = parse_auctionator_item_key_with_kind(&item_key, name_to_id) {
            if let Some(rec) = rd.read_item_record() {
                fold_within_scan_item(scan_items, id, is_plain, rec);
            }
        } else if rd.skip_value().is_none() {
            break;
        }
    }
}

fn parse_auctionator_into(
    raw: &[u8],
    name_to_id: &HashMap<String, u32>,
    out_by_realm: &mut HashMap<String, HashMap<u32, RawItemRecord>>,
) {
    let Some(table_src) = find_global_lua_table_bytes(raw, b"AUCTIONATOR_PRICE_DATABASE") else {
        return;
    };
    let mut sc = Scanner::from_bytes(table_src);
    if sc.peek() != Some(b'{') {
        return;
    }
    sc.p += 1;

    loop {
        let Some(c) = sc.peek() else { break };
        if c == b'}' {
            break;
        }
        if c == b',' || c == b';' {
            sc.p += 1;
            continue;
        }
        let Some(realm_key) = sc.parse_key() else {
            sc.skip_value();
            continue;
        };
        if realm_key.starts_with("__") {
            sc.skip_value();
            continue;
        }

        let next = sc.peek();
        // Auctionator __dbversion >= 8 stores serialized realms directly as `[realmKey] = "<CBOR string>"`!
        if matches!(next, Some(b'"') | Some(b'\'')) || sc.is_at_long_string() {
            if let Some(chunk_bytes) = sc.parse_lua_byte_string() {
                let norm_realm = normalize_realm_key(&realm_key, None);
                let mut scan_items: HashMap<u32, (bool, RawItemRecord)> = HashMap::new();
                parse_cbor_realm_chunk(&chunk_bytes, name_to_id, &mut scan_items);
                commit_scan_items(out_by_realm.entry(norm_realm).or_default(), scan_items);
            }
            continue;
        }

        if next != Some(b'{') {
            sc.skip_value();
            continue;
        }

        let norm_realm = normalize_realm_key(&realm_key, None);
        let mut scan_items: HashMap<u32, (bool, RawItemRecord)> = HashMap::new();
        sc.p += 1;
        loop {
            let Some(ic) = sc.peek() else { break };
            if ic == b'}' {
                sc.p += 1;
                break;
            }
            if ic == b',' || ic == b';' {
                sc.p += 1;
                continue;
            }
            // Chunked CBOR array elements `{ "<cbor1>", "<cbor2>", ["serialized"] = true }`
            if ic == b'"' || ic == b'\'' || sc.is_at_long_string() {
                if let Some(chunk_bytes) = sc.parse_lua_byte_string() {
                    parse_cbor_realm_chunk(&chunk_bytes, name_to_id, &mut scan_items);
                }
                continue;
            }
            let Some(item_key) = sc.parse_key() else {
                sc.skip_value();
                continue;
            };
            if item_key == "serialized" || item_key == "version" {
                sc.skip_value();
                continue;
            }
            // Numeric index [1] = "<cbor>" just in case
            if matches!(sc.peek(), Some(b'"') | Some(b'\'')) || sc.is_at_long_string() {
                if let Some(chunk_bytes) = sc.parse_lua_byte_string() {
                    parse_cbor_realm_chunk(&chunk_bytes, name_to_id, &mut scan_items);
                }
                continue;
            }
            if let Some((id, is_plain)) = parse_auctionator_item_key_with_kind(&item_key, name_to_id)
            {
                let rec = sc.parse_item_table();
                fold_within_scan_item(&mut scan_items, id, is_plain, rec);
            } else {
                sc.skip_value();
            }
        }
        commit_scan_items(out_by_realm.entry(norm_realm).or_default(), scan_items);
    }
}

fn unix_secs_to_auctionator_day(secs: u64) -> u32 {
    let diff = (secs as i64) - AUCTIONATOR_EPOCH_SECS;
    if diff <= 0 {
        1
    } else {
        (diff / 86_400) as u32
    }
}

/// Unpacks Auctioneer's `PackStats` string format: `"property:v1;v2;v3,property2:..."`.
/// Prefers property `"0"` (base item without random enchant) or falls back to the first entry.
fn unpack_auctioneer_stat_values(val_str: &str) -> Vec<f64> {
    let mut chosen: Option<&str> = None;
    for entry in val_str.split(',') {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((prop, info)) = trimmed.split_once(':') {
            if prop.trim() == "0" {
                chosen = Some(info);
                break;
            }
            if chosen.is_none() {
                chosen = Some(info);
            }
        } else if chosen.is_none() {
            chosen = Some(trimmed);
        }
    }
    let Some(info) = chosen else {
        return Vec::new();
    };
    info.split(';')
        .filter_map(|p| p.trim().parse::<f64>().ok())
        .collect()
}

fn parse_auc_simple_faction_table(
    sc: &mut Scanner<'_>,
    fallback_day: u32,
    realm_items: &mut HashMap<u32, RawItemRecord>,
) {
    if sc.peek() != Some(b'{') {
        sc.skip_value();
        return;
    }
    sc.p += 1;
    let mut daily_day = fallback_day;
    let mut means_entries: Vec<(u32, u64)> = Vec::new();
    let mut daily_entries: Vec<(u32, u64, Option<u32>)> = Vec::new();

    loop {
        let Some(c) = sc.peek() else { break };
        if c == b'}' {
            sc.p += 1;
            break;
        }
        if c == b',' || c == b';' {
            sc.p += 1;
            continue;
        }
        let Some(sec_key) = sc.parse_key() else {
            sc.skip_value();
            continue;
        };
        match sec_key.as_str() {
            "means" if sc.peek() == Some(b'{') => {
                sc.p += 1;
                loop {
                    let Some(mc) = sc.peek() else { break };
                    if mc == b'}' {
                        sc.p += 1;
                        break;
                    }
                    if mc == b',' || mc == b';' {
                        sc.p += 1;
                        continue;
                    }
                    let Some(k) = sc.parse_key() else {
                        sc.skip_value();
                        continue;
                    };
                    let item_id = k.split(':').next().and_then(|s| s.parse::<u32>().ok());
                    if let (Some(id), Some(val_str)) = (item_id, sc.parse_string()) {
                        // Real StatSimple.lua PackStats format: "0:days;mean_all;mean_3d;mean_7d;..."
                        let parts = unpack_auctioneer_stat_values(&val_str);
                        let mean = if parts.len() >= 2 && parts[1] > 0.0 {
                            parts[1].round() as u64
                        } else if parts.len() == 1 && parts[0] > 0.0 {
                            parts[0].round() as u64
                        } else {
                            0
                        };
                        if id > 0 && mean > 0 {
                            means_entries.push((id, mean));
                        }
                    } else {
                        sc.skip_value();
                    }
                }
            }
            "daily" if sc.peek() == Some(b'{') => {
                sc.p += 1;
                loop {
                    let Some(dc) = sc.peek() else { break };
                    if dc == b'}' {
                        sc.p += 1;
                        break;
                    }
                    if dc == b',' || dc == b';' {
                        sc.p += 1;
                        continue;
                    }
                    let Some(k) = sc.parse_key() else {
                        sc.skip_value();
                        continue;
                    };
                    if k == "created" {
                        if let Some(ts) = sc.parse_u64() {
                            if ts > 1_500_000_000 {
                                daily_day = unix_secs_to_auctionator_day(ts);
                            }
                        } else {
                            sc.skip_value();
                        }
                        continue;
                    }
                    let item_id = k.split(':').next().and_then(|s| s.parse::<u32>().ok());
                    if let (Some(id), Some(val_str)) = (item_id, sc.parse_string()) {
                        // Real StatSimple.lua PackStats format: "0:total_copper;seen_qty;min_buyout"
                        let parts = unpack_auctioneer_stat_values(&val_str);
                        let qty = parts
                            .get(1)
                            .copied()
                            .filter(|&v| v > 0.0)
                            .map(|v| v.round() as u32);
                        let price = if parts.len() >= 3 && parts[2] > 0.0 {
                            parts[2].round() as u64
                        } else if parts.len() >= 2 && parts[0] > 0.0 && parts[1] > 0.0 {
                            (parts[0] / parts[1]).round() as u64
                        } else {
                            0
                        };
                        if id > 0 && price > 0 {
                            daily_entries.push((id, price, qty));
                        }
                    } else {
                        sc.skip_value();
                    }
                }
            }
            _ => sc.skip_value(),
        }
    }

    for (id, mean) in means_entries {
        let prev_day = daily_day.saturating_sub(1).max(1);
        merge_raw_item(
            realm_items,
            id,
            RawItemRecord {
                current: mean,
                history: vec![(prev_day, mean)],
                history_lh: vec![(prev_day, mean, mean)],
                available: None,
            },
        );
    }
    for (id, price, qty) in daily_entries {
        merge_raw_item(
            realm_items,
            id,
            RawItemRecord {
                current: price,
                history: vec![(daily_day, price)],
                history_lh: vec![(daily_day, price, price)],
                available: qty,
            },
        );
    }
}

/// Parses Auctioneer `Auc-Stat-Simple.lua` (`AucAdvancedStatSimpleData`).
fn parse_auc_stat_simple_into(
    raw: &str,
    file_mtime: u64,
    out_by_realm: &mut HashMap<String, HashMap<u32, RawItemRecord>>,
) {
    let Some(table_src) = find_global_lua_table(raw, "AucAdvancedStatSimpleData") else {
        return;
    };
    let mut sc = Scanner::new(table_src);
    if sc.peek() != Some(b'{') {
        return;
    }
    sc.p += 1;
    let fallback_day = unix_secs_to_auctionator_day(file_mtime);

    loop {
        let Some(c) = sc.peek() else { break };
        if c == b'}' {
            break;
        }
        if c == b',' || c == b';' {
            sc.p += 1;
            continue;
        }
        let Some(top_key) = sc.parse_key() else {
            sc.skip_value();
            continue;
        };
        if top_key != "RealmData" || sc.peek() != Some(b'{') {
            sc.skip_value();
            continue;
        }
        sc.p += 1;
        loop {
            let Some(rc) = sc.peek() else { break };
            if rc == b'}' {
                sc.p += 1;
                break;
            }
            if rc == b',' || rc == b';' {
                sc.p += 1;
                continue;
            }
            let Some(realm_key) = sc.parse_key() else {
                sc.skip_value();
                continue;
            };
            if sc.peek() != Some(b'{') {
                sc.skip_value();
                continue;
            }
            // Could be RealmData["Whitemane-Horde"] = { means = ..., daily = ... }
            // OR nested RealmData["Whitemane"] = { ["Horde"] = { means = ..., daily = ... } }
            let saved_p = sc.p;
            sc.p += 1;
            let first_sub_key = sc.parse_key();
            sc.p = saved_p;
            if matches!(
                first_sub_key.as_deref(),
                Some("means") | Some("daily")
            ) {
                let norm = normalize_realm_key(&realm_key, None);
                let realm_items = out_by_realm.entry(norm).or_default();
                parse_auc_simple_faction_table(&mut sc, fallback_day, realm_items);
            } else {
                sc.p += 1;
                loop {
                    let Some(fc) = sc.peek() else { break };
                    if fc == b'}' {
                        sc.p += 1;
                        break;
                    }
                    if fc == b',' || fc == b';' {
                        sc.p += 1;
                        continue;
                    }
                    let Some(fac_key) = sc.parse_key() else {
                        sc.skip_value();
                        continue;
                    };
                    let norm = normalize_realm_key(&realm_key, Some(&fac_key));
                    let realm_items = out_by_realm.entry(norm).or_default();
                    parse_auc_simple_faction_table(&mut sc, fallback_day, realm_items);
                }
            }
        }
    }
}

/// Parses Auctioneer `Auc-Stat-StdDev.lua` (`AucAdvancedStatStdDevData`) multi-day price samples.
fn parse_auc_stat_stddev_into(
    raw: &str,
    file_mtime: u64,
    out_by_realm: &mut HashMap<String, HashMap<u32, RawItemRecord>>,
) {
    let Some(table_src) = find_global_lua_table(raw, "AucAdvancedStatStdDevData") else {
        return;
    };
    let mut sc = Scanner::new(table_src);
    if sc.peek() != Some(b'{') {
        return;
    }
    sc.p += 1;
    let today = unix_secs_to_auctionator_day(file_mtime);

    loop {
        let Some(c) = sc.peek() else { break };
        if c == b'}' {
            break;
        }
        if c == b',' || c == b';' {
            sc.p += 1;
            continue;
        }
        let Some(top_key) = sc.parse_key() else {
            sc.skip_value();
            continue;
        };
        if top_key != "RealmData" || sc.peek() != Some(b'{') {
            sc.skip_value();
            continue;
        }
        sc.p += 1;
        loop {
            let Some(rc) = sc.peek() else { break };
            if rc == b'}' {
                sc.p += 1;
                break;
            }
            if rc == b',' || rc == b';' {
                sc.p += 1;
                continue;
            }
            let Some(realm_key) = sc.parse_key() else {
                sc.skip_value();
                continue;
            };
            if sc.peek() != Some(b'{') {
                sc.skip_value();
                continue;
            }
            let norm = normalize_realm_key(&realm_key, None);
            let realm_items = out_by_realm.entry(norm).or_default();
            sc.p += 1;
            loop {
                let Some(kc) = sc.peek() else { break };
                if kc == b'}' {
                    sc.p += 1;
                    break;
                }
                if kc == b',' || kc == b';' {
                    sc.p += 1;
                    continue;
                }
                let Some(sub_key) = sc.parse_key() else {
                    sc.skip_value();
                    continue;
                };
                if sub_key == "means" && sc.peek() == Some(b'{') {
                    sc.p += 1;
                    loop {
                        let Some(mc) = sc.peek() else { break };
                        if mc == b'}' {
                            sc.p += 1;
                            break;
                        }
                        if mc == b',' || mc == b';' {
                            sc.p += 1;
                            continue;
                        }
                        let Some(ik) = sc.parse_key() else {
                            sc.skip_value();
                            continue;
                        };
                        let item_id = ik.split(':').next().and_then(|s| s.parse::<u32>().ok());
                        if let (Some(id), Some(val_str)) = (item_id, sc.parse_string()) {
                            let samples: Vec<u64> = unpack_auctioneer_stat_values(&val_str)
                                .into_iter()
                                .filter(|&v| v > 0.0)
                                .map(|v| v.round() as u64)
                                .collect();
                            if id > 0 && !samples.is_empty() {
                                let len = samples.len();
                                let mut hist = Vec::with_capacity(len);
                                let mut hist_lh = Vec::with_capacity(len);
                                for (idx, &p) in samples.iter().enumerate() {
                                    let d = today.saturating_sub((len - 1 - idx) as u32).max(1);
                                    hist.push((d, p));
                                    hist_lh.push((d, p, p));
                                }
                                let latest = *samples.last().unwrap();
                                merge_raw_item(
                                    realm_items,
                                    id,
                                    RawItemRecord {
                                        current: latest,
                                        history: hist,
                                        history_lh: hist_lh,
                                        available: None,
                                    },
                                );
                            }
                        } else {
                            sc.skip_value();
                        }
                    }
                } else {
                    sc.skip_value();
                }
            }
        }
    }
}

fn client_cache_filename(client: &WowClient) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in client.id.to_ascii_lowercase().bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("market-cache-{:016x}.json", hash)
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Streams the raw scan file(s) being parsed (`Auctionator.lua`, `Auc-Stat-Simple.lua`,
/// `Auc-Stat-StdDev.lua`) through SHA-256 in deterministic path order.
fn compute_ah_sources_sha256(sources: &[AhSourceFile]) -> Option<String> {
    if sources.is_empty() {
        return None;
    }
    let mut ordered: Vec<&AhSourceFile> = sources.iter().collect();
    ordered.sort_by(|a, b| {
        a.path
            .to_string_lossy()
            .to_ascii_lowercase()
            .cmp(&b.path.to_string_lossy().to_ascii_lowercase())
    });

    let mut hasher = Sha256::new();
    let mut hashed_any = false;
    let mut buf = [0u8; 64 * 1024];

    for src in ordered {
        let Ok(mut file) = fs::File::open(&src.path) else {
            continue;
        };
        let kind_tag: u8 = match src.kind {
            AhSourceKind::Auctionator => 1,
            AhSourceKind::AucStatSimple => 2,
            AhSourceKind::AucStatStdDev => 3,
        };
        hasher.update([kind_tag]);
        loop {
            match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    hasher.update(&buf[..n]);
                    hashed_any = true;
                }
                Err(_) => break,
            }
        }
        hasher.update([0xff]);
    }

    if !hashed_any {
        return None;
    }
    Some(format!("{:x}", hasher.finalize()))
}

/// Computes a canonical SHA-256 digest of a parsed realm/ruleset's items so `/reload`
/// SavedVariables rewrites with identical prices never trigger redundant uploads.
fn compute_realm_items_sha256(items: &[CachedMarketItem]) -> String {
    let mut sorted: Vec<&CachedMarketItem> = items.iter().collect();
    sorted.sort_by_key(|it| it.id);
    let mut hasher = Sha256::new();
    for it in sorted {
        hasher.update(it.id.to_le_bytes());
        hasher.update(it.c.to_le_bytes());
        hasher.update(it.q.unwrap_or(u32::MAX).to_le_bytes());
        hasher.update((it.hl.len() as u32).to_le_bytes());
        for &(day, lo, hi) in &it.hl {
            hasher.update(day.to_le_bytes());
            hasher.update(lo.to_le_bytes());
            hasher.update(hi.to_le_bytes());
        }
    }
    format!("{:x}", hasher.finalize())
}

fn upload_state_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("market-upload-state.json")
}

fn load_upload_state(cache_dir: &Path) -> PersistedMarketUploadState {
    fs::read_to_string(upload_state_path(cache_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_upload_state(cache_dir: &Path, state: &PersistedMarketUploadState) {
    let _ = fs::create_dir_all(cache_dir);
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = fs::write(upload_state_path(cache_dir), json);
    }
}

/// Discovers character realm / ruleset directories under `WTF/Account/<Account>/<RealmOrRuleset>/`
/// so all of a player's rulesets (in WoW Forever) or servers (in Retail / Classic) appear in the
/// Market selector even before their first AH scan on an alt ruleset/server.
fn discover_wtf_realms(client: &WowClient) -> Vec<String> {
    let mut candidate_roots: Vec<PathBuf> = Vec::new();
    let direct = Path::new(&client.path).join("WTF").join("Account");
    if direct.is_dir() {
        candidate_roots.push(direct);
    }
    if let Some(via_addons) = Path::new(&client.addons_path)
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("WTF").join("Account"))
    {
        if via_addons.is_dir() && !candidate_roots.contains(&via_addons) {
            candidate_roots.push(via_addons);
        }
    }

    let mut out: Vec<String> = Vec::new();
    for root in candidate_roots {
        let Ok(acc_entries) = fs::read_dir(&root) else {
            continue;
        };
        for acc_ent in acc_entries.flatten() {
            if !acc_ent.path().is_dir() {
                continue;
            }
            let acc_name = acc_ent.file_name().to_string_lossy().to_string();
            if acc_name.starts_with('.') || acc_name.eq_ignore_ascii_case("SavedVariables") {
                continue;
            }
            let Ok(realm_entries) = fs::read_dir(acc_ent.path()) else {
                continue;
            };
            for realm_ent in realm_entries.flatten() {
                let realm_path = realm_ent.path();
                if !realm_path.is_dir() {
                    continue;
                }
                let realm_name = realm_ent.file_name().to_string_lossy().trim().to_string();
                if realm_name.is_empty()
                    || realm_name.starts_with('.')
                    || realm_name.eq_ignore_ascii_case("SavedVariables")
                    || realm_name.eq_ignore_ascii_case("macros-cache.txt")
                {
                    continue;
                }
                let has_char_dir = fs::read_dir(&realm_path)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|ce| {
                        let cname = ce.file_name().to_string_lossy().to_string();
                        ce.path().is_dir()
                            && !cname.starts_with('.')
                            && !cname.eq_ignore_ascii_case("SavedVariables")
                            && !cname.eq_ignore_ascii_case("Unknown")
                    });
                if has_char_dir && !out.iter().any(|r| r.eq_ignore_ascii_case(&realm_name)) {
                    out.push(realm_name);
                }
            }
        }
    }
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    out
}

/// Derives `(ruleset, realm)` coordinates for market queries & server uploads:
/// - In **WoW Forever** (`WowFlavor::Forever`), players have rulesets (e.g. `PvP-Horde`,
///   `PvP-Alliance`, `PvE`, `Hardcore-Horde`, `Roleplay PvP-Horde`), so we extract the
///   normalized ruleset slug (`"pvp"`, `"pve"`, `"hardcore"`, `"roleplay-pvp"`, etc.) alongside
///   the exact ruleset/faction AH key.
/// - In **Retail & Classic** (`Retail`, `Classic`, `ClassicEra`, `ClassicAnniversary`, PTRs),
///   the server (`realm`, e.g. `Illidan`, `Area 52`, `Whitemane-Horde`) is used directly with
///   `"default"` ruleset so server data is never fragmented by stale ruleset settings.
pub fn derive_upload_coordinates(flavor: WowFlavor, realm_or_ruleset: &str) -> (String, String) {
    let norm_realm = normalize_realm_key(realm_or_ruleset, None);
    if flavor == WowFlavor::Forever {
        let mut base = norm_realm.as_str().trim();
        for suffix in ["-Horde", "-Alliance", "-Neutral", " Horde", " Alliance", " Neutral"] {
            if base.len() > suffix.len()
                && base[base.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
            {
                base = base[..base.len() - suffix.len()].trim();
                break;
            }
        }
        let lower = base.to_ascii_lowercase();
        let slug: String = match lower.as_str() {
            "" | "default" => "pvp".to_string(),
            "hc" | "hardcore" => "hardcore".to_string(),
            "pvp" => "pvp".to_string(),
            "pve" | "normal" => "pve".to_string(),
            "rp-pvp" | "rppvp" | "roleplay pvp" | "roleplay-pvp" => "roleplay-pvp".to_string(),
            "rp" | "roleplay" => "roleplay".to_string(),
            other => {
                let cleaned: String = other
                    .chars()
                    .map(|c| if c == ' ' { '-' } else { c })
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                    .take(24)
                    .collect();
                if cleaned.is_empty() {
                    "pvp".to_string()
                } else {
                    cleaned
                }
            }
        };
        (slug, norm_realm)
    } else {
        ("default".to_string(), norm_realm)
    }
}

fn load_or_build_market_cache(client: &WowClient, cache_dir: &Path) -> Option<MarketCacheFile> {
    load_or_build_market_cache_with_sha(client, cache_dir, None)
}

/// Returns all distinct item IDs present in the client's local Auctionator / Auctioneer SavedVariables
/// (using the 0ms memory / 3ms disk MarketCacheFile). Used to feed `LiteForgeCodexQueue.lua` so the
/// in-game Companion addon can back-scan full live tooltips & icons for every local AH item.
pub fn collect_local_ah_item_ids(client: &WowClient, cache_dir: &Path) -> HashSet<u32> {
    let mut ids = HashSet::new();
    if let Some(cache) = load_or_build_market_cache(client, cache_dir) {
        for items in cache.by_realm.values() {
            for it in items {
                if it.id > 0 {
                    ids.insert(it.id);
                }
            }
        }
    }
    ids
}

fn load_or_build_market_cache_with_sha(
    client: &WowClient,
    cache_dir: &Path,
    precomputed_sha256: Option<&str>,
) -> Option<MarketCacheFile> {
    let sources = find_all_ah_source_files(client);
    if sources.is_empty() {
        return None;
    }

    // Build a deterministic fingerprint across all Auctionator & Auctioneer files
    let source_fp = sources
        .iter()
        .map(|f| format!("{}:{}:{}", f.path.to_string_lossy(), f.mtime, f.size))
        .collect::<Vec<_>>()
        .join("|");
    let newest_mtime = sources.iter().map(|f| f.mtime).max().unwrap_or(0);
    let total_size: u64 = sources.iter().map(|f| f.size).sum();

    let sha_matches = |cached_sha: &str| -> bool {
        match precomputed_sha256 {
            Some(expected) => !cached_sha.is_empty() && cached_sha == expected,
            None => true,
        }
    };

    // 1. Hot path: in-memory cache per client (0 ms)
    if let Ok(guard) = mem_market_cache().lock() {
        if let Some(cached) = guard.get(&client.id) {
            if cached.source_path == source_fp
                && cached.mtime == newest_mtime
                && cached.file_size == total_size
                && sha_matches(&cached.source_sha256)
            {
                return Some(cached.clone());
            }
        }
    }

    // 2. Warm path: disk cache in LiteForge's data dir (~3 ms, zero Lua parsing)
    let cache_path = cache_dir.join(client_cache_filename(client));
    if let Ok(raw_cache) = fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<MarketCacheFile>(&raw_cache) {
            if cached.source_path == source_fp
                && cached.mtime == newest_mtime
                && cached.file_size == total_size
                && sha_matches(&cached.source_sha256)
            {
                if let Ok(mut guard) = mem_market_cache().lock() {
                    guard.insert(client.id.clone(), cached.clone());
                }
                return Some(cached);
            }
        }
    }

    let source_sha256 = precomputed_sha256
        .map(|s| s.to_string())
        .or_else(|| compute_ah_sources_sha256(&sources))
        .unwrap_or_default();

    // 3. Cold / updated scan path: stream & normalize all Auctionator + Auctioneer files
    let mut name_to_id: HashMap<String, u32> = HashMap::new();
    for item in FOREVER_ITEMS.iter().chain(EXTRA_CLASSIC_CATALOG.iter()) {
        name_to_id.insert(item.name.to_ascii_lowercase(), item.id);
    }

    let mut merged: HashMap<String, HashMap<u32, RawItemRecord>> = HashMap::new();
    for src in &sources {
        match src.kind {
            AhSourceKind::Auctionator => {
                if let Ok(raw_bytes) = fs::read(&src.path) {
                    parse_auctionator_into(&raw_bytes, &name_to_id, &mut merged);
                }
            }
            AhSourceKind::AucStatSimple => {
                if let Ok(raw) = fs::read_to_string(&src.path) {
                    parse_auc_stat_simple_into(&raw, src.mtime, &mut merged);
                }
            }
            AhSourceKind::AucStatStdDev => {
                if let Ok(raw) = fs::read_to_string(&src.path) {
                    parse_auc_stat_stddev_into(&raw, src.mtime, &mut merged);
                }
            }
        }
    }

    let mut by_realm: HashMap<String, Vec<CachedMarketItem>> = HashMap::new();
    for (realm, items_map) in &merged {
        let cached: Vec<CachedMarketItem> = items_map
            .iter()
            .map(|(&id, rec)| build_cached_item(id, rec))
            .filter(|it| it.c > 0)
            .collect();
        if !cached.is_empty() {
            by_realm.insert(realm.clone(), cached);
        }
    }
    // Order realms by latest scan day + largest item count first so empty alt realms never shadow the main AH realm
    let mut realms: Vec<String> = by_realm.keys().cloned().collect();
    realms.sort_by(|a, b| {
        let a_items = by_realm.get(a).map(|v| v.as_slice()).unwrap_or(&[]);
        let b_items = by_realm.get(b).map(|v| v.as_slice()).unwrap_or(&[]);
        let a_max_day = a_items
            .iter()
            .flat_map(|it| it.h.iter().map(|(d, _)| *d))
            .max()
            .unwrap_or(0);
        let b_max_day = b_items
            .iter()
            .flat_map(|it| it.h.iter().map(|(d, _)| *d))
            .max()
            .unwrap_or(0);
        b_items
            .len()
            .cmp(&a_items.len())
            .then_with(|| b_max_day.cmp(&a_max_day))
            .then_with(|| a.cmp(b))
    });
    if realms.is_empty() {
        return None;
    }

    let built = MarketCacheFile {
        source_path: source_fp,
        source_sha256,
        mtime: newest_mtime,
        file_size: total_size,
        realms,
        by_realm,
    };
    if let Ok(mut guard) = mem_market_cache().lock() {
        guard.insert(client.id.clone(), built.clone());
    }
    let _ = fs::create_dir_all(cache_dir);
    if let Ok(json) = serde_json::to_string(&built) {
        let _ = fs::write(&cache_path, json);
    }
    Some(built)
}

pub async fn resolve_item_names_batch(
    http: &reqwest::Client,
    cache_dir: &Path,
    item_ids: &[u32],
) -> HashMap<u32, String> {
    let existing = load_item_name_cache(cache_dir);
    let mut result: HashMap<u32, String> = HashMap::new();
    let mut to_fetch: Vec<u32> = Vec::new();

    for &id in item_ids.iter().take(30) {
        if let Some(def) = FOREVER_ITEMS
            .iter()
            .chain(EXTRA_CLASSIC_CATALOG.iter())
            .find(|d| d.id == id)
        {
            result.insert(id, def.name.to_string());
        } else if let Some(name) = existing.get(&id) {
            result.insert(id, name.clone());
        } else if !to_fetch.contains(&id) {
            to_fetch.push(id);
        }
    }

    if !to_fetch.is_empty() {
        let mut newly_resolved: HashMap<u32, String> = HashMap::new();
        for chunk in to_fetch.chunks(8) {
            let futs = chunk.iter().map(|&id| async move {
                let url = format!(
                    "https://nether.wowhead.com/tooltip/item/{}?dataEnv=4&locale=0",
                    id
                );
                let resp = http
                    .get(&url)
                    .header("User-Agent", "LiteForge/1.0")
                    .send()
                    .await
                    .ok()?;
                if !resp.status().is_success() {
                    return None;
                }
                let json: serde_json::Value = resp.json().await.ok()?;
                let name = json.get("name")?.as_str()?.trim().to_string();
                if name.is_empty() {
                    None
                } else {
                    Some((id, name))
                }
            });
            let settled = futures_util::future::join_all(futs).await;
            for entry in settled.into_iter().flatten() {
                newly_resolved.insert(entry.0, entry.1.clone());
                result.insert(entry.0, entry.1);
            }
        }
        merge_into_item_name_cache(cache_dir, &newly_resolved);
    }

    result
}

pub async fn search_all_market_items(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    query: &str,
    signal_filter: Option<&str>,
    sort_by: Option<&str>,
    limit: usize,
    server_url: Option<&str>,
    region: &str,
    ruleset: &str,
) -> AllMarketSearchResult {
    let mut extra_ids = Vec::new();
    if let Ok(parsed_id) = query.trim().parse::<u32>() {
        if parsed_id > 0 {
            extra_ids.push(parsed_id);
        }
    }
    let eff = resolve_effective_market(
        http,
        client,
        cache_dir,
        preferred_realm,
        &extra_ids,
        server_url,
        region,
        ruleset,
    )
    .await;

    if eff.items.is_empty() {
        return AllMarketSearchResult {
            total_scanned_items: 0,
            total_matched: 0,
            active_realm: eff.active_realm,
            items: Vec::new(),
        };
    }

    let name_cache = load_item_name_cache(cache_dir);
    let q = query.trim().to_ascii_lowercase();
    let sig_f = signal_filter.unwrap_or("all");

    let mut matched: Vec<(&CachedMarketItem, String, &'static str)> = Vec::new();
    for it in &eff.items {
        if sig_f != "all" && it.sig != sig_f {
            continue;
        }
        let (name, cat) = lookup_item_name(it.id, &name_cache);
        if !q.is_empty() {
            let id_str = it.id.to_string();
            if !name.to_ascii_lowercase().contains(&q) && !id_str.contains(&q) {
                continue;
            }
        }
        matched.push((it, name, cat));
    }

    let total_matched = matched.len();
    match sort_by.unwrap_or("dip") {
        "spike" => matched.sort_by(|a, b| {
            b.0.pct
                .partial_cmp(&a.0.pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.0.c.cmp(&a.0.c))
        }),
        "price" => matched.sort_by(|a, b| b.0.c.cmp(&a.0.c)),
        "qty" => matched.sort_by(|a, b| {
            b.0.q
                .unwrap_or(0)
                .cmp(&a.0.q.unwrap_or(0))
                .then_with(|| b.0.c.cmp(&a.0.c))
        }),
        _ => matched.sort_by(|a, b| {
            a.0.pct
                .partial_cmp(&b.0.pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.0.c.cmp(&a.0.c))
        }),
    }

    let items = matched
        .into_iter()
        .take(limit.clamp(1, 200))
        .map(|(it, name, cat)| cached_item_to_trend(it, name, cat.to_string()))
        .collect();

    AllMarketSearchResult {
        total_scanned_items: eff.total_scanned_items,
        total_matched,
        active_realm: eff.active_realm,
        items,
    }
}

pub struct ForeverItemDef {
    pub id: u32,
    pub name: &'static str,
    pub category: &'static str,
}

/// Curated WoW Forever / Classic Era economy staples (mats, cooldowns, flasks, raid consumes).
pub const FOREVER_ITEMS: &[ForeverItemDef] = &[
    // Cooldown outputs & key mats
    ForeverItemDef { id: 12360, name: "Arcanite Bar", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12363, name: "Arcane Crystal", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12359, name: "Thorium Bar", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 14342, name: "Mooncloth", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 14256, name: "Felcloth", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 15407, name: "Cured Rugged Hide", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 8171,  name: "Rugged Hide", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 15409, name: "Refined Deeprock Salt", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 8150,  name: "Deeprock Salt", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7076,  name: "Essence of Earth", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7078,  name: "Essence of Fire", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7080,  name: "Essence of Water", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7082,  name: "Essence of Air", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12808, name: "Essence of Undeath", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12803, name: "Living Essence", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7068,  name: "Elemental Fire", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7077,  name: "Heart of Fire", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12811, name: "Righteous Orb", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 14344, name: "Large Brilliant Shard", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 16203, name: "Greater Eternal Essence", category: "Cooldowns & Mats" },
    // Herbs & Lotus
    ForeverItemDef { id: 13468, name: "Black Lotus", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13463, name: "Dreamfoil", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13465, name: "Mountain Silversage", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13466, name: "Plaguebloom", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13467, name: "Icecap", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13464, name: "Golden Sansam", category: "Herbs & Flasks" },
    ForeverItemDef { id: 8846,  name: "Gromsblood", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13510, name: "Flask of the Titans", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13511, name: "Flask of Distilled Wisdom", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13512, name: "Flask of Supreme Power", category: "Herbs & Flasks" },
    // Raid Consumables
    ForeverItemDef { id: 13452, name: "Elixir of the Mongoose", category: "Consumables" },
    ForeverItemDef { id: 9206,  name: "Elixir of Giants", category: "Consumables" },
    ForeverItemDef { id: 13454, name: "Greater Arcane Elixir", category: "Consumables" },
    ForeverItemDef { id: 20007, name: "Mageblood Potion", category: "Consumables" },
    ForeverItemDef { id: 13444, name: "Major Mana Potion", category: "Consumables" },
    ForeverItemDef { id: 13446, name: "Major Healing Potion", category: "Consumables" },
    ForeverItemDef { id: 20520, name: "Dark Rune", category: "Consumables" },
    ForeverItemDef { id: 13457, name: "Greater Fire Protection Potion", category: "Consumables" },
    ForeverItemDef { id: 13458, name: "Greater Nature Protection Potion", category: "Consumables" },
    ForeverItemDef { id: 13459, name: "Greater Shadow Protection Potion", category: "Consumables" },
    ForeverItemDef { id: 13456, name: "Greater Frost Protection Potion", category: "Consumables" },
    ForeverItemDef { id: 3387,  name: "Limited Invulnerability Potion", category: "Consumables" },
    ForeverItemDef { id: 5634,  name: "Free Action Potion", category: "Consumables" },
    ForeverItemDef { id: 12451, name: "Juju Power", category: "Consumables" },
    ForeverItemDef { id: 12460, name: "Juju Might", category: "Consumables" },
    ForeverItemDef { id: 12820, name: "Winterfall Firewater", category: "Consumables" },
    ForeverItemDef { id: 18254, name: "Runn Tum Tuber Surprise", category: "Consumables" },
    ForeverItemDef { id: 20452, name: "Smoked Desert Dumplings", category: "Consumables" },
    ForeverItemDef { id: 13931, name: "Nightfin Soup", category: "Consumables" },
    ForeverItemDef { id: 20749, name: "Brilliant Wizard Oil", category: "Consumables" },
    ForeverItemDef { id: 20748, name: "Brilliant Mana Oil", category: "Consumables" },
    ForeverItemDef { id: 12404, name: "Dense Sharpening Stone", category: "Consumables" },
    ForeverItemDef { id: 18262, name: "Elemental Sharpening Stone", category: "Consumables" },
];

/// Additional popular Classic / WoW Forever tradeable items for instant local autocomplete
/// when adding items to custom lists or customizing Staples.
pub const EXTRA_CLASSIC_CATALOG: &[ForeverItemDef] = &[
    // Ores, Bars & Stones
    ForeverItemDef { id: 10620, name: "Thorium Ore", category: "Mining & Bars" },
    ForeverItemDef { id: 3858,  name: "Mithril Ore", category: "Mining & Bars" },
    ForeverItemDef { id: 3860,  name: "Mithril Bar", category: "Mining & Bars" },
    ForeverItemDef { id: 7911,  name: "Truesilver Ore", category: "Mining & Bars" },
    ForeverItemDef { id: 6037,  name: "Truesilver Bar", category: "Mining & Bars" },
    ForeverItemDef { id: 11370, name: "Dark Iron Ore", category: "Mining & Bars" },
    ForeverItemDef { id: 11371, name: "Dark Iron Bar", category: "Mining & Bars" },
    ForeverItemDef { id: 12365, name: "Dense Stone", category: "Mining & Bars" },
    ForeverItemDef { id: 7912,  name: "Solid Stone", category: "Mining & Bars" },
    ForeverItemDef { id: 12361, name: "Blue Sapphire", category: "Mining & Bars" },
    ForeverItemDef { id: 12799, name: "Large Opal", category: "Mining & Bars" },
    ForeverItemDef { id: 12364, name: "Huge Emerald", category: "Mining & Bars" },
    ForeverItemDef { id: 12800, name: "Azerothian Diamond", category: "Mining & Bars" },
    // Cloth, Leather & Enchanting
    ForeverItemDef { id: 14047, name: "Runecloth", category: "Cloth & Leather" },
    ForeverItemDef { id: 4338,  name: "Mageweave Cloth", category: "Cloth & Leather" },
    ForeverItemDef { id: 4306,  name: "Silk Cloth", category: "Cloth & Leather" },
    ForeverItemDef { id: 8170,  name: "Rugged Leather", category: "Cloth & Leather" },
    ForeverItemDef { id: 4304,  name: "Thick Leather", category: "Cloth & Leather" },
    ForeverItemDef { id: 15417, name: "Devilsaur Leather", category: "Cloth & Leather" },
    ForeverItemDef { id: 15416, name: "Black Dragonscale", category: "Cloth & Leather" },
    ForeverItemDef { id: 15415, name: "Blue Dragonscale", category: "Cloth & Leather" },
    ForeverItemDef { id: 16204, name: "Illusion Dust", category: "Enchanting" },
    ForeverItemDef { id: 11176, name: "Dream Dust", category: "Enchanting" },
    ForeverItemDef { id: 11178, name: "Large Radiant Shard", category: "Enchanting" },
    ForeverItemDef { id: 20725, name: "Nexus Crystal", category: "Enchanting" },
    ForeverItemDef { id: 14343, name: "Small Brilliant Shard", category: "Enchanting" },
    ForeverItemDef { id: 16202, name: "Lesser Eternal Essence", category: "Enchanting" },
    // Elementals & Misc Raid Mats
    ForeverItemDef { id: 7067,  name: "Elemental Earth", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7070,  name: "Elemental Water", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7069,  name: "Elemental Air", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7075,  name: "Core of Earth", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 7079,  name: "Globe of Water", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12804, name: "Powerful Mojo", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 12809, name: "Guardian Stone", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 17010, name: "Fiery Core", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 17011, name: "Lava Core", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 17012, name: "Core Leather", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 22682, name: "Frozen Rune", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 19774, name: "Souldarite", category: "Cooldowns & Mats" },
    ForeverItemDef { id: 19726, name: "Bloodvine", category: "Herbs & Flasks" },
    // More Herbs & Fish
    ForeverItemDef { id: 8838,  name: "Sungrass", category: "Herbs & Flasks" },
    ForeverItemDef { id: 8839,  name: "Blindweed", category: "Herbs & Flasks" },
    ForeverItemDef { id: 8845,  name: "Ghost Mushroom", category: "Herbs & Flasks" },
    ForeverItemDef { id: 8836,  name: "Arthas' Tears", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13422, name: "Stonescale Eel", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13423, name: "Stonescale Oil", category: "Herbs & Flasks" },
    ForeverItemDef { id: 13759, name: "Raw Nightfin Snapper", category: "Consumables" },
    ForeverItemDef { id: 13755, name: "Winter Squid", category: "Consumables" },
    ForeverItemDef { id: 13928, name: "Grilled Squid", category: "Consumables" },
    // More Raid Consumables & Engineering
    ForeverItemDef { id: 13442, name: "Mighty Rage Potion", category: "Consumables" },
    ForeverItemDef { id: 9030,  name: "Restorative Potion", category: "Consumables" },
    ForeverItemDef { id: 13461, name: "Greater Arcane Protection Potion", category: "Consumables" },
    ForeverItemDef { id: 13455, name: "Greater Stoneshield Potion", category: "Consumables" },
    ForeverItemDef { id: 13445, name: "Elixir of Superior Defense", category: "Consumables" },
    ForeverItemDef { id: 3825,  name: "Elixir of Fortitude", category: "Consumables" },
    ForeverItemDef { id: 20004, name: "Major Troll's Blood Potion", category: "Consumables" },
    ForeverItemDef { id: 10646, name: "Goblin Sapper Charge", category: "Consumables" },
    ForeverItemDef { id: 15993, name: "Thorium Grenade", category: "Consumables" },
    ForeverItemDef { id: 18641, name: "Dense Dynamite", category: "Consumables" },
    ForeverItemDef { id: 12458, name: "Juju Guile", category: "Consumables" },
    ForeverItemDef { id: 12457, name: "Juju Chill", category: "Consumables" },
    ForeverItemDef { id: 12455, name: "Juju Ember", category: "Consumables" },
    // Notable BoEs & Bags
    ForeverItemDef { id: 14551, name: "Edgemaster's Handguards", category: "BoE & Gear" },
    ForeverItemDef { id: 12640, name: "Lionheart Helm", category: "BoE & Gear" },
    ForeverItemDef { id: 14156, name: "Bottomless Bag", category: "BoE & Gear" },
    ForeverItemDef { id: 14046, name: "Runecloth Bag", category: "BoE & Gear" },
    ForeverItemDef { id: 14155, name: "Mooncloth Bag", category: "BoE & Gear" },
];

pub fn catalog_items() -> Vec<MarketListItem> {
    FOREVER_ITEMS
        .iter()
        .chain(EXTRA_CLASSIC_CATALOG.iter())
        .map(|d| MarketListItem {
            item_id: d.id,
            name: d.name.to_string(),
            category: Some(d.category.to_string()),
        })
        .collect()
}

pub fn extract_item_id_from_input(input: &str) -> Option<u32> {
    let trimmed = input.trim();
    if let Ok(id) = trimmed.parse::<u32>() {
        if id > 0 {
            return Some(id);
        }
    }
    // Support Wowhead URLs like https://www.wowhead.com/classic/item=14551/...
    if let Some(pos) = trimmed.find("item=") {
        let rest = &trimmed[pos + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<u32>() {
            if id > 0 {
                return Some(id);
            }
        }
    }
    None
}

pub async fn resolve_item_by_input(
    http: &reqwest::Client,
    input: &str,
) -> Result<MarketListItem, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter an item name, item ID, or Wowhead item URL.".to_string());
    }

    if let Some(id) = extract_item_id_from_input(trimmed) {
        if let Some(local) = FOREVER_ITEMS
            .iter()
            .chain(EXTRA_CLASSIC_CATALOG.iter())
            .find(|d| d.id == id)
        {
            return Ok(MarketListItem {
                item_id: local.id,
                name: local.name.to_string(),
                category: Some(local.category.to_string()),
            });
        }
        // Resolve any Classic / Forever item ID via Wowhead's lightweight tooltip JSON
        let url = format!(
            "https://nether.wowhead.com/tooltip/item/{}?dataEnv=4&locale=0",
            id
        );
        let resp = http
            .get(&url)
            .header("User-Agent", "LiteForge/1.0")
            .send()
            .await
            .map_err(|e| format!("Failed looking up item #{}: {}", id, e))?;
        if !resp.status().is_success() {
            return Err(format!("Item #{} not found (HTTP {})", id, resp.status()));
        }
        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid tooltip response for item #{}: {}", id, e))?;
        let name = json
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| format!("Item #{} not found in Classic database", id))?;
        return Ok(MarketListItem {
            item_id: id,
            name: name.to_string(),
            category: Some("Custom".to_string()),
        });
    }

    // Exact or case-insensitive local catalog name match
    let q = trimmed.to_ascii_lowercase();
    if let Some(local) = FOREVER_ITEMS
        .iter()
        .chain(EXTRA_CLASSIC_CATALOG.iter())
        .find(|d| d.name.to_ascii_lowercase() == q)
        .or_else(|| {
            FOREVER_ITEMS
                .iter()
                .chain(EXTRA_CLASSIC_CATALOG.iter())
                .find(|d| d.name.to_ascii_lowercase().contains(&q))
        })
    {
        return Ok(MarketListItem {
            item_id: local.id,
            name: local.name.to_string(),
            category: Some(local.category.to_string()),
        });
    }

    Err(format!(
        "\"{}\" wasn't in the quick catalog — enter its numeric Item ID or paste a Wowhead link to track any item.",
        trimmed
    ))
}

struct CooldownRecipe {
    name: &'static str,
    match_key: &'static str,
    profession: &'static str,
    output_id: u32,
    output_qty: u32,
    reagents: &'static [(u32, u32)],
}

const FOREVER_COOLDOWN_RECIPES: &[CooldownRecipe] = &[
    CooldownRecipe {
        name: "Transmute: Arcanite",
        match_key: "arcanite",
        profession: "Alchemy",
        output_id: 12360,
        output_qty: 1,
        reagents: &[(12363, 1), (12359, 1)],
    },
    CooldownRecipe {
        name: "Mooncloth",
        match_key: "mooncloth",
        profession: "Tailoring",
        output_id: 14342,
        output_qty: 1,
        reagents: &[(14256, 2)],
    },
    CooldownRecipe {
        name: "Salt Shaker → Cured Rugged Hide",
        match_key: "salt shaker",
        profession: "Leatherworking",
        output_id: 15407,
        output_qty: 1,
        reagents: &[(8171, 1), (8150, 1)],
    },
    CooldownRecipe {
        name: "Transmute: Undeath to Water",
        match_key: "undeath to water",
        profession: "Alchemy",
        output_id: 7080,
        output_qty: 1,
        reagents: &[(12808, 1)],
    },
    CooldownRecipe {
        name: "Transmute: Water to Air",
        match_key: "water to air",
        profession: "Alchemy",
        output_id: 7082,
        output_qty: 1,
        reagents: &[(7080, 1)],
    },
    CooldownRecipe {
        name: "Transmute: Earth to Water",
        match_key: "earth to water",
        profession: "Alchemy",
        output_id: 7080,
        output_qty: 1,
        reagents: &[(7076, 1)],
    },
    CooldownRecipe {
        name: "Transmute: Life to Earth",
        match_key: "life to earth",
        profession: "Alchemy",
        output_id: 7076,
        output_qty: 1,
        reagents: &[(12803, 1)],
    },
    CooldownRecipe {
        name: "Transmute: Elemental Fire",
        match_key: "elemental fire",
        profession: "Alchemy",
        output_id: 7068,
        output_qty: 3,
        reagents: &[(7077, 1)],
    },
];

#[derive(Debug, Default)]
struct RawItemRecord {
    current: u64,
    history: Vec<(u32, u64)>,
    history_lh: Vec<(u32, u64, u64)>,
    available: Option<u32>,
}

fn unix_secs_to_ymd(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", year, m, d)
}

fn auctionator_day_to_ymd(day: u32) -> String {
    let secs = if day > 15_000 {
        (day as i64) * 86_400
    } else {
        AUCTIONATOR_EPOCH_SECS + (day as i64) * 86_400
    };
    unix_secs_to_ymd(secs)
}

fn flavor_wire_name(flavor: crate::models::WowFlavor) -> &'static str {
    match flavor {
        crate::models::WowFlavor::Retail => "retail",
        crate::models::WowFlavor::RetailPtr => "retail_ptr",
        crate::models::WowFlavor::RetailBeta => "retail_beta",
        crate::models::WowFlavor::Classic => "classic",
        crate::models::WowFlavor::ClassicEra => "classic_era",
        crate::models::WowFlavor::ClassicAnniversary => "classic_anniversary",
        crate::models::WowFlavor::ClassicPtr => "classic_ptr",
        crate::models::WowFlavor::Forever => "forever",
        crate::models::WowFlavor::Unknown => "unknown",
    }
}

fn ymd_to_auctionator_day(ymd: &str) -> Option<u32> {
    let mut parts = ymd.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let mp = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let unix_days = era * 146_097 + (doe as i64) - 719_468;
    let secs = unix_days * 86_400;
    let diff = secs - AUCTIONATOR_EPOCH_SECS;
    if diff >= 0 {
        Some((diff / 86_400) as u32)
    } else {
        Some(unix_days.max(1) as u32)
    }
}

fn candles_to_cached_item(id: u32, candles: &[OhlcCandle]) -> Option<CachedMarketItem> {
    if candles.is_empty() {
        return None;
    }
    let mut rec = RawItemRecord::default();
    for c in candles {
        let Some(day) = ymd_to_auctionator_day(&c.day) else {
            continue;
        };
        let close = if c.close > 0 { c.close } else { c.low.max(c.high) };
        if close == 0 {
            continue;
        }
        let lo = if c.low > 0 { c.low } else { close };
        let hi = c.high.max(lo).max(close);
        rec.history.push((day, close));
        rec.history_lh.push((day, lo, hi));
        rec.current = close;
        if c.qty.is_some() {
            rec.available = c.qty;
        }
    }
    if rec.current == 0 && rec.history.is_empty() {
        return None;
    }
    let built = build_cached_item(id, &rec);
    if built.c > 0 {
        Some(built)
    } else {
        None
    }
}

fn server_tuples_to_cached_item(
    id: u32,
    current: u64,
    qty: Option<u32>,
    tuples: &[(String, u64, u64, u64)],
) -> Option<CachedMarketItem> {
    let mut rec = RawItemRecord {
        current,
        history: Vec::with_capacity(tuples.len()),
        history_lh: Vec::with_capacity(tuples.len()),
        available: qty,
    };
    for (ymd, low, high, close) in tuples {
        let Some(day) = ymd_to_auctionator_day(ymd) else {
            continue;
        };
        let p = if *close > 0 { *close } else { (*low).max(*high) };
        if p == 0 {
            continue;
        }
        let lo = if *low > 0 { *low } else { p };
        let hi = (*high).max(lo).max(p);
        rec.history.push((day, p));
        rec.history_lh.push((day, lo, hi));
    }
    if rec.current == 0 && rec.history.is_empty() {
        return None;
    }
    let built = build_cached_item(id, &rec);
    if built.c > 0 {
        Some(built)
    } else {
        None
    }
}

fn url_enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

async fn fetch_remote_candles_batch(
    http: &reqwest::Client,
    base: &str,
    flavor_wire: &str,
    region: &str,
    ruleset: &str,
    realm: &str,
    ids: &[u32],
) -> Vec<CachedMarketItem> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ServerItemCandles {
        item_id: u32,
        candles: Vec<OhlcCandle>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct BatchResp {
        items: Vec<ServerItemCandles>,
    }

    let mut out = Vec::new();
    for chunk in ids.chunks(180) {
        if chunk.is_empty() {
            continue;
        }
        let joined = chunk
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let url = format!(
            "{}/api/v1/candles?flavor={}&region={}&ruleset={}&realm={}&days=30&itemIds={}",
            base,
            url_enc(flavor_wire),
            url_enc(region),
            url_enc(ruleset),
            url_enc(realm),
            joined
        );
        if let Ok(resp) = http
            .get(&url)
            .header("User-Agent", "LiteForge/1.0")
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<BatchResp>().await {
                    for entry in parsed.items {
                        if let Some(ci) = candles_to_cached_item(entry.item_id, &entry.candles) {
                            out.push(ci);
                        }
                    }
                }
            }
        }
    }
    out
}

async fn load_or_fetch_remote_market(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    server_url: Option<&str>,
    preferred_region: &str,
    preferred_realm: Option<&str>,
    extra_ids: &[u32],
) -> Option<RemoteFlavorCache> {
    let base = server_url
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())?;
    let flavor_wire = flavor_wire_name(client.flavor);
    let mem_key = format!("{}|{}", base, flavor_wire);
    let disk_path = cache_dir.join(format!("remote-market-{}.json", flavor_wire));

    let mut required_ids: Vec<u32> = FOREVER_ITEMS
        .iter()
        .chain(EXTRA_CLASSIC_CATALOG.iter())
        .map(|d| d.id)
        .collect();
    for &eid in extra_ids {
        if eid > 0 && !required_ids.contains(&eid) {
            required_ids.push(eid);
        }
    }

    // 1. Check in-memory TTL cache (unless a known remote preferred_realm wasn't fetched yet)
    let cached_hit = mem_remote_cache()
        .lock()
        .ok()
        .and_then(|g| g.get(&mem_key).cloned());
    if let Some((fetched_at, mut cached)) = cached_hit {
        let missing_pref_realm = preferred_realm
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|pref| {
                cached
                    .all_realm_names
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(pref))
                    && !cached
                        .realms
                        .iter()
                        .any(|r| r.realm.eq_ignore_ascii_case(pref))
            })
            .unwrap_or(false);

        if !missing_pref_realm && fetched_at.elapsed() < REMOTE_MARKET_TTL {
            let mut topped_up = false;
            for r in &mut cached.realms {
                if !r.is_full_dump {
                    let missing: Vec<u32> = extra_ids
                        .iter()
                        .copied()
                        .filter(|&id| id > 0 && !r.queried_ids.contains(&id))
                        .collect();
                    if !missing.is_empty() {
                        let extra_fetched = fetch_remote_candles_batch(
                            http,
                            base,
                            flavor_wire,
                            &r.region,
                            &r.ruleset,
                            &r.realm,
                            &missing,
                        )
                        .await;
                        for id in missing {
                            r.queried_ids.insert(id);
                        }
                        let existing_ids: HashSet<u32> = r.items.iter().map(|i| i.id).collect();
                        for ci in extra_fetched {
                            if !existing_ids.contains(&ci.id) {
                                r.items.push(ci);
                            }
                        }
                        topped_up = true;
                    }
                }
            }
            if topped_up {
                if let Ok(mut g) = mem_remote_cache().lock() {
                    g.insert(mem_key, (fetched_at, cached.clone()));
                }
            }
            return Some(cached);
        }
    }

    // 2. Discover available realms on the community server for this WoW flavor
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RemoteRealmSummary {
        region: String,
        ruleset: String,
        realm: String,
        item_count: i64,
        last_updated: i64,
    }

    let realms_url = format!("{}/api/v1/realms?flavor={}", base, url_enc(flavor_wire));
    let realms_resp = http
        .get(&realms_url)
        .header("User-Agent", "LiteForge/1.0")
        .timeout(Duration::from_secs(6))
        .send()
        .await;

    let mut summaries: Vec<RemoteRealmSummary> = match realms_resp {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_default(),
        _ => {
            // Network offline: fall back to persisted remote market snapshot on disk if available
            return fs::read_to_string(&disk_path)
                .ok()
                .and_then(|s| serde_json::from_str::<RemoteFlavorCache>(&s).ok());
        }
    };

    let pref_reg = if preferred_region.trim().is_empty() {
        "us"
    } else {
        preferred_region.trim()
    };
    let pref_realm_norm = preferred_realm
        .map(|s| normalize_realm_key(s, None))
        .filter(|s| !s.is_empty());

    summaries.sort_by(|a, b| {
        let a_pref = pref_realm_norm
            .as_deref()
            .map(|p| normalize_realm_key(&a.realm, None).eq_ignore_ascii_case(p))
            .unwrap_or(false);
        let b_pref = pref_realm_norm
            .as_deref()
            .map(|p| normalize_realm_key(&b.realm, None).eq_ignore_ascii_case(p))
            .unwrap_or(false);
        let a_reg = a.region.eq_ignore_ascii_case(pref_reg);
        let b_reg = b.region.eq_ignore_ascii_case(pref_reg);
        b_pref
            .cmp(&a_pref)
            .then_with(|| b_reg.cmp(&a_reg))
            .then_with(|| b.item_count.cmp(&a.item_count))
            .then_with(|| b.last_updated.cmp(&a.last_updated))
    });

    let mut all_realm_names: Vec<String> = Vec::new();
    for s in &summaries {
        let norm = normalize_realm_key(&s.realm, None);
        if !norm.is_empty() && !all_realm_names.iter().any(|r| r.eq_ignore_ascii_case(&norm)) {
            all_realm_names.push(norm);
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ServerMarketItemWire {
        id: u32,
        c: u64,
        #[serde(default)]
        q: Option<u32>,
        #[serde(default)]
        candles: Vec<(String, u64, u64, u64)>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ServerMarketRespWire {
        last_updated: i64,
        items: Vec<ServerMarketItemWire>,
    }

    let mut remote_realms = Vec::new();
    for s in summaries.into_iter().take(12) {
        let market_url = format!(
            "{}/api/v1/market?flavor={}&region={}&ruleset={}&realm={}&days=30",
            base,
            url_enc(flavor_wire),
            url_enc(&s.region),
            url_enc(&s.ruleset),
            url_enc(&s.realm)
        );
        let mut entry_opt: Option<RemoteRealmEntry> = None;

        if let Ok(resp) = http
            .get(&market_url)
            .header("User-Agent", "LiteForge/1.0")
            .timeout(Duration::from_secs(10))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(parsed) = resp.json::<ServerMarketRespWire>().await {
                    let items: Vec<CachedMarketItem> = parsed
                        .items
                        .into_iter()
                        .filter_map(|w| server_tuples_to_cached_item(w.id, w.c, w.q, &w.candles))
                        .collect();
                    if !items.is_empty() {
                        let count = (s.item_count.max(0) as usize).max(items.len());
                        entry_opt = Some(RemoteRealmEntry {
                            region: s.region.clone(),
                            ruleset: s.ruleset.clone(),
                            realm: normalize_realm_key(&s.realm, None),
                            item_count: count,
                            last_updated: parsed.last_updated.max(s.last_updated).max(0) as u64,
                            is_full_dump: true,
                            queried_ids: HashSet::new(),
                            items,
                        });
                    }
                }
            }
        }

        // Seamless compatibility fallback with `/api/v1/candles` batch endpoint
        if entry_opt.is_none() {
            let items = fetch_remote_candles_batch(
                http,
                base,
                flavor_wire,
                &s.region,
                &s.ruleset,
                &s.realm,
                &required_ids,
            )
            .await;
            if !items.is_empty() {
                let count = (s.item_count.max(0) as usize).max(items.len());
                entry_opt = Some(RemoteRealmEntry {
                    region: s.region,
                    ruleset: s.ruleset,
                    realm: normalize_realm_key(&s.realm, None),
                    item_count: count,
                    last_updated: s.last_updated.max(0) as u64,
                    is_full_dump: false,
                    queried_ids: required_ids.iter().copied().collect(),
                    items,
                });
            }
        }

        if let Some(entry) = entry_opt {
            remote_realms.push(entry);
        }
    }

    let built = RemoteFlavorCache {
        server_url: base.to_string(),
        flavor: flavor_wire.to_string(),
        all_realm_names,
        realms: remote_realms,
    };
    if let Ok(mut g) = mem_remote_cache().lock() {
        g.insert(mem_key, (Instant::now(), built.clone()));
    }
    if !built.realms.is_empty() {
        let _ = fs::create_dir_all(cache_dir);
        if let Ok(json) = serde_json::to_string(&built) {
            let _ = fs::write(&disk_path, json);
        }
    }
    Some(built)
}

struct EffectiveMarketData {
    has_local_scan: bool,
    local_scan_sha256: Option<String>,
    last_auto_uploaded_at: Option<u64>,
    source: String,
    realms: Vec<String>,
    active_realm: String,
    active_ruleset: String,
    last_scanned_at: Option<u64>,
    total_scanned_items: usize,
    items: Vec<CachedMarketItem>,
}

fn merge_cached_items(
    remote: &[CachedMarketItem],
    remote_ts: u64,
    local: &[CachedMarketItem],
    local_ts: u64,
) -> Vec<CachedMarketItem> {
    let mut map: HashMap<u32, RawItemRecord> = HashMap::new();
    let (older, newer) = if local_ts >= remote_ts {
        (remote, local)
    } else {
        (local, remote)
    };
    for src in [older, newer] {
        for ci in src {
            let rec = RawItemRecord {
                current: ci.c,
                history: ci.h.clone(),
                history_lh: ci.hl.clone(),
                available: ci.q,
            };
            merge_raw_item(&mut map, ci.id, rec);
        }
    }
    map.into_iter()
        .map(|(id, rec)| build_cached_item(id, &rec))
        .filter(|it| it.c > 0)
        .collect()
}

async fn resolve_effective_market(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    extra_ids: &[u32],
    server_url: Option<&str>,
    region: &str,
    _ruleset: &str,
) -> EffectiveMarketData {
    let local = load_or_build_market_cache(client, cache_dir);
    let remote = load_or_fetch_remote_market(
        http,
        client,
        cache_dir,
        server_url,
        region,
        preferred_realm,
        extra_ids,
    )
    .await;

    let upload_rec = load_upload_state(cache_dir)
        .clients
        .get(&client.id)
        .cloned();
    let last_auto_uploaded_at = upload_rec
        .as_ref()
        .map(|r| r.last_uploaded_at)
        .filter(|&ts| ts > 0);
    let local_scan_sha256 = local
        .as_ref()
        .map(|l| l.source_sha256.clone())
        .filter(|s| !s.is_empty());

    let has_local_scan = local.is_some();
    let mut realms: Vec<String> = Vec::new();
    if let Some(ref l) = local {
        for r in &l.realms {
            realms.push(r.clone());
        }
    }
    if let Some(ref rem) = remote {
        for r in &rem.realms {
            if !realms.iter().any(|existing| existing.eq_ignore_ascii_case(&r.realm)) {
                realms.push(r.realm.clone());
            }
        }
        for name in &rem.all_realm_names {
            if !realms.iter().any(|existing| existing.eq_ignore_ascii_case(name)) {
                realms.push(name.clone());
            }
        }
    }
    // Also surface any unscanned rulesets (WoW Forever) or servers (Retail/Classic) found in WTF character dirs
    for wtf_r in discover_wtf_realms(client) {
        let prefix_dash = format!("{}-", wtf_r.to_ascii_lowercase());
        let already_covered = realms.iter().any(|existing| {
            existing.eq_ignore_ascii_case(&wtf_r)
                || existing.to_ascii_lowercase().starts_with(&prefix_dash)
        });
        if !already_covered {
            realms.push(wtf_r);
        }
    }

    if realms.is_empty() {
        return EffectiveMarketData {
            has_local_scan: false,
            local_scan_sha256,
            last_auto_uploaded_at,
            source: String::new(),
            realms,
            active_realm: String::new(),
            active_ruleset: String::new(),
            last_scanned_at: None,
            total_scanned_items: 0,
            items: Vec::new(),
        };
    }

    let active_realm = preferred_realm
        .and_then(|pref| realms.iter().find(|r| r.eq_ignore_ascii_case(pref)).cloned())
        .or_else(|| realms.first().cloned())
        .unwrap_or_default();
    let (active_ruleset, _) = derive_upload_coordinates(client.flavor, &active_realm);

    let local_realm = local.as_ref().and_then(|l| {
        l.by_realm
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&active_realm))
            .map(|(_, v)| (v.as_slice(), l.mtime))
    });
    let remote_realm = remote.as_ref().and_then(|rem| {
        rem.realms
            .iter()
            .find(|r| r.realm.eq_ignore_ascii_case(&active_realm))
    });

    match (local_realm, remote_realm) {
        (Some((l_items, l_ts)), Some(r_entry)) => {
            let merged = merge_cached_items(&r_entry.items, r_entry.last_updated, l_items, l_ts);
            let total = merged.len().max(r_entry.item_count);
            let ts = l_ts.max(r_entry.last_updated);
            EffectiveMarketData {
                has_local_scan,
                local_scan_sha256,
                last_auto_uploaded_at,
                source: "hybrid".to_string(),
                realms,
                active_realm,
                active_ruleset,
                last_scanned_at: if ts > 0 { Some(ts) } else { None },
                total_scanned_items: total,
                items: merged,
            }
        }
        (Some((l_items, l_ts)), None) => EffectiveMarketData {
            has_local_scan,
            local_scan_sha256,
            last_auto_uploaded_at,
            source: "local".to_string(),
            realms,
            active_realm,
            active_ruleset,
            last_scanned_at: if l_ts > 0 { Some(l_ts) } else { None },
            total_scanned_items: l_items.len(),
            items: l_items.to_vec(),
        },
        (None, Some(r_entry)) => EffectiveMarketData {
            has_local_scan,
            local_scan_sha256,
            last_auto_uploaded_at,
            source: "community".to_string(),
            realms,
            active_realm,
            active_ruleset,
            last_scanned_at: if r_entry.last_updated > 0 {
                Some(r_entry.last_updated)
            } else {
                None
            },
            total_scanned_items: r_entry.item_count.max(r_entry.items.len()),
            items: r_entry.items.clone(),
        },
        (None, None) => EffectiveMarketData {
            has_local_scan,
            local_scan_sha256,
            last_auto_uploaded_at,
            source: String::new(),
            realms,
            active_realm,
            active_ruleset,
            last_scanned_at: None,
            total_scanned_items: 0,
            items: Vec::new(),
        },
    }
}

async fn upload_realm_items_to_server(
    http: &reqwest::Client,
    client: &WowClient,
    realm_key: &str,
    realm_items: &[CachedMarketItem],
    scanned_at: u64,
    base_url: &str,
    region: &str,
    auth_session: Option<&LiteForgeAuthSession>,
) -> Result<MarketSyncResult, String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct UploadItem<'a> {
        item_id: u32,
        current_copper: u64,
        available_qty: Option<u32>,
        history: &'a [(u32, u64, u64)],
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct UploadPayload<'a> {
        flavor: &'a str,
        region: &'a str,
        ruleset: &'a str,
        realm: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        uploader: Option<String>,
        scanned_at: u64,
        items: Vec<UploadItem<'a>>,
    }

    let (derived_ruleset, norm_realm) = derive_upload_coordinates(client.flavor, realm_key);
    let sess = auth_session
        .filter(|s| !s.token.trim().is_empty())
        .ok_or_else(|| "Sign in with Battle.net first to upload market scans.".to_string())?;
    // Attribute uploads exclusively to the signed-in Battle.net BattleTag (never computer OS USERNAME/USER).
    let uploader = Some(sess.user.battletag.trim().to_string()).filter(|s| !s.is_empty());

    let payload = UploadPayload {
        flavor: flavor_wire_name(client.flavor),
        region: if region.trim().is_empty() {
            "us"
        } else {
            region.trim()
        },
        ruleset: &derived_ruleset,
        realm: &norm_realm,
        uploader,
        scanned_at,
        items: realm_items
            .iter()
            .map(|it| UploadItem {
                item_id: it.id,
                current_copper: it.c,
                available_qty: it.q,
                history: &it.hl,
            })
            .collect(),
    };

    let json_bytes =
        serde_json::to_vec(&payload).map_err(|e| format!("Failed encoding upload: {}", e))?;
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&json_bytes)
        .map_err(|e| format!("Failed compressing upload: {}", e))?;
    let gz_bytes = enc
        .finish()
        .map_err(|e| format!("Failed finishing gzip: {}", e))?;

    let url = format!("{}/api/v1/upload", base_url);
    let req = http
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Content-Encoding", "gzip")
        .header("User-Agent", "LiteForge/1.0")
        .header("Authorization", format!("Bearer {}", sess.token.trim()))
        .body(gz_bytes);
    let resp = req.send().await.map_err(|_| {
        "Could not connect to the market server. Please check your internet connection.".to_string()
    })?;

    if !resp.status().is_success() {
        return Err(format!(
            "Market server could not accept the upload right now (status {}).",
            resp.status().as_u16()
        ));
    }

    let res = resp
        .json::<MarketSyncResult>()
        .await
        .map_err(|_| "Received an invalid response from the market server.".to_string())?;

    // Clear remote cache TTL so subsequent reads immediately reflect the fresh upload
    if let Ok(mut g) = mem_remote_cache().lock() {
        g.clear();
    }
    Ok(res)
}

/// Hashes the client's local AH scan file(s) (`Auctionator.lua` / `Auc-Stat-*.lua`) with SHA-256
/// and automatically uploads any ruleset (WoW Forever) or server (Retail / Classic) whose scan
/// data is new since the last upload.
pub async fn check_and_auto_sync_client(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    server_url: &str,
    region: &str,
    auth_session: Option<&LiteForgeAuthSession>,
) -> Result<MarketAutoSyncResult, String> {
    let _guard = auto_sync_lock().lock().await;

    let base = server_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Ok(MarketAutoSyncResult {
            client_id: client.id.clone(),
            uploaded: false,
            uploaded_realms: Vec::new(),
            total_accepted: 0,
            file_sha256: None,
            last_uploaded_at: None,
        });
    }

    let sources = find_all_ah_source_files(client);
    let Some(file_sha256) = compute_ah_sources_sha256(&sources) else {
        return Ok(MarketAutoSyncResult {
            client_id: client.id.clone(),
            uploaded: false,
            uploaded_realms: Vec::new(),
            total_accepted: 0,
            file_sha256: None,
            last_uploaded_at: None,
        });
    };

    let norm_region = if region.trim().is_empty() {
        "us".to_string()
    } else {
        region.trim().to_ascii_lowercase()
    };

    let mut state = load_upload_state(cache_dir);
    let existing = state.clients.get(&client.id).cloned().unwrap_or_default();

    // Fast SHA-256 gate: if the scan file(s) we parse have the exact same SHA-256 digest as our
    // last completed sync for this server & region, skip without parsing Lua or touching the network.
    if existing.file_sha256 == file_sha256
        && existing.server_url == base
        && existing.region == norm_region
    {
        return Ok(MarketAutoSyncResult {
            client_id: client.id.clone(),
            uploaded: false,
            uploaded_realms: Vec::new(),
            total_accepted: 0,
            file_sha256: Some(file_sha256),
            last_uploaded_at: if existing.last_uploaded_at > 0 {
                Some(existing.last_uploaded_at)
            } else {
                None
            },
        });
    }

    let Some(cache) = load_or_build_market_cache_with_sha(client, cache_dir, Some(&file_sha256))
    else {
        return Ok(MarketAutoSyncResult {
            client_id: client.id.clone(),
            uploaded: false,
            uploaded_realms: Vec::new(),
            total_accepted: 0,
            file_sha256: Some(file_sha256),
            last_uploaded_at: if existing.last_uploaded_at > 0 {
                Some(existing.last_uploaded_at)
            } else {
                None
            },
        });
    };

    // Require Battle.net login for uploads: keep the parsed scan cached on local disk and leave
    // `market-upload-state.json` un-advanced so LiteForge automatically catches up as soon as the
    // user signs in with Battle.net.
    if auth_session
        .filter(|s| !s.token.trim().is_empty())
        .is_none()
    {
        return Ok(MarketAutoSyncResult {
            client_id: client.id.clone(),
            uploaded: false,
            uploaded_realms: Vec::new(),
            total_accepted: 0,
            file_sha256: Some(file_sha256),
            last_uploaded_at: if existing.last_uploaded_at > 0 {
                Some(existing.last_uploaded_at)
            } else {
                None
            },
        });
    }

    // Prioritize the user's selected ruleset/server first, followed by any other rulesets/servers
    // in the scan file that have new data.
    let mut ordered_realms: Vec<String> = Vec::with_capacity(cache.realms.len());
    if let Some(pref) = preferred_realm {
        if let Some(matched) = cache.realms.iter().find(|r| r.eq_ignore_ascii_case(pref)) {
            ordered_realms.push(matched.clone());
        }
    }
    for r in &cache.realms {
        if !ordered_realms.iter().any(|x| x.eq_ignore_ascii_case(r)) {
            ordered_realms.push(r.clone());
        }
    }

    let same_destination = existing.server_url == base && existing.region == norm_region;
    let mut next_rec = if same_destination {
        existing.clone()
    } else {
        ClientUploadRecord {
            server_url: base.to_string(),
            region: norm_region.clone(),
            ..Default::default()
        }
    };
    next_rec.server_url = base.to_string();
    next_rec.region = norm_region;

    let mut uploaded_realms = Vec::new();
    let mut total_accepted = 0usize;
    let mut first_err: Option<String> = None;

    for realm_key in &ordered_realms {
        let Some(items) = cache.by_realm.get(realm_key) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        let r_lower = realm_key.to_ascii_lowercase();
        let r_hash = compute_realm_items_sha256(items);
        if same_destination && next_rec.realm_hashes.get(&r_lower) == Some(&r_hash) {
            continue;
        }

        match upload_realm_items_to_server(
            http,
            client,
            realm_key,
            items,
            cache.mtime,
            base,
            region,
            auth_session,
        )
        .await
        {
            Ok(res) => {
                let ts = now_unix_secs();
                next_rec.realm_hashes.insert(r_lower, r_hash);
                next_rec.last_uploaded_at = ts;
                next_rec.uploader_battletag = auth_session
                    .map(|s| s.user.battletag.trim().to_string())
                    .filter(|s| !s.is_empty());
                uploaded_realms.push(realm_key.clone());
                total_accepted += res.accepted;
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }

    if first_err.is_none() {
        // All changed realms succeeded (or file rewrite had identical parsed prices): mark file SHA-256 synced!
        next_rec.file_sha256 = file_sha256.clone();
    }
    state.clients.insert(client.id.clone(), next_rec.clone());
    save_upload_state(cache_dir, &state);

    if let Some(err) = first_err {
        if uploaded_realms.is_empty() {
            return Err(err);
        }
    }

    Ok(MarketAutoSyncResult {
        client_id: client.id.clone(),
        uploaded: !uploaded_realms.is_empty(),
        uploaded_realms,
        total_accepted,
        file_sha256: Some(file_sha256),
        last_uploaded_at: if next_rec.last_uploaded_at > 0 {
            Some(next_rec.last_uploaded_at)
        } else {
            None
        },
    })
}

pub async fn sync_market_to_server(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    server_url: &str,
    region: &str,
    _ruleset: &str,
    auth_session: Option<&LiteForgeAuthSession>,
) -> Result<MarketSyncResult, String> {
    let base = server_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Market Server URL is not configured in Settings.".to_string());
    }
    let cache = load_or_build_market_cache(client, cache_dir)
        .ok_or_else(|| "No local Auctionator scan found to upload.".to_string())?;
    let active_realm = preferred_realm
        .and_then(|pref| {
            cache
                .realms
                .iter()
                .find(|r| r.eq_ignore_ascii_case(pref))
                .cloned()
        })
        .or_else(|| cache.realms.first().cloned())
        .ok_or_else(|| "No realm found in Auctionator database.".to_string())?;
    let realm_items = cache
        .by_realm
        .get(&active_realm)
        .ok_or_else(|| format!("No items cached for realm {}", active_realm))?;

    let res = upload_realm_items_to_server(
        http,
        client,
        &active_realm,
        realm_items,
        cache.mtime,
        base,
        region,
        auth_session,
    )
    .await?;

    // Record the uploaded realm hash so the 10-minute auto-sync won't redundantly re-upload it
    let mut state = load_upload_state(cache_dir);
    let norm_region = if region.trim().is_empty() {
        "us".to_string()
    } else {
        region.trim().to_ascii_lowercase()
    };
    let rec = state.clients.entry(client.id.clone()).or_default();
    rec.server_url = base.to_string();
    rec.region = norm_region;
    rec.last_uploaded_at = now_unix_secs();
    rec.uploader_battletag = auth_session
        .map(|s| s.user.battletag.trim().to_string())
        .filter(|s| !s.is_empty());
    rec.realm_hashes.insert(
        active_realm.to_ascii_lowercase(),
        compute_realm_items_sha256(realm_items),
    );
    let all_realms_synced = cache.realms.iter().all(|r| {
        cache
            .by_realm
            .get(r)
            .map(|its| {
                rec.realm_hashes.get(&r.to_ascii_lowercase())
                    == Some(&compute_realm_items_sha256(its))
            })
            .unwrap_or(true)
    });
    if all_realms_synced && !cache.source_sha256.is_empty() {
        rec.file_sha256 = cache.source_sha256.clone();
    }
    save_upload_state(cache_dir, &state);

    Ok(res)
}

pub async fn get_item_candles(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    item_id: u32,
    days: u32,
    server_url: Option<&str>,
    region: &str,
    _ruleset: &str,
) -> ItemCandlesResponse {
    let cache = load_or_build_market_cache(client, cache_dir);
    let remote = load_or_fetch_remote_market(
        http,
        client,
        cache_dir,
        server_url,
        region,
        preferred_realm,
        &[item_id],
    )
    .await;

    let active_realm = preferred_realm
        .map(|s| s.to_string())
        .or_else(|| cache.as_ref().and_then(|c| c.realms.first().cloned()))
        .or_else(|| {
            remote
                .as_ref()
                .and_then(|r| r.realms.first().map(|e| e.realm.clone()))
        })
        .unwrap_or_default();

    // Match server realm coordinates (region/ruleset) if discovered via /api/v1/realms,
    // otherwise derive ruleset from Forever ruleset or Retail/Classic server.
    let matched_remote = remote.as_ref().and_then(|rem| {
        rem.realms
            .iter()
            .find(|r| r.realm.eq_ignore_ascii_case(&active_realm))
    });
    let eff_region = matched_remote
        .map(|r| r.region.as_str())
        .unwrap_or_else(|| if region.trim().is_empty() { "us" } else { region.trim() });
    let (derived_ruleset, _) = derive_upload_coordinates(client.flavor, &active_realm);
    let eff_ruleset = matched_remote
        .map(|r| r.ruleset.as_str())
        .unwrap_or(derived_ruleset.as_str());

    // 1. Try community server first if configured
    if let Some(base) = server_url
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
    {
        if !active_realm.is_empty() {
            let url = format!(
                "{}/api/v1/item/{}/candles?flavor={}&region={}&ruleset={}&realm={}&days={}",
                base,
                item_id,
                flavor_wire_name(client.flavor),
                url_enc(eff_region),
                url_enc(eff_ruleset),
                url_enc(&active_realm),
                days.clamp(1, 365)
            );
            #[derive(Deserialize)]
            struct ServerItemCandles {
                candles: Vec<OhlcCandle>,
            }
            if let Ok(resp) = http
                .get(&url)
                .header("User-Agent", "LiteForge/1.0")
                .timeout(Duration::from_secs(8))
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(parsed) = resp.json::<ServerItemCandles>().await {
                        if !parsed.candles.is_empty() {
                            return ItemCandlesResponse {
                                item_id,
                                source: "community".to_string(),
                                candles: parsed.candles,
                            };
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback: build daily OHLC candles from local or cached remote item history
    let mut candles = Vec::new();
    let local_item = cache.as_ref().and_then(|c| {
        c.by_realm
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&active_realm))
            .and_then(|(_, items)| items.iter().find(|it| it.id == item_id))
            .map(|it| (it, c.mtime))
    });
    let fallback_item = local_item.or_else(|| {
        matched_remote.and_then(|r| {
            r.items
                .iter()
                .find(|it| it.id == item_id)
                .map(|it| (it, r.last_updated))
        })
    });

    if let Some((item, mtime)) = fallback_item {
        let mut prev_close: Option<u64> = None;
        let source_hl: Vec<(u32, u64, u64)> = if !item.hl.is_empty() {
            item.hl.clone()
        } else {
            item.h.iter().map(|&(d, p)| (d, p, p)).collect()
        };
        let start = source_hl.len().saturating_sub(days as usize);
        for &(day, lo, hi) in &source_hl[start..] {
            let low = if lo > 0 { lo } else { hi };
            let high = if hi >= low { hi } else { low };
            let close = if lo > 0 && hi > 0 { (lo + hi) / 2 } else { low };
            let open = prev_close.unwrap_or(low).clamp(low, high);
            candles.push(OhlcCandle {
                day: auctionator_day_to_ymd(day),
                open,
                high,
                low,
                close,
                qty: None,
                samples: 1,
            });
            prev_close = Some(close);
        }
        if let Some(last) = candles.last_mut() {
            if item.c > 0 {
                last.close = item.c;
                last.high = last.high.max(item.c);
                last.low = last.low.min(item.c);
                last.qty = item.q;
            }
        } else if item.c > 0 {
            candles.push(OhlcCandle {
                day: unix_secs_to_ymd(mtime as i64),
                open: item.c,
                high: item.c,
                low: item.c,
                close: item.c,
                qty: item.q,
                samples: 1,
            });
        }
    }

    ItemCandlesResponse {
        item_id,
        source: if local_item.is_some() {
            "local".to_string()
        } else {
            "community".to_string()
        },
        candles,
    }
}

pub async fn read_market_snapshot(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    extra_items: &[MarketListItem],
    server_url: Option<&str>,
    region: &str,
    ruleset: &str,
) -> MarketSnapshot {
    let extra_ids: Vec<u32> = extra_items.iter().map(|i| i.item_id).collect();
    let eff = resolve_effective_market(
        http,
        client,
        cache_dir,
        preferred_realm,
        &extra_ids,
        server_url,
        region,
        ruleset,
    )
    .await;

    if eff.items.is_empty() {
        return MarketSnapshot {
            has_data: false,
            has_local_scan: eff.has_local_scan,
            source: eff.source,
            realms: eff.realms,
            active_realm: eff.active_realm,
            active_ruleset: eff.active_ruleset,
            last_scanned_at: eff.last_scanned_at,
            last_auto_uploaded_at: eff.last_auto_uploaded_at,
            local_scan_sha256: eff.local_scan_sha256,
            total_scanned_items: 0,
            items: Vec::new(),
            cooldown_profits: Vec::new(),
        };
    }

    let by_id: HashMap<u32, &CachedMarketItem> =
        eff.items.iter().map(|it| (it.id, it)).collect();
    let name_cache = load_item_name_cache(cache_dir);

    let mut price_by_id: HashMap<u32, u64> = HashMap::new();
    let mut items: Vec<MarketItemTrend> = Vec::new();

    for def in FOREVER_ITEMS {
        if let Some(&ci) = by_id.get(&def.id) {
            let trend = cached_item_to_trend(ci, def.name.to_string(), def.category.to_string());
            price_by_id.insert(def.id, trend.current_copper);
            items.push(trend);
        }
    }

    let mut seen_ids: HashSet<u32> = FOREVER_ITEMS.iter().map(|d| d.id).collect();
    for extra in extra_items {
        if !seen_ids.insert(extra.item_id) {
            continue;
        }
        if let Some(&ci) = by_id.get(&extra.item_id) {
            let cat = extra.category.as_deref().unwrap_or("Custom").to_string();
            let label = if !extra.name.trim().is_empty() {
                extra.name.clone()
            } else {
                lookup_item_name(extra.item_id, &name_cache).0
            };
            let trend = cached_item_to_trend(ci, label, cat);
            price_by_id.insert(extra.item_id, trend.current_copper);
            items.push(trend);
        }
    }

    // For non-Classic flavors (e.g. Retail / MoP) where Classic staple IDs aren't listed,
    // surface the highest-volume scanned items so the default Market board is immediately populated.
    if items.is_empty() && !eff.items.is_empty() {
        let mut sample: Vec<&CachedMarketItem> = eff.items.iter().collect();
        sample.sort_by(|a, b| {
            b.q.unwrap_or(0)
                .cmp(&a.q.unwrap_or(0))
                .then_with(|| b.h.len().cmp(&a.h.len()))
                .then_with(|| b.c.cmp(&a.c))
        });
        for ci in sample.into_iter().take(36) {
            let (label, cat) = lookup_item_name(ci.id, &name_cache);
            items.push(cached_item_to_trend(ci, label, cat.to_string()));
        }
    }

    // Compute Cooldown Profits from live or historic prices
    let mut cooldown_profits: Vec<CooldownProfit> = Vec::new();
    for recipe in FOREVER_COOLDOWN_RECIPES {
        let Some(&out_unit) = price_by_id.get(&recipe.output_id) else {
            continue;
        };
        let mut reagent_total: u64 = 0;
        let mut missing_reagent = false;
        let mut breakdown = Vec::new();
        for &(rid, rqty) in recipe.reagents {
            if let Some(&rp) = price_by_id.get(&rid) {
                reagent_total += rp * (rqty as u64);
                let rname = FOREVER_ITEMS
                    .iter()
                    .find(|i| i.id == rid)
                    .map(|i| i.name)
                    .unwrap_or("Reagent");
                breakdown.push(if rqty > 1 {
                    format!("{}x {}", rqty, rname)
                } else {
                    rname.to_string()
                });
            } else {
                missing_reagent = true;
                break;
            }
        }
        if missing_reagent {
            continue;
        }
        let output_total = out_unit * (recipe.output_qty as u64);
        let profit_copper = (output_total as i64) - (reagent_total as i64);
        cooldown_profits.push(CooldownProfit {
            name: recipe.name.to_string(),
            match_key: recipe.match_key.to_string(),
            profession: recipe.profession.to_string(),
            output_copper: output_total,
            reagent_copper: reagent_total,
            profit_copper,
            reagents_summary: breakdown.join(" + "),
        });
    }
    cooldown_profits.sort_by(|a, b| b.profit_copper.cmp(&a.profit_copper));

    MarketSnapshot {
        has_data: !eff.items.is_empty(),
        has_local_scan: eff.has_local_scan,
        source: eff.source,
        realms: eff.realms,
        active_realm: eff.active_realm,
        active_ruleset: eff.active_ruleset,
        last_scanned_at: eff.last_scanned_at,
        last_auto_uploaded_at: eff.last_auto_uploaded_at,
        local_scan_sha256: eff.local_scan_sha256,
        total_scanned_items: eff.total_scanned_items,
        items,
        cooldown_profits,
    }
}

#[allow(dead_code)]
fn empty_snapshot() -> MarketSnapshot {
    MarketSnapshot {
        has_data: false,
        has_local_scan: false,
        source: String::new(),
        realms: Vec::new(),
        active_realm: String::new(),
        active_ruleset: String::new(),
        last_scanned_at: None,
        last_auto_uploaded_at: None,
        local_scan_sha256: None,
        total_scanned_items: 0,
        items: Vec::new(),
        cooldown_profits: Vec::new(),
    }
}

#[allow(dead_code)]
fn build_item_trend(id: u32, name: &str, category: &str, rec: &RawItemRecord) -> MarketItemTrend {
    let mut pts = rec.history.clone();
    pts.sort_by_key(|(d, _)| *d);
    if pts.len() > 30 {
        pts = pts[pts.len() - 30..].to_vec();
    }

    let current = if rec.current > 0 {
        rec.current
    } else {
        pts.last().map(|(_, p)| *p).unwrap_or(0)
    };

    let avg_30d = if pts.is_empty() {
        current
    } else {
        pts.iter().map(|(_, p)| *p).sum::<u64>() / (pts.len() as u64)
    };
    let last_7 = if pts.len() > 7 {
        &pts[pts.len() - 7..]
    } else {
        &pts[..]
    };
    let avg_7d = if last_7.is_empty() {
        current
    } else {
        last_7.iter().map(|(_, p)| *p).sum::<u64>() / (last_7.len() as u64)
    };
    let min_30d = pts.iter().map(|(_, p)| *p).min().unwrap_or(current);
    let max_30d = pts.iter().map(|(_, p)| *p).max().unwrap_or(current);

    let pct_vs_avg = if avg_30d > 0 {
        (((current as f64) - (avg_30d as f64)) / (avg_30d as f64)) * 100.0
    } else {
        0.0
    };
    let signal = if pct_vs_avg <= -10.0 {
        "buy"
    } else if pct_vs_avg >= 15.0 {
        "sell"
    } else {
        "fair"
    };

    MarketItemTrend {
        item_id: id,
        name: name.to_string(),
        category: category.to_string(),
        current_copper: current,
        avg_7d_copper: avg_7d,
        avg_30d_copper: avg_30d,
        min_30d_copper: min_30d,
        max_30d_copper: max_30d,
        pct_vs_avg: (pct_vs_avg * 10.0).round() / 10.0,
        signal: signal.to_string(),
        available_qty: rec.available,
        history: pts
            .into_iter()
            .map(|(day, copper)| MarketPricePoint { day, copper })
            .collect(),
    }
}

// --- Streaming zero-bloat Auctionator.lua parser (handles 20MB+ files in milliseconds) ---

#[allow(dead_code)]
struct ParsedAuctionator {
    realms: Vec<String>,
    active_realm: String,
    items: HashMap<u32, RawItemRecord>,
}

struct Scanner<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Scanner<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            p: 0,
        }
    }

    fn from_bytes(b: &'a [u8]) -> Self {
        Self { b, p: 0 }
    }

    fn is_at_long_string(&mut self) -> bool {
        self.skip_ws();
        if self.b.get(self.p) != Some(&b'[') {
            return false;
        }
        let mut k = self.p + 1;
        while self.b.get(k) == Some(&b'=') {
            k += 1;
        }
        self.b.get(k) == Some(&b'[')
    }

    fn parse_long_byte_string(&mut self) -> Option<Vec<u8>> {
        self.skip_ws();
        if self.b.get(self.p) != Some(&b'[') {
            return None;
        }
        let mut k = self.p + 1;
        while self.b.get(k) == Some(&b'=') {
            k += 1;
        }
        if self.b.get(k) != Some(&b'[') {
            return None;
        }
        let eq_count = k - (self.p + 1);
        let mut body_start = k + 1;
        if self.b.get(body_start..body_start + 2) == Some(b"\r\n") {
            body_start += 2;
        } else if self.b.get(body_start) == Some(&b'\n') {
            body_start += 1;
        }

        let mut close = Vec::with_capacity(eq_count + 2);
        close.push(b']');
        close.resize(eq_count + 1, b'=');
        close.push(b']');

        let rest = &self.b[body_start..];
        let rel_end = rest
            .windows(close.len())
            .position(|w| w == close.as_slice())?;
        self.p = body_start + rel_end + close.len();
        Some(rest[..rel_end].to_vec())
    }

    /// Parses a Lua string literal into raw bytes, handling all Lua escapes
    /// (\n, \r, \t, \\, \", \', decimal \ddd, hex \xHH, \z, \u{...}, and escaped Windows CRLF \\\r\n -> 0x0a).
    fn parse_lua_byte_string(&mut self) -> Option<Vec<u8>> {
        self.skip_ws();
        if self.is_at_long_string() {
            return self.parse_long_byte_string();
        }
        let q = *self.b.get(self.p)?;
        if q != b'"' && q != b'\'' {
            return None;
        }
        self.p += 1;
        let mut buf = Vec::new();
        while self.p < self.b.len() {
            let c = self.b[self.p];
            self.p += 1;
            if c == q {
                return Some(buf);
            }
            if c == b'\\' && self.p < self.b.len() {
                let next = self.b[self.p];
                self.p += 1;
                match next {
                    b'n' | b'\n' => buf.push(b'\n'),
                    b'\r' => {
                        if self.b.get(self.p) == Some(&b'\n') {
                            self.p += 1;
                        }
                        buf.push(b'\n');
                    }
                    b'r' => buf.push(b'\r'),
                    b't' => buf.push(b'\t'),
                    b'a' => buf.push(0x07),
                    b'b' => buf.push(0x08),
                    b'f' => buf.push(0x0c),
                    b'v' => buf.push(0x0b),
                    b'\\' => buf.push(b'\\'),
                    b'"' => buf.push(b'"'),
                    b'\'' => buf.push(b'\''),
                    b'z' => {
                        while self.p < self.b.len() && self.b[self.p].is_ascii_whitespace() {
                            self.p += 1;
                        }
                    }
                    b'x' => {
                        if let Some(hex_slice) = self.b.get(self.p..self.p + 2) {
                            if let Ok(hex_str) = std::str::from_utf8(hex_slice) {
                                if let Ok(byte_val) = u8::from_str_radix(hex_str, 16) {
                                    buf.push(byte_val);
                                    self.p += 2;
                                    continue;
                                }
                            }
                        }
                        buf.push(b'x');
                    }
                    b'u' if self.b.get(self.p) == Some(&b'{') => {
                        self.p += 1;
                        let start_hex = self.p;
                        while self.p < self.b.len() && self.b[self.p] != b'}' {
                            self.p += 1;
                        }
                        if let Ok(hex_str) = std::str::from_utf8(&self.b[start_hex..self.p]) {
                            if let Ok(cp) = u32::from_str_radix(hex_str, 16) {
                                if let Some(ch) = char::from_u32(cp) {
                                    let mut tmp = [0u8; 4];
                                    buf.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                                }
                            }
                        }
                        if self.b.get(self.p) == Some(&b'}') {
                            self.p += 1;
                        }
                    }
                    b'0'..=b'9' => {
                        let mut val = (next - b'0') as u16;
                        for _ in 0..2 {
                            if let Some(&d) = self.b.get(self.p) {
                                if d.is_ascii_digit() {
                                    val = val * 10 + (d - b'0') as u16;
                                    self.p += 1;
                                } else {
                                    break;
                                }
                            }
                        }
                        buf.push((val & 0xff) as u8);
                    }
                    other => buf.push(other),
                }
            } else {
                buf.push(c);
            }
        }
        Some(buf)
    }

    fn skip_ws(&mut self) {
        while self.p < self.b.len() {
            let c = self.b[self.p];
            if c.is_ascii_whitespace() {
                self.p += 1;
            } else if c == b'-' && self.b.get(self.p + 1) == Some(&b'-') {
                self.p += 2;
                if self.b.get(self.p) == Some(&b'[') {
                    let mut k = self.p + 1;
                    while self.b.get(k) == Some(&b'=') {
                        k += 1;
                    }
                    if self.b.get(k) == Some(&b'[') {
                        let _ = self.parse_long_byte_string();
                        continue;
                    }
                }
                while self.p < self.b.len() && self.b[self.p] != b'\n' {
                    self.p += 1;
                }
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.p).copied()
    }

    fn parse_string(&mut self) -> Option<String> {
        self.skip_ws();
        let q = *self.b.get(self.p)?;
        if q != b'"' && q != b'\'' {
            return None;
        }
        self.p += 1;
        let mut buf = Vec::new();
        while self.p < self.b.len() {
            let c = self.b[self.p];
            self.p += 1;
            if c == q {
                return Some(String::from_utf8_lossy(&buf).into_owned());
            }
            if c == b'\\' && self.p < self.b.len() {
                buf.push(self.b[self.p]);
                self.p += 1;
            } else {
                buf.push(c);
            }
        }
        Some(String::from_utf8_lossy(&buf).into_owned())
    }

    fn parse_u64(&mut self) -> Option<u64> {
        self.skip_ws();
        let start = self.p;
        if self.b.get(self.p) == Some(&b'-') {
            self.p += 1;
        }
        let mut has_digit = false;
        while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
            has_digit = true;
            self.p += 1;
        }
        if self.b.get(self.p) == Some(&b'.') {
            self.p += 1;
            while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
                has_digit = true;
                self.p += 1;
            }
        }
        if has_digit && matches!(self.b.get(self.p), Some(b'e') | Some(b'E')) {
            self.p += 1;
            if matches!(self.b.get(self.p), Some(b'+') | Some(b'-')) {
                self.p += 1;
            }
            while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
                self.p += 1;
            }
        }
        if !has_digit {
            self.p = start;
            return None;
        }
        let s = std::str::from_utf8(&self.b[start..self.p]).ok()?;
        let val: f64 = s.parse().ok()?;
        if val < 0.0 || !val.is_finite() {
            return None;
        }
        Some(val.round() as u64)
    }

    fn skip_value(&mut self) {
        let Some(c) = self.peek() else { return };
        match c {
            b'{' => {
                self.p += 1;
                let mut depth = 1usize;
                while self.p < self.b.len() && depth > 0 {
                    let ch = self.b[self.p];
                    self.p += 1;
                    match ch {
                        b'"' | b'\'' => {
                            let q = ch;
                            while self.p < self.b.len() {
                                let sc = self.b[self.p];
                                self.p += 1;
                                if sc == b'\\' && self.p < self.b.len() {
                                    self.p += 1;
                                } else if sc == q {
                                    break;
                                }
                            }
                        }
                        b'-' if self.b.get(self.p) == Some(&b'-') => {
                            while self.p < self.b.len() && self.b[self.p] != b'\n' {
                                self.p += 1;
                            }
                        }
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        _ => {}
                    }
                }
            }
            b'"' | b'\'' => {
                let _ = self.parse_lua_byte_string();
            }
            b'[' if self.is_at_long_string() => {
                let _ = self.parse_long_byte_string();
            }
            _ => {
                while self.p < self.b.len() {
                    let ch = self.b[self.p];
                    if ch == b',' || ch == b'}' || ch == b';' || ch.is_ascii_whitespace() {
                        break;
                    }
                    self.p += 1;
                }
            }
        }
    }

    fn parse_key(&mut self) -> Option<String> {
        let c = self.peek()?;
        if c == b'[' {
            self.p += 1;
            let k = match self.peek()? {
                b'"' | b'\'' => self.parse_string()?,
                _ => self.parse_u64()?.to_string(),
            };
            if self.peek() == Some(b']') {
                self.p += 1;
            }
            if self.peek() == Some(b'=') {
                self.p += 1;
            }
            Some(k)
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = self.p;
            while self.p < self.b.len()
                && (self.b[self.p].is_ascii_alphanumeric() || self.b[self.p] == b'_')
            {
                self.p += 1;
            }
            let k = std::str::from_utf8(&self.b[start..self.p]).ok()?.to_string();
            if self.peek() == Some(b'=') {
                self.p += 1;
            }
            Some(k)
        } else {
            None
        }
    }

    fn parse_day_map(&mut self) -> Vec<(u32, u64)> {
        let mut out = Vec::new();
        if self.peek() != Some(b'{') {
            self.skip_value();
            return out;
        }
        self.p += 1;
        loop {
            let Some(c) = self.peek() else { break };
            if c == b'}' {
                self.p += 1;
                break;
            }
            if c == b',' || c == b';' {
                self.p += 1;
                continue;
            }
            if let Some(k) = self.parse_key() {
                if let (Ok(day), Some(val)) = (k.parse::<u32>(), self.parse_u64()) {
                    out.push((day, val));
                } else {
                    self.skip_value();
                }
            } else {
                self.skip_value();
            }
        }
        out
    }

    fn parse_item_table(&mut self) -> RawItemRecord {
        let mut rec = RawItemRecord::default();
        if self.peek() != Some(b'{') {
            self.skip_value();
            return rec;
        }
        self.p += 1;
        let mut high_map: HashMap<u32, u64> = HashMap::new();
        let mut low_map: HashMap<u32, u64> = HashMap::new();
        let mut avail_map: Vec<(u32, u64)> = Vec::new();

        loop {
            let Some(c) = self.peek() else { break };
            if c == b'}' {
                self.p += 1;
                break;
            }
            if c == b',' || c == b';' {
                self.p += 1;
                continue;
            }
            let Some(k) = self.parse_key() else {
                self.skip_value();
                continue;
            };
            match k.as_str() {
                "m" | "mr" => {
                    if let Some(v) = self.parse_u64() {
                        rec.current = v;
                    } else {
                        self.skip_value();
                    }
                }
                "h" => {
                    for (d, v) in self.parse_day_map() {
                        high_map.insert(d, v);
                    }
                }
                "l" => {
                    for (d, v) in self.parse_day_map() {
                        low_map.insert(d, v);
                    }
                }
                "a" => {
                    avail_map = self.parse_day_map();
                }
                other if other.starts_with('H') => {
                    if let (Ok(d), Some(v)) = (other[1..].parse::<u32>(), self.parse_u64()) {
                        high_map.insert(d, v);
                    } else {
                        self.skip_value();
                    }
                }
                other if other.starts_with('L') => {
                    if let (Ok(d), Some(v)) = (other[1..].parse::<u32>(), self.parse_u64()) {
                        low_map.insert(d, v);
                    } else {
                        self.skip_value();
                    }
                }
                _ => self.skip_value(),
            }
        }

        // Prefer daily low if available, otherwise daily high-of-lows; keep both (day, low, high) for OHLC candles
        let mut all_days: HashSet<u32> = high_map.keys().copied().collect();
        all_days.extend(low_map.keys().copied());
        for d in all_days {
            let lo = low_map.get(&d).copied();
            let hi = high_map.get(&d).copied();
            if let Some(v) = lo.or(hi) {
                rec.history.push((d, v));
                let low_val = lo.unwrap_or(v);
                let high_val = hi.unwrap_or(low_val).max(low_val);
                rec.history_lh.push((d, low_val, high_val));
            }
        }
        if let Some((_, qty)) = avail_map.into_iter().max_by_key(|(d, _)| *d) {
            rec.available = Some(qty as u32);
        }
        rec
    }
}

#[cfg(test)]
fn resolve_item_id(
    key: &str,
    target_ids: &HashSet<u32>,
    name_to_id: &HashMap<String, u32>,
) -> Option<u32> {
    // Modern Auctionator keys: "12360" or "g:12360:..."
    let numeric_part = key.strip_prefix("g:").unwrap_or(key).split(':').next()?;
    if let Ok(id) = numeric_part.parse::<u32>() {
        if target_ids.contains(&id) {
            return Some(id);
        }
        return None;
    }
    name_to_id.get(&key.to_ascii_lowercase()).copied()
}

#[cfg(test)]
fn parse_auctionator_db(
    raw: &str,
    preferred_realm: Option<&str>,
    target_ids: &HashSet<u32>,
    name_to_id: &HashMap<String, u32>,
) -> ParsedAuctionator {
    let Some(idx) = raw.find("AUCTIONATOR_PRICE_DATABASE") else {
        return ParsedAuctionator {
            realms: Vec::new(),
            active_realm: String::new(),
            items: HashMap::new(),
        };
    };
    let after = &raw[idx..];
    let Some(eq) = after.find('=') else {
        return ParsedAuctionator {
            realms: Vec::new(),
            active_realm: String::new(),
            items: HashMap::new(),
        };
    };

    let mut sc = Scanner::new(&after[eq + 1..]);
    if sc.peek() != Some(b'{') {
        return ParsedAuctionator {
            realms: Vec::new(),
            active_realm: String::new(),
            items: HashMap::new(),
        };
    }
    sc.p += 1;

    // Collect realm byte ranges so we only parse the active realm's items (zero wasted work!)
    let mut realm_offsets: Vec<(String, usize)> = Vec::new();
    loop {
        let Some(c) = sc.peek() else { break };
        if c == b'}' {
            break;
        }
        if c == b',' || c == b';' {
            sc.p += 1;
            continue;
        }
        let Some(k) = sc.parse_key() else {
            sc.skip_value();
            continue;
        };
        if k.starts_with("__") {
            sc.skip_value();
            continue;
        }
        let val_start = sc.p;
        if sc.peek() == Some(b'{') {
            realm_offsets.push((k, val_start));
        }
        sc.skip_value();
    }

    if realm_offsets.is_empty() {
        return ParsedAuctionator {
            realms: Vec::new(),
            active_realm: String::new(),
            items: HashMap::new(),
        };
    }

    let realms: Vec<String> = realm_offsets.iter().map(|(r, _)| r.clone()).collect();
    let chosen_idx = preferred_realm
        .and_then(|pref| realms.iter().position(|r| r.eq_ignore_ascii_case(pref)))
        .unwrap_or(0);
    let (active_realm, start_pos) = realm_offsets[chosen_idx].clone();

    let mut items: HashMap<u32, RawItemRecord> = HashMap::new();
    sc.p = start_pos;
    if sc.peek() == Some(b'{') {
        sc.p += 1;
        loop {
            let Some(c) = sc.peek() else { break };
            if c == b'}' {
                break;
            }
            if c == b',' || c == b';' {
                sc.p += 1;
                continue;
            }
            let Some(item_key) = sc.parse_key() else {
                sc.skip_value();
                continue;
            };
            if let Some(id) = resolve_item_id(&item_key, target_ids, name_to_id) {
                let rec = sc.parse_item_table();
                items.insert(id, rec);
            } else {
                sc.skip_value();
            }
        }
    }

    ParsedAuctionator {
        realms,
        active_realm,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modern_auctionator_price_database_and_computes_trends() {
        let sample = r#"
AUCTIONATOR_PRICE_DATABASE = {
  ["__dbversion"] = 4,
  ["Forever-Realm"] = {
    ["12360"] = {
      ["m"] = 680000,
      ["h"] = { ["2150"] = 640000, ["2151"] = 680000 },
      ["l"] = { ["2150"] = 600000, ["2151"] = 660000 },
      ["a"] = { ["2151"] = 19 },
    },
    ["12363"] = {
      ["m"] = 500000,
      ["h"] = { ["2150"] = 550000, ["2151"] = 500000 },
    },
    ["12359"] = {
      ["m"] = 20000,
    },
    ["999999"] = {
      ["m"] = 12345,
    },
  },
}
"#;
        let ids: HashSet<u32> = FOREVER_ITEMS.iter().map(|i| i.id).collect();
        let names: HashMap<String, u32> = FOREVER_ITEMS
            .iter()
            .map(|i| (i.name.to_ascii_lowercase(), i.id))
            .collect();
        let parsed = parse_auctionator_db(sample, None, &ids, &names);
        assert_eq!(parsed.active_realm, "Forever-Realm");
        assert!(parsed.items.contains_key(&12360));
        assert!(parsed.items.contains_key(&12363));
        assert!(!parsed.items.contains_key(&999999));
        let bar = &parsed.items[&12360];
        assert_eq!(bar.current, 680000);
        assert_eq!(bar.available, Some(19));
        assert_eq!(bar.history.len(), 2);
    }

    #[test]
    fn parses_auctionator_edge_cases_and_normalizes_with_auctioneer() {
        let auctionator_lua = r#"
AUCTIONATOR_CONFIG = {
  ["last_db"] = "AUCTIONATOR_PRICE_DATABASE",
}
AUCTIONATOR_PRICE_DATABASE = {
  ["__dbversion"] = 7,
  ["Whitemane Alliance"] = {
    ["gr:12360:0"] = {
      ["m"] = 6.8e+05,
      ["h"] = { ["2150"] = 700000.5, ["2151"] = 690000 },
      ["l"] = { ["2150"] = 620000, ["2151"] = 660000 },
      ["a"] = { ["2151"] = 14 },
    },
    ["p:1234"] = { ["m"] = 9999 },
  },
}
"#;
        let auc_simple_lua = r#"
AucAdvancedStatSimpleData = {
  ["Version"] = "2.0",
  ["RealmData"] = {
    ["Whitemane"] = {
      ["Alliance"] = {
        ["means"] = {
          [13468] = "0:12;850000",
        },
        ["daily"] = {
          ["created"] = 1733529600,
          [13468] = "0:5100000;6;820000",
        },
      },
    },
  },
}
"#;
        let auc_stddev_lua = r#"
AucAdvancedStatStdDevData = {
  ["RealmData"] = {
    ["Whitemane-Alliance"] = {
      ["means"] = {
        [13463] = "0:21000;22500;19800",
      },
    },
  },
}
"#;

        let names: HashMap<String, u32> = FOREVER_ITEMS
            .iter()
            .map(|i| (i.name.to_ascii_lowercase(), i.id))
            .collect();
        let mut merged: HashMap<String, HashMap<u32, RawItemRecord>> = HashMap::new();
        parse_auctionator_into(auctionator_lua.as_bytes(), &names, &mut merged);
        parse_auc_stat_simple_into(auc_simple_lua, 1_733_529_600, &mut merged);
        parse_auc_stat_stddev_into(auc_stddev_lua, 1_733_529_600, &mut merged);

        // Both Auctionator ("Whitemane Alliance") and Auctioneer ("Whitemane"/"Alliance" + "Whitemane-Alliance")
        // normalize into the exact same canonical realm key!
        assert_eq!(merged.len(), 1);
        let realm = merged.get("Whitemane-Alliance").expect("normalized realm");
        assert_eq!(realm[&12360].current, 680000);
        assert_eq!(realm[&12360].available, Some(14));
        assert!(!realm.contains_key(&1234)); // battle pet skipped
        assert_eq!(realm[&13468].current, 820000);
        assert_eq!(realm[&13468].available, Some(6));
        assert_eq!(realm[&13463].current, 19800);
        assert_eq!(realm[&13463].history.len(), 3);
    }

    #[test]
    fn parses_auctionator_dbversion_8_cbor_chunks() {
        // Real RFC 8949 CBOR map: { "12360": { "m": 680000, "h": { "2530": 700000 }, "a": { "2530": 12 } } }
        let mut cbor = Vec::new();
        cbor.push(0xa1); // map(1)
        cbor.push(0x45); // bytes(5) "12360"
        cbor.extend_from_slice(b"12360");
        cbor.push(0xa3); // map(3)
        cbor.extend_from_slice(&[0x41, b'm', 0x1a]); // "m": u32(680000)
        cbor.extend_from_slice(&680000u32.to_be_bytes());
        cbor.extend_from_slice(&[0x41, b'h', 0xa1, 0x44]); // "h": { "2530": u32(700000) }
        cbor.extend_from_slice(b"2530");
        cbor.push(0x1a);
        cbor.extend_from_slice(&700000u32.to_be_bytes());
        cbor.extend_from_slice(&[0x41, b'a', 0xa1, 0x44]); // "a": { "2530": 12 }
        cbor.extend_from_slice(b"2530");
        cbor.push(12);

        // Escape as a Lua string literal (including \000 for 0x00 bytes)
        let mut lua = Vec::new();
        lua.extend_from_slice(b"AUCTIONATOR_PRICE_DATABASE = {\n[\"__dbversion\"] = 8,\n[\"PvP Horde\"] = {\n\"");
        for &b in &cbor {
            match b {
                0 => lua.extend_from_slice(b"\\000"),
                b'\\' => lua.extend_from_slice(b"\\\\"),
                b'"' => lua.extend_from_slice(b"\\\""),
                b'\n' => lua.extend_from_slice(b"\\n"),
                b'\r' => lua.extend_from_slice(b"\\r"),
                _ => lua.push(b),
            }
        }
        lua.extend_from_slice(b"\",\n[\"serialized\"] = true,\n},\n}\n");

        let names: HashMap<String, u32> = HashMap::new();
        let mut merged: HashMap<String, HashMap<u32, RawItemRecord>> = HashMap::new();
        parse_auctionator_into(&lua, &names, &mut merged);

        let realm = merged.get("PvP-Horde").expect("PvP-Horde realm parsed");
        assert_eq!(realm[&12360].current, 680000);
        assert_eq!(realm[&12360].available, Some(12));
        assert_eq!(realm[&12360].history, vec![(2530, 700000)]);
    }

    #[test]
    fn parses_top_level_cbor_realm_string_windows_crlf_f16_and_variant_folding() {
        // Simulates real Auctionator 345 (__dbversion = 8) on Windows:
        //   AUCTIONATOR_PRICE_DATABASE = {
        //     ["__dbversion"] = 8,
        //     ["PvE"] = "<CBOR map>",
        //   }
        // Including:
        // - `l = []` (0x80 empty Lua table as CBOR array)
        // - byte `0x0a` (qty = 10) serialized by Windows Lua %q as `\` + `\r\n` (`5c 0d 0a`)
        // - IEEE 754 float16 (0xf9 0x70 0xe2 = 10000.0) and null (0xf6) without stream desync
        // - Plain `"12360"` taking precedence over `"g:12360:80"` variant, and two `"gr:14551:*"` variants folding to min price
        let mut cbor = Vec::new();
        cbor.push(0xa5); // map(5): "version", "12360", "g:12360:80", "gr:14551:1", "gr:14551:2"

        // 1. "version": 2
        cbor.extend_from_slice(b"\x47version\x02");

        // 2. "12360": { "a": { "2530": 10 (0x0a!) }, "l": [] (0x80), "m": f16(10000), "h": { "2530": 12000 } }
        cbor.extend_from_slice(b"\x4512360\xa4");
        cbor.extend_from_slice(b"\x41a\xa1\x442530\x0a"); // 0x0a byte!
        cbor.extend_from_slice(b"\x41l\x80"); // empty array for {}
        cbor.extend_from_slice(&[0x41, b'm', 0xf9, 0x70, 0xe2]); // float16(10000.0)
        cbor.extend_from_slice(&[0x41, b'h', 0xa2, 0x44, b'2', b'5', b'2', b'9', 0xf6]); // null day value skipped cleanly!
        cbor.extend_from_slice(b"\x442530\x19\x2e\xe0"); // 12000

        // 3. "g:12360:80": { "m": 999999 } -> must NOT clobber plain "12360"!
        cbor.extend_from_slice(b"\x4ag:12360:80\xa1\x41m\x1a\x00\x0f\x42\x3f");

        // 4. "gr:14551:1": { "m": 900000 } and "gr:14551:2": { "m": 450000 } -> folds to min 450000!
        cbor.extend_from_slice(b"\x4agr:14551:1\xa1\x41m\x1a\x00\x0d\xbb\xa0");
        cbor.extend_from_slice(b"\x4agr:14551:2\xa1\x41m\x1a\x00\x06\xdd\xd0");

        let mut lua = Vec::new();
        lua.extend_from_slice(b"\xEF\xBB\xBFAUCTIONATOR_PRICE_DATABASE = {\r\n[\"__dbversion\"] = 8,\r\n[\"PvE\"] = \"");
        for &b in &cbor {
            match b {
                0 => lua.extend_from_slice(b"\\000"),
                b'\\' => lua.extend_from_slice(b"\\\\"),
                b'"' => lua.extend_from_slice(b"\\\""),
                b'\n' => lua.extend_from_slice(b"\\\r\n"), // Windows CRLF %q escape for 0x0a!
                b'\r' => lua.extend_from_slice(b"\\r"),
                _ => lua.push(b),
            }
        }
        lua.extend_from_slice(b"\",\r\n}\r\n");

        let mut merged: HashMap<String, HashMap<u32, RawItemRecord>> = HashMap::new();
        parse_auctionator_into(&lua, &HashMap::new(), &mut merged);

        let pve = merged.get("PvE").expect("top-level CBOR string realm PvE parsed");
        assert_eq!(pve[&12360].current, 10_000);
        assert_eq!(pve[&12360].available, Some(10));
        assert_eq!(pve[&12360].history, vec![(2530, 12_000)]);
        assert_eq!(pve[&14551].current, 450_000);
    }

    #[test]
    fn auctionator_day_ymd_roundtrip_and_historic_candle_conversion() {
        for day in [0u32, 1, 1800, 2150, 2503, 2538] {
            let ymd = auctionator_day_to_ymd(day);
            assert_eq!(ymd_to_auctionator_day(&ymd), Some(day), "day {} -> {}", day, ymd);
        }

        let candles = vec![
            OhlcCandle {
                day: "2026-12-10".into(),
                open: 300_000,
                high: 310_000,
                low: 290_000,
                close: 300_000,
                qty: Some(120),
                samples: 3,
            },
            OhlcCandle {
                day: "2026-12-12".into(),
                open: 300_000,
                high: 250_000,
                low: 240_000,
                close: 240_000,
                qty: Some(180),
                samples: 4,
            },
        ];
        let item = candles_to_cached_item(12360, &candles).expect("cached item from historic candles");
        assert_eq!(item.c, 240_000);
        assert_eq!(item.q, Some(180));
        assert_eq!(item.sig, "buy");
        assert_eq!(item.h.len(), 2);
    }

    #[test]
    fn derives_forever_rulesets_and_retail_classic_servers_cleanly() {
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "PvP Horde"),
            ("pvp".to_string(), "PvP-Horde".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "PvP-Alliance"),
            ("pvp".to_string(), "PvP-Alliance".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "PvE"),
            ("pve".to_string(), "PvE".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "Hardcore Horde"),
            ("hardcore".to_string(), "Hardcore-Horde".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "HC-Alliance"),
            ("hardcore".to_string(), "HC-Alliance".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Forever, "Roleplay PvP-Horde"),
            ("roleplay-pvp".to_string(), "Roleplay PvP-Horde".to_string())
        );

        // Retail & Classic use server (realm) directly with "default" ruleset
        assert_eq!(
            derive_upload_coordinates(WowFlavor::Retail, "Area 52"),
            ("default".to_string(), "Area 52".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::ClassicAnniversary, "Nightslayer Horde"),
            ("default".to_string(), "Nightslayer-Horde".to_string())
        );
        assert_eq!(
            derive_upload_coordinates(WowFlavor::ClassicEra, "Whitemane-Alliance"),
            ("default".to_string(), "Whitemane-Alliance".to_string())
        );
    }

    #[tokio::test]
    async fn auto_sync_hashes_scan_files_uploads_only_changed_rulesets_and_uses_battletag() {
        use crate::models::LiteForgeAuthUser;
        use flate2::read::GzDecoder;
        use std::sync::Arc;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let tmp = tempfile::tempdir().unwrap();
        let wow_dir = tmp.path().join("_forever_");
        let addons_dir = wow_dir.join("Interface").join("AddOns");
        let sv_dir = wow_dir
            .join("WTF")
            .join("Account")
            .join("12345#1")
            .join("SavedVariables");
        let cache_dir = tmp.path().join("cache");
        fs::create_dir_all(&addons_dir).unwrap();
        fs::create_dir_all(&sv_dir).unwrap();
        fs::create_dir_all(&cache_dir).unwrap();

        let auc_path = sv_dir.join("Auctionator.lua");
        fs::write(
            &auc_path,
            r#"AUCTIONATOR_PRICE_DATABASE = {
["__dbversion"] = 6,
["PvP Horde"] = {
  ["12360"] = { ["m"] = 650000, ["h"] = { ["2530"] = 650000 } },
},
["PvE"] = {
  ["12360"] = { ["m"] = 520000, ["h"] = { ["2530"] = 520000 } },
},
}
"#,
        )
        .unwrap();

        // Spin up local HTTP mock server recording every /api/v1/upload body + auth header
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received: Arc<Mutex<Vec<(Option<String>, serde_json::Value)>>> =
            Arc::new(Mutex::new(Vec::new()));
        let rec_clone = received.clone();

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
                            let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        expected_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, expected_len) {
                        if raw.len() >= he + cl {
                            break;
                        }
                    }
                }
                if let Some(he) = header_end {
                    let hdr_str = String::from_utf8_lossy(&raw[..he]);
                    let mut auth_hdr = None;
                    for line in hdr_str.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("authorization") {
                                auth_hdr = Some(v.trim().to_string());
                            }
                        }
                    }
                    let body = &raw[he..];
                    let mut dec = GzDecoder::new(body);
                    let mut json_bytes = Vec::new();
                    if dec.read_to_end(&mut json_bytes).is_ok() {
                        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&json_bytes) {
                            rec_clone.lock().unwrap().push((auth_hdr, val));
                        }
                    }
                }
                let resp_body = r#"{"ok":true,"accepted":1,"day":"2026-12-19"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            }
        });

        let client = WowClient {
            id: format!("test-forever-{}", port),
            name: "WoW Forever".to_string(),
            flavor: WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            path: wow_dir.to_string_lossy().to_string(),
            addons_path: addons_dir.to_string_lossy().to_string(),
            manual: true,
        };
        let http = reqwest::Client::new();
        let server_url = format!("http://127.0.0.1:{}", port);
        let auth = LiteForgeAuthSession {
            token: "tok_test_123".to_string(),
            user: LiteForgeAuthUser {
                id: 7,
                bnet_sub: "bnet_7".to_string(),
                battletag: "Kaizoku#11304".to_string(),
                created_at: 1_797_600_000,
            },
            logged_in_at: 1_797_600_000,
        };

        // 1. Initial check hashes Auctionator.lua and uploads both Forever rulesets (PvE prioritized first)
        let r1 = check_and_auto_sync_client(
            &http,
            &client,
            &cache_dir,
            Some("PvE"),
            &server_url,
            "us",
            Some(&auth),
        )
        .await
        .unwrap();
        assert!(r1.uploaded);
        assert_eq!(r1.uploaded_realms, vec!["PvE".to_string(), "PvP-Horde".to_string()]);
        assert_eq!(r1.total_accepted, 2);
        let sha1 = r1.file_sha256.clone().expect("file sha256 recorded");

        {
            let calls = received.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0].0.as_deref(), Some("Bearer tok_test_123"));
            assert_eq!(calls[0].1["ruleset"], "pve");
            assert_eq!(calls[0].1["realm"], "PvE");
            assert_eq!(calls[0].1["uploader"], "Kaizoku#11304");
            assert_eq!(calls[1].1["ruleset"], "pvp");
            assert_eq!(calls[1].1["realm"], "PvP-Horde");
            assert_eq!(calls[1].1["uploader"], "Kaizoku#11304");
        }

        // 2. Subsequent 10m check with unchanged file SHA-256 performs zero uploads
        let r2 = check_and_auto_sync_client(
            &http,
            &client,
            &cache_dir,
            Some("PvE"),
            &server_url,
            "us",
            Some(&auth),
        )
        .await
        .unwrap();
        assert!(!r2.uploaded);
        assert_eq!(r2.file_sha256.as_deref(), Some(sha1.as_str()));
        assert_eq!(received.lock().unwrap().len(), 2);

        // 3. Updating ONLY PvP-Horde in Auctionator.lua while NOT signed into Battle.net keeps
        //    the scan cached locally on disk without uploading, then catches up immediately once signed in!
        fs::write(
            &auc_path,
            r#"AUCTIONATOR_PRICE_DATABASE = {
["__dbversion"] = 6,
["PvP Horde"] = {
  ["12360"] = { ["m"] = 695000, ["h"] = { ["2530"] = 695000 } },
},
["PvE"] = {
  ["12360"] = { ["m"] = 520000, ["h"] = { ["2530"] = 520000 } },
},
}
"#,
        )
        .unwrap();

        let r3_logged_out = check_and_auto_sync_client(
            &http,
            &client,
            &cache_dir,
            None,
            &server_url,
            "us",
            None,
        )
        .await
        .unwrap();
        assert!(
            !r3_logged_out.uploaded,
            "Must not upload market scans without Battle.net login"
        );
        assert_eq!(received.lock().unwrap().len(), 2);

        // Signing into Battle.net catches up and uploads ONLY the modified PvP-Horde ruleset!
        let r3_caught_up = check_and_auto_sync_client(
            &http,
            &client,
            &cache_dir,
            None,
            &server_url,
            "us",
            Some(&auth),
        )
        .await
        .unwrap();
        assert!(r3_caught_up.uploaded);
        assert_eq!(r3_caught_up.uploaded_realms, vec!["PvP-Horde".to_string()]);
        assert_ne!(r3_caught_up.file_sha256.as_deref(), Some(sha1.as_str()));

        {
            let calls = received.lock().unwrap();
            assert_eq!(calls.len(), 3);
            assert_eq!(calls[2].0.as_deref(), Some("Bearer tok_test_123"));
            assert_eq!(calls[2].1["ruleset"], "pvp");
            assert_eq!(calls[2].1["realm"], "PvP-Horde");
            assert_eq!(calls[2].1["uploader"], "Kaizoku#11304");
        }
    }
}
