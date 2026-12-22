use super::*;

#[test]
fn parses_curseforge_mod_and_slug_and_flavor_mapping() {
    assert_eq!(
        parse_curseforge_slug("https://www.curseforge.com/wow/addons/leatrix-plus/files"),
        Some("leatrix-plus".to_string())
    );
    assert_eq!(map_cf_game_version_type_to_flavor(67408), Some("classic_era"));
    assert_eq!(map_cf_game_version_type_to_flavor(517), Some("retail"));

    let raw = serde_json::json!({
        "id": 9942,
        "name": "Questie",
        "slug": "questie",
        "summary": "Standalone Classic QuestHelper",
        "downloadCount": 42000000,
        "authors": [{ "name": "AeroScripts" }],
        "categories": [{ "name": "Quests & Leveling" }],
        "latestFilesIndexes": [
            { "fileId": 88101, "filename": "Questie-v10.5.0.zip", "gameVersionTypeId": 67408 },
            { "fileId": 88102, "filename": "Questie-v10.5.0-tbc.zip", "gameVersionTypeId": 73713 }
        ]
    });
    let norm = parse_cf_mod_to_normalized(&raw).unwrap();
    assert_eq!(norm.mod_id, 9942);
    assert_eq!(norm.author, "AeroScripts");
    assert_eq!(norm.flavors, vec!["classic_era", "tbc_classic"]);
    assert_eq!(norm.latest_file_id, Some(88101));
}

#[test]
fn builds_mirror_urls_and_enforces_https() {
    assert_eq!(
        cf_mirror_download_url("https://liteforge-market.fly.dev/api/v1/cf/", 123, 456),
        "https://liteforge-market.fly.dev/api/v1/cf/mods/123/files/456/download"
    );
    assert!(cf_search_url(DEFAULT_MIRROR_CF_BASE, "bags & bank", "forever", 0, 20)
        .contains("searchFilter=bags%20%26%20bank"));
    assert!(is_allowed_upstream_url(
        "https://edge.forgecdn.net/files/123/addon.zip",
        CF_UPSTREAM_API_BASE
    ));
    assert!(!is_allowed_upstream_url(
        "http://edge.forgecdn.net/files/123/addon.zip",
        CF_UPSTREAM_API_BASE
    ));
    assert!(is_allowed_upstream_url(
        "http://127.0.0.1:9999/addon.zip",
        "http://127.0.0.1:9999"
    ));
}
