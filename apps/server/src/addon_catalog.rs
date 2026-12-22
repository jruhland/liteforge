use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::{sanitize_part, AppState};

fn de_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

const CF_API_BASE: &str = "https://api.curseforge.com/v1";
const PROXIED_KEY_URL: &str = "https://cf.polymc.org/api";
const KEY_TTL: Duration = Duration::from_secs(12 * 3600);
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebCatalogAddon {
    pub id: String,
    pub provider: String,
    pub external_id: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub download_count: u64,
    pub thumbnail_url: Option<String>,
    pub website_url: Option<String>,
    pub install_deeplink: Option<String>,
    pub categories: Vec<String>,
    pub last_updated: Option<String>,
    pub latest_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonCatalogResponse {
    pub flavor: String,
    pub total: usize,
    pub addons: Vec<WebCatalogAddon>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddonCatalogQuery {
    #[serde(default = "default_forever")]
    pub flavor: String,
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub sort: String,
}

fn default_forever() -> String {
    "forever".to_string()
}

struct CuratedEntry {
    provider: &'static str,
    ext_id: &'static str,
    name: &'static str,
    author: &'static str,
    category: &'static str,
    flavors: &'static [&'static str],
    summary: &'static str,
    website: &'static str,
}

const CURATED_ADDONS: &[CuratedEntry] = &[
    CuratedEntry {
        provider: "github",
        ext_id: "Questie/Questie",
        name: "Questie",
        author: "Questie Team",
        category: "Quests & Leveling",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic"],
        summary: "Classic & WoW Forever quest helper showing available quests, objectives, and turn-ins on your map.",
        website: "https://github.com/Questie/Questie",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "BigWigsMods/BigWigs",
        name: "BigWigs Bossmods",
        author: "BigWigsMods",
        category: "Boss Encounters",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Modular, lightweight, non-intrusive raid boss encounter warnings and timers.",
        website: "https://github.com/BigWigsMods/BigWigs",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "DeadlyBossMods/DeadlyBossMods",
        name: "Deadly Boss Mods (DBM)",
        author: "MysticalOS",
        category: "Boss Encounters",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Raid and dungeon boss timers, alerts, and voice warnings.",
        website: "https://github.com/DeadlyBossMods/DeadlyBossMods",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "Tercioo/Plater-Nameplates",
        name: "Plater Nameplates",
        author: "Tercioo",
        category: "Unit Frames",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Highly customizable enemy & friendly nameplates with threat, castbars, and scripting.",
        website: "https://github.com/Tercioo/Plater-Nameplates",
    },
    CuratedEntry {
        provider: "tukui",
        ext_id: "elvui",
        name: "ElvUI",
        author: "Tukui / ElvUI Team",
        category: "UI Suites",
        flavors: &["classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Complete modular user interface replacement for World of Warcraft.",
        website: "https://tukui.org/elvui",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "Nevcairiel/Bartender4",
        name: "Bartender4",
        author: "Nevcairiel",
        category: "Action Bars",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Full action bar replacement with custom layouts, keybinding, and visibility rules.",
        website: "https://github.com/Nevcairiel/Bartender4",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "tullamods/Dominos",
        name: "Dominos",
        author: "Tuller",
        category: "Action Bars",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Clean, lightweight modular action bar and cast bar replacement.",
        website: "https://github.com/tullamods/Dominos",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "tullamods/OmniCC",
        name: "OmniCC",
        author: "Tuller",
        category: "Action Bars",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Displays numeric cooldown timers directly on action buttons and items.",
        website: "https://github.com/tullamods/OmniCC",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "Cidan/BetterBags",
        name: "BetterBags",
        author: "Cidan",
        category: "Bags & Inventory",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Modern categorized all-in-one bag replacement inspired by AdiBags.",
        website: "https://github.com/Cidan/BetterBags",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "Nevcairiel/ShadowedUnitFrames",
        name: "Shadowed Unit Frames",
        author: "Nevcairiel",
        category: "Unit Frames",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Lightweight, highly configurable unit frames for player, target, party, and raid.",
        website: "https://github.com/Nevcairiel/ShadowedUnitFrames",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "Nevcairiel/GatherMate2",
        name: "GatherMate2",
        author: "Nevcairiel",
        category: "Map & Economy",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Collects and displays herb, mining, fishing, and treasure nodes on your map and minimap.",
        website: "https://github.com/Nevcairiel/GatherMate2",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "WeakAuras/WeakAuras2",
        name: "WeakAuras",
        author: "WeakAuras Team",
        category: "Combat",
        flavors: &["classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Flexible framework for displaying customizable graphics for buffs, debuffs, and events.",
        website: "https://github.com/WeakAuras/WeakAuras2",
    },
    CuratedEntry {
        provider: "github",
        ext_id: "funkydude/BugSack",
        name: "BugSack",
        author: "funkydude",
        category: "UI Suites",
        flavors: &["forever", "classic_era", "classic_anniversary", "classic", "retail"],
        summary: "Catches Lua errors cleanly in a minimap sack instead of interrupting gameplay.",
        website: "https://github.com/funkydude/BugSack",
    },
];

fn cf_version_type_for_flavor(flavor: &str) -> u32 {
    match flavor {
        "forever" => 88568,
        "classic_era" => 67408,
        "classic_anniversary" => 73246,
        "classic" => 79434,
        _ => 517, // retail
    }
}

fn cf_category_id_for_filter(cat: &str) -> Option<u32> {
    match cat.trim().to_ascii_lowercase().as_str() {
        "combat" => Some(1019),
        "boss" | "boss encounters" => Some(1014),
        "quests" | "quests & leveling" => Some(1013),
        "bags" | "bags & inventory" => Some(1009),
        "bars" | "action bars" => Some(1018),
        "frames" | "unit frames" => Some(1016),
        "map" | "map & economy" | "auction" => Some(1005),
        "ui" | "ui suites" => Some(1017),
        _ => None,
    }
}

struct CatalogRuntimeCache {
    cf_key: Option<(String, Instant)>,
    searches: HashMap<String, (Vec<WebCatalogAddon>, Instant)>,
}

fn runtime_cache() -> &'static Mutex<CatalogRuntimeCache> {
    static CACHE: OnceLock<Mutex<CatalogRuntimeCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(CatalogRuntimeCache {
            cf_key: None,
            searches: HashMap::new(),
        })
    })
}

#[derive(Deserialize)]
struct PolyKeyResp {
    token: Option<String>,
}

pub(crate) async fn resolve_cf_api_key(http: &reqwest::Client) -> Option<String> {
    if let Ok(env_key) = std::env::var("LITEFORGE_CF_API_KEY")
        .or_else(|_| std::env::var("CURSEFORGE_API_KEY"))
    {
        if !env_key.trim().is_empty() {
            return Some(env_key.trim().to_string());
        }
    }
    {
        let guard = runtime_cache().lock().unwrap();
        if let Some((ref k, ts)) = guard.cf_key {
            if ts.elapsed() < KEY_TTL {
                return Some(k.clone());
            }
        }
    }
    let resp = http
        .get(PROXIED_KEY_URL)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let parsed: PolyKeyResp = resp.json().await.ok()?;
    let tok = parsed.token?.trim().to_string();
    if tok.is_empty() {
        return None;
    }
    let mut guard = runtime_cache().lock().unwrap();
    guard.cf_key = Some((tok.clone(), Instant::now()));
    Some(tok)
}

#[derive(Deserialize)]
struct CfSearchEnvelope {
    #[serde(default, deserialize_with = "de_null_default")]
    data: Vec<CfModItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfModItem {
    id: u32,
    name: String,
    #[serde(default, deserialize_with = "de_null_default")]
    summary: String,
    #[serde(default, deserialize_with = "de_null_default")]
    download_count: f64,
    #[serde(default)]
    links: Option<CfModLinks>,
    #[serde(default)]
    logo: Option<CfModLogo>,
    #[serde(default, deserialize_with = "de_null_default")]
    categories: Vec<CfModCat>,
    #[serde(default)]
    date_modified: Option<String>,
    #[serde(default, deserialize_with = "de_null_default")]
    authors: Vec<CfModAuthor>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfModLinks {
    website_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfModLogo {
    thumbnail_url: Option<String>,
}

#[derive(Deserialize)]
struct CfModCat {
    name: String,
}

#[derive(Deserialize)]
struct CfModAuthor {
    name: String,
}

fn norm_dedupe_name(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// LiteForge Companion is bundled and managed by LiteForge Desktop directly,
/// so it should never appear in the public Addon Directory.
fn is_builtin_companion_addon(name: &str, external_id: &str) -> bool {
    let norm = norm_dedupe_name(name);
    norm == "liteforgecompanion"
        || norm.starts_with("liteforgecompanion")
        || external_id.eq_ignore_ascii_case("jruhland/liteforge")
}

pub async fn search_addon_catalog(
    State(state): State<Arc<AppState>>,
    Query(q): Query<AddonCatalogQuery>,
) -> impl IntoResponse {
    let flavor = sanitize_part(&q.flavor, 24);
    let query_trim = q.q.trim().to_string();
    let cat_trim = q.category.trim().to_string();
    let sort_mode = if q.sort.trim().eq_ignore_ascii_case("updated") {
        "updated"
    } else {
        "popular"
    };

    let intent = crate::addon_mirror::extract_addon_intent(&query_trim);
    let effective_cat = if (!cat_trim.is_empty() && !cat_trim.eq_ignore_ascii_case("all"))
        || intent.inferred_category.is_none()
    {
        cat_trim.clone()
    } else {
        intent.inferred_category.unwrap_or("").to_string()
    };

    let cache_key = format!(
        "{}|{}|{}|{}",
        flavor,
        query_trim.to_ascii_lowercase(),
        cat_trim.to_ascii_lowercase(),
        sort_mode
    );

    {
        let guard = runtime_cache().lock().unwrap();
        if let Some((cached, ts)) = guard.searches.get(&cache_key) {
            if ts.elapsed() < SEARCH_CACHE_TTL {
                return (
                    StatusCode::OK,
                    [(
                        axum::http::header::CACHE_CONTROL,
                        "public, max-age=120, stale-while-revalidate=300",
                    )],
                    Json(AddonCatalogResponse {
                        flavor,
                        total: cached.len(),
                        addons: cached.clone(),
                    }),
                );
            }
        }
    }

    let mut combined: Vec<WebCatalogAddon> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    // 1. Live CurseForge search for this WoW flavor
    if let Some(api_key) = resolve_cf_api_key(&state.http).await {
        let vt_id = cf_version_type_for_flavor(&flavor);
        let sort_field = if sort_mode == "updated" { "3" } else { "2" }; // 2 = Popularity, 3 = LastUpdated
        let mut params: Vec<(&str, String)> = vec![
            ("gameId", "1".to_string()),
            ("gameVersionTypeId", vt_id.to_string()),
            ("sortField", sort_field.to_string()),
            ("sortOrder", "desc".to_string()),
            ("pageSize", "36".to_string()),
        ];
        if !query_trim.is_empty() {
            // Send cleaned core keyword (e.g. "improve my bags" -> "bags") so upstream matches
            let upstream_q = if !intent.upstream_keyword.is_empty() {
                intent.upstream_keyword.clone()
            } else {
                query_trim.clone()
            };
            params.push(("searchFilter", upstream_q));
        }
        if let Some(cid) = cf_category_id_for_filter(&effective_cat) {
            params.push(("categoryId", cid.to_string()));
        }

        if let Ok(resp) = state
            .http
            .get(format!("{}/mods/search", CF_API_BASE))
            .header("x-api-key", api_key)
            .header("Accept", "application/json")
            .query(&params)
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(env) = resp.json::<CfSearchEnvelope>().await {
                    for m in env.data {
                        if is_builtin_companion_addon(&m.name, &m.id.to_string()) {
                            continue;
                        }
                        let dkey = norm_dedupe_name(&m.name);
                        if !dkey.is_empty() {
                            seen_names.insert(dkey);
                        }
                        let author = m
                            .authors
                            .first()
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| "Author".to_string());
                        let cats: Vec<String> =
                            m.categories.into_iter().take(3).map(|c| c.name).collect();
                        combined.push(WebCatalogAddon {
                            id: format!("cf:{}", m.id),
                            provider: "curseforge".to_string(),
                            external_id: m.id.to_string(),
                            name: m.name,
                            author,
                            summary: m.summary,
                            download_count: m.download_count.max(0.0) as u64,
                            thumbnail_url: m.logo.and_then(|l| l.thumbnail_url),
                            website_url: m.links.and_then(|l| l.website_url),
                            install_deeplink: Some(format!("liteforge://install?addonId={}", m.id)),
                            categories: cats,
                            last_updated: m.date_modified,
                            latest_version: None,
                        });
                    }
                }
            }
        }
    }

    // 2. Merge self-hosted Hybrid Postgres TSVECTOR + 128-dim Vector Search hits from `addon_index`
    if !query_trim.is_empty() {
        let (mirror_hits, _) = crate::addon_mirror::hybrid_search_addons(
            &intent.expanded_query,
            &effective_cat,
            &flavor,
            0,
            24,
        )
        .await;
        for m in mirror_hits {
            if is_builtin_companion_addon(&m.name, &m.id.to_string()) {
                continue;
            }
            let dkey = norm_dedupe_name(&m.name);
            if seen_names.contains(&dkey) {
                continue;
            }
            if !dkey.is_empty() {
                seen_names.insert(dkey);
            }
            let author = m
                .authors
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "Author".to_string());
            let cats: Vec<String> = m.categories.into_iter().take(3).map(|c| c.name).collect();
            combined.push(WebCatalogAddon {
                id: format!("cf:{}", m.id),
                provider: "curseforge".to_string(),
                external_id: m.id.to_string(),
                name: m.name,
                author,
                summary: m.summary,
                download_count: m.download_count.max(0) as u64,
                thumbnail_url: m.logo.map(|l| l.thumbnail_url),
                website_url: m.links.map(|l| l.website_url).filter(|u| !u.is_empty()),
                install_deeplink: Some(format!("liteforge://install?addonId={}", m.id)),
                categories: cats,
                last_updated: m.date_modified,
                latest_version: None,
            });
        }
    }

    // 3. Merge matching Curated Open-Source Addons using vector similarity + intent match
    let q_low = query_trim.to_ascii_lowercase();
    let cat_low = cat_trim.to_ascii_lowercase();
    let eff_cat_low = effective_cat.to_ascii_lowercase();
    let q_vec = if !query_trim.is_empty() {
        Some(crate::addon_mirror::compute_text_embedding(
            &intent.expanded_query,
        ))
    } else {
        None
    };
    let mut curated_scored: Vec<(f32, WebCatalogAddon)> = Vec::new();
    for cur in CURATED_ADDONS {
        if is_builtin_companion_addon(cur.name, cur.ext_id) {
            continue;
        }
        if !cur.flavors.contains(&flavor.as_str()) {
            continue;
        }
        if !cat_low.is_empty()
            && cat_low != "all"
            && !cur.category.to_ascii_lowercase().contains(&cat_low)
        {
            continue;
        }
        let doc_text = format!("{} {} {} {}", cur.name, cur.author, cur.category, cur.summary);
        let vec_score = if let Some(ref qv) = q_vec {
            let dv = crate::addon_mirror::compute_text_embedding(&doc_text);
            let sim = crate::addon_mirror::cosine_similarity(qv, &dv).max(0.0);
            let exact = cur.name.to_ascii_lowercase().contains(&q_low)
                || cur.summary.to_ascii_lowercase().contains(&q_low)
                || cur.author.to_ascii_lowercase().contains(&q_low);
            let cat_match = !eff_cat_low.is_empty()
                && cur.category.to_ascii_lowercase().contains(&eff_cat_low);
            if !exact && !cat_match && sim < 0.18 {
                continue;
            }
            sim + if exact { 0.45 } else { 0.0 } + if cat_match { 0.35 } else { 0.0 }
        } else {
            0.0
        };
        let dkey = norm_dedupe_name(cur.name);
        if seen_names.contains(&dkey) {
            continue;
        }
        seen_names.insert(dkey);

        let item = WebCatalogAddon {
            id: format!("{}:{}", cur.provider, cur.ext_id),
            provider: cur.provider.to_string(),
            external_id: cur.ext_id.to_string(),
            name: cur.name.to_string(),
            author: cur.author.to_string(),
            summary: cur.summary.to_string(),
            download_count: 0,
            thumbnail_url: None,
            website_url: Some(cur.website.to_string()),
            install_deeplink: None,
            categories: vec![cur.category.to_string()],
            last_updated: None,
            latest_version: None,
        };
        curated_scored.push((vec_score, item));
    }
    curated_scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, item) in curated_scored {
        combined.push(item);
    }

    {
        let mut guard = runtime_cache().lock().unwrap();
        if guard.searches.len() >= 64 {
            guard.searches.clear();
        }
        guard
            .searches
            .insert(cache_key, (combined.clone(), Instant::now()));
    }

    (
        StatusCode::OK,
        [(
            axum::http::header::CACHE_CONTROL,
            "public, max-age=120, stale-while-revalidate=300",
        )],
        Json(AddonCatalogResponse {
            flavor,
            total: combined.len(),
            addons: combined,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_builtin_liteforge_companion_from_directory() {
        assert!(CURATED_ADDONS
            .iter()
            .all(|e| !is_builtin_companion_addon(e.name, e.ext_id)));
        assert!(is_builtin_companion_addon("LiteForge Companion", "12345"));
        assert!(is_builtin_companion_addon("LiteForgeCompanion_Guide", "12345"));
        assert!(is_builtin_companion_addon("Anything", "jruhland/liteforge"));
        assert!(!is_builtin_companion_addon("Questie", "Questie/Questie"));
    }
}
