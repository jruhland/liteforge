use rusqlite::{params, Connection, OptionalExtension};

use crate::wtf_backups::{row_to_summary, CloudWtfBackupSummary};

pub fn find_by_sha256(
    conn: &Connection,
    owner_user_id: i64,
    flavor: &str,
    sha256: &str,
) -> rusqlite::Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT id, file_rel_path FROM cloud_wtf_backups
         WHERE owner_user_id = ?1 AND flavor = ?2 AND sha256 = ?3
         LIMIT 1",
        params![owner_user_id, flavor, sha256],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn id_exists(conn: &Connection, backup_id: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM cloud_wtf_backups WHERE id = ?1",
        params![backup_id],
        |_| Ok(true),
    )
    .optional()
    .unwrap_or(None)
    .unwrap_or(false)
}

pub fn find_by_id(
    conn: &Connection,
    backup_id: &str,
) -> rusqlite::Result<CloudWtfBackupSummary> {
    conn.query_row(
        "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                machine_name, machine_os, machine_arch, machine_id, app_version,
                original_ts, uploaded_at
         FROM cloud_wtf_backups WHERE id = ?1",
        params![backup_id],
        row_to_summary,
    )
}

pub fn list_for_user(
    conn: &Connection,
    owner_user_id: i64,
    all_flavors: bool,
    flavor: &str,
) -> Vec<CloudWtfBackupSummary> {
    conn.prepare(
        "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                machine_name, machine_os, machine_arch, machine_id, app_version,
                original_ts, uploaded_at
         FROM cloud_wtf_backups
         WHERE owner_user_id = ?1 AND (?2 = 1 OR flavor = ?3)
         ORDER BY original_ts DESC, uploaded_at DESC
         LIMIT 60",
    )
    .ok()
    .and_then(|mut st| {
        st.query_map(params![owner_user_id, i64::from(all_flavors), flavor], row_to_summary)
            .ok()
            .map(|rows| rows.flatten().collect())
    })
    .unwrap_or_default()
}

pub fn find_rel_path_for_user(
    conn: &Connection,
    backup_id: &str,
    owner_user_id: i64,
) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT file_rel_path FROM cloud_wtf_backups
         WHERE id = ?1 AND owner_user_id = ?2",
        params![backup_id, owner_user_id],
        |r| r.get(0),
    )
    .optional()
}

pub fn delete_for_user(
    conn: &Connection,
    backup_id: &str,
    owner_user_id: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM cloud_wtf_backups WHERE id = ?1 AND owner_user_id = ?2",
        params![backup_id, owner_user_id],
    )
}

pub fn delete_by_id(conn: &Connection, backup_id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM cloud_wtf_backups WHERE id = ?1",
        params![backup_id],
    )
}

pub fn list_ids_for_retention(
    conn: &Connection,
    owner_user_id: i64,
    flavor: Option<&str>,
) -> Vec<(String, String)> {
    match flavor {
        Some(fl) => conn
            .prepare(
                "SELECT id, file_rel_path FROM cloud_wtf_backups
                 WHERE owner_user_id = ?1 AND flavor = ?2
                 ORDER BY original_ts DESC, uploaded_at DESC",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map(params![owner_user_id, fl], |r| Ok((r.get(0)?, r.get(1)?)))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default(),
        None => conn
            .prepare(
                "SELECT id, file_rel_path FROM cloud_wtf_backups
                 WHERE owner_user_id = ?1
                 ORDER BY original_ts DESC, uploaded_at DESC",
            )
            .ok()
            .and_then(|mut st| {
                st.query_map(params![owner_user_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default(),
    }
}
