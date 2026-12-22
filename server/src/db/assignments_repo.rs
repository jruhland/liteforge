use serde::Serialize;
use tokio_postgres::Client;

use crate::pg::fmt_pg_err;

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

pub async fn list_assignments(client: &Client, event_id: i64) -> Vec<RaidAssignmentRow> {
    client
        .query(
            "SELECT id, event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at
             FROM raid_event_assignments
             WHERE event_id = $1
             ORDER BY boss_name ASC, role_type ASC, slot_label ASC, id ASC",
            &[&event_id],
        )
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|r| RaidAssignmentRow {
                    id: r.get(0),
                    event_id: r.get(1),
                    boss_name: r.get(2),
                    slot_label: r.get(3),
                    assigned_char: r.get(4),
                    role_type: r.get(5),
                    note: r.get(6),
                    updated_by: r.get(7),
                    updated_at: r.get(8),
                })
                .collect()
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

pub async fn insert_assignment(
    client: &Client,
    a: &NewAssignment<'_>,
) -> Result<i64, String> {
    let row = client
        .query_one(
            "INSERT INTO raid_event_assignments
                (event_id, boss_name, slot_label, assigned_char, role_type, note, updated_by, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING id",
            &[
                &a.event_id,
                &a.boss_name,
                &a.slot_label,
                &a.assigned_char,
                &a.role_type,
                &a.note,
                &a.updated_by,
                &a.now,
            ],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))?;
    Ok(row.get(0))
}

pub async fn delete_assignment(
    client: &Client,
    event_id: i64,
    id: i64,
) -> Result<u64, String> {
    client
        .execute(
            "DELETE FROM raid_event_assignments WHERE id = $1 AND event_id = $2",
            &[&id, &event_id],
        )
        .await
        .map_err(|e| fmt_pg_err(&e))
}
