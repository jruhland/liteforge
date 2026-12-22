use tokio_postgres::Client;

pub async fn find_report_owner(client: &Client, code: &str) -> Option<(String, Option<i64>)> {
    client
        .query_opt(
            "SELECT code, author_user_id FROM log_reports WHERE UPPER(code) = UPPER($1)",
            &[&code],
        )
        .await
        .ok()?
        .map(|r| (r.get(0), r.get(1)))
}

pub async fn get_report_overview_gz(client: &Client, code: &str) -> Option<Vec<u8>> {
    client
        .query_opt(
            "SELECT overview_gz FROM log_reports WHERE UPPER(code) = UPPER($1)",
            &[&code],
        )
        .await
        .ok()?
        .map(|r| r.get(0))
}

pub async fn delete_report_cascade(client: &Client, real_code: &str) {
    let _ = client
        .execute(
            "DELETE FROM log_rankings WHERE report_code = $1",
            &[&real_code],
        )
        .await;
    let _ = client
        .execute(
            "DELETE FROM log_fights WHERE report_code = $1",
            &[&real_code],
        )
        .await;
    let _ = client
        .execute("DELETE FROM log_reports WHERE code = $1", &[&real_code])
        .await;
}

pub async fn ranking_percentile_counts(
    client: &Client,
    flavor: &str,
    encounter_id: i64,
    class_name: &str,
    use_hps: bool,
    val: f64,
) -> (i64, i64) {
    let enc_id = encounter_id as i32;
    let sql = if use_hps {
        "SELECT COUNT(*)::BIGINT,
                COUNT(*) FILTER (WHERE hps < $4)::BIGINT
         FROM log_rankings
         WHERE flavor = $1 AND encounter_id = $2 AND class_name = $3 AND role = 'healer'"
    } else {
        "SELECT COUNT(*)::BIGINT,
                COUNT(*) FILTER (WHERE dps < $4)::BIGINT
         FROM log_rankings
         WHERE flavor = $1 AND encounter_id = $2 AND class_name = $3 AND role <> 'healer'"
    };
    match client
        .query_one(sql, &[&flavor, &enc_id, &class_name, &val])
        .await
    {
        Ok(row) => {
            let total: i64 = row.get(0);
            if total <= 1 {
                (total, 0)
            } else {
                (total, row.get(1))
            }
        }
        Err(_) => (0, 0),
    }
}
