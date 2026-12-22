use super::*;
use std::io::Cursor;

#[test]
fn parses_wow_combat_log_encounters_pets_deaths_auras_and_raid_coach() {
    let sample_log = r#"12/18 20:00:00.100  COMBAT_LOG_VERSION,9,ADVANCED_LOG_ENABLED,0,BUILD_VERSION,1.60.1,PROJECT_ID,2
12/18 20:00:00.200  ZONE_CHANGE,616,"Hyjal Summit",0
12/18 20:00:01.000  ENCOUNTER_START,91001,"Rage Winterchill",9,20
12/18 20:00:01.100  SPELL_AURA_APPLIED,Player-1-0001,"Thrall-Forever",0x511,Player-1-0001,"Thrall-Forever",0x511,17538,"Elixir of the Mongoose",0x1,BUFF
12/18 20:00:01.200  SPELL_AURA_APPLIED,Player-1-0001,"Thrall-Forever",0x511,Player-1-0001,"Thrall-Forever",0x511,22888,"Rallying Cry of the Dragonslayer",0x1,BUFF
12/18 20:00:01.500  SPELL_SUMMON,Player-1-0002,"Rexxar-Forever",0x512,Pet-0-1-1-1-4444-0001,"Misha",0x1114,883,"Call Pet",0x1
12/18 20:00:02.000  SPELL_CAST_SUCCESS,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1
12/18 20:00:02.100  SPELL_DAMAGE,Player-1-0001,"Thrall-Forever",0x511,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,17364,"Stormstrike",0x1,1850,0,1,0,0,0,1,0,0
12/18 20:00:03.000  SPELL_CAST_SUCCESS,Player-1-0002,"Rexxar-Forever",0x512,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,19434,"Aimed Shot",0x1
12/18 20:00:03.100  RANGE_DAMAGE,Player-1-0002,"Rexxar-Forever",0x512,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,19434,"Aimed Shot",0x1,2400,0,1,0,0,0,1,0,0
12/18 20:00:03.500  SWING_DAMAGE,Pet-0-1-1-1-4444-0001,"Misha",0x1114,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,620,0,1,0,0,0,0,0,0
12/18 20:00:05.000  SPELL_DAMAGE,Creature-0-1-616-1-17767-0001,"Rage Winterchill",0x10a48,Player-1-0002,"Rexxar-Forever",0x512,31249,"Icebolt",0x10,4100,200,16,0,0,0,1,0,0
12/18 20:00:05.100  UNIT_DIED,0000000000000000,nil,0x80000000,Player-1-0002,"Rexxar-Forever",0x512
12/18 20:00:08.000  SPELL_CAST_SUCCESS,Player-1-0003,"Zabra-Forever",0x514,Player-1-0001,"Thrall-Forever",0x511,10917,"Flash Heal",0x2
12/18 20:00:08.100  SPELL_HEAL,Player-1-0003,"Zabra-Forever",0x514,Player-1-0001,"Thrall-Forever",0x511,10917,"Flash Heal",0x2,1400,200,0,1
12/18 20:00:31.000  ENCOUNTER_END,91001,"Rage Winterchill",9,20,1
"#;

    let report =
        parse_combat_log_reader(Cursor::new(sample_log.as_bytes()), "forever", "", None)
            .expect("parses Forever raid combat log");
    assert_eq!(report.zone_name, "Hyjal Summit");
    assert_eq!(report.realm, "Forever");
    assert_eq!(report.boss_kills, 1);
    assert_eq!(report.fights.len(), 1);

    let f = &report.fights[0];
    assert!(f.summary.kill);
    assert_eq!(f.summary.name, "Rage Winterchill");
    assert_eq!(f.deaths.len(), 1);
    assert_eq!(f.deaths[0].player_name, "Rexxar");
    assert_eq!(f.deaths[0].killing_ability, "Icebolt");

    let rexxar = f.players.iter().find(|p| p.name == "Rexxar").unwrap();
    assert_eq!(rexxar.class_name, "Hunter");
    assert_eq!(rexxar.damage_done, 2400 + 620); // Owner + Pet Misha attributed!
    assert!(rexxar.damage_abilities.iter().any(|a| a.is_pet));

    let thrall = f.players.iter().find(|p| p.name == "Thrall").unwrap();
    assert_eq!(thrall.class_name, "Shaman");
    assert_eq!(thrall.spec_name, "Enhancement");
    assert!(thrall.consumables.iter().any(|c| c.contains("Mongoose")));
    assert!(thrall.world_buffs.iter().any(|w| w.contains("Dragonslayer")));

    assert!(!f.coach_tips.is_empty());
}

#[test]
fn parses_forever_two_word_names_combatant_info_gear_casts_and_multi_instance_zones() {
    // Mirrors exact real WoW Forever combat log lines from LF1EA4E18FF3C7
    let sample_log = r#"12/20 20:00:00.100  COMBAT_LOG_VERSION,9,ADVANCED_LOG_ENABLED,1,BUILD_VERSION,1.15.7,PROJECT_ID,2
12/20 20:00:01.000  ZONE_CHANGE,249,"Onyxia's Lair",9
12/20 20:01:00.000  ENCOUNTER_START,1084,"Onyxia",9,40,249
12/20 20:01:00.010  COMBATANT_INFO,Player-1-0001,0,150,245,380,120,110,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,2850,1485,[(1,2,3)],(0,0,0,0),[(16939,76,(2544,0,0),(),()),(18404,74,(0,0,0),(),()),(16937,76,(0,0,0),(),()),(0,0,(),(),()),(16942,76,(1891,0,0),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(18713,75,(0,0,0),(),()),(0,0,(),(),()),(18715,75,(0,0,0),(),()),(0,0,(),(),())],[]
12/20 20:01:00.020  COMBATANT_INFO,Player-1-0002,0,410,120,450,60,70,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7200,1491,[],(0,0,0,0),[(16963,76,(0,0,0),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),()),(19019,80,(1900,0,0),(),()),(0,0,(),(),()),(0,0,(),(),()),(0,0,(),(),())],[]
12/20 20:01:02.000  SPELL_CAST_SUCCESS,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,19434,"Aimed Shot",0x1
12/20 20:01:02.100  RANGE_DAMAGE,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,19434,"Aimed Shot",0x1,Player-1-0001,0000000000000000,100,100,0,0,0,0,0,0,0,0,0,0,2200,0,1,0,0,0,1,0,0
12/20 20:01:03.000  SPELL_CAST_SUCCESS,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,14290,"Multi-Shot",0x1
12/20 20:01:03.100  RANGE_DAMAGE,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,14290,"Multi-Shot",0x1,Player-1-0001,0000000000000000,100,100,0,0,0,0,0,0,0,0,0,0,1400,0,1,0,0,0,0,0,0
12/20 20:01:04.000  SPELL_CAST_SUCCESS,Player-1-0002,"Double-Clutchin-PvP-US",0x512,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,23922,"Shield Slam",0x1
12/20 20:01:04.100  SPELL_DAMAGE,Player-1-0002,"Double-Clutchin-PvP-US",0x512,0x0,Creature-0-1-249-1-10184-0001,"Onyxia",0x10a48,0x0,23922,"Shield Slam",0x1,Player-1-0002,0000000000000000,100,100,0,0,0,0,0,0,0,0,0,0,980,0,1,0,0,0,0,0,0
12/20 20:01:30.000  ENCOUNTER_END,1084,"Onyxia",9,40,1
12/20 20:05:00.000  ZONE_CHANGE,1,"Orgrimmar",0
12/20 20:10:00.000  ZONE_CHANGE,2981,"Hyjal Summit",242
12/20 20:10:30.000  ZONE_CHANGE,2981,"The Rootspire",242
12/20 20:11:00.000  ENCOUNTER_START,3601,"Archonus",242,20,2981
12/20 20:11:02.000  SPELL_CAST_SUCCESS,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-2981-1-99999-0001,"Archonus",0x10a48,0x0,19434,"Aimed Shot",0x1
12/20 20:11:02.100  RANGE_DAMAGE,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-2981-1-99999-0001,"Archonus",0x10a48,0x0,19434,"Aimed Shot",0x1,Player-1-0001,0000000000000000,100,100,0,0,0,0,0,0,0,0,0,0,2100,0,1,0,0,0,0,0,0
12/20 20:11:20.000  ENCOUNTER_END,3601,"Archonus",242,20,0
12/20 20:13:00.000  ENCOUNTER_START,3601,"Archonus",242,20,2981
12/20 20:13:02.000  SPELL_CAST_SUCCESS,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-2981-1-99999-0001,"Archonus",0x10a48,0x0,19434,"Aimed Shot",0x1
12/20 20:13:02.100  RANGE_DAMAGE,Player-1-0001,"Antonio-Sanctus-PvP-US",0x511,0x0,Creature-0-1-2981-1-99999-0001,"Archonus",0x10a48,0x0,19434,"Aimed Shot",0x1,Player-1-0001,0000000000000000,100,100,0,0,0,0,0,0,0,0,0,0,2500,0,1,0,0,0,1,0,0
12/20 20:13:30.000  ENCOUNTER_END,3601,"Archonus",242,20,1
12/20 20:20:00.000  ZONE_CHANGE,1,"Orgrimmar",0
"#;

    let report =
        parse_combat_log_reader(Cursor::new(sample_log.as_bytes()), "forever", "", None)
            .expect("parses Forever multi-instance raid log");

    // Orgrimmar (difficulty 0) must NOT poison the report zone!
    assert_eq!(report.zone_name, "Onyxia's Lair & Hyjal Summit");
    assert_eq!(report.realm, "PvP");
    assert_eq!(report.boss_kills, 2);
    assert_eq!(report.wipes, 1);
    assert_eq!(report.fights.len(), 3);

    // Per-fight instance resolution & subzone roll-up (The Rootspire -> Hyjal Summit via instance_id 2981)
    assert_eq!(report.fights[0].summary.zone_name, "Onyxia's Lair");
    assert_eq!(report.fights[0].summary.instance_id, 249);
    assert_eq!(report.fights[1].summary.zone_name, "Hyjal Summit");
    assert_eq!(report.fights[1].summary.instance_id, 2981);
    assert!(!report.fights[1].summary.kill);
    assert_eq!(report.fights[2].summary.zone_name, "Hyjal Summit");
    assert!(report.fights[2].summary.kill);

    // Two-word WoW Forever player names + COMBATANT_INFO gear/stats + casts
    let ony = &report.fights[0];
    let antonio = ony
        .players
        .iter()
        .find(|p| p.name == "Antonio Sanctus")
        .expect("full two-word name preserved");
    assert_eq!(antonio.realm, "PvP");
    assert_eq!(antonio.class_name, "Hunter");
    assert_eq!(antonio.faction, "Horde");
    assert_eq!(antonio.gear.len(), 6);
    assert_eq!(antonio.gear[0].slot, 1);
    assert_eq!(antonio.gear[0].item_id, 16939);
    assert_eq!(antonio.gear[0].item_level, 76);
    assert_eq!(antonio.gear[0].enchant_id, 2544);
    assert!(antonio.avg_item_level >= 75);
    let stats = antonio.stats.as_ref().expect("COMBATANT_INFO stats");
    assert_eq!(stats.agility, 245);
    assert_eq!(stats.stamina, 380);
    assert_eq!(stats.armor, 2850);
    assert_eq!(antonio.cast_abilities.len(), 2);
    assert!(antonio
        .cast_abilities
        .iter()
        .any(|c| c.spell_id == 19434 && c.hits == 1));
    assert!(antonio
        .cast_abilities
        .iter()
        .any(|c| c.spell_id == 14290 && c.hits == 1));

    let clutch = ony
        .players
        .iter()
        .find(|p| p.name == "Double Clutchin")
        .expect("second two-word name preserved");
    assert_eq!(clutch.class_name, "Warrior");
    assert_eq!(clutch.gear.len(), 2);
    assert_eq!(clutch.gear[1].slot, 16);
    assert_eq!(clutch.gear[1].item_id, 19019);
    assert_eq!(clutch.gear[1].enchant_id, 1900);

    // Classic/Retail single-word Name-Realm still splits cleanly
    assert_eq!(
        split_player_name_realm("Thrall-CrusaderStrike"),
        ("Thrall".to_string(), "CrusaderStrike".to_string(), None)
    );
    assert_eq!(
        split_player_name_realm("Antonio-Sanctus-PvP-US"),
        ("Antonio Sanctus".to_string(), "PvP".to_string(), Some("us".to_string()))
    );

    // Smart session splitter cleanly separates Onyxia's Lair and Hyjal Summit into 2 reports
    // while preserving each fight's exact raw_start_line..raw_end_line pointers!
    let orig_hyjal_start_line = report.fights[1].summary.raw_start_line;
    let sessions = split_parsed_report_by_session(report);
    assert_eq!(sessions.len(), 2);

    assert_eq!(sessions[0].zone_name, "Onyxia's Lair");
    assert_eq!(sessions[0].boss_kills, 1);
    assert_eq!(sessions[0].wipes, 0);
    assert_eq!(sessions[0].fights.len(), 1);
    assert_eq!(sessions[0].fights[0].summary.fight_id, 1);
    assert_eq!(sessions[0].participants.len(), 2);

    assert_eq!(sessions[1].zone_name, "Hyjal Summit");
    assert_eq!(sessions[1].boss_kills, 1);
    assert_eq!(sessions[1].wipes, 1);
    assert_eq!(sessions[1].fights.len(), 2);
    assert_eq!(sessions[1].fights[0].summary.fight_id, 1);
    assert_eq!(sessions[1].fights[1].summary.fight_id, 2);
    assert_eq!(sessions[1].fights[0].summary.raw_start_line, orig_hyjal_start_line);
    assert_eq!(sessions[1].participants.len(), 1);
}
