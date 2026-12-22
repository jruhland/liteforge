use tokio_postgres::Client;

use crate::wtf_backups::{row_to_summary, CloudWtfBackupSummary};

pub async fn find_by_sha256(
    client: &Client,
    owner_user_id: i64,
    flavor: &str,
    sha256: &str,
) -> Result<Option<(String, String)>, tokio_postgres::Error> {
    let row = client
        .query_opt(
            "SELECT id, file_rel_path FROM cloud_wtf_backups
             WHERE owner_user_id = $1 AND flavor = $2 AND sha256 = $3
             LIMIT 1",
            &[&owner_user_id, &flavor, &sha256],
        )
        .await?;
    Ok(row.map(|r| (r.get(0), r.get(1))))
}

pub async fn id_exists(client: &Client, backup_id: &str) -> bool {
    client
        .query_opt(
            "SELECT 1 FROM cloud_wtf_backups WHERE id = $1",
            &[&backup_id],
        )
        .await
        .ok()
        .flatten()
        .is_some()
}

pub async fn find_by_id(
    client: &Client,
    backup_id: &str,
) -> Result<CloudWtfBackupSummary, tokio_postgres::Error> {
    let row = client
        .query_one(
            "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                    machine_name, machine_os, machine_arch, machine_id, app_version,
                    original_ts, uploaded_at
             FROM cloud_wtf_backups WHERE id = $1",
            &[&backup_id],
        )
        .await?;
    Ok(row_to_summary(&row))
}

pub async fn list_for_user(
    client: &Client,
    owner_user_id: i64,
    all_flavors: bool,
    flavor: &str,
) -> Vec<CloudWtfBackupSummary> {
    client
        .query(
            "SELECT id, flavor, flavor_dir, client_name, label, sha256, size_bytes,
                    machine_name, machine_os, machine_arch, machine_id, app_version,
                    original_ts, uploaded_at
             FROM cloud_wtf_backups
             WHERE owner_user_id = $1 AND ($2 OR flavor = $3)
             ORDER BY original_ts DESC, uploaded_at DESC
             LIMIT 60",
            &[&owner_user_id, &all_flavors, &flavor],
        )
        .await
        .map(|rows| rows.iter().map(row_to_summary).collect())
        .unwrap_or_default()
}

pub async fn find_rel_path_for_user(
    client: &Client,
    backup_id: &str,
    owner_user_id: i64,
) -> Result<Option<String>, tokio_postgres::Error> {
    let row = client
        .query_opt(
            "SELECT file_rel_path FROM cloud_wtf_backups
             WHERE id = $1 AND owner_user_id = $2",
            &[&backup_id, &owner_user_id],
        )
        .await?;
    Ok(row.map(|r| r.get(0)))
}

pub async fn find_download_meta_for_user(
    client: &Client,
    backup_id: &str,
    owner_user_id: i64,
) -> Result<Option<(String, String, i64, String, String)>, tokio_postgres::Error> {
    let row = client
        .query_opt(
            "SELECT flavor_dir, label, original_ts, sha256, file_rel_path
             FROM cloud_wtf_backups
             WHERE id = $1 AND owner_user_id = $2",
            &[&backup_id, &owner_user_id],
        )
        .await?;
    Ok(row.map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4))))
}

pub async fn delete_for_user(
    client: &Client,
    backup_id: &str,
    owner_user_id: i64,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM cloud_wtf_backups WHERE id = $1 AND owner_user_id = $2",
            &[&backup_id, &owner_user_id],
        )
        .await
}

pub async fn delete_by_id(
    client: &Client,
    backup_id: &str,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM cloud_wtf_backups WHERE id = $1",
            &[&backup_id],
        )
        .await
}

pub async fn list_ids_for_retention(
    client: &Client,
    owner_user_id: i64,
    flavor: Option<&str>,
) -> Vec<(String, String)> {
    let rows = match flavor {
        Some(fl) => client
            .query(
                "SELECT id, file_rel_path FROM cloud_wtf_backups
                 WHERE owner_user_id = $1 AND flavor = $2
                 ORDER BY original_ts DESC, uploaded_at DESC",
                &[&owner_user_id, &fl],
            )
            .await
            .unwrap_or_default(),
        None => client
            .query(
                "SELECT id, file_rel_path FROM cloud_wtf_backups
                 WHERE owner_user_id = $1
                 ORDER BY original_ts DESC, uploaded_at DESC",
                &[&owner_user_id],
            )
            .await
            .unwrap_or_default(),
    };
    rows.into_iter().map(|r| (r.get(0), r.get(1))).collect()
}
