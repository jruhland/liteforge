use tokio_postgres::Client;

pub async fn get_content_hash(client: &Client, mod_id: i64) -> Option<String> {
    client
        .query_opt(
            "SELECT content_hash FROM addon_index WHERE mod_id = $1",
            &[&mod_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| r.get(0))
}

pub async fn find_file_blob(
    client: &Client,
    mod_id: i64,
    file_id: i64,
) -> Option<(String, String, String)> {
    client
        .query_opt(
            "SELECT sha256, file_name, blob_rel_path
             FROM addon_files
             WHERE mod_id = $1 AND file_id = $2",
            &[&mod_id, &file_id],
        )
        .await
        .ok()
        .flatten()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
}
