use crate::models::{ProviderKind, SearchResult, WowFlavor};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlavorScope {
    All,
    NotForever,
    RetailOnly,
    ClassicFamily,
}

impl FlavorScope {
    pub fn matches(self, flavor: WowFlavor) -> bool {
        match self {
            Self::All => true,
            Self::NotForever => flavor != WowFlavor::Forever,
            Self::RetailOnly => matches!(
                flavor,
                WowFlavor::Retail | WowFlavor::RetailPtr | WowFlavor::RetailBeta | WowFlavor::Unknown
            ),
            Self::ClassicFamily => matches!(
                flavor,
                WowFlavor::Classic
                    | WowFlavor::ClassicEra
                    | WowFlavor::ClassicAnniversary
                    | WowFlavor::ClassicPtr
                    | WowFlavor::Forever
            ),
        }
    }
}

pub struct CuratedGitHubAddon {
    pub repo: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub category_id: u32,
    pub cf_category_id: u32,
    pub scope: FlavorScope,
    pub summary: &'static str,
}

/// Verified official World of Warcraft addon repositories publishing GitHub Releases
/// (most with `BigWigsMods/packager` `release.json` for exact flavor matching).
/// Category IDs align with LiteForge's gallery filter bar.
pub const CURATED_GITHUB_ADDONS: &[CuratedGitHubAddon] = &[
    CuratedGitHubAddon {
        repo: "BigWigsMods/BigWigs",
        name: "BigWigs Bossmods",
        author: "BigWigsMods",
        category: "Boss Encounters",
        category_id: 26,
        cf_category_id: 1014,
        scope: FlavorScope::All,
        summary: "Modular, lightweight, non-intrusive raid boss encounter warnings and timers.",
    },
    CuratedGitHubAddon {
        repo: "BigWigsMods/LittleWigs",
        name: "LittleWigs",
        author: "BigWigsMods",
        category: "Boss Encounters",
        category_id: 26,
        cf_category_id: 1014,
        scope: FlavorScope::RetailOnly,
        summary: "Dungeon and Mythic+ boss encounter modules for BigWigs.",
    },
    CuratedGitHubAddon {
        repo: "DeadlyBossMods/DeadlyBossMods",
        name: "Deadly Boss Mods (DBM)",
        author: "MysticalOS",
        category: "Boss Encounters",
        category_id: 26,
        cf_category_id: 1014,
        scope: FlavorScope::All,
        summary: "Raid and dungeon boss timers, alerts, and voice warnings.",
    },
    CuratedGitHubAddon {
        repo: "WeakAuras/WeakAuras2",
        name: "WeakAuras",
        author: "WeakAuras Team",
        category: "Combat",
        category_id: 25,
        cf_category_id: 1019,
        scope: FlavorScope::NotForever,
        summary: "Flexible framework for displaying customizable graphics for buffs, debuffs, and events.",
    },
    CuratedGitHubAddon {
        repo: "Tercioo/Plater-Nameplates",
        name: "Plater Nameplates",
        author: "Tercioo",
        category: "Unit Frames",
        category_id: 21,
        cf_category_id: 1016,
        scope: FlavorScope::All,
        summary: "Highly customizable enemy & friendly nameplates with threat, castbars, and scripting.",
    },
    CuratedGitHubAddon {
        repo: "Questie/Questie",
        name: "Questie",
        author: "Questie Team",
        category: "Quests",
        category_id: 18,
        cf_category_id: 1013,
        scope: FlavorScope::ClassicFamily,
        summary: "Classic & Era quest helper showing available quests, objectives, and turn-ins on your map.",
    },
    CuratedGitHubAddon {
        repo: "RaiderIO/raiderio-addon",
        name: "Raider.IO Mythic Plus & Raid Progress",
        author: "Raider.IO",
        category: "Combat",
        category_id: 25,
        cf_category_id: 1019,
        scope: FlavorScope::RetailOnly,
        summary: "In-game Mythic+ scores, raid progression, and tooltip stats.",
    },
    CuratedGitHubAddon {
        repo: "Nnoggie/MythicDungeonTools",
        name: "Mythic Dungeon Tools",
        author: "Nnoggie",
        category: "Boss Encounters",
        category_id: 26,
        cf_category_id: 1014,
        scope: FlavorScope::RetailOnly,
        summary: "Plan and share Mythic+ dungeon routes, pulls, and enemy forces.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/Bartender4",
        name: "Bartender4",
        author: "Nevcairiel",
        category: "Action Bars",
        category_id: 19,
        cf_category_id: 1018,
        scope: FlavorScope::All,
        summary: "Full action bar replacement with custom layouts, keybinding, and visibility rules.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/Dominos",
        name: "Dominos",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        cf_category_id: 1018,
        scope: FlavorScope::All,
        summary: "Clean, lightweight modular action bar and cast bar replacement.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/OmniCC",
        name: "OmniCC",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        cf_category_id: 1018,
        scope: FlavorScope::All,
        summary: "Displays numeric cooldown timers directly on action buttons and items.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/tullaRange",
        name: "tullaRange",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        cf_category_id: 1018,
        scope: FlavorScope::All,
        summary: "Colors action buttons when out of range or lacking mana/energy.",
    },
    CuratedGitHubAddon {
        repo: "Cidan/BetterBags",
        name: "BetterBags",
        author: "Cidan",
        category: "Bags & Inventory",
        category_id: 20,
        cf_category_id: 1009,
        scope: FlavorScope::All,
        summary: "Modern categorized all-in-one bag replacement inspired by AdiBags.",
    },
    CuratedGitHubAddon {
        repo: "AdiAddons/AdiBags",
        name: "AdiBags",
        author: "AdiAddons",
        category: "Bags & Inventory",
        category_id: 20,
        cf_category_id: 1009,
        scope: FlavorScope::All,
        summary: "Classic categorized bag addon grouping items automatically into sections.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/ShadowedUnitFrames",
        name: "Shadowed Unit Frames",
        author: "Nevcairiel",
        category: "Unit Frames",
        category_id: 21,
        cf_category_id: 1016,
        scope: FlavorScope::All,
        summary: "Lightweight, highly configurable unit frames for player, target, party, and raid.",
    },
    CuratedGitHubAddon {
        repo: "Hekili/hekili",
        name: "Hekili Priority Helper",
        author: "Hekili",
        category: "Combat",
        category_id: 25,
        cf_category_id: 1019,
        scope: FlavorScope::RetailOnly,
        summary: "Real-time DPS and tank rotation priority recommendations.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/Mapster",
        name: "Mapster",
        author: "Nevcairiel",
        category: "Map & Minimap",
        category_id: 24,
        cf_category_id: 1011,
        scope: FlavorScope::All,
        summary: "Enhanced World Map with coordinates, fog-of-war clearing, and scaling.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/GatherMate2",
        name: "GatherMate2",
        author: "Nevcairiel",
        category: "Map & Minimap",
        category_id: 24,
        cf_category_id: 1011,
        scope: FlavorScope::All,
        summary: "Collects and displays herb, mining, fishing, and treasure nodes on your map and minimap.",
    },
    CuratedGitHubAddon {
        repo: "Stanzilla/AdvancedInterfaceOptions",
        name: "AdvancedInterfaceOptions",
        author: "Stanzilla",
        category: "UI & Misc",
        category_id: 27,
        cf_category_id: 1017,
        scope: FlavorScope::All,
        summary: "Restores hidden WoW interface settings and provides a CVar browser.",
    },
    CuratedGitHubAddon {
        repo: "funkydude/BugSack",
        name: "BugSack",
        author: "funkydude",
        category: "UI & Misc",
        category_id: 27,
        cf_category_id: 1017,
        scope: FlavorScope::All,
        summary: "Catches Lua errors cleanly in a minimap sack instead of interrupting gameplay.",
    },
    CuratedGitHubAddon {
        repo: "funkydude/BasicChatMods",
        name: "BasicChatMods",
        author: "funkydude",
        category: "UI & Misc",
        category_id: 27,
        cf_category_id: 1001,
        scope: FlavorScope::All,
        summary: "Minimalist chat improvements: copy text, timestamps, URLs, and history.",
    },
    CuratedGitHubAddon {
        repo: "sylvanaar/prat-3-0",
        name: "Prat 3.0",
        author: "Sylvanaar",
        category: "UI & Misc",
        category_id: 27,
        cf_category_id: 1001,
        scope: FlavorScope::All,
        summary: "Modular chat frame enhancement suite with class colors, copy, and sounds.",
    },
    CuratedGitHubAddon {
        repo: "Ketho/KethoCombatLog",
        name: "KethoCombatLog",
        author: "Ketho",
        category: "Combat",
        category_id: 25,
        cf_category_id: 1019,
        scope: FlavorScope::All,
        summary: "Clean, readable combat log viewer for World of Warcraft.",
    },
];

#[derive(Debug, Deserialize)]
struct GhRepoSearchResponse {
    #[serde(default)]
    items: Vec<GhRepoItem>,
}

#[derive(Debug, Deserialize)]
struct GhRepoItem {
    full_name: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    html_url: String,
    #[serde(default)]
    stargazers_count: u64,
    #[serde(default)]
    pushed_at: Option<String>,
    owner: GhRepoOwner,
}

#[derive(Debug, Deserialize)]
struct GhRepoOwner {
    login: String,
    #[serde(default)]
    avatar_url: Option<String>,
}

fn clean_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn is_curated_github_repo(repo: &str) -> bool {
    CURATED_GITHUB_ADDONS
        .iter()
        .any(|a| a.repo.eq_ignore_ascii_case(repo))
        || repo.eq_ignore_ascii_case("DeadlyBossMods/DBM-Retail")
}

pub fn find_curated_github_mirror(addon_name: &str, flavor: WowFlavor) -> Option<&'static str> {
    let target = clean_alnum(addon_name);
    if target.is_empty() {
        return None;
    }
    CURATED_GITHUB_ADDONS.iter().find_map(|a| {
        if !a.scope.matches(flavor) {
            return None;
        }
        let c_name = clean_alnum(a.name);
        let repo_tail = a.repo.split('/').nth(1).map(clean_alnum).unwrap_or_default();
        if c_name == target
            || repo_tail == target
            || (target.contains("deadlybossmods") && c_name.contains("deadlybossmods"))
            || (target.starts_with("mythicdung") && c_name.starts_with("mythicdung"))
        {
            Some(a.repo)
        } else {
            None
        }
    })
}

pub fn search_curated_github(
    query: &str,
    flavor: WowFlavor,
    category_ids: &[u32],
    installed_ids: &HashSet<String>,
) -> Vec<SearchResult> {
    let q = query.trim().to_ascii_lowercase();
    let q_alnum = clean_alnum(&q);
    let q_tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();

    CURATED_GITHUB_ADDONS
        .iter()
        .filter(|a| {
            if !a.scope.matches(flavor) {
                return false;
            }
            let cat_ok = category_ids.is_empty()
                || category_ids.contains(&a.category_id)
                || category_ids.contains(&a.cf_category_id);
            if !cat_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}",
                a.name.to_ascii_lowercase(),
                a.repo.to_ascii_lowercase(),
                a.author.to_ascii_lowercase(),
                a.summary.to_ascii_lowercase()
            );
            let name_alnum = clean_alnum(a.name);
            hay.contains(&q)
                || (!q_alnum.is_empty() && name_alnum.contains(&q_alnum))
                || (!q_tokens.is_empty() && q_tokens.iter().all(|tok| hay.contains(tok)))
        })
        .map(|a| SearchResult {
            provider: ProviderKind::GitHub,
            installed: installed_ids.contains(a.repo),
            external_id: a.repo.to_string(),
            name: a.name.to_string(),
            author: a.author.to_string(),
            summary: a.summary.to_string(),
            download_count: 0,
            thumbnail_url: None,
            website_url: Some(format!("https://github.com/{}", a.repo)),
            manual_download_url: None,
            source_url: Some(format!("https://github.com/{}", a.repo)),
            latest_version: None,
            latest_file_id: None,
            allow_mod_distribution: true,
            categories: vec![a.category.to_string()],
            game_versions: Vec::new(),
            last_updated: None,
            screenshots: Vec::new(),
        })
        .collect()
}

/// Live GitHub repository search for WoW addons when a query isn't found in the curated list.
pub async fn search_github_live(
    http: &Client,
    query: &str,
    installed_ids: &HashSet<String>,
) -> Result<Vec<SearchResult>, String> {
    let q = format!("{} topic:world-of-warcraft", query.trim());
    let resp = http
        .get("https://api.github.com/search/repositories")
        .header("User-Agent", "LiteForge/0.2")
        .header("Accept", "application/vnd.github+json")
        .query(&[("q", q.as_str()), ("sort", "stars"), ("per_page", "20")])
        .send()
        .await
        .map_err(|e| format!("GitHub search failed: {}", e))?;

    if !resp.status().is_success() {
        return Ok(Vec::new());
    }

    let body: GhRepoSearchResponse = resp
        .json()
        .await
        .map_err(|e| format!("Failed parsing GitHub search response: {}", e))?;

    Ok(body
        .items
        .into_iter()
        .map(|r| SearchResult {
            provider: ProviderKind::GitHub,
            installed: installed_ids.contains(&r.full_name),
            external_id: r.full_name,
            name: r.name,
            author: r.owner.login,
            summary: r
                .description
                .unwrap_or_else(|| "GitHub World of Warcraft addon repository".to_string()),
            download_count: r.stargazers_count,
            thumbnail_url: r.owner.avatar_url,
            website_url: Some(r.html_url.clone()),
            manual_download_url: None,
            source_url: Some(r.html_url),
            latest_version: None,
            latest_file_id: None,
            allow_mod_distribution: true,
            categories: vec!["GitHub".to_string()],
            game_versions: Vec::new(),
            last_updated: r.pushed_at,
            screenshots: Vec::new(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_github_catalog_filters_by_query_category_and_flavor() {
        let empty = HashSet::new();
        let all_retail = search_curated_github("", WowFlavor::Retail, &[], &empty);
        assert!(all_retail.len() >= 20);
        // Questie is Classic-family only, so excluded on Retail
        assert!(!all_retail.iter().any(|a| a.external_id == "Questie/Questie"));

        // Forever excludes Retail-only Raider.IO / LittleWigs and WeakAuras2
        let all_forever = search_curated_github("", WowFlavor::Forever, &[], &empty);
        assert!(all_forever.iter().any(|a| a.external_id == "Questie/Questie"));
        assert!(!all_forever.iter().any(|a| a.external_id == "RaiderIO/raiderio-addon"));
        assert!(!all_forever.iter().any(|a| a.external_id == "WeakAuras/WeakAuras2"));

        let bosses = search_curated_github("", WowFlavor::Retail, &[1014], &empty);
        assert!(bosses.iter().any(|a| a.external_id == "BigWigsMods/BigWigs"));
        assert!(bosses
            .iter()
            .any(|a| a.external_id == "DeadlyBossMods/DeadlyBossMods"));

        let multi = search_curated_github("", WowFlavor::ClassicEra, &[26, 18], &empty);
        assert!(multi.iter().any(|a| a.external_id == "BigWigsMods/BigWigs"));
        assert!(multi.iter().any(|a| a.external_id == "Questie/Questie"));

        let q = search_curated_github("weak auras", WowFlavor::Retail, &[], &empty);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].external_id, "WeakAuras/WeakAuras2");
    }
}
