use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaidAssignmentRow {
    pub id: i64,
    pub event_id: i64,
    pub boss_name: String,
    pub slot_label: String,
    pub assigned_char: String,
    pub role_type: String,
    pub note: String,
    pub updated_by: String,
    pub updated_at: i64,
}

pub fn list_assignments(conn: &Connection, event_id: i64) -> Vec<RaidAssignmentRow> {
    conn.prepare(
        "SELECT id, event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at
         FROM raid_event_assignments
         WHERE event_id = ?1
         ORDER BY boss_name ASC, role_type ASC, slot_label ASC, id ASC",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![event_id], |r| {
            Ok(RaidAssignmentRow {
                id: r.get(0)?,
                event_id: r.get(1)?,
                boss_name: r.get(2)?,
                slot_label: r.get(3)?,
                assigned_char: r.get(4)?,
                role_type: r.get(5)?,
                note: r.get(6)?,
                updated_by: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })
        .ok()
        .map(|it| it.flatten().collect())
    })
    .unwrap_or_default()
}

pub struct NewAssignment<'a> {
    pub event_id: i64,
    pub boss_name: &'a str,
    pub slot_label: &'a str,
    pub assigned_char: &'a str,
    pub role_type: &'a str,
    pub note: &'a str,
    pub updated_by: &'a str,
    pub now: i64,
}

pub fn insert_assignment(conn: &Connection, a: &NewAssignment<'_>) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO raid_event_assignments
            (event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            a.event_id,
            a.boss_name,
            a.slot_label,
            a.assigned_char,
            a.role_type,
            a.note,
            a.updated_by,
            a.now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_assignment(conn: &Connection, event_id: i64, id: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM raid_event_assignments WHERE id = ?1 AND event_id = ?2",
        params![id, event_id],
    )
}
