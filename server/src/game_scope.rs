use serde::{Deserialize, Serialize};

/// Canonical game scope shared across Market, Codex, Armory, Guilds, Loot Council,
/// Raid Events, and Discord integrations.
///
/// - On WoW Forever (`flavor == "forever"`), the canonical partition is `ruleset`
///   (`"pvp"`, `"pve"`, `"hardcore"`, `"roleplay"`, `"roleplay-pvp"`).
/// - On Retail & Classic flavors, the canonical partition is `realm` and `ruleset`
///   is always `"default"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameScope {
    pub flavor: String,
    pub region: String,
    pub ruleset: String,
    pub realm: String,
}

pub fn sanitize_slug(raw: &str, max_len: usize) -> String {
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

pub fn normalize_flavor(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "forever" | "_forever_" | "__forever__" | "wow_forever" | "wow-forever" => "forever",
        "classic_era" | "_classic_era_" | "era" | "classic-era" => "classic_era",
        "classic_anniversary" | "_anniversary_" | "_classic_anniversary_" | "tbc" | "anniversary" => {
            "classic_anniversary"
        }
        "classic" | "_classic_" | "mop" | "classic_ptr" | "_classic_ptr_" => "classic",
        _ => "retail",
    }
}

pub fn is_forever_flavor(raw: &str) -> bool {
    normalize_flavor(raw) == "forever"
}

pub fn normalize_region(raw: &str) -> String {
    let r = sanitize_slug(raw, 8);
    if r.is_empty() {
        "us".to_string()
    } else {
        r
    }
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

/// Normalizes a ruleset slug for the given flavor:
/// - For `"forever"`, returns canonical slug (`"pvp"`, `"pve"`, `"hardcore"`, `"roleplay"`, `"roleplay-pvp"`).
/// - For all other flavors, always returns `"default"`.
pub fn normalize_ruleset(flavor: &str, raw_ruleset: &str, realm: &str) -> String {
    if !is_forever_flavor(flavor) {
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

/// Human-friendly display label for a WoW Forever ruleset (e.g. `"PvP"`, `"Normal"`, `"RP-PvP"`).
pub fn normalize_ruleset_label(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    match t.to_ascii_uppercase().as_str() {
        "NORMAL" | "PVE" => "Normal".to_string(),
        "PVP" => "PvP".to_string(),
        "RP" | "ROLEPLAY" => "Roleplay".to_string(),
        "RPPVP" | "RP_PVP" | "RP-PVP" | "ROLEPLAY_PVP" | "ROLEPLAY-PVP" | "ROLEPLAY PVP" => {
            "RP-PvP".to_string()
        }
        "HARDCORE" | "HC" => "Hardcore".to_string(),
        _ => t.to_string(),
    }
}

impl GameScope {
    pub fn from_parts(flavor: &str, region: &str, ruleset: &str, realm: &str) -> Self {
        let f = normalize_flavor(flavor).to_string();
        let reg = normalize_region(region);
        let rs = normalize_ruleset(&f, ruleset, realm);
        let rlm = realm.trim().to_string();
        Self {
            flavor: f,
            region: reg,
            ruleset: rs,
            realm: rlm,
        }
    }

    /// Canonical partition key used for scoping economies, guilds, and loot sync:
    /// - `"forever"` → `ruleset`
    /// - all other flavors → lowercased `realm`
    pub fn partition_key(&self) -> String {
        if self.flavor == "forever" {
            self.ruleset.clone()
        } else {
            strip_faction_suffix(&self.realm).to_ascii_lowercase()
        }
    }

    /// True if two scopes refer to the same flavor and partition (ruleset on Forever, realm elsewhere).
    pub fn matches_partition(&self, other: &GameScope) -> bool {
        self.flavor == other.flavor && self.partition_key() == other.partition_key()
    }

    /// Display label for UI badges/headers.
    pub fn display_label(&self) -> String {
        if self.flavor == "forever" {
            normalize_ruleset_label(&self.ruleset)
        } else {
            self.realm.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_forever_rulesets_and_strips_faction_suffixes() {
        assert_eq!(normalize_ruleset("forever", "", "Hardcore-Horde"), "hardcore");
        assert_eq!(normalize_ruleset("forever", "hc", "Anything"), "hardcore");
        assert_eq!(normalize_ruleset("forever", "", "Normal"), "pve");
        assert_eq!(normalize_ruleset("forever", "rppvp", ""), "roleplay-pvp");
        assert_eq!(normalize_ruleset("forever", "", ""), "pvp");
        assert_eq!(normalize_ruleset("classic_era", "pvp", "Whitemane"), "default");
        assert_eq!(normalize_ruleset("retail", "hardcore", "Area 52"), "default");
    }

    #[test]
    fn matches_partitions_correctly_across_forever_and_classic() {
        let a = GameScope::from_parts("forever", "us", "hc", "Hardcore-Horde");
        let b = GameScope::from_parts("forever", "us", "default", "Hardcore");
        let c = GameScope::from_parts("forever", "us", "pvp", "PvP");
        assert!(a.matches_partition(&b));
        assert!(!a.matches_partition(&c));
        assert_eq!(a.display_label(), "Hardcore");

        let r1 = GameScope::from_parts("classic_era", "us", "pvp", "Whitemane-Horde");
        let r2 = GameScope::from_parts("classic_era", "us", "default", "whitemane");
        assert!(r1.matches_partition(&r2));
        assert_eq!(r1.ruleset, "default");
    }
}
