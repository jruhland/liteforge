use crate::models::{
    CooldownProfit, MarketItemTrend, MarketPricePoint, MarketSnapshot, WowClient,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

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
    available: Option<u32>,
}

pub fn read_market_snapshot(
    client: &WowClient,
    preferred_realm: Option<&str>,
    extra_item_ids: &[u32],
) -> MarketSnapshot {
    let account_root = Path::new(&client.path).join("WTF").join("Account");
    if !account_root.is_dir() {
        return empty_snapshot();
    }

    // Find newest Auctionator.lua across accounts
    let mut best_file: Option<(u64, std::path::PathBuf)> = None;
    for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if !entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case("Auctionator.lua")
        {
            continue;
        }
        let mtime = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if best_file.as_ref().map(|(t, _)| mtime >= *t).unwrap_or(true) {
            best_file = Some((mtime, path.to_path_buf()));
        }
    }

    let Some((last_scanned_at, path)) = best_file else {
        return empty_snapshot();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return empty_snapshot();
    };

    // Build target lookup set (item IDs + lowercased item names for legacy Auctionator)
    let mut target_ids: HashSet<u32> = FOREVER_ITEMS.iter().map(|i| i.id).collect();
    for &id in extra_item_ids {
        target_ids.insert(id);
    }
    let mut name_to_id: HashMap<String, u32> = HashMap::new();
    for item in FOREVER_ITEMS {
        name_to_id.insert(item.name.to_ascii_lowercase(), item.id);
    }

    let parsed = parse_auctionator_db(&raw, preferred_realm, &target_ids, &name_to_id);
    if parsed.realms.is_empty() {
        return empty_snapshot();
    }

    let mut price_by_id: HashMap<u32, u64> = HashMap::new();
    let mut items: Vec<MarketItemTrend> = Vec::new();

    for def in FOREVER_ITEMS {
        if let Some(rec) = parsed.items.get(&def.id) {
            if rec.current == 0 && rec.history.is_empty() {
                continue;
            }
            let trend = build_item_trend(def.id, def.name, def.category, rec);
            price_by_id.insert(def.id, trend.current_copper);
            items.push(trend);
        }
    }

    for &id in extra_item_ids {
        if FOREVER_ITEMS.iter().any(|d| d.id == id) {
            continue;
        }
        if let Some(rec) = parsed.items.get(&id) {
            if rec.current == 0 && rec.history.is_empty() {
                continue;
            }
            let trend = build_item_trend(id, &format!("Item #{}", id), "Watchlist", rec);
            price_by_id.insert(id, trend.current_copper);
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
        has_data: !items.is_empty(),
        realms: parsed.realms,
        active_realm: parsed.active_realm,
        last_scanned_at: if last_scanned_at > 0 {
            Some(last_scanned_at)
        } else {
            None
        },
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
        items: Vec::new(),
        cooldown_profits: Vec::new(),
    }
}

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
        while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
            self.p += 1;
        }
        if self.p == start {
            return None;
        }
        let s = std::str::from_utf8(&self.b[start..self.p]).ok()?;
        // Skip optional decimal fraction
        if self.b.get(self.p) == Some(&b'.') {
            self.p += 1;
            while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
                self.p += 1;
            }
        }
        s.parse::<u64>().ok()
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

        // Prefer daily low if available, otherwise daily high-of-lows
        let mut all_days: HashSet<u32> = high_map.keys().copied().collect();
        all_days.extend(low_map.keys().copied());
        for d in all_days {
            if let Some(&v) = low_map.get(&d).or_else(|| high_map.get(&d)) {
                rec.history.push((d, v));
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
}
