use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio_postgres::Client;

use crate::{pg, AppState};

// ============================================================================
// Persistent Backend-Driven Game Configuration (`game_config` Postgres table)
// Keeps classes, specs, buffs/utilities, boss overlays & formulas server-side
// so WoW patches and flavor overrides never require frontend hardcoding.
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidSpecDef {
    pub id: String,
    pub label: String,
    pub role: String, // "tank" | "healer" | "dps"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidClassDef {
    pub id: String,
    pub name: String,
    pub color: String,
    pub specs: Vec<RaidSpecDef>,
    pub provides: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BossOverlayConfig {
    pub instance_name: String,
    pub boss_name: String,
    pub tank: String,
    pub healer: String,
    pub dps: String,
    pub recommended_tanks: usize,
    pub recommended_healers: usize,
    pub swap_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidRosterSlotConfig {
    pub id: usize,
    pub name: String,
    pub class_id: String,
    pub primary_spec: String,
    pub dual_spec: String,
    pub use_dual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidPlannerConfigPayload {
    pub flavor: String,
    pub version: i64,
    pub classes: Vec<RaidClassDef>,
    pub core_coverage: Vec<String>,
    pub boss_overlays: Vec<BossOverlayConfig>,
    pub initial_roster: Vec<RaidRosterSlotConfig>,
}

fn default_raid_planner_config(flavor: &str) -> RaidPlannerConfigPayload {
    let classes = vec![
        RaidClassDef {
            id: "warrior".into(),
            name: "Warrior".into(),
            color: "#c69b6d".into(),
            specs: vec![
                RaidSpecDef { id: "arms".into(), label: "Arms".into(), role: "dps".into() },
                RaidSpecDef { id: "fury".into(), label: "Fury".into(), role: "dps".into() },
                RaidSpecDef { id: "prot".into(), label: "Protection".into(), role: "tank".into() },
            ],
            provides: vec!["Sunder Armor".into(), "Battle Shout".into(), "Interrupts".into()],
        },
        RaidClassDef {
            id: "paladin".into(),
            name: "Paladin".into(),
            color: "#f48cba".into(),
            specs: vec![
                RaidSpecDef { id: "holy".into(), label: "Holy".into(), role: "healer".into() },
                RaidSpecDef { id: "prot".into(), label: "Protection".into(), role: "tank".into() },
                RaidSpecDef { id: "ret".into(), label: "Retribution".into(), role: "dps".into() },
            ],
            provides: vec!["Blessings (Kings/Might)".into(), "Magic Dispel".into(), "Poison/Disease".into()],
        },
        RaidClassDef {
            id: "hunter".into(),
            name: "Hunter".into(),
            color: "#aad372".into(),
            specs: vec![
                RaidSpecDef { id: "bm".into(), label: "Beast Mastery".into(), role: "dps".into() },
                RaidSpecDef { id: "mm".into(), label: "Marksmanship".into(), role: "dps".into() },
                RaidSpecDef { id: "surv".into(), label: "Survival".into(), role: "dps".into() },
            ],
            provides: vec!["Trueshot Aura".into(), "Tranq Shot".into()],
        },
        RaidClassDef {
            id: "rogue".into(),
            name: "Rogue".into(),
            color: "#fff468".into(),
            specs: vec![
                RaidSpecDef { id: "combat".into(), label: "Combat".into(), role: "dps".into() },
                RaidSpecDef { id: "assassination".into(), label: "Assassination".into(), role: "dps".into() },
                RaidSpecDef { id: "sub".into(), label: "Subtlety".into(), role: "dps".into() },
            ],
            provides: vec!["Interrupts".into(), "Expose Armor".into()],
        },
        RaidClassDef {
            id: "priest".into(),
            name: "Priest".into(),
            color: "#ffffff".into(),
            specs: vec![
                RaidSpecDef { id: "disc".into(), label: "Discipline".into(), role: "healer".into() },
                RaidSpecDef { id: "holy".into(), label: "Holy".into(), role: "healer".into() },
                RaidSpecDef { id: "shadow".into(), label: "Shadow".into(), role: "dps".into() },
            ],
            provides: vec!["Fortitude".into(), "Magic Dispel".into(), "Poison/Disease".into(), "Fear Ward".into()],
        },
        RaidClassDef {
            id: "shaman".into(),
            name: "Shaman".into(),
            color: "#0070dd".into(),
            specs: vec![
                RaidSpecDef { id: "resto".into(), label: "Restoration".into(), role: "healer".into() },
                RaidSpecDef { id: "enh".into(), label: "Enhancement".into(), role: "dps".into() },
                RaidSpecDef { id: "ele".into(), label: "Elemental".into(), role: "dps".into() },
            ],
            provides: vec!["Windfury Totem".into(), "Poison/Disease".into(), "Interrupts".into()],
        },
        RaidClassDef {
            id: "mage".into(),
            name: "Mage".into(),
            color: "#3fc7eb".into(),
            specs: vec![
                RaidSpecDef { id: "frost".into(), label: "Frost".into(), role: "dps".into() },
                RaidSpecDef { id: "fire".into(), label: "Fire".into(), role: "dps".into() },
                RaidSpecDef { id: "arcane".into(), label: "Arcane".into(), role: "dps".into() },
            ],
            provides: vec!["Arcane Intellect".into(), "Decurse".into(), "Interrupts".into()],
        },
        RaidClassDef {
            id: "warlock".into(),
            name: "Warlock".into(),
            color: "#8788ee".into(),
            specs: vec![
                RaidSpecDef { id: "aff".into(), label: "Affliction".into(), role: "dps".into() },
                RaidSpecDef { id: "demo".into(), label: "Demonology".into(), role: "dps".into() },
                RaidSpecDef { id: "destro".into(), label: "Destruction".into(), role: "dps".into() },
            ],
            provides: vec!["Curse of Elements".into(), "Soulstone / Healthstone".into()],
        },
        RaidClassDef {
            id: "druid".into(),
            name: "Druid".into(),
            color: "#ff7c0a".into(),
            specs: vec![
                RaidSpecDef { id: "resto".into(), label: "Restoration".into(), role: "healer".into() },
                RaidSpecDef { id: "feral_cat".into(), label: "Feral (Cat)".into(), role: "dps".into() },
                RaidSpecDef { id: "feral_bear".into(), label: "Feral (Bear)".into(), role: "tank".into() },
                RaidSpecDef { id: "balance".into(), label: "Balance".into(), role: "dps".into() },
            ],
            provides: vec!["Mark of the Wild".into(), "Faerie Fire".into(), "Decurse".into(), "Poison/Disease".into()],
        },
    ];

    let core_coverage = vec![
        "Sunder Armor",
        "Faerie Fire",
        "Curse of Elements",
        "Battle Shout",
        "Fortitude",
        "Mark of the Wild",
        "Arcane Intellect",
        "Magic Dispel",
        "Decurse",
        "Poison/Disease",
        "Interrupts",
        "Fear Ward",
    ]
    .into_iter()
    .map(String::from)
    .collect();

    // Boss overlays are inferred strictly from indexed combat logs & Codex boss NPCs
    // (or overridden via DB-stored `game_config`). Zero hardcoded raid/boss arrays.
    let boss_overlays: Vec<BossOverlayConfig> = Vec::new();

    let initial_roster = vec![
        RaidRosterSlotConfig { id: 1, name: "MT".into(), class_id: "warrior".into(), primary_spec: "prot".into(), dual_spec: "fury".into(), use_dual: false },
        RaidRosterSlotConfig { id: 2, name: "OT".into(), class_id: "warrior".into(), primary_spec: "fury".into(), dual_spec: "prot".into(), use_dual: true },
        RaidRosterSlotConfig { id: 3, name: "H1".into(), class_id: "priest".into(), primary_spec: "holy".into(), dual_spec: "shadow".into(), use_dual: false },
        RaidRosterSlotConfig { id: 4, name: "H2".into(), class_id: "paladin".into(), primary_spec: "holy".into(), dual_spec: "ret".into(), use_dual: false },
        RaidRosterSlotConfig { id: 5, name: "H3".into(), class_id: "druid".into(), primary_spec: "resto".into(), dual_spec: "feral_bear".into(), use_dual: false },
        RaidRosterSlotConfig { id: 6, name: "D1".into(), class_id: "mage".into(), primary_spec: "frost".into(), dual_spec: "fire".into(), use_dual: false },
        RaidRosterSlotConfig { id: 7, name: "D2".into(), class_id: "warlock".into(), primary_spec: "aff".into(), dual_spec: "destro".into(), use_dual: false },
        RaidRosterSlotConfig { id: 8, name: "D3".into(), class_id: "rogue".into(), primary_spec: "combat".into(), dual_spec: "assassination".into(), use_dual: false },
        RaidRosterSlotConfig { id: 9, name: "D4".into(), class_id: "hunter".into(), primary_spec: "bm".into(), dual_spec: "mm".into(), use_dual: false },
    ];

    RaidPlannerConfigPayload {
        flavor: flavor.to_string(),
        version: 1,
        classes,
        core_coverage,
        boss_overlays,
        initial_roster,
    }
}

pub async fn load_raid_planner_config(client: &Client, flavor: &str) -> RaidPlannerConfigPayload {
    let fl = flavor.trim().to_ascii_lowercase();
    let stored = crate::db::game_config_repo::get_config_json(client, &fl, "raid_planner")
        .await
        .ok()
        .flatten();
    if let Some((ver, json)) = stored {
        if let Ok(mut parsed) = serde_json::from_str::<RaidPlannerConfigPayload>(&json) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_raid_planner_config(&fl);
    if let Ok(json) = serde_json::to_string(&def) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let _ = crate::db::game_config_repo::seed_config_if_missing(
            client,
            &fl,
            "raid_planner",
            &json,
            now,
        )
        .await;
    }
    def
}

#[derive(Debug, Deserialize)]
pub struct GameConfigQuery {
    pub flavor: Option<String>,
}

pub async fn get_raid_planner_config(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase();

    let mut cfg = if let Some(client) = pg::get_client().await {
        let mut c = load_raid_planner_config(&client, &flavor).await;
        let mut seen: std::collections::HashSet<String> = c
            .boss_overlays
            .iter()
            .map(|b| {
                format!(
                    "{}:{}",
                    b.instance_name.to_ascii_lowercase(),
                    b.boss_name.to_ascii_lowercase()
                )
            })
            .collect();

        // Infer bosses directly from indexed combat logs when no explicit DB overrides exist
        if c.boss_overlays.is_empty() {
            if let Ok(rows) = client
                .query(
                    "SELECT r.zone_name, f.boss_name, COUNT(*)::BIGINT AS cnt
                     FROM log_fights f
                     JOIN log_reports r ON r.code = f.report_code
                     WHERE r.flavor = $1 AND f.is_boss = TRUE AND f.boss_name <> ''
                     GROUP BY r.zone_name, f.boss_name
                     ORDER BY cnt DESC, r.zone_name ASC, f.boss_name ASC
                     LIMIT 60",
                    &[&flavor],
                )
                .await
            {
                for r in rows {
                    let inst: String = r.get(0);
                    let boss: String = r.get(1);
                    let key = format!("{}:{}", inst.to_ascii_lowercase(), boss.to_ascii_lowercase());
                    if seen.insert(key) {
                        c.boss_overlays.push(BossOverlayConfig {
                            instance_name: inst,
                            boss_name: boss,
                            tank: String::new(),
                            healer: String::new(),
                            dps: String::new(),
                            recommended_tanks: 2,
                            recommended_healers: 4,
                            swap_hint: String::new(),
                        });
                    }
                }
            }
        }

        // Also merge any boss NPCs discovered in Codex (`codex_entries` where `entry_type = 'npc'`)
        if let Ok(rows) = client
            .query(
                "SELECT zone_name, name,
                        MAX(
                            CASE
                                WHEN COALESCE(data->>'kill_samples', '') ~ '^[0-9]+$' THEN (data->>'kill_samples')::bigint
                                WHEN COALESCE(data->>'sample_count', '') ~ '^[0-9]+$' THEN (data->>'sample_count')::bigint
                                ELSE 0
                            END
                        ) AS sc
                 FROM codex_entries
                 WHERE flavor = $1
                   AND entry_type = 'npc'
                   AND zone_name <> ''
                   AND name <> ''
                   AND (
                       LOWER(COALESCE(data->>'is_boss', '')) IN ('true', '1', 't')
                       OR (CASE WHEN COALESCE(data->>'rank', '') ~ '^[0-9]+$' THEN (data->>'rank')::int ELSE 0 END) >= 3
                       OR LOWER(COALESCE(data->>'classification', '')) IN ('worldboss', 'boss')
                   )
                 GROUP BY zone_name, name
                 ORDER BY sc DESC, zone_name ASC, name ASC
                 LIMIT 60",
                &[&flavor],
            )
            .await
        {
            for r in rows {
                let inst: String = r.get(0);
                let boss: String = r.get(1);
                let key = format!("{}:{}", inst.to_ascii_lowercase(), boss.to_ascii_lowercase());
                if seen.insert(key) {
                    c.boss_overlays.push(BossOverlayConfig {
                        instance_name: inst,
                        boss_name: boss,
                        tank: String::new(),
                        healer: String::new(),
                        dps: String::new(),
                        recommended_tanks: 2,
                        recommended_healers: 4,
                        swap_hint: String::new(),
                    });
                }
            }
        }
        c
    } else {
        default_raid_planner_config(&flavor)
    };

    cfg.flavor = flavor;
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=300")],
        Json(serde_json::to_value(cfg).unwrap()),
    )
        .into_response()
}

// ============================================================================
// Flavor-Scoped Codex UI Config (`GET /api/v1/config/codex?flavor=...`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuickSearch {
    pub label: String,
    pub q: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexCategoryCard {
    pub kind: String,
    pub label: String,
    pub desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexUiConfig {
    pub flavor: String,
    pub version: i64,
    pub level_cap: u32,
    pub quick_searches: Vec<CodexQuickSearch>,
    pub categories: Vec<CodexCategoryCard>,
}

fn normalize_config_flavor(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "retail" | "mainline" => "retail".to_string(),
        "classic" | "classic_era" | "era" | "tbc" | "tbc_classic" | "cataclysm" | "mop" | "mop_classic" => "classic".to_string(),
        _ => "forever".to_string(),
    }
}

pub fn default_codex_config(flavor: &str) -> CodexUiConfig {
    let fl = normalize_config_flavor(flavor);
    let categories = vec![
        CodexCategoryCard { kind: "item".into(), label: "Items".into(), desc: "Gear, weapons, drops & quest rewards".into() },
        CodexCategoryCard { kind: "quest".into(), label: "Quests".into(), desc: "Chains, XP, objectives & rewards".into() },
        CodexCategoryCard { kind: "npc".into(), label: "NPCs".into(), desc: "Bosses, rares, vendors & drop tables".into() },
        CodexCategoryCard { kind: "spell".into(), label: "Spells".into(), desc: "Abilities, ranks & crafted recipes".into() },
        CodexCategoryCard { kind: "object".into(), label: "Objects".into(), desc: "Chests, nodes & interactive spawns".into() },
    ];
    let (level_cap, quick_searches) = match fl.as_str() {
        "retail" => (
            80,
            vec![
                CodexQuickSearch { label: "Trinket".into(), q: "Trinket".into(), kind: "item".into() },
                CodexQuickSearch { label: "Tier".into(), q: "Tier".into(), kind: "item".into() },
                CodexQuickSearch { label: "Enchant".into(), q: "Enchant".into(), kind: "item".into() },
                CodexQuickSearch { label: "Flask".into(), q: "Flask".into(), kind: "item".into() },
                CodexQuickSearch { label: "Mythic".into(), q: "Mythic".into(), kind: "item".into() },
                CodexQuickSearch { label: "Delves".into(), q: "Delve".into(), kind: "quest".into() },
            ],
        ),
        "classic" => (
            60,
            vec![
                CodexQuickSearch { label: "Arcanite".into(), q: "Arcanite".into(), kind: "item".into() },
                CodexQuickSearch { label: "Black Lotus".into(), q: "Black Lotus".into(), kind: "item".into() },
                CodexQuickSearch { label: "Thunderfury".into(), q: "Thunderfury".into(), kind: "item".into() },
                CodexQuickSearch { label: "Molten Core".into(), q: "Molten Core".into(), kind: "quest".into() },
                CodexQuickSearch { label: "Onyxia".into(), q: "Onyxia".into(), kind: "npc".into() },
                CodexQuickSearch { label: "Naxxramas".into(), q: "Naxxramas".into(), kind: "quest".into() },
            ],
        ),
        _ => (
            60,
            vec![
                CodexQuickSearch { label: "Arcanite".into(), q: "Arcanite".into(), kind: "item".into() },
                CodexQuickSearch { label: "Black Lotus".into(), q: "Black Lotus".into(), kind: "item".into() },
                CodexQuickSearch { label: "Spell Power".into(), q: "Spell Power".into(), kind: "item".into() },
                CodexQuickSearch { label: "Trinket".into(), q: "Trinket".into(), kind: "item".into() },
                CodexQuickSearch { label: "Mount Hyjal".into(), q: "Hyjal".into(), kind: "quest".into() },
                CodexQuickSearch { label: "Riverglades".into(), q: "Riverglades".into(), kind: "quest".into() },
            ],
        ),
    };
    CodexUiConfig {
        flavor: fl,
        version: 1,
        level_cap,
        quick_searches,
        categories,
    }
}

pub async fn load_codex_config(client: &Client, flavor: &str) -> CodexUiConfig {
    let fl = normalize_config_flavor(flavor);
    if let Ok(Some((ver, raw))) =
        crate::db::game_config_repo::get_config_json(client, &fl, "codex_ui").await
    {
        if let Ok(mut parsed) = serde_json::from_str::<CodexUiConfig>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_codex_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(
            client, &fl, "codex_ui", &payload, 0,
        )
        .await;
    }
    def
}

pub async fn get_codex_config(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let cfg = match pg::get_client().await {
        Some(client) => load_codex_config(&client, flavor).await,
        None => default_codex_config(flavor),
    };
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=300")],
        Json(serde_json::to_value(cfg).unwrap()),
    )
        .into_response()
}

// ============================================================================
// Flavor-Scoped Guides Config (`GET /api/v1/config/guides?flavor=...`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideMilestone {
    pub range: String,
    pub zones: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuidesConfig {
    pub flavor: String,
    pub version: i64,
    pub headline: String,
    pub tagline: String,
    pub in_game_callout: String,
    pub milestones_title: String,
    pub route_milestones: Vec<GuideMilestone>,
}

pub fn default_guides_config(flavor: &str) -> GuidesConfig {
    let fl = normalize_config_flavor(flavor);
    match fl.as_str() {
        "retail" => GuidesConfig {
            flavor: fl,
            version: 1,
            headline: "Class Builds & Rotations".into(),
            tagline: "Modern talent priorities, openers, core rotations, and raid/Mythic+ utility guides.".into(),
            in_game_callout: "Use LiteForge Desktop to keep your combat logs, Armory gear, and encounter guides synced automatically across patches.".into(),
            milestones_title: "Endgame Progression Path".into(),
            route_milestones: vec![
                GuideMilestone { range: "Campaign".into(), zones: "Leveling Story & Side Hubs".into(), note: "Unlock account-wide renown, flying, and endgame activities.".into() },
                GuideMilestone { range: "Delves / Heroic".into(), zones: "Delves & Heroic Dungeons".into(), note: "Fast solo & group gearing right into the Great Vault.".into() },
                GuideMilestone { range: "M+ / Raid".into(), zones: "Mythic+ Keys & Current Raid".into(), note: "Optimize weekly Vault slots, tier set bonuses, and crafted embellishments.".into() },
            ],
        },
        "classic" => GuidesConfig {
            flavor: fl,
            version: 1,
            headline: "Class Builds & Rotations".into(),
            tagline: "Opinionated Classic specs, openers, core rotations, and train-vs-skip lists to save gold for your mount.".into(),
            in_game_callout: "Class guides cover build & rotation only — follow your in-game questing route and dungeon brackets for step-by-step progression.".into(),
            milestones_title: "1–60 Classic Zone Progression".into(),
            route_milestones: vec![
                GuideMilestone { range: "1–12".into(), zones: "Starting Zones".into(), note: "Fast class quests & weapon upgrades first.".into() },
                GuideMilestone { range: "12–24".into(), zones: "Barrens / Westfall / Darkshore / Loch Modan".into(), note: "Keep quest hubs tightly grouped to reduce travel.".into() },
                GuideMilestone { range: "24–38".into(), zones: "Ashenvale / Hillsbrad / Duskwood / STV I".into(), note: "Run SM Library/Armory & bank gold for your Lv 40 mount.".into() },
                GuideMilestone { range: "38–48".into(), zones: "STV II / Badlands / Tanaris / Feralas".into(), note: "Grab Blasted Lands AH turn-ins at Lv 45+ for easy bonus XP.".into() },
                GuideMilestone { range: "48–56".into(), zones: "Un'Goro / Searing Gorge / Felwood / WPL".into(), note: "Focus green/yellow chains and pre-raid BRD attunements.".into() },
                GuideMilestone { range: "56–60".into(), zones: "EPL / Winterspring / LBRS / Stratholme".into(), note: "Finish Onyxia & Molten Core attunements while hitting 60.".into() },
            ],
        },
        _ => GuidesConfig {
            flavor: fl,
            version: 1,
            headline: "Class Builds & Rotations".into(),
            tagline: "Opinionated specs, openers, core rotations, and train-vs-skip lists for WoW Forever. For step-by-step questing, follow our in-game path inside LiteForge Companion Guide.".into(),
            in_game_callout: "Class guides cover build & rotation only — install LiteForge Companion Guide in LiteForge Desktop for live auto-advancing quest steps (Riverglades at 40, Blasted Lands AH turn-ins at 45, Mount Hyjal at 57).".into(),
            milestones_title: "In-Game Path Highlights (WoW Forever)".into(),
            route_milestones: vec![
                GuideMilestone { range: "1–12".into(), zones: "Starting Zones".into(), note: "Fast class quests & weapon upgrades first.".into() },
                GuideMilestone { range: "12–22".into(), zones: "Barrens / Westfall / Darkshore".into(), note: "Keep quest log lean under the 40-quest cap.".into() },
                GuideMilestone { range: "22–34".into(), zones: "Ashenvale / Stonetalon / Duskwood / Wetlands".into(), note: "Unlock travel forms & Dalaran prep.".into() },
                GuideMilestone { range: "34–39".into(), zones: "Desolace / Shen'dralas / STV I / Dustwallow".into(), note: "Bank mount gold & grab the Riverglades breadcrumb.".into() },
                GuideMilestone { range: "40–45".into(), zones: "Riverglades (Straight at 40!) / Krol'dok / STV II / Tanaris I".into(), note: "Enter Riverglades immediately at 40 — top XP/hr & gold hub in WoW Forever.".into() },
                GuideMilestone { range: "45–56".into(), zones: "Blasted Lands AH Turn-Ins / Tanaris II / Un'Goro / Azshara / Felwood".into(), note: "Buy all 5 Blasted Lands turn-in bundles on the AH for instant free XP!".into() },
                GuideMilestone { range: "57–60".into(), zones: "Mount Hyjal".into(), note: "Enter Mount Hyjal as early as 57 for peak XP/hr & upgrades.".into() },
            ],
        },
    }
}

pub async fn load_guides_config(client: &Client, flavor: &str) -> GuidesConfig {
    let fl = normalize_config_flavor(flavor);
    if let Ok(Some((ver, raw))) =
        crate::db::game_config_repo::get_config_json(client, &fl, "guides_ui").await
    {
        if let Ok(mut parsed) = serde_json::from_str::<GuidesConfig>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_guides_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(
            client, &fl, "guides_ui", &payload, 0,
        )
        .await;
    }
    def
}

pub async fn get_guides_config(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let cfg = match pg::get_client().await {
        Some(client) => load_guides_config(&client, flavor).await,
        None => default_guides_config(flavor),
    };
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=300")],
        Json(serde_json::to_value(cfg).unwrap()),
    )
        .into_response()
}

// ============================================================================
// Dynamic Talent Trees & Legacy Perks Config (`config_key = "talents"`)
// Allows patching talent point caps, build strings, and node overrides in DB
// without shipping a frontend rebuild.
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TalentsConfigPayload {
    pub flavor: String,
    pub version: i64,
    pub client_build: String,
    pub max_level: i64,
    pub max_talent_points: i64,
    pub first_talent_level: i64,
    pub has_legacy_trees: bool,
    pub max_legacy_points: i64,
    pub node_overrides: serde_json::Value,
}

fn default_talents_config(flavor: &str) -> TalentsConfigPayload {
    let is_forever = flavor == "forever";
    TalentsConfigPayload {
        flavor: flavor.to_string(),
        version: 1,
        client_build: if is_forever {
            "1.60.1.71427".into()
        } else {
            String::new()
        },
        max_level: match flavor {
            "classic" => 90,
            "classic_anniversary" => 70,
            "retail" => 80,
            _ => 60,
        },
        max_talent_points: match flavor {
            "classic_anniversary" => 61,
            _ => 51,
        },
        first_talent_level: 10,
        has_legacy_trees: is_forever,
        max_legacy_points: if is_forever { 16 } else { 0 },
        node_overrides: serde_json::json!({}),
    }
}

pub async fn load_talents_config(client: &Client, flavor: &str) -> TalentsConfigPayload {
    let fl = crate::game_scope::normalize_flavor(flavor).to_string();
    if let Ok(Some((ver, raw))) =
        crate::db::game_config_repo::get_config_json(client, &fl, "talents").await
    {
        if let Ok(mut parsed) = serde_json::from_str::<TalentsConfigPayload>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_talents_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(
            client, &fl, "talents", &payload, 0,
        )
        .await;
    }
    def
}

pub async fn get_talents_config(
    State(_state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let fl = crate::game_scope::normalize_flavor(flavor).to_string();
    let cfg = match pg::get_client().await {
        Some(client) => load_talents_config(&client, flavor).await,
        None => default_talents_config(&fl),
    };
    (
        StatusCode::OK,
        [(
            header::CACHE_CONTROL,
            "public, max-age=300, stale-while-revalidate=600",
        )],
        Json(serde_json::to_value(cfg).unwrap()),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_and_guides_configs_are_strictly_flavor_scoped() {
        let fc = default_codex_config("forever");
        let cc = default_codex_config("classic");
        let rc = default_codex_config("retail");
        assert!(fc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(!cc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(!rc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(rc.level_cap > cc.level_cap);

        let fg = default_guides_config("forever");
        let cg = default_guides_config("classic");
        let rg = default_guides_config("retail");
        assert!(fg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!cg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!rg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!fg.in_game_callout.to_ascii_lowercase().contains("molten core"));
        assert!(cg.route_milestones.iter().any(|m| m.note.contains("Molten Core")));

        let fr = default_raid_planner_config("forever");
        assert_eq!(fr.classes.len(), 9);
        assert!(
            fr.boss_overlays.is_empty(),
            "boss overlays must be inferred from indexed data, never hardcoded"
        );

        let ft = default_talents_config("forever");
        assert!(ft.has_legacy_trees);
        assert_eq!(ft.max_legacy_points, 16);
        let rt = default_talents_config("retail");
        assert!(!rt.has_legacy_trees);
    }
}
