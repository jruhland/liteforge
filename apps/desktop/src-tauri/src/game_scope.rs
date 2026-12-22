use crate::models::WowFlavor;
use serde::{Deserialize, Serialize};

/// Canonical game scope matching `server/src/game_scope.rs`.
/// - On WoW Forever (`flavor == "forever"`), partitions by `ruleset`.
/// - On Retail & Classic flavors, partitions by `realm` (`ruleset = "default"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameScope {
    pub flavor: String,
    pub region: String,
    pub ruleset: String,
    pub realm: String,
}

pub fn flavor_key(flavor: WowFlavor) -> &'static str {
    match flavor {
        WowFlavor::Forever => "forever",
        WowFlavor::ClassicEra => "classic_era",
        WowFlavor::ClassicAnniversary => "classic_anniversary",
        WowFlavor::Classic | WowFlavor::ClassicPtr => "classic",
        _ => "retail",
    }
}

fn sanitize_slug(raw: &str, max_len: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_len));
    for c in raw.trim().to_ascii_lowercase().chars() {
        if out.len() >= max_len {
            break;
        }
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn strip_faction_suffix(raw: &str) -> &str {
    let mut base = raw.trim();
    for suffix in [
        "-Horde", "-Alliance", "-Neutral", " Horde", " Alliance", " Neutral",
    ] {
        if base.len() > suffix.len()
            && base[base.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
        {
            base = base[..base.len() - suffix.len()].trim();
            break;
        }
    }
    base
}

pub fn normalize_ruleset(flavor: &str, raw_ruleset: &str, realm: &str) -> String {
    if flavor != "forever" {
        return "default".to_string();
    }
    let clean_rs = sanitize_slug(raw_ruleset, 24).replace([' ', '_'], "-");
    if !clean_rs.is_empty() && clean_rs != "default" {
        return match clean_rs.as_str() {
            "hc" | "hardcore" => "hardcore".to_string(),
            "normal" | "pve" => "pve".to_string(),
            "pvp" => "pvp".to_string(),
            "rp" | "roleplay" => "roleplay".to_string(),
            "rppvp" | "rp-pvp" | "roleplay-pvp" => "roleplay-pvp".to_string(),
            other => other.to_string(),
        };
    }
    let base = strip_faction_suffix(realm);
    match base.to_ascii_lowercase().as_str() {
        "" | "default" => "pvp".to_string(),
        "hc" | "hardcore" => "hardcore".to_string(),
        "pvp" => "pvp".to_string(),
        "pve" | "normal" => "pve".to_string(),
        "rp-pvp" | "rppvp" | "roleplay pvp" | "roleplay-pvp" | "rp_pvp" | "roleplay_pvp" => {
            "roleplay-pvp".to_string()
        }
        "rp" | "roleplay" => "roleplay".to_string(),
        other => sanitize_slug(other, 24).replace([' ', '_'], "-"),
    }
}

impl GameScope {
    pub fn from_parts(flavor: &str, region: &str, ruleset: &str, realm: &str) -> Self {
        let f = flavor.trim().to_ascii_lowercase();
        let reg = {
            let r = sanitize_slug(region, 8);
            if r.is_empty() {
                "us".to_string()
            } else {
                r
            }
        };
        let rs = normalize_ruleset(&f, ruleset, realm);
        Self {
            flavor: f,
            region: reg,
            ruleset: rs,
            realm: realm.trim().to_string(),
        }
    }

    pub fn from_client(flavor: WowFlavor, region: &str, ruleset: &str, realm: &str) -> Self {
        Self::from_parts(flavor_key(flavor), region, ruleset, realm)
    }

    pub fn partition_key(&self) -> String {
        if self.flavor == "forever" {
            self.ruleset.clone()
        } else {
            strip_faction_suffix(&self.realm).to_ascii_lowercase()
        }
    }

    pub fn matches_partition(&self, other: &GameScope) -> bool {
        self.flavor == other.flavor && self.partition_key() == other.partition_key()
    }
}
