use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::BufRead;

// ============================================================================
// Wire / Storage Schemas for LiteForge Combat Logs
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AbilityBreakdownRow {
    pub spell_id: u32,
    pub name: String,
    pub total: u64,
    pub overheal: u64,
    pub hits: u32,
    pub crits: u32,
    pub glancing: u32,
    pub crushing: u32,
    pub misses: u32,
    pub dodges: u32,
    pub parries: u32,
    pub max_hit: u64,
    #[serde(default)]
    pub is_pet: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuraUptimeRow {
    pub spell_id: u32,
    pub name: String,
    pub uptime_pct: f64,
    pub applications: u32,
    pub is_consumable: bool,
    pub is_world_buff: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeathRecapEvent {
    pub offset_ms: i64,
    pub kind: String, // "dmg" | "heal"
    pub source_name: String,
    pub ability_name: String,
    pub spell_id: u32,
    pub amount: u64,
    pub overkill: u64,
    pub crit: bool,
    pub crushing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDeathRecord {
    pub player_name: String,
    pub player_class: String,
    pub offset_ms: i64,
    pub killing_source: String,
    pub killing_ability: String,
    pub killing_amount: u64,
    pub events: Vec<DeathRecapEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterruptDispelRecord {
    pub offset_ms: i64,
    pub kind: String, // "interrupt" | "dispel"
    pub actor_name: String,
    pub actor_class: String,
    pub target_name: String,
    pub extra_spell_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidCoachTip {
    pub severity: String, // "high" | "medium" | "good"
    pub category: String, // "Survival" | "Consumables" | "Throughput" | "Mechanics" | "Mitigation"
    pub target_player: Option<String>,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub market_query: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CombatantGearItem {
    pub slot: u8,
    pub item_id: u32,
    pub item_level: u32,
    #[serde(default)]
    pub enchant_id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub quality: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CombatantStats {
    pub strength: u32,
    pub agility: u32,
    pub stamina: u32,
    pub intellect: u32,
    pub spirit: u32,
    pub armor: u32,
    pub avg_item_level: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FightPlayerStats {
    pub guid: String,
    pub name: String,
    pub realm: String,
    #[serde(default)]
    pub faction: String,
    pub class_name: String,
    pub spec_name: String,
    pub role: String, // "tank" | "healer" | "dps"
    #[serde(default)]
    pub avg_item_level: u32,
    pub damage_done: u64,
    pub dps: f64,
    pub damage_pct: f64,
    pub healing_done: u64,
    pub raw_healing: u64,
    pub overheal_pct: f64,
    pub hps: f64,
    pub damage_taken: u64,
    pub deaths: u32,
    pub casts: u32,
    pub cpm: f64,
    pub active_time_ms: u64,
    pub active_pct: f64,
    pub interrupts: u32,
    pub dispels: u32,
    pub parse_pct: Option<f64>,
    pub consumables: Vec<String>,
    pub world_buffs: Vec<String>,
    pub damage_abilities: Vec<AbilityBreakdownRow>,
    pub healing_abilities: Vec<AbilityBreakdownRow>,
    pub damage_taken_abilities: Vec<AbilityBreakdownRow>,
    #[serde(default)]
    pub cast_abilities: Vec<AbilityBreakdownRow>,
    pub buffs: Vec<AuraUptimeRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gear: Vec<CombatantGearItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<CombatantStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FightSummaryCard {
    pub fight_id: u32,
    pub encounter_id: u32,
    pub name: String,
    #[serde(default)]
    pub zone_name: String,
    #[serde(default)]
    pub instance_id: u32,
    pub is_boss: bool,
    pub kill: bool,
    pub start_offset_ms: i64,
    pub duration_ms: u64,
    pub raid_size: u32,
    pub raid_dps: f64,
    pub raid_hps: f64,
    pub total_damage: u64,
    pub total_healing: u64,
    pub deaths_count: u32,
    #[serde(default)]
    pub raw_start_line: u64,
    #[serde(default)]
    pub raw_end_line: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudRawLogEvent {
    pub line_no: u64,
    pub timestamp: String,
    pub subevent: String,
    pub source_name: String,
    pub dest_name: String,
    pub spell_id: u32,
    pub spell_name: String,
    pub amount: Option<u64>,
    pub detail: String,
    pub raw_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawEventsPage {
    pub has_raw_log: bool,
    pub total_matched: usize,
    pub offset: usize,
    pub limit: usize,
    pub events: Vec<CloudRawLogEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayBounds {
    pub ui_map_id: u32,
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayActorSample {
    pub actor_name: String,
    pub class_name: String,
    pub role: String,
    pub is_boss: bool,
    pub x: f32,
    pub y: f32,
    pub hp_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFrame {
    pub offset_ms: u64,
    pub samples: Vec<ReplayActorSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FightDetailPayload {
    pub summary: FightSummaryCard,
    pub bucket_sec: u32,
    pub timeline_dps: Vec<u32>,
    pub timeline_hps: Vec<u32>,
    pub players: Vec<FightPlayerStats>,
    pub deaths: Vec<PlayerDeathRecord>,
    pub mechanics: Vec<InterruptDispelRecord>,
    pub coach_tips: Vec<RaidCoachTip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_bounds: Option<ReplayBounds>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replay_frames: Vec<ReplayFrame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedCombatReport {
    pub title: String,
    pub flavor: String,
    pub realm: String,
    pub region: String,
    pub zone_name: String,
    pub started_at_unix: i64,
    pub duration_ms: u64,
    pub boss_kills: u32,
    pub wipes: u32,
    pub participants: Vec<ReportParticipantSummary>,
    pub fights: Vec<FightDetailPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportParticipantSummary {
    pub name: String,
    #[serde(default)]
    pub realm: String,
    #[serde(default)]
    pub faction: String,
    pub class_name: String,
    pub spec_name: String,
    pub role: String,
    #[serde(default)]
    pub avg_item_level: u32,
    pub total_damage: u64,
    pub total_healing: u64,
    pub deaths: u32,
}

// ============================================================================
// Boss, Class, Spec, Consumable & World Buff Knowledge Base
// ============================================================================

fn known_boss_info(npc_id: u32, name: &str) -> Option<(u32, &'static str)> {
    // Returns (synthetic_or_official_encounter_id, inferred_zone_name)
    match npc_id {
        // Classic Raids
        11502 => Some((672, "Molten Core")),         // Ragnaros
        12056 => Some((668, "Molten Core")),         // Baron Geddon
        11982 => Some((664, "Molten Core")),         // Magmadar
        10184 => Some((1084, "Onyxia's Lair")),      // Onyxia
        11583 => Some((617, "Blackwing Lair")),      // Nefarian
        13020 => Some((611, "Blackwing Lair")),      // Vaelastrasz
        12435 => Some((610, "Blackwing Lair")),      // Razorgore
        14834 => Some((793, "Zul'Gurub")),           // Hakkar
        15339 => Some((723, "Ruins of Ahn'Qiraj")),  // Ossirian
        15727 => Some((717, "Temple of Ahn'Qiraj")), // C'Thun
        15990 => Some((1114, "Naxxramas")),          // Kel'Thuzad
        16011 => Some((1115, "Naxxramas")),          // Loatheb
        16028 => Some((1118, "Naxxramas")),          // Patchwerk
        // Classic Endgame Dungeons
        10440 => Some((456, "Stratholme")),          // Baron Rivendare
        10813 => Some((448, "Stratholme")),          // Balnazzar
        1853 => Some((450, "Scholomance")),          // Darkmaster Gandling
        9019 => Some((228, "Blackrock Depths")),     // Emperor Dagran Thaurissan
        10363 => Some((284, "Blackrock Spire")),     // General Drakkisath
        11501 => Some((368, "Dire Maul")),           // King Gordok
        // WoW Forever Dungeons & Raids (Barrow Deeps, Hyjal Summit, Blackmaw, Alcaz, Dalaran, Krol'dok, Drowned City, Shaper's)
        250657 => Some((90001, "Ruins of Lordaeron")),
        _ => {
            let low = name.to_ascii_lowercase();
            if low.contains("archimonde")
                || low.contains("kaz'rogal")
                || low.contains("azgalor")
                || low.contains("anetheron")
                || low.contains("rage winterchill")
            {
                Some((91000 + (npc_id % 900), "Hyjal Summit"))
            } else if low.contains("barrow")
                || low.contains("corrupted ancient")
                || low.contains("shade of")
            {
                Some((92000 + (npc_id % 900), "The Barrow Deeps"))
            } else if low.contains("mugg") {
                Some((93001, "Krol'dok Stronghold"))
            } else if low.contains("atrexis") || low.contains("grave knight") {
                Some((93002, "City of Dalaran"))
            } else if low.contains("questioner") {
                Some((93003, "Alcaz Prison"))
            } else {
                None
            }
        }
    }
}

fn classify_aura(name: &str) -> (bool, bool) {
    let low = name.to_ascii_lowercase();
    let is_wb = low.contains("rallying cry of the dragonslayer")
        || low.contains("warchief's blessing")
        || low.contains("songflower serenade")
        || low.contains("spirit of zandalar")
        || low.contains("fengus' ferocious")
        || low.contains("mol'dar's moxie")
        || low.contains("slip'kik's savvy")
        || low.contains("sayge's dark fortune")
        || low.contains("boon of blackfathom");

    let is_cons = !is_wb
        && (low.contains("flask of ")
            || low.contains("elixir of ")
            || low.contains("greater arcane elixir")
            || low.contains("arcane elixir")
            || low.contains("juju ")
            || low.contains("firewater")
            || low.contains("protection potion")
            || low.contains("mighty rage")
            || low.contains("great rage")
            || low.contains("free action")
            || low.contains("living action")
            || low.contains("invulnerability")
            || low.contains("mageblood")
            || low.contains("well fed")
            || low.contains("increased stamina")
            || low.contains("blessed sunfruit")
            || low.contains("smoked desert")
            || low.contains("tuber surprise")
            || low.contains("nightfin")
            || low.contains("cerebral cortex")
            || low.contains("gizzard gum")
            || low.contains("roids")
            || low.contains("lung juice")
            || low.contains("wizard oil")
            || low.contains("mana oil")
            || low.contains("sharpening stone")
            || low.contains("weightstone"));
    (is_cons, is_wb)
}

fn is_instant_consumable_cast(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.contains("healing potion")
        || low.contains("restore mana")
        || low.contains("mana potion")
        || low.contains("rejuvenation potion")
        || low.contains("dark rune")
        || low.contains("demonic rune")
        || low.contains("healthstone")
        || low.contains("goblin sapper")
        || low.contains("dense dynamite")
        || low.contains("thorium grenade")
        || low.contains("thistle tea")
        || low.contains("whipper root")
}

fn infer_class_and_spec_from_spell(spell_name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    // Returns (Class, Spec, Role)
    match spell_name {
        // Warrior
        "Mortal Strike" | "Sweeping Strikes" => Some(("Warrior", "Arms", "dps")),
        "Bloodthirst" | "Death Wish" => Some(("Warrior", "Fury", "dps")),
        "Shield Slam" | "Concussion Blow" | "Last Stand" => Some(("Warrior", "Protection", "tank")),
        "Revenge" | "Sunder Armor" | "Shield Block" | "Heroic Strike" | "Whirlwind" | "Execute" => {
            Some(("Warrior", "Warrior", "dps"))
        }
        // Paladin
        "Holy Shield" | "Avenger's Shield" => Some(("Paladin", "Protection", "tank")),
        "Holy Shock" | "Divine Favor" | "Flash of Light" | "Holy Light" => {
            Some(("Paladin", "Holy", "healer"))
        }
        "Seal of Command" | "Crusader Strike" | "Repentance" | "Vengeance" => {
            Some(("Paladin", "Retribution", "dps"))
        }
        "Judgement" | "Consecration" | "Exorcism" => Some(("Paladin", "Retribution", "dps")),
        // Hunter
        "Bestial Wrath" | "Intimidation" => Some(("Hunter", "Beast Mastery", "dps")),
        "Aimed Shot" | "Trueshot Aura" => Some(("Hunter", "Marksmanship", "dps")),
        "Wyvern Sting" | "Counterattack" => Some(("Hunter", "Survival", "dps")),
        "Auto Shot" | "Multi-Shot" | "Arcane Shot" | "Serpent Sting" => {
            Some(("Hunter", "Marksmanship", "dps"))
        }
        // Rogue
        "Blade Flurry" | "Adrenaline Rush" => Some(("Rogue", "Combat", "dps")),
        "Mutilate" | "Cold Blood" | "Seal Fate" => Some(("Rogue", "Assassination", "dps")),
        "Hemorrhage" | "Preparation" => Some(("Rogue", "Subtlety", "dps")),
        "Sinister Strike" | "Backstab" | "Eviscerate" | "Slice and Dice" => {
            Some(("Rogue", "Combat", "dps"))
        }
        // Priest
        "Mind Flay" | "Vampiric Embrace" | "Shadowform" => Some(("Priest", "Shadow", "dps")),
        "Power Infusion" => Some(("Priest", "Discipline", "healer")),
        "Prayer of Healing" | "Flash Heal" | "Greater Heal" | "Heal" | "Renew" | "Power Word: Shield" => {
            Some(("Priest", "Holy", "healer"))
        }
        "Mind Blast" | "Shadow Word: Pain" | "Smite" => Some(("Priest", "Shadow", "dps")),
        // Shaman
        "Stormstrike" | "Flurry" => Some(("Shaman", "Enhancement", "dps")),
        "Mana Tide Totem" | "Nature's Swiftness" | "Chain Heal" | "Lesser Healing Wave" | "Healing Wave" => {
            Some(("Shaman", "Restoration", "healer"))
        }
        "Elemental Mastery" | "Chain Lightning" | "Lightning Bolt" | "Earth Shock" | "Flame Shock" => {
            Some(("Shaman", "Elemental", "dps"))
        }
        // Mage
        "Ice Barrier" | "Winter's Chill" | "Ice Block" | "Frostbolt" => {
            Some(("Mage", "Frost", "dps"))
        }
        "Combustion" | "Pyroblast" | "Fireball" | "Scorch" => Some(("Mage", "Fire", "dps")),
        "Arcane Power" | "Arcane Missiles" | "Arcane Blast" => Some(("Mage", "Arcane", "dps")),
        // Warlock
        "Siphon Life" | "Dark Pact" | "Unstable Affliction" => {
            Some(("Warlock", "Affliction", "dps"))
        }
        "Soul Link" | "Demonic Sacrifice" => Some(("Warlock", "Demonology", "dps")),
        "Conflagrate" | "Shadowburn" | "Ruin" => Some(("Warlock", "Destruction", "dps")),
        "Shadow Bolt" | "Corruption" | "Immolate" | "Curse of Shadow" | "Curse of the Elements" => {
            Some(("Warlock", "Affliction", "dps"))
        }
        // Druid
        "Maul" | "Swipe" | "Growl" => Some(("Druid", "Feral (Tank)", "tank")),
        "Shred" | "Ferocious Bite" | "Claw" | "Rake" | "Leader of the Pack" => {
            Some(("Druid", "Feral", "dps"))
        }
        "Moonkin Form" | "Starfire" | "Moonfire" | "Wrath" => Some(("Druid", "Balance", "dps")),
        "Swiftmend" | "Innervate" | "Rejuvenation" | "Regrowth" | "Healing Touch" => {
            Some(("Druid", "Restoration", "healer"))
        }
        // Death Knight / Monk / DH / Evoker (MoP / Retail support)
        "Obliterate" | "Frost Strike" | "Howling Blast" => Some(("Death Knight", "Frost", "dps")),
        "Scourge Strike" | "Festering Strike" => Some(("Death Knight", "Unholy", "dps")),
        "Death Strike" | "Heart Strike" => Some(("Death Knight", "Blood", "tank")),
        "Rising Sun Kick" | "Fists of Fury" => Some(("Monk", "Windwalker", "dps")),
        "Keg Smash" => Some(("Monk", "Brewmaster", "tank")),
        "Enveloping Mist" | "Renewing Mist" => Some(("Monk", "Mistweaver", "healer")),
        "Chaos Strike" | "Blade Dance" => Some(("Demon Hunter", "Havoc", "dps")),
        "Disintegrate" | "Pyre" => Some(("Evoker", "Devastation", "dps")),
        _ => None,
    }
}

// ============================================================================
// Internal Mutable Accumulators During Streaming Parse
// ============================================================================

#[derive(Default, Clone)]
struct AbilityAcc {
    spell_id: u32,
    name: String,
    total: u64,
    overheal: u64,
    hits: u32,
    crits: u32,
    glancing: u32,
    crushing: u32,
    misses: u32,
    dodges: u32,
    parries: u32,
    max_hit: u64,
    is_pet: bool,
}

#[derive(Default, Clone)]
struct AuraAcc {
    spell_id: u32,
    name: String,
    active_since_ms: Option<i64>,
    accumulated_ms: u64,
    applications: u32,
    is_consumable: bool,
    is_world_buff: bool,
}

#[derive(Default)]
struct PlayerFightAcc {
    name: String,
    realm: String,
    damage_done: u64,
    healing_done: u64,
    raw_healing: u64,
    damage_taken: u64,
    deaths: u32,
    casts: u32,
    interrupts: u32,
    dispels: u32,
    active_seconds: HashSet<i64>,
    instant_consumables: HashSet<String>,
    dmg_abilities: HashMap<(u32, bool), AbilityAcc>,
    heal_abilities: HashMap<u32, AbilityAcc>,
    taken_abilities: HashMap<u32, AbilityAcc>,
    cast_abilities: HashMap<u32, AbilityAcc>,
    auras: HashMap<u32, AuraAcc>,
    recent_events: VecDeque<DeathRecapEvent>,
    tank_threat_spells: u32,
    gear: Vec<CombatantGearItem>,
    stats: Option<CombatantStats>,
    faction: String,
}

struct ActiveSegment {
    encounter_id: u32,
    explicit_encounter: bool,
    boss_name: String,
    zone_name: String,
    instance_id: u32,
    kill: bool,
    start_ms: i64,
    last_combat_ms: i64,
    start_line: u64,
    end_line: u64,
    players: HashMap<String, PlayerFightAcc>,
    npc_damage_taken: HashMap<String, (u32, String, u64)>, // guid -> (npc_id, name, dmg_taken)
    dead_npc_guids: HashSet<String>,
    deaths: Vec<PlayerDeathRecord>,
    mechanics: Vec<InterruptDispelRecord>,
    timeline_dmg_2s: HashMap<u32, u64>,
    timeline_heal_2s: HashMap<u32, u64>,
    replay_ui_map_id: u32,
    replay_buckets_2s: std::collections::BTreeMap<u32, HashMap<String, ReplayActorSample>>,
}

impl ActiveSegment {
    fn new(
        start_ms: i64,
        encounter_id: u32,
        boss_name: String,
        zone_name: String,
        instance_id: u32,
        explicit: bool,
        line_no: u64,
    ) -> Self {
        Self {
            encounter_id,
            explicit_encounter: explicit,
            boss_name,
            zone_name,
            instance_id,
            kill: false,
            start_ms,
            last_combat_ms: start_ms,
            start_line: line_no,
            end_line: line_no,
            players: HashMap::new(),
            npc_damage_taken: HashMap::new(),
            dead_npc_guids: HashSet::new(),
            deaths: Vec::new(),
            mechanics: Vec::new(),
            timeline_dmg_2s: HashMap::new(),
            timeline_heal_2s: HashMap::new(),
            replay_ui_map_id: 0,
            replay_buckets_2s: std::collections::BTreeMap::new(),
        }
    }
}

#[derive(Default, Clone)]
struct GlobalPlayerIdentity {
    name: String,
    realm: String,
    faction: String,
    class_name: String,
    spec_name: String,
    role: String,
    spec_locked: bool,
    gear: Vec<CombatantGearItem>,
    stats: Option<CombatantStats>,
}

// ============================================================================
// Fast Zero-Allocation Helpers for Timestamp & CSV Parsing
// ============================================================================

fn parse_timestamp_ms(ts_part: &str, base_year: i64, prev_ms: Option<i64>) -> Option<i64> {
    // Supports "12/18 20:14:03.452" or "12/18/2026 20:14:03.452" or "12/18/2026 20:14:03.452-8"
    let mut sp = ts_part.trim().split_whitespace();
    let date_s = sp.next()?;
    let time_s = sp.next()?;

    let mut dp = date_s.split('/');
    let month: i64 = dp.next()?.parse().ok()?;
    let day: i64 = dp.next()?.parse().ok()?;
    let year: i64 = dp
        .next()
        .and_then(|y| y.parse::<i64>().ok())
        .map(|y| if y < 100 { 2000 + y } else { y })
        .unwrap_or(base_year);

    // Strip optional timezone suffix like "-8" or "+2" after milliseconds
    let clean_time = if let Some(dot_idx) = time_s.find('.') {
        let after_dot = &time_s[dot_idx + 1..];
        let ms_digits: String = after_dot.chars().take_while(|c| c.is_ascii_digit()).collect();
        format!("{}.{}", &time_s[..dot_idx], ms_digits)
    } else {
        time_s.to_string()
    };

    let mut tp = clean_time.split(':');
    let hour: i64 = tp.next()?.parse().ok()?;
    let min: i64 = tp.next()?.parse().ok()?;
    let sec_ms = tp.next()?;
    let (sec, ms): (i64, i64) = if let Some((s_str, m_str)) = sec_ms.split_once('.') {
        let s = s_str.parse().ok()?;
        let mut m: i64 = m_str.parse().unwrap_or(0);
        if m_str.len() == 2 {
            m *= 10;
        } else if m_str.len() == 1 {
            m *= 100;
        } else if m_str.len() > 3 {
            m /= 10_i64.pow((m_str.len() - 3) as u32);
        }
        (s, m)
    } else {
        (sec_ms.parse().ok()?, 0)
    };

    let days = ymd_to_days_since_epoch(year, month, day);
    let mut epoch_ms = days * 86_400_000 + hour * 3_600_000 + min * 60_000 + sec * 1_000 + ms;

    if let Some(prev) = prev_ms {
        // Handle year rollover if year wasn't present in log line
        if epoch_ms + 180 * 86_400_000 < prev {
            epoch_ms += 365 * 86_400_000;
        }
    }
    Some(epoch_ms)
}

fn ymd_to_days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn split_csv_fields<'a>(s: &'a str) -> Vec<&'a str> {
    let mut out = Vec::with_capacity(32);
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let len = bytes.len();
    while i <= len {
        if i == len {
            out.push("");
            break;
        }
        if bytes[i] == b'"' {
            let start = i + 1;
            i += 1;
            while i < len {
                if bytes[i] == b'"' {
                    if i + 1 < len && bytes[i + 1] == b'"' {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            let end = i;
            out.push(&s[start..end]);
            // Advance past closing quote and comma
            while i < len && bytes[i] != b',' {
                i += 1;
            }
            if i == len {
                break;
            }
            i += 1; // skip ','
        } else {
            let start = i;
            let mut bracket_depth = 0i32;
            while i < len {
                let b = bytes[i];
                if b == b'[' || b == b'(' {
                    bracket_depth += 1;
                } else if (b == b']' || b == b')') && bracket_depth > 0 {
                    bracket_depth -= 1;
                } else if b == b',' && bracket_depth == 0 {
                    break;
                }
                i += 1;
            }
            out.push(s[start..i].trim());
            if i == len {
                break;
            }
            i += 1;
        }
    }
    out
}

fn is_player_guid(guid: &str) -> bool {
    guid.starts_with("Player-") || guid.starts_with("0x0000")
}

fn is_creature_or_pet_guid(guid: &str) -> bool {
    guid.starts_with("Creature-")
        || guid.starts_with("Vehicle-")
        || guid.starts_with("Pet-")
        || guid.starts_with("0xF")
}

fn parse_npc_id(guid: &str) -> u32 {
    if guid.starts_with("Creature-") || guid.starts_with("Vehicle-") {
        let mut parts = guid.split('-');
        // Creature-0-server-instance-zone-npcId-spawnUid
        let _ = parts.next();
        let _ = parts.next();
        let _ = parts.next();
        let _ = parts.next();
        let _ = parts.next();
        if let Some(nid) = parts.next() {
            return nid.parse::<u32>().unwrap_or(0);
        }
    }
    0
}

fn is_forever_ruleset_token(tok: &str) -> Option<&'static str> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "pvp" => Some("PvP"),
        "pve" => Some("PvE"),
        "normal" => Some("Normal"),
        "rp" => Some("RP"),
        "rppvp" => Some("RP-PvP"),
        "hardcore" | "hc" => Some("Hardcore"),
        _ => None,
    }
}

fn is_region_token(tok: &str) -> Option<&'static str> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "us" | "na" => Some("us"),
        "eu" => Some("eu"),
        "kr" => Some("kr"),
        "tw" => Some("tw"),
        _ => None,
    }
}

/// Parses a combat log player name cleanly across WoW Forever and Classic/Retail:
/// - WoW Forever: `"Antonio-Sanctus-PvP-US"` -> `("Antonio Sanctus", "PvP", Some("us"))`
/// - WoW Forever (single name): `"Thrall-PvP-US"` -> `("Thrall", "PvP", Some("us"))`
/// - Classic / Retail: `"Thrall-Faerlina"` -> `("Thrall", "Faerlina", None)`
pub fn split_player_name_realm(raw_name: &str) -> (String, String, Option<String>) {
    let trimmed = raw_name.trim().trim_matches('"');
    if trimmed.is_empty() {
        return (String::new(), String::new(), None);
    }
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() >= 3 {
        // Check trailing `-<Ruleset>-<Region>` (WoW Forever format: First-Last-PvP-US)
        if let (Some(reg), Some(ruleset)) = (
            is_region_token(parts[parts.len() - 1]),
            is_forever_ruleset_token(parts[parts.len() - 2]),
        ) {
            let name_parts = &parts[..parts.len() - 2];
            let full_name = name_parts
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            return (full_name, ruleset.to_string(), Some(reg.to_string()));
        }
        // Check trailing `-<Ruleset>` without region (First-Last-PvP)
        if let Some(ruleset) = is_forever_ruleset_token(parts[parts.len() - 1]) {
            let name_parts = &parts[..parts.len() - 1];
            let full_name = name_parts
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            return (full_name, ruleset.to_string(), None);
        }
    }
    if let Some((n, r)) = trimmed.split_once('-') {
        (n.to_string(), r.to_string(), None)
    } else {
        (trimmed.to_string(), String::new(), None)
    }
}

fn split_name_realm(raw_name: &str) -> (String, String) {
    let (n, r, _) = split_player_name_realm(raw_name);
    (n, r)
}

fn clean_npc_name(raw_name: &str) -> String {
    raw_name.trim().trim_matches('"').to_string()
}

fn is_city_or_open_world_zone(zone: &str) -> bool {
    matches!(
        zone.trim().to_ascii_lowercase().as_str(),
        "" | "orgrimmar"
            | "stormwind city"
            | "ironforge"
            | "undercity"
            | "thunder bluff"
            | "darnassus"
            | "shattrath city"
            | "dalaran"
            | "kalimdor"
            | "eastern kingdoms"
            | "outland"
            | "northrend"
            | "valdrakken"
            | "dornogal"
    )
}

fn class_from_forever_spec_id(spec_id: u32) -> Option<&'static str> {
    // WoW Forever / Classic class-spec IDs observed in COMBATANT_INFO
    match spec_id {
        1480 | 256..=258 => Some("Priest"),
        1481 | 102..=105 => Some("Druid"),
        1482 | 62..=64 => Some("Mage"),
        1483 | 259..=261 => Some("Rogue"),
        1484 | 262..=264 => Some("Shaman"),
        1485 | 253..=255 => Some("Hunter"),
        1486 | 65..=66 | 70 => Some("Paladin"),
        1487 | 265..=267 => Some("Warlock"),
        1491 | 71..=73 => Some("Warrior"),
        250..=252 => Some("Death Knight"),
        268..=270 => Some("Monk"),
        577 | 581 => Some("Demon Hunter"),
        1467 | 1468 | 1473 => Some("Evoker"),
        _ => None,
    }
}

/// Parses `COMBATANT_INFO` equipped items field:
/// `[(itemId,itemLevel,(enchantId,...),(bonusIds...),(gems...)), ...]` (19 slots, 1-indexed)
fn parse_combatant_gear_list(raw: &str) -> Vec<CombatantGearItem> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    if inner.is_empty() {
        return Vec::new();
    }

    let entries = split_csv_fields(inner);
    let mut items = Vec::new();
    for (idx, entry) in entries.iter().enumerate() {
        let slot = (idx + 1) as u8;
        if slot > 19 {
            break;
        }
        let e = entry.trim();
        let e_inner = e
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(e);
        if e_inner.is_empty() {
            continue;
        }
        let parts = split_csv_fields(e_inner);
        let item_id = parse_u32(parts.first());
        if item_id == 0 {
            continue;
        }
        let item_level = parse_u32(parts.get(1));
        let enchant_id = parts
            .get(2)
            .and_then(|ench_raw| {
                let t = ench_raw
                    .trim()
                    .strip_prefix('(')
                    .and_then(|s| s.strip_suffix(')'))
                    .unwrap_or(ench_raw.trim());
                t.split(',').next()?.trim().parse::<u32>().ok()
            })
            .unwrap_or(0);
        items.push(CombatantGearItem {
            slot,
            item_id,
            item_level,
            enchant_id,
            name: String::new(),
            icon: String::new(),
            quality: 0,
        });
    }
    items
}

fn compute_avg_gear_ilvl(gear: &[CombatantGearItem]) -> u32 {
    let mut sum = 0u64;
    let mut cnt = 0u64;
    for g in gear {
        // Exclude cosmetic Shirt (4) and Tabard (19) from average item level
        if g.slot == 4 || g.slot == 19 || g.item_level == 0 {
            continue;
        }
        sum += g.item_level as u64;
        cnt += 1;
    }
    if cnt == 0 {
        0
    } else {
        ((sum as f64 / cnt as f64).round()) as u32
    }
}

fn parse_u64(s: Option<&&str>) -> u64 {
    s.and_then(|v| v.trim().parse::<i64>().ok())
        .map(|n| n.max(0) as u64)
        .unwrap_or(0)
}

fn parse_u32(s: Option<&&str>) -> u32 {
    s.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0)
}

// ============================================================================
// Main Streaming Parser Entry Point
// ============================================================================

pub fn parse_combat_log_reader<R: BufRead>(
    reader: R,
    default_flavor: &str,
    default_realm: &str,
    custom_title: Option<&str>,
) -> Result<ParsedCombatReport, String> {
    let base_year = 2026i64;
    let mut first_ts_ms: Option<i64> = None;
    let mut last_ts_ms: Option<i64> = None;

    let mut detected_zone = String::new();
    let mut detected_realm = default_realm.trim().to_string();
    let mut detected_region = "us".to_string();
    let mut current_instance_id: u32 = 0;
    let mut current_zone_name = String::new();
    let mut instance_canonical_names: HashMap<u32, String> = HashMap::new();
    let mut pet_owners: HashMap<String, String> = HashMap::new(); // pet_guid -> player_guid
    let mut identities: HashMap<String, GlobalPlayerIdentity> = HashMap::new();

    let mut active_seg: Option<ActiveSegment> = None;
    let mut raw_segments: Vec<ActiveSegment> = Vec::new();
    let mut line_no: u64 = 0;

    for line_res in reader.lines() {
        let Ok(line) = line_res else { continue };
        line_no += 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Split timestamp from CSV payload ("  " double space in WoW logs, or first space after time)
        let Some((ts_str, csv_str)) = trimmed.split_once("  ").or_else(|| {
            // Fallback: find second whitespace after M/D HH:MM:SS.mmm
            let first_sp = trimmed.find(' ')?;
            let rest = &trimmed[first_sp + 1..];
            let second_sp = rest.find(' ')?;
            let cut = first_sp + 1 + second_sp;
            Some((&trimmed[..cut], trimmed[cut + 1..].trim_start()))
        }) else {
            continue;
        };

        let Some(ts_ms) = parse_timestamp_ms(ts_str, base_year, last_ts_ms) else {
            continue;
        };
        if first_ts_ms.is_none() {
            first_ts_ms = Some(ts_ms);
        }
        last_ts_ms = Some(ts_ms);

        let fields = split_csv_fields(csv_str);
        if fields.is_empty() {
            continue;
        }
        let subevent = fields[0];

        if subevent == "COMBAT_LOG_VERSION" {
            continue;
        }
        if subevent == "ZONE_CHANGE" {
            let inst_id = parse_u32(fields.get(1));
            let zname = fields.get(2).map(|s| s.trim()).unwrap_or("");
            let diff_id = parse_u32(fields.get(3));
            if !zname.is_empty() {
                if diff_id > 0 && inst_id > 0 {
                    // Preserve canonical top-level name per instance_id so subzones like
                    // "The Rootspire" / "The Undergrove" (instance 2981) stay grouped under "Hyjal Summit".
                    let canonical = instance_canonical_names
                        .entry(inst_id)
                        .or_insert_with(|| zname.to_string())
                        .clone();
                    current_instance_id = inst_id;
                    current_zone_name = canonical.clone();
                    if detected_zone.is_empty() {
                        detected_zone = canonical;
                    }
                } else if !is_city_or_open_world_zone(zname) {
                    current_instance_id = inst_id;
                    current_zone_name = zname.to_string();
                    if detected_zone.is_empty() {
                        detected_zone = zname.to_string();
                    }
                } else {
                    // Entered a city / open world (e.g. Orgrimmar, diff_id=0):
                    // clear current instance context without poisoning raid/dungeon zone names.
                    current_instance_id = 0;
                    current_zone_name.clear();
                }
            }
            continue;
        }
        if subevent == "ENCOUNTER_START" {
            // Finalize any non-explicit segment first
            if let Some(prev) = active_seg.take() {
                raw_segments.push(prev);
            }
            let enc_id = parse_u32(fields.get(1));
            let enc_name = fields
                .get(2)
                .map(|s| (*s).to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Encounter #{}", enc_id));
            let enc_inst_id = parse_u32(fields.get(5));
            let seg_inst_id = if enc_inst_id > 0 {
                enc_inst_id
            } else {
                current_instance_id
            };
            let seg_zone = instance_canonical_names
                .get(&seg_inst_id)
                .cloned()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if !current_zone_name.is_empty() {
                        Some(current_zone_name.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            active_seg = Some(ActiveSegment::new(
                ts_ms,
                enc_id,
                enc_name,
                seg_zone,
                seg_inst_id,
                true,
                line_no,
            ));
            continue;
        }
        if subevent == "ENCOUNTER_END" {
            let enc_id = parse_u32(fields.get(1));
            let success = parse_u32(fields.get(5)) == 1;
            if let Some(mut seg) = active_seg.take() {
                if seg.encounter_id == 0 {
                    seg.encounter_id = enc_id;
                }
                seg.kill = success;
                seg.last_combat_ms = ts_ms.max(seg.last_combat_ms);
                seg.end_line = line_no;
                raw_segments.push(seg);
            }
            continue;
        }
        if subevent == "COMBATANT_INFO" {
            if let Some(pguid) = fields.get(1).copied().filter(|g| is_player_guid(g)) {
                let faction = match fields.get(2).copied().unwrap_or("") {
                    "0" => "Horde".to_string(),
                    "1" => "Alliance".to_string(),
                    _ => String::new(),
                };
                let strength = parse_u32(fields.get(3));
                let agility = parse_u32(fields.get(4));
                let stamina = parse_u32(fields.get(5));
                let intellect = parse_u32(fields.get(6));
                let spirit = parse_u32(fields.get(7));
                let armor = parse_u32(fields.get(24));
                let spec_id = parse_u32(fields.get(25));
                // Equipped items array is typically field 28 (or scan fields 26..30 for `[(...)` with >= 10 entries)
                let gear = fields
                    .get(28)
                    .map(|raw| parse_combatant_gear_list(raw))
                    .filter(|v| !v.is_empty())
                    .or_else(|| {
                        fields
                            .iter()
                            .skip(26)
                            .take(4)
                            .find_map(|raw| {
                                let t = raw.trim();
                                if t.starts_with("[(") && t.matches("),(").count() >= 8 {
                                    let parsed = parse_combatant_gear_list(t);
                                    if !parsed.is_empty() {
                                        return Some(parsed);
                                    }
                                }
                                None
                            })
                    })
                    .unwrap_or_default();
                let avg_item_level = compute_avg_gear_ilvl(&gear);
                let stats = if strength > 0 || agility > 0 || stamina > 0 || intellect > 0 || armor > 0 || avg_item_level > 0 {
                    Some(CombatantStats {
                        strength,
                        agility,
                        stamina,
                        intellect,
                        spirit,
                        armor,
                        avg_item_level,
                    })
                } else {
                    None
                };

                let id_entry = identities
                    .entry(pguid.to_string())
                    .or_insert_with(|| GlobalPlayerIdentity {
                        name: String::new(),
                        realm: String::new(),
                        faction: faction.clone(),
                        class_name: "Unknown".to_string(),
                        spec_name: String::new(),
                        role: "dps".to_string(),
                        spec_locked: false,
                        gear: Vec::new(),
                        stats: None,
                    });
                if !faction.is_empty() {
                    id_entry.faction = faction.clone();
                }
                if id_entry.class_name == "Unknown" {
                    if let Some(cls) = class_from_forever_spec_id(spec_id) {
                        id_entry.class_name = cls.to_string();
                    }
                }
                if !gear.is_empty() {
                    id_entry.gear = gear.clone();
                }
                if stats.is_some() {
                    id_entry.stats = stats.clone();
                }

                if let Some(seg) = active_seg.as_mut() {
                    let p = seg.players.entry(pguid.to_string()).or_insert_with(|| PlayerFightAcc {
                        name: id_entry.name.clone(),
                        realm: id_entry.realm.clone(),
                        ..Default::default()
                    });
                    if !gear.is_empty() {
                        p.gear = gear;
                    }
                    if stats.is_some() {
                        p.stats = stats;
                    }
                    if !faction.is_empty() {
                        p.faction = faction;
                    }
                }
            }
            continue;
        }

        // Standard CLEU base prefix:
        // [0]=subevent, [1]=srcGUID, [2]=srcName, [3]=srcFlags, [4]=srcRaidFlags,
        // [5]=dstGUID, [6]=dstName, [7]=dstFlags, [8]=dstRaidFlags (9-field modern prefix)
        // Note: Classic 1.12/some custom logs omit RaidFlags (7-field prefix). Detect automatically!
        if fields.len() < 7 {
            continue;
        }
        let src_guid = fields[1];
        let src_name_raw = fields[2];
        let has_raid_flags = fields
            .get(5)
            .map(|f| {
                f.starts_with("Player-")
                    || f.starts_with("Creature-")
                    || f.starts_with("Pet-")
                    || f.starts_with("Vehicle-")
                    || f.starts_with("GameObject-")
                    || f.starts_with("0x")
                    || *f == "0000000000000000"
            })
            .unwrap_or(false);

        let (dst_guid, dst_name_raw, p_idx) = if has_raid_flags {
            if fields.len() < 9 {
                continue;
            }
            (fields[5], fields[6], 9usize)
        } else {
            (fields[4], fields[5], 7usize)
        };

        // Register player identities & pet summons
        if is_player_guid(src_guid) && !src_name_raw.is_empty() && src_name_raw != "nil" {
            let (pname, prealm, preg) = split_player_name_realm(src_name_raw);
            if let Some(reg) = preg {
                detected_region = reg;
            }
            if (detected_realm.is_empty() || detected_realm.eq_ignore_ascii_case("Forever"))
                && !prealm.is_empty()
            {
                detected_realm = prealm.clone();
            }
            let id_entry = identities.entry(src_guid.to_string()).or_insert_with(|| GlobalPlayerIdentity {
                name: pname.clone(),
                realm: prealm.clone(),
                faction: String::new(),
                class_name: "Unknown".to_string(),
                spec_name: String::new(),
                role: "dps".to_string(),
                spec_locked: false,
                gear: Vec::new(),
                stats: None,
            });
            if id_entry.name.is_empty() {
                id_entry.name = pname;
            }
            if id_entry.realm.is_empty() && !prealm.is_empty() {
                id_entry.realm = prealm;
            }
            if subevent == "SPELL_SUMMON" && is_creature_or_pet_guid(dst_guid) {
                pet_owners.insert(dst_guid.to_string(), src_guid.to_string());
            }
        }
        if is_player_guid(dst_guid) && !dst_name_raw.is_empty() && dst_name_raw != "nil" {
            let (pname, prealm, preg) = split_player_name_realm(dst_name_raw);
            if let Some(reg) = preg {
                detected_region = reg;
            }
            if (detected_realm.is_empty() || detected_realm.eq_ignore_ascii_case("Forever"))
                && !prealm.is_empty()
            {
                detected_realm = prealm.clone();
            }
            let id_entry = identities.entry(dst_guid.to_string()).or_insert_with(|| GlobalPlayerIdentity {
                name: pname.clone(),
                realm: prealm.clone(),
                faction: String::new(),
                class_name: "Unknown".to_string(),
                spec_name: String::new(),
                role: "dps".to_string(),
                spec_locked: false,
                gear: Vec::new(),
                stats: None,
            });
            if id_entry.name.is_empty() {
                id_entry.name = pname;
            }
            if id_entry.realm.is_empty() && !prealm.is_empty() {
                id_entry.realm = prealm;
            }
        }

        // Resolve owner if source is a player's pet/totem/guardian
        let (effective_src_player_guid, src_is_pet) = if is_player_guid(src_guid) {
            (Some(src_guid.to_string()), false)
        } else if let Some(owner) = pet_owners.get(src_guid) {
            (Some(owner.clone()), true)
        } else {
            (None, false)
        };

        let dst_is_player = is_player_guid(dst_guid);
        let dst_is_npc = !dst_is_player && is_creature_or_pet_guid(dst_guid) && !pet_owners.contains_key(dst_guid);
        let src_is_npc = effective_src_player_guid.is_none() && is_creature_or_pet_guid(src_guid);

        // Class/spec inference from player spell events
        if let Some(ref pguid) = effective_src_player_guid {
            if !src_is_pet && (subevent.starts_with("SPELL_") || subevent.starts_with("RANGE_")) {
                if let Some(sname) = fields.get(p_idx + 1) {
                    if let Some((cls, spec, role)) = infer_class_and_spec_from_spell(sname) {
                        if let Some(ident) = identities.get_mut(pguid) {
                            if ident.class_name == "Unknown" {
                                ident.class_name = cls.to_string();
                            }
                            let is_specific = spec != cls;
                            if !ident.spec_locked {
                                ident.spec_name = spec.to_string();
                                ident.role = role.to_string();
                                if is_specific {
                                    ident.spec_locked = true;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Determine if this event starts or extends an automatic combat segment
        let is_hostile_combat_event = ((effective_src_player_guid.is_some() && dst_is_npc)
            || (src_is_npc && dst_is_player))
            && (subevent.ends_with("_DAMAGE") || subevent.ends_with("_MISSED"));

        if let Some(ref seg) = active_seg {
            if !seg.explicit_encounter && ts_ms - seg.last_combat_ms > 26_000 && is_hostile_combat_event {
                if let Some(finished) = active_seg.take() {
                    raw_segments.push(finished);
                }
            }
        }
        if active_seg.is_none() && is_hostile_combat_event {
            let npc_name = if dst_is_npc { dst_name_raw } else { src_name_raw };
            let clean_npc = clean_npc_name(npc_name);
            active_seg = Some(ActiveSegment::new(
                ts_ms,
                0,
                if clean_npc.is_empty() {
                    "Combat Pull".to_string()
                } else {
                    clean_npc
                },
                current_zone_name.clone(),
                current_instance_id,
                false,
                line_no,
            ));
        }

        let Some(seg) = active_seg.as_mut() else {
            continue;
        };

        seg.end_line = line_no;
        if is_hostile_combat_event {
            seg.last_combat_ms = ts_ms;
        }

        // Ensure playerfight entry helper
        let ensure_p = |players: &mut HashMap<String, PlayerFightAcc>,
                        pguid: &str,
                        idents: &HashMap<String, GlobalPlayerIdentity>|
         -> *mut PlayerFightAcc {
            let entry = players.entry(pguid.to_string()).or_insert_with(|| {
                let id = idents.get(pguid);
                PlayerFightAcc {
                    name: id.map(|x| x.name.clone()).unwrap_or_else(|| "Player".into()),
                    realm: id.map(|x| x.realm.clone()).unwrap_or_default(),
                    ..Default::default()
                }
            });
            entry as *mut PlayerFightAcc
        };

        // Parse Damage Events
        if subevent == "SWING_DAMAGE"
            || subevent == "RANGE_DAMAGE"
            || subevent == "SPELL_DAMAGE"
            || subevent == "SPELL_PERIODIC_DAMAGE"
            || subevent == "DAMAGE_SHIELD"
        {
            let (spell_id, spell_name, dmg_idx) = if subevent == "SWING_DAMAGE" {
                (1u32, "Melee", p_idx)
            } else {
                (
                    parse_u32(fields.get(p_idx)),
                    fields.get(p_idx + 1).copied().unwrap_or("Attack"),
                    p_idx + 3,
                )
            };
            // Retail inserts advanced combat logging unit info (~16 fields: infoGUID, ownerGUID, hp, maxHp, ap, sp, ...)
            // Detect if dmg_idx points to a GUID instead of an integer amount!
            let actual_dmg_idx = find_numeric_damage_offset(&fields, dmg_idx);
            if actual_dmg_idx > dmg_idx {
                if let Some((px, py, map_id, hp_pct)) = extract_advanced_unit_pos(&fields, dmg_idx, actual_dmg_idx) {
                    let info_guid = fields.get(dmg_idx).copied().unwrap_or("");
                    let bucket = ((ts_ms - seg.start_ms).max(0) / 2000) as u32;
                    if bucket < 180 && seg.replay_buckets_2s.len() <= 180 {
                        if seg.replay_ui_map_id == 0 {
                            seg.replay_ui_map_id = map_id;
                        }
                        if seg.replay_ui_map_id == map_id {
                            let (actor_name, class_name, role, is_boss) = if info_guid == src_guid {
                                let id_opt = identities.get(src_guid);
                                (
                                    split_name_realm(src_name_raw).0,
                                    id_opt.map(|i| i.class_name.clone()).unwrap_or_default(),
                                    id_opt.map(|i| i.role.clone()).unwrap_or_else(|| "dps".to_string()),
                                    src_is_npc && !src_is_pet,
                                )
                            } else if info_guid == dst_guid {
                                let id_opt = identities.get(dst_guid);
                                (
                                    split_name_realm(dst_name_raw).0,
                                    id_opt.map(|i| i.class_name.clone()).unwrap_or_default(),
                                    id_opt.map(|i| i.role.clone()).unwrap_or_else(|| "dps".to_string()),
                                    dst_is_npc && !dst_guid.starts_with("Pet-"),
                                )
                            } else {
                                (String::new(), String::new(), "dps".to_string(), false)
                            };
                            if !actor_name.is_empty() && !info_guid.is_empty() {
                                seg.replay_buckets_2s
                                    .entry(bucket)
                                    .or_default()
                                    .insert(
                                        info_guid.to_string(),
                                        ReplayActorSample {
                                            actor_name,
                                            class_name,
                                            role,
                                            is_boss,
                                            x: px,
                                            y: py,
                                            hp_pct,
                                        },
                                    );
                            }
                        }
                    }
                }
            }
            let amount = parse_u64(fields.get(actual_dmg_idx));
            let overkill = parse_u64(fields.get(actual_dmg_idx + 1));
            // Flags at tail of DAMAGE: ...,resisted,blocked,absorbed,critical,glancing,crushing
            let is_crit = fields
                .get(actual_dmg_idx + 6)
                .map(|v| *v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let is_glancing = fields
                .get(actual_dmg_idx + 7)
                .map(|v| *v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let is_crushing = fields
                .get(actual_dmg_idx + 8)
                .map(|v| *v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);

            let eff_dmg = amount.saturating_sub(overkill.min(amount));

            if let Some(ref pguid) = effective_src_player_guid {
                if dst_is_npc {
                    let p = unsafe { &mut *ensure_p(&mut seg.players, pguid, &identities) };
                    p.damage_done += eff_dmg;
                    p.active_seconds.insert((ts_ms - seg.start_ms).max(0) / 1000);
                    let ab_label = if src_is_pet {
                        format!("Pet: {}", spell_name)
                    } else {
                        spell_name.to_string()
                    };
                    let ab = p
                        .dmg_abilities
                        .entry((spell_id, src_is_pet))
                        .or_insert_with(|| AbilityAcc {
                            spell_id,
                            name: ab_label,
                            is_pet: src_is_pet,
                            ..Default::default()
                        });
                    ab.total += eff_dmg;
                    ab.hits += 1;
                    if is_crit {
                        ab.crits += 1;
                    }
                    if is_glancing {
                        ab.glancing += 1;
                    }
                    if eff_dmg > ab.max_hit {
                        ab.max_hit = eff_dmg;
                    }

                    let bucket = (((ts_ms - seg.start_ms).max(0) / 2000) as u32).min(1800);
                    *seg.timeline_dmg_2s.entry(bucket).or_insert(0) += eff_dmg;

                    // Track enemy NPC damage taken for boss naming & zone detection
                    let nid = parse_npc_id(dst_guid);
                    let npc_clean = split_name_realm(dst_name_raw).0;
                    let npc_rec = seg
                        .npc_damage_taken
                        .entry(dst_guid.to_string())
                        .or_insert((nid, npc_clean, 0));
                    npc_rec.2 += eff_dmg;
                }
            }

            if dst_is_player {
                let p = unsafe { &mut *ensure_p(&mut seg.players, dst_guid, &identities) };
                p.damage_taken += amount;
                let ab = p.taken_abilities.entry(spell_id).or_insert_with(|| AbilityAcc {
                    spell_id,
                    name: spell_name.to_string(),
                    ..Default::default()
                });
                ab.total += amount;
                ab.hits += 1;
                if is_crit {
                    ab.crits += 1;
                }
                if is_crushing {
                    ab.crushing += 1;
                }
                if amount > ab.max_hit {
                    ab.max_hit = amount;
                }

                if p.recent_events.len() >= 14 {
                    p.recent_events.pop_front();
                }
                p.recent_events.push_back(DeathRecapEvent {
                    offset_ms: (ts_ms - seg.start_ms).max(0),
                    kind: "dmg".to_string(),
                    source_name: split_name_realm(src_name_raw).0,
                    ability_name: spell_name.to_string(),
                    spell_id,
                    amount,
                    overkill,
                    crit: is_crit,
                    crushing: is_crushing,
                });
            }
        } else if subevent == "SWING_MISSED"
            || subevent == "RANGE_MISSED"
            || subevent == "SPELL_MISSED"
            || subevent == "SPELL_PERIODIC_MISSED"
        {
            let (spell_id, spell_name, miss_type) = if subevent == "SWING_MISSED" {
                (1u32, "Melee", fields.get(p_idx).copied().unwrap_or("MISS"))
            } else {
                (
                    parse_u32(fields.get(p_idx)),
                    fields.get(p_idx + 1).copied().unwrap_or("Attack"),
                    fields.get(p_idx + 3).copied().unwrap_or("MISS"),
                )
            };
            if let Some(ref pguid) = effective_src_player_guid {
                if dst_is_npc {
                    let p = unsafe { &mut *ensure_p(&mut seg.players, pguid, &identities) };
                    let ab = p
                        .dmg_abilities
                        .entry((spell_id, src_is_pet))
                        .or_insert_with(|| AbilityAcc {
                            spell_id,
                            name: if src_is_pet {
                                format!("Pet: {}", spell_name)
                            } else {
                                spell_name.to_string()
                            },
                            is_pet: src_is_pet,
                            ..Default::default()
                        });
                    match miss_type {
                        "DODGE" => ab.dodges += 1,
                        "PARRY" => ab.parries += 1,
                        _ => ab.misses += 1,
                    }
                }
            }
        } else if subevent == "SPELL_HEAL" || subevent == "SPELL_PERIODIC_HEAL" {
            let spell_id = parse_u32(fields.get(p_idx));
            let spell_name = fields.get(p_idx + 1).copied().unwrap_or("Heal");
            let actual_idx = find_numeric_damage_offset(&fields, p_idx + 3);
            let raw_amount = parse_u64(fields.get(actual_idx));
            let overhealing = parse_u64(fields.get(actual_idx + 1));
            let absorbed = parse_u64(fields.get(actual_idx + 2));
            let is_crit = fields
                .get(actual_idx + 3)
                .map(|v| *v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let effective = raw_amount.saturating_sub(overhealing.min(raw_amount)) + absorbed;

            if let Some(ref pguid) = effective_src_player_guid {
                let p = unsafe { &mut *ensure_p(&mut seg.players, pguid, &identities) };
                p.raw_healing += raw_amount;
                p.healing_done += effective;
                p.active_seconds.insert((ts_ms - seg.start_ms).max(0) / 1000);
                let ab = p.heal_abilities.entry(spell_id).or_insert_with(|| AbilityAcc {
                    spell_id,
                    name: spell_name.to_string(),
                    ..Default::default()
                });
                ab.total += effective;
                ab.overheal += overhealing;
                ab.hits += 1;
                if is_crit {
                    ab.crits += 1;
                }
                if effective > ab.max_hit {
                    ab.max_hit = effective;
                }
                let bucket = (((ts_ms - seg.start_ms).max(0) / 2000) as u32).min(1800);
                *seg.timeline_heal_2s.entry(bucket).or_insert(0) += effective;
            }

            if dst_is_player && effective > 0 {
                let p = unsafe { &mut *ensure_p(&mut seg.players, dst_guid, &identities) };
                if p.recent_events.len() >= 14 {
                    p.recent_events.pop_front();
                }
                p.recent_events.push_back(DeathRecapEvent {
                    offset_ms: (ts_ms - seg.start_ms).max(0),
                    kind: "heal".to_string(),
                    source_name: split_name_realm(src_name_raw).0,
                    ability_name: spell_name.to_string(),
                    spell_id,
                    amount: effective,
                    overkill: 0,
                    crit: is_crit,
                    crushing: false,
                });
            }
        } else if subevent == "SPELL_CAST_SUCCESS" {
            let spell_id = parse_u32(fields.get(p_idx));
            let spell_name = fields.get(p_idx + 1).copied().unwrap_or("");
            if let Some(ref pguid) = effective_src_player_guid {
                if !src_is_pet {
                    let p = unsafe { &mut *ensure_p(&mut seg.players, pguid, &identities) };
                    p.casts += 1;
                    p.active_seconds.insert((ts_ms - seg.start_ms).max(0) / 1000);
                    if spell_id > 0 && !spell_name.is_empty() {
                        let cab = p.cast_abilities.entry(spell_id).or_insert_with(|| AbilityAcc {
                            spell_id,
                            name: spell_name.to_string(),
                            ..Default::default()
                        });
                        cab.hits += 1;
                        cab.total += 1;
                    }
                    if is_instant_consumable_cast(spell_name) {
                        p.instant_consumables.insert(spell_name.to_string());
                    }
                    if matches!(
                        spell_name,
                        "Sunder Armor"
                            | "Revenge"
                            | "Shield Block"
                            | "Shield Slam"
                            | "Taunt"
                            | "Growl"
                            | "Maul"
                            | "Holy Shield"
                            | "Righteous Fury"
                    ) {
                        p.tank_threat_spells += 1;
                    }
                }
            }
        } else if subevent == "SPELL_INTERRUPT" || subevent == "SPELL_DISPEL" || subevent == "SPELL_STOLEN" {
            if let Some(ref pguid) = effective_src_player_guid {
                let p = unsafe { &mut *ensure_p(&mut seg.players, pguid, &identities) };
                let is_int = subevent == "SPELL_INTERRUPT";
                if is_int {
                    p.interrupts += 1;
                } else {
                    p.dispels += 1;
                }
                let extra_spell = fields.get(p_idx + 4).copied().unwrap_or("Spell");
                let cls = identities
                    .get(pguid)
                    .map(|i| i.class_name.clone())
                    .unwrap_or_else(|| "Unknown".into());
                if seg.mechanics.len() < 120 {
                    seg.mechanics.push(InterruptDispelRecord {
                        offset_ms: (ts_ms - seg.start_ms).max(0),
                        kind: if is_int {
                            "interrupt".into()
                        } else {
                            "dispel".into()
                        },
                        actor_name: p.name.clone(),
                        actor_class: cls,
                        target_name: split_name_realm(dst_name_raw).0,
                        extra_spell_name: extra_spell.to_string(),
                    });
                }
            }
        } else if subevent == "SPELL_AURA_APPLIED"
            || subevent == "SPELL_AURA_REFRESH"
            || subevent == "SPELL_AURA_APPLIED_DOSE"
            || subevent == "SPELL_AURA_REMOVED"
        {
            if dst_is_player {
                let spell_id = parse_u32(fields.get(p_idx));
                let spell_name = fields.get(p_idx + 1).copied().unwrap_or("Aura");
                let aura_type = fields.get(p_idx + 3).copied().unwrap_or("BUFF");
                if aura_type == "BUFF" && spell_id > 0 {
                    let p = unsafe { &mut *ensure_p(&mut seg.players, dst_guid, &identities) };
                    let (is_cons, is_wb) = classify_aura(spell_name);
                    let aura = p.auras.entry(spell_id).or_insert_with(|| AuraAcc {
                        spell_id,
                        name: spell_name.to_string(),
                        is_consumable: is_cons,
                        is_world_buff: is_wb,
                        ..Default::default()
                    });
                    let rel = (ts_ms - seg.start_ms).max(0);
                    if subevent == "SPELL_AURA_REMOVED" {
                        // If removed without a prior APPLIED inside this fight, it was active from pull start (0ms)!
                        let since = aura.active_since_ms.take().unwrap_or(0);
                        aura.accumulated_ms += (rel - since).max(0) as u64;
                        if aura.applications == 0 {
                            aura.applications = 1;
                        }
                    } else {
                        aura.applications += 1;
                        if aura.active_since_ms.is_none() {
                            aura.active_since_ms = Some(rel);
                        }
                    }
                }
            }
        } else if subevent == "UNIT_DIED" || subevent == "PARTY_KILL" {
            if dst_is_player && subevent == "UNIT_DIED" {
                // Ignore Hunter Feign Death (unit_died with feign flag == 1 or zero incoming damage in last 5s)
                let feign_flag = fields.get(p_idx).map(|v| *v == "1").unwrap_or(false);
                if !feign_flag {
                    let p = unsafe { &mut *ensure_p(&mut seg.players, dst_guid, &identities) };
                    p.deaths += 1;
                    let cls = identities
                        .get(dst_guid)
                        .map(|i| i.class_name.clone())
                        .unwrap_or_else(|| "Unknown".into());
                    let rel = (ts_ms - seg.start_ms).max(0);
                    let window_events: Vec<DeathRecapEvent> = p
                        .recent_events
                        .iter()
                        .filter(|e| rel - e.offset_ms <= 12_000)
                        .cloned()
                        .collect();
                    let last_dmg = window_events.iter().rev().find(|e| e.kind == "dmg");
                    seg.deaths.push(PlayerDeathRecord {
                        player_name: p.name.clone(),
                        player_class: cls,
                        offset_ms: rel,
                        killing_source: last_dmg
                            .map(|e| e.source_name.clone())
                            .unwrap_or_else(|| "Environment".into()),
                        killing_ability: last_dmg
                            .map(|e| e.ability_name.clone())
                            .unwrap_or_else(|| "Fatal Damage".into()),
                        killing_amount: last_dmg.map(|e| e.amount).unwrap_or(0),
                        events: window_events,
                    });
                }
            } else if dst_is_npc {
                seg.dead_npc_guids.insert(dst_guid.to_string());
                seg.last_combat_ms = ts_ms;
            }
        }
    }

    if let Some(last_seg) = active_seg.take() {
        raw_segments.push(last_seg);
    }

    let started_at_unix = first_ts_ms.unwrap_or(0) / 1000;
    let total_duration_ms = match (first_ts_ms, last_ts_ms) {
        (Some(a), Some(b)) if b > a => (b - a) as u64,
        _ => 0,
    };

    // Finalize fights (filtering out tiny <4s noise segments with 0 damage)
    let mut fights: Vec<FightDetailPayload> = Vec::new();
    let mut participant_totals: HashMap<String, ReportParticipantSummary> = HashMap::new();
    let mut boss_kills = 0u32;
    let mut wipes = 0u32;

    for mut seg in raw_segments {
        let dur_ms = ((seg.last_combat_ms - seg.start_ms).max(1_000)) as u64;
        let total_dmg: u64 = seg.players.values().map(|p| p.damage_done).sum();
        let total_heal: u64 = seg.players.values().map(|p| p.healing_done).sum();
        if !seg.explicit_encounter && (dur_ms < 5_000 || (total_dmg == 0 && total_heal == 0)) {
            continue;
        }

        // Resolve primary target / boss name & boss detection for fallback segments
        let mut is_boss = seg.explicit_encounter;
        if !seg.explicit_encounter {
            if let Some((top_guid, (nid, nname, top_dmg))) = seg
                .npc_damage_taken
                .iter()
                .max_by_key(|(_, (_, _, d))| *d)
            {
                if !nname.is_empty() {
                    seg.boss_name = nname.clone();
                }
                    if let Some((known_enc, zname)) = known_boss_info(*nid, nname) {
                    is_boss = true;
                    seg.encounter_id = known_enc;
                    if seg.zone_name.is_empty() {
                        seg.zone_name = zname.to_string();
                    }
                    if detected_zone.is_empty() {
                        detected_zone = zname.to_string();
                    }
                    seg.kill = seg.dead_npc_guids.contains(top_guid);
                } else if *top_dmg >= 45_000 && dur_ms >= 18_000 {
                    // Custom Forever dungeon/raid boss heuristic
                    is_boss = true;
                    seg.encounter_id = if *nid > 0 { 95_000 + (*nid % 50_000) } else { 99_001 };
                    seg.kill = seg.dead_npc_guids.contains(top_guid);
                } else {
                    seg.kill = !seg.dead_npc_guids.is_empty();
                }
            }
        } else if seg.zone_name.is_empty() || detected_zone.is_empty() {
            for (_, (nid, nname, _)) in &seg.npc_damage_taken {
                if let Some((_, zname)) = known_boss_info(*nid, nname) {
                    if seg.zone_name.is_empty() {
                        seg.zone_name = zname.to_string();
                    }
                    if detected_zone.is_empty() {
                        detected_zone = zname.to_string();
                    }
                    break;
                }
            }
        }
        if seg.zone_name.is_empty() && !detected_zone.is_empty() {
            seg.zone_name = detected_zone.clone();
        }

        if is_boss {
            if seg.kill {
                boss_kills += 1;
            } else {
                wipes += 1;
            }
        }

        let fight_id = (fights.len() + 1) as u32;
        let dur_sec = (dur_ms as f64 / 1000.0).max(1.0);
        let dur_min = (dur_sec / 60.0).max(0.05);

        let mut players_out: Vec<FightPlayerStats> = Vec::new();
        for (pguid, pacc) in seg.players {
            if pacc.damage_done == 0 && pacc.healing_done == 0 && pacc.damage_taken == 0 && pacc.casts == 0 {
                continue;
            }
            let ident = identities.get(&pguid);
            let cls = ident
                .map(|i| i.class_name.clone())
                .unwrap_or_else(|| "Unknown".into());
            let mut spec = ident
                .map(|i| i.spec_name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| cls.clone());
            let mut role = ident
                .map(|i| i.role.clone())
                .unwrap_or_else(|| "dps".into());

            if pacc.tank_threat_spells >= 5 && pacc.damage_taken > total_dmg / 20 {
                role = "tank".to_string();
                if cls == "Warrior" && spec == "Warrior" {
                    spec = "Protection".to_string();
                } else if cls == "Paladin" {
                    spec = "Protection".to_string();
                } else if cls == "Druid" {
                    spec = "Feral (Tank)".to_string();
                }
            } else if pacc.healing_done > pacc.damage_done * 2 && pacc.healing_done > 2_000 {
                role = "healer".to_string();
            }

            // Close any still-active auras at end of fight
            let mut consumables: Vec<String> = pacc.instant_consumables.into_iter().collect();
            let mut world_buffs: Vec<String> = Vec::new();
            let mut buffs: Vec<AuraUptimeRow> = Vec::new();
            for (_, mut aura) in pacc.auras {
                if let Some(since) = aura.active_since_ms.take() {
                    aura.accumulated_ms += (dur_ms as i64 - since).max(0) as u64;
                }
                let up_pct = ((aura.accumulated_ms as f64 / dur_ms as f64) * 1000.0)
                    .round()
                    .clamp(0.0, 1000.0)
                    / 10.0;
                if aura.is_consumable && !consumables.contains(&aura.name) {
                    consumables.push(aura.name.clone());
                }
                if aura.is_world_buff && !world_buffs.contains(&aura.name) {
                    world_buffs.push(aura.name.clone());
                }
                buffs.push(AuraUptimeRow {
                    spell_id: aura.spell_id,
                    name: aura.name,
                    uptime_pct: up_pct,
                    applications: aura.applications.max(1),
                    is_consumable: aura.is_consumable,
                    is_world_buff: aura.is_world_buff,
                });
            }
            buffs.sort_by(|a, b| {
                b.uptime_pct
                    .partial_cmp(&a.uptime_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            buffs.truncate(28);
            consumables.sort();
            world_buffs.sort();

            let map_abilities = |m: Vec<AbilityAcc>, cap: usize| -> Vec<AbilityBreakdownRow> {
                let mut rows: Vec<AbilityBreakdownRow> = m
                    .into_iter()
                    .map(|a| AbilityBreakdownRow {
                        spell_id: a.spell_id,
                        name: a.name,
                        total: a.total,
                        overheal: a.overheal,
                        hits: a.hits,
                        crits: a.crits,
                        glancing: a.glancing,
                        crushing: a.crushing,
                        misses: a.misses,
                        dodges: a.dodges,
                        parries: a.parries,
                        max_hit: a.max_hit,
                        is_pet: a.is_pet,
                    })
                    .collect();
                rows.sort_by(|a, b| b.total.cmp(&a.total));
                rows.truncate(cap);
                rows
            };

            let active_ms = ((pacc.active_seconds.len() as u64) * 1000).min(dur_ms);
            let active_pct = ((active_ms as f64 / dur_ms as f64) * 1000.0).round().min(1000.0) / 10.0;
            let overheal_pct = if pacc.raw_healing > 0 {
                let oh = pacc.raw_healing.saturating_sub(pacc.healing_done.min(pacc.raw_healing));
                ((oh as f64 / pacc.raw_healing as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            let dps = ((pacc.damage_done as f64 / dur_sec) * 10.0).round() / 10.0;
            let hps = ((pacc.healing_done as f64 / dur_sec) * 10.0).round() / 10.0;
            let dmg_pct = if total_dmg > 0 {
                ((pacc.damage_done as f64 / total_dmg as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };

            let resolved_name = ident
                .map(|i| i.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| pacc.name.clone());
            let resolved_realm = if !pacc.realm.is_empty() {
                pacc.realm.clone()
            } else {
                ident
                    .map(|i| i.realm.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| detected_realm.clone())
            };
            let resolved_faction = if !pacc.faction.is_empty() {
                pacc.faction.clone()
            } else {
                ident.map(|i| i.faction.clone()).unwrap_or_default()
            };
            let resolved_gear = if !pacc.gear.is_empty() {
                pacc.gear
            } else {
                ident.map(|i| i.gear.clone()).unwrap_or_default()
            };
            let resolved_stats = pacc
                .stats
                .or_else(|| ident.and_then(|i| i.stats.clone()));
            let avg_item_level = resolved_stats
                .as_ref()
                .map(|s| s.avg_item_level)
                .filter(|&v| v > 0)
                .unwrap_or_else(|| compute_avg_gear_ilvl(&resolved_gear));

            let part = participant_totals
                .entry(resolved_name.clone())
                .or_insert_with(|| ReportParticipantSummary {
                    name: resolved_name.clone(),
                    realm: resolved_realm.clone(),
                    faction: resolved_faction.clone(),
                    class_name: cls.clone(),
                    spec_name: spec.clone(),
                    role: role.clone(),
                    avg_item_level,
                    total_damage: 0,
                    total_healing: 0,
                    deaths: 0,
                });
            if part.avg_item_level == 0 && avg_item_level > 0 {
                part.avg_item_level = avg_item_level;
            }
            if part.faction.is_empty() && !resolved_faction.is_empty() {
                part.faction = resolved_faction.clone();
            }
            part.total_damage += pacc.damage_done;
            part.total_healing += pacc.healing_done;
            part.deaths += pacc.deaths;

            players_out.push(FightPlayerStats {
                guid: pguid,
                name: resolved_name,
                realm: resolved_realm,
                faction: resolved_faction,
                class_name: cls,
                spec_name: spec,
                role,
                avg_item_level,
                damage_done: pacc.damage_done,
                dps,
                damage_pct: dmg_pct,
                healing_done: pacc.healing_done,
                raw_healing: pacc.raw_healing,
                overheal_pct,
                hps,
                damage_taken: pacc.damage_taken,
                deaths: pacc.deaths,
                casts: pacc.casts,
                cpm: ((pacc.casts as f64 / dur_min) * 10.0).round() / 10.0,
                active_time_ms: active_ms,
                active_pct,
                interrupts: pacc.interrupts,
                dispels: pacc.dispels,
                parse_pct: None,
                consumables,
                world_buffs,
                damage_abilities: map_abilities(pacc.dmg_abilities.into_values().collect(), 24),
                healing_abilities: map_abilities(pacc.heal_abilities.into_values().collect(), 20),
                damage_taken_abilities: map_abilities(pacc.taken_abilities.into_values().collect(), 16),
                cast_abilities: map_abilities(pacc.cast_abilities.into_values().collect(), 28),
                buffs,
                gear: resolved_gear,
                stats: resolved_stats,
            });
        }

        players_out.sort_by(|a, b| b.damage_done.cmp(&a.damage_done));

        let num_buckets = ((dur_ms / 2000) as u32 + 1).clamp(1, 1800);
        let mut timeline_dps = Vec::with_capacity(num_buckets as usize);
        let mut timeline_hps = Vec::with_capacity(num_buckets as usize);
        for b in 0..num_buckets {
            let d = seg.timeline_dmg_2s.get(&b).copied().unwrap_or(0);
            let h = seg.timeline_heal_2s.get(&b).copied().unwrap_or(0);
            timeline_dps.push((d / 2) as u32);
            timeline_hps.push((h / 2) as u32);
        }

        let coach_tips = generate_fight_coach_tips(&players_out, &seg.deaths, dur_ms, is_boss);

        let summary = FightSummaryCard {
            fight_id,
            encounter_id: seg.encounter_id,
            name: seg.boss_name,
            zone_name: seg.zone_name,
            instance_id: seg.instance_id,
            is_boss,
            kill: seg.kill,
            start_offset_ms: (seg.start_ms - first_ts_ms.unwrap_or(seg.start_ms)).max(0),
            duration_ms: dur_ms,
            raid_size: players_out.len() as u32,
            raid_dps: ((total_dmg as f64 / dur_sec) * 10.0).round() / 10.0,
            raid_hps: ((total_heal as f64 / dur_sec) * 10.0).round() / 10.0,
            total_damage: total_dmg,
            total_healing: total_heal,
            deaths_count: seg.deaths.len() as u32,
            raw_start_line: seg.start_line,
            raw_end_line: seg.end_line,
        };

        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut replay_frames: Vec<ReplayFrame> = Vec::new();
        for (bucket, actor_map) in seg.replay_buckets_2s {
            let mut samples: Vec<ReplayActorSample> = actor_map.into_values().collect();
            samples.sort_by(|a, b| a.actor_name.cmp(&b.actor_name));
            for s in &samples {
                if s.x < min_x {
                    min_x = s.x;
                }
                if s.x > max_x {
                    max_x = s.x;
                }
                if s.y < min_y {
                    min_y = s.y;
                }
                if s.y > max_y {
                    max_y = s.y;
                }
            }
            if !samples.is_empty() {
                replay_frames.push(ReplayFrame {
                    offset_ms: (bucket as u64) * 2000,
                    samples,
                });
            }
        }
        let replay_bounds = if !replay_frames.is_empty() && min_x.is_finite() && min_y.is_finite() {
            Some(ReplayBounds {
                ui_map_id: seg.replay_ui_map_id,
                min_x,
                max_x,
                min_y,
                max_y,
            })
        } else {
            None
        };

        fights.push(FightDetailPayload {
            summary,
            bucket_sec: 2,
            timeline_dps,
            timeline_hps,
            players: players_out,
            deaths: seg.deaths,
            mechanics: seg.mechanics,
            coach_tips,
            replay_bounds,
            replay_frames,
        });
    }

    if fights.is_empty() {
        return Err("No valid combat encounters or damage events were found in this WoWCombatLog file.".to_string());
    }

    // Derive top-level report zone from distinct non-city instances across boss fights (or all fights).
    let mut distinct_zones: Vec<String> = Vec::new();
    for f in fights.iter().filter(|f| f.summary.is_boss) {
        let z = f.summary.zone_name.trim();
        if !z.is_empty() && !is_city_or_open_world_zone(z) && !distinct_zones.iter().any(|x| x == z) {
            distinct_zones.push(z.to_string());
        }
    }
    if distinct_zones.is_empty() {
        for f in &fights {
            let z = f.summary.zone_name.trim();
            if !z.is_empty() && !is_city_or_open_world_zone(z) && !distinct_zones.iter().any(|x| x == z) {
                distinct_zones.push(z.to_string());
            }
        }
    }
    detected_zone = match distinct_zones.len() {
        0 => {
            if !detected_zone.is_empty() && !is_city_or_open_world_zone(&detected_zone) {
                detected_zone
            } else {
                fights
                    .iter()
                    .find(|f| f.summary.is_boss)
                    .map(|f| f.summary.name.clone())
                    .unwrap_or_else(|| "Raid / Dungeon".to_string())
            }
        }
        1 => distinct_zones[0].clone(),
        2 => format!("{} & {}", distinct_zones[0], distinct_zones[1]),
        n => format!("{} + {} Instances", distinct_zones[0], n - 1),
    };
    if detected_realm.is_empty() {
        detected_realm = if default_flavor == "forever" {
            "PvP".to_string()
        } else {
            "Unknown".to_string()
        };
    }

    let title = custom_title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            if boss_kills > 0 {
                format!("{} ({} Boss Kills)", detected_zone, boss_kills)
            } else {
                format!("{} Combat Log", detected_zone)
            }
        });

    let mut participants: Vec<ReportParticipantSummary> = participant_totals.into_values().collect();
    participants.sort_by(|a, b| b.total_damage.cmp(&a.total_damage));

    Ok(ParsedCombatReport {
        title,
        flavor: default_flavor.to_string(),
        realm: detected_realm,
        region: detected_region,
        zone_name: detected_zone,
        started_at_unix,
        duration_ms: total_duration_ms,
        boss_kills,
        wipes,
        participants,
        fights,
    })
}

fn extract_advanced_unit_pos(
    fields: &[&str],
    adv_start: usize,
    adv_end: usize,
) -> Option<(f32, f32, u32, u8)> {
    // Advanced Combat Logging unit block contains:
    // infoGUID, ownerGUID, currHP, maxHP, ..., posX, posY, uiMapID, facing, itemLevel
    let len = adv_end.checked_sub(adv_start)?;
    if len < 14 {
        return None;
    }
    let curr_hp = fields.get(adv_start + 2)?.trim().parse::<f64>().ok()?;
    let max_hp = fields.get(adv_start + 3)?.trim().parse::<f64>().ok()?;
    if max_hp <= 0.0 || curr_hp < 0.0 || curr_hp > max_hp * 1.5 {
        return None;
    }
    let hp_pct = ((curr_hp / max_hp) * 100.0).clamp(0.0, 100.0).round() as u8;
    // Try standard tail layouts: [..., posX, posY, uiMapID, facing, ilvl] (end-5..end-3)
    // and [..., posX, posY, uiMapID, facing] (end-4..end-2)
    for back in [5usize, 4usize] {
        if adv_end < adv_start + back {
            continue;
        }
        let x_idx = adv_end - back;
        let y_idx = x_idx + 1;
        let map_idx = x_idx + 2;
        if let (Some(xs), Some(ys), Some(ms)) = (
            fields.get(x_idx),
            fields.get(y_idx),
            fields.get(map_idx),
        ) {
            if let (Ok(px), Ok(py), Ok(map_id)) = (
                xs.trim().parse::<f32>(),
                ys.trim().parse::<f32>(),
                ms.trim().parse::<u32>(),
            ) {
                if map_id > 0
                    && map_id < 10_000
                    && px.is_finite()
                    && py.is_finite()
                    && px.abs() > 0.01
                    && py.abs() > 0.01
                    && px.abs() < 25_000.0
                    && py.abs() < 25_000.0
                {
                    return Some((px, py, map_id, hp_pct));
                }
            }
        }
    }
    None
}

fn find_numeric_damage_offset(fields: &[&str], standard_idx: usize) -> usize {
    // In Classic/basic logs, fields[standard_idx] is `amount` (integer).
    // In Retail/Advanced Combat Logging (`COMBAT_LOG_VERSION,...,ADVANCED_LOG_ENABLED,1`),
    // 16–17 unit-state fields (starting with `infoGUID` like `Creature-...` or `Player-...` or `0000000000000000`) precede `amount`!
    if let Some(val) = fields.get(standard_idx) {
        let v = val.trim();
        let looks_like_guid = v.contains('-') || v.len() == 16;
        if !looks_like_guid && v.parse::<i64>().is_ok() {
            return standard_idx;
        }
        // Scan forward for end of advanced block (after bracketed item/coord fields, typically +16 or +17)
        for offset in [17usize, 16, 15, 18] {
            if let Some(cand) = fields.get(standard_idx + offset) {
                if cand.trim().parse::<i64>().is_ok()
                    && fields
                        .get(standard_idx + offset + 1)
                        .map(|n| n.trim().parse::<i64>().is_ok())
                        .unwrap_or(false)
                {
                    return standard_idx + offset;
                }
            }
        }
    }
    standard_idx
}

// ============================================================================
// Automated Raid Coach Rule Engine
// ============================================================================

fn generate_fight_coach_tips(
    players: &[FightPlayerStats],
    deaths: &[PlayerDeathRecord],
    duration_ms: u64,
    is_boss: bool,
) -> Vec<RaidCoachTip> {
    let mut tips: Vec<RaidCoachTip> = Vec::new();

    // 1. Death & Survival Potion Coaching
    for d in deaths.iter().take(4) {
        let p_opt = players.iter().find(|p| p.name == d.player_name);
        let used_def_pot = p_opt
            .map(|p| {
                p.consumables.iter().any(|c| {
                    let l = c.to_ascii_lowercase();
                    l.contains("healing potion")
                        || l.contains("healthstone")
                        || l.contains("protection potion")
                        || l.contains("invulnerability")
                })
            })
            .unwrap_or(false);
        if !used_def_pot {
            tips.push(RaidCoachTip {
                severity: "high".to_string(),
                category: "Survival".to_string(),
                target_player: Some(d.player_name.clone()),
                title: format!(
                    "{} died to {} ({}) without using a Healing/Protection Potion or Healthstone",
                    d.player_name, d.killing_ability, d.killing_source
                ),
                detail: format!(
                    "Died at {:.1}s to {} ({} dmg). Pre-potting an elemental Protection Potion or popping Major Healing Potion / Healthstone prevents lethal spikes.",
                    d.offset_ms as f64 / 1000.0,
                    d.killing_ability,
                    d.killing_amount
                ),
                market_query: Some("Major Healing Potion".to_string()),
            });
        }
    }

    // 2. Tank Crushing Blow Mitigation Coaching
    for p in players.iter().filter(|p| p.role == "tank") {
        let crushes: u32 = p.damage_taken_abilities.iter().map(|a| a.crushing).sum();
        let melee_taken_hits: u32 = p
            .damage_taken_abilities
            .iter()
            .filter(|a| a.name == "Melee")
            .map(|a| a.hits)
            .sum();
        if crushes >= 3 && melee_taken_hits > 0 {
            let crush_pct = (crushes as f64 / melee_taken_hits as f64) * 100.0;
            if crush_pct >= 15.0 {
                let block_spell = if p.class_name == "Paladin" {
                    "Holy Shield"
                } else {
                    "Shield Block"
                };
                tips.push(RaidCoachTip {
                    severity: "high".to_string(),
                    category: "Mitigation".to_string(),
                    target_player: Some(p.name.clone()),
                    title: format!(
                        "{} took {} Crushing Blows ({:.0}% of boss melee swings)",
                        p.name, crushes, crush_pct
                    ),
                    detail: format!(
                        "Keep {} active on cooldown to push Crushing Blows off the combat table, and pair with Greater Stoneshield Potion on hard-hitting bosses.",
                        block_spell
                    ),
                    market_query: Some("Greater Stoneshield Potion".to_string()),
                });
            }
        }
    }

    // 3. Raid Consumable Preparation (Boss Fights >= 25s)
    if is_boss && duration_ms >= 25_000 {
        for p in players.iter().filter(|p| p.role == "dps" && p.consumables.is_empty()).take(3) {
            let is_caster = matches!(
                p.class_name.as_str(),
                "Mage" | "Warlock" | "Priest"
            ) || p.spec_name == "Elemental"
                || p.spec_name == "Balance";
            let rec_item = if is_caster {
                "Greater Arcane Elixir"
            } else {
                "Elixir of the Mongoose"
            };
            tips.push(RaidCoachTip {
                severity: "medium".to_string(),
                category: "Consumables".to_string(),
                target_player: Some(p.name.clone()),
                title: format!("{} had 0 active combat consumables recorded", p.name),
                detail: format!(
                    "Popping {} + food buff before pull typically adds 6–11% sustained DPS across raid encounters.",
                    rec_item
                ),
                market_query: Some(rec_item.to_string()),
            });
        }
    }

    // 4. Melee Hit / Weapon Skill Glancing & Dodge Coaching + Caster Activity Uptime
    if duration_ms >= 30_000 {
        for p in players.iter().filter(|p| p.role == "dps" && p.deaths == 0) {
            let total_swings: u32 = p
                .damage_abilities
                .iter()
                .filter(|a| !a.is_pet)
                .map(|a| a.hits + a.misses + a.dodges + a.parries)
                .sum();
            let total_misses_dodges: u32 = p
                .damage_abilities
                .iter()
                .filter(|a| !a.is_pet)
                .map(|a| a.misses + a.dodges + a.parries)
                .sum();
            if total_swings >= 25 {
                let avoid_pct = (total_misses_dodges as f64 / total_swings as f64) * 100.0;
                if avoid_pct >= 16.0 {
                    tips.push(RaidCoachTip {
                        severity: "medium".to_string(),
                        category: "Throughput".to_string(),
                        target_player: Some(p.name.clone()),
                        title: format!(
                            "{} lost {:.1}% of attacks to Miss / Dodge / Parry",
                            p.name, avoid_pct
                        ),
                        detail: "Attacking from behind eliminates Boss Parries (14%), and reaching +305/+308 Weapon Skill + 6–9% Hit drastically reduces misses and glancing penalties.".to_string(),
                        market_query: None,
                    });
                }
            }
            if p.active_pct < 68.0 {
                tips.push(RaidCoachTip {
                    severity: "medium".to_string(),
                    category: "Throughput".to_string(),
                    target_player: Some(p.name.clone()),
                    title: format!(
                        "{} had {:.0}% active combat casting/attacking uptime ({:.1} CPM)",
                        p.name, p.active_pct, p.cpm
                    ),
                    detail: "Minimize movement downtime using instant-cast GCDs while repositioning and chain-queue spells (ABC: Always Be Casting).".to_string(),
                    market_query: None,
                });
            }
        }
    }

    // 5. Positive Highlight for Clean Execution / Interrupts
    let total_interrupts: u32 = players.iter().map(|p| p.interrupts).sum();
    if deaths.is_empty() && is_boss {
        tips.push(RaidCoachTip {
            severity: "good".to_string(),
            category: "Survival".to_string(),
            target_player: None,
            title: "Deathless pull — 0 player deaths recorded!".to_string(),
            detail: format!(
                "Clean survival execution across all {} raid members{}.",
                players.len(),
                if total_interrupts > 0 {
                    format!(" with {} successful interrupts", total_interrupts)
                } else {
                    String::new()
                }
            ),
            market_query: None,
        });
    }

    tips
}

// ============================================================================
// Multi-Instance / Multi-Session Smart Log Splitter
// ============================================================================

/// Splits a single uploaded `ParsedCombatReport` into discrete per-instance / per-session
/// reports whenever the log spans multiple raid/dungeon instances (e.g. `Onyxia's Lair` then
/// `Hyjal Summit`) or contains a wall-clock break longer than 2 hours between pulls.
///
/// Each resulting report re-indexes `fight_id` starting at 1, rebases `start_offset_ms` and
/// `started_at_unix`, recomputes `boss_kills`, `wipes`, `duration_ms`, and `participants`,
/// while preserving each fight's exact `raw_start_line` and `raw_end_line` into the shared raw log.
pub fn split_parsed_report_by_session(report: ParsedCombatReport) -> Vec<ParsedCombatReport> {
    if report.fights.len() <= 1 {
        return vec![report];
    }

    const SESSION_GAP_MS: i64 = 2 * 60 * 60 * 1000; // 2 hours

    let mut buckets: Vec<Vec<FightDetailPayload>> = Vec::new();
    let mut cur_bucket: Vec<FightDetailPayload> = Vec::new();
    let mut cur_inst_id: u32 = 0;
    let mut cur_zone_low = String::new();
    let mut prev_end_ms: i64 = 0;

    for fight in report.fights.into_iter() {
        let f_inst = fight.summary.instance_id;
        let f_zone_low = fight.summary.zone_name.trim().to_ascii_lowercase();
        let f_start = fight.summary.start_offset_ms;
        let f_end = f_start + fight.summary.duration_ms as i64;

        let should_split = if cur_bucket.is_empty() {
            false
        } else {
            let time_gap = f_start - prev_end_ms > SESSION_GAP_MS;
            let inst_changed = if cur_inst_id > 0 && f_inst > 0 {
                cur_inst_id != f_inst
            } else if !cur_zone_low.is_empty() && !f_zone_low.is_empty() {
                cur_zone_low != f_zone_low
            } else {
                false
            };
            time_gap || inst_changed
        };

        if should_split {
            buckets.push(std::mem::take(&mut cur_bucket));
            cur_inst_id = 0;
            cur_zone_low.clear();
        }

        if cur_inst_id == 0 && f_inst > 0 {
            cur_inst_id = f_inst;
        }
        if cur_zone_low.is_empty() && !f_zone_low.is_empty() {
            cur_zone_low = f_zone_low;
        }
        prev_end_ms = f_end;
        cur_bucket.push(fight);
    }

    if !cur_bucket.is_empty() {
        buckets.push(cur_bucket);
    }

    // If all fights stayed in one session, reconstruct cleanly without changing title
    if buckets.len() <= 1 {
        let fights = buckets.into_iter().next().unwrap_or_default();
        return vec![ParsedCombatReport { fights, ..report }];
    }

    let base_title = report.title.trim().to_string();
    let base_zone = report.zone_name.trim().to_string();
    let has_custom_title = !base_title.is_empty()
        && !base_title.eq_ignore_ascii_case(&format!("{} Combat Log", base_zone))
        && !base_title.eq_ignore_ascii_case(&base_zone)
        && !base_title.to_ascii_lowercase().contains("combat log");

    let mut out = Vec::with_capacity(buckets.len());

    for mut session_fights in buckets {
        let session_zone = session_fights
            .iter()
            .find(|f| !f.summary.zone_name.trim().is_empty())
            .map(|f| f.summary.zone_name.trim().to_string())
            .unwrap_or_else(|| {
                if !base_zone.is_empty() {
                    base_zone.clone()
                } else {
                    "Raid / Dungeon".to_string()
                }
            });

        let first_offset_ms = session_fights
            .first()
            .map(|f| f.summary.start_offset_ms)
            .unwrap_or(0);
        let last_end_ms = session_fights
            .last()
            .map(|f| f.summary.start_offset_ms + f.summary.duration_ms as i64)
            .unwrap_or(first_offset_ms);
        let session_started_at = if report.started_at_unix > 0 {
            report.started_at_unix + (first_offset_ms / 1000)
        } else {
            0
        };
        let session_duration_ms = (last_end_ms - first_offset_ms).max(0) as u64;

        let mut boss_kills = 0u32;
        let mut wipes = 0u32;
        let mut part_map: HashMap<String, ReportParticipantSummary> = HashMap::new();

        for (idx, fight) in session_fights.iter_mut().enumerate() {
            fight.summary.fight_id = (idx + 1) as u32;
            fight.summary.start_offset_ms = (fight.summary.start_offset_ms - first_offset_ms).max(0);
            if fight.summary.zone_name.trim().is_empty() {
                fight.summary.zone_name = session_zone.clone();
            }
            if fight.summary.is_boss {
                if fight.summary.kill {
                    boss_kills += 1;
                } else {
                    wipes += 1;
                }
            }
            for p in &fight.players {
                let key = p.name.to_lowercase();
                let entry = part_map.entry(key).or_insert_with(|| ReportParticipantSummary {
                    name: p.name.clone(),
                    realm: p.realm.clone(),
                    faction: p.faction.clone(),
                    class_name: p.class_name.clone(),
                    spec_name: p.spec_name.clone(),
                    role: p.role.clone(),
                    avg_item_level: p.avg_item_level,
                    total_damage: 0,
                    total_healing: 0,
                    deaths: 0,
                });
                entry.total_damage = entry.total_damage.saturating_add(p.damage_done);
                entry.total_healing = entry.total_healing.saturating_add(p.healing_done);
                entry.deaths = entry.deaths.saturating_add(p.deaths);
                if entry.avg_item_level == 0 && p.avg_item_level > 0 {
                    entry.avg_item_level = p.avg_item_level;
                }
                if entry.faction.is_empty() && !p.faction.is_empty() {
                    entry.faction = p.faction.clone();
                }
                if entry.realm.is_empty() && !p.realm.is_empty() {
                    entry.realm = p.realm.clone();
                }
                if entry.class_name.eq_ignore_ascii_case("unknown")
                    && !p.class_name.eq_ignore_ascii_case("unknown")
                {
                    entry.class_name = p.class_name.clone();
                }
            }
        }

        let mut participants: Vec<ReportParticipantSummary> = part_map.into_values().collect();
        participants.sort_by(|a, b| b.total_damage.cmp(&a.total_damage));

        let session_title = if has_custom_title {
            format!("{} — {}", base_title, session_zone)
        } else {
            format!("{} Combat Log", session_zone)
        };

        out.push(ParsedCombatReport {
            title: session_title,
            flavor: report.flavor.clone(),
            realm: report.realm.clone(),
            region: report.region.clone(),
            zone_name: session_zone,
            started_at_unix: session_started_at,
            duration_ms: session_duration_ms,
            boss_kills,
            wipes,
            participants,
            fights: session_fights,
        });
    }

    out
}

// ============================================================================
// Streaming Cloud Raw Events Explorer Query
// ============================================================================

pub fn query_raw_log_events<R: BufRead>(
    reader: R,
    start_line: Option<u64>,
    end_line: Option<u64>,
    event_type: &str,
    actor_filter: &str,
    text_query: &str,
    offset: usize,
    limit: usize,
) -> RawEventsPage {
    let lim = limit.clamp(1, 400);
    let min_ln = start_line.filter(|l| *l > 0).unwrap_or(1);
    let max_ln = end_line.filter(|l| *l >= min_ln).unwrap_or(u64::MAX);
    let ev_cat = event_type.trim().to_ascii_lowercase();
    let actor_low = actor_filter.trim().to_ascii_lowercase();
    let q_low = text_query.trim().to_ascii_lowercase();

    let mut events = Vec::new();
    let mut total_matched = 0usize;
    let mut line_no = 0u64;

    for line_res in reader.lines() {
        let Ok(line) = line_res else { continue };
        line_no += 1;
        if line_no < min_ln {
            continue;
        }
        if line_no > max_ln {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !q_low.is_empty() && !trimmed.to_ascii_lowercase().contains(&q_low) {
            continue;
        }

        let Some((ts_str, csv_str)) = trimmed.split_once("  ").or_else(|| {
            let first_sp = trimmed.find(' ')?;
            let rest = &trimmed[first_sp + 1..];
            let second_sp = rest.find(' ')?;
            let cut = first_sp + 1 + second_sp;
            Some((&trimmed[..cut], trimmed[cut + 1..].trim_start()))
        }) else {
            continue;
        };

        let fields = split_csv_fields(csv_str);
        if fields.is_empty() {
            continue;
        }
        let subevent = fields[0];
        if subevent == "COMBAT_LOG_VERSION" || subevent == "COMBATANT_INFO" {
            continue;
        }

        if !ev_cat.is_empty() && ev_cat != "all" {
            let cat_ok = match ev_cat.as_str() {
                "damage" => subevent.ends_with("_DAMAGE") || subevent.ends_with("_MISSED"),
                "heal" => subevent.ends_with("_HEAL"),
                "cast" => subevent.starts_with("SPELL_CAST_"),
                "aura" => subevent.starts_with("SPELL_AURA_"),
                "interrupt" => {
                    subevent == "SPELL_INTERRUPT"
                        || subevent == "SPELL_DISPEL"
                        || subevent == "SPELL_STOLEN"
                }
                "death" => {
                    subevent == "UNIT_DIED"
                        || subevent == "PARTY_KILL"
                        || subevent.starts_with("ENCOUNTER_")
                }
                _ => true,
            };
            if !cat_ok {
                continue;
            }
        }

        let (src_name, dst_name, p_idx) = if subevent.starts_with("ENCOUNTER_") || subevent == "ZONE_CHANGE" {
            (
                String::new(),
                fields.get(2).copied().unwrap_or("").to_string(),
                1usize,
            )
        } else if fields.len() >= 7 {
            let has_rf = fields
                .get(5)
                .map(|f| {
                    f.starts_with("Player-")
                        || f.starts_with("Creature-")
                        || f.starts_with("Pet-")
                        || f.starts_with("Vehicle-")
                        || f.starts_with("GameObject-")
                        || f.starts_with("0x")
                        || *f == "0000000000000000"
                })
                .unwrap_or(false);
            let s_clean = split_name_realm(fields[2]).0;
            if has_rf && fields.len() >= 9 {
                (s_clean, split_name_realm(fields[6]).0, 9usize)
            } else {
                (s_clean, split_name_realm(fields[5]).0, 7usize)
            }
        } else {
            (String::new(), String::new(), 1usize)
        };

        if !actor_low.is_empty()
            && !src_name.to_ascii_lowercase().contains(&actor_low)
            && !dst_name.to_ascii_lowercase().contains(&actor_low)
        {
            continue;
        }

        total_matched += 1;
        if total_matched <= offset || events.len() >= lim {
            if events.len() >= lim && total_matched >= offset + lim + 5_000 {
                // Cap total scan count hint once page is full for huge unfiltered queries
                break;
            }
            continue;
        }

        let (spell_id, spell_name, amount, detail) = format_cleu_preview(subevent, &fields, p_idx);
        let short_ts = ts_str.split_whitespace().nth(1).unwrap_or(ts_str).to_string();

        events.push(CloudRawLogEvent {
            line_no,
            timestamp: short_ts,
            subevent: subevent.to_string(),
            source_name: if src_name == "nil" { String::new() } else { src_name },
            dest_name: if dst_name == "nil" { String::new() } else { dst_name },
            spell_id,
            spell_name,
            amount,
            detail,
            raw_line: trimmed.chars().take(360).collect(),
        });
    }

    RawEventsPage {
        has_raw_log: true,
        total_matched,
        offset,
        limit: lim,
        events,
    }
}

fn format_cleu_preview(
    subevent: &str,
    fields: &[&str],
    p_idx: usize,
) -> (u32, String, Option<u64>, String) {
    if subevent == "SWING_DAMAGE" {
        let idx = find_numeric_damage_offset(fields, p_idx);
        let amt = parse_u64(fields.get(idx));
        let crit = fields.get(idx + 6).map(|v| *v == "1").unwrap_or(false);
        return (
            1,
            "Melee".to_string(),
            Some(amt),
            format!("{}{}", amt, if crit { " (Crit)" } else { "" }),
        );
    }
    if subevent.ends_with("_DAMAGE") {
        let sid = parse_u32(fields.get(p_idx));
        let sname = fields.get(p_idx + 1).copied().unwrap_or("Attack").to_string();
        let idx = find_numeric_damage_offset(fields, p_idx + 3);
        let amt = parse_u64(fields.get(idx));
        let ok = parse_u64(fields.get(idx + 1));
        let crit = fields.get(idx + 6).map(|v| *v == "1").unwrap_or(false);
        let mut det = format!("{}", amt);
        if crit {
            det.push_str(" (Crit)");
        }
        if ok > 0 {
            det.push_str(&format!(" [{} overkill]", ok));
        }
        return (sid, sname, Some(amt), det);
    }
    if subevent.ends_with("_HEAL") {
        let sid = parse_u32(fields.get(p_idx));
        let sname = fields.get(p_idx + 1).copied().unwrap_or("Heal").to_string();
        let idx = find_numeric_damage_offset(fields, p_idx + 3);
        let raw = parse_u64(fields.get(idx));
        let oh = parse_u64(fields.get(idx + 1));
        let eff = raw.saturating_sub(oh.min(raw));
        let crit = fields.get(idx + 3).map(|v| *v == "1").unwrap_or(false);
        return (
            sid,
            sname,
            Some(eff),
            format!(
                "+{}{}{}",
                eff,
                if crit { " (Crit)" } else { "" },
                if oh > 0 {
                    format!(" ({} overheal)", oh)
                } else {
                    String::new()
                }
            ),
        );
    }
    if subevent.ends_with("_MISSED") {
        if subevent == "SWING_MISSED" {
            let m = fields.get(p_idx).copied().unwrap_or("MISS");
            return (1, "Melee".to_string(), None, m.to_string());
        }
        let sid = parse_u32(fields.get(p_idx));
        let sname = fields.get(p_idx + 1).copied().unwrap_or("Attack").to_string();
        let m = fields.get(p_idx + 3).copied().unwrap_or("MISS");
        return (sid, sname, None, m.to_string());
    }
    if subevent.starts_with("SPELL_") || subevent.starts_with("RANGE_") {
        let sid = parse_u32(fields.get(p_idx));
        let sname = fields.get(p_idx + 1).copied().unwrap_or("").to_string();
        let extra = fields.get(p_idx + 3).copied().unwrap_or("");
        return (sid, sname, None, extra.to_string());
    }
    if subevent.starts_with("ENCOUNTER_") {
        let ename = fields.get(2).copied().unwrap_or("").to_string();
        return (parse_u32(fields.get(1)), ename, None, subevent.to_string());
    }
    (0, String::new(), None, String::new())
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
