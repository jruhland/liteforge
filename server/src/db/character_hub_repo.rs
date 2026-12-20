use rusqlite::{params, Connection};
use serde::Serialize;

use crate::db::logs_repo;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterBossParseRow {
    pub encounter_id: i64,
    pub boss_name: String,
    pub zone_name: String,
    pub spec_name: String,
    pub role: String,
    pub kills: i64,
    pub best_dps: f64,
    pub best_hps: f64,
    pub best_parse: f64,
    pub fastest_kill_ms: i64,
    pub best_report_code: String,
    pub best_fight_id: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterLootAwardRow {
    pub id: i64,
    pub item_id: i64,
    pub item_name: String,
    pub boss_name: String,
    pub note: String,
    pub awarded_by: String,
    pub awarded_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterActiveReserveRow {
    pub event_id: i64,
    pub event_title: String,
    pub starts_at: i64,
    pub status: String,
    pub sr_item: String,
    pub sr_item_id: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiStringRow {
    pub id: i64,
    pub author_name: String,
    pub flavor: String,
    pub class_name: String,
    pub spec_name: String,
    pub kind: String,
    pub title: String,
    pub version: String,
    pub body_text: String,
    pub visibility: String,
    pub group_id: Option<i64>,
    pub downloads: i64,
    pub updated_at: i64,
}

pub fn load_character_boss_parses(
    conn: &Connection,
    flavor: &str,
    char_name: &str,
) -> Vec<CharacterBossParseRow> {
    let char_lower = char_name.trim().to_ascii_lowercase();
    if char_lower.is_empty() {
        return Vec::new();
    }
    let mut raw: Vec<(i64, String, String, String, String, String, f64, f64, i64, String, i64)> =
        Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT encounter_id, boss_name, zone_name, class_name, spec_name, role,
                dps, hps, duration_ms, report_code, fight_id
         FROM log_rankings
         WHERE flavor = ?1 AND char_lower = ?2
         ORDER BY encounter_id ASC, recorded_at DESC",
    ) {
        if let Ok(rows) = stmt.query_map(params![flavor, char_lower], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
            ))
        }) {
            raw.extend(rows.flatten());
        }
    }

    use std::collections::BTreeMap;
    let mut by_boss: BTreeMap<i64, CharacterBossParseRow> = BTreeMap::new();
    for (enc_id, boss, zone, cls, spec, role, dps, hps, dur, rep, fight_id) in raw {
        let use_hps = role == "healer" && hps > dps;
        let metric = if use_hps { hps } else { dps };
        let (total, below) =
            logs_repo::ranking_percentile_counts(conn, flavor, enc_id, &cls, use_hps, metric - 0.01);
        let pct = if total <= 1 {
            100.0
        } else {
            ((below as f64 / (total - 1) as f64) * 100.0)
                .round()
                .clamp(1.0, 100.0)
        };

        by_boss
            .entry(enc_id)
            .and_modify(|entry| {
                entry.kills += 1;
                if dur > 0 && (entry.fastest_kill_ms == 0 || dur < entry.fastest_kill_ms) {
                    entry.fastest_kill_ms = dur;
                }
                if dps > entry.best_dps {
                    entry.best_dps = dps;
                }
                if hps > entry.best_hps {
                    entry.best_hps = hps;
                }
                if pct > entry.best_parse {
                    entry.best_parse = pct;
                    entry.best_report_code = rep.clone();
                    entry.best_fight_id = fight_id;
                    entry.spec_name = spec.clone();
                    entry.role = role.clone();
                }
            })
            .or_insert(CharacterBossParseRow {
                encounter_id: enc_id,
                boss_name: boss,
                zone_name: zone,
                spec_name: spec,
                role,
                kills: 1,
                best_dps: dps,
                best_hps: hps,
                best_parse: pct,
                fastest_kill_ms: dur.max(0),
                best_report_code: rep,
                best_fight_id: fight_id,
            });
    }

    let mut out: Vec<CharacterBossParseRow> = by_boss.into_values().collect();
    out.sort_by(|a, b| {
        b.best_parse
            .partial_cmp(&a.best_parse)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.boss_name.cmp(&b.boss_name))
    });
    out
}

pub fn load_character_loot_awards(conn: &Connection, char_name: &str) -> Vec<CharacterLootAwardRow> {
    let clean = char_name.trim().to_ascii_lowercase();
    if clean.is_empty() {
        return Vec::new();
    }
    conn.prepare(
        "SELECT id, item_id, item_name, boss_name, note, awarded_by, awarded_at
         FROM guild_loot_awards
         WHERE LOWER(awarded_to) = ?1
         ORDER BY awarded_at DESC
         LIMIT 200",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![clean], |r| {
            Ok(CharacterLootAwardRow {
                id: r.get(0)?,
                item_id: r.get(1)?,
                item_name: r.get(2)?,
                boss_name: r.get(3)?,
                note: r.get(4)?,
                awarded_by: r.get(5)?,
                awarded_at: r.get(6)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

pub fn load_character_active_reserves(
    conn: &Connection,
    char_name: &str,
    min_starts_at: i64,
) -> Vec<CharacterActiveReserveRow> {
    let clean = char_name.trim().to_ascii_lowercase();
    if clean.is_empty() {
        return Vec::new();
    }
    conn.prepare(
        "SELECT e.id, e.title, e.starts_at, s.status, s.sr_item, COALESCE(s.sr_item_id, 0)
         FROM guild_raid_signups s
         JOIN guild_raid_events e ON e.id = s.event_id
         WHERE LOWER(s.character_name) = ?1
           AND e.starts_at >= ?2
           AND TRIM(s.sr_item) != ''
         ORDER BY e.starts_at ASC
         LIMIT 50",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![clean, min_starts_at], |r| {
            Ok(CharacterActiveReserveRow {
                event_id: r.get(0)?,
                event_title: r.get(1)?,
                starts_at: r.get(2)?,
                status: r.get(3)?,
                sr_item: r.get(4)?,
                sr_item_id: r.get(5)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

pub struct NewUiString<'a> {
    pub author_user_id: i64,
    pub author_name: &'a str,
    pub flavor: &'a str,
    pub class_name: &'a str,
    pub spec_name: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub version: &'a str,
    pub body_text: &'a str,
    pub visibility: &'a str,
    pub group_id: Option<i64>,
    pub now: i64,
}

pub fn insert_ui_string(conn: &Connection, input: &NewUiString<'_>) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO ui_strings (
            author_user_id, author_name, flavor, class_name, spec_name, kind,
            title, version, body_text, visibility, group_id, downloads, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?12)",
        params![
            input.author_user_id,
            input.author_name,
            input.flavor,
            input.class_name,
            input.spec_name,
            input.kind,
            input.title,
            input.version,
            input.body_text,
            input.visibility,
            input.group_id,
            input.now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_ui_strings(
    conn: &Connection,
    flavor: &str,
    class_filter: &str,
    kind_filter: &str,
    viewer_user_id: Option<i64>,
) -> Vec<UiStringRow> {
    let fl = flavor.trim().to_ascii_lowercase();
    let cls = class_filter.trim().to_ascii_lowercase();
    let kind = kind_filter.trim().to_ascii_lowercase();
    let viewer = viewer_user_id.unwrap_or(-1);

    conn.prepare(
        "SELECT id, author_name, flavor, class_name, spec_name, kind,
                title, version, body_text, visibility, group_id, downloads, updated_at
         FROM ui_strings
         WHERE (?1 = '' OR ?1 = 'all' OR flavor = ?1)
           AND (?2 = '' OR LOWER(class_name) = ?2 OR class_name = '')
           AND (?3 = '' OR LOWER(kind) = ?3)
           AND (
             visibility = 'public'
             OR author_user_id = ?4
             OR (
               group_id IS NOT NULL
               AND EXISTS(SELECT 1 FROM guild_members gm WHERE gm.guild_id = ui_strings.group_id AND gm.user_id = ?4)
             )
           )
         ORDER BY downloads DESC, updated_at DESC
         LIMIT 60",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![fl, cls, kind, viewer], |r| {
            Ok(UiStringRow {
                id: r.get(0)?,
                author_name: r.get(1)?,
                flavor: r.get(2)?,
                class_name: r.get(3)?,
                spec_name: r.get(4)?,
                kind: r.get(5)?,
                title: r.get(6)?,
                version: r.get(7)?,
                body_text: r.get(8)?,
                visibility: r.get(9)?,
                group_id: r.get(10)?,
                downloads: r.get(11)?,
                updated_at: r.get(12)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

pub fn increment_ui_string_downloads(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE ui_strings SET downloads = downloads + 1 WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}
