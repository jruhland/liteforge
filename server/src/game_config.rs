use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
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

    let boss_overlays = vec![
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
    ];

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
    let stored: Option<(i64, String)> = conn
        .query_row(
            "SELECT version, payload_json FROM game_config WHERE flavor = ?1 AND config_key = 'raid_planner'",
            params![fl],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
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
        let _ = conn.execute(
            "INSERT OR IGNORE INTO game_config (flavor, config_key, version, payload_json, updated_at)
             VALUES (?1, 'raid_planner', 1, ?2, ?3)",
            params![fl, json, now],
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
