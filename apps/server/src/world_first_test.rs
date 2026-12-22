use super::*;

#[test]
fn normalizes_blizzard_raid_and_guild_slugs() {
    assert_eq!(slugify_raid_name("Liberation of Undermine"), "liberation-of-undermine");
    assert_eq!(slugify_raid_name("Nerub-ar Palace"), "nerubar-palace");
    assert_eq!(
        slugify_raid_name("Amirdrassil, the Dream's Hope"),
        "amirdrassil-the-dreams-hope"
    );
    assert_eq!(
        canonical_world_guild_slug("Liquid", "illidan"),
        "liquid-illidan"
    );
    assert_eq!(
        canonical_world_guild_slug("Echo", "tarren-mill"),
        "echo-tarren-mill"
    );
}

#[test]
fn parses_and_merges_cross_faction_hall_of_fame_world_ranks() {
    let horde = serde_json::json!({
        "entries": [
            {
                "guild": {
                    "id": 1001,
                    "name": "Echo",
                    "realm": { "name": "Tarren Mill", "slug": "tarren-mill", "key": { "href": "https://eu.api.blizzard.com/data/wow/realm/1303?namespace=dynamic-eu" } }
                },
                "rank": 1,
                "timestamp": 1742090000000_i64
            },
            {
                "guild": {
                    "id": 1002,
                    "name": "Method",
                    "realm": { "name": "Twisting Nether", "slug": "twisting-nether" }
                },
                "region": "EU",
                "rank": 2,
                "timestamp": 1742120000000_i64
            }
        ]
    });
    let alliance = serde_json::json!({
        "entries": [
            {
                "guild": {
                    "id": 2001,
                    "name": "Liquid",
                    "realm": { "name": "Illidan", "slug": "illidan", "key": { "href": "https://us.api.blizzard.com/data/wow/realm/57?namespace=dynamic-us" } }
                },
                "rank": 1,
                "timestamp": 1742080000000_i64
            }
        ]
    });

    let mut all = parse_hall_of_fame_payload(
        &horde,
        "retail",
        "liberation-of-undermine",
        "Liberation of Undermine",
        514,
        "horde",
    );
    all.extend(parse_hall_of_fame_payload(
        &alliance,
        "retail",
        "liberation-of-undermine",
        "Liberation of Undermine",
        514,
        "alliance",
    ));
    let merged = merge_and_rank_world_first(all);

    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0].guild_name, "Liquid");
    assert_eq!(merged[0].world_rank, 1);
    assert_eq!(merged[0].region, "us");
    assert_eq!(merged[0].completed_at, 1742080000);

    assert_eq!(merged[1].guild_name, "Echo");
    assert_eq!(merged[1].world_rank, 2);
    assert_eq!(merged[1].region, "eu");

    assert_eq!(merged[2].guild_name, "Method");
    assert_eq!(merged[2].world_rank, 3);
    assert_eq!(merged[2].region, "eu");
}

#[test]
fn parses_and_classifies_blizzard_guild_achievements() {
    let payload = serde_json::json!({
        "achievements": [
            {
                "id": 41298,
                "achievement": { "id": 41298, "name": "Hall of Fame: Chrome King Gallywix" },
                "completed_timestamp": 1742080000000_i64
            },
            {
                "id": 41297,
                "achievement": { "id": 41297, "name": "Mythic: Chrome King Gallywix" },
                "completed_timestamp": 1742080000000_i64
            },
            {
                "id": 41296,
                "achievement": { "id": 41296, "name": "Ahead of the Curve: Chrome King Gallywix" },
                "completed_timestamp": 1741500000000_i64
            },
            {
                "id": 99999,
                "achievement": { "id": 99999, "name": "Classy Humans" },
                "completed_timestamp": 1700000000000_i64
            },
            {
                "id": 41295,
                "achievement": { "id": 41295, "name": "Mythic: Mug'zee, Heads of Security" }
            }
        ]
    });

    let rows = parse_guild_achievements_payload(&payload);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].achievement_id, 41298);
    assert!(rows[0].is_raid_kill);
    assert!(rows[0].is_milestone);
    assert_eq!(rows[0].difficulty, "mythic");

    assert_eq!(rows[1].achievement_id, 41297);
    assert!(rows[1].is_raid_kill);
    assert!(!rows[1].is_milestone);

    assert_eq!(rows[2].achievement_id, 41296);
    assert!(rows[2].is_raid_kill);
    assert!(rows[2].is_milestone);
    assert_eq!(rows[2].difficulty, "heroic");
}
