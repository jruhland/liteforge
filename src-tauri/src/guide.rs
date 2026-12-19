use crate::companion::parse_lua_global_table;
use crate::models::{
    GuideActiveQuestLive, GuideAudience, GuideCharacterRecord, GuideCompanionLive, GuideDataset,
    GuidePersistedState, GuideQuestObjective, GuideRouteSettings, GuideStatePayload, GuideStep,
    WowClient,
};
use crate::store::Store;
use reqwest::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use walkdir::WalkDir;

const BUNDLED_GUIDE_JSON: &str = include_str!("../data/forever_guide.json");
const LIVE_GUIDE_URL: &str = "https://rizzydoors.com/guide/guide.json";
const GUIDE_CACHE_FILENAME: &str = "forever_guide_cache.json";
const GUIDE_PROGRESS_FILENAME: &str = "guide_progress.json";
const HISTORY_LIMIT: usize = 100;
const MAX_CHARACTERS: usize = 100;

pub const RACES: &[&str] = &["tauren", "orc", "troll", "undead"];
pub const CLASSES: &[&str] = &[
    "druid", "hunter", "mage", "paladin", "priest", "rogue", "shaman", "warlock", "warrior",
];
pub const STARTS: &[&str] = &["tauren", "durotar"];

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
        _ => false,
    }
}

pub fn route_ready(settings: Option<&GuideRouteSettings>) -> bool {
    let Some(s) = settings else {
        return false;
    };
    class_available_for_race(&s.race, &s.class_name) && STARTS.contains(&s.start.as_str())
}

pub fn route_leg(start: &str) -> &'static str {
    if start == "tauren" {
        "mulgore"
    } else {
        "durotar"
    }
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

fn enrich_dataset(mut ds: GuideDataset) -> GuideDataset {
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

    if let Some(ex) = existing {
        if STARTS.contains(&ex.start.as_str()) {
            return Some(GuideRouteSettings {
                race,
                class_name: cls,
                start: ex.start.clone(),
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
        };
        let probe_d = GuideRouteSettings {
            race: race.clone(),
            class_name: cls.clone(),
            start: "durotar".to_string(),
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
    } else if race == "tauren" {
        "tauren"
    } else {
        "durotar"
    };

    Some(GuideRouteSettings {
        race,
        class_name: cls,
        start: start.to_string(),
    })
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
                if !r.is_empty() || !cl.is_empty() || !st.is_empty() {
                    guide_settings = Some(GuideRouteSettings {
                        race: r,
                        class_name: cl,
                        start: st,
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
    out.push_str("-- Auto-generated by LiteForge from rizzydoors.com/guide. Do not edit manually.\n");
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
    out.push_str("},\n  steps = {},\n}\n");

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
            out.push_str(&format!(
                "      settings = {{ race = {}, class = {}, start = {} }},\n",
                lua_quote(&s.race),
                lua_quote(&s.class_name),
                lua_quote(&s.start)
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
    state_lock: Mutex<()>,
}

impl GuideService {
    pub fn new(store: &Store) -> Self {
        let cache_path = store.data_dir().join(GUIDE_CACHE_FILENAME);
        let initial = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<GuideDataset>(&raw).ok())
            .filter(|ds| ds.id == "forever-session-1" && !ds.steps.is_empty())
            .map(|ds| (enrich_dataset(ds), "live-cache".to_string()))
            .unwrap_or_else(|| {
                let ds: GuideDataset = serde_json::from_str(BUNDLED_GUIDE_JSON)
                    .expect("bundled forever_guide.json must be valid");
                (enrich_dataset(ds), "bundled".to_string())
            });

        Self {
            dataset: RwLock::new(Arc::new(initial)),
            state_lock: Mutex::new(()),
        }
    }

    pub fn get_dataset(&self) -> (GuideDataset, String) {
        let guard = self.dataset.read().unwrap_or_else(|e| e.into_inner());
        ((**guard).0.clone(), (**guard).1.clone())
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
        let data_lua = generate_guide_data_lua(&ds);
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
        let dest = Path::new(&c.addons_path).join("LiteForgeCompanion");
        if dest.join("LiteForgeCompanion.toc").is_file() {
            let sync_path = dest.join("LiteForgeGuideSync.lua");
            let data_path = dest.join("LiteForgeGuideData.lua");
            if !data_path.is_file() {
                let (ds, _) = self.get_dataset();
                let _ = fs::write(&data_path, generate_guide_data_lua(&ds));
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
        let enriched = enrich_dataset(parsed);

        let cache_path = store.data_dir().join(GUIDE_CACHE_FILENAME);
        if let Ok(slim_json) = serde_json::to_string(&enriched) {
            let _ = fs::write(&cache_path, slim_json);
        }

        {
            let mut guard = self.dataset.write().unwrap_or_else(|e| e.into_inner());
            *guard = Arc::new((enriched.clone(), "live-cache".to_string()));
        }

        if let Some(c) = client {
            let dest = Path::new(&c.addons_path).join("LiteForgeCompanion");
            let _ = self.write_companion_guide_files(&dest, store);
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
                let comp_dir = Path::new(&c.addons_path).join("LiteForgeCompanion");
                let toc_path = comp_dir.join("LiteForgeCompanion.toc");
                let installed = toc_path.is_file();
                let toc_has_guide = fs::read_to_string(&toc_path)
                    .map(|t| t.contains("LiteForgeGuideData.lua"))
                    .unwrap_or(false);
                let has_data_file = comp_dir.join("LiteForgeGuideData.lua").is_file();
                if installed && (upgraded || !has_data_file) {
                    need_guide_files_write = true;
                }
                let guide_ready = installed && toc_has_guide && (has_data_file || need_guide_files_write);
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
                let comp_dir = Path::new(&c.addons_path).join("LiteForgeCompanion");
                if self.write_companion_guide_files(&comp_dir, store).is_ok() {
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

        Ok(GuideStatePayload {
            companion_installed,
            companion_guide_ready,
            guide_source,
            guide_revision: ds.source_revision.unwrap_or_default(),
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
        settings: GuideRouteSettings,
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

    /// Exports 100% rizzydoors.com/guide-compatible JSON backup (`version: 1, guideId: "forever-session-1"`).
    pub fn export_backup_json(&self, store: &Store) -> Result<String, String> {
        let persisted = self.load_persisted(store);
        let chars: Vec<Value> = persisted
            .characters
            .iter()
            .map(|c| {
                let settings_val = match &c.settings {
                    Some(s) if !s.race.is_empty() || !s.class_name.is_empty() || !s.start.is_empty() => {
                        serde_json::json!({
                            "race": s.race,
                            "class": s.class_name,
                            "start": s.start,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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
        let comp_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("addon/LiteForgeCompanion/LiteForgeCompanion.lua");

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
            function UnitName() return "Blackhearts" end
            function GetRealmName() return "Forever" end
            function UnitClass() return "Warlock", "WARLOCK" end
            function UnitRace() return "Undead", "Scourge" end
            function UnitLevel() return 4 end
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

            dofile({data})
            dofile({sync})
            local chunk = assert(loadfile({comp}))
            chunk("LiteForgeCompanion")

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

            -- Test slash commands
            SlashCmdList["LITEFORGECOMPANION"]("sync")
            SlashCmdList["LITEFORGECOMPANION"]("guide")
            SlashCmdList["LITEFORGECOMPANION"]("guide")
            "#,
            data = lua_quote(&data_path.to_string_lossy()),
            sync = lua_quote(&sync_path.to_string_lossy()),
            comp = lua_quote(&comp_path.to_string_lossy()),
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
      ["class"] = "DRUID",
      ["level"] = 12,
      ["lastSeen"] = 1797500100,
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
            2,
            "only the 2 addon-tracked characters appear (BankAltNeverTracked ignored)"
        );
        assert_eq!(st.characters[0].name, "Thrall", "most recently seen first");
        assert_eq!(st.characters[1].name, "Cairne");
        assert_eq!(
            st.last_character_id.as_deref(),
            Some(st.characters[0].id.as_str())
        );
        // Druid uniquely infers Tauren + Mulgore even without raceKey
        assert_eq!(
            st.characters[1].settings.as_ref().map(|s| s.race.as_str()),
            Some("tauren")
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
}
