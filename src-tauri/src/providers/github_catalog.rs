use crate::models::{ProviderKind, SearchResult};
use reqwest::Client;
use serde::Deserialize;
use std::collections::HashSet;

pub struct CuratedGitHubAddon {
    pub repo: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub category: &'static str,
    pub category_id: u32,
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
        summary: "Modular, lightweight, non-intrusive raid boss encounter warnings and timers.",
    },
    CuratedGitHubAddon {
        repo: "BigWigsMods/LittleWigs",
        name: "LittleWigs",
        author: "BigWigsMods",
        category: "Boss Encounters",
        category_id: 26,
        summary: "Dungeon and Mythic+ boss encounter modules for BigWigs.",
    },
    CuratedGitHubAddon {
        repo: "DeadlyBossMods/DBM-Retail",
        name: "Deadly Boss Mods (DBM)",
        author: "MysticalOS",
        category: "Boss Encounters",
        category_id: 26,
        summary: "Raid and dungeon boss timers, alerts, and voice warnings.",
    },
    CuratedGitHubAddon {
        repo: "WeakAuras/WeakAuras2",
        name: "WeakAuras",
        author: "WeakAuras Team",
        category: "Combat",
        category_id: 25,
        summary: "Flexible framework for displaying customizable graphics for buffs, debuffs, and events.",
    },
    CuratedGitHubAddon {
        repo: "Tercioo/Plater-Nameplates",
        name: "Plater Nameplates",
        author: "Tercioo",
        category: "Unit Frames",
        category_id: 21,
        summary: "Highly customizable enemy & friendly nameplates with threat, castbars, and scripting.",
    },
    CuratedGitHubAddon {
        repo: "Questie/Questie",
        name: "Questie",
        author: "Questie Team",
        category: "Quests",
        category_id: 18,
        summary: "Classic & Era quest helper showing available quests, objectives, and turn-ins on your map.",
    },
    CuratedGitHubAddon {
        repo: "RaiderIO/raiderio-addon",
        name: "Raider.IO Mythic Plus & Raid Progress",
        author: "Raider.IO",
        category: "Combat",
        category_id: 25,
        summary: "In-game Mythic+ scores, raid progression, and tooltip stats.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/Bartender4",
        name: "Bartender4",
        author: "Nevcairiel",
        category: "Action Bars",
        category_id: 19,
        summary: "Full action bar replacement with custom layouts, keybinding, and visibility rules.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/Dominos",
        name: "Dominos",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        summary: "Clean, lightweight modular action bar and cast bar replacement.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/OmniCC",
        name: "OmniCC",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        summary: "Displays numeric cooldown timers directly on action buttons and items.",
    },
    CuratedGitHubAddon {
        repo: "tullamods/tullaRange",
        name: "tullaRange",
        author: "Tuller",
        category: "Action Bars",
        category_id: 19,
        summary: "Colors action buttons when out of range or lacking mana/energy.",
    },
    CuratedGitHubAddon {
        repo: "Cidan/BetterBags",
        name: "BetterBags",
        author: "Cidan",
        category: "Bags & Inventory",
        category_id: 20,
        summary: "Modern categorized all-in-one bag replacement inspired by AdiBags.",
    },
    CuratedGitHubAddon {
        repo: "AdiAddons/AdiBags",
        name: "AdiBags",
        author: "AdiAddons",
        category: "Bags & Inventory",
        category_id: 20,
        summary: "Classic categorized bag addon grouping items automatically into sections.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/ShadowedUnitFrames",
        name: "Shadowed Unit Frames",
        author: "Nevcairiel",
        category: "Unit Frames",
        category_id: 21,
        summary: "Lightweight, highly configurable unit frames for player, target, party, and raid.",
    },
    CuratedGitHubAddon {
        repo: "Hekili/hekili",
        name: "Hekili Priority Helper",
        author: "Hekili",
        category: "Combat",
        category_id: 25,
        summary: "Real-time DPS and tank rotation priority recommendations.",
    },
    CuratedGitHubAddon {
        repo: "Nevcairiel/Mapster",
        name: "Mapster",
        author: "Nevcairiel",
        category: "Map & Minimap",
        category_id: 24,
        summary: "Enhanced World Map with coordinates, fog-of-war clearing, and scaling.",
    },
    CuratedGitHubAddon {
        repo: "Stanzilla/AdvancedInterfaceOptions",
        name: "AdvancedInterfaceOptions",
        author: "Stanzilla",
        category: "UI & Misc",
        category_id: 27,
        summary: "Restores hidden WoW interface settings and provides a CVar browser.",
    },
    CuratedGitHubAddon {
        repo: "funkydude/BugSack",
        name: "BugSack",
        author: "funkydude",
        category: "UI & Misc",
        category_id: 27,
        summary: "Catches Lua errors cleanly in a minimap sack instead of interrupting gameplay.",
    },
    CuratedGitHubAddon {
        repo: "funkydude/BasicChatMods",
        name: "BasicChatMods",
        author: "funkydude",
        category: "UI & Misc",
        category_id: 27,
        summary: "Minimalist chat improvements: copy text, timestamps, URLs, and history.",
    },
    CuratedGitHubAddon {
        repo: "sylvanaar/prat-3-0",
        name: "Prat 3.0",
        author: "Sylvanaar",
        category: "UI & Misc",
        category_id: 27,
        summary: "Modular chat frame enhancement suite with class colors, copy, and sounds.",
    },
    CuratedGitHubAddon {
        repo: "Ketho/KethoCombatLog",
        name: "KethoCombatLog",
        author: "Ketho",
        category: "Combat",
        category_id: 25,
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

pub fn search_curated_github(
    query: &str,
    category_ids: &[u32],
    installed_ids: &HashSet<String>,
) -> Vec<SearchResult> {
    let q = query.trim().to_ascii_lowercase();
    CURATED_GITHUB_ADDONS
        .iter()
        .filter(|a| {
            let cat_ok = category_ids.is_empty() || category_ids.contains(&a.category_id);
            let q_ok = q.is_empty()
                || a.name.to_ascii_lowercase().contains(&q)
                || a.repo.to_ascii_lowercase().contains(&q)
                || a.author.to_ascii_lowercase().contains(&q)
                || a.summary.to_ascii_lowercase().contains(&q);
            cat_ok && q_ok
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
            website_url: Some(r.html_url),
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
    fn curated_github_catalog_filters_by_query_and_category() {
        let empty = HashSet::new();
        let all = search_curated_github("", &[], &empty);
        assert!(all.len() >= 20);

        let bosses = search_curated_github("", &[26], &empty);
        assert!(bosses.iter().any(|a| a.external_id == "BigWigsMods/BigWigs"));
        assert!(bosses.iter().any(|a| a.external_id == "DeadlyBossMods/DBM-Retail"));

        let multi = search_curated_github("", &[26, 18], &empty);
        assert!(multi.iter().any(|a| a.external_id == "BigWigsMods/BigWigs"));
        assert!(multi.iter().any(|a| a.external_id == "Questie/Questie"));

        let q = search_curated_github("weakauras", &[], &empty);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].external_id, "WeakAuras/WeakAuras2");
    }
}
