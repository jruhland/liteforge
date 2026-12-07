use crate::models::{
    AllMarketSearchResult, CooldownProfit, ItemCandlesResponse, MarketItemTrend, MarketListItem,
    MarketPricePoint, MarketSnapshot, MarketSyncResult, OhlcCandle, WowClient,
};
use flate2::{write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

const AUCTIONATOR_EPOCH_SECS: i64 = 1_577_836_800;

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
    mtime: u64,
    file_size: u64,
    realms: Vec<String>,
    by_realm: HashMap<String, Vec<CachedMarketItem>>,
}

static MEM_MARKET_CACHE: OnceLock<Mutex<Option<MarketCacheFile>>> = OnceLock::new();
static MEM_NAME_CACHE: OnceLock<Mutex<Option<HashMap<u32, String>>>> = OnceLock::new();

fn mem_market_cache() -> &'static Mutex<Option<MarketCacheFile>> {
    MEM_MARKET_CACHE.get_or_init(|| Mutex::new(None))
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
    let account_root = Path::new(&client.path).join("WTF").join("Account");
    if !account_root.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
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

fn parse_auctionator_item_key(item_key: &str, name_to_id: &HashMap<String, u32>) -> Option<u32> {
    // Skip battle pets ("p:...")
    if item_key.starts_with("p:") {
        return None;
    }
    let stripped = item_key
        .strip_prefix("gr:")
        .or_else(|| item_key.strip_prefix("g:"))
        .unwrap_or(item_key);
    let numeric_part = stripped.split(':').next().unwrap_or("");
    if let Ok(id) = numeric_part.parse::<u32>() {
        if id > 0 {
            return Some(id);
        }
    }
    name_to_id.get(&item_key.to_ascii_lowercase()).copied()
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
        let head = self.read_byte()?;
        let major = head >> 5;
        let ai = head & 0x1f;
        if major != 2 && major != 3 {
            // Rewind and fail
            self.p -= 1;
            return None;
        }
        let len = self.read_arg(ai)? as usize;
        let slice = self.b.get(self.p..self.p + len)?;
        self.p += len;
        Some(String::from_utf8_lossy(slice).into_owned())
    }

    fn read_u64(&mut self) -> Option<u64> {
        let head = self.read_byte()?;
        let major = head >> 5;
        let ai = head & 0x1f;
        match major {
            0 => self.read_arg(ai),
            7 => match ai {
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
            _ => {
                self.p -= 1;
                None
            }
        }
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
        let Some(head) = self.read_byte() else {
            return out;
        };
        let major = head >> 5;
        let ai = head & 0x1f;
        if major != 5 {
            self.p -= 1;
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
            let day_opt = if let Some(k) = self.read_string() {
                k.parse::<u32>().ok()
            } else if let Some(n) = self.read_u64() {
                Some(n as u32)
            } else {
                let _ = self.skip_value();
                None
            };
            if let (Some(day), Some(val)) = (day_opt, self.read_u64()) {
                out.push((day, val));
            } else {
                let _ = self.skip_value();
            }
        }
        out
    }

    fn read_item_record(&mut self) -> Option<RawItemRecord> {
        let head = self.read_byte()?;
        let major = head >> 5;
        let ai = head & 0x1f;
        if major != 5 {
            self.p -= 1;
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
            let Some(k) = self.read_string() else {
                self.skip_value()?;
                self.skip_value()?;
                continue;
            };
            match k.as_str() {
                "m" | "mr" => {
                    if let Some(v) = self.read_u64() {
                        rec.current = v;
                    } else {
                        let _ = self.skip_value();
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
                _ => {
                    let _ = self.skip_value();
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
    realm_items: &mut HashMap<u32, RawItemRecord>,
) {
    let mut rd = CborReader::new(chunk);
    let Some(head) = rd.read_byte() else { return };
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
        let Some(item_key) = rd.read_string() else {
            if rd.skip_value().is_none() || rd.skip_value().is_none() {
                break;
            }
            continue;
        };
        if let Some(id) = parse_auctionator_item_key(&item_key, name_to_id) {
            if let Some(rec) = rd.read_item_record() {
                merge_raw_item(realm_items, id, rec);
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
        if realm_key.starts_with("__") || sc.peek() != Some(b'{') {
            sc.skip_value();
            continue;
        }
        let norm_realm = normalize_realm_key(&realm_key, None);
        let realm_items = out_by_realm.entry(norm_realm).or_default();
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
            // Modern Auctionator __dbversion >= 8 stores CBOR chunks as bare string array elements!
            if ic == b'"' || ic == b'\'' {
                if let Some(chunk_bytes) = sc.parse_lua_byte_string() {
                    parse_cbor_realm_chunk(&chunk_bytes, name_to_id, realm_items);
                }
                continue;
            }
            let Some(item_key) = sc.parse_key() else {
                sc.skip_value();
                continue;
            };
            if item_key == "serialized" {
                sc.skip_value();
                continue;
            }
            // Numeric index [1] = "<cbor>" just in case
            if sc.peek() == Some(b'"') || sc.peek() == Some(b'\'') {
                if let Some(chunk_bytes) = sc.parse_lua_byte_string() {
                    parse_cbor_realm_chunk(&chunk_bytes, name_to_id, realm_items);
                }
                continue;
            }
            if let Some(id) = parse_auctionator_item_key(&item_key, name_to_id) {
                let rec = sc.parse_item_table();
                merge_raw_item(realm_items, id, rec);
            } else {
                sc.skip_value();
            }
        }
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

fn load_or_build_market_cache(client: &WowClient, cache_dir: &Path) -> Option<MarketCacheFile> {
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

    // 1. Hot path: in-memory cache (0 ms)
    if let Ok(guard) = mem_market_cache().lock() {
        if let Some(ref cached) = *guard {
            if cached.source_path == source_fp
                && cached.mtime == newest_mtime
                && cached.file_size == total_size
            {
                return Some(cached.clone());
            }
        }
    }

    // 2. Warm path: disk cache in LiteForge's data dir (~3 ms, zero Lua parsing)
    let cache_path = cache_dir.join("market-cache.json");
    if let Ok(raw_cache) = fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<MarketCacheFile>(&raw_cache) {
            if cached.source_path == source_fp
                && cached.mtime == newest_mtime
                && cached.file_size == total_size
            {
                if let Ok(mut guard) = mem_market_cache().lock() {
                    *guard = Some(cached.clone());
                }
                return Some(cached);
            }
        }
    }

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

    let mut realms: Vec<String> = merged.keys().cloned().collect();
    realms.sort();
    let mut by_realm: HashMap<String, Vec<CachedMarketItem>> = HashMap::new();
    for realm in &realms {
        if let Some(items_map) = merged.get(realm) {
            let cached: Vec<CachedMarketItem> = items_map
                .iter()
                .map(|(&id, rec)| build_cached_item(id, rec))
                .filter(|it| it.c > 0)
                .collect();
            if !cached.is_empty() {
                by_realm.insert(realm.clone(), cached);
            }
        }
    }
    realms.retain(|r| by_realm.contains_key(r));
    if realms.is_empty() {
        return None;
    }

    let built = MarketCacheFile {
        source_path: source_fp,
        mtime: newest_mtime,
        file_size: total_size,
        realms,
        by_realm,
    };
    if let Ok(mut guard) = mem_market_cache().lock() {
        *guard = Some(built.clone());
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

pub fn search_all_market_items(
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    query: &str,
    signal_filter: Option<&str>,
    sort_by: Option<&str>,
    limit: usize,
) -> AllMarketSearchResult {
    let Some(cache) = load_or_build_market_cache(client, cache_dir) else {
        return AllMarketSearchResult {
            total_scanned_items: 0,
            total_matched: 0,
            active_realm: String::new(),
            items: Vec::new(),
        };
    };

    let active_realm = preferred_realm
        .and_then(|pref| {
            cache
                .realms
                .iter()
                .find(|r| r.eq_ignore_ascii_case(pref))
                .cloned()
        })
        .or_else(|| cache.realms.first().cloned())
        .unwrap_or_default();

    let Some(realm_items) = cache.by_realm.get(&active_realm) else {
        return AllMarketSearchResult {
            total_scanned_items: 0,
            total_matched: 0,
            active_realm,
            items: Vec::new(),
        };
    };

    let name_cache = load_item_name_cache(cache_dir);
    let q = query.trim().to_ascii_lowercase();
    let sig_f = signal_filter.unwrap_or("all");

    let mut matched: Vec<(&CachedMarketItem, String, &'static str)> = Vec::new();
    for it in realm_items {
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
        total_scanned_items: realm_items.len(),
        total_matched,
        active_realm,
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

pub async fn sync_market_to_server(
    http: &reqwest::Client,
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    server_url: &str,
    region: &str,
    ruleset: &str,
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
        uploader: String,
        scanned_at: u64,
        items: Vec<UploadItem<'a>>,
    }

    let uploader = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "player".to_string());

    let payload = UploadPayload {
        flavor: flavor_wire_name(client.flavor),
        region: if region.trim().is_empty() { "us" } else { region.trim() },
        ruleset: if ruleset.trim().is_empty() { "default" } else { ruleset.trim() },
        realm: &active_realm,
        uploader,
        scanned_at: cache.mtime,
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

    let url = format!("{}/api/v1/upload", base);
    let resp = http
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Content-Encoding", "gzip")
        .header("User-Agent", "LiteForge/1.0")
        .body(gz_bytes)
        .send()
        .await
        .map_err(|e| format!("Failed connecting to market server: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Market server returned HTTP {}: {}", status, text));
    }

    resp.json::<MarketSyncResult>()
        .await
        .map_err(|e| format!("Invalid response from market server: {}", e))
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
    ruleset: &str,
) -> ItemCandlesResponse {
    let cache = load_or_build_market_cache(client, cache_dir);
    let active_realm = preferred_realm
        .map(|s| s.to_string())
        .or_else(|| cache.as_ref().and_then(|c| c.realms.first().cloned()))
        .unwrap_or_default();

    // 1. Try community server first if configured
    if let Some(base) = server_url.map(|s| s.trim().trim_end_matches('/')).filter(|s| !s.is_empty()) {
        if !active_realm.is_empty() {
            let url = format!(
                "{}/api/v1/item/{}/candles?flavor={}&region={}&ruleset={}&realm={}&days={}",
                base,
                item_id,
                flavor_wire_name(client.flavor),
                url::form_urlencoded::byte_serialize(
                    (if region.trim().is_empty() { "us" } else { region.trim() }).as_bytes()
                )
                .collect::<String>(),
                url::form_urlencoded::byte_serialize(
                    (if ruleset.trim().is_empty() { "default" } else { ruleset.trim() }).as_bytes()
                )
                .collect::<String>(),
                url::form_urlencoded::byte_serialize(active_realm.as_bytes()).collect::<String>(),
                days.clamp(1, 365)
            );
            #[derive(Deserialize)]
            struct ServerItemCandles {
                candles: Vec<OhlcCandle>,
            }
            if let Ok(resp) = http
                .get(&url)
                .header("User-Agent", "LiteForge/1.0")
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

    // 2. Fallback: build daily OHLC candles directly from local Auctionator cache
    let mut candles = Vec::new();
    if let Some(c) = cache {
        if let Some(realm_items) = c.by_realm.get(&active_realm) {
            if let Some(item) = realm_items.iter().find(|it| it.id == item_id) {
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
                // Update last candle's close with current price if available
                if let Some(last) = candles.last_mut() {
                    if item.c > 0 {
                        last.close = item.c;
                        last.high = last.high.max(item.c);
                        last.low = last.low.min(item.c);
                        last.qty = item.q;
                    }
                } else if item.c > 0 {
                    candles.push(OhlcCandle {
                        day: unix_secs_to_ymd(c.mtime as i64),
                        open: item.c,
                        high: item.c,
                        low: item.c,
                        close: item.c,
                        qty: item.q,
                        samples: 1,
                    });
                }
            }
        }
    }

    ItemCandlesResponse {
        item_id,
        source: "local".to_string(),
        candles,
    }
}

pub fn read_market_snapshot(
    client: &WowClient,
    cache_dir: &Path,
    preferred_realm: Option<&str>,
    extra_items: &[MarketListItem],
) -> MarketSnapshot {
    let Some(cache) = load_or_build_market_cache(client, cache_dir) else {
        return empty_snapshot();
    };

    let active_realm = preferred_realm
        .and_then(|pref| {
            cache
                .realms
                .iter()
                .find(|r| r.eq_ignore_ascii_case(pref))
                .cloned()
        })
        .or_else(|| cache.realms.first().cloned())
        .unwrap_or_default();

    let Some(realm_items) = cache.by_realm.get(&active_realm) else {
        return empty_snapshot();
    };

    let by_id: HashMap<u32, &CachedMarketItem> =
        realm_items.iter().map(|it| (it.id, it)).collect();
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

    // Compute Cooldown Profits from live Auctionator prices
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
        has_data: !realm_items.is_empty(),
        realms: cache.realms,
        active_realm,
        last_scanned_at: if cache.mtime > 0 {
            Some(cache.mtime)
        } else {
            None
        },
        total_scanned_items: realm_items.len(),
        items,
        cooldown_profits,
    }
}

fn empty_snapshot() -> MarketSnapshot {
    MarketSnapshot {
        has_data: false,
        realms: Vec::new(),
        active_realm: String::new(),
        last_scanned_at: None,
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

    /// Parses a Lua string literal into raw bytes, handling Lua escapes (\n, \r, \t, \\, \", \', and decimal \ddd).
    fn parse_lua_byte_string(&mut self) -> Option<Vec<u8>> {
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
                return Some(buf);
            }
            if c == b'\\' && self.p < self.b.len() {
                let next = self.b[self.p];
                self.p += 1;
                match next {
                    b'n' => buf.push(b'\n'),
                    b'r' => buf.push(b'\r'),
                    b't' => buf.push(b'\t'),
                    b'a' => buf.push(0x07),
                    b'b' => buf.push(0x08),
                    b'f' => buf.push(0x0c),
                    b'v' => buf.push(0x0b),
                    b'\\' => buf.push(b'\\'),
                    b'"' => buf.push(b'"'),
                    b'\'' => buf.push(b'\''),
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
                let _ = self.parse_string();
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
}
