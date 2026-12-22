use tokio_postgres::Client;

pub async fn build_code_exists(client: &Client, code: &str) -> bool {
    client
        .query_opt(
            "SELECT 1 FROM armory_builds WHERE code = $1",
            &[&code],
        )
        .await
        .ok()
        .flatten()
        .is_some()
}

pub async fn delete_build_for_author(
    client: &Client,
    code: &str,
    author_user_id: i64,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM armory_builds WHERE code = $1 AND author_user_id = $2",
            &[&code, &author_user_id],
        )
        .await
}

pub async fn delete_crafter_recipes_for_char(
    client: &Client,
    flavor: &str,
    realm_slug: &str,
    char_lower: &str,
    profession: &str,
) -> Result<u64, tokio_postgres::Error> {
    client
        .execute(
            "DELETE FROM crafter_recipes
             WHERE flavor = $1 AND realm_slug = $2 AND char_name_lower = $3 AND profession = $4",
            &[&flavor, &realm_slug, &char_lower, &profession],
        )
        .await
}
