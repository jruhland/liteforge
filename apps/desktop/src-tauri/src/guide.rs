use crate::companion::parse_lua_global_table;
use crate::models::{
    GuideActiveQuestLive, GuideAudience, GuideCharacterRecord, GuideClassPlan, GuideCompanionLive,
    GuideDataset, GuideLevelTraining, GuidePersistedState, GuideQuestObjective, GuideRouteSettings,
    GuideSpecPlan, GuideStatePayload, GuideStep, LevelingPackFile, LevelingPackMeta,
    LevelingPackSummary, LevelingPacksState, WowClient,
};
use crate::store::Store;
use base64::Engine;
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use reqwest::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use walkdir::WalkDir;

const BUNDLED_GUIDE_JSON: &str = include_str!("../data/forever_guide.json");
const BUNDLED_GUIDE_30_60_JSON: &str = include_str!("../data/forever_guide_30_60.json");
const BUNDLED_CLASS_GUIDES_JSON: &str = include_str!("../data/forever_class_guides.json");
const LIVE_GUIDE_URL: &str = "https://rizzydoors.com/guide/guide.json";
const GUIDE_CACHE_FILENAME: &str = "forever_guide_cache.json";
const GUIDE_PROGRESS_FILENAME: &str = "guide_progress.json";
const LEVELING_PACKS_DIR: &str = "leveling_packs";
const LEVELING_PACKS_INDEX_FILE: &str = "index.json";
const LEVELING_PACK_PROGRESS_FILE: &str = "pack_progress.json";
pub const BUILTIN_LEVELING_PACK_ID: &str = "builtin-forever-1-60";
pub const BUILTIN_LEVELING_PACK_NAME: &str = "Official WoW Forever Horde 1–60";
const HISTORY_LIMIT: usize = 100;
const MAX_CHARACTERS: usize = 100;

pub const RACES: &[&str] = &["tauren", "orc", "troll", "undead", "skyborne"];
pub const CLASSES: &[&str] = &[
    "druid", "hunter", "mage", "paladin", "priest", "rogue", "shaman", "warlock", "warrior",
];
pub const STARTS: &[&str] = &["tauren", "durotar"];

pub fn class_available_for_horde_race(race: &str, cls: &str) -> bool {
    match race {
        "skyborne" => matches!(cls, "druid" | "hunter" | "rogue" | "shaman" | "warrior"),
        _ => class_available_for_race(race, cls),
    }
}

pub fn class_available_for_race(race: &str, cls: &str) -> bool {
    match race {
        "tauren" => matches!(cls, "druid" | "hunter" | "shaman" | "warrior"),
        "orc" => matches!(
            cls,
            "hunter" | "mage" | "rogue" | "shaman" | "warlock" | "warrior"
        ),
        "troll" => matches!(
            cls,
            "hunter" | "mage" | "priest" | "rogue" | "shaman" | "warlock" | "warrior"
        ),
        "undead" => matches!(
            cls,
            "mage" | "paladin" | "priest" | "rogue" | "warlock" | "warrior"
        ),
        "skyborne" => matches!(
            cls,
            "druid" | "hunter" | "mage" | "rogue" | "shaman" | "warrior"
        ),
        "human" => matches!(
            cls,
            "hunter" | "mage" | "paladin" | "priest" | "rogue" | "warlock" | "warrior"
        ),
        "dwarf" => matches!(
            cls,
            "hunter" | "mage" | "paladin" | "priest" | "rogue" | "shaman" | "warlock" | "warrior"
        ),
        "nightelf" => matches!(
            cls,
            "druid" | "hunter" | "mage" | "priest" | "rogue" | "warrior"
        ),
        "gnome" => matches!(
            cls,
            "hunter" | "mage" | "priest" | "rogue" | "warlock" | "warrior"
        ),
        _ => false,
    }
}

pub fn route_ready(settings: Option<&GuideRouteSettings>) -> bool {
    let Some(s) = settings else {
        return false;
    };
    if !class_available_for_race(&s.race, &s.class_name) {
        return false;
    }
    if matches!(s.race.as_str(), "human" | "dwarf" | "nightelf" | "gnome") {
        !s.start.trim().is_empty()
    } else if s.race == "skyborne" {
        if s.class_name == "mage" {
            !s.start.trim().is_empty()
        } else {
            STARTS.contains(&s.start.as_str())
                || matches!(s.start.as_str(), "elwynn" | "dunmorogh" | "teldrassil")
        }
    } else {
        STARTS.contains(&s.start.as_str())
    }
}

pub fn route_leg(start: &str) -> &str {
    match start {
        "tauren" => "mulgore",
        "durotar" => "durotar",
        other if !other.is_empty() => other,
        _ => "durotar",
    }
}

pub fn default_spec_for_class(cls: &str) -> &'static str {
    match cls {
        "druid" => "feral",
        "hunter" => "bm",
        "mage" => "frost",
        "paladin" => "ret",
        "priest" => "shadow",
        "rogue" => "combat",
        "shaman" => "enhancement",
        "warlock" => "affliction",
        "warrior" => "arms",
        _ => "",
    }
}

pub fn normalize_spec_for_class(cls: &str, spec: &str) -> &'static str {
    match cls {
        "warrior" => {
            if spec == "prot" {
                "prot"
            } else {
                "arms"
            }
        }
        "paladin" => {
            if spec == "prot" {
                "prot"
            } else {
                "ret"
            }
        }
        other => default_spec_for_class(other),
    }
}

pub fn spec_valid_for_class(cls: &str, spec: &str) -> bool {
    if spec.is_empty() {
        return true;
    }
    match cls {
        "warrior" => matches!(spec, "arms" | "prot"),
        "paladin" => matches!(spec, "ret" | "prot"),
        other => spec == default_spec_for_class(other),
    }
}

pub fn bundled_class_guides() -> &'static [GuideClassPlan] {
    static CACHE: OnceLock<Vec<GuideClassPlan>> = OnceLock::new();
    CACHE.get_or_init(|| {
        serde_json::from_str(BUNDLED_CLASS_GUIDES_JSON)
            .expect("bundled forever_class_guides.json must be valid")
    })
}

pub fn spec_plan_for<'a>(cls: &str, spec: &str) -> Option<&'a GuideSpecPlan> {
    let eff = normalize_spec_for_class(cls, spec);
    let cg = bundled_class_guides()
        .iter()
        .find(|c| c.class_name == cls)?;
    cg.specs
        .iter()
        .find(|s| s.id == eff)
        .or_else(|| cg.specs.first())
}

pub fn training_for_spec_level<'a>(
    cls: &str,
    spec: &str,
    level: u32,
) -> Option<&'a GuideLevelTraining> {
    spec_plan_for(cls, spec)?.training.iter().find(|t| t.level == level)
}

pub fn matches_audience(audience: Option<&GuideAudience>, settings: &GuideRouteSettings) -> bool {
    let Some(aud) = audience else {
        return true;
    };
    if let Some(any_of) = &aud.any_of {
        return any_of
            .iter()
            .any(|rule| matches_audience(Some(rule), settings));
    }
    let leg = route_leg(&settings.start);
    let eff_spec = normalize_spec_for_class(&settings.class_name, &settings.spec);
    aud.starts
        .as_ref()
        .map_or(true, |v| v.iter().any(|x| x == &settings.start))
        && aud
            .legs
            .as_ref()
            .map_or(true, |v| v.iter().any(|x| x == leg))
        && aud
            .races
            .as_ref()
            .map_or(true, |v| v.iter().any(|x| x == &settings.race))
        && aud
            .classes
            .as_ref()
            .map_or(true, |v| v.iter().any(|x| x == &settings.class_name))
        && aud
            .specs
            .as_ref()
            .map_or(true, |v| v.iter().any(|x| x == eff_spec))
        && aud
            .exclude_classes
            .as_ref()
            .map_or(true, |v| !v.iter().any(|x| x == &settings.class_name))
}

pub fn applicable_steps<'a>(
    settings: Option<&GuideRouteSettings>,
    steps: &'a [GuideStep],
) -> Vec<&'a GuideStep> {
    if !route_ready(settings) {
        return Vec::new();
    }
    let s = settings.unwrap();
    let mut selected: Vec<&'a GuideStep> = steps
        .iter()
        .filter(|step| matches_audience(step.audience.as_ref(), s))
        .collect();

    // orderAfter topological placements
    let mut placements: HashMap<String, String> = HashMap::new();
    let mut placement_keys: Vec<String> = Vec::new();
    for step in &selected {
        if let Some(rules) = &step.order_after {
            if let Some(rule) = rules
                .iter()
                .find(|r| matches_audience(r.audience.as_ref(), s))
            {
                placements.insert(step.id.clone(), rule.step_id.clone());
                placement_keys.push(step.id.clone());
            }
        }
    }

    let mut placed: HashSet<String> = HashSet::new();
    let mut visiting: HashSet<String> = HashSet::new();

    fn place<'a>(
        id: &str,
        placements: &HashMap<String, String>,
        placed: &mut HashSet<String>,
        visiting: &mut HashSet<String>,
        selected: &mut Vec<&'a GuideStep>,
    ) {
        if placed.contains(id) || !placements.contains_key(id) {
            return;
        }
        if visiting.contains(id) {
            return;
        }
        visiting.insert(id.to_string());
        let anchor = placements[id].clone();
        place(&anchor, placements, placed, visiting, selected);
        if let Some(step_pos) = selected.iter().position(|st| st.id == id) {
            if selected.iter().any(|st| st.id == anchor) {
                let step = selected.remove(step_pos);
                if let Some(anchor_pos) = selected.iter().position(|st| st.id == anchor) {
                    selected.insert(anchor_pos + 1, step);
                } else {
                    selected.push(step);
                }
            }
        }
        visiting.remove(id);
        placed.insert(id.to_string());
    }

    for id in &placement_keys {
        place(
            id,
            &placements,
            &mut placed,
            &mut visiting,
            &mut selected,
        );
    }

    // orderBefore utility placements
    let before_ids: Vec<(String, String)> = selected
        .iter()
        .filter_map(|step| {
            step.order_before
                .as_ref()
                .map(|b| (step.id.clone(), b.clone()))
        })
        .collect();
    for (id, anchor) in before_ids {
        if id == anchor || !selected.iter().any(|st| st.id == anchor) {
            continue;
        }
        if let Some(pos) = selected.iter().position(|st| st.id == id) {
            let step = selected.remove(pos);
            if let Some(anchor_pos) = selected.iter().position(|st| st.id == anchor) {
                selected.insert(anchor_pos, step);
            } else {
                selected.push(step);
            }
        }
    }

    selected
}

pub fn step_status<'a>(
    progress: &'a HashMap<String, String>,
    step: &GuideStep,
) -> Option<&'a str> {
    if let Some(v) = progress.get(&step.id) {
        return if v.is_empty() { None } else { Some(v.as_str()) };
    }
    if step.quest_tracking.is_some() {
        if let Some(before) = &step.order_before {
            if let Some(st) = progress.get(before) {
                if st == "done" || st == "skipped" {
                    return Some(st.as_str());
                }
            }
        }
    }
    if let Some(from) = &step.completion_from {
        if !from.is_empty() {
            let statuses: Vec<Option<&str>> = from
                .iter()
                .map(|id| progress.get(id).map(|s| s.as_str()).filter(|s| !s.is_empty()))
                .collect();
            if statuses.iter().any(|s| s.is_none()) {
                return None;
            }
            if statuses.iter().any(|s| *s == Some("deferred")) {
                return Some("deferred");
            }
            return if statuses.iter().all(|s| *s == Some("done")) {
                Some("done")
            } else {
                Some("skipped")
            };
        }
    }
    None
}

fn extract_quest_id_from_url(url: &str) -> Option<u32> {
    let idx = url.find("quest=")?;
    let rest = &url[idx + 6..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().filter(|v| *v > 0)
}

fn normalize_quest_title(raw: &str) -> String {
    let cleaned = raw
        .replace(['’', '‘'], "'")
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let base = if let Some(idx) = cleaned.find(" — ") {
        &cleaned[..idx]
    } else {
        cleaned.as_str()
    };
    base.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_quest_part_suffix(norm_title: &str) -> &str {
    if let Some(open) = norm_title.rfind(" (") {
        if norm_title.ends_with(')') && norm_title[open + 2..norm_title.len() - 1].contains('/') {
            return norm_title[..open].trim();
        }
    }
    norm_title
}

fn extract_quest_title_from_step_text(category: &str, text: &str) -> Option<String> {
    let norm = text.replace(['’', '‘'], "'");
    let lower = norm.to_ascii_lowercase();
    match category {
        "accept" => {
            let pos = lower.find("accept ")?;
            let after = norm[pos + "accept ".len()..].trim();
            let after_lower = after.to_ascii_lowercase();
            let end = [" from ", " by ", " at ", " on the ", " in ", " ("]
                .iter()
                .filter_map(|delim| after_lower.find(delim))
                .min()
                .unwrap_or_else(|| after.find('.').unwrap_or(after.len()));
            let title = normalize_quest_title(&after[..end]);
            (!title.is_empty()).then_some(title)
        }
        "turn-in" => {
            let pos = lower.find("turn in ")?;
            let after = norm[pos + "turn in ".len()..].trim();
            let after_lower = after.to_ascii_lowercase();
            let end = [" to ", " at ", " in ", " for ", " ("]
                .iter()
                .filter_map(|delim| after_lower.find(delim))
                .min()
                .unwrap_or_else(|| after.find('.').unwrap_or(after.len()));
            let title = normalize_quest_title(&after[..end]);
            (!title.is_empty()).then_some(title)
        }
        _ => None,
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundledGuideExpansion {
    chapters: Vec<crate::models::GuideChapter>,
    paths: Vec<crate::models::GuidePath>,
    steps: Vec<GuideStep>,
}

fn parse_number_after_prefix(haystack_lower: &str, prefix: &str) -> Option<u32> {
    let idx = haystack_lower.find(prefix)?;
    let after = &haystack_lower[idx + prefix.len()..];
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().filter(|lvl| *lvl >= 1 && *lvl <= 60)
}

pub fn parse_train_level_requirement(step: &GuideStep) -> Option<u32> {
    let lower = step.text.to_ascii_lowercase();
    parse_number_after_prefix(&lower, "train level ")
        .or_else(|| {
            if step.category == "train" {
                parse_number_after_prefix(&step.section.to_ascii_lowercase(), "level ")
            } else {
                None
            }
        })
}

fn infer_explicit_step_level(step: &GuideStep) -> Option<u32> {
    if let Some(lvl) = step.target_level {
        if (1..=60).contains(&lvl) {
            return Some(lvl);
        }
    }
    let lower_txt = step.text.to_ascii_lowercase();
    let lower_sec = step.section.to_ascii_lowercase();
    if let Some(lvl) = parse_number_after_prefix(&lower_txt, "train level ")
        .or_else(|| parse_number_after_prefix(&lower_txt, "reach level "))
        .or_else(|| parse_number_after_prefix(&lower_sec, "level "))
    {
        return Some(lvl);
    }
    match step.path.as_deref() {
        Some("dungeon-rfc") => Some(15),
        Some("dungeon-rol") => Some(19),
        Some("dungeon-wc") => Some(20),
        Some("dungeon-sfk") => Some(22),
        Some("dungeon-bfd") => Some(29),
        _ => None,
    }
}

fn infer_step_is_essential(step: &GuideStep) -> bool {
    if step.essential == Some(true) {
        return true;
    }
    let lower_txt = step.text.to_ascii_lowercase();
    if matches!(step.category.as_str(), "travel" | "note") && lower_txt.contains("flight path") {
        return true;
    }
    if step
        .locations
        .as_ref()
        .map_or(false, |locs| locs.iter().any(|l| l.essential == Some(true)))
    {
        return true;
    }
    // Single-class quests (Bear Form, Tame Beast, Voidwalker, Succubus, Stances, Totems, Redemption, Poisons)
    if matches!(step.category.as_str(), "accept" | "objectives" | "turn-in") {
        if let Some(classes) = step.audience.as_ref().and_then(|a| a.classes.as_ref()) {
            if classes.len() == 1 {
                return true;
            }
        }
    }
    false
}

fn enrich_dataset(mut ds: GuideDataset) -> GuideDataset {
    // Pass 0: Attach opinionated 1-60 class/spec plans and merge bundled 30-60 expansion
    // (Strip any older cached s1-3xxx+ expansion steps first so cache reloads always use latest 30-60)
    let expansion: BundledGuideExpansion = serde_json::from_str(BUNDLED_GUIDE_30_60_JSON)
        .expect("bundled forever_guide_30_60.json must be valid");
    let exp_step_ids: HashSet<&str> = expansion.steps.iter().map(|s| s.id.as_str()).collect();
    let exp_ch_ids: HashSet<&str> = expansion.chapters.iter().map(|c| c.id.as_str()).collect();
    let exp_path_ids: HashSet<&str> = expansion.paths.iter().map(|p| p.id.as_str()).collect();

    ds.steps
        .retain(|s| !exp_step_ids.contains(s.id.as_str()) && !s.id.starts_with("s1-3"));
    ds.chapters.retain(|c| !exp_ch_ids.contains(c.id.as_str()));
    ds.paths.retain(|p| {
        !exp_path_ids.contains(p.id.as_str()) && p.id != "dungeon-forever-endgame"
    });

    ds.chapters.extend(expansion.chapters);
    ds.paths.extend(expansion.paths);
    ds.steps.extend(expansion.steps);
    ds.class_guides = bundled_class_guides().to_vec();
    if ds.title.contains("1-30") || ds.title.contains("1–30") || !ds.title.contains("60") {
        ds.title = "WoW Forever Horde 1–60 Leveling Guide".to_string();
    }

    enrich_dataset_passes(ds)
}

/// Enriches a user-authored or community-downloaded Leveling Pack without forcefully
/// appending the built-in 30-60 steps on top of the author's custom route.
pub fn enrich_custom_dataset(mut ds: GuideDataset) -> GuideDataset {
    if ds.class_guides.is_empty() {
        ds.class_guides = bundled_class_guides().to_vec();
    }
    enrich_dataset_passes(ds)
}

fn enrich_dataset_passes(mut ds: GuideDataset) -> GuideDataset {
    // Pass 1: Extract questId from questObjectives[*].sourceUrl
    for step in &mut ds.steps {
        if let Some(objs) = &mut step.quest_objectives {
            for obj in objs {
                if obj.quest_id.is_none() {
                    if let Some(url) = &obj.source_url {
                        obj.quest_id = extract_quest_id_from_url(url);
                    }
                }
            }
        }
    }

    // Pass 2: Extract questId from locations[*].sourceUrl for quest steps missing questId
    // (e.g., Mulgore/Tauren steps s1-0001, s1-0003, s1-0017, s1-0020, etc.)
    for step in &mut ds.steps {
        if !matches!(step.category.as_str(), "accept" | "turn-in" | "objectives") {
            continue;
        }
        let has_step_qid = step.quest_id.is_some()
            || step.quest_ids.as_ref().map_or(false, |v| !v.is_empty());
        let has_obj_qid = step
            .quest_objectives
            .as_ref()
            .map_or(false, |objs| {
                objs.iter()
                    .any(|o| o.action != "progress" && o.quest_id.is_some())
            });
        if has_step_qid || has_obj_qid {
            continue;
        }

        if let Some(locs) = &step.locations {
            let expected_purpose = match step.category.as_str() {
                "accept" => "pick up",
                "turn-in" => "turn in",
                _ => "objective location",
            };
            let mut found: Vec<u32> = Vec::new();
            for loc in locs {
                let purpose = loc.purpose.as_deref().unwrap_or("").to_ascii_lowercase();
                if purpose == expected_purpose {
                    if let Some(q) = loc.source_url.as_deref().and_then(extract_quest_id_from_url) {
                        if !found.contains(&q) {
                            found.push(q);
                        }
                    }
                }
            }
            if found.is_empty() {
                for loc in locs {
                    let purpose = loc.purpose.as_deref().unwrap_or("").to_ascii_lowercase();
                    if purpose == "progress location" {
                        continue;
                    }
                    if let Some(q) = loc.source_url.as_deref().and_then(extract_quest_id_from_url) {
                        if !found.contains(&q) {
                            found.push(q);
                        }
                    }
                }
            }
            if found.len() == 1 {
                step.quest_id = Some(found[0]);
                if let Some(objs) = &mut step.quest_objectives {
                    let non_prog: Vec<&mut GuideQuestObjective> = objs
                        .iter_mut()
                        .filter(|o| o.action != "progress" && o.quest_id.is_none())
                        .collect();
                    if non_prog.len() == 1 {
                        non_prog.into_iter().next().unwrap().quest_id = Some(found[0]);
                    }
                }
            } else if found.len() > 1 {
                step.quest_ids = Some(found);
            }
        }
    }

    // Pass 3: Build unambiguous quest-title -> questId dictionary across all steps
    let mut title_map: HashMap<String, Option<u32>> = HashMap::new();
    let mut register_title = |raw_title: &str, qid: u32| {
        if qid == 0 {
            return;
        }
        let norm = normalize_quest_title(raw_title);
        if norm.is_empty() {
            return;
        }
        for key in [norm.clone(), strip_quest_part_suffix(&norm).to_string()] {
            if key.is_empty() {
                continue;
            }
            title_map
                .entry(key)
                .and_modify(|cur| {
                    if *cur != Some(qid) {
                        *cur = None;
                    }
                })
                .or_insert(Some(qid));
        }
    };

    for step in &ds.steps {
        if let Some(objs) = &step.quest_objectives {
            for obj in objs {
                if let Some(qid) = obj.quest_id {
                    register_title(&obj.quest, qid);
                }
            }
        }
        let single_qid = step.quest_id.or_else(|| {
            step.quest_ids
                .as_ref()
                .filter(|v| v.len() == 1)
                .map(|v| v[0])
        });
        if let Some(qid) = single_qid {
            if let Some(title) = extract_quest_title_from_step_text(&step.category, &step.text) {
                register_title(&title, qid);
            }
        }
    }

    // Pass 4: Backfill any remaining quest objectives or accept/turn-in steps by quest title
    for step in &mut ds.steps {
        if let Some(objs) = &mut step.quest_objectives {
            for obj in objs {
                if obj.quest_id.is_none() {
                    let norm = normalize_quest_title(&obj.quest);
                    if let Some(Some(qid)) = title_map
                        .get(&norm)
                        .or_else(|| title_map.get(strip_quest_part_suffix(&norm)))
                    {
                        obj.quest_id = Some(*qid);
                    }
                }
            }
        }
        let has_step_qid = step.quest_id.is_some()
            || step.quest_ids.as_ref().map_or(false, |v| !v.is_empty());
        if !has_step_qid && matches!(step.category.as_str(), "accept" | "turn-in") {
            if let Some(title) = extract_quest_title_from_step_text(&step.category, &step.text) {
                if let Some(Some(qid)) = title_map
                    .get(&title)
                    .or_else(|| title_map.get(strip_quest_part_suffix(&title)))
                {
                    step.quest_id = Some(*qid);
                }
            }
        }
    }

    // Pass 5: Annotate target_level (1..=60) and essential flags across all 1-60 steps
    for step in &mut ds.steps {
        if step.target_level.is_none() {
            step.target_level = infer_explicit_step_level(step);
        }
        if infer_step_is_essential(step) {
            step.essential = Some(true);
        }
    }

    let mut inferred_lvls: HashMap<String, u32> = HashMap::new();
    for &race in RACES {
        for &cls in CLASSES {
            if !class_available_for_race(race, cls) {
                continue;
            }
            for &start in STARTS {
                let probe = GuideRouteSettings {
                    race: race.to_string(),
                    class_name: cls.to_string(),
                    start: start.to_string(),
                    spec: default_spec_for_class(cls).to_string(),
                };
                let route = applicable_steps(Some(&probe), &ds.steps);
                let mut cur_lvl = 1u32;
                for st in route {
                    if let Some(explicit) = st.target_level {
                        if explicit >= cur_lvl || st.path.is_none() {
                            cur_lvl = cur_lvl.max(explicit);
                        }
                    }
                    inferred_lvls
                        .entry(st.id.clone())
                        .and_modify(|prev| *prev = (*prev).max(cur_lvl))
                        .or_insert(cur_lvl);
                }
            }
        }
    }

    let mut fallback_lvl = 1u32;
    for step in &mut ds.steps {
        if let Some(l) = step.target_level.or_else(|| inferred_lvls.get(&step.id).copied()) {
            fallback_lvl = l;
            step.target_level = Some(l);
        } else {
            step.target_level = Some(fallback_lvl);
        }
    }

    ds
}

fn step_progress_only_quest_ids(
    step: &GuideStep,
    settings: Option<&GuideRouteSettings>,
) -> HashSet<u32> {
    let Some(objs) = &step.quest_objectives else {
        return HashSet::new();
    };
    let mut non_progress = HashSet::new();
    let mut progress = HashSet::new();
    for o in objs {
        if let Some(s) = settings {
            if !matches_audience(o.audience.as_ref(), s) {
                continue;
            }
        }
        let qid = o
            .quest_id
            .or_else(|| o.source_url.as_deref().and_then(extract_quest_id_from_url));
        if let Some(q) = qid {
            if o.action == "progress" {
                progress.insert(q);
            } else {
                non_progress.insert(q);
            }
        }
    }
    progress.retain(|q| !non_progress.contains(q));
    progress
}

fn step_required_quest_ids(step: &GuideStep, settings: &GuideRouteSettings) -> Vec<u32> {
    let mut ids: Vec<u32> = Vec::new();
    let prog_only = if step.category == "objectives" {
        step_progress_only_quest_ids(step, Some(settings))
    } else {
        HashSet::new()
    };
    let mut push_unique = |q: u32| {
        if q > 0 && !prog_only.contains(&q) && !ids.contains(&q) {
            ids.push(q);
        }
    };
    if let Some(q) = step.quest_id {
        push_unique(q);
    }
    if let Some(qs) = &step.quest_ids {
        for &q in qs {
            push_unique(q);
        }
    }
    if let Some(objs) = &step.quest_objectives {
        for o in objs
            .iter()
            .filter(|o| o.action != "progress" && matches_audience(o.audience.as_ref(), settings))
        {
            if let Some(q) = o
                .quest_id
                .or_else(|| o.source_url.as_deref().and_then(extract_quest_id_from_url))
            {
                push_unique(q);
            }
        }
    }
    ids
}

fn parse_reach_level_requirement(step: &GuideStep) -> Option<u32> {
    let lower = step.text.to_ascii_lowercase();
    let idx = lower.find("reach level ")?;
    let after = &lower[idx + "reach level ".len()..];
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().filter(|lvl| *lvl > 1 && *lvl <= 60)
}

fn parse_hearthstone_bind_target(step: &GuideStep) -> Option<String> {
    let lower = step.text.to_ascii_lowercase();
    let idx = lower.find("set your hearthstone to ")?;
    let after = &lower[idx + "set your hearthstone to ".len()..];
    let end = after.find(['.', ',', ';']).unwrap_or(after.len());
    let target = after[..end].trim().to_string();
    (!target.is_empty()).then_some(target)
}

fn is_clause_fulfilled(clause: &str) -> bool {
    // Matches WoW leaderboard counts like "8/8 Mindless Zombie" or "Samuel's Remains: 1/1"
    for tok in clause.split(|c: char| c.is_whitespace() || c == ':' || c == '(' || c == ')') {
        if let Some((a, b)) = tok.split_once('/') {
            if let (Ok(got), Ok(req)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if req > 0 {
                    return got >= req;
                }
            }
        }
    }
    false
}

fn partial_objective_satisfied(
    obj: &GuideQuestObjective,
    active_info: Option<&GuideActiveQuestLive>,
) -> bool {
    let Some(info) = active_info else {
        return false;
    };
    if info.complete {
        return true;
    }
    let Some(text) = info.objectives_text.as_deref() else {
        return false;
    };
    let clauses: Vec<String> = text
        .split(';')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if clauses.is_empty() {
        return false;
    }

    const STOP_WORDS: &[&str] = &[
        "kill", "loot", "collect", "gather", "find", "from", "near", "around", "inside",
        "outside", "north", "south", "east", "west", "northern", "southern", "eastern",
        "western", "during", "first", "loop", "with", "then", "into", "their", "your",
    ];
    let mut matched_groups = 0usize;
    for req in &obj.requirements {
        for sub in req.to_ascii_lowercase().split(" and ") {
            let mut kws: Vec<String> = Vec::new();
            for word in sub
                .replace(['’', '\''], "")
                .split(|c: char| !c.is_ascii_alphabetic())
            {
                let stem = word
                    .strip_suffix("es")
                    .or_else(|| word.strip_suffix('s'))
                    .unwrap_or(word);
                if stem.len() >= 4
                    && !STOP_WORDS.contains(&word)
                    && !STOP_WORDS.contains(&stem)
                    && !kws.iter().any(|x| x == stem)
                {
                    kws.push(stem.to_string());
                }
            }
            if kws.is_empty() {
                continue;
            }
            let matching_clauses: Vec<&String> = clauses
                .iter()
                .filter(|cl| kws.iter().any(|kw| cl.contains(kw.as_str())))
                .collect();
            if !matching_clauses.is_empty() {
                matched_groups += 1;
                if !matching_clauses.into_iter().any(|cl| is_clause_fulfilled(cl)) {
                    return false;
                }
            }
        }
    }
    matched_groups > 0
}

fn normalize_wow_race(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "tauren" => Some("tauren"),
        "orc" => Some("orc"),
        "troll" => Some("troll"),
        "undead" | "scourge" | "forsaken" => Some("undead"),
        "skyborne" => Some("skyborne"),
        "human" => Some("human"),
        "dwarf" => Some("dwarf"),
        "nightelf" | "night elf" => Some("nightelf"),
        "gnome" => Some("gnome"),
        _ => None,
    }
}

fn normalize_wow_class(raw: &str) -> Option<&'static str> {
    let lower = raw.trim().to_ascii_lowercase();
    CLASSES.iter().copied().find(|c| *c == lower)
}

fn unique_race_for_class(cls: &str) -> Option<&'static str> {
    let matching: Vec<&str> = RACES
        .iter()
        .copied()
        .filter(|r| class_available_for_race(r, cls))
        .collect();
    (matching.len() == 1).then(|| matching[0])
}

fn infer_best_route_settings(
    live: &GuideCompanionLive,
    existing: Option<&GuideRouteSettings>,
    all_steps: &[GuideStep],
) -> Option<GuideRouteSettings> {
    let detected_cls = normalize_wow_class(&live.class_file);
    let race_opt = existing
        .map(|s| s.race.as_str())
        .filter(|r| RACES.contains(r))
        .map(|s| s.to_string())
        .or_else(|| {
            live.race_key
                .as_deref()
                .and_then(normalize_wow_race)
                .map(|s| s.to_string())
        })
        .or_else(|| {
            detected_cls
                .and_then(unique_race_for_class)
                .map(|s| s.to_string())
        });

    let Some(race) = race_opt else {
        // Pre-populate class from addon telemetry even before race is detected so setup takes 1 click
        if let Some(cls) = detected_cls {
            let ex_cls = existing.map(|s| s.class_name.as_str()).unwrap_or("");
            if ex_cls.is_empty() {
                return Some(GuideRouteSettings {
                    race: String::new(),
                    class_name: cls.to_string(),
                    start: String::new(),
                    spec: default_spec_for_class(cls).to_string(),
                });
            }
        }
        return None;
    };

    let cls = existing
        .map(|s| s.class_name.as_str())
        .filter(|c| class_available_for_race(&race, c))
        .map(|s| s.to_string())
        .or_else(|| {
            detected_cls
                .filter(|c| class_available_for_race(&race, c))
                .map(|s| s.to_string())
        })?;

    let existing_spec = existing.map(|s| s.spec.as_str()).unwrap_or("");
    let spec = normalize_spec_for_class(&cls, existing_spec).to_string();

    if let Some(ex) = existing {
        if STARTS.contains(&ex.start.as_str()) {
            return Some(GuideRouteSettings {
                race,
                class_name: cls,
                start: ex.start.clone(),
                spec,
            });
        }
    }

    // Infer Mulgore vs Durotar continuation from completed/active quests on each leg
    let known_quests: HashSet<u32> = live
        .completed_quest_ids
        .iter()
        .copied()
        .chain(live.active_quests.iter().map(|a| a.quest_id))
        .collect();

    let mut mulgore_score = 0usize;
    let mut durotar_score = 0usize;
    if !known_quests.is_empty() {
        let probe_m = GuideRouteSettings {
            race: race.clone(),
            class_name: cls.clone(),
            start: "tauren".to_string(),
            spec: spec.clone(),
        };
        let probe_d = GuideRouteSettings {
            race: race.clone(),
            class_name: cls.clone(),
            start: "durotar".to_string(),
            spec: spec.clone(),
        };
        let m_steps: HashSet<u32> = applicable_steps(Some(&probe_m), all_steps)
            .into_iter()
            .flat_map(|st| step_required_quest_ids(st, &probe_m))
            .collect();
        let d_steps: HashSet<u32> = applicable_steps(Some(&probe_d), all_steps)
            .into_iter()
            .flat_map(|st| step_required_quest_ids(st, &probe_d))
            .collect();

        for &q in &known_quests {
            let in_m = m_steps.contains(&q);
            let in_d = d_steps.contains(&q);
            if in_m && !in_d {
                mulgore_score += 1;
            } else if in_d && !in_m {
                durotar_score += 1;
            }
        }
    }

    let start = if mulgore_score > durotar_score {
        "tauren"
    } else if durotar_score > mulgore_score {
        "durotar"
    } else if race == "tauren" || race == "skyborne" {
        "tauren"
    } else {
        "durotar"
    };

    Some(GuideRouteSettings {
        race,
        class_name: cls,
        start: start.to_string(),
        spec,
    })
}

/// Dynamic Level-Aware Catch-Up Engine:
/// Fast-forwards outleveled filler steps (e.g. after grinding 2+ levels in a dungeon)
/// while preserving quests currently in the player's quest log, essential unlocks
/// (Flight Paths, Class Quests, Raid Attunements), and the most recent essential skill training milestone.
pub fn apply_level_catch_up(
    rec: &mut GuideCharacterRecord,
    player_level: u32,
    live: Option<&GuideCompanionLive>,
    all_steps: &[GuideStep],
) -> usize {
    if !route_ready(rec.settings.as_ref()) || player_level < 3 {
        return 0;
    }
    let settings = rec.settings.as_ref().unwrap().clone();
    let eff_spec = normalize_spec_for_class(&settings.class_name, &settings.spec);
    let route = applicable_steps(Some(&settings), all_steps);
    if route.is_empty() {
        return 0;
    }

    let Some(first_pending_idx) = route
        .iter()
        .position(|st| step_status(&rec.progress, st).is_none())
    else {
        return 0;
    };
    let first_lvl = route[first_pending_idx].target_level.unwrap_or(1);
    if player_level < first_lvl + 2 {
        return 0;
    }

    let cutoff_level = player_level.saturating_sub(1);
    let anchor_idx = route
        .iter()
        .position(|st| st.path.is_none() && st.target_level.unwrap_or(1) >= cutoff_level)
        .unwrap_or(route.len());
    if anchor_idx <= first_pending_idx {
        return 0;
    }

    let completed: HashSet<u32> = live
        .map(|l| l.completed_quest_ids.iter().copied().collect())
        .unwrap_or_default();
    let active_qids: HashSet<u32> = live
        .map(|l| l.active_quests.iter().map(|a| a.quest_id).collect())
        .unwrap_or_default();

    // Preserve the single most recent uncompleted "essential" class training step <= player_level
    let mut latest_essential_train_idx: Option<usize> = None;
    for (idx, st) in route.iter().enumerate().take(anchor_idx) {
        if st.category == "train" && step_status(&rec.progress, st).is_none() {
            if let Some(tl) = parse_train_level_requirement(st) {
                if tl <= player_level
                    && training_for_spec_level(&settings.class_name, eff_spec, tl)
                        .map(|t| t.priority.as_str())
                        == Some("essential")
                {
                    latest_essential_train_idx = Some(idx);
                }
            }
        }
    }

    let mut changed = 0usize;
    for (idx, step) in route.iter().enumerate().take(anchor_idx) {
        if step_status(&rec.progress, step).is_some() {
            continue;
        }
        if Some(idx) == latest_essential_train_idx {
            continue;
        }
        let req_qids = step_required_quest_ids(step, &settings);
        if !req_qids.is_empty() {
            if req_qids.iter().all(|q| completed.contains(q)) {
                rec.progress.insert(step.id.clone(), "done".to_string());
                changed += 1;
                continue;
            }
            if req_qids.iter().any(|q| active_qids.contains(q)) {
                // Player currently holds this quest in their quest log — never pull the rug out!
                continue;
            }
        }
        if step.essential == Some(true) {
            let st_lvl = step.target_level.unwrap_or(1);
            let is_fp = step.text.to_ascii_lowercase().contains("flight path");
            if is_fp && st_lvl + 8 < player_level {
                // Move ancient unvisited low-level flight paths to 'Do Later' so high-level chars aren't stranded
                rec.progress.insert(step.id.clone(), "deferred".to_string());
                changed += 1;
            }
            continue;
        }

        rec.progress.insert(step.id.clone(), "skipped".to_string());
        changed += 1;
    }

    changed
}

/// Applies server-authoritative quest & level completion + frontier catch-up onto a character's progress.
/// Returns the number of newly auto-updated steps.
pub fn apply_quest_inference(
    rec: &mut GuideCharacterRecord,
    live: &GuideCompanionLive,
    all_steps: &[GuideStep],
    catch_up_frontier: bool,
) -> usize {
    if !route_ready(rec.settings.as_ref()) {
        return 0;
    }
    let settings = rec.settings.as_ref().unwrap().clone();
    let eff_spec = normalize_spec_for_class(&settings.class_name, &settings.spec);
    let route = applicable_steps(Some(&settings), all_steps);
    if route.is_empty() {
        return 0;
    }

    let completed: HashSet<u32> = live.completed_quest_ids.iter().copied().collect();
    let active_map: HashMap<u32, &GuideActiveQuestLive> = live
        .active_quests
        .iter()
        .map(|a| (a.quest_id, a))
        .collect();

    if completed.is_empty()
        && active_map.is_empty()
        && live.level <= 1
        && live.bind_location.is_none()
    {
        return 0;
    }

    let mut changed = 0usize;
    let mut verified_open_world_indices: Vec<usize> = Vec::new();

    for (idx, step) in route.iter().enumerate() {
        let cur = step_status(&rec.progress, step);
        if cur == Some("skipped") || cur == Some("deferred") {
            continue;
        }

        let req_qids = step_required_quest_ids(step, &settings);
        let mut is_quest_verified = false;
        let mut mark_done = false;

        if !req_qids.is_empty() {
            match step.category.as_str() {
                "accept" => {
                    if req_qids
                        .iter()
                        .all(|q| completed.contains(q) || active_map.contains_key(q))
                    {
                        mark_done = true;
                        is_quest_verified = true;
                    }
                }
                "turn-in" => {
                    if req_qids.iter().all(|q| completed.contains(q)) {
                        mark_done = true;
                        is_quest_verified = true;
                    }
                }
                "objectives" => {
                    if req_qids.iter().all(|q| completed.contains(q)) {
                        mark_done = true;
                        is_quest_verified = true;
                    } else {
                        let matching_objs: Vec<&GuideQuestObjective> = step
                            .quest_objectives
                            .as_deref()
                            .unwrap_or(&[])
                            .iter()
                            .filter(|o| {
                                o.action != "progress"
                                    && matches_audience(o.audience.as_ref(), &settings)
                            })
                            .collect();
                        if matching_objs.is_empty() {
                            if req_qids.iter().all(|q| {
                                completed.contains(q)
                                    || active_map.get(q).map(|a| a.complete) == Some(true)
                            }) {
                                mark_done = true;
                                is_quest_verified = true;
                            }
                        } else {
                            let all_objs_done = matching_objs.iter().all(|o| {
                                let Some(qid) = o.quest_id else {
                                    return false;
                                };
                                if completed.contains(&qid) {
                                    return true;
                                }
                                let active_info = active_map.get(&qid).copied();
                                match o.action.as_str() {
                                    "complete" => {
                                        active_info.map(|a| a.complete) == Some(true)
                                    }
                                    "partial" => partial_objective_satisfied(o, active_info),
                                    "start" => active_info.is_some(),
                                    _ => active_info.map(|a| a.complete) == Some(true),
                                }
                            });
                            if all_objs_done {
                                mark_done = true;
                                is_quest_verified = true;
                            }
                        }
                    }
                }
                _ => {
                    if req_qids.iter().all(|q| completed.contains(q)) {
                        mark_done = true;
                        is_quest_verified = true;
                    }
                }
            }
        } else if step.category == "train" {
            if let Some(train_lvl) = parse_train_level_requirement(step) {
                if live.level >= train_lvl
                    && training_for_spec_level(&settings.class_name, eff_spec, train_lvl)
                        .map(|t| t.priority.as_str())
                        == Some("skip-visit")
                {
                    if cur != Some("skipped") && cur != Some("done") {
                        rec.progress.insert(step.id.clone(), "skipped".to_string());
                        changed += 1;
                    }
                    continue;
                }
            }
        } else if let Some(req_lvl) = parse_reach_level_requirement(step) {
            if live.level >= req_lvl {
                mark_done = true;
            }
        } else if let (Some(target), Some(bind)) = (
            parse_hearthstone_bind_target(step),
            live.bind_location.as_deref(),
        ) {
            if bind.to_ascii_lowercase().contains(&target) {
                mark_done = true;
            }
        }

        if is_quest_verified && step.path.is_none() {
            verified_open_world_indices.push(idx);
        }

        if mark_done && cur != Some("done") {
            rec.progress.insert(step.id.clone(), "done".to_string());
            changed += 1;
        }
    }

    // Compute continuous open-world quest frontier (guards against an isolated out-of-order spike)
    let mut frontier_idx: Option<usize> = None;
    for (pos, &v_idx) in verified_open_world_indices.iter().enumerate() {
        let prev_close = pos > 0 && v_idx.saturating_sub(verified_open_world_indices[pos - 1]) <= 40;
        let next_close = pos + 1 < verified_open_world_indices.len()
            && verified_open_world_indices[pos + 1].saturating_sub(v_idx) <= 40;
        if v_idx <= 25 || prev_close || next_close {
            frontier_idx = Some(v_idx);
        }
    }

    if let Some(f_idx) = frontier_idx {
        let frontier_section = &route[f_idx].section;
        for (idx, step) in route.iter().enumerate().take(f_idx) {
            if step.path.is_some() {
                continue;
            }
            let cur = step_status(&rec.progress, step);
            if cur.is_some() {
                continue;
            }
            let req_qids = step_required_quest_ids(step, &settings);
            let dist = f_idx - idx;
            let earlier_section = &step.section != frontier_section;

            if req_qids.is_empty() {
                if let Some(req_lvl) = parse_reach_level_requirement(step) {
                    if live.level < req_lvl && !earlier_section {
                        continue;
                    }
                }
                // Non-quest utility step (travel, supplies, train, note, Along-the-way progress)
                // behind a verified quest step is immediately swept so the guide never stalls.
                if dist >= 1 {
                    rec.progress.insert(step.id.clone(), "done".to_string());
                    changed += 1;
                }
            } else {
                let is_partial_or_follow = step.category == "objectives"
                    && step.quest_objectives.as_ref().map_or(false, |objs| {
                        let non_prog: Vec<_> = objs
                            .iter()
                            .filter(|o| {
                                o.action != "progress"
                                    && matches_audience(o.audience.as_ref(), &settings)
                            })
                            .collect();
                        !non_prog.is_empty()
                            && non_prog
                                .iter()
                                .all(|o| matches!(o.action.as_str(), "partial" | "follow" | "start"))
                    });
                if is_partial_or_follow && dist >= 1 {
                    rec.progress.insert(step.id.clone(), "done".to_string());
                    changed += 1;
                } else if (catch_up_frontier || dist > 25)
                    && !req_qids.iter().any(|q| active_map.contains_key(q))
                {
                    // Bypassed quest far behind the player's current leveling frontier and not in quest log
                    if dist > 25 || (catch_up_frontier && earlier_section && dist >= 6) {
                        rec.progress.insert(step.id.clone(), "skipped".to_string());
                        changed += 1;
                    }
                }
            }
        }
    }

    // Dynamic level-aware catch-up (active once dungeons & multi-zone hubs unlock at Lv 12+):
    // - On explicit Sync/first-time sync (`catch_up_frontier == true`): catch up if 2+ levels ahead of route.
    // - Automatically during live polling: catch up if 3+ levels ahead (e.g. after grinding levels in a dungeon).
    if live.level >= 12 {
        if let Some(first_pending) = route
            .iter()
            .find(|st| step_status(&rec.progress, st).is_none())
        {
            let active_lvl = first_pending.target_level.unwrap_or(1);
            let threshold = if catch_up_frontier { 2 } else { 3 };
            if live.level >= active_lvl + threshold {
                if !rec.progress.is_empty() {
                    push_undo_snapshot(rec);
                }
                changed += apply_level_catch_up(rec, live.level, Some(live), all_steps);
            }
        }
    }

    changed
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn make_char_id(name: &str, realm: Option<&str>) -> String {
    let raw = match realm {
        Some(r) if !r.trim().is_empty() => format!("{}-{}", r.trim(), name.trim()),
        _ => name.trim().to_string(),
    };
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == ' ' || ch == '-' || ch == '_') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        format!("char-{}", now_unix())
    } else {
        trimmed.chars().take(72).collect()
    }
}

fn push_undo_snapshot(rec: &mut GuideCharacterRecord) {
    rec.redo_history.clear();
    rec.history.push(rec.progress.clone());
    if rec.history.len() > HISTORY_LIMIT {
        rec.history.remove(0);
    }
}

#[derive(Debug, Clone)]
struct ParsedCompanionChar {
    live: GuideCompanionLive,
    guide_settings: Option<GuideRouteSettings>,
    guide_progress: HashMap<String, String>,
    guide_notes: HashMap<String, String>,
    guide_updated_at: u64,
}

fn parse_companion_guide_characters(raw: &str) -> Vec<ParsedCompanionChar> {
    let Some(root_tbl) = parse_lua_global_table(raw, "LiteForgeCompanionDB") else {
        return Vec::new();
    };
    let Some(chars_tbl) = root_tbl.get("characters").and_then(|v| v.as_table()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (char_key, val) in chars_tbl {
        let Some(c_tbl) = val.as_table() else {
            continue;
        };
        let name = c_tbl
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(char_key)
            .trim()
            .to_string();
        if name.is_empty()
            || name.eq_ignore_ascii_case("unknown")
            || char_key.ends_with(" - Unknown")
        {
            continue;
        }
        let realm = c_tbl
            .get("realm")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_string();
        let class_file = c_tbl
            .get("class")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        let race_key = c_tbl
            .get("raceKey")
            .or_else(|| c_tbl.get("race"))
            .and_then(|v| v.as_str())
            .and_then(normalize_wow_race)
            .map(|s| s.to_string());
        let level = c_tbl
            .get("level")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let xp = c_tbl.get("xp").and_then(|v| v.as_u64());
        let xp_max = c_tbl.get("xpMax").and_then(|v| v.as_u64());
        let zone = c_tbl
            .get("zone")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let sub_zone = c_tbl
            .get("subZone")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let x = c_tbl.get("x").and_then(|v| v.as_f64());
        let y = c_tbl.get("y").and_then(|v| v.as_f64());
        let last_seen = c_tbl.get("lastSeen").and_then(|v| v.as_u64()).unwrap_or(0);
        let bind_location = c_tbl
            .get("bindLocation")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_string());

        let mut completed_quest_ids = Vec::new();
        let mut active_quests = Vec::new();
        if let Some(q_tbl) = c_tbl.get("quests").and_then(|v| v.as_table()) {
            if let Some(csv) = q_tbl.get("completedCsv").and_then(|v| v.as_str()) {
                for tok in csv.split(',') {
                    if let Ok(qid) = tok.trim().parse::<u32>() {
                        if qid > 0 {
                            completed_quest_ids.push(qid);
                        }
                    }
                }
            } else if let Some(comp_tbl) = q_tbl.get("completed").and_then(|v| v.as_table()) {
                for (k, v) in comp_tbl {
                    if v.as_bool() == Some(true) || v.as_u64() == Some(1) {
                        if let Ok(qid) = k.parse::<u32>() {
                            completed_quest_ids.push(qid);
                        }
                    } else if let Some(qid) = v.as_u64() {
                        if qid > 0 {
                            completed_quest_ids.push(qid as u32);
                        }
                    }
                }
            }
            if let Some(act_tbl) = q_tbl.get("active").and_then(|v| v.as_table()) {
                for (k, v) in act_tbl {
                    let Ok(qid) = k.parse::<u32>() else {
                        continue;
                    };
                    if let Some(at) = v.as_table() {
                        let complete = at.get("complete").and_then(|b| b.as_bool()).unwrap_or(false);
                        let objectives_text = at
                            .get("text")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string());
                        active_quests.push(GuideActiveQuestLive {
                            quest_id: qid,
                            complete,
                            objectives_text,
                        });
                    } else if let Some(b) = v.as_bool() {
                        active_quests.push(GuideActiveQuestLive {
                            quest_id: qid,
                            complete: b,
                            objectives_text: None,
                        });
                    }
                }
            }
        }
        completed_quest_ids.sort_unstable();
        completed_quest_ids.dedup();
        active_quests.sort_by_key(|a| a.quest_id);

        let mut guide_settings = None;
        let mut guide_progress = HashMap::new();
        let mut guide_notes = HashMap::new();
        let mut guide_updated_at = 0u64;

        if let Some(g_tbl) = c_tbl.get("guide").and_then(|v| v.as_table()) {
            guide_updated_at = g_tbl.get("updatedAt").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(s_tbl) = g_tbl.get("settings").and_then(|v| v.as_table()) {
                let r = s_tbl
                    .get("race")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let cl = s_tbl
                    .get("class")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let st = s_tbl
                    .get("start")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                let sp = s_tbl
                    .get("spec")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if !r.is_empty() || !cl.is_empty() || !st.is_empty() {
                    let norm_sp = if !cl.is_empty() {
                        normalize_spec_for_class(&cl, &sp).to_string()
                    } else {
                        sp
                    };
                    guide_settings = Some(GuideRouteSettings {
                        race: r,
                        class_name: cl,
                        start: st,
                        spec: norm_sp,
                    });
                }
            }
            if let Some(p_tbl) = g_tbl.get("progress").and_then(|v| v.as_table()) {
                for (step_id, status_val) in p_tbl {
                    if let Some(st) = status_val.as_str() {
                        if matches!(st, "done" | "skipped" | "deferred") {
                            guide_progress.insert(step_id.clone(), st.to_string());
                        }
                    }
                }
            }
            if let Some(n_tbl) = g_tbl.get("stepNotes").and_then(|v| v.as_table()) {
                for (step_id, note_val) in n_tbl {
                    if let Some(nt) = note_val.as_str() {
                        let trimmed = nt.trim();
                        if !trimmed.is_empty() {
                            guide_notes.insert(step_id.clone(), trimmed.chars().take(500).collect());
                        }
                    }
                }
            }
        }

        out.push(ParsedCompanionChar {
            live: GuideCompanionLive {
                char_key: char_key.clone(),
                name,
                realm,
                class_file,
                race_key,
                level,
                xp,
                xp_max,
                zone,
                sub_zone,
                x,
                y,
                last_seen,
                bind_location,
                completed_quest_ids,
                active_quests,
            },
            guide_settings,
            guide_progress,
            guide_notes,
            guide_updated_at,
        });
    }

    out
}

/// Reads all characters tracked by `LiteForgeCompanion` (`LiteForgeCompanionDB.characters`)
/// across all `WTF/Account` roots for `client`.
fn read_client_companion_chars(client: &WowClient) -> Vec<ParsedCompanionChar> {
    let mut by_key: HashMap<String, ParsedCompanionChar> = HashMap::new();
    let mut seen_files: HashSet<PathBuf> = HashSet::new();

    for account_root in crate::companion::client_wtf_account_roots(client) {
        for entry in WalkDir::new(&account_root).max_depth(4).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if !entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("LiteForgeCompanion.lua")
            {
                continue;
            }
            let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            if !seen_files.insert(canon) {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(path) {
                for parsed in parse_companion_guide_characters(&raw) {
                    let k = parsed.live.char_key.clone();
                    match by_key.get(&k) {
                        Some(existing) if existing.live.last_seen > parsed.live.last_seen => {}
                        _ => {
                            by_key.insert(k, parsed);
                        }
                    }
                }
            }
        }
    }

    let mut list: Vec<ParsedCompanionChar> = by_key.into_values().collect();
    list.sort_by(|a, b| {
        b.live
            .last_seen
            .cmp(&a.live.last_seen)
            .then_with(|| a.live.name.to_lowercase().cmp(&b.live.name.to_lowercase()))
    });
    list
}

// ============================================================================
// Lua Code Generators for LiteForgeCompanion In-Game Guide HUD & Sync
// ============================================================================

fn lua_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str(" "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn write_lua_str_list(buf: &mut String, items: &[String]) {
    buf.push('{');
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            buf.push(',');
        }
        buf.push_str(&lua_quote(it));
    }
    buf.push('}');
}

fn write_lua_audience(buf: &mut String, aud: &GuideAudience) {
    buf.push('{');
    let mut first = true;
    let sep = |b: &mut String, f: &mut bool| {
        if !*f {
            b.push(',');
        }
        *f = false;
    };
    if let Some(any_of) = &aud.any_of {
        if !any_of.is_empty() {
            sep(buf, &mut first);
            buf.push_str("anyOf={");
            for (i, sub) in any_of.iter().enumerate() {
                if i > 0 {
                    buf.push(',');
                }
                write_lua_audience(buf, sub);
            }
            buf.push('}');
        }
    }
    if let Some(v) = &aud.starts {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("starts=");
            write_lua_str_list(buf, v);
        }
    }
    if let Some(v) = &aud.legs {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("legs=");
            write_lua_str_list(buf, v);
        }
    }
    if let Some(v) = &aud.races {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("races=");
            write_lua_str_list(buf, v);
        }
    }
    if let Some(v) = &aud.classes {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("classes=");
            write_lua_str_list(buf, v);
        }
    }
    if let Some(v) = &aud.specs {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("specs=");
            write_lua_str_list(buf, v);
        }
    }
    if let Some(v) = &aud.exclude_classes {
        if !v.is_empty() {
            sep(buf, &mut first);
            buf.push_str("exClasses=");
            write_lua_str_list(buf, v);
        }
    }
    buf.push('}');
}

pub fn generate_guide_data_lua(ds: &GuideDataset) -> String {
    generate_guide_data_lua_for_pack(ds, BUILTIN_LEVELING_PACK_ID)
}

pub fn generate_guide_data_lua_for_pack(ds: &GuideDataset, pack_id: &str) -> String {
    let mut all_quests: Vec<u32> = Vec::new();
    for step in &ds.steps {
        if let Some(q) = step.quest_id {
            if q > 0 {
                all_quests.push(q);
            }
        }
        if let Some(qs) = &step.quest_ids {
            for &q in qs {
                if q > 0 {
                    all_quests.push(q);
                }
            }
        }
        if let Some(objs) = &step.quest_objectives {
            for o in objs {
                if let Some(q) = o.quest_id {
                    if q > 0 {
                        all_quests.push(q);
                    }
                }
            }
        }
    }
    all_quests.sort_unstable();
    all_quests.dedup();

    let mut out = String::with_capacity(900_000);
    out.push_str(&format!(
        "-- Auto-generated by LiteForge. Do not edit manually.\n-- LiteForgePackMarker: {}:{}\n",
        pack_id,
        env!("CARGO_PKG_VERSION")
    ));
    out.push_str("LiteForgeGuideData = {\n");
    out.push_str(&format!("  id = {},\n", lua_quote(&ds.id)));
    out.push_str(&format!("  title = {},\n", lua_quote(&ds.title)));
    out.push_str(&format!(
        "  revision = {},\n",
        lua_quote(ds.source_revision.as_deref().unwrap_or(""))
    ));
    out.push_str("  paths = {");
    for (i, p) in ds.paths.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{id={},kind={},title={}}}",
            lua_quote(&p.id),
            lua_quote(p.kind.as_deref().unwrap_or("alternative")),
            lua_quote(&p.title)
        ));
    }
    out.push_str("},\n  allQuests = {");
    for (i, q) in all_quests.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&q.to_string());
    }
    out.push_str("},\n  classGuides = {},\n  steps = {},\n}\n");

    // Chunked class & opinionated spec plans (1 function per class)
    for cg in &ds.class_guides {
        out.push_str("(function(CG)\n");
        out.push_str(&format!(
            "CG[{}]={{defaultSpec={},specs={{",
            lua_quote(&cg.class_name),
            lua_quote(&cg.default_spec)
        ));
        for (si, sp) in cg.specs.iter().enumerate() {
            if si > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{id={},name={},short={},role={},talents={{",
                lua_quote(&sp.id),
                lua_quote(&sp.name),
                lua_quote(&sp.short_name),
                lua_quote(&sp.role_tag)
            ));
            for (ti, tb) in sp.talents.iter().enumerate() {
                if ti > 0 {
                    out.push(',');
                }
                out.push_str(&format!(
                    "{{s={},e={},tree={},t={},pts={},note={}}}",
                    tb.start_level,
                    tb.end_level,
                    lua_quote(&tb.tree),
                    lua_quote(&tb.talent),
                    lua_quote(&tb.points),
                    lua_quote(&tb.note)
                ));
            }
            out.push_str("},training={");
            for (mi, tr) in sp.training.iter().enumerate() {
                if mi > 0 {
                    out.push(',');
                }
                out.push_str(&format!(
                    "[{}]={{p={},tr=",
                    tr.level,
                    lua_quote(&tr.priority)
                ));
                write_lua_str_list(&mut out, &tr.train);
                out.push_str(",sk=");
                write_lua_str_list(&mut out, &tr.skip);
                if let Some(tip) = &tr.tip {
                    if !tip.is_empty() {
                        out.push_str(&format!(",tip={}", lua_quote(tip)));
                    }
                }
                out.push('}');
            }
            out.push_str("}}");
        }
        out.push_str("}}\nend)(LiteForgeGuideData.classGuides);\n");
    }

    // Chunked step loaders (120 steps per function) so each Lua 5.1 function stays <5% of constant limit
    for (chunk_idx, chunk) in ds.steps.chunks(120).enumerate() {
        let base = chunk_idx * 120;
        out.push_str("(function(S)\n");
        for (offset, step) in chunk.iter().enumerate() {
            let idx = base + offset + 1;
            out.push_str(&format!("S[{}]={{id={},cat={},sec={},txt={}",
                idx,
                lua_quote(&step.id),
                lua_quote(&step.category),
                lua_quote(&step.section),
                lua_quote(&step.text),
            ));
            if let Some(lvl) = step.target_level {
                out.push_str(&format!(",lvl={}", lvl));
            }
            if step.essential == Some(true) {
                out.push_str(",ess=true");
            }
            if let Some(t) = &step.card_title {
                out.push_str(&format!(",title={}", lua_quote(t)));
            }
            if let Some(p) = &step.path {
                out.push_str(&format!(",path={}", lua_quote(p)));
            }
            if !step.note_label.is_empty() {
                out.push_str(&format!(",badge={}", lua_quote(&step.note_label)));
            }
            if !step.conditions.is_empty() {
                out.push_str(",conds=");
                write_lua_str_list(&mut out, &step.conditions);
            }
            if let Some(aud) = &step.audience {
                out.push_str(",aud=");
                write_lua_audience(&mut out, aud);
            }
            if let Some(vars) = &step.text_variants {
                if !vars.is_empty() {
                    out.push_str(",vars={");
                    for (vi, v) in vars.iter().enumerate() {
                        if vi > 0 {
                            out.push(',');
                        }
                        out.push_str("{txt=");
                        out.push_str(&lua_quote(&v.text));
                        if let Some(va) = &v.audience {
                            out.push_str(",aud=");
                            write_lua_audience(&mut out, va);
                        }
                        out.push('}');
                    }
                    out.push('}');
                }
            }
            if let Some(after) = &step.order_after {
                if !after.is_empty() {
                    out.push_str(",after={");
                    for (ai, r) in after.iter().enumerate() {
                        if ai > 0 {
                            out.push(',');
                        }
                        out.push_str(&format!("{{id={}", lua_quote(&r.step_id)));
                        if let Some(ra) = &r.audience {
                            out.push_str(",aud=");
                            write_lua_audience(&mut out, ra);
                        }
                        out.push('}');
                    }
                    out.push('}');
                }
            }
            if let Some(before) = &step.order_before {
                out.push_str(&format!(",before={}", lua_quote(before)));
            }
            if let Some(from) = &step.completion_from {
                if !from.is_empty() {
                    out.push_str(",from=");
                    write_lua_str_list(&mut out, from);
                }
            }

            let prog_only = if step.category == "objectives" {
                step_progress_only_quest_ids(step, None)
            } else {
                HashSet::new()
            };
            let mut qids: Vec<u32> = Vec::new();
            if let Some(q) = step.quest_id {
                if q > 0 && !prog_only.contains(&q) {
                    qids.push(q);
                }
            }
            if let Some(qs) = &step.quest_ids {
                for &q in qs {
                    if q > 0 && !prog_only.contains(&q) && !qids.contains(&q) {
                        qids.push(q);
                    }
                }
            }
            if !qids.is_empty() {
                out.push_str(",qids={");
                for (qi, q) in qids.iter().enumerate() {
                    if qi > 0 {
                        out.push(',');
                    }
                    out.push_str(&q.to_string());
                }
                out.push('}');
            }

            if step.show_quest_objectives != Some(false) {
                if let Some(objs) = &step.quest_objectives {
                    if !objs.is_empty() {
                        out.push_str(",objs={");
                        for (oi, o) in objs.iter().enumerate() {
                            if oi > 0 {
                                out.push(',');
                            }
                            out.push_str(&format!(
                                "{{q={},act={}",
                                lua_quote(&o.quest),
                                lua_quote(&o.action)
                            ));
                            if let Some(qid) = o.quest_id {
                                out.push_str(&format!(",qid={}", qid));
                            }
                            if let Some(inst) = &o.instruction {
                                if !inst.is_empty() {
                                    out.push_str(&format!(",inst={}", lua_quote(inst)));
                                }
                            }
                            if !o.requirements.is_empty() {
                                out.push_str(",reqs=");
                                write_lua_str_list(&mut out, &o.requirements);
                            }
                            if let Some(oa) = &o.audience {
                                out.push_str(",aud=");
                                write_lua_audience(&mut out, oa);
                            }
                            out.push('}');
                        }
                        out.push('}');
                    }
                }
            }

            if let Some(inc) = &step.incidental_text {
                if !inc.is_empty() {
                    out.push_str(&format!(",inc={}", lua_quote(inc)));
                }
            }
            if let Some(pn) = &step.player_note {
                if !pn.is_empty() {
                    out.push_str(&format!(",pnote={}", lua_quote(pn)));
                }
            }
            if let Some(details) = &step.card_details {
                if !details.is_empty() {
                    let formatted: Vec<String> = details
                        .iter()
                        .map(|d| match &d.label {
                            Some(l) if !l.is_empty() => format!("{}: {}", l, d.text),
                            _ => d.text.clone(),
                        })
                        .collect();
                    out.push_str(",details=");
                    write_lua_str_list(&mut out, &formatted);
                }
            }
            if let Some(ln) = &step.location_note {
                if !ln.is_empty() {
                    out.push_str(&format!(",locNote={}", lua_quote(ln)));
                }
            }
            if let Some(locs) = &step.locations {
                if !locs.is_empty() {
                    out.push_str(",locs={");
                    for (li, loc) in locs.iter().enumerate() {
                        if li > 0 {
                            out.push(',');
                        }
                        out.push_str(&format!(
                            "{{n={},z={}",
                            lua_quote(&loc.name),
                            lua_quote(&loc.zone)
                        ));
                        if let Some(p) = &loc.purpose {
                            out.push_str(&format!(",p={}", lua_quote(p)));
                        }
                        if let Some(coords) = &loc.coordinates {
                            if coords.len() >= 2 {
                                out.push_str(&format!(",x={:.1},y={:.1}", coords[0], coords[1]));
                            }
                        } else if let Some(area) = &loc.area {
                            if area.len() >= 4 {
                                let cx = (area[0] + area[2]) * 0.5;
                                let cy = (area[1] + area[3]) * 0.5;
                                out.push_str(&format!(",x={:.1},y={:.1}", cx, cy));
                            }
                        }
                        if let Some(nt) = &loc.note {
                            if !nt.is_empty() {
                                out.push_str(&format!(",note={}", lua_quote(nt)));
                            }
                        }
                        if loc.essential == Some(true) {
                            out.push_str(",ess=true");
                        }
                        if let Some(la) = &loc.audience {
                            out.push_str(",aud=");
                            write_lua_audience(&mut out, la);
                        }
                        out.push('}');
                    }
                    out.push('}');
                }
            }
            if let Some(qt) = &step.quest_tracking {
                if !qt.variants.is_empty() {
                    out.push_str(",track={");
                    for (ti, tv) in qt.variants.iter().enumerate() {
                        if ti > 0 {
                            out.push(',');
                        }
                        out.push_str("{q={");
                        for (qi, tq) in tv.quests.iter().enumerate() {
                            if qi > 0 {
                                out.push(',');
                            }
                            out.push_str(&format!("{{id={},n={}}}", tq.id, lua_quote(&tq.name)));
                        }
                        out.push('}');
                        if let Some(ta) = &tv.audience {
                            out.push_str(",aud=");
                            write_lua_audience(&mut out, ta);
                        }
                        out.push('}');
                    }
                    out.push('}');
                }
            }
            out.push_str("}\n");
        }
        out.push_str("end)(LiteForgeGuideData.steps);\n");
    }

    out
}

pub fn generate_desktop_sync_lua(state: &GuidePersistedState) -> String {
    let mut out = String::from(
        "-- Auto-generated by LiteForge Desktop to sync route & progress into WoW.\nLiteForgeDesktopSync = {\n  characters = {\n",
    );
    for ch in &state.characters {
        let key = ch
            .char_key
            .clone()
            .unwrap_or_else(|| ch.name.trim().to_string());
        if key.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "    [{}] = {{\n      name = {},\n      updatedAt = {},\n",
            lua_quote(&key),
            lua_quote(&ch.name),
            ch.updated_at
        ));
        if let Some(s) = &ch.settings {
            let eff_spec = normalize_spec_for_class(&s.class_name, &s.spec);
            out.push_str(&format!(
                "      settings = {{ race = {}, class = {}, start = {}, spec = {} }},\n",
                lua_quote(&s.race),
                lua_quote(&s.class_name),
                lua_quote(&s.start),
                lua_quote(eff_spec)
            ));
        }
        out.push_str("      progress = {");
        let mut sorted_prog: Vec<(&String, &String)> = ch.progress.iter().collect();
        sorted_prog.sort_by_key(|(k, _)| *k);
        for (i, (sid, st)) in sorted_prog.iter().enumerate() {
            if matches!(st.as_str(), "done" | "skipped" | "deferred") {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("[{}]={}", lua_quote(sid), lua_quote(st)));
            }
        }
        out.push_str("},\n      stepNotes = {");
        let mut sorted_notes: Vec<(&String, &String)> = ch.step_notes.iter().collect();
        sorted_notes.sort_by_key(|(k, _)| *k);
        for (i, (sid, nt)) in sorted_notes.iter().enumerate() {
            if !nt.is_empty() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("[{}]={}", lua_quote(sid), lua_quote(nt)));
            }
        }
        out.push_str("},\n    },\n");
    }
    out.push_str("  },\n}\n");
    out
}

// ============================================================================
// GuideService
// ============================================================================

pub struct GuideService {
    dataset: RwLock<Arc<(GuideDataset, String)>>,
    active_pack: RwLock<(String, String)>,
    state_lock: Mutex<()>,
}

fn load_builtin_enriched(store: &Store) -> (GuideDataset, String) {
    let cache_path = store.data_dir().join(GUIDE_CACHE_FILENAME);
    fs::read_to_string(&cache_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<GuideDataset>(&raw).ok())
        .filter(|ds| {
            ds.id == "forever-session-1"
                && !ds.steps.is_empty()
                && ds.steps.iter().any(|s| s.id == "s1-sky-001")
        })
        .map(|ds| (enrich_dataset(ds), "live-cache".to_string()))
        .unwrap_or_else(|| {
            let ds: GuideDataset = serde_json::from_str(BUNDLED_GUIDE_JSON)
                .expect("bundled forever_guide.json must be valid");
            (enrich_dataset(ds), "bundled".to_string())
        })
}

fn packs_dir(store: &Store) -> PathBuf {
    store.data_dir().join(LEVELING_PACKS_DIR)
}

fn sanitize_pack_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch == ' ' && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() || trimmed == BUILTIN_LEVELING_PACK_ID {
        format!("custom-{}", now_unix())
    } else {
        trimmed
    }
}

impl GuideService {
    pub fn new(store: &Store) -> Self {
        let persisted_path = store.data_dir().join(GUIDE_PROGRESS_FILENAME);
        let persisted: GuidePersistedState = fs::read_to_string(&persisted_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let mut active_id = BUILTIN_LEVELING_PACK_ID.to_string();
        let mut active_name = BUILTIN_LEVELING_PACK_NAME.to_string();
        let mut initial = None;

        if let Some(pid) = persisted
            .active_pack_id
            .as_deref()
            .filter(|p| !p.is_empty() && *p != BUILTIN_LEVELING_PACK_ID)
        {
            let file_path = packs_dir(store).join(format!("{}.json", pid));
            if let Ok(raw) = fs::read_to_string(&file_path) {
                if let Ok(parsed) = serde_json::from_str::<LevelingPackFile>(&raw) {
                    if !parsed.dataset.steps.is_empty() {
                        active_id = parsed.pack.id.clone();
                        active_name = parsed.pack.name.clone();
                        initial = Some((
                            enrich_custom_dataset(parsed.dataset),
                            format!("pack:{}", active_id),
                        ));
                    }
                }
            }
        }

        let initial = initial.unwrap_or_else(|| load_builtin_enriched(store));

        Self {
            dataset: RwLock::new(Arc::new(initial)),
            active_pack: RwLock::new((active_id, active_name)),
            state_lock: Mutex::new(()),
        }
    }

    pub fn get_dataset(&self) -> (GuideDataset, String) {
        let guard = self.dataset.read().unwrap_or_else(|e| e.into_inner());
        ((**guard).0.clone(), (**guard).1.clone())
    }

    pub fn get_active_pack_info(&self) -> (String, String) {
        self.active_pack
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn load_persisted(&self, store: &Store) -> GuidePersistedState {
        let path = store.data_dir().join(GUIDE_PROGRESS_FILENAME);
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_persisted(&self, store: &Store, state: &GuidePersistedState) -> Result<(), String> {
        let path = store.data_dir().join(GUIDE_PROGRESS_FILENAME);
        let tmp = path.with_extension("json.tmp");
        let data = serde_json::to_string_pretty(state)
            .map_err(|e| format!("Failed serializing guide progress: {}", e))?;
        fs::write(&tmp, data).map_err(|e| format!("Failed writing guide progress: {}", e))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Failed saving guide progress: {}", e))
    }

    pub fn write_companion_guide_files(
        &self,
        dest_addon_dir: &Path,
        store: &Store,
    ) -> Result<(), String> {
        if !dest_addon_dir.is_dir() {
            return Ok(());
        }
        let (ds, _) = self.get_dataset();
        let (pack_id, _) = self.get_active_pack_info();
        let data_lua = generate_guide_data_lua_for_pack(&ds, &pack_id);
        fs::write(dest_addon_dir.join("LiteForgeGuideData.lua"), data_lua)
            .map_err(|e| format!("Failed writing LiteForgeGuideData.lua: {}", e))?;

        let persisted = self.load_persisted(store);
        let sync_lua = generate_desktop_sync_lua(&persisted);
        fs::write(dest_addon_dir.join("LiteForgeGuideSync.lua"), sync_lua)
            .map_err(|e| format!("Failed writing LiteForgeGuideSync.lua: {}", e))?;
        Ok(())
    }

    fn push_sync_to_client(&self, store: &Store, client: Option<&WowClient>) {
        let Some(c) = client else {
            return;
        };
        let dest = crate::companion::companion_guide_dir(c);
        if dest.join("LiteForgeCompanion_Guide.toc").is_file() {
            let sync_path = dest.join("LiteForgeGuideSync.lua");
            let data_path = dest.join("LiteForgeGuideData.lua");
            if !data_path.is_file() {
                let (ds, _) = self.get_dataset();
                let (pack_id, _) = self.get_active_pack_info();
                let _ = fs::write(
                    &data_path,
                    generate_guide_data_lua_for_pack(&ds, &pack_id),
                );
            }
            let persisted = self.load_persisted(store);
            let _ = fs::write(&sync_path, generate_desktop_sync_lua(&persisted));
        }
    }

    pub async fn refresh_live_guide(
        &self,
        http: &Client,
        store: &Store,
        client: Option<&WowClient>,
    ) -> Result<GuideDataset, String> {
        let resp = http
            .get(LIVE_GUIDE_URL)
            .header(
                "User-Agent",
                format!("LiteForge/{}", env!("CARGO_PKG_VERSION")),
            )
            .header("Cache-Control", "no-cache")
            .send()
            .await
            .map_err(|e| format!("Failed to reach rizzydoors.com/guide: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!(
                "rizzydoors.com/guide returned HTTP {}",
                resp.status()
            ));
        }
        let raw = resp
            .text()
            .await
            .map_err(|e| format!("Failed reading guide response: {}", e))?;
        let parsed: GuideDataset = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid guide.json schema: {}", e))?;
        if parsed.id != "forever-session-1" || parsed.steps.is_empty() {
            return Err("Downloaded guide data did not match forever-session-1.".to_string());
        }
        let cache_path = store.data_dir().join(GUIDE_CACHE_FILENAME);
        if let Ok(slim_json) = serde_json::to_string(&parsed) {
            let _ = fs::write(&cache_path, slim_json);
        }
        let enriched = enrich_dataset(parsed);

        {
            let mut guard = self.dataset.write().unwrap_or_else(|e| e.into_inner());
            *guard = Arc::new((enriched.clone(), "live-cache".to_string()));
        }

        if let Some(c) = client {
            let dest = crate::companion::companion_guide_dir(c);
            if dest.join("LiteForgeCompanion_Guide.toc").is_file() {
                let _ = self.write_companion_guide_files(&dest, store);
            }
        }

        Ok(enriched)
    }

    pub fn sync_and_read_state(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        catch_up_character_id: Option<&str>,
    ) -> Result<GuideStatePayload, String> {
        let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
        let (ds, guide_source) = self.get_dataset();
        let mut persisted = self.load_persisted(store);
        let mut dirty = false;
        let mut sync_notes: Vec<String> = Vec::new();

        let client_id_opt = client.map(|c| c.id.as_str());
        let mut need_guide_files_write = false;

        let (companion_installed, mut companion_guide_ready, comp_chars) = match client {
            Some(c) => {
                let upgraded = crate::companion::sync_installed_companion_if_needed(c);
                let core_dir = Path::new(&c.addons_path).join("LiteForgeCompanion");
                let guide_dir = crate::companion::companion_guide_dir(c);
                let core_toc = core_dir.join("LiteForgeCompanion.toc");
                let guide_toc = guide_dir.join("LiteForgeCompanion_Guide.toc");
                let installed = core_toc.is_file();
                let toc_has_guide = fs::read_to_string(&guide_toc)
                    .map(|t| t.contains("LiteForgeGuideData.lua"))
                    .unwrap_or(false);
                let data_file_path = guide_dir.join("LiteForgeGuideData.lua");
                let (active_pack_id_check, _) = self.get_active_pack_info();
                let expected_marker = format!(
                    "-- LiteForgePackMarker: {}:{}",
                    active_pack_id_check,
                    env!("CARGO_PKG_VERSION")
                );
                let has_current_data = fs::read_to_string(&data_file_path)
                    .map(|d| d.contains(&expected_marker) && d.contains("classGuides = {}"))
                    .unwrap_or(false);
                if installed && (upgraded || !has_current_data) {
                    need_guide_files_write = true;
                }
                let guide_ready =
                    installed && toc_has_guide && (has_current_data || need_guide_files_write);
                (installed, guide_ready, read_client_companion_chars(c))
            }
            None => (false, false, Vec::new()),
        };

        // Prune legacy ghost entries created by v0.26.0/0.26.1 raw-WTF directory scanning
        // that were never tracked by LiteForgeCompanion and have zero user progress/settings.
        let tracked_keys: HashSet<&str> = comp_chars
            .iter()
            .map(|cc| cc.live.char_key.as_str())
            .collect();
        let before_prune = persisted.characters.len();
        persisted.characters.retain(|c| {
            let is_empty_untracked_ghost = c.char_key.is_some()
                && c.updated_at == 0
                && c.progress.is_empty()
                && c.settings.is_none()
                && c.step_notes.is_empty()
                && !c
                    .char_key
                    .as_deref()
                    .map_or(false, |ck| tracked_keys.contains(ck));
            !is_empty_untracked_ghost
        });
        if persisted.characters.len() != before_prune {
            dirty = true;
        }

        let mut live_by_char_id: HashMap<String, GuideCompanionLive> = HashMap::new();

        for comp in comp_chars {
            // Match existing character by (client_id + char_key) first, then unlinked char_key, then unlinked name
            let match_idx = persisted
                .characters
                .iter()
                .position(|c| {
                    c.char_key.as_deref() == Some(comp.live.char_key.as_str())
                        && (c.client_id.is_none() || c.client_id.as_deref() == client_id_opt)
                })
                .or_else(|| {
                    persisted.characters.iter().position(|c| {
                        c.char_key.is_none()
                            && (c.client_id.is_none() || c.client_id.as_deref() == client_id_opt)
                            && c.name.eq_ignore_ascii_case(&comp.live.name)
                            && (c.realm.is_none()
                                || c.realm.as_deref() == Some(comp.live.realm.as_str()))
                    })
                });

            let rec_idx = match match_idx {
                Some(idx) => idx,
                None => {
                    if persisted.characters.len() >= MAX_CHARACTERS {
                        continue;
                    }
                    let mut id = make_char_id(&comp.live.name, Some(&comp.live.realm));
                    let mut suffix = 2;
                    while persisted.characters.iter().any(|c| c.id == id) {
                        id = format!(
                            "{}-{}",
                            make_char_id(&comp.live.name, Some(&comp.live.realm)),
                            suffix
                        );
                        suffix += 1;
                    }
                    let display_name = if persisted
                        .characters
                        .iter()
                        .any(|c| {
                            c.client_id.as_deref() == client_id_opt
                                && c.name.eq_ignore_ascii_case(&comp.live.name)
                        })
                        && !comp.live.realm.is_empty()
                    {
                        format!("{} ({})", comp.live.name, comp.live.realm)
                    } else {
                        comp.live.name.clone()
                    };
                    persisted.characters.push(GuideCharacterRecord {
                        id,
                        name: display_name,
                        realm: if comp.live.realm.is_empty() {
                            None
                        } else {
                            Some(comp.live.realm.clone())
                        },
                        char_key: Some(comp.live.char_key.clone()),
                        client_id: client_id_opt.map(|s| s.to_string()),
                        settings: None,
                        progress: HashMap::new(),
                        step_notes: HashMap::new(),
                        history: Vec::new(),
                        redo_history: Vec::new(),
                        updated_at: 0,
                        live: None,
                    });
                    dirty = true;
                    persisted.characters.len() - 1
                }
            };

            let rec = &mut persisted.characters[rec_idx];
            if rec.char_key.is_none() {
                rec.char_key = Some(comp.live.char_key.clone());
                dirty = true;
            }
            if let Some(cid) = client_id_opt {
                if rec.client_id.as_deref() != Some(cid) {
                    rec.client_id = Some(cid.to_string());
                    dirty = true;
                }
            }
            if rec.realm.is_none() && !comp.live.realm.is_empty() {
                rec.realm = Some(comp.live.realm.clone());
                dirty = true;
            }

            // Merge in-game manual/auto edits if Companion timestamp is newer
            if comp.guide_updated_at > rec.updated_at {
                if let Some(gs) = &comp.guide_settings {
                    if !gs.race.is_empty() {
                        rec.settings = Some(gs.clone());
                    }
                }
                if rec.progress != comp.guide_progress {
                    rec.progress = comp.guide_progress.clone();
                }
                for (k, v) in &comp.guide_notes {
                    rec.step_notes.insert(k.clone(), v.clone());
                }
                rec.updated_at = comp.guide_updated_at;
                dirty = true;
            }

            // Auto-infer race/class/route if character hasn't finished route setup yet
            if !route_ready(rec.settings.as_ref()) {
                if let Some(inferred) =
                    infer_best_route_settings(&comp.live, rec.settings.as_ref(), &ds.steps)
                {
                    if rec.settings.as_ref() != Some(&inferred) {
                        rec.settings = Some(inferred);
                        if route_ready(rec.settings.as_ref()) {
                            rec.updated_at = now_unix().max(rec.updated_at);
                        }
                        dirty = true;
                    }
                }
            }

            let explicit_catchup = catch_up_character_id == Some(rec.id.as_str());
            let first_time_sync = rec.progress.is_empty() && !comp.live.completed_quest_ids.is_empty();
            let auto_steps = apply_quest_inference(
                rec,
                &comp.live,
                &ds.steps,
                explicit_catchup || first_time_sync,
            );
            if auto_steps > 0 {
                rec.updated_at = now_unix().max(rec.updated_at);
                dirty = true;
                sync_notes.push(format!(
                    "Synced {} step{} for {} from WoW quest progress",
                    auto_steps,
                    if auto_steps == 1 { "" } else { "s" },
                    rec.name
                ));
            }

            live_by_char_id.insert(rec.id.clone(), comp.live);
        }

        // Scope visible characters to those tracked by the addon in this WoW client
        // (plus any manual or imported characters belonging to this client / unlinked backups).
        let is_char_visible = |c: &GuideCharacterRecord| -> bool {
            match client_id_opt {
                Some(cid) => {
                    live_by_char_id.contains_key(&c.id)
                        || c.client_id.as_deref() == Some(cid)
                        || (c.client_id.is_none() && c.char_key.is_none())
                }
                None => true,
            }
        };

        let mut selected_id = client_id_opt
            .and_then(|cid| persisted.last_character_by_client.get(cid).cloned())
            .or_else(|| persisted.last_character_id.clone());

        let valid_last = selected_id
            .as_ref()
            .map(|id| {
                persisted
                    .characters
                    .iter()
                    .any(|c| &c.id == id && is_char_visible(c))
            })
            .unwrap_or(false);

        if !valid_last {
            selected_id = persisted
                .characters
                .iter()
                .filter(|c| is_char_visible(c))
                .max_by_key(|c| {
                    (
                        live_by_char_id.contains_key(&c.id),
                        live_by_char_id
                            .get(&c.id)
                            .map(|l| l.last_seen)
                            .unwrap_or(0),
                        c.updated_at,
                    )
                })
                .map(|c| c.id.clone());

            if let Some(cid) = client_id_opt {
                if let Some(sid) = &selected_id {
                    if persisted.last_character_by_client.get(cid) != Some(sid) {
                        persisted
                            .last_character_by_client
                            .insert(cid.to_string(), sid.clone());
                        dirty = true;
                    }
                }
            }
            if selected_id != persisted.last_character_id {
                persisted.last_character_id = selected_id.clone();
                dirty = true;
            }
        }

        if dirty {
            self.save_persisted(store, &persisted)?;
        }
        drop(_guard);

        if need_guide_files_write {
            if let Some(c) = client {
                let guide_dir = crate::companion::companion_guide_dir(c);
                if self.write_companion_guide_files(&guide_dir, store).is_ok() {
                    companion_guide_ready = true;
                }
            }
        } else if dirty {
            self.push_sync_to_client(store, client);
        }

        let mut characters: Vec<GuideCharacterRecord> = persisted
            .characters
            .into_iter()
            .filter(|c| is_char_visible(c))
            .collect();
        for ch in &mut characters {
            ch.live = live_by_char_id.remove(&ch.id);
        }

        // Sort addon-tracked characters first (most recently played first), then manual/imported
        characters.sort_by(|a, b| {
            let a_tracked = a.live.is_some();
            let b_tracked = b.live.is_some();
            let a_seen = a.live.as_ref().map(|l| l.last_seen).unwrap_or(0);
            let b_seen = b.live.as_ref().map(|l| l.last_seen).unwrap_or(0);
            b_tracked
                .cmp(&a_tracked)
                .then_with(|| b_seen.cmp(&a_seen))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        let (active_pack_id, active_pack_name) = self.get_active_pack_info();

        Ok(GuideStatePayload {
            companion_installed,
            companion_guide_ready,
            guide_source,
            guide_revision: ds.source_revision.unwrap_or_default(),
            active_pack_id,
            active_pack_name,
            last_character_id: selected_id,
            characters,
            sync_note: if sync_notes.is_empty() {
                None
            } else {
                Some(sync_notes.join(" · "))
            },
        })
    }

    pub fn select_character(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
    ) -> Result<GuideStatePayload, String> {
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            if !persisted.characters.iter().any(|c| c.id == character_id) {
                return Err("Character not found.".to_string());
            }
            persisted.last_character_id = Some(character_id.to_string());
            if let Some(c) = client {
                persisted
                    .last_character_by_client
                    .insert(c.id.clone(), character_id.to_string());
            }
            self.save_persisted(store, &persisted)?;
        }
        self.sync_and_read_state(store, client, None)
    }

    pub fn add_character(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        name: &str,
    ) -> Result<GuideStatePayload, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.len() > 48 {
            return Err("Enter a character name between 1 and 48 characters.".to_string());
        }
        let cid = client.map(|c| c.id.clone());
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            if persisted.characters.len() >= MAX_CHARACTERS {
                return Err("Maximum of 100 characters reached. Export a backup first.".to_string());
            }
            if persisted.characters.iter().any(|c| {
                c.name.eq_ignore_ascii_case(trimmed)
                    && (cid.is_none() || c.client_id.is_none() || c.client_id == cid)
            }) {
                return Err("That character name already exists. Select it to resume.".to_string());
            }
            let mut id = make_char_id(trimmed, None);
            let mut suffix = 2;
            while persisted.characters.iter().any(|c| c.id == id) {
                id = format!("{}-{}", make_char_id(trimmed, None), suffix);
                suffix += 1;
            }
            persisted.last_character_id = Some(id.clone());
            if let Some(c) = &cid {
                persisted
                    .last_character_by_client
                    .insert(c.clone(), id.clone());
            }
            persisted.characters.push(GuideCharacterRecord {
                id,
                name: trimmed.to_string(),
                realm: None,
                char_key: None,
                client_id: cid,
                settings: None,
                progress: HashMap::new(),
                step_notes: HashMap::new(),
                history: Vec::new(),
                redo_history: Vec::new(),
                updated_at: now_unix(),
                live: None,
            });
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn rename_character(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        new_name: &str,
    ) -> Result<GuideStatePayload, String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() || trimmed.len() > 48 {
            return Err("Enter a character name between 1 and 48 characters.".to_string());
        }
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            if persisted
                .characters
                .iter()
                .any(|c| c.id != character_id && c.name.eq_ignore_ascii_case(trimmed))
            {
                return Err("That character name already exists.".to_string());
            }
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            rec.name = trimmed.to_string();
            rec.updated_at = now_unix();
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn delete_character(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
    ) -> Result<GuideStatePayload, String> {
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let before = persisted.characters.len();
            persisted.characters.retain(|c| c.id != character_id);
            if persisted.characters.len() == before {
                return Err("Character not found.".to_string());
            }
            if persisted.last_character_id.as_deref() == Some(character_id) {
                persisted.last_character_id = persisted.characters.first().map(|c| c.id.clone());
            }
            persisted
                .last_character_by_client
                .retain(|_, v| v != character_id);
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn update_route_settings(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        mut settings: GuideRouteSettings,
    ) -> Result<GuideStatePayload, String> {
        if !settings.race.is_empty() && !RACES.contains(&settings.race.as_str()) {
            return Err("Invalid race selection.".to_string());
        }
        if !settings.race.is_empty()
            && !settings.class_name.is_empty()
            && !class_available_for_race(&settings.race, &settings.class_name)
        {
            return Err("That class is not available for the selected race.".to_string());
        }
        if !settings.start.is_empty() && !STARTS.contains(&settings.start.as_str()) {
            return Err("Invalid starting route selection.".to_string());
        }
        if !settings.class_name.is_empty() {
            if !spec_valid_for_class(&settings.class_name, &settings.spec) {
                return Err("Invalid leveling spec for the selected class.".to_string());
            }
            settings.spec =
                normalize_spec_for_class(&settings.class_name, &settings.spec).to_string();
        }
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            rec.settings = Some(settings);
            rec.updated_at = now_unix();
            persisted.last_character_id = Some(character_id.to_string());
            if let Some(c) = client {
                persisted
                    .last_character_by_client
                    .insert(c.id.clone(), character_id.to_string());
            }
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn set_step_status(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        step_id: &str,
        status: Option<&str>,
    ) -> Result<GuideStatePayload, String> {
        if let Some(st) = status {
            if !matches!(st, "done" | "skipped" | "deferred") {
                return Err("Invalid step status.".to_string());
            }
        }
        let (ds, _) = self.get_dataset();
        let Some(step) = ds.steps.iter().find(|s| s.id == step_id) else {
            return Err("Unknown guide step.".to_string());
        };
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;

            let cur = step_status(&rec.progress, step).map(|s| s.to_string());
            if cur.as_deref() == status {
                drop(_guard);
                return self.sync_and_read_state(store, client, None);
            }
            push_undo_snapshot(rec);
            match status {
                None => {
                    rec.progress.remove(step_id);
                    if let Some(from) = &step.completion_from {
                        for legacy_id in from {
                            rec.progress.remove(legacy_id);
                        }
                    }
                }
                Some(st) => {
                    rec.progress.insert(step_id.to_string(), st.to_string());
                }
            }
            rec.updated_at = now_unix();
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn set_active_step(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        step_id: &str,
    ) -> Result<GuideStatePayload, String> {
        let (ds, _) = self.get_dataset();
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            let route = applicable_steps(rec.settings.as_ref(), &ds.steps);
            let Some(target_idx) = route.iter().position(|s| s.id == step_id) else {
                return Err("Selected step is not in this character's route.".to_string());
            };
            let current_next_idx = route
                .iter()
                .position(|s| step_status(&rec.progress, s).is_none());

            let mut next_prog = rec.progress.clone();
            for (i, st) in route.iter().enumerate().take(target_idx) {
                let cur = step_status(&rec.progress, st).map(|x| x.to_string());
                if cur.as_deref() == Some("deferred") {
                    next_prog.insert(st.id.clone(), "deferred".to_string());
                } else if let Some(c_idx) = current_next_idx {
                    if i >= c_idx && cur.is_none() {
                        next_prog.insert(st.id.clone(), "done".to_string());
                    }
                }
            }
            for st in route.iter().skip(target_idx) {
                next_prog.remove(&st.id);
                if let Some(from) = &st.completion_from {
                    for fid in from {
                        next_prog.remove(fid);
                    }
                }
            }

            if next_prog != rec.progress {
                push_undo_snapshot(rec);
                rec.progress = next_prog;
                rec.updated_at = now_unix();
                self.save_persisted(store, &persisted)?;
            }
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn set_step_note(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        step_id: &str,
        note: &str,
    ) -> Result<GuideStatePayload, String> {
        let trimmed = note.trim();
        if trimmed.chars().count() > 500 {
            return Err("Notes must be 500 characters or fewer.".to_string());
        }
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            if trimmed.is_empty() {
                rec.step_notes.remove(step_id);
            } else {
                rec.step_notes
                    .insert(step_id.to_string(), trimmed.to_string());
            }
            rec.updated_at = now_unix();
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn undo_progress(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
    ) -> Result<GuideStatePayload, String> {
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            if let Some(prev) = rec.history.pop() {
                rec.redo_history.push(rec.progress.clone());
                if rec.redo_history.len() > HISTORY_LIMIT {
                    rec.redo_history.remove(0);
                }
                rec.progress = prev;
                rec.updated_at = now_unix();
                self.save_persisted(store, &persisted)?;
            }
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    pub fn redo_progress(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
    ) -> Result<GuideStatePayload, String> {
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            if let Some(next_p) = rec.redo_history.pop() {
                rec.history.push(rec.progress.clone());
                if rec.history.len() > HISTORY_LIMIT {
                    rec.history.remove(0);
                }
                rec.progress = next_p;
                rec.updated_at = now_unix();
                self.save_persisted(store, &persisted)?;
            }
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    /// Explicitly catches up a character's route to `override_level` (or their live WoW level),
    /// skipping outleveled filler not in their quest log while preserving active quests, flight paths,
    /// class quests, raid attunements, and their latest essential class training milestone.
    pub fn catch_up_by_level(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        character_id: &str,
        override_level: Option<u32>,
    ) -> Result<GuideStatePayload, String> {
        let (ds, _) = self.get_dataset();
        let comp_chars = client
            .map(read_client_companion_chars)
            .unwrap_or_default();
        let skipped_count;
        let resolved_lvl;
        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let rec = persisted
                .characters
                .iter_mut()
                .find(|c| c.id == character_id)
                .ok_or_else(|| "Character not found.".to_string())?;
            if !route_ready(rec.settings.as_ref()) {
                return Err("Finish configuring Race, Class, and Route first.".to_string());
            }
            let live_opt = rec
                .char_key
                .as_deref()
                .and_then(|ck| comp_chars.iter().find(|cc| cc.live.char_key == ck))
                .map(|cc| &cc.live);
            let target_lvl = override_level
                .or_else(|| live_opt.map(|l| l.level))
                .unwrap_or(0);
            if !(2..=60).contains(&target_lvl) {
                return Err(
                    "Enter or sync a character level between 2 and 60 to run level catch-up."
                        .to_string(),
                );
            }
            resolved_lvl = target_lvl;
            let mut snap = rec.clone();
            skipped_count = apply_level_catch_up(&mut snap, target_lvl, live_opt, &ds.steps);
            if skipped_count > 0 {
                push_undo_snapshot(rec);
                rec.progress = snap.progress;
                rec.updated_at = now_unix();
                self.save_persisted(store, &persisted)?;
            }
        }
        self.push_sync_to_client(store, client);
        let mut payload = self.sync_and_read_state(store, client, None)?;
        payload.sync_note = Some(if skipped_count > 0 {
            format!(
                "Caught up to Level {} — skipped {} outleveled filler step{} (preserved flight paths, class quests & active log quests; Undo available).",
                resolved_lvl,
                skipped_count,
                if skipped_count == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "Route is already aligned with Level {} (no outleveled filler steps to skip).",
                resolved_lvl
            )
        });
        Ok(payload)
    }

    /// Exports 100% rizzydoors.com/guide-compatible JSON backup (`version: 1, guideId: "forever-session-1"`).
    pub fn export_backup_json(&self, store: &Store) -> Result<String, String> {
        let persisted = self.load_persisted(store);
        let chars: Vec<Value> = persisted
            .characters
            .iter()
            .map(|c| {
                let settings_val = match &c.settings {
                    Some(s) if !s.race.is_empty() || !s.class_name.is_empty() || !s.start.is_empty() => {
                        let eff_spec = normalize_spec_for_class(&s.class_name, &s.spec);
                        serde_json::json!({
                            "race": s.race,
                            "class": s.class_name,
                            "start": s.start,
                            "spec": eff_spec,
                        })
                    }
                    _ => Value::Null,
                };
                serde_json::json!({
                    "id": c.id,
                    "name": c.name,
                    "settings": settings_val,
                    "progress": c.progress,
                    "stepNotes": c.step_notes,
                    "history": c.history,
                    "redoHistory": c.redo_history,
                })
            })
            .collect();

        let out = serde_json::json!({
            "version": 1,
            "guideId": "forever-session-1",
            "lastCharacterId": persisted.last_character_id,
            "characters": chars,
        });
        serde_json::to_string_pretty(&out)
            .map_err(|e| format!("Failed exporting guide backup: {}", e))
    }

    /// Imports a rizzydoors.com/guide JSON backup, merging or appending characters without overwriting existing ones.
    pub fn import_backup_json(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        raw_json: &str,
    ) -> Result<GuideStatePayload, String> {
        let val: Value = serde_json::from_str(raw_json)
            .map_err(|e| format!("Invalid backup JSON: {}", e))?;
        let ver = val.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
        let gid = val.get("guideId").and_then(|v| v.as_str()).unwrap_or("");
        let Some(arr) = val.get("characters").and_then(|v| v.as_array()) else {
            return Err("Not a valid rizzydoors.com/guide backup file.".to_string());
        };
        if ver != 1 || gid != "forever-session-1" {
            return Err("Unsupported guide backup version or guideId.".to_string());
        }

        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            if persisted.characters.len() + arr.len() > MAX_CHARACTERS {
                return Err("Import would exceed the 100-character limit.".to_string());
            }

            let mut last_imported_id: Option<String> = None;
            for item in arr {
                let raw_name = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if raw_name.is_empty() {
                    continue;
                }
                let mut name = raw_name.to_string();
                let mut suffix = 1;
                while persisted
                    .characters
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(&name))
                {
                    let tail = format!(" (imported {})", suffix);
                    suffix += 1;
                    let max_base = 48usize.saturating_sub(tail.len());
                    let base: String = raw_name.chars().take(max_base).collect();
                    name = format!("{}{}", base, tail);
                }

                let mut id = make_char_id(&name, None);
                let mut id_suf = 2;
                while persisted.characters.iter().any(|c| c.id == id) {
                    id = format!("{}-{}", make_char_id(&name, None), id_suf);
                    id_suf += 1;
                }

                let settings = item
                    .get("settings")
                    .filter(|v| !v.is_null())
                    .and_then(|v| serde_json::from_value::<GuideRouteSettings>(v.clone()).ok());

                let mut progress = HashMap::new();
                if let Some(p_obj) = item.get("progress").and_then(|v| v.as_object()) {
                    for (k, v) in p_obj {
                        if let Some(st) = v.as_str() {
                            if matches!(st, "done" | "skipped" | "deferred") {
                                progress.insert(k.clone(), st.to_string());
                            }
                        }
                    }
                }

                let mut step_notes = HashMap::new();
                if let Some(n_obj) = item.get("stepNotes").and_then(|v| v.as_object()) {
                    for (k, v) in n_obj {
                        if let Some(nt) = v.as_str() {
                            let tr = nt.trim();
                            if !tr.is_empty() {
                                step_notes.insert(k.clone(), tr.chars().take(500).collect());
                            }
                        }
                    }
                }

                last_imported_id = Some(id.clone());
                persisted.characters.push(GuideCharacterRecord {
                    id,
                    name,
                    realm: None,
                    char_key: None,
                    client_id: client.map(|c| c.id.clone()),
                    settings,
                    progress,
                    step_notes,
                    history: Vec::new(),
                    redo_history: Vec::new(),
                    updated_at: now_unix(),
                    live: None,
                });
            }

            if let Some(lid) = last_imported_id {
                persisted.last_character_id = Some(lid.clone());
                if let Some(c) = client {
                    persisted.last_character_by_client.insert(c.id.clone(), lid);
                }
            }
            self.save_persisted(store, &persisted)?;
        }
        self.push_sync_to_client(store, client);
        self.sync_and_read_state(store, client, None)
    }

    // ========================================================================
    // Leveling Packs (JSON Export / Import / Share Code / Activate / Library)
    // ========================================================================

    fn load_pack_index(&self, store: &Store) -> Vec<LevelingPackSummary> {
        let path = packs_dir(store).join(LEVELING_PACKS_INDEX_FILE);
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<LevelingPackSummary>>(&s).ok())
            .unwrap_or_default()
    }

    fn save_pack_index(
        &self,
        store: &Store,
        entries: &[LevelingPackSummary],
    ) -> Result<(), String> {
        let dir = packs_dir(store);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating leveling_packs dir: {}", e))?;
        let path = dir.join(LEVELING_PACKS_INDEX_FILE);
        let tmp = path.with_extension("json.tmp");
        let raw = serde_json::to_string_pretty(entries)
            .map_err(|e| format!("Failed serializing pack index: {}", e))?;
        fs::write(&tmp, raw).map_err(|e| format!("Failed writing pack index: {}", e))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Failed saving pack index: {}", e))
    }

    fn load_pack_progress_map(
        &self,
        store: &Store,
    ) -> HashMap<String, HashMap<String, HashMap<String, String>>> {
        let path = packs_dir(store).join(LEVELING_PACK_PROGRESS_FILE);
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_pack_progress_map(
        &self,
        store: &Store,
        map: &HashMap<String, HashMap<String, HashMap<String, String>>>,
    ) {
        let dir = packs_dir(store);
        if fs::create_dir_all(&dir).is_ok() {
            if let Ok(raw) = serde_json::to_string(map) {
                let _ = fs::write(dir.join(LEVELING_PACK_PROGRESS_FILE), raw);
            }
        }
    }

    pub fn list_packs(&self, store: &Store) -> LevelingPacksState {
        let (active_id, _) = self.get_active_pack_info();
        let builtin_ds = load_builtin_enriched(store).0;
        let mut packs = vec![LevelingPackSummary {
            id: BUILTIN_LEVELING_PACK_ID.to_string(),
            name: BUILTIN_LEVELING_PACK_NAME.to_string(),
            tagline: "QuestieDB-verified 1–60 Horde route with Lv 57 Mount Hyjal, Riverglades, revamped Azshara & 1.60.1 class builds.".to_string(),
            description: "Official built-in LiteForge WoW Forever 1–60 Horde leveling guide and gold-optimized class/spec skill & talent plan.".to_string(),
            flavor: "forever".to_string(),
            faction: "horde".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            tags: vec![
                "forever".into(),
                "horde".into(),
                "1-60".into(),
                "hyjal".into(),
                "gold-saver".into(),
            ],
            author: "LiteForge".to_string(),
            step_count: builtin_ds.steps.len(),
            chapter_count: builtin_ds.chapters.len(),
            is_builtin: true,
            is_active: active_id == BUILTIN_LEVELING_PACK_ID,
            server_id: None,
            updated_at: 0,
        }];

        for mut entry in self.load_pack_index(store) {
            if entry.id == BUILTIN_LEVELING_PACK_ID {
                continue;
            }
            if packs_dir(store).join(format!("{}.json", entry.id)).is_file() {
                entry.is_builtin = false;
                entry.is_active = entry.id == active_id;
                packs.push(entry);
            }
        }

        LevelingPacksState {
            active_pack_id: active_id,
            packs,
        }
    }

    pub fn read_pack_file(
        &self,
        store: &Store,
        pack_id: Option<&str>,
    ) -> Result<LevelingPackFile, String> {
        let (active_id, _) = self.get_active_pack_info();
        let target_id = pack_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(active_id.as_str());

        if target_id == BUILTIN_LEVELING_PACK_ID {
            let (ds, _) = load_builtin_enriched(store);
            return Ok(LevelingPackFile {
                format: "liteforge-leveling-pack".to_string(),
                format_version: 1,
                pack: LevelingPackMeta {
                    id: "my-forever-1-60-pack".to_string(),
                    name: format!("{} (Custom Fork)", BUILTIN_LEVELING_PACK_NAME),
                    tagline: "Customized WoW Forever 1–60 leveling route & class build pack.".to_string(),
                    description: "Exported from LiteForge's Official WoW Forever 1–60 pack — edit steps, chapters, paths, or classGuides and import or publish!".to_string(),
                    flavor: "forever".to_string(),
                    faction: "horde".to_string(),
                    version: "1.0.0".to_string(),
                    tags: vec!["forever".into(), "horde".into(), "1-60".into()],
                    author: String::new(),
                    server_id: None,
                    updated_at: now_unix(),
                },
                dataset: ds,
            });
        }

        let file_path = packs_dir(store).join(format!("{}.json", target_id));
        let raw = fs::read_to_string(&file_path)
            .map_err(|_| format!("Leveling pack '{}' was not found locally.", target_id))?;
        serde_json::from_str::<LevelingPackFile>(&raw)
            .map_err(|e| format!("Invalid leveling pack JSON: {}", e))
    }

    pub fn export_pack_json(
        &self,
        store: &Store,
        pack_id: Option<&str>,
    ) -> Result<String, String> {
        let file = self.read_pack_file(store, pack_id)?;
        serde_json::to_string_pretty(&file)
            .map_err(|e| format!("Failed formatting leveling pack JSON: {}", e))
    }

    pub fn encode_pack_share_code(
        &self,
        store: &Store,
        pack_id: Option<&str>,
    ) -> Result<String, String> {
        let file = self.read_pack_file(store, pack_id)?;
        let raw = serde_json::to_vec(&file)
            .map_err(|e| format!("Failed serializing leveling pack: {}", e))?;
        let mut enc = GzEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&raw)
            .map_err(|e| format!("Failed compressing share code: {}", e))?;
        let gz = enc
            .finish()
            .map_err(|e| format!("Failed finalizing share code: {}", e))?;
        Ok(format!(
            "LFG1:{}",
            base64::engine::general_purpose::STANDARD.encode(gz)
        ))
    }

    pub fn parse_leveling_pack_input(raw: &str) -> Result<LevelingPackFile, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("Paste a Leveling Pack JSON or LFG1: share code first.".to_string());
        }

        let json_bytes: Vec<u8> = if let Some(b64) = trimmed.strip_prefix("LFG1:") {
            let gz = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|_| "That LFG1: share code looks incomplete or damaged.".to_string())?;
            let mut dec = GzDecoder::new(&gz[..]);
            let mut out = Vec::new();
            dec.read_to_end(&mut out)
                .map_err(|_| "Could not decompress that LFG1: share code.".to_string())?;
            out
        } else {
            trimmed.as_bytes().to_vec()
        };

        let val: Value = serde_json::from_slice(&json_bytes).map_err(|e| {
            format!(
                "Invalid JSON in leveling pack (check for trailing commas or syntax errors): {}",
                e
            )
        })?;

        if val.get("dataset").is_some() && val.get("pack").is_some() {
            let mut parsed: LevelingPackFile = serde_json::from_value(val)
                .map_err(|e| format!("Leveling pack schema error: {}", e))?;
            if parsed.dataset.steps.is_empty() {
                return Err("Leveling pack dataset must contain at least 1 step.".to_string());
            }
            if parsed.pack.name.trim().is_empty() {
                parsed.pack.name = parsed.dataset.title.clone();
            }
            return Ok(parsed);
        }

        // Also accept a bare GuideDataset JSON (e.g. edited forever_guide.json / rizzydoors format)
        let ds: GuideDataset = serde_json::from_value(val).map_err(|e| {
            format!(
                "JSON did not match LevelingPackFile or GuideDataset schema: {}",
                e
            )
        })?;
        if ds.steps.is_empty() {
            return Err("Leveling guide JSON must contain at least 1 step.".to_string());
        }
        let title = if ds.title.trim().is_empty() {
            "Custom Leveling Pack".to_string()
        } else {
            ds.title.trim().to_string()
        };
        Ok(LevelingPackFile {
            format: "liteforge-leveling-pack".to_string(),
            format_version: 1,
            pack: LevelingPackMeta {
                id: sanitize_pack_id(&ds.id),
                name: title,
                tagline: format!("Custom leveling pack ({} steps)", ds.steps.len()),
                description: String::new(),
                flavor: "forever".to_string(),
                faction: "horde".to_string(),
                version: "1.0.0".to_string(),
                tags: vec!["custom".into()],
                author: String::new(),
                server_id: None,
                updated_at: now_unix(),
            },
            dataset: ds,
        })
    }

    pub fn save_leveling_pack_file(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        mut file: LevelingPackFile,
        activate: bool,
    ) -> Result<LevelingPackSummary, String> {
        if file.dataset.steps.is_empty() {
            return Err("Leveling pack must include at least 1 step.".to_string());
        }
        let dir = packs_dir(store);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating leveling_packs dir: {}", e))?;

        let mut index = self.load_pack_index(store);
        // Match existing pack by server_id first, otherwise sanitize requested id
        let resolved_id = if let Some(sid) = file
            .pack
            .server_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            index
                .iter()
                .find(|p| p.server_id.as_deref() == Some(sid))
                .map(|p| p.id.clone())
                .unwrap_or_else(|| sanitize_pack_id(sid))
        } else {
            sanitize_pack_id(&file.pack.id)
        };

        file.pack.id = resolved_id.clone();
        file.pack.updated_at = now_unix();
        if file.pack.name.trim().is_empty() {
            file.pack.name = "Custom Leveling Pack".to_string();
        }
        if file.pack.tagline.trim().is_empty() {
            file.pack.tagline = format!("{} steps", file.dataset.steps.len());
        }

        let summary = LevelingPackSummary {
            id: resolved_id.clone(),
            name: file.pack.name.trim().to_string(),
            tagline: file.pack.tagline.trim().to_string(),
            description: file.pack.description.trim().to_string(),
            flavor: if file.pack.flavor.trim().is_empty() {
                "forever".to_string()
            } else {
                file.pack.flavor.trim().to_string()
            },
            faction: if file.pack.faction.trim().is_empty() {
                "horde".to_string()
            } else {
                file.pack.faction.trim().to_string()
            },
            version: if file.pack.version.trim().is_empty() {
                "1.0.0".to_string()
            } else {
                file.pack.version.trim().to_string()
            },
            tags: file.pack.tags.clone(),
            author: if file.pack.author.trim().is_empty() {
                "Local".to_string()
            } else {
                file.pack.author.trim().to_string()
            },
            step_count: file.dataset.steps.len(),
            chapter_count: file.dataset.chapters.len(),
            is_builtin: false,
            is_active: activate || self.get_active_pack_info().0 == resolved_id,
            server_id: file.pack.server_id.clone(),
            updated_at: file.pack.updated_at,
        };

        let raw = serde_json::to_string_pretty(&file)
            .map_err(|e| format!("Failed serializing leveling pack: {}", e))?;
        let dest = dir.join(format!("{}.json", resolved_id));
        fs::write(&dest, raw).map_err(|e| format!("Failed writing leveling pack: {}", e))?;

        if let Some(existing) = index.iter_mut().find(|e| e.id == resolved_id) {
            *existing = summary.clone();
        } else {
            index.insert(0, summary.clone());
        }
        self.save_pack_index(store, &index)?;

        if activate || self.get_active_pack_info().0 == resolved_id {
            let _ = self.activate_pack(store, client, &resolved_id)?;
        }

        Ok(summary)
    }

    pub fn import_pack_input(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        raw_input: &str,
        activate: bool,
    ) -> Result<LevelingPackSummary, String> {
        let parsed = Self::parse_leveling_pack_input(raw_input)?;
        self.save_leveling_pack_file(store, client, parsed, activate)
    }

    pub fn update_local_pack_server_meta(
        &self,
        store: &Store,
        local_pack_id: &str,
        server_id: &str,
        author: &str,
        version: &str,
        name: &str,
        tagline: &str,
        description: &str,
        flavor: &str,
        faction: &str,
        tags: &[String],
    ) -> Result<(), String> {
        if local_pack_id == BUILTIN_LEVELING_PACK_ID {
            return Ok(());
        }
        let mut file = self.read_pack_file(store, Some(local_pack_id))?;
        file.pack.server_id = Some(server_id.to_string());
        file.pack.author = author.to_string();
        file.pack.version = version.to_string();
        file.pack.name = name.to_string();
        file.pack.tagline = tagline.to_string();
        file.pack.description = description.to_string();
        file.pack.flavor = flavor.to_string();
        file.pack.faction = faction.to_string();
        file.pack.tags = tags.to_vec();
        file.pack.updated_at = now_unix();

        let dest = packs_dir(store).join(format!("{}.json", local_pack_id));
        if let Ok(raw) = serde_json::to_string_pretty(&file) {
            let _ = fs::write(dest, raw);
        }

        let mut index = self.load_pack_index(store);
        if let Some(entry) = index.iter_mut().find(|e| e.id == local_pack_id) {
            entry.server_id = Some(server_id.to_string());
            entry.author = author.to_string();
            entry.version = version.to_string();
            entry.name = name.to_string();
            entry.tagline = tagline.to_string();
            entry.description = description.to_string();
            entry.flavor = flavor.to_string();
            entry.faction = faction.to_string();
            entry.tags = tags.to_vec();
            entry.updated_at = file.pack.updated_at;
            let _ = self.save_pack_index(store, &index);
        }
        if self.get_active_pack_info().0 == local_pack_id {
            let mut ap = self.active_pack.write().unwrap_or_else(|e| e.into_inner());
            ap.1 = name.to_string();
        }
        Ok(())
    }

    pub fn activate_pack(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        pack_id: &str,
    ) -> Result<LevelingPacksState, String> {
        let target = pack_id.trim();
        let (new_ds, new_src, new_name) = if target.is_empty() || target == BUILTIN_LEVELING_PACK_ID
        {
            let (ds, src) = load_builtin_enriched(store);
            (ds, src, BUILTIN_LEVELING_PACK_NAME.to_string())
        } else {
            let file = self.read_pack_file(store, Some(target))?;
            (
                enrich_custom_dataset(file.dataset),
                format!("pack:{}", file.pack.id),
                file.pack.name,
            )
        };

        let target_id = if target.is_empty() {
            BUILTIN_LEVELING_PACK_ID
        } else {
            target
        };

        {
            let _guard = self.state_lock.lock().unwrap_or_else(|e| e.into_inner());
            let mut persisted = self.load_persisted(store);
            let prev_id = persisted
                .active_pack_id
                .clone()
                .unwrap_or_else(|| BUILTIN_LEVELING_PACK_ID.to_string());

            if prev_id != target_id {
                let mut prog_map = self.load_pack_progress_map(store);
                for ch in &mut persisted.characters {
                    prog_map
                        .entry(ch.id.clone())
                        .or_default()
                        .insert(prev_id.clone(), ch.progress.clone());
                    ch.progress = prog_map
                        .get(&ch.id)
                        .and_then(|m| m.get(target_id))
                        .cloned()
                        .unwrap_or_default();
                    ch.history.clear();
                    ch.redo_history.clear();
                }
                self.save_pack_progress_map(store, &prog_map);
            }

            persisted.active_pack_id = Some(target_id.to_string());
            self.save_persisted(store, &persisted)?;
        }

        {
            let mut ds_guard = self.dataset.write().unwrap_or_else(|e| e.into_inner());
            *ds_guard = Arc::new((new_ds, new_src));
        }
        {
            let mut ap_guard = self.active_pack.write().unwrap_or_else(|e| e.into_inner());
            *ap_guard = (target_id.to_string(), new_name);
        }

        if let Some(c) = client {
            let dest = crate::companion::companion_guide_dir(c);
            if dest.join("LiteForgeCompanion_Guide.toc").is_file() {
                let _ = self.write_companion_guide_files(&dest, store);
            }
        }

        Ok(self.list_packs(store))
    }

    pub fn delete_local_pack(
        &self,
        store: &Store,
        client: Option<&WowClient>,
        pack_id: &str,
    ) -> Result<LevelingPacksState, String> {
        let target = pack_id.trim();
        if target == BUILTIN_LEVELING_PACK_ID {
            return Err("The official built-in leveling pack cannot be deleted.".to_string());
        }
        let _ = fs::remove_file(packs_dir(store).join(format!("{}.json", target)));
        let mut index = self.load_pack_index(store);
        index.retain(|p| p.id != target);
        self.save_pack_index(store, &index)?;

        if self.get_active_pack_info().0 == target {
            return self.activate_pack(store, client, BUILTIN_LEVELING_PACK_ID);
        }
        Ok(self.list_packs(store))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn bundled_guide_steps_pass_structural_schema_validation() {
        let valid_cats = [
            "accept",
            "turn-in",
            "objectives",
            "train",
            "supplies",
            "travel",
            "note",
        ];
        for (name, raw) in [
            ("forever_guide.json", BUNDLED_GUIDE_JSON),
            ("forever_guide_30_60.json", BUNDLED_GUIDE_30_60_JSON),
        ] {
            let v: serde_json::Value = serde_json::from_str(raw).unwrap();
            let steps = v["steps"].as_array().unwrap();
            let mut seen_ids = std::collections::HashSet::new();
            for st in steps {
                let id = st["id"].as_str().expect("step must have string id");
                assert!(
                    seen_ids.insert(id.to_string()),
                    "duplicate step id {id} in {name}"
                );
                let cat = st["category"].as_str().expect("step must have category");
                assert!(
                    valid_cats.contains(&cat),
                    "invalid category '{cat}' on step {id} in {name}"
                );
                if let Some(lvl) = st["targetLevel"].as_i64() {
                    assert!(
                        (1..=60).contains(&lvl),
                        "out-of-range targetLevel {lvl} on step {id} in {name}"
                    );
                }
            }
        }
    }

    #[test]
    fn bundled_forever_guide_parses_and_resolves_routes_for_all_race_class_combos() {
        let raw_ds: GuideDataset =
            serde_json::from_str(BUNDLED_GUIDE_JSON).expect("valid bundled JSON");
        let ds = enrich_dataset(raw_ds);
        assert_eq!(ds.id, "forever-session-1");
        assert!(ds.steps.len() > 1500);

        for &race in RACES {
            for &cls in CLASSES {
                if !class_available_for_race(race, cls) {
                    continue;
                }
                for &start in STARTS {
                    let settings = GuideRouteSettings {
                        race: race.to_string(),
                        class_name: cls.to_string(),
                        start: start.to_string(),
                        ..Default::default()
                    };
                    let route = applicable_steps(Some(&settings), &ds.steps);
                    assert!(
                        route.len() > 500,
                        "expected >500 steps for {race}/{cls}/{start}, got {}",
                        route.len()
                    );
                }
            }
        }
    }

    #[test]
    fn quest_inference_advances_steps_and_catches_up_mid_level_character() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        let settings = GuideRouteSettings {
            race: "undead".to_string(),
            class_name: "warlock".to_string(),
            start: "durotar".to_string(),
            ..Default::default()
        };
        let route = applicable_steps(Some(&settings), &ds.steps);
        assert_eq!(route[0].id, "s1-0541"); // Accept Rude Awakening (363)

        let mut rec = GuideCharacterRecord {
            id: "forever-blackhearts".to_string(),
            name: "Blackhearts".to_string(),
            realm: Some("Forever".to_string()),
            char_key: Some("Forever - Blackhearts".to_string()),
            client_id: None,
            settings: Some(settings.clone()),
            progress: HashMap::new(),
            step_notes: HashMap::new(),
            history: Vec::new(),
            redo_history: Vec::new(),
            updated_at: 100,
            live: None,
        };

        // Simulate turning in Rude Awakening (363) and accepting The Mindless Ones (364) with completed objectives
        let live = GuideCompanionLive {
            char_key: "Forever - Blackhearts".to_string(),
            name: "Blackhearts".to_string(),
            realm: "Forever".to_string(),
            class_file: "WARLOCK".to_string(),
            race_key: Some("undead".to_string()),
            level: 3,
            xp: Some(450),
            xp_max: Some(1400),
            zone: Some("Tirisfal Glades".to_string()),
            sub_zone: Some("Deathknell".to_string()),
            x: Some(30.9),
            y: Some(66.1),
            last_seen: 1797500000,
            bind_location: None,
            completed_quest_ids: vec![363],
            active_quests: vec![GuideActiveQuestLive {
                quest_id: 364,
                complete: true,
                objectives_text: Some("8/8 Mindless Zombie; 8/8 Wretched Zombie".to_string()),
            }],
        };

        let updated = apply_quest_inference(&mut rec, &live, &ds.steps, true);
        assert!(updated >= 3);
        assert_eq!(rec.progress.get("s1-0541").map(|s| s.as_str()), Some("done"));
        assert_eq!(rec.progress.get("s1-0544").map(|s| s.as_str()), Some("done"));
    }

    #[test]
    fn backup_import_export_roundtrips_with_rizzydoors_schema() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);

        let sample_backup = r#"{
          "version": 1,
          "guideId": "forever-session-1",
          "lastCharacterId": "abc-123",
          "characters": [
            {
              "id": "abc-123",
              "name": "Thrall",
              "settings": { "race": "orc", "class": "shaman", "start": "durotar" },
              "progress": { "s1-0615": "done", "s1-0616": "deferred" },
              "stepNotes": { "s1-0616": "Do after bags" },
              "history": [],
              "redoHistory": []
            }
          ]
        }"#;

        let state = svc.import_backup_json(&store, None, sample_backup).unwrap();
        assert_eq!(state.characters.len(), 1);
        assert_eq!(state.characters[0].name, "Thrall");
        assert_eq!(
            state.characters[0].progress.get("s1-0615").map(|s| s.as_str()),
            Some("done")
        );

        let exported = svc.export_backup_json(&store).unwrap();
        let parsed: Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["guideId"], "forever-session-1");
        assert_eq!(parsed["characters"][0]["settings"]["class"], "shaman");

        let lua_data = generate_guide_data_lua(&svc.get_dataset().0);
        assert!(lua_data.contains("LiteForgeGuideData = {"));
        assert!(lua_data.contains("end)(LiteForgeGuideData.steps)"));
    }

    #[test]
    fn generated_lua_and_companion_hud_execute_end_to_end_in_lua51() {
        let luajit = ["/opt/homebrew/bin/luajit", "/usr/local/bin/luajit", "luajit"]
            .into_iter()
            .find(|bin| {
                std::process::Command::new(bin)
                    .arg("-v")
                    .output()
                    .map(|o| o.status.success())
                    .unwrap_or(false)
            });
        let Some(luajit_bin) = luajit else {
            return; // Skip gracefully on CI machines without luajit
        };

        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);
        svc.write_companion_guide_files(tmp.path(), &store).unwrap();

        let data_path = tmp.path().join("LiteForgeGuideData.lua");
        let sync_path = tmp.path().join("LiteForgeGuideSync.lua");
        let apps_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let comp_path = apps_dir.join("addon/LiteForgeCompanion/LiteForgeCompanion.lua");
        let cd_path = apps_dir.join("addon/LiteForgeCompanion_Cooldowns/Cooldowns.lua");
        let guide_path = apps_dir.join("addon/LiteForgeCompanion_Guide/Guide.lua");
        let codex_path = apps_dir.join("addon/LiteForgeCompanion_Codex/Codex.lua");

        let harness = format!(
            r#"
            -- Minimal WoW API mock for Lua 5.1 runtime verification
            SlashCmdList = {{}}
            local registeredEvents = {{}}
            local function makeMockWidget()
              local w = {{ shown = true, text = "", width = 338, height = 24 }}
              local mt = {{
                __index = function(t, k)
                  if k == "IsShown" then return function(self) return self.shown end end
                  if k == "Show" then return function(self) self.shown = true end end
                  if k == "Hide" then return function(self) self.shown = false end end
                  if k == "SetShown" then return function(self, v) self.shown = not not v end end
                  if k == "SetText" then return function(self, s) self.text = tostring(s or "") end end
                  if k == "GetText" then return function(self) return self.text end end
                  if k == "GetStringHeight" then return function() return 24 end end
                  if k == "GetWidth" then return function(self) return self.width end end
                  if k == "SetWidth" then return function(self, v) self.width = v end end
                  if k == "SetHeight" then return function(self, v) self.height = v end end
                  if k == "SetSize" then return function(self, ww, hh) self.width = ww; self.height = hh end end
                  if k == "GetPoint" then return function() return "TOPLEFT", nil, "TOPLEFT", 20, -120 end end
                  if k == "GetEffectiveScale" then return function() return 1 end end
                  if k == "GetCenter" then return function() return 100, 100 end end
                  if k == "CreateTexture" or k == "CreateFontString" then return function() return makeMockWidget() end end
                  if k == "RegisterEvent" then return function(_, ev) registeredEvents[ev] = true end end
                  if k == "SetScript" then return function(self, name, fn) self["_script_" .. name] = fn end end
                  return function() end
                end
              }}
              return setmetatable(w, mt)
            end
            UIParent = makeMockWidget()
            Minimap = makeMockWidget()
            local createdFrames = {{}}
            function CreateFrame(_, name)
              local f = makeMockWidget()
              createdFrames[#createdFrames + 1] = f
              if name then _G[name] = f end
              return f
            end
            function GetBuildInfo() return "1.60.1", "60000", "Dec 2026", 16001 end
            local mockPlayerLevel = 4
            function UnitName() return "Blackhearts" end
            function GetRealmName() return "Forever" end
            function UnitClass() return "Warlock", "WARLOCK" end
            function UnitRace() return "Undead", "Scourge" end
            function UnitLevel() return mockPlayerLevel end
            function UnitXP() return 800 end
            function UnitXPMax() return 2100 end
            function GetRealZoneText() return "Tirisfal Glades" end
            function GetSubZoneText() return "Deathknell" end
            function GetPlayerFacing() return 0.5 end
            function time() return 1797539000 end
            function GetTime() return 500 end
            C_Map = {{
              GetBestMapForUnit = function() return 1420 end,
              GetPlayerMapPosition = function()
                return {{ GetXY = function() return 0.308, 0.662 end }}
              end,
            }}
            local completed = {{ [363] = true }}
            local active = {{ [364] = true }}
            C_QuestLog = {{
              IsQuestFlaggedCompleted = function(qid) return completed[qid] == true end,
              IsOnQuest = function(qid) return active[qid] == true end,
              IsComplete = function(qid) return false end,
              GetQuestObjectives = function(qid)
                if qid == 364 then
                  return {{
                    {{ text = "5/8 Mindless Zombie slain", finished = false }},
                    {{ text = "8/8 Wretched Zombie slain", finished = true }},
                  }}
                end
                return {{}}
              end,
              GetNumQuestWatches = function() return 0 end,
              AddQuestWatch = function() end,
              RemoveQuestWatch = function() end,
            }}

            -- Load Core first, then Cooldowns, Guide Data/Sync + Guide child addon, and Codex child addon
            assert(loadfile({comp}))("LiteForgeCompanion")
            assert(loadfile({cd}))("LiteForgeCompanion_Cooldowns")
            dofile({data})
            dofile({sync})
            assert(loadfile({guide}))("LiteForgeCompanion_Guide")
            assert(loadfile({codex}))("LiteForgeCompanion_Codex")

            -- Verify BigWigs-style child addon management through Core
            assert(LiteForgeCompanionCore.isModuleActive("guide") == true, "guide active by default")
            assert(LiteForgeCompanionCore.isModuleActive("cooldowns") == true, "cooldowns active by default")
            assert(LiteForgeCompanionCore.isModuleActive("codex") == true, "codex active by default")
            SlashCmdList["LITEFORGECOMPANION"]("modules")
            SlashCmdList["LITEFORGECOMPANION"]("disable codex")
            assert(LiteForgeCompanionCore.isModuleActive("codex") == false, "codex disabled via Core")
            SlashCmdList["LITEFORGECOMPANION"]("enable codex")
            assert(LiteForgeCompanionCore.isModuleActive("codex") == true, "codex re-enabled via Core")

            -- Fire PLAYER_LOGIN on the event frame
            for _, f in ipairs(createdFrames) do
              if f._script_OnEvent then
                f:_script_OnEvent("PLAYER_LOGIN")
              end
            end

            local rec = LiteForgeCompanionDB.characters["Forever - Blackhearts"]
            assert(rec ~= nil, "character record created")
            assert(rec.raceKey == "undead", "Undead/Scourge normalized to undead")
            assert(rec.guide.settings.race == "undead", "auto-inferred race")
            assert(rec.guide.settings.class == "warlock", "auto-inferred class")
            assert(rec.guide.settings.start == "durotar", "auto-inferred route")
            assert(rec.guide.progress["s1-0541"] == "done", "Rude Awakening accept done")
            assert(rec.guide.progress["s1-0542"] == "done", "Rude Awakening turn-in done")
            assert(rec.guide.progress["s1-0543"] == "done", "The Mindless Ones accept done")
            assert(rec.guide.hud.shown == true, "HUD auto-shown for <60 Forever Horde char")

            -- Simulate turning in 364, accepting 3901/3099/376, turning in 3099 via QUEST_TURNED_IN
            -- BEFORE IsQuestFlaggedCompleted flips on the server -> s1-1113 auto-completes immediately,
            -- making s1-0552 ("Train level 2 skills.") the active step!
            completed[364] = true
            active[364] = nil
            active[3901] = true
            active[3099] = true
            active[376] = true
            for _, f in ipairs(createdFrames) do
              if f._script_OnEvent then
                f:_script_OnEvent("QUEST_TURNED_IN", 3099)
              end
            end
            assert(rec.guide.progress["s1-1113"] == "done", "instant QUEST_TURNED_IN completion")
            assert(rec.guide.progress["s1-0552"] == nil, "Train level 2 skills is now active")

            -- Open and close trainer -> s1-0552 ("Train level 2 skills.") auto-completes!
            for _, f in ipairs(createdFrames) do
              if f._script_OnEvent then
                f:_script_OnEvent("TRAINER_SHOW")
                f:_script_OnEvent("TRAINER_CLOSED")
              end
            end
            assert(rec.guide.progress["s1-0552"] == "done", "Train level 2 skills auto-completed on TRAINER_CLOSED")

            -- Seed a second addon-tracked character (Tauren Druid) and verify Tauren Step #1 (s1-0001 = 747)
            LiteForgeCompanionDB.characters["Forever - Cairne"] = {{
              name = "Cairne",
              realm = "Forever",
              class = "DRUID",
              level = 2,
              lastSeen = 1797538000,
              cooldowns = {{}},
              guide = {{ progress = {{}}, stepNotes = {{}}, history = {{}}, hud = {{}} }},
            }}

            -- Verify classGuides & dual Warrior/Paladin specs loaded cleanly in Lua 5.1
            assert(type(LiteForgeGuideData.classGuides) == "table", "classGuides table exists")
            assert(#LiteForgeGuideData.classGuides.warrior.specs == 2, "Warrior has Arms & Prot specs")
            assert(#LiteForgeGuideData.classGuides.paladin.specs == 2, "Paladin has Ret & Prot specs")
            assert(LiteForgeGuideData.classGuides.warlock.defaultSpec == "affliction", "Warlock defaults to affliction")
            assert(#LiteForgeGuideData.steps > 2200, "1-60 guide steps loaded in Lua 5.1")
            assert(rec.guide.settings.spec == "affliction", "auto-inferred opinionated Warlock spec")

            -- Test slash commands including /lc catchup after simulating a dungeon grind to Level 35
            SlashCmdList["LITEFORGECOMPANION"]("sync")
            SlashCmdList["LITEFORGECOMPANION"]("guide")
            SlashCmdList["LITEFORGECOMPANION"]("guide")
            mockPlayerLevel = 35
            for _, f in ipairs(createdFrames) do
              if f._script_OnEvent then
                f:_script_OnEvent("PLAYER_LEVEL_UP", 35)
              end
            end
            assert(rec.guide.progress["s1-0600"] == "skipped", "low-level Brill training skipped by Lv 35 catchup")
            assert(#rec.guide.history >= 1, "catchup pushed Undo snapshot")

            -- QA Regression 1: Manual Skip via HUD must STICK even when step.lvl >= playerLevel (not self-reverted!)
            local druidRec = LiteForgeCompanionDB.characters["Forever - Cairne"]
            druidRec.level = 25
            druidRec.guide.settings = {{ race = "tauren", class = "druid", start = "tauren", spec = "feral" }}
            druidRec.guide.progress["s1-3108"] = "skipped"
            druidRec.guide.manualSkips = {{ ["s1-3108"] = true }}
            SlashCmdList["LITEFORGECOMPANION"]("guide")
            assert(druidRec.guide.progress["s1-3108"] == "skipped", "manualSkip must never be reverted by self-healer")
            assert(type(LiteForgeGuideData.steps) == "table", "guide steps loaded cleanly")

            -- QA Regression 2: Non-manual stale skip at >= playerLevel IS cleared by self-healer
            druidRec.guide.progress["s1-3006"] = "skipped"
            druidRec.guide.manualSkips["s1-3006"] = nil
            -- Toggle HUD off then on to trigger refreshGuideHUD self-heal on player record
            mockPlayerName = "Cairne"
            mockPlayerClass = "DRUID"
            mockPlayerRace = "Tauren"
            mockPlayerLevel = 25
            for _, f in ipairs(createdFrames) do
              if f._script_OnEvent then
                f:_script_OnEvent("PLAYER_LEVEL_UP", 25)
              end
            end
            assert(druidRec.guide.progress["s1-3108"] == "skipped", "manual skip stays skipped after event refresh")
            "#,
            data = lua_quote(&data_path.to_string_lossy()),
            sync = lua_quote(&sync_path.to_string_lossy()),
            comp = lua_quote(&comp_path.to_string_lossy()),
            cd = lua_quote(&cd_path.to_string_lossy()),
            guide = lua_quote(&guide_path.to_string_lossy()),
            codex = lua_quote(&codex_path.to_string_lossy()),
        );

        let harness_path = tmp.path().join("test_harness.lua");
        fs::write(&harness_path, harness).unwrap();
        let output = std::process::Command::new(luajit_bin)
            .arg(&harness_path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Lua 5.1 harness failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn enrich_dataset_resolves_100_percent_of_accept_and_turn_in_quest_ids() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        let dummy_settings = GuideRouteSettings {
            race: "tauren".to_string(),
            class_name: "warrior".to_string(),
            start: "tauren".to_string(),
            ..Default::default()
        };
        for step in &ds.steps {
            if matches!(step.category.as_str(), "accept" | "turn-in") {
                let has_qid = step.quest_id.is_some()
                    || step.quest_ids.as_ref().map_or(false, |v| !v.is_empty())
                    || !step_required_quest_ids(step, &dummy_settings).is_empty();
                assert!(
                    has_qid,
                    "expected quest ID on {} step {}: {}",
                    step.category, step.id, step.text
                );
            }
        }
        // Verify Tauren Step #1 (s1-0001) and Sparring Match (s1-0057) specifically
        let s1 = ds.steps.iter().find(|s| s.id == "s1-0001").unwrap();
        assert_eq!(s1.quest_id, Some(747));
        let sparring = ds.steps.iter().find(|s| s.id == "s1-0057").unwrap();
        assert_eq!(
            sparring.quest_objectives.as_ref().unwrap()[0].quest_id,
            Some(99108)
        );
    }

    #[test]
    fn progress_only_objectives_do_not_block_and_partial_objectives_auto_advance() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        let orc_settings = GuideRouteSettings {
            race: "orc".to_string(),
            class_name: "warrior".to_string(),
            start: "durotar".to_string(),
            ..Default::default()
        };
        let s_travel_sarkoth = ds.steps.iter().find(|s| s.id == "s1-0843").unwrap();
        assert!(
            step_required_quest_ids(s_travel_sarkoth, &orc_settings).is_empty(),
            "s1-0843 has only action=progress objectives so required quest IDs must be empty"
        );
        let s_kill_sarkoth = ds.steps.iter().find(|s| s.id == "s1-0632").unwrap();
        assert_eq!(
            step_required_quest_ids(s_kill_sarkoth, &orc_settings),
            vec![790],
            "s1-0632 must only require Sarkoth (790), not progress quests 4402/789"
        );

        // Partial objective test: Marla's Last Wish (6395) step s1-0573 ("Kill Samuel Fipps and loot Samuel's Remains.")
        let undead_settings = GuideRouteSettings {
            race: "undead".to_string(),
            class_name: "warlock".to_string(),
            start: "durotar".to_string(),
            ..Default::default()
        };
        let mut rec = GuideCharacterRecord {
            id: "forever-lock".to_string(),
            name: "Lock".to_string(),
            realm: Some("Forever".to_string()),
            char_key: Some("Forever - Lock".to_string()),
            client_id: None,
            settings: Some(undead_settings),
            progress: HashMap::new(),
            step_notes: HashMap::new(),
            history: Vec::new(),
            redo_history: Vec::new(),
            updated_at: 100,
            live: None,
        };
        let live = GuideCompanionLive {
            char_key: "Forever - Lock".to_string(),
            name: "Lock".to_string(),
            realm: "Forever".to_string(),
            class_file: "WARLOCK".to_string(),
            race_key: Some("undead".to_string()),
            level: 5,
            xp: None,
            xp_max: None,
            zone: Some("Tirisfal Glades".to_string()),
            sub_zone: None,
            x: None,
            y: None,
            last_seen: 1797500000,
            bind_location: Some("Razor Hill".to_string()),
            completed_quest_ids: vec![363, 364, 376],
            active_quests: vec![GuideActiveQuestLive {
                quest_id: 6395,
                complete: false,
                objectives_text: Some(
                    "Samuel's Remains: 1/1;Samuel's Remains Buried: 0/1".to_string(),
                ),
            }],
        };
        apply_quest_inference(&mut rec, &live, &ds.steps, false);
        assert_eq!(
            rec.progress.get("s1-0573").map(|s| s.as_str()),
            Some("done"),
            "partial objective Samuel's Remains 1/1 auto-completes s1-0573 before grave burial"
        );
        assert_eq!(
            rec.progress.get("s1-0575").map(|s| s.as_str()),
            None,
            "full grave burial step s1-0575 stays pending until 6395 is complete"
        );
        assert_eq!(
            rec.progress.get("s1-0834").map(|s| s.as_str()),
            Some("done"),
            "hearthstone bind to Razor Hill auto-completes s1-0834"
        );
    }

    #[test]
    fn character_select_uses_addon_tracked_chars_ignores_raw_wtf_dirs_and_scopes_by_client() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().join("store"));
        let svc = GuideService::new(&store);

        // Build a Forever client whose custom path points directly at Interface/AddOns
        let forever_root = tmp.path().join("WoWForever");
        let forever_addons = forever_root.join("Interface").join("AddOns");
        let forever_sv = forever_root
            .join("WTF")
            .join("Account")
            .join("ACC1")
            .join("SavedVariables");
        let untracked_wtf_char = forever_root
            .join("WTF")
            .join("Account")
            .join("ACC1")
            .join("Forever")
            .join("BankAltNeverTracked");
        fs::create_dir_all(&forever_addons).unwrap();
        fs::create_dir_all(&forever_sv).unwrap();
        fs::create_dir_all(&untracked_wtf_char).unwrap();

        fs::write(
            forever_sv.join("LiteForgeCompanion.lua"),
            r#"
LiteForgeCompanionDB = {
  ["schemaVersion"] = 3,
  ["characters"] = {
    ["Forever - Cairne"] = {
      ["name"] = "Cairne",
      ["realm"] = "Forever",
      ["class"] = "PALADIN",
      ["level"] = 12,
      ["lastSeen"] = 1797500100,
      ["cooldowns"] = {},
    },
    ["Forever - Zephyr"] = {
      ["name"] = "Zephyr",
      ["realm"] = "Forever",
      ["class"] = "DRUID",
      ["raceKey"] = "skyborne",
      ["level"] = 12,
      ["lastSeen"] = 1797500500,
      ["cooldowns"] = {},
    },
    ["Forever - Thrall"] = {
      ["name"] = "Thrall",
      ["realm"] = "Forever",
      ["class"] = "SHAMAN",
      ["raceKey"] = "orc",
      ["level"] = 18,
      ["lastSeen"] = 1797500900,
      ["cooldowns"] = {},
    },
  },
}
"#,
        )
        .unwrap();

        let forever_client = WowClient {
            id: "client-forever".to_string(),
            name: "WoW Forever".to_string(),
            flavor: crate::models::WowFlavor::Forever,
            flavor_dir: "_forever_".to_string(),
            // Simulate custom folder pointing directly at Interface/AddOns
            path: forever_addons.to_string_lossy().to_string(),
            addons_path: forever_addons.to_string_lossy().to_string(),
            manual: true,
        };

        let st = svc
            .sync_and_read_state(&store, Some(&forever_client), None)
            .unwrap();
        assert_eq!(
            st.characters.len(),
            3,
            "only the 3 addon-tracked characters appear (BankAltNeverTracked ignored)"
        );
        assert_eq!(st.characters[0].name, "Thrall", "most recently seen first");
        assert_eq!(st.characters[1].name, "Zephyr");
        assert_eq!(st.characters[2].name, "Cairne");
        assert_eq!(
            st.last_character_id.as_deref(),
            Some(st.characters[0].id.as_str())
        );
        // Skyborne Druid infers skyborne + Mulgore ("tauren") continuation leg
        assert_eq!(
            st.characters[1].settings.as_ref().map(|s| (s.race.as_str(), s.start.as_str())),
            Some(("skyborne", "tauren"))
        );
        // Horde Paladin uniquely infers Undead even without raceKey
        assert_eq!(
            st.characters[2].settings.as_ref().map(|s| s.race.as_str()),
            Some("undead")
        );

        // Switching to a separate Retail client with no tracked characters must not show Forever characters
        let retail_root = tmp.path().join("WoWRetail");
        let retail_addons = retail_root.join("Interface").join("AddOns");
        fs::create_dir_all(&retail_addons).unwrap();
        let retail_client = WowClient {
            id: "client-retail".to_string(),
            name: "Retail".to_string(),
            flavor: crate::models::WowFlavor::Retail,
            flavor_dir: "_retail_".to_string(),
            path: retail_root.to_string_lossy().to_string(),
            addons_path: retail_addons.to_string_lossy().to_string(),
            manual: false,
        };
        let retail_st = svc
            .sync_and_read_state(&store, Some(&retail_client), None)
            .unwrap();
        assert!(
            retail_st.characters.is_empty(),
            "Forever tracked characters must not leak into Retail client"
        );
    }

    #[test]
    fn class_guides_cover_all_9_classes_11_specs_51_talents_and_dual_warrior_paladin_specs() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        assert_eq!(ds.class_guides.len(), 9);

        let mut total_specs = 0usize;
        for &cls in CLASSES {
            let cg = ds
                .class_guides
                .iter()
                .find(|c| c.class_name == cls)
                .unwrap_or_else(|| panic!("missing class guide for {cls}"));
            assert_eq!(cg.default_spec, default_spec_for_class(cls));

            if cls == "warrior" {
                let ids: Vec<&str> = cg.specs.iter().map(|s| s.id.as_str()).collect();
                assert_eq!(ids, vec!["arms", "prot"]);
            } else if cls == "paladin" {
                let ids: Vec<&str> = cg.specs.iter().map(|s| s.id.as_str()).collect();
                assert_eq!(ids, vec!["ret", "prot"]);
            } else {
                assert_eq!(cg.specs.len(), 1);
            }

            for sp in &cg.specs {
                total_specs += 1;
                let mut covered_lvls = Vec::new();
                for tb in &sp.talents {
                    for l in tb.start_level..=tb.end_level {
                        covered_lvls.push(l);
                    }
                }
                let expected_talents: Vec<u32> = (10..=60).collect();
                assert_eq!(
                    covered_lvls, expected_talents,
                    "{cls}:{} talents must cover 10..=60",
                    sp.id
                );

                let train_lvls: Vec<u32> = sp.training.iter().map(|t| t.level).collect();
                let expected_train: Vec<u32> = (2..=60).step_by(2).collect();
                assert_eq!(
                    train_lvls, expected_train,
                    "{cls}:{} training must cover all even levels 2..=60",
                    sp.id
                );
            }
        }
        assert_eq!(total_specs, 11);

        // Verify Arms vs Prot Warrior and Ret vs Prot Paladin diverge on Forever 1.60.1 gold-optimized skills
        assert_eq!(
            training_for_spec_level("warrior", "arms", 34).map(|t| t.priority.as_str()),
            Some("recommended")
        );
        assert_eq!(
            training_for_spec_level("warrior", "prot", 34).map(|t| t.priority.as_str()),
            Some("essential")
        );
        assert_eq!(
            training_for_spec_level("warrior", "prot", 36).map(|t| t.priority.as_str()),
            Some("recommended")
        );
        assert_eq!(
            training_for_spec_level("warrior", "arms", 36).map(|t| t.priority.as_str()),
            Some("essential")
        );
        assert_eq!(
            training_for_spec_level("paladin", "ret", 38).map(|t| t.priority.as_str()),
            Some("skip-visit")
        );
        assert_eq!(
            training_for_spec_level("paladin", "prot", 38).map(|t| t.priority.as_str()),
            Some("essential")
        );
        assert!(training_for_spec_level("paladin", "ret", 40)
            .unwrap()
            .train
            .iter()
            .any(|s| s.contains("Seal of Command")));
        assert!(training_for_spec_level("paladin", "prot", 40)
            .unwrap()
            .train
            .iter()
            .any(|s| s.contains("Hammer of the Righteous")));
    }

    #[test]
    fn route_extends_cleanly_to_level_60_for_every_race_class_and_spec() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        let ch_ids: Vec<&str> = ds.chapters.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ch_ids,
            vec![
                "opening",
                "level-30",
                "level-35",
                "level-40",
                "level-45",
                "level-50",
                "level-55",
                "level-60"
            ]
        );
        assert!(
            ds.steps.len() > 2200,
            "expected >2200 steps for 1-60 route, got {}",
            ds.steps.len()
        );
        for st in &ds.steps {
            let lvl = st.target_level.expect("every step must have target_level");
            assert!((1..=60).contains(&lvl), "invalid target_level {lvl} on {}", st.id);
        }

        for &race in RACES {
            for &cls in CLASSES {
                if !class_available_for_race(race, cls) {
                    continue;
                }
                let specs: &[&str] = match cls {
                    "warrior" => &["arms", "prot"],
                    "paladin" => &["ret", "prot"],
                    _ => &[default_spec_for_class(cls)],
                };
                for &start in STARTS {
                    for &sp in specs {
                        let settings = GuideRouteSettings {
                            race: race.to_string(),
                            class_name: cls.to_string(),
                            start: start.to_string(),
                            spec: sp.to_string(),
                        };
                        let route = applicable_steps(Some(&settings), &ds.steps);
                        assert!(
                            route.len() > 1100,
                            "expected >1100 1-60 steps for {race}/{cls}/{start}/{sp}, got {}",
                            route.len()
                        );
                        assert_eq!(route.first().unwrap().target_level, Some(1));
                        assert_eq!(route.last().unwrap().target_level, Some(60));
                    }
                }
            }
        }
    }

    #[test]
    fn dynamic_level_catch_up_handles_dungeon_grind_preserves_active_quests_and_supports_undo() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);
        let (ds, _) = svc.get_dataset();

        let settings = GuideRouteSettings {
            race: "orc".to_string(),
            class_name: "warrior".to_string(),
            start: "durotar".to_string(),
            spec: "arms".to_string(),
        };
        let route = applicable_steps(Some(&settings), &ds.steps);

        // Mark 1-30 steps complete up to s1-2113 ("Train level 30 skills.")
        let lv30_end_pos = route.iter().position(|s| s.id == "s1-2113").unwrap();
        let mut rec = GuideCharacterRecord {
            id: "forever-garrosh".to_string(),
            name: "Garrosh".to_string(),
            realm: Some("Forever".to_string()),
            char_key: Some("Forever - Garrosh".to_string()),
            client_id: None,
            settings: Some(settings.clone()),
            progress: HashMap::new(),
            step_notes: HashMap::new(),
            history: Vec::new(),
            redo_history: Vec::new(),
            updated_at: 100,
            live: None,
        };
        for st in route.iter().take(lv30_end_pos + 1) {
            rec.progress.insert(st.id.clone(), "done".to_string());
        }

        // Player accepted Frostmaw (1136) in Thunder Bluff, then ground dungeons from Lv 30 -> Lv 36!
        let live = GuideCompanionLive {
            char_key: "Forever - Garrosh".to_string(),
            name: "Garrosh".to_string(),
            realm: "Forever".to_string(),
            class_file: "WARRIOR".to_string(),
            race_key: Some("orc".to_string()),
            level: 36,
            xp: Some(12000),
            xp_max: Some(68000),
            zone: Some("Tirisfal Glades".to_string()),
            sub_zone: Some("Scarlet Monastery".to_string()),
            x: None,
            y: None,
            last_seen: 1797550000,
            bind_location: None,
            completed_quest_ids: vec![],
            active_quests: vec![GuideActiveQuestLive {
                quest_id: 1136, // Frostmaw (currently in player's quest log!)
                complete: false,
                objectives_text: Some("0/1 Frostmaw's Mane".to_string()),
            }],
        };

        // Live auto-inference detects +6 level overleveling (>= +3 threshold) and runs level catch-up!
        let changed = apply_quest_inference(&mut rec, &live, &ds.steps, false);
        assert!(changed > 40, "expected >40 outleveled steps caught up, got {changed}");
        assert!(!rec.history.is_empty(), "auto level catch-up saved Undo snapshot");

        // 1. Outleveled Lv 31 Shimmering Flats filler NOT in quest log (Rocket Car Parts = 1110) is skipped
        let rocket_step = route
            .iter()
            .find(|s| s.category == "accept" && s.quest_id == Some(1110))
            .unwrap();
        assert_eq!(
            rec.progress.get(&rocket_step.id).map(|s| s.as_str()),
            Some("skipped"),
            "outleveled Shimmering Flats filler not in quest log must be skipped"
        );

        // 2. Active quest in player's log (Frostmaw = 1136) turn-in is preserved!
        let frostmaw_turnin = route
            .iter()
            .find(|s| s.category == "turn-in" && s.quest_id == Some(1136))
            .unwrap();
        assert_eq!(
            rec.progress.get(&frostmaw_turnin.id),
            None,
            "active quest 1136 in player's log must NOT be skipped"
        );

        // 3. Essential Warrior Lv 30 Berserker Stance class quest (1718) & Hammerfall Flight Path are preserved!
        let berserker_quest = route
            .iter()
            .find(|s| s.category == "accept" && s.quest_id == Some(1718))
            .unwrap();
        assert_eq!(
            rec.progress.get(&berserker_quest.id),
            None,
            "essential Warrior Berserker Stance class quest must be preserved"
        );
        let hammerfall_fp = route
            .iter()
            .find(|s| s.text.contains("Get the Hammerfall flight path"))
            .unwrap();
        assert_eq!(
            rec.progress.get(&hammerfall_fp.id),
            None,
            "essential Hammerfall flight path within 8 levels must be preserved"
        );

        // 4. Arms Warrior Lv 34 'skip-visit' training is skipped, while Lv 36 Whirlwind training stays pending!
        let lv34_train = route
            .iter()
            .find(|s| s.category == "train" && parse_train_level_requirement(s) == Some(34))
            .unwrap();
        assert_eq!(
            rec.progress.get(&lv34_train.id).map(|s| s.as_str()),
            Some("skipped"),
            "Arms Lv 34 skip-visit trainer detour must be skipped to save gold"
        );
        let lv36_train = route
            .iter()
            .find(|s| s.category == "train" && parse_train_level_requirement(s) == Some(36))
            .unwrap();
        assert_eq!(
            rec.progress.get(&lv36_train.id),
            None,
            "Arms Lv 36 Whirlwind training must remain pending"
        );

        // Also verify GuideService::catch_up_by_level + undo_progress on a manual character
        let added = svc.add_character(&store, None, "Protadin").unwrap();
        let cid = added.characters[0].id.clone();
        svc.update_route_settings(
            &store,
            None,
            &cid,
            GuideRouteSettings {
                race: "undead".to_string(),
                class_name: "paladin".to_string(),
                start: "durotar".to_string(),
                spec: "prot".to_string(),
            },
        )
        .unwrap();
        let caught = svc.catch_up_by_level(&store, None, &cid, Some(42)).unwrap();
        let char_after = caught.characters.iter().find(|c| c.id == cid).unwrap();
        assert!(char_after.progress.len() > 500);
        let undone = svc.undo_progress(&store, None, &cid).unwrap();
        let char_undone = undone.characters.iter().find(|c| c.id == cid).unwrap();
        assert!(
            char_undone.progress.is_empty(),
            "Undo after catch_up_by_level restores pre-catch-up progress"
        );
    }

    #[test]
    fn forever_questiedb_and_160_authenticity_no_mc_no_shapers_and_hyjal_at_57() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);
        let (ds, _) = svc.get_dataset();

        let serialized = serde_json::to_string(&ds).unwrap().to_ascii_lowercase();
        for banned in [
            "molten core",
            "attunement to the core",
            "shaper's terrace",
            "shapers terrace",
            "dungeon-forever-endgame",
            "aq20",
            "sanctity aura",
            "blessing of sanctuary",
            "tiger's fury",
            "curse of agony",
        ] {
            assert!(
                !serialized.contains(banned),
                "Guide dataset must not contain Classic-only / unoptimized reference '{banned}'"
            );
        }
        assert!(
            !ds.steps.iter().any(|s| matches!(s.quest_id, Some(7848 | 3504))),
            "Blacklisted / phase-locked quests #7848 and #3504 must not be present"
        );

        // Mount Hyjal begins right at Level 57 and spans 57..=60 across verified Forever quests
        let hyjal_steps: Vec<&GuideStep> = ds
            .steps
            .iter()
            .filter(|s| {
                s.locations
                    .as_ref()
                    .is_some_and(|locs| locs.iter().any(|l| l.zone == "Mount Hyjal"))
            })
            .collect();
        assert!(
            hyjal_steps.len() >= 100,
            "expected comprehensive Mount Hyjal 57-60 quest route, got {}",
            hyjal_steps.len()
        );
        let min_hyjal_lvl = hyjal_steps.iter().filter_map(|s| s.target_level).min();
        let max_hyjal_lvl = hyjal_steps.iter().filter_map(|s| s.target_level).max();
        assert_eq!(min_hyjal_lvl, Some(57), "Mount Hyjal must start at Level 57");
        assert_eq!(max_hyjal_lvl, Some(60), "Mount Hyjal must carry through Level 60");

        // Verified Forever custom zones, races, class mounts/weapons & dungeons are included
        let quest_ids: HashSet<u32> = ds.steps.iter().filter_map(|s| s.quest_id).collect();
        for expected_qid in [
            95350, // Welcome to Azeroth (Skyborne Zephras Isle -> Mulgore arrival)
            98024, // Journey to the Crossroads (Skyborne Horde handoff)
            79442, // The Tempest's Weapons (Forever Shaman class weapon chain)
            93680, // Key to the City (Forever Dalaran)
            93404, // Rot and Regret (Shen'dralas -> Maraudon)
            95141, // Report to Rog'mar (Forever Riverglades)
            93786, // A Message in Blood (Riverglades)
            94968, // Eye of Mugg (Krol'dok Stronghold)
            94971, // A Paladin's Steed (Undead Paladin free Lv 40 mount)
            4490,  // Summon Felsteed (Warlock free Lv 40 mount)
            86746, // The Legashi Threat (Revamped Forever Azshara)
            92066, // The Twin Bears (Blackmaw Hold)
            97198, // Blackmaw Magic (Mulgore 40-quest pre-stack -> Blackmaw Hold)
            97327, // Blackmaw Pouches (Blackmaw Hold)
            95309, // No Orc Left Behind (Alcaz Prison)
            92859, // Shroud of the Winter Wilds (Hyjal unlock)
            96830, // Farsight Guided (Hyjal)
            93269, // Top of the Post (18-slot bag & +5% move speed clasp at Lv 57)
            93825, // Barkbound Blessings (Barkskin Burrow)
            95248, // To the Summit of Eternity
            96301, // Power Wash (Summit of Eternity Lv 60 finale)
        ] {
            assert!(
                quest_ids.contains(&expected_qid),
                "Expected verified Forever QuestieDB quest #{expected_qid} in guide"
            );
        }

        // Shen'dralas outdoor zone is present and Blackmaw Hold sits in its true Lv 55+ bracket
        let shendralas_count = ds
            .steps
            .iter()
            .filter(|s| {
                s.locations
                    .as_ref()
                    .is_some_and(|locs| locs.iter().any(|l| l.zone == "Shen'dralas"))
            })
            .count();
        assert!(
            shendralas_count >= 25,
            "expected Shen'dralas outdoor zone quest circuit, got {shendralas_count}"
        );
        let min_blackmaw_lvl = ds
            .steps
            .iter()
            .filter(|s| s.path.as_deref() == Some("dungeon-blackmaw"))
            .filter_map(|s| s.target_level)
            .min();
        assert!(
            min_blackmaw_lvl.unwrap_or(0) >= 55,
            "Blackmaw Hold must be placed in its true Lv 55+ bracket, got {:?}",
            min_blackmaw_lvl
        );

        let path_ids: HashSet<&str> = ds.paths.iter().map(|p| p.id.as_str()).collect();
        for expected_path in [
            "dungeon-cod",
            "dungeon-tdc",
            "dungeon-kroldok",
            "dungeon-alcaz",
            "dungeon-blackmaw",
        ] {
            assert!(path_ids.contains(expected_path), "Missing Forever dungeon path {expected_path}");
        }
    }

    #[test]
    fn seamless_1_to_60_handoff_and_1_30_questiedb_fixes_across_all_routes() {
        let tmp = tempdir().unwrap();
        let store = Store::with_dir(tmp.path().to_path_buf());
        let svc = GuideService::new(&store);
        let (ds, _) = svc.get_dataset();

        let mut tested_routes = 0usize;
        for &race in RACES {
            for &cls in CLASSES {
                if !class_available_for_horde_race(race, cls) {
                    continue;
                }
                let def_spec = [default_spec_for_class(cls)];
                let specs: &[&str] = match cls {
                    "warrior" => &["arms", "prot"],
                    "paladin" => &["ret", "prot"],
                    _ => &def_spec,
                };
                for &start in STARTS {
                    for &spec in specs {
                        tested_routes += 1;
                        let settings = GuideRouteSettings {
                            race: race.to_string(),
                            class_name: cls.to_string(),
                            start: start.to_string(),
                            spec: spec.to_string(),
                        };
                        let route = applicable_steps(Some(&settings), &ds.steps);
                        assert!(!route.is_empty());

                        // Non-Tauren on Mulgore leg must never see Tauren-only #96130 Chakuyak or #854 Journey to the Crossroads
                        if race != "tauren" {
                            for st in &route {
                                let qids = step_required_quest_ids(st, &settings);
                                assert!(
                                    !qids.contains(&96130) && !qids.contains(&854),
                                    "Non-Tauren {race}:{cls}:{start} saw Tauren-only quest in {}",
                                    st.id
                                );
                            }
                        }
                        // Undead must never see #1049 Compendium of the Fallen
                        if race == "undead" {
                            for st in &route {
                                let qids = step_required_quest_ids(st, &settings);
                                assert!(
                                    !qids.contains(&1049),
                                    "Undead {cls} saw non-Undead quest #1049 in {}",
                                    st.id
                                );
                            }
                        }

                        // Verify 1-30 -> 30-60 city continuity, zero open quests at seam, and zero unclosed quests at Lv 60
                        let mut open_log: HashSet<u32> = HashSet::new();
                        let mut cur_zone: Option<&str> = None;
                        let mut seam_checked = false;
                        for st in &route {
                            let is_30_60 = st.id.starts_with("s1-3");
                            if is_30_60 && !st.path.is_some() && !seam_checked {
                                seam_checked = true;
                                assert!(
                                    open_log.is_empty(),
                                    "Open quests left at 1-30 -> 30-60 seam for {race}:{cls}:{start}:{spec}: {:?}",
                                    open_log
                                );
                                let first_30_zone = st
                                    .locations
                                    .as_ref()
                                    .and_then(|locs| locs.first())
                                    .map(|l| l.zone.as_str());
                                assert_eq!(
                                    cur_zone,
                                    first_30_zone,
                                    "City mismatch at Lv 30 seam for {race}:{cls}:{start}:{spec}"
                                );
                            }

                            if st.path.is_none() {
                                if let Some(locs) = &st.locations {
                                    if let Some(loc) = locs
                                        .iter()
                                        .find(|l| matches_audience(l.audience.as_ref(), &settings))
                                    {
                                        if !loc.zone.is_empty() {
                                            cur_zone = Some(loc.zone.as_str());
                                        }
                                    }
                                }
                            }

                            let lower = st.text.to_ascii_lowercase();
                            let is_opt = lower.contains("optional")
                                || lower.contains("if you")
                                || lower.contains("any remaining")
                                || !st.conditions.is_empty();
                            let qids = step_required_quest_ids(st, &settings);
                            if st.category == "accept" && !is_opt && st.path.is_none() {
                                for q in qids {
                                    open_log.insert(q);
                                }
                                assert!(
                                    open_log.len() <= 40,
                                    "Forever 40-quest log overflow ({}) at {} for {race}:{cls}",
                                    open_log.len(),
                                    st.id
                                );
                            } else if st.category == "turn-in" {
                                for q in qids {
                                    open_log.remove(&q);
                                }
                            }
                        }
                        assert!(
                            open_log.is_empty(),
                            "Unfinished quests at Lv 60 end for {race}:{cls}:{start}:{spec}: {:?}",
                            open_log
                        );
                    }
                }
            }
        }
        assert_eq!(tested_routes, 68, "All 68 Horde Forever routes (including Skyborne) must pass");
    }

    #[test]
    fn qa_multi_scenario_guide_simulations() {
        let ds = enrich_dataset(serde_json::from_str(BUNDLED_GUIDE_JSON).unwrap());
        let classes = [
            "warrior", "paladin", "hunter", "rogue", "priest", "shaman", "mage", "warlock", "druid",
        ];

        // Scenario A & B: Verify Tauren Druid never sees Wet Job (79974) or Scarlet Monastery (34) below their target levels
        let druid_settings = GuideRouteSettings {
            race: "tauren".to_string(),
            class_name: "druid".to_string(),
            start: "tauren".to_string(),
            spec: "feral".to_string(),
        };
        let druid_route = applicable_steps(Some(&druid_settings), &ds.steps);
        assert!(druid_route.len() > 800, "Tauren Druid route should be rich and complete");

        for st in &druid_route {
            let lvl = st.target_level.unwrap_or(0);
            if matches!(st.quest_id, Some(79974) | Some(79975) | Some(79976)) {
                assert!(lvl >= 30, "Sleeping Bag Lv 30+ quest {:?} must have target_level >= 30, got {lvl}", st.quest_id);
            }
            if st.id == "s1-3108" {
                assert!(lvl >= 34, "SM travel step s1-3108 must have target_level >= 34, got {lvl}");
            }
            // No non-druid class-exclusive steps should leak into Druid route
            if let Some(aud) = st.audience.as_ref() {
                if let Some(cls_list) = aud.classes.as_ref() {
                    if !cls_list.is_empty() {
                        assert!(
                            cls_list.iter().any(|c| c.eq_ignore_ascii_case("druid")),
                            "Non-druid step {} leaked into Tauren Druid route: {:?}",
                            st.id,
                            cls_list
                        );
                    }
                }
            }
        }

        // Scenario C: Verify dense step coverage between Lv 24..=33 for Druid (never sparse!)
        let lv_24_29 = druid_route
            .iter()
            .filter(|s| matches!(s.target_level, Some(24..=29)))
            .count();
        let lv_30_33 = druid_route
            .iter()
            .filter(|s| matches!(s.target_level, Some(30..=33)))
            .count();
        assert!(
            lv_24_29 >= 60,
            "Expected >=60 Tauren Druid steps in Lv 24-29, got {lv_24_29}"
        );
        assert!(
            lv_30_33 >= 60,
            "Expected >=60 Tauren Druid steps in Lv 30-33, got {lv_30_33}"
        );

        // Scenario D: For EVERY class, verify NO dead-zone gaps within +-2 levels across key leveling checkpoints
        for cls in classes {
            let race = match cls {
                "paladin" => "undead",
                "shaman" | "warrior" | "hunter" | "rogue" => "orc",
                "priest" | "mage" | "warlock" => "undead",
                _ => "tauren",
            };
            let start = if race == "tauren" { "tauren" } else { "durotar" };
            let settings = GuideRouteSettings {
                race: race.to_string(),
                class_name: cls.to_string(),
                start: start.to_string(),
                spec: String::new(),
            };
            let route = applicable_steps(Some(&settings), &ds.steps);
            for test_lvl in [24u32, 25, 26, 30, 40, 50, 57] {
                let band_count = route
                    .iter()
                    .filter(|s| {
                        let sl = s.target_level.unwrap_or(0);
                        sl >= test_lvl.saturating_sub(2).max(1) && sl <= test_lvl + 2
                    })
                    .count();
                assert!(
                    band_count > 0,
                    "Dead-zone gap for {race}:{cls} around Lv {test_lvl} (0 steps within +-2 levels)"
                );
            }
        }
    }
}
