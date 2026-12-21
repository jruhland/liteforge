use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::AppState;

// ============================================================================
// Persistent Backend-Driven Game Configuration (`game_config` SQLite table)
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

pub fn init_game_config_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS game_config (
            flavor       TEXT NOT NULL,
            config_key   TEXT NOT NULL,
            version      INTEGER NOT NULL DEFAULT 1,
            payload_json TEXT NOT NULL,
            updated_at   INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (flavor, config_key)
        );",
    )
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

    let boss_overlays = if flavor == "forever" {
        vec![
            BossOverlayConfig {
                instance_name: "Onyxia's Lair".into(),
                boss_name: "Onyxia".into(),
                tank: "Phase 1: face North wall; Phase 3: Fear Ward or Stance Dance on Fear.".into(),
                healer: "Keep MT topped through Flame Breath; spot-heal whelp tanks.".into(),
                dps: "Throttle threat in P1/P3; AoE whelps cleanly in P2.".into(),
                recommended_tanks: 2,
                recommended_healers: 4,
                swap_hint: "Have 1 Warrior or Druid ready to dual-spec OT for whelps / Phase 3 adds.".into(),
            },
            BossOverlayConfig {
                instance_name: "Barrow Deeps".into(),
                boss_name: "Barrow Deeps Encounter".into(),
                tank: "Coordinate add pickups and facing away from the raid.".into(),
                healer: "Balance tank healing with periodic raid-wide magic/poison dispels.".into(),
                dps: "Prioritize interrupts and swap cleanly to spawned adds.".into(),
                recommended_tanks: 2,
                recommended_healers: 4,
                swap_hint: "Keep a flexible DPS/OT dual-spec ready for multi-target pulls.".into(),
            },
            BossOverlayConfig {
                instance_name: "Hyjal Summit".into(),
                boss_name: "Hyjal Summit Encounter".into(),
                tank: "Hold wave spawns cleanly and coordinate boss taunts.".into(),
                healer: "Assign tank healers and conserve mana between waves.".into(),
                dps: "Burst priority targets and cleave trash waves efficiently.".into(),
                recommended_tanks: 3,
                recommended_healers: 6,
                swap_hint: "Have extra Warriors/Druids/Paladins ready to dual-spec for wave tanking or healing.".into(),
            },
        ]
    } else {
        vec![
            BossOverlayConfig {
                instance_name: "Onyxia's Lair".into(),
                boss_name: "Onyxia".into(),
                tank: "Phase 1: face North wall; Phase 3: Fear Ward or Stance Dance on Fear.".into(),
                healer: "Keep MT topped through Flame Breath; spot-heal whelp tanks.".into(),
                dps: "Throttle threat in P1/P3; AoE whelps cleanly in P2.".into(),
                recommended_tanks: 2,
                recommended_healers: 4,
                swap_hint: "Have 1 Warrior or Druid ready to dual-spec OT for whelps / Phase 3 adds.".into(),
            },
            BossOverlayConfig {
                instance_name: "Zul'Gurub".into(),
                boss_name: "Hakkar the Soulflayer".into(),
                tank: "Clean tank swaps on Mind Control.".into(),
                healer: "Heavy raid healing during Blood Siphon.".into(),
                dps: "Catch Corrupted Blood poison just before Siphon to deny heal.".into(),
                recommended_tanks: 2,
                recommended_healers: 4,
                swap_hint: "Swap extra healers into DPS if your raid survives Siphon easily.".into(),
            },
            BossOverlayConfig {
                instance_name: "Blackwing Lair".into(),
                boss_name: "Vaelastrasz the Corrupt".into(),
                tank: "High-TPS tanking; swap before Burning Adrenaline kills MT.".into(),
                healer: "Pre-heal tanks and raid-wide Fire Nova ticks.".into(),
                dps: "Wait 2–3s for threat then push; run out with Burning Adrenaline.".into(),
                recommended_tanks: 3,
                recommended_healers: 5,
                swap_hint: "Bring a third tank via Dual Spec so Burning Adrenaline swaps stay seamless.".into(),
            },
            BossOverlayConfig {
                instance_name: "Naxxramas".into(),
                boss_name: "Patchwerk".into(),
                tank: "MT + 2–3 Hateful Strike soakers kept topped above 75% HP.".into(),
                healer: "Spam big heals nonstop on Hateful Strike tanks.".into(),
                dps: "Pure DPS race — bring full consumables.".into(),
                recommended_tanks: 4,
                recommended_healers: 8,
                swap_hint: "Swap Fury/Arms Warriors & Feral Cats to Tank Dual Spec for Hateful Strike soaking.".into(),
            },
            BossOverlayConfig {
                instance_name: "Naxxramas".into(),
                boss_name: "Kel'Thuzad".into(),
                tank: "Separate adds in P1; interrupt Frostbolt in P2.".into(),
                healer: "Spread 10+ yards to prevent Frost Blast chains.".into(),
                dps: "Dedicated kick rotation on Frostbolt; dodge Void Zones.".into(),
                recommended_tanks: 3,
                recommended_healers: 8,
                swap_hint: "Ensure at least 4 reliable interrupts (Warriors/Rogues/Shamans/Mages) stay active.".into(),
            },
        ]
    };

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

pub fn load_raid_planner_config(conn: &Connection, flavor: &str) -> RaidPlannerConfigPayload {
    let _ = init_game_config_table(conn);
    let fl = flavor.trim().to_ascii_lowercase();
    let stored = crate::db::game_config_repo::get_config_json(conn, &fl, "raid_planner")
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
            conn,
            &fl,
            "raid_planner",
            &json,
            now,
        );
    }
    def
}

#[derive(Debug, Deserialize)]
pub struct GameConfigQuery {
    pub flavor: Option<String>,
}

pub async fn get_raid_planner_config(
    State(state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q
        .flavor
        .as_deref()
        .unwrap_or("forever")
        .trim()
        .to_ascii_lowercase();
    let cfg = {
        let db = state.db.lock().expect("db mutex poisoned");
        load_raid_planner_config(&db, &flavor)
    };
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

pub fn load_codex_config(conn: &Connection, flavor: &str) -> CodexUiConfig {
    let fl = normalize_config_flavor(flavor);
    let _ = init_game_config_table(conn);
    if let Ok(Some((ver, raw))) = crate::db::game_config_repo::get_config_json(conn, &fl, "codex_ui") {
        if let Ok(mut parsed) = serde_json::from_str::<CodexUiConfig>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_codex_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(conn, &fl, "codex_ui", &payload, 0);
    }
    def
}

pub async fn get_codex_config(
    State(state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let cfg = {
        let db = state.db.lock().expect("db mutex poisoned");
        load_codex_config(&db, flavor)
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

pub fn load_guides_config(conn: &Connection, flavor: &str) -> GuidesConfig {
    let fl = normalize_config_flavor(flavor);
    let _ = init_game_config_table(conn);
    if let Ok(Some((ver, raw))) = crate::db::game_config_repo::get_config_json(conn, &fl, "guides_ui") {
        if let Ok(mut parsed) = serde_json::from_str::<GuidesConfig>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_guides_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(conn, &fl, "guides_ui", &payload, 0);
    }
    def
}

pub async fn get_guides_config(
    State(state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let cfg = {
        let db = state.db.lock().expect("db mutex poisoned");
        load_guides_config(&db, flavor)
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

pub fn load_talents_config(conn: &Connection, flavor: &str) -> TalentsConfigPayload {
    let _ = init_game_config_table(conn);
    let fl = crate::game_scope::normalize_flavor(flavor).to_string();
    if let Ok(Some((ver, raw))) = crate::db::game_config_repo::get_config_json(conn, &fl, "talents")
    {
        if let Ok(mut parsed) = serde_json::from_str::<TalentsConfigPayload>(&raw) {
            parsed.flavor = fl;
            parsed.version = ver;
            return parsed;
        }
    }
    let def = default_talents_config(&fl);
    if let Ok(payload) = serde_json::to_string(&def) {
        let _ = crate::db::game_config_repo::seed_config_if_missing(conn, &fl, "talents", &payload, 0);
    }
    def
}

pub async fn get_talents_config(
    State(state): State<Arc<AppState>>,
    Query(q): Query<GameConfigQuery>,
) -> Response {
    let flavor = q.flavor.as_deref().unwrap_or("forever");
    let cfg = {
        let db = state.db.lock().expect("db mutex poisoned");
        load_talents_config(&db, flavor)
    };
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "public, max-age=300, stale-while-revalidate=600")],
        Json(serde_json::to_value(cfg).unwrap()),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    #[test]
    fn loads_and_persists_flavor_scoped_game_config_with_db_override() {
        let conn = Connection::open_in_memory().unwrap();
        let initial = load_raid_planner_config(&conn, "forever");
        assert_eq!(initial.flavor, "forever");
        assert_eq!(initial.version, 1);
        assert_eq!(initial.classes.len(), 9);
        assert!(!initial.boss_overlays.is_empty());

        // Dynamic DB override takes effect immediately with zero code changes
        let mut custom = initial.clone();
        custom.boss_overlays[0].recommended_tanks = 5;
        let json = serde_json::to_string(&custom).unwrap();
        conn.execute(
            "UPDATE game_config SET version = 2, payload_json = ?1 WHERE flavor = 'forever' AND config_key = 'raid_planner'",
            params![json],
        )
        .unwrap();

        let reloaded = load_raid_planner_config(&conn, "forever");
        assert_eq!(reloaded.version, 2);
        assert_eq!(reloaded.boss_overlays[0].recommended_tanks, 5);
    }

    #[test]
    fn codex_and_guides_configs_are_strictly_flavor_scoped() {
        let conn = Connection::open_in_memory().unwrap();

        let fc = load_codex_config(&conn, "forever");
        let cc = load_codex_config(&conn, "classic");
        let rc = load_codex_config(&conn, "retail");
        assert!(fc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(!cc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(!rc.quick_searches.iter().any(|s| s.label == "Riverglades"));
        assert!(rc.level_cap > cc.level_cap);

        let fg = load_guides_config(&conn, "forever");
        let cg = load_guides_config(&conn, "classic");
        let rg = load_guides_config(&conn, "retail");
        assert!(fg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!cg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!rg.route_milestones.iter().any(|m| m.zones.contains("Riverglades")));
        assert!(!fg.in_game_callout.to_ascii_lowercase().contains("molten core"));
        assert!(cg.route_milestones.iter().any(|m| m.note.contains("Molten Core")));

        let fr = default_raid_planner_config("forever");
        let names: Vec<String> = fr
            .boss_overlays
            .iter()
            .map(|b| b.instance_name.to_ascii_lowercase())
            .collect();
        assert!(names.iter().any(|n| n.contains("onyxia")));
        assert!(names.iter().any(|n| n.contains("barrow deeps")));
        assert!(names.iter().any(|n| n.contains("hyjal summit")));
        assert!(!names.iter().any(|n| n.contains("zul'gurub")));
        assert!(!names.iter().any(|n| n.contains("molten core")));
        assert!(!names.iter().any(|n| n.contains("blackwing lair")));
        assert!(!names.iter().any(|n| n.contains("naxxramas")));
    }
}
