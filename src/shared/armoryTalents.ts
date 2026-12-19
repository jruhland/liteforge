import type {
  ArmoryEquippedItem,
  ArmoryStatsPayload,
  ArmoryTalentOrderStep,
  ArmoryTalentsPayload,
  ArmoryTalentTreeAllocation,
} from "./types";

// ============================================================================
// 19-Slot WoW Paperdoll Equipment Definitions
// ============================================================================

export interface ArmorySlotMeta {
  slot: number;
  label: string;
  shortLabel: string;
  emptyIcon: string;
}

export const ARMORY_LEFT_SLOTS: ArmorySlotMeta[] = [
  { slot: 1, label: "Head", shortLabel: "Head", emptyIcon: "inv_helmet_03" },
  { slot: 2, label: "Neck", shortLabel: "Neck", emptyIcon: "inv_jewelry_amulet_03" },
  { slot: 3, label: "Shoulder", shortLabel: "Shoulder", emptyIcon: "inv_shoulder_02" },
  { slot: 15, label: "Back", shortLabel: "Back", emptyIcon: "inv_misc_cape_18" },
  { slot: 5, label: "Chest", shortLabel: "Chest", emptyIcon: "inv_chest_plate04" },
  { slot: 4, label: "Shirt", shortLabel: "Shirt", emptyIcon: "inv_shirt_white_01" },
  { slot: 19, label: "Tabard", shortLabel: "Tabard", emptyIcon: "inv_shirt_guildtabard_01" },
  { slot: 9, label: "Wrist", shortLabel: "Wrist", emptyIcon: "inv_bracer_07" },
];

export const ARMORY_RIGHT_SLOTS: ArmorySlotMeta[] = [
  { slot: 10, label: "Hands", shortLabel: "Hands", emptyIcon: "inv_gauntlets_04" },
  { slot: 6, label: "Waist", shortLabel: "Waist", emptyIcon: "inv_belt_03" },
  { slot: 7, label: "Legs", shortLabel: "Legs", emptyIcon: "inv_pants_04" },
  { slot: 8, label: "Feet", shortLabel: "Feet", emptyIcon: "inv_boots_05" },
  { slot: 11, label: "Finger 1", shortLabel: "Ring 1", emptyIcon: "inv_jewelry_ring_03" },
  { slot: 12, label: "Finger 2", shortLabel: "Ring 2", emptyIcon: "inv_jewelry_ring_05" },
  { slot: 13, label: "Trinket 1", shortLabel: "Trinket 1", emptyIcon: "inv_jewelry_talisman_07" },
  { slot: 14, label: "Trinket 2", shortLabel: "Trinket 2", emptyIcon: "inv_jewelry_talisman_08" },
];

export const ARMORY_WEAPON_SLOTS: ArmorySlotMeta[] = [
  { slot: 16, label: "Main Hand", shortLabel: "Main Hand", emptyIcon: "inv_sword_04" },
  { slot: 17, label: "Off Hand", shortLabel: "Off Hand", emptyIcon: "inv_shield_06" },
  { slot: 18, label: "Ranged / Relic", shortLabel: "Ranged", emptyIcon: "inv_weapon_bow_07" },
];

export const ARMORY_ALL_SLOTS: ArmorySlotMeta[] = [
  ...ARMORY_LEFT_SLOTS,
  ...ARMORY_RIGHT_SLOTS,
  ...ARMORY_WEAPON_SLOTS,
];

export function getArmorySlotMeta(slot: number): ArmorySlotMeta {
  return (
    ARMORY_ALL_SLOTS.find((s) => s.slot === slot) || {
      slot,
      label: `Slot ${slot}`,
      shortLabel: `Slot ${slot}`,
      emptyIcon: "inv_misc_questionmark",
    }
  );
}

// ============================================================================
// Classes, Races & Flavor Rules
// ============================================================================

export interface ArmoryClassMeta {
  name: string;
  icon: string;
  powerType: "Mana" | "Rage" | "Energy" | "Runic Power";
  classicAvailable: boolean;
}

export const ARMORY_CLASSES: ArmoryClassMeta[] = [
  { name: "Warrior", icon: "classicon_warrior", powerType: "Rage", classicAvailable: true },
  { name: "Paladin", icon: "classicon_paladin", powerType: "Mana", classicAvailable: true },
  { name: "Hunter", icon: "classicon_hunter", powerType: "Mana", classicAvailable: true },
  { name: "Rogue", icon: "classicon_rogue", powerType: "Energy", classicAvailable: true },
  { name: "Priest", icon: "classicon_priest", powerType: "Mana", classicAvailable: true },
  { name: "Shaman", icon: "classicon_shaman", powerType: "Mana", classicAvailable: true },
  { name: "Mage", icon: "classicon_mage", powerType: "Mana", classicAvailable: true },
  { name: "Warlock", icon: "classicon_warlock", powerType: "Mana", classicAvailable: true },
  { name: "Druid", icon: "classicon_druid", powerType: "Mana", classicAvailable: true },
  { name: "Death Knight", icon: "classicon_deathknight", powerType: "Runic Power", classicAvailable: false },
  { name: "Monk", icon: "classicon_monk", powerType: "Energy", classicAvailable: false },
  { name: "Demon Hunter", icon: "classicon_demonhunter", powerType: "Rage", classicAvailable: false },
  { name: "Evoker", icon: "classicon_evoker", powerType: "Mana", classicAvailable: false },
];

export function classesForFlavor(flavor: string): ArmoryClassMeta[] {
  if (flavor === "retail") return ARMORY_CLASSES;
  if (flavor === "classic") {
    return ARMORY_CLASSES.filter(
      (c) => c.classicAvailable || c.name === "Death Knight" || c.name === "Monk",
    );
  }
  return ARMORY_CLASSES.filter((c) => c.classicAvailable);
}

export function racesForFlavor(flavor: string): { name: string; faction: "Alliance" | "Horde" }[] {
  const base: { name: string; faction: "Alliance" | "Horde" }[] = [
    { name: "Human", faction: "Alliance" },
    { name: "Dwarf", faction: "Alliance" },
    { name: "Night Elf", faction: "Alliance" },
    { name: "Gnome", faction: "Alliance" },
    { name: "Orc", faction: "Horde" },
    { name: "Undead", faction: "Horde" },
    { name: "Tauren", faction: "Horde" },
    { name: "Troll", faction: "Horde" },
  ];
  if (flavor === "forever") {
    return [
      ...base.slice(0, 4),
      { name: "Skyborne", faction: "Alliance" },
      ...base.slice(4),
    ];
  }
  if (flavor === "classic_anniversary") {
    return [
      ...base.slice(0, 4),
      { name: "Draenei", faction: "Alliance" },
      ...base.slice(4),
      { name: "Blood Elf", faction: "Horde" },
    ];
  }
  if (flavor === "classic" || flavor === "retail") {
    return [
      ...base.slice(0, 4),
      { name: "Draenei", faction: "Alliance" },
      { name: "Worgen", faction: "Alliance" },
      { name: "Pandaren", faction: "Alliance" },
      ...base.slice(4),
      { name: "Blood Elf", faction: "Horde" },
      { name: "Goblin", faction: "Horde" },
    ];
  }
  return base;
}

export function defaultMaxLevelForFlavor(flavor: string): number {
  switch (flavor) {
    case "classic_anniversary":
      return 70;
    case "classic":
      return 90;
    case "retail":
      return 80;
    default:
      return 60;
  }
}

export function maxTalentPointsForLevel(level: number, flavor: string): number {
  const cap = defaultMaxLevelForFlavor(flavor);
  const clamped = Math.max(1, Math.min(cap, Math.floor(level || 60)));
  if (clamped < 10) return 0;
  return clamped - 9;
}

// ============================================================================
// 3-Tree Class Talent Definitions (All 9 Classic/Forever Classes + Expansion Specs)
// ============================================================================

export interface TalentNodeDef {
  tier: number; // 0..6
  col: number; // 0..3
  name: string;
  icon: string;
  maxRank: number;
  desc: string;
  req?: string; // optional `"tier:col"` prerequisite in the same tree
  unknown?: boolean; // reserved "?" placeholder slot present in the WoW Forever client grid
}

export interface TalentTreeDef {
  name: string;
  icon: string;
  role: string;
  nodes: TalentNodeDef[];
}

export interface ClassTalentPreset {
  label: string;
  summary: string;
  trees: [Record<string, number>, Record<string, number>, Record<string, number>];
}

export function talentNodeKey(tier: number, col: number): string {
  return `${tier}:${col}`;
}

function n(
  tier: number,
  col: number,
  name: string,
  icon: string,
  maxRank: number,
  desc: string,
  req?: string,
): TalentNodeDef {
  return { tier, col, name, icon, maxRank, desc, req };
}

export const CLASS_TALENT_TREES: Record<string, TalentTreeDef[]> = {
  Warrior: [
    {
      name: "Arms",
      icon: "ability_rogue_eviscerate",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Improved Heroic Strike", "ability_rogue_ambush", 3, "Reduces the cost of your Heroic Strike ability by 1/2/3 rage points."),
        n(0, 1, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1% per rank."),
        n(0, 2, "Improved Rend", "ability_gouge", 3, "Increases the bleed damage done by your Rend ability by 15/25/35%."),
        n(1, 0, "Improved Charge", "ability_warrior_charge", 2, "Increases the amount of rage generated by your Charge ability by 3/6."),
        n(1, 1, "Tactical Mastery", "spell_nature_enchantarmor", 5, "You retain up to 5/10/15/20/25 of your rage points when you change stances."),
        n(1, 3, "Improved Thunder Clap", "ability_thunderclap", 3, "Reduces the cost of your Thunder Clap ability by 1/2/4 rage points."),
        n(2, 0, "Improved Overpower", "inv_sword_05", 2, "Increases the critical strike chance of your Overpower ability by 25/50%."),
        n(2, 1, "Anger Management", "spell_holy_blessingofstamina", 1, "Increases the time required for your rage to decay while out of combat by 30%.", "1:1"),
        n(2, 2, "Deep Wounds", "ability_backstab", 3, "Your critical strikes cause the opponent to bleed, dealing 20/40/60% of your melee weapon's average damage over 12 sec.", "0:2"),
        n(3, 1, "Two-Handed Weapon Specialization", "inv_axe_09", 5, "Increases the damage you deal with two-handed melee weapons by 1% per rank."),
        n(3, 2, "Impale", "ability_searingarrow", 2, "Increases the critical strike damage bonus of your abilities in Battle, Defensive, and Berserker stance by 10/20%.", "2:2"),
        n(4, 0, "Axe Specialization", "inv_axe_06", 5, "Increases your chance to get a critical strike with Axes and Polearms by 1% per rank."),
        n(4, 1, "Sweeping Strikes", "ability_rogue_slicedice", 1, "Your next 5 melee attacks strike an additional nearby opponent."),
        n(4, 2, "Mace Specialization", "inv_mace_01", 5, "Gives you a chance to stun your target for 3 sec with a Mace."),
        n(4, 3, "Sword Specialization", "inv_sword_27", 5, "Gives you a 1% chance per rank to get an extra attack on the same target after dealing damage with your Sword."),
        n(5, 0, "Improved Intercept", "ability_rogue_sprint", 2, "Reduces the cooldown of your Intercept ability by 5/10 sec."),
        n(5, 2, "Improved Hamstring", "ability_shockwave", 3, "Gives your Hamstring ability a 5/10/15% chance to immobilize the target for 5 sec."),
        n(6, 1, "Mortal Strike", "ability_warrior_savageblow", 1, "A vicious strike that deals weapon damage plus 160 and wounds the target, reducing the effectiveness of any healing by 50% for 10 sec.", "4:1"),
      ],
    },
    {
      name: "Fury",
      icon: "ability_warrior_innerrage",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Booming Voice", "spell_nature_purge", 5, "Increases the area of effect and duration of your Battle Shout and Demoralizing Shout by 10% per rank."),
        n(0, 2, "Cruelty", "ability_rogue_eviscerate", 5, "Increases your chance to get a critical strike with melee weapons by 1% per rank."),
        n(1, 1, "Improved Demoralizing Shout", "ability_warrior_warcry", 5, "Increases the melee attack power reduction of your Demoralizing Shout by 8% per rank."),
        n(1, 2, "Unbridled Wrath", "spell_nature_stoneclawtotem", 5, "Gives you a 8% chance per rank to generate an additional Rage point when you deal melee damage."),
        n(2, 0, "Improved Cleave", "ability_warrior_cleave", 3, "Increases the bonus damage done by your Cleave ability by 40/80/120%."),
        n(2, 1, "Piercing Howl", "spell_shadow_deathscream", 1, "Causes all enemies near the warrior to be dazed, reducing movement speed by 50% for 6 sec."),
        n(2, 2, "Blood Craze", "spell_shadow_summonimp", 3, "Regenerates 1/2/3% of your total Health over 6 sec after being the victim of a critical strike."),
        n(2, 3, "Improved Battle Shout", "ability_warrior_battleshout", 5, "Increases the melee attack power bonus of your Battle Shout by 5% per rank."),
        n(3, 0, "Dual Wield Specialization", "ability_dualwield", 5, "Increases the damage done by your offhand weapon by 5% per rank."),
        n(3, 1, "Improved Execute", "inv_sword_48", 2, "Reduces the Rage cost of your Execute ability by 2/5."),
        n(3, 2, "Enrage", "spell_shadow_unholyfrenzy", 5, "Gives you a 5/10/15/20/25% melee damage bonus for 12 sec up to 12 swings after being the victim of a critical strike."),
        n(4, 0, "Improved Slam", "ability_warrior_decisivestrike", 5, "Decreases the casting time of your Slam ability by 0.1 sec per rank."),
        n(4, 1, "Death Wish", "spell_shadow_deathpact", 1, "When activated, increases your physical damage by 20% and makes you immune to Fear effects, but lowers your armor and all resistances by 20% for 30 sec."),
        n(4, 3, "Improved Berserker Rage", "spell_nature_ancestralguardian", 2, "The Berserker Rage ability will generate 5/10 rage when used."),
        n(5, 0, "Flurry", "ability_ghoulfrenzy", 5, "Increases your attack speed by 10/15/20/25/30% for your next 3 swings after dealing a melee critical strike.", "3:2"),
        n(6, 1, "Bloodthirst", "spell_nature_bloodlust", 1, "Instantly attack the target causing damage equal to 45% of your attack power. In addition, the next 5 successful melee attacks will restore health.", "4:1"),
      ],
    },
    {
      name: "Protection",
      icon: "ability_warrior_defensivestance",
      role: "Tank",
      nodes: [
        n(0, 1, "Shield Specialization", "inv_shield_06", 5, "Increases your chance to block attacks with a shield by 1% per rank and has a 20% chance per rank to generate 1 rage when a block occurs."),
        n(0, 2, "Anticipation", "spell_nature_mirrorimage", 5, "Increases your Defense skill by 2 per rank."),
        n(1, 0, "Improved Bloodrage", "ability_racial_bloodrage", 2, "Increases the instant Rage generated by your Bloodrage ability by 2/5."),
        n(1, 2, "Toughness", "spell_holy_devotion", 5, "Increases your armor value from items by 2% per rank."),
        n(1, 3, "Iron Will", "spell_magic_magearmor", 5, "Increases your chance to resist Stun and Charm effects by 3% per rank."),
        n(2, 0, "Last Stand", "spell_holy_ashestoashes", 1, "When activated, temporarily grants you 30% of your maximum hit points for 20 sec.", "1:0"),
        n(2, 1, "Improved Shield Block", "ability_defend", 3, "Allows your Shield Block ability to block an additional attack and increases the duration by 0.5/1/2 sec.", "0:1"),
        n(2, 2, "Improved Revenge", "ability_warrior_revenge", 3, "Gives your Revenge ability a 15/30/45% chance to stun the target for 3 sec."),
        n(2, 3, "Defiance", "ability_warrior_innerrage", 5, "Increases the threat generated by your attacks by 3% per rank while in Defensive Stance."),
        n(3, 0, "Improved Sunder Armor", "ability_warrior_sunder", 3, "Reduces the cost of your Sunder Armor ability by 1/2/3 rage points."),
        n(3, 1, "Improved Disarm", "ability_warrior_disarm", 3, "Increases the duration of your Disarm ability by 1/2/3 secs."),
        n(3, 2, "Improved Taunt", "spell_nature_reincarnation", 2, "Reduces the cooldown of your Taunt ability by 1/2 sec."),
        n(4, 0, "Improved Shield Wall", "ability_warrior_shieldwall", 2, "Increases the effect duration of your Shield Wall ability by 3/5 secs."),
        n(4, 1, "Concussion Blow", "ability_thunderbolt", 1, "Stuns the opponent for 5 sec."),
        n(4, 2, "Improved Shield Bash", "ability_warrior_shieldbash", 2, "Gives your Shield Bash ability a 50/100% chance to silence the target for 3 sec."),
        n(5, 2, "One-Handed Weapon Specialization", "inv_sword_20", 5, "Increases the damage you deal with One-Handed Melee weapons by 2% per rank."),
        n(6, 1, "Shield Slam", "inv_shield_05", 1, "Slam the target with your shield, causing high threat and dispelling 1 magic effect on the target.", "4:1"),
      ],
    },
  ],

  Paladin: [
    {
      name: "Holy",
      icon: "spell_holy_holybolt",
      role: "Healer",
      nodes: [
        n(0, 1, "Divine Strength", "ability_golemthunderclap", 5, "Increases your Strength by 2% per rank."),
        n(0, 2, "Divine Intellect", "spell_nature_sleep", 5, "Increases your total Intellect by 2% per rank."),
        n(1, 1, "Spiritual Focus", "spell_arcane_blink", 5, "Gives your Flash of Light and Holy Light spells a 14% chance per rank to not lose casting time when you take damage."),
        n(1, 2, "Improved Seal of Righteousness", "ability_thunderbolt", 5, "Increases the damage done by your Seal of Righteousness and Judgement of Righteousness by 3% per rank."),
        n(2, 0, "Healing Light", "spell_holy_holybolt", 3, "Increases the amount healed by your Holy Light and Flash of Light spells by 4/8/12%."),
        n(2, 1, "Consecration", "spell_holy_innerfire", 1, "Consecrates the land beneath Paladin, doing Holy damage over 8 sec to enemies who enter the area."),
        n(2, 2, "Improved Lay on Hands", "spell_holy_layonhands", 2, "Gives the target of your Lay on Hands spell a 15/30% bonus to their armor value from items for 2 min."),
        n(2, 3, "Unyielding Faith", "spell_holy_unyieldingfaith", 2, "Increases your chance to resist Fear and Disorient effects by 5/10%."),
        n(3, 1, "Illumination", "spell_holy_greaterheal", 5, "After getting a critical effect from your Flash of Light, Holy Light, or Holy Shock heal spell, gives you a 20% chance per rank to gain Mana equal to the base cost of the spell."),
        n(3, 2, "Improved Blessing of Wisdom", "spell_holy_sealofwisdom", 2, "Increases the effect of your Blessing of Wisdom spell by 10/20%."),
        n(4, 1, "Divine Favor", "spell_holy_heal", 1, "When activated, gives your next Flash of Light, Holy Light, or Holy Shock spell a 100% critical effect chance.", "3:1"),
        n(4, 2, "Lasting Judgement", "spell_holy_healingaura", 3, "Increases the duration of your Judgement of Light and Judgement of Wisdom by 10/20/30 sec."),
        n(5, 2, "Holy Power", "spell_holy_power", 5, "Increases the critical effect chance of your Holy spells by 1% per rank."),
        n(6, 1, "Holy Shock", "spell_holy_searinglight", 1, "Blasts the target with Holy energy, causing Holy damage to an enemy, or healing an ally.", "4:1"),
      ],
    },
    {
      name: "Protection",
      icon: "spell_holy_devotionaura",
      role: "Tank",
      nodes: [
        n(0, 1, "Improved Devotion Aura", "spell_holy_devotionaura", 5, "Increases the armor bonus of your Devotion Aura by 5% per rank."),
        n(0, 2, "Redoubt", "ability_defend", 5, "Increases your chance to block attacks with your shield by 6% per rank after being the victim of a critical strike."),
        n(1, 0, "Precision", "ability_rogue_ambush", 3, "Increases your chance to hit with melee weapons by 1/2/3%."),
        n(1, 1, "Guardian's Favor", "spell_holy_sealofprotection", 2, "Reduces the cooldown of your Blessing of Protection by 60/120 sec and increases the duration of your Blessing of Freedom by 3/6 sec."),
        n(1, 3, "Toughness", "spell_holy_devotion", 5, "Increases your armor value from items by 2% per rank."),
        n(2, 0, "Blessing of Kings", "spell_magic_magearmor", 1, "Places a Blessing on the friendly target, increasing total stats by 10% for 5 min."),
        n(2, 1, "Improved Righteous Fury", "spell_holy_sealoffury", 3, "Increases the amount of threat generated by your Righteous Fury spell by 16/33/50%."),
        n(2, 2, "Shield Specialization", "inv_shield_06", 3, "Increases the amount of damage absorbed by your shield by 10/20/30%.", "0:2"),
        n(2, 3, "Anticipation", "spell_magic_lesserinvisibilty", 5, "Increases your Defense skill by 2 per rank."),
        n(3, 1, "Improved Hammer of Justice", "spell_holy_sealofmight", 3, "Decreases the cooldown of your Hammer of Justice spell by 5/10/15 sec."),
        n(3, 2, "Improved Concentration Aura", "spell_holy_mindsooth", 3, "Increases the effect of your Concentration Aura by an additional 5/10/15%."),
        n(4, 1, "Blessing of Sanctuary", "spell_nature_lightningshield", 1, "Places a Blessing on the friendly target, reducing damage dealt from all sources by up to 24 for 5 min."),
        n(4, 2, "Reckoning", "spell_holy_blessingofstrength", 5, "Gives you a 20% chance per rank to gain an extra attack after being the victim of a critical strike."),
        n(5, 2, "One-Handed Weapon Specialization", "inv_sword_20", 5, "Increases the damage you deal with one-handed melee weapons by 2% per rank."),
        n(6, 1, "Holy Shield", "spell_holy_blessingofprotection", 1, "Increases chance to block by 30% for 10 sec, and deals Holy damage for each attack blocked while active.", "4:1"),
      ],
    },
    {
      name: "Retribution",
      icon: "spell_holy_auraoflight",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Improved Blessing of Might", "spell_holy_fistofjustice", 5, "Increases the melee attack power bonus of your Blessing of Might by 4% per rank."),
        n(0, 2, "Benediction", "spell_frost_windwalkon", 5, "Reduces the Mana cost of your Judgement and Seal spells by 3% per rank."),
        n(1, 0, "Improved Judgement", "spell_holy_righteousfury", 2, "Decreases the cooldown of your Judgement spell by 1/2 sec."),
        n(1, 1, "Improved Seal of the Crusader", "spell_holy_holysmite", 3, "Increases the melee attack power bonus of your Seal of the Crusader and the Holy damage increase of your Judgement of the Crusader by 5/10/15%."),
        n(1, 2, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1% per rank."),
        n(2, 0, "Vindication", "spell_holy_vindication", 3, "Gives the Paladin's damaging melee attacks a chance to reduce the target's Strength and Agility by 5/10/15% for 10 sec."),
        n(2, 1, "Conviction", "spell_holy_retributionaura", 5, "Increases your chance to get a critical strike with melee weapons by 1% per rank."),
        n(2, 2, "Seal of Command", "ability_warrior_innerrage", 1, "Gives the Paladin a chance to deal additional Holy damage equal to 70% of normal weapon damage."),
        n(2, 3, "Pursuit of Justice", "spell_holy_persuitofjustice", 2, "Increases movement and mounted movement speed by 4/8%."),
        n(3, 0, "Eye for an Eye", "spell_holy_eyeforaneye", 2, "All spell criticals against you cause 15/30% of the damage taken to the caster as well."),
        n(3, 2, "Improved Retribution Aura", "spell_holy_auraoflight", 2, "Increases the damage done by your Retribution Aura by 25/50%."),
        n(4, 0, "Two-Handed Weapon Specialization", "inv_hammer_04", 3, "Increases the damage you deal with two-handed melee weapons by 2/4/6%."),
        n(4, 2, "Sanctity Aura", "spell_holy_mindvision", 1, "Increases Holy damage done by party members within 30 yards by 10%."),
        n(5, 1, "Vengeance", "ability_racial_avatar", 5, "Gives you a 3% bonus per rank to your Physical and Holy damage for 8 sec after dealing a critical strike.", "2:1"),
        n(6, 1, "Repentance", "spell_holy_prayerofhealing", 1, "Puts the enemy target in a state of meditation, incapacitating them for up to 6 sec."),
      ],
    },
  ],

  Hunter: [
    {
      name: "Beast Mastery",
      icon: "ability_hunter_beasttaming",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Improved Aspect of the Hawk", "spell_nature_ravenform", 5, "While Aspect of the Hawk is active, all normal ranged attacks have a 1% chance per rank of increasing ranged attack speed by 30% for 12 sec."),
        n(0, 2, "Endurance Training", "spell_nature_reincarnation", 5, "Increases the Health of your pets by 3% per rank."),
        n(1, 0, "Improved Eyes of the Beast", "ability_eyeoftheowl", 2, "Increases the duration of your Eyes of the Beast by 30/60 sec."),
        n(1, 1, "Improved Aspect of the Monkey", "ability_hunter_aspectofthemonkey", 5, "Increases the Dodge bonus of your Aspect of the Monkey by 1% per rank."),
        n(1, 2, "Thick Hide", "inv_misc_pelt_bear_03", 3, "Increases the Armor rating of your pets by 10/20/30%."),
        n(1, 3, "Improved Revive Pet", "ability_hunter_beastsoothe", 2, "Revive Pet's casting time is reduced by 3/6 sec and mana cost is reduced by 20/40%."),
        n(2, 0, "Pathfinding", "ability_mount_jungletiger", 2, "Increases the speed bonus of your Aspect of the Cheetah and Aspect of the Pack by 3/6%."),
        n(2, 1, "Bestial Swiftness", "ability_druid_dash", 1, "Increases the outdoor movement speed of your pets by 30%."),
        n(2, 2, "Unleashed Fury", "ability_bullrush", 5, "Increases the damage done by your pets by 4% per rank."),
        n(3, 1, "Improved Mend Pet", "ability_hunter_mendpet", 2, "Gives the Mend Pet spell a 15/50% chance of cleansing 1 Curse, Disease, Magic or Poison effect from the pet each tick."),
        n(3, 2, "Ferocity", "inv_misc_monsterclaw_04", 5, "Increases the critical strike chance of your pets by 3% per rank."),
        n(4, 0, "Spirit Bond", "ability_druid_demoralizingroar", 2, "While your pet is active, you and your pet will regenerate 1/2% of total health every 10 sec."),
        n(4, 1, "Intimidation", "ability_devour", 1, "Command your pet to intimidate the target on the next successful melee attack, causing a high amount of threat and stunning the target for 3 sec."),
        n(4, 3, "Bestial Discipline", "spell_nature_abolishmagic", 2, "Increases the Focus regeneration of your pets by 10/20%."),
        n(5, 2, "Frenzy", "inv_misc_monsterclaw_03", 5, "Gives your pet a 20% chance per rank to gain a 30% attack speed increase for 8 sec after dealing a critical strike.", "3:2"),
        n(6, 1, "Bestial Wrath", "ability_druid_ferociousbite", 1, "Send your pet into a rage causing 50% additional damage for 18 sec. While enraged, the pet does not feel pity or remorse or fear.", "4:1"),
      ],
    },
    {
      name: "Marksmanship",
      icon: "ability_marksmanship",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Improved Concussive Shot", "spell_frost_stun", 5, "Gives your Concussive Shot a 4% chance per rank to stun the target for 3 sec."),
        n(0, 2, "Efficiency", "spell_frost_wizardmark", 5, "Reduces the Mana cost of your Shots and Stings by 2% per rank."),
        n(1, 1, "Improved Hunter's Mark", "ability_hunter_snipershot", 5, "Increases the Ranged Attack Power bonus of your Hunter's Mark spell by 3% per rank."),
        n(1, 2, "Lethal Shots", "ability_searingarrow", 5, "Increases your critical strike chance with ranged weapons by 1% per rank."),
        n(2, 0, "Aimed Shot", "inv_spear_07", 1, "An aimed shot that increases ranged damage by 600."),
        n(2, 1, "Improved Arcane Shot", "ability_impalingbolt", 5, "Reduces the cooldown of your Arcane Shot by 0.2 sec per rank."),
        n(2, 3, "Hawk Eye", "ability_townwatch", 3, "Increases the range of your ranged weapons by 2/4/6 yards."),
        n(3, 1, "Improved Serpent Sting", "ability_hunter_quickshot", 5, "Increases the damage done by your Serpent Sting by 2% per rank."),
        n(3, 2, "Mortal Shots", "ability_piercedamage", 5, "Increases your ranged weapon critical strike damage bonus by 6% per rank.", "1:2"),
        n(4, 0, "Scatter Shot", "ability_golemstormbolt", 1, "A short-range shot that deals 50% weapon damage and disorients the target for 4 sec."),
        n(4, 1, "Barrage", "ability_upgrademoonglaive", 3, "Increases the damage done by your Multi-Shot and Volley spells by 5/10/15%."),
        n(4, 2, "Improved Scorpid Sting", "ability_hunter_criticalshot", 3, "Causes your Scorpid Sting to also reduce the target's Stamina."),
        n(5, 2, "Ranged Weapon Specialization", "inv_weapon_rifle_06", 5, "Increases the damage you deal with ranged weapons by 1% per rank."),
        n(6, 1, "Trueshot Aura", "ability_trueshot", 1, "Increases the attack power of party members within 45 yards by 100.", "4:1"),
      ],
    },
    {
      name: "Survival",
      icon: "ability_hunter_swiftstrike",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Monster Slaying", "inv_misc_head_dragon_black", 3, "Increases all damage caused against Beasts, Giants and Dragonkin targets by 1/2/3%."),
        n(0, 1, "Humanoid Slaying", "spell_holy_prayerofhealing", 3, "Increases all damage caused against Humanoid targets by 1/2/3%."),
        n(0, 3, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1% per rank."),
        n(1, 0, "Entrapment", "spell_nature_stranglevines", 5, "Gives your Immolation Trap, Frost Trap, and Explosive Trap a 5% chance per rank to entrap the target, preventing them from moving for 5 sec."),
        n(1, 1, "Savage Strikes", "ability_racial_bloodrage", 2, "Increases the critical strike chance of Raptor Strike and Mongoose Bite by 10/20%."),
        n(1, 2, "Improved Wing Clip", "ability_rogue_trip", 5, "Gives your Wing Clip ability a 4% chance per rank to immobilize the target for 5 sec."),
        n(2, 0, "Clever Traps", "spell_nature_timestop", 2, "Increases the duration of Freezing and Frost trap effects by 15/30% and the damage of Immolation and Explosive trap effects by 15/30%."),
        n(2, 1, "Survivalist", "spell_shadow_twilight", 5, "Increases total health by 2% per rank."),
        n(2, 2, "Deterrence", "ability_whirlwind", 1, "When activated, increases your Dodge and Parry chance by 25% for 10 sec."),
        n(3, 0, "Trap Mastery", "ability_ensnare", 2, "Decreases the chance enemies will resist trap effects by 5/10%."),
        n(3, 1, "Surefooted", "ability_kick", 3, "Increases hit chance by 1/2/3% and increases the chance movement impairing effects will be resisted by 5/10/15%."),
        n(3, 3, "Improved Feign Death", "ability_rogue_feigndeath", 2, "Reduces the chance your Feign Death ability will be resisted by 2/4%."),
        n(4, 1, "Killer Instinct", "spell_holy_blessingofstamina", 3, "Increases your critical strike chance with all attacks by 1/2/3%."),
        n(4, 2, "Counterattack", "ability_warrior_challange", 1, "A strike that becomes active after parrying an opponent's attack, dealing damage and immobilizing the target for 5 sec.", "2:2"),
        n(5, 2, "Lightning Reflexes", "spell_nature_invisibilty", 5, "Increases your Agility by 3% per rank."),
        n(6, 1, "Wyvern Sting", "inv_spear_02", 1, "A stinging shot that puts the target to sleep for 12 sec.", "4:1"),
      ],
    },
  ],

  Rogue: [
    {
      name: "Assassination",
      icon: "ability_rogue_eviscerate",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Improved Eviscerate", "ability_rogue_eviscerate", 3, "Increases the damage done by your Eviscerate ability by 5/10/15%."),
        n(0, 1, "Remorseless Attacks", "ability_fiegndead", 2, "After killing an opponent that yields experience or honor, gives you a 20/40% increased critical strike chance on your next Sinister Strike, Backstab, Ambush, or Ghostly Strike."),
        n(0, 2, "Malice", "ability_racial_bloodrage", 5, "Increases your critical strike chance by 1% per rank."),
        n(1, 0, "Ruthlessness", "ability_druid_disembowel", 3, "Gives your finishing moves a 20/40/60% chance to add a combo point to your target."),
        n(1, 1, "Murder", "spell_shadow_deathscream", 2, "Increases all damage caused against Humanoid, Giant, Beast and Dragonkin targets by 1/2%."),
        n(1, 3, "Improved Slice and Dice", "ability_rogue_slicedice", 3, "Increases the duration of your Slice and Dice ability by 15/30/45%."),
        n(2, 0, "Relentless Strikes", "ability_warrior_decisivestrike", 1, "Your finishing moves have a 20% chance per combo point to restore 25 energy."),
        n(2, 1, "Improved Expose Armor", "ability_warrior_riposte", 2, "Increases the armor reduced by your Expose Armor ability by 25/50%."),
        n(2, 2, "Lethality", "ability_criticalstrike", 5, "Increases the critical strike damage bonus of your Sinister Strike, Gouge, Backstab, Ghostly Strike, and Hemorrhage abilities by 6% per rank.", "0:2"),
        n(3, 1, "Vile Poisons", "ability_rogue_feigndeath", 5, "Increases the damage dealt by your poisons by 4% per rank and gives your poisons an additional 8% chance per rank to resist dispel effects."),
        n(3, 2, "Improved Poisons", "ability_poisons", 5, "Increases the chance to apply poisons to your target by 2% per rank."),
        n(4, 1, "Cold Blood", "spell_ice_lament", 1, "When activated, increases the critical strike chance of your next Sinister Strike, Backstab, Ambush, or Eviscerate by 100%."),
        n(4, 2, "Improved Kidney Shot", "ability_rogue_kidneyshot", 3, "While affected by your Kidney Shot ability, the target receives an additional 3/6/9% damage from all sources."),
        n(5, 1, "Seal Fate", "spell_shadow_chilltouch", 5, "Your critical strikes from abilities that add combo points have a 20% chance per rank to add an additional combo point.", "4:1"),
        n(6, 1, "Vigor", "spell_nature_earthbindtotem", 1, "Increases your maximum Energy by 10."),
      ],
    },
    {
      name: "Combat",
      icon: "ability_backstab",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Improved Gouge", "ability_gouge", 3, "Increases the effect duration of your Gouge ability by 0.5/1/1.5 sec."),
        n(0, 1, "Improved Sinister Strike", "spell_shadow_ritualofsacrifice", 2, "Reduces the Energy cost of your Sinister Strike ability by 3/5."),
        n(0, 2, "Lightning Reflexes", "spell_nature_invisibilty", 5, "Increases your Dodge chance by 1% per rank."),
        n(1, 0, "Improved Backstab", "ability_backstab", 3, "Increases the critical strike chance of your Backstab ability by 10/20/30%."),
        n(1, 1, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1% per rank."),
        n(1, 2, "Precision", "ability_marksmanship", 5, "Increases your chance to hit with melee weapons by 1% per rank."),
        n(2, 0, "Endurance", "spell_shadow_shadowward", 2, "Reduces the cooldown of your Sprint and Evasion abilities by 45/90 sec."),
        n(2, 1, "Riposte", "ability_warrior_challange", 1, "A strike that becomes active after parrying an opponent's attack, dealing 150% weapon damage and disarming the target for 6 sec.", "1:1"),
        n(2, 3, "Improved Sprint", "ability_rogue_sprint", 2, "Gives a 50/100% chance to remove all movement impairing effects when you activate your Sprint ability."),
        n(3, 0, "Improved Kick", "ability_kick", 2, "Gives your Kick ability a 50/100% chance to silence the target for 2 sec."),
        n(3, 1, "Dagger Specialization", "inv_weapon_shortblade_05", 5, "Increases your chance to get a critical strike with Daggers by 1% per rank."),
        n(3, 2, "Dual Wield Specialization", "ability_dualwield", 5, "Increases the damage done by your offhand weapon by 10% per rank.", "1:2"),
        n(4, 0, "Mace Specialization", "inv_mace_01", 5, "Increases your skill with Maces by 1 per rank and gives you a chance to stun your target for 3 sec with a Mace."),
        n(4, 1, "Blade Flurry", "ability_warrior_punishingblow", 1, "Increases your attack speed by 20%. In addition, attacks strike an additional nearby opponent. Lasts 15 sec."),
        n(4, 2, "Sword Specialization", "inv_sword_27", 5, "Gives you a 1% chance per rank to get an extra attack on the same target after dealing damage with your Sword."),
        n(4, 3, "Fist Weapon Specialization", "inv_gauntlets_04", 5, "Increases your chance to get a critical strike with Fist Weapons by 1% per rank."),
        n(5, 1, "Weapon Expertise", "spell_holy_blessingofstrength", 2, "Increases your skill with Sword, Fist and Dagger weapons by 3/5.", "4:1"),
        n(5, 2, "Aggression", "ability_racial_avatar", 3, "Increases the damage of your Sinister Strike and Eviscerate abilities by 2/4/6%."),
        n(6, 1, "Adrenaline Rush", "spell_shadow_shadowworddominate", 1, "Increases your Energy regeneration rate by 100% for 15 sec."),
      ],
    },
    {
      name: "Subtlety",
      icon: "ability_stealth",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Master of Deception", "spell_shadow_charm", 5, "Reduces the chance enemies have to detect you while in Stealth mode."),
        n(0, 2, "Opportunity", "ability_warrior_warcry", 5, "Increases the damage dealt when striking from behind with your Backstab, Garrote, or Ambush abilities by 4% per rank."),
        n(1, 0, "Sleight of Hand", "ability_rogue_feint", 2, "Reduces the chance you are critically hit by melee and ranged attacks by 1/2% and increases the threat reduction of your Feint ability by 10/20%."),
        n(1, 1, "Elusiveness", "spell_magic_lesserinvisibilty", 2, "Reduces the cooldown of your Vanish and Blind abilities by 45/90 sec."),
        n(1, 2, "Camouflage", "ability_stealth", 5, "Increases your speed while stealthed by 3% per rank and reduces the cooldown of your Stealth ability by 1 sec per rank."),
        n(2, 0, "Initiative", "spell_shadow_fumble", 3, "Gives you a 25/50/75% chance to add an additional combo point to your target when using your Ambush, Garrote, or Cheap Shot ability."),
        n(2, 1, "Ghostly Strike", "spell_shadow_curse", 1, "A strike that deals 125% weapon damage and increases your chance to dodge by 15% for 7 sec."),
        n(2, 2, "Improved Ambush", "ability_rogue_ambush", 3, "Increases the critical strike chance of your Ambush ability by 15/30/45%."),
        n(3, 0, "Setup", "spell_nature_mirrorimage", 3, "Gives you a 15/30/45% chance to add a combo point to your target after dodging their attack or fully resisting one of their spells."),
        n(3, 1, "Improved Sap", "ability_sap", 3, "Gives you a 30/60/90% chance to return to stealth mode after using your Sap ability."),
        n(3, 2, "Serrated Blades", "inv_sword_17", 3, "Causes your attacks to ignore 100/200/300 of your target's Armor and increases the damage dealt by your Rupture ability by 10/20/30%."),
        n(4, 0, "Heightened Senses", "ability_ambush", 2, "Increases your Stealth detection and reduces the chance you are hit by spells and ranged attacks by 2/4%."),
        n(4, 1, "Preparation", "spell_shadow_antishadow", 1, "When activated, this ability immediately finishes the cooldown on your other Rogue abilities."),
        n(4, 2, "Dirty Deeds", "spell_shadow_summonsuccubus", 2, "Reduces the Energy cost of your Cheap Shot and Garrote abilities by 10/20."),
        n(4, 3, "Hemorrhage", "spell_shadow_lifedrain", 1, "An instant strike that damages the opponent and causes the target to hemorrhage, increasing any Physical damage dealt to the target by up to 7.", "3:2"),
        n(5, 2, "Deadliness", "inv_weapon_crossbow_11", 5, "Increases your Attack Power by 2% per rank."),
        n(6, 1, "Premeditation", "spell_shadow_possession", 1, "When used, adds 2 combo points to your target. You must add to or use those combo points within 10 sec.", "4:1"),
      ],
    },
  ],

  Priest: [
    {
      name: "Discipline",
      icon: "spell_holy_wordfortitude",
      role: "Healer",
      nodes: [
        n(0, 1, "Unbreakable Will", "spell_magic_magearmor", 5, "Increases your chance to resist Stun, Fear, and Silence effects by 3% per rank."),
        n(0, 2, "Wand Specialization", "inv_wand_01", 5, "Increases your damage with Wands by 5% per rank."),
        n(1, 0, "Silent Resolve", "spell_nature_manaregentotem", 5, "Reduces the threat generated by your spells by 4% per rank."),
        n(1, 1, "Improved Power Word: Fortitude", "spell_holy_wordfortitude", 2, "Increases the effect of your Power Word: Fortitude and Prayer of Fortitude spells by 15/30%."),
        n(1, 2, "Improved Power Word: Shield", "spell_holy_powerwordshield", 3, "Increases the damage absorbed by your Power Word: Shield by 5/10/15%."),
        n(1, 3, "Martyrdom", "spell_nature_tranquility", 2, "Gives you a 50/100% chance to gain the Focused Casting effect that lasts for 6 sec after being the victim of a melee or ranged critical strike."),
        n(2, 1, "Inner Focus", "spell_frost_windwalkon", 1, "When activated, reduces the Mana cost of your next spell by 100% and increases its critical effect chance by 25% if it is capable of a critical effect."),
        n(2, 2, "Meditation", "spell_nature_sleep", 3, "Allows 5/10/15% of your Mana regeneration to continue while casting."),
        n(3, 0, "Improved Inner Fire", "spell_holy_innerfire", 3, "Increases the Armor bonus of your Inner Fire spell by 10/20/30%."),
        n(3, 1, "Mental Agility", "ability_hibernation", 5, "Reduces the mana cost of your instant cast spells by 2% per rank."),
        n(3, 3, "Improved Mana Burn", "spell_shadow_manaburn", 2, "Reduces the casting time of your Mana Burn spell by 0.25/0.5 secs."),
        n(4, 1, "Mental Strength", "spell_nature_enchantarmor", 5, "Increases your maximum Mana by 2% per rank."),
        n(4, 2, "Divine Spirit", "spell_holy_divinespirit", 1, "Holy power infuses the target, increasing their Spirit by 40 for 30 min.", "2:2"),
        n(5, 2, "Force of Will", "spell_nature_slowingtotem", 5, "Increases your spell damage by 1% per rank and the critical strike chance of your offensive spells by 1% per rank."),
        n(6, 1, "Power Infusion", "spell_holy_powerinfusion", 1, "Infuses the target with power, increasing their spell damage and healing by 20%. Lasts 15 sec.", "4:1"),
      ],
    },
    {
      name: "Holy",
      icon: "spell_holy_holybolt",
      role: "Healer",
      nodes: [
        n(0, 0, "Healing Focus", "spell_holy_healingfocus", 2, "Gives you a 35/70% chance to avoid interruption caused by damage while casting any healing spell."),
        n(0, 1, "Improved Renew", "spell_holy_renew", 3, "Increases the amount healed by your Renew spell by 5/10/15%."),
        n(0, 2, "Holy Specialization", "spell_holy_sealofsalvation", 5, "Increases the critical effect chance of your Holy spells by 1% per rank."),
        n(1, 1, "Spell Warding", "spell_holy_spellwarding", 5, "Reduces all spell damage taken by 2% per rank."),
        n(1, 2, "Divine Fury", "spell_holy_sealofwrath", 5, "Reduces the casting time of your Smite, Holy Fire, Heal and Greater Heal spells by 0.1 sec per rank."),
        n(2, 0, "Holy Nova", "spell_holy_holynova", 1, "Causes an explosion of holy light around the caster, causing Holy damage to all enemy targets within 10 yards and healing all party members within 10 yards."),
        n(2, 1, "Blessed Recovery", "spell_holy_blessedrecovery", 3, "After being struck by a melee or ranged critical hit, heal 8/16/25% of the damage taken over 6 sec."),
        n(2, 3, "Inspiration", "spell_holy_layonhands", 3, "Increases your target's armor by 8/16/25% for 15 sec after getting a critical effect from your Flash Heal, Heal, Greater Heal, or Prayer of Healing spell."),
        n(3, 0, "Holy Reach", "spell_holy_purify", 2, "Increases the range of your Smite and Holy Fire spells and the radius of your Prayer of Healing and Holy Nova spells by 10/20%."),
        n(3, 1, "Improved Healing", "spell_holy_heal02", 3, "Reduces the Mana cost of your Lesser Heal, Heal, and Greater Heal spells by 5/10/15%."),
        n(3, 2, "Searing Light", "spell_holy_searinglightpriest", 2, "Increases the damage of your Smite and Holy Fire spells by 5/10%.", "1:2"),
        n(4, 0, "Improved Prayer of Healing", "spell_holy_prayerofhealing02", 2, "Reduces the Mana cost of your Prayer of Healing spell by 10/20%."),
        n(4, 1, "Spirit of Redemption", "inv_enchant_essenceeternallarge", 1, "Upon death, the priest becomes the Spirit of Redemption for 15 sec, able to cast any healing spell free of cost."),
        n(4, 2, "Spiritual Guidance", "spell_holy_spiritualguidence", 5, "Increases spell damage and healing by up to 5% per rank of your total Spirit."),
        n(5, 2, "Spiritual Healing", "spell_nature_moonglow", 5, "Increases the amount healed by your healing spells by 2% per rank."),
        n(6, 1, "Lightwell", "spell_holy_summonlightwell", 1, "Creates a holy Lightwell near the priest that friendly players can click to restore health over 10 sec.", "4:1"),
      ],
    },
    {
      name: "Shadow",
      icon: "spell_shadow_shadowwordpain",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Spirit Tap", "spell_shadow_requiem", 5, "Gives you a 20% chance per rank to gain a 100% bonus to your Spirit after killing a target that yields experience. Lasts 15 sec."),
        n(0, 2, "Blackout", "spell_shadow_gathershadows", 5, "Gives your Shadow damage spells a 2% chance per rank to stun the target for 3 sec."),
        n(1, 0, "Shadow Affinity", "spell_shadow_shadowward", 3, "Reduces the threat generated by your Shadow spells by 8/16/25%."),
        n(1, 1, "Improved Shadow Word: Pain", "spell_shadow_shadowwordpain", 2, "Increases the duration of your Shadow Word: Pain spell by 3/6 sec."),
        n(1, 2, "Shadow Focus", "spell_shadow_burningspirit", 5, "Reduces your target's chance to resist your Shadow spells by 2% per rank."),
        n(2, 0, "Improved Psychic Scream", "spell_shadow_psychicscream", 2, "Reduces the cooldown of your Psychic Scream spell by 2/4 sec."),
        n(2, 1, "Improved Mind Blast", "spell_shadow_unholyfrenzy", 5, "Reduces the cooldown of your Mind Blast spell by 0.5 sec per rank."),
        n(2, 2, "Mind Flay", "spell_shadow_siphonmana", 1, "Assault the target's mind with Shadow energy, causing Shadow damage over 3 sec and slowing their movement speed by 50%."),
        n(3, 1, "Improved Fade", "spell_magic_lesserinvisibilty", 2, "Decreases the cooldown of your Fade ability by 3/6 sec."),
        n(3, 2, "Shadow Reach", "spell_shadow_chilltouch", 3, "Increases the range of your Shadow damage spells by 6/13/20%."),
        n(3, 3, "Shadow Weaving", "spell_shadow_blackplague", 5, "Your Shadow damage spells have a 20% chance per rank to cause your target to be vulnerable to Shadow damage, increasing Shadow damage dealt by 3% per stack up to 5 stacks."),
        n(4, 0, "Silence", "spell_shadow_impphaseshift", 1, "Silences the target, preventing them from casting spells for 5 sec.", "2:0"),
        n(4, 1, "Vampiric Embrace", "spell_shadow_unsummonbuilding", 1, "Afflicts your target with Shadow energy that causes all party members to be healed for 20% of any Shadow spell damage you deal for 1 min."),
        n(4, 2, "Improved Vampiric Embrace", "spell_shadow_improvedvampiricembrace", 2, "Increases the percentage healed by Vampiric Embrace by an additional 5/10%.", "4:1"),
        n(5, 2, "Darkness", "spell_shadow_twilight", 5, "Increases your Shadow spell damage by 2% per rank."),
        n(6, 1, "Shadowform", "spell_shadow_shadowform", 1, "Assume a Shadowform, increasing your Shadow damage by 15% and reducing Physical damage done to you by 15%.", "4:1"),
      ],
    },
  ],

  Shaman: [
    {
      name: "Elemental",
      icon: "spell_nature_lightning",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Convection", "spell_nature_wispsplode", 5, "Reduces the mana cost of your Shock, Lightning Bolt and Chain Lightning spells by 2% per rank."),
        n(0, 2, "Concussion", "spell_fire_fireball", 5, "Increases the damage done by your Lightning Bolt, Chain Lightning and Shock spells by 1% per rank."),
        n(1, 0, "Earth's Grasp", "spell_nature_stoneclawtotem", 2, "Increases the health of your Stoneclaw Totem by 25/50% and the radius of your Earthbind Totem by 10/20%."),
        n(1, 1, "Elemental Warding", "spell_nature_spiritarmor", 3, "Reduces damage taken from Fire, Frost and Nature effects by 4/7/10%."),
        n(1, 2, "Call of Flame", "spell_fire_immolation", 3, "Increases the damage done by your Fire Totems by 5/10/15%."),
        n(2, 0, "Elemental Focus", "spell_shadow_manaburn", 1, "Gives you a 10% chance to enter a Clearcasting state after casting any Fire, Frost, or Nature damage spell, reducing the mana cost of your next damage spell by 100%."),
        n(2, 1, "Reverberation", "spell_frost_frostward", 5, "Reduces the cooldown of your Shock spells by 0.2 sec per rank."),
        n(2, 2, "Call of Thunder", "spell_nature_callstorm", 5, "Increases the critical strike chance of your Lightning Bolt and Chain Lightning spells by 1% and an additional 1.2% per rank."),
        n(3, 0, "Improved Fire Totems", "spell_fire_sealoffire", 2, "Reduces the delay before your Fire Nova Totem activates by 1/2 sec and decreases the threat generated by your Magma Totem by 25/50%."),
        n(3, 1, "Eye of the Storm", "spell_nature_eyeofthestorm", 3, "Gives you a 33/66/100% chance to gain the Focused Casting effect for 6 sec after being the victim of a melee or ranged critical strike."),
        n(3, 3, "Elemental Devastation", "spell_fire_elementaldevastation", 3, "Your offensive spell crits will increase your chance to get a critical strike with melee attacks by 3/6/9% for 10 sec."),
        n(4, 0, "Storm Reach", "spell_nature_stormreach", 2, "Increases the range of your Lightning Bolt and Chain Lightning spells by 3/6 yards."),
        n(4, 1, "Elemental Fury", "spell_fire_volcano", 1, "Increases the critical strike damage bonus of your Searing, Magma, and Fire Nova Totems and your Fire, Frost, and Nature spells by 100%."),
        n(5, 2, "Lightning Mastery", "spell_lightning_lightningbolt01", 5, "Reduces the cast time of your Lightning Bolt and Chain Lightning spells by 0.2 sec per rank.", "2:2"),
        n(6, 1, "Elemental Mastery", "spell_nature_wispheal", 1, "When activated, this spell gives your next Fire, Frost, or Nature damage spell a 100% critical strike chance and reduces the mana cost by 100%.", "4:1"),
      ],
    },
    {
      name: "Enhancement",
      icon: "spell_nature_lightningshield",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Ancestral Knowledge", "spell_shadow_grimward", 5, "Increases your maximum Mana by 1% per rank."),
        n(0, 2, "Shield Specialization", "inv_shield_06", 5, "Increases your chance to block attacks with a shield by 1% per rank and increases the amount blocked by 5% per rank."),
        n(1, 0, "Guardian Totems", "spell_nature_stoneskintotem", 2, "Increases the amount of damage reduced by your Stoneskin Totem and Windwall Totem by 10/20% and reduces the cooldown of your Grounding Totem by 1/2 sec."),
        n(1, 1, "Thundering Strikes", "ability_thunderbolt", 5, "Improves your chance to get a critical strike with your weapon attacks by 1% per rank."),
        n(1, 2, "Improved Ghost Wolf", "spell_nature_spiritwolf", 2, "Reduces the cast time of your Ghost Wolf spell by 1/2 sec."),
        n(1, 3, "Improved Lightning Shield", "spell_nature_lightningshield", 3, "Increases the damage done by your Lightning Shield orbs by 5/10/15%."),
        n(2, 0, "Enhancing Totems", "spell_nature_earthbindtotem", 2, "Increases the effect of your Strength of Earth and Grace of Air Totems by 8/15%."),
        n(2, 2, "Two-Handed Axes and Maces", "inv_axe_10", 1, "Allows you to use Two-Handed Axes and Two-Handed Maces."),
        n(2, 3, "Anticipation", "spell_nature_mirrorimage", 5, "Increases your chance to dodge by an additional 1% per rank."),
        n(3, 1, "Flurry", "ability_ghoulfrenzy", 5, "Increases your attack speed by 10/15/20/25/30% for your next 3 swings after dealing a critical strike.", "1:1"),
        n(3, 2, "Toughness", "spell_holy_devotion", 5, "Increases your armor value from items by 2% per rank."),
        n(4, 0, "Improved Weapon Totems", "spell_fire_enchantweapon", 2, "Increases the melee attack power bonus of your Windfury Totem by 15/30% and increases the damage caused by your Flametongue Totem by 6/12%."),
        n(4, 1, "Elemental Weapons", "spell_fire_flametounge", 3, "Increases the melee attack power bonus of your Rockbiter Weapon by 7/14/20%, your Windfury Weapon effect by 13/27/40% and increases the damage caused by your Flametongue Weapon and Frostbrand Weapon by 5/10/15%."),
        n(4, 2, "Parry", "ability_parry", 1, "Gives a chance to parry enemy melee attacks."),
        n(5, 2, "Weapon Mastery", "ability_hunter_swiftstrike", 5, "Increases the damage you deal with all weapons by 2% per rank."),
        n(6, 1, "Stormstrike", "spell_holy_sealofmight", 1, "Gives you an extra attack. In addition, the next 2 sources of Nature damage dealt to the target are increased by 20%. Lasts 12 sec.", "4:1"),
      ],
    },
    {
      name: "Restoration",
      icon: "spell_nature_magicimmunity",
      role: "Healer",
      nodes: [
        n(0, 1, "Improved Healing Wave", "spell_nature_magicimmunity", 5, "Reduces the casting time of your Healing Wave spell by 0.1 sec per rank."),
        n(0, 2, "Tidal Focus", "spell_frost_manarecharge", 5, "Reduces the Mana cost of your healing spells by 1% per rank."),
        n(1, 0, "Improved Reincarnation", "spell_nature_reincarnation", 2, "Reduces the cooldown of your Reincarnation spell by 10/20 min and increases the amount of health and mana you reincarnate with by an additional 10/20%."),
        n(1, 1, "Ancestral Healing", "spell_nature_undyingstrength", 3, "Increases your target's armor value by 8/16/25% for 15 sec after getting a critical effect from one of your healing spells."),
        n(1, 2, "Totemic Focus", "spell_nature_moonglow", 5, "Reduces the Mana cost of your totems by 5% per rank."),
        n(2, 0, "Nature's Guidance", "spell_frost_stun", 3, "Increases your chance to hit with melee attacks and spells by 1/2/3%."),
        n(2, 1, "Healing Focus", "spell_nature_healingwavelesser", 5, "Gives you a 14% chance per rank to avoid interruption caused by damage while casting any healing spell."),
        n(2, 2, "Totemic Mastery", "spell_nature_nullward", 1, "The radius of your totems that affect friendly targets is increased to 30 yd."),
        n(2, 3, "Healing Grace", "spell_nature_healingtouch", 3, "Reduces the threat generated by your healing spells by 5/10/15%."),
        n(3, 1, "Restorative Totems", "spell_nature_manaregentotem", 5, "Increases the effect of your Mana Spring and Healing Stream Totems by 5% per rank."),
        n(3, 2, "Tidal Mastery", "spell_nature_tranquility", 5, "Increases the critical effect chance of your healing and lightning spells by 1% per rank."),
        n(4, 0, "Healing Way", "spell_nature_healingway", 3, "Your Healing Wave spells have a 33/66/100% chance to increase the effect of subsequent Healing Wave spells on that target by 6% for 15 sec (stacks up to 3 times)."),
        n(4, 2, "Nature's Swiftness", "spell_nature_ravenform", 1, "When activated, your next Nature spell with a casting time of less than 10 sec becomes an instant cast spell."),
        n(5, 2, "Purification", "spell_frost_wizardmark", 5, "Increases the effectiveness of your healing spells by 2% per rank."),
        n(6, 1, "Mana Tide Totem", "spell_frost_summonwaterelemental", 1, "Summons a Mana Tide Totem with 5 health at the feet of the caster for 12 sec that restores 290 mana every 3 seconds to group members within 20 yards.", "3:1"),
      ],
    },
  ],

  Mage: [
    {
      name: "Arcane",
      icon: "spell_holy_magicalsentry",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Arcane Subtlety", "spell_holy_dispelmagic", 2, "Reduces your target's resistance to all your spells by 5/10 and reduces the threat caused by your Arcane spells by 20/40%."),
        n(0, 1, "Arcane Focus", "spell_holy_devotion", 5, "Reduces the chance that the opponent can resist your Arcane spells by 2% per rank."),
        n(0, 2, "Improved Arcane Missiles", "spell_nature_starfall", 5, "Gives you a 20% chance per rank to avoid interruption caused by damage while channeling Arcane Missiles."),
        n(1, 0, "Wand Specialization", "inv_wand_01", 2, "Increases your damage with Wands by 13/25%."),
        n(1, 1, "Magic Absorption", "spell_nature_astralrecalgroup", 5, "Increases all resistances by 2 per rank and causes all spells you fully resist to restore 1% per rank of your total mana."),
        n(1, 2, "Arcane Concentration", "spell_shadow_manaburn", 5, "Gives you a 2% chance per rank of entering a Clearcasting state after any damage spell hits a target, reducing the mana cost of your next damage spell by 100%."),
        n(2, 0, "Magic Attunement", "spell_nature_abolishmagic", 2, "Increases the effect of your Amplify Magic and Dampen Magic spells by 25/50%."),
        n(2, 1, "Improved Arcane Explosion", "spell_nature_wispsplode", 3, "Increases the critical strike chance of your Arcane Explosion spell by an additional 2/4/6%."),
        n(2, 2, "Arcane Resilience", "spell_arcane_arcaneresilience", 1, "Increases your armor by an amount equal to 50% of your Intellect."),
        n(3, 0, "Improved Mana Shield", "spell_shadow_detectlesserinvisibility", 2, "Decreases the mana lost per point of damage taken when Mana Shield is active by 10/20%."),
        n(3, 1, "Improved Counterspell", "spell_frost_iceshock", 2, "Gives your Counterspell a 50/100% chance to silence the target for 4 sec."),
        n(3, 3, "Arcane Meditation", "spell_shadow_siphonmana", 3, "Allows 5/10/15% of your Mana regeneration to continue while casting."),
        n(4, 1, "Presence of Mind", "spell_nature_enchantarmor", 1, "When activated, your next Mage spell with a casting time less than 10 sec becomes an instant cast spell."),
        n(4, 2, "Arcane Mind", "spell_shadow_charm", 5, "Increases your maximum Mana by 2% per rank.", "2:2"),
        n(5, 1, "Arcane Instability", "spell_shadow_teleport", 3, "Increases your spell damage and critical strike chance by 1/2/3%.", "4:1"),
        n(6, 1, "Arcane Power", "spell_nature_lightning", 1, "When activated, your spells deal 30% more damage while costing 30% more mana to cast. Lasts 15 sec.", "5:1"),
      ],
    },
    {
      name: "Fire",
      icon: "spell_fire_firebolt02",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Improved Fireball", "spell_fire_flamebolt", 5, "Reduces the casting time of your Fireball spell by 0.1 sec per rank."),
        n(0, 2, "Impact", "spell_fire_meteorstorm", 5, "Gives your Fire spells a 2% chance per rank to stun the target for 2 sec."),
        n(1, 0, "Ignite", "spell_fire_incinerate", 5, "Your critical strikes from Fire damage spells cause the target to burn for an additional 8% per rank of your spell's damage over 4 sec."),
        n(1, 1, "Flame Throwing", "spell_fire_flare", 2, "Increases the range of your Fire spells by 3/6 yards."),
        n(1, 2, "Improved Fire Blast", "spell_fire_fireball", 3, "Reduces the cooldown of your Fire Blast spell by 0.5/1/1.5 sec."),
        n(2, 0, "Incinerate", "spell_fire_flameshock", 2, "Increases the critical strike chance of your Fire Blast and Scorch spells by 2/4%."),
        n(2, 1, "Improved Flamestrike", "spell_fire_selfdestruct", 3, "Increases the critical strike chance of your Flamestrike spell by 5/10/15%."),
        n(2, 2, "Pyroblast", "spell_fire_fireball02", 1, "Hurls an immense fiery boulder that causes heavy Fire damage and additional Fire damage over 12 sec."),
        n(2, 3, "Burning Soul", "spell_fire_fire", 2, "Gives your Fire spells a 35/70% chance to not lose casting time when you take damage and reduces the threat caused by your Fire spells by 15/30%."),
        n(3, 0, "Improved Scorch", "spell_fire_soulburn", 3, "Your Scorch spells have a 33/66/100% chance to cause your target to be vulnerable to Fire damage, increasing Fire damage dealt by 3% per stack up to 5 stacks."),
        n(3, 1, "Improved Fire Ward", "spell_fire_firearmor", 2, "Causes your Fire Ward to have a 10/20% chance to reflect Fire spells while active."),
        n(3, 3, "Master of Elements", "spell_fire_masterofelements", 3, "Your Fire and Frost spell criticals will refund 10/20/30% of their base mana cost."),
        n(4, 1, "Critical Mass", "spell_nature_wispheal", 3, "Increases the critical strike chance of your Fire spells by 2/4/6%."),
        n(4, 2, "Blast Wave", "spell_holy_excorcism_02", 1, "A wave of flame radiates outward from the caster, damaging all enemies caught within the blast and dazing them for 6 sec.", "2:2"),
        n(5, 2, "Fire Power", "spell_fire_immolation", 5, "Increases the damage done by your Fire spells by 2% per rank."),
        n(6, 1, "Combustion", "spell_fire_sealoffire", 1, "When activated, each of your Fire damage spell hits increases your critical strike chance with Fire damage spells by 10% until you have caused 3 critical strikes.", "4:1"),
      ],
    },
    {
      name: "Frost",
      icon: "spell_frost_frostbolt02",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Frost Warding", "spell_frost_frostward", 2, "Increases the armor and resistances given by your Frost Armor and Ice Armor spells by 15/30% and gives your Frost Ward a 10/20% chance to reflect Frost spells."),
        n(0, 1, "Improved Frostbolt", "spell_frost_frostbolt02", 5, "Reduces the casting time of your Frostbolt spell by 0.1 sec per rank."),
        n(0, 2, "Elemental Precision", "spell_ice_magicdamage", 3, "Reduces the mana cost and chance targets resist your Frost and Fire spells by 2/4/6%."),
        n(1, 0, "Ice Shards", "spell_frost_iceshard", 5, "Increases the critical strike damage bonus of your Frost spells by 20% per rank."),
        n(1, 1, "Frostbite", "spell_frost_frostarmor", 3, "Gives your Chill effects a 5/10/15% chance to freeze the target for 5 sec."),
        n(1, 2, "Improved Frost Nova", "spell_frost_freezingbreath", 2, "Reduces the cooldown of your Frost Nova spell by 2/4 sec."),
        n(1, 3, "Permafrost", "spell_frost_wisp", 3, "Increases the duration of your Chill effects by 1/2/3 secs and reduces the target's speed by an additional 4/7/10%."),
        n(2, 0, "Piercing Ice", "spell_frost_frostbolt", 3, "Increases the damage done by your Frost spells by 2/4/6%."),
        n(2, 1, "Cold Snap", "spell_frost_wizardmark", 1, "When activated, this spell finishes the cooldown on all of your Frost spells."),
        n(2, 3, "Improved Blizzard", "spell_frost_icestorm", 3, "Adds a chill effect to your Blizzard spell, slowing movement speed by 30/50/65%."),
        n(3, 0, "Arctic Reach", "spell_shadow_darkritual", 2, "Increases the range of your Frostbolt and Blizzard spells and the radius of your Frost Nova and Cone of Cold spells by 10/20%."),
        n(3, 1, "Frost Channeling", "spell_frost_stun", 3, "Reduces the mana cost of your Frost spells by 5/10/15% and reduces the threat caused by your Frost spells by 4/7/10%."),
        n(3, 2, "Shatter", "spell_frost_frostshock", 5, "Increases the critical strike chance of all your spells against frozen targets by 10% per rank.", "1:2"),
        n(4, 1, "Ice Block", "spell_frost_frost", 1, "You become encased in a block of ice, protecting you from all physical attacks and spells for 10 sec."),
        n(4, 2, "Improved Cone of Cold", "spell_frost_glacier", 3, "Increases the damage dealt by your Cone of Cold spell by 15/25/35%."),
        n(5, 2, "Winter's Chill", "spell_frost_chillingblast", 5, "Gives your Frost damage spells a 20% chance per rank to apply the Winter's Chill effect, increasing the chance a Frost spell will critically hit the target by 2% per stack up to 5 stacks."),
        n(6, 1, "Ice Barrier", "spell_ice_lament", 1, "Instantly shields you, absorbing damage for 1 min. While the shield holds, spells will not be interrupted.", "4:1"),
      ],
    },
  ],

  Warlock: [
    {
      name: "Affliction",
      icon: "spell_shadow_deathcoil",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Suppression", "spell_shadow_unsummonbuilding", 5, "Reduces the chance for enemies to resist your Affliction spells by 2% per rank."),
        n(0, 2, "Improved Corruption", "spell_shadow_abominationexplosion", 5, "Reduces the casting time of your Corruption spell by 0.4 sec per rank."),
        n(1, 0, "Improved Curse of Weakness", "spell_shadow_curseofmannoroth", 3, "Increases the effect of your Curse of Weakness by 6/13/20%."),
        n(1, 1, "Improved Drain Soul", "spell_shadow_haunting", 2, "Gives you a 50/100% chance to get a 100% increase to your Mana regeneration for 10 sec if the target is killed by you while you drain its soul."),
        n(1, 2, "Improved Life Tap", "spell_shadow_burningspirit", 2, "Increases the amount of Mana awarded by your Life Tap spell by 10/20%."),
        n(1, 3, "Improved Drain Life", "spell_shadow_lifedrain02", 5, "Increases the Health drained by your Drain Life spell by 2% per rank."),
        n(2, 0, "Improved Curse of Agony", "spell_shadow_curseofsargeras", 3, "Increases the damage done by your Curse of Agony by 2/4/6%."),
        n(2, 1, "Fel Concentration", "spell_shadow_fingerofdeath", 5, "Gives you a 14% chance per rank to avoid interruption caused by damage while channeling the Drain Life, Drain Mana, or Drain Soul spell."),
        n(2, 2, "Amplify Curse", "spell_shadow_contagion", 1, "Increases the effect of your next Curse of Weakness or Curse of Agony by 50%, or your next Curse of Exhaustion by 20%."),
        n(3, 0, "Grim Reach", "spell_shadow_callofbone", 2, "Increases the range of your Affliction spells by 10/20%."),
        n(3, 1, "Nightfall", "spell_shadow_twilight", 2, "Gives your Corruption and Drain Life spells a 2/4% chance to cause you to enter a Shadow Trance state, making your next Shadow Bolt instant cast."),
        n(3, 3, "Improved Drain Mana", "spell_shadow_siphonmana", 2, "Causes 15/30% of the Mana drained by your Drain Mana spell to damage the opponent."),
        n(4, 1, "Siphon Life", "spell_shadow_requiem", 1, "Transfers health from the target to the caster every 3 sec for 30 sec."),
        n(4, 2, "Curse of Exhaustion", "spell_shadow_grimward", 1, "Reduces the target's movement speed by 10% for 12 sec.", "2:2"),
        n(4, 3, "Improved Curse of Exhaustion", "spell_shadow_grimward", 4, "Increases the speed reduction of your Curse of Exhaustion by 5% per rank.", "4:2"),
        n(5, 1, "Shadow Mastery", "spell_shadow_shadekey", 5, "Increases the damage dealt or life drained by your Shadow spells by 2% per rank.", "4:1"),
        n(6, 1, "Dark Pact", "spell_shadow_darkritual", 1, "Drains 150 of your pet's Mana, returning 100% to you."),
      ],
    },
    {
      name: "Demonology",
      icon: "spell_shadow_metamorphosis",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Improved Healthstone", "inv_stone_04", 2, "Increases the amount of Health restored by your Healthstone by 10/20%."),
        n(0, 1, "Improved Imp", "spell_shadow_summonimp", 3, "Increases the effect of your Imp's Firebolt, Fire Shield, and Blood Pact spells by 10/20/30%."),
        n(0, 2, "Demonic Embrace", "spell_shadow_metamorphosis", 5, "Increases your total Stamina by 3% per rank but reduces your total Spirit by 1% per rank."),
        n(1, 0, "Improved Health Funnel", "spell_shadow_lifedrain", 2, "Increases the amount of Health transferred by your Health Funnel spell by 10/20%."),
        n(1, 1, "Improved Voidwalker", "spell_shadow_summonvoidwalker", 3, "Increases the effectiveness of your Voidwalker's Torment, Consume Shadows, Sacrifice and Suffering spells by 10/20/30%."),
        n(1, 2, "Fel Intellect", "spell_holy_magicalsentry", 5, "Increases the maximum Mana of your Imp, Voidwalker, Succubus, and Felhunter by 3% per rank."),
        n(2, 0, "Improved Succubus", "spell_shadow_summonsuccubus", 3, "Increases the effect of your Succubus' Lash of Pain and Soothing Kiss spells by 10/20/30%."),
        n(2, 1, "Fel Domination", "spell_nature_removecurse", 1, "Your next Imp, Voidwalker, Succubus, or Felhunter Summon spell has its casting time reduced by 5.5 sec and its Mana cost reduced by 50%."),
        n(2, 2, "Fel Stamina", "spell_shadow_antishadow", 5, "Increases the maximum Health of your Imp, Voidwalker, Succubus, and Felhunter by 3% per rank."),
        n(3, 1, "Master Summoner", "spell_shadow_impphaseshift", 2, "Reduces the casting time of your Imp, Voidwalker, Succubus, and Felhunter Summoning spells by 2/4 sec and the Mana cost by 20/40%.", "2:1"),
        n(3, 2, "Unholy Power", "spell_shadow_shadowworddominate", 5, "Increases the damage done by your Voidwalker, Succubus, and Felhunter's melee attacks by 4% per rank."),
        n(4, 0, "Improved Enslave Demon", "spell_shadow_enslavedemon", 5, "Reduces the Attack Speed and Casting Speed penalty of your Enslave Demon spell by 2% per rank."),
        n(4, 1, "Demonic Sacrifice", "spell_shadow_psychicscream", 1, "When activated, sacrifices your summoned demon to grant you an effect that lasts 30 min (e.g. +15% Shadow damage from Succubus)."),
        n(4, 3, "Improved Firestone", "inv_ammo_firetar", 2, "Increases the bonus Fire damage from Firestones and the Firestone effect by 15/30%."),
        n(5, 2, "Master Demonologist", "spell_shadow_shadowpact", 5, "Grants both the Warlock and the summoned demon an effect as long as that demon is active.", "3:2"),
        n(6, 1, "Soul Link", "spell_shadow_gathershadows", 1, "When active, 30% of all damage taken by the caster is taken by your Imp, Voidwalker, Succubus, or Felhunter demon instead.", "4:1"),
      ],
    },
    {
      name: "Destruction",
      icon: "spell_shadow_rainoffire",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Improved Shadow Bolt", "spell_shadow_shadowbolt", 5, "Your Shadow Bolt critical strikes increase Shadow damage dealt to the target by 4% per rank until 4 non-periodic damage sources are applied."),
        n(0, 2, "Cataclysm", "spell_fire_windsofwoe", 5, "Reduces the Mana cost of your Destruction spells by 1% per rank."),
        n(1, 1, "Bane", "spell_shadow_deathpact", 5, "Reduces the casting time of your Shadow Bolt and Immolate spells by 0.1 sec per rank and your Soul Fire spell by 0.4 sec per rank."),
        n(1, 2, "Aftermath", "spell_fire_fire", 5, "Gives your Destruction spells a 2% chance per rank to daze the target for 5 sec."),
        n(2, 0, "Improved Firebolt", "spell_fire_firebolt", 2, "Reduces the casting time of your Imp's Firebolt spell by 0.5/1 sec."),
        n(2, 1, "Improved Lash of Pain", "spell_shadow_curse", 2, "Reduces the cooldown of your Succubus' Lash of Pain spell by 3/6 sec."),
        n(2, 2, "Devastation", "spell_fire_flamebolt", 5, "Increases the critical strike chance of your Destruction spells by 1% per rank."),
        n(2, 3, "Shadowburn", "spell_shadow_scourgebuild", 1, "Instantly blasts the target for Shadow damage. If the target dies within 5 sec, and yields experience or honor, the caster gains a Soul Shard."),
        n(3, 0, "Intensity", "spell_fire_lavaspawn", 2, "Gives you a 35/70% chance to resist interruption caused by damage while channeling the Rain of Fire, Hellfire or Soul Fire spell."),
        n(3, 1, "Destructive Reach", "spell_shadow_corpseexplode", 2, "Increases the range of your Destruction spells by 10/20%."),
        n(3, 3, "Improved Searing Pain", "spell_fire_soulburn", 5, "Increases the critical strike chance of your Searing Pain spell by 2% per rank."),
        n(4, 0, "Pyroclasm", "spell_fire_volcano", 2, "Gives your Rain of Fire, Hellfire, and Soul Fire spells a 13/26% chance to stun the target for 3 sec.", "3:0"),
        n(4, 1, "Improved Immolate", "spell_fire_immolation", 5, "Increases the initial damage of your Immolate spell by 5% per rank."),
        n(4, 2, "Ruin", "spell_shadow_shadowwordpain", 1, "Increases the critical strike damage bonus of your Destruction spells by 100%.", "2:2"),
        n(5, 2, "Emberstorm", "spell_fire_selfdestruct", 5, "Increases the damage done by your Fire spells by 2% per rank."),
        n(6, 1, "Conflagrate", "spell_fire_fireball", 1, "Ignites a target that is already afflicted by Immolate, dealing instant Fire damage and consuming the Immolate spell.", "4:1"),
      ],
    },
  ],

  Druid: [
    {
      name: "Balance",
      icon: "spell_nature_starfall",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Improved Wrath", "spell_nature_abolishmagic", 5, "Reduces the cast time of your Wrath spell by 0.1 sec per rank."),
        n(0, 1, "Nature's Grasp", "spell_nature_natureswrath", 1, "While active, any time an enemy strikes the caster they have a 35% chance to become afflicted by Entangling Roots."),
        n(0, 2, "Improved Nature's Grasp", "spell_nature_natureswrath", 4, "Increases the chance for your Nature's Grasp to entangle an enemy by 15% per rank.", "0:1"),
        n(1, 0, "Improved Entangling Roots", "spell_nature_stranglevines", 3, "Gives you a 40/70/100% chance to avoid interruption caused by damage while casting Entangling Roots."),
        n(1, 1, "Improved Moonfire", "spell_nature_starfall", 5, "Increases the damage and critical strike chance of your Moonfire spell by 2% per rank."),
        n(1, 2, "Natural Weapons", "inv_staff_01", 5, "Increases the damage you deal with physical attacks in all forms by 2% per rank."),
        n(1, 3, "Natural Shapeshifter", "spell_nature_wispsplode", 3, "Reduces the mana cost of all shapeshifting by 10/20/30%."),
        n(2, 0, "Improved Thorns", "spell_nature_thorns", 3, "Increases damage caused by your Thorns spell by 25/50/75%."),
        n(2, 2, "Omen of Clarity", "spell_nature_crystalball", 1, "Imbues the Druid with natural energy. Each of the Druid's melee attacks has a chance of causing the caster to enter a Clearcasting state.", "1:2"),
        n(2, 3, "Nature's Reach", "spell_nature_naturetouchgrow", 2, "Increases the range of your Balance spells and Faerie Fire (Feral) ability by 10/20%."),
        n(3, 1, "Vengeance", "spell_nature_purge", 5, "Increases the critical strike damage bonus of your Starfire, Moonfire, and Wrath spells by 20% per rank.", "1:1"),
        n(3, 2, "Improved Starfire", "spell_arcane_starfire", 5, "Reduces the cast time of Starfire by 0.1 sec per rank and has a 3% chance per rank to stun the target for 3 sec."),
        n(4, 1, "Nature's Grace", "spell_nature_naturesblessing", 1, "All spell criticals grace you with a blessing of nature, reducing the casting time of your next spell by 0.5 sec."),
        n(4, 2, "Moonglow", "spell_nature_sentinal", 3, "Reduces the Mana cost of your Moonfire, Starfire, Wrath, Healing Touch, Regrowth and Rejuvenation spells by 3/6/9%."),
        n(5, 1, "Moonfury", "spell_nature_moonglow", 5, "Increases the damage done by your Starfire, Moonfire and Wrath spells by 2% per rank.", "4:1"),
        n(6, 1, "Moonkin Form", "spell_nature_forceofnature", 1, "Transforms the Druid into Moonkin Form, increasing armor contribution from items by 360% and spell critical chance of all party members within 30 yards by 3%."),
      ],
    },
    {
      name: "Feral Combat",
      icon: "ability_racial_bearform",
      role: "Tank / Melee DPS",
      nodes: [
        n(0, 1, "Ferocity", "ability_hunter_pet_hyena", 5, "Reduces the cost of your Maul, Swipe, Claw, and Rake abilities by 1 Rage or Energy per rank."),
        n(0, 2, "Feral Aggression", "ability_druid_demoralizingroar", 5, "Increases the Attack Power reduction of your Demoralizing Roar by 8% per rank and the damage caused by your Ferocious Bite by 3% per rank."),
        n(1, 0, "Feral Instinct", "ability_ambush", 5, "Increases threat caused in Bear and Dire Bear Form by 3% per rank and reduces the chance enemies have to detect you while Prowling."),
        n(1, 1, "Brutal Impact", "ability_druid_bash", 2, "Increases the stun duration of your Bash and Pounce abilities by 0.5/1 sec."),
        n(1, 2, "Thick Hide", "inv_misc_pelt_bear_03", 5, "Increases your Armor contribution from items by 2% per rank."),
        n(2, 0, "Feline Swiftness", "spell_nature_spiritwolf", 2, "Increases your movement speed while outdoors in Cat Form by 15/30% and increases your chance to dodge while in Cat Form by 2/4%."),
        n(2, 1, "Feral Charge", "ability_hunter_pet_bear", 1, "Causes you to charge an enemy, immobilizing and interrupting any spell being cast for 4 sec."),
        n(2, 2, "Sharpened Claws", "inv_misc_monsterclaw_04", 3, "Increases your critical strike chance while in Bear, Dire Bear or Cat Form by 2/4/6%."),
        n(3, 0, "Improved Shred", "spell_shadow_vampiricaura", 2, "Reduces the Energy cost of your Shred ability by 6/12."),
        n(3, 1, "Predatory Strikes", "ability_hunter_pet_cat", 3, "Increases your melee attack power in Cat, Bear and Dire Bear Forms by 50/100/150% of your level."),
        n(3, 2, "Blood Frenzy", "ability_ghoulfrenzy", 2, "Your critical strikes from Cat Form abilities that add combo points have a 50/100% chance to add an additional combo point.", "2:2"),
        n(3, 3, "Primal Fury", "ability_racial_cannibalize", 2, "Gives you a 50/100% chance to gain an additional 5 Rage anytime you get a critical strike while in Bear and Dire Bear Form.", "2:2"),
        n(4, 0, "Savage Fury", "ability_druid_ravage", 2, "Increases the damage caused by your Claw, Rake, Maul and Swipe abilities by 10/20%."),
        n(4, 2, "Faerie Fire (Feral)", "spell_nature_faeriefire", 1, "Decrease the armor of the target by 505 for 40 sec while preventing stealth or invisibility."),
        n(5, 1, "Heart of the Wild", "spell_holy_blessingofagility", 5, "Increases your Intellect by 4% per rank. In addition, while in Bear or Dire Bear Form your Stamina is increased by 4% per rank and while in Cat Form your Strength is increased by 4% per rank.", "3:1"),
        n(6, 1, "Leader of the Pack", "spell_nature_unyeildingstamina", 1, "While in Cat, Bear or Dire Bear Form, the Leader of the Pack increases ranged and melee critical chance of all party members within 45 yards by 3%."),
      ],
    },
    {
      name: "Restoration",
      icon: "spell_nature_healingtouch",
      role: "Healer",
      nodes: [
        n(0, 1, "Improved Mark of the Wild", "spell_nature_regeneration", 5, "Increases the effects of your Mark of the Wild and Gift of the Wild spells by 7% per rank."),
        n(0, 2, "Furor", "spell_holy_blessingofstamina", 5, "Gives you a 20% chance per rank to gain 10 Rage when you shapeshift into Bear and Dire Bear Form, or 40 Energy when you shapeshift into Cat Form."),
        n(1, 0, "Improved Healing Touch", "spell_nature_healingtouch", 5, "Reduces the cast time of your Healing Touch spell by 0.1 sec per rank."),
        n(1, 1, "Nature's Focus", "spell_nature_healingwavegreater", 5, "Gives you a 14% chance per rank to avoid interruption caused by damage while casting the Healing Touch, Regrowth and Tranquility spells."),
        n(1, 2, "Improved Enrage", "ability_druid_enrage", 2, "The Enrage ability now instantly generates 5/10 Rage."),
        n(2, 1, "Reflection", "spell_frost_windwalkon", 3, "Allows 5/10/15% of your Mana regeneration to continue while casting."),
        n(2, 2, "Insect Swarm", "spell_nature_insectswarm", 1, "The enemy target is swarmed by insects, decreasing their chance to hit by 2% and causing Nature damage over 12 sec."),
        n(2, 3, "Subtlety", "ability_eyeoftheowl", 5, "Reduces the threat generated by your Healing spells by 4% per rank."),
        n(3, 1, "Tranquil Spirit", "spell_holy_elunesgrace", 5, "Reduces the mana cost of your Healing Touch and Tranquility spells by 2% per rank."),
        n(3, 3, "Improved Rejuvenation", "spell_nature_rejuvenation", 3, "Increases the effect of your Rejuvenation spell by 5/10/15%."),
        n(4, 0, "Nature's Swiftness", "spell_nature_ravenform", 1, "When activated, your next Nature spell becomes an instant cast spell.", "1:0"),
        n(4, 1, "Gift of Nature", "spell_nature_protectionformnature", 5, "Increases the effect of all healing spells by 2% per rank."),
        n(4, 3, "Improved Tranquility", "spell_nature_tranquility", 2, "Reduces threat caused by Tranquility by 50/100%."),
        n(5, 2, "Improved Regrowth", "spell_nature_resistnature", 5, "Increases the critical effect chance of your Regrowth spell by 10% per rank."),
        n(6, 1, "Swiftmend", "inv_relics_idolofrejuvenation", 1, "Consumes a Rejuvenation or Regrowth effect on a friendly target to instantly heal them.", "4:1"),
      ],
    },
  ],

  "Death Knight": [
    {
      name: "Blood",
      icon: "spell_deathknight_bloodpresence",
      role: "Tank",
      nodes: [
        n(0, 1, "Butchery", "inv_axe_68", 2, "Whenever you kill an enemy that grants experience or honor, you generate up to 10/20 runic power."),
        n(0, 2, "Blade Barrier", "ability_upgrademoonglaive", 5, "Whenever your Blood Runes are on cooldown, you take 1% less damage per rank for the next 10 sec."),
        n(1, 1, "Bladed Armor", "inv_shoulder_36", 5, "Increases your attack power by 1 per rank for every 180 armor value you have."),
        n(1, 2, "Scent of Blood", "ability_rogue_bloodyeye", 3, "You have a 15% chance after dodging, parrying or taking direct damage to gain Runic Power on your next melee hits."),
        n(2, 1, "Rune Tap", "spell_deathknight_runetap", 1, "Converts 1 Blood Rune into 10% of your maximum health."),
        n(3, 1, "Abomination's Might", "ability_warrior_intensifyrage", 2, "Increases the attack power by 5/10% of party and raid members within 100 yards."),
        n(4, 1, "Vampiric Blood", "spell_shadow_lifedrain", 1, "Temporarily increases maximum health by 15% and increases the amount of health generated through spells and effects by 35% for 10 sec."),
        n(6, 1, "Heart Strike", "inv_weapon_shortblade_40", 1, "Instantly strike the target and its nearest ally, causing physical damage plus bonus damage per disease.", "4:1"),
      ],
    },
    {
      name: "Frost",
      icon: "spell_deathknight_frostpresence",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Improved Icy Touch", "spell_deathknight_icetouch", 3, "Your Icy Touch does an additional 5/10/15% damage."),
        n(0, 2, "Runic Power Mastery", "spell_arcane_arcane01", 2, "Increases your maximum Runic Power by 15/30."),
        n(1, 1, "Icy Reach", "spell_frost_manaon", 2, "Increases the range of your Icy Touch, Chains of Ice and Howling Blast by 5/10 yards."),
        n(2, 1, "Killing Machine", "inv_sword_122", 5, "Your melee attacks have a chance to make your next Obliterate or Frost Strike a guaranteed critical strike."),
        n(3, 1, "Icy Talons", "spell_deathknight_icytalons", 5, "Increases your melee attack speed by 4% per rank while Frost Fever is active."),
        n(4, 1, "Unbreakable Armor", "inv_armor_helm_plate_naxxramas_raidwarrior_c_01", 1, "Reinforces your armor with a thick coat of ice, increasing your armor by 25% and your Strength by 20% for 20 sec."),
        n(6, 1, "Howling Blast", "spell_frost_arcticwinds", 1, "Blast the target with a frigid wind dealing Frost damage to all enemies within 10 yards.", "4:1"),
      ],
    },
    {
      name: "Unholy",
      icon: "spell_deathknight_unholypresence",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Vicious Strikes", "spell_deathknight_plaguestrike", 2, "Increases the critical strike chance by 3/6% of your Plague Strike and Scourge Strike."),
        n(0, 2, "Virulence", "spell_shadow_burningspirit", 3, "Increases your chance to hit with your spells by 1/2/3%."),
        n(1, 1, "Epidemic", "spell_deathknight_gnaw_ghoul", 2, "Increases the duration of Blood Plague and Frost Fever by 3/6 sec."),
        n(2, 1, "Ravenous Dead", "spell_deathknight_ghoulfrenzy", 3, "Increases your total Strength by 1/2/3% and the contribution your Ghoul gets from your Strength and Stamina."),
        n(4, 1, "Master of Ghouls", "spell_shadow_animateundead", 1, "Reduces the cooldown on Raise Dead and makes your Ghoul a permanent pet under your control."),
        n(6, 1, "Summon Gargoyle", "ability_hunter_pet_bat", 1, "A Gargoyle flies into the area and bombards the target with Nature damage.", "4:1"),
      ],
    },
  ],

  Monk: [
    {
      name: "Brewmaster",
      icon: "spell_monk_brewmaster_spec",
      role: "Tank",
      nodes: [
        n(0, 1, "Keg Smash", "achievement_brewery_2", 1, "Smash a keg of brew on the target, dealing heavy threat and reducing movement speed."),
        n(1, 1, "Purifying Brew", "inv_misc_beer_06", 3, "Clears staggered damage and bolsters dodge resilience."),
        n(2, 1, "Celestial Brew", "ability_monk_ Ironskinbrew", 3, "Absorbs incoming attacks scaled by your Attack Power."),
        n(4, 1, "Invoke Niuzao", "spell_monk_brewmaster_spec", 1, "Summons an effigy of Niuzao, the Black Ox, to stomp enemies and stagger damage."),
      ],
    },
    {
      name: "Mistweaver",
      icon: "spell_monk_mistweaver_spec",
      role: "Healer",
      nodes: [
        n(0, 1, "Soothing Mist", "ability_monk_soothingmists", 3, "Heals the target continuously while allowing instant Vivify and Enveloping Mist casts."),
        n(1, 1, "Renewing Mist", "ability_monk_renewingmists", 3, "Surrounds the target with healing mists that jump to injured allies."),
        n(2, 1, "Life Cocoon", "ability_monk_chicocoon", 1, "Encases the target in a cocoon of Chi energy, absorbing damage and boosting periodic healing."),
        n(4, 1, "Revival", "spell_monk_revival", 1, "Heals all party and raid members within 40 yards and clears harmful Magic, Poison, and Disease effects."),
      ],
    },
    {
      name: "Windwalker",
      icon: "spell_monk_windwalker_spec",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Rising Sun Kick", "ability_monk_risingsunkick", 3, "Kick upwards, dealing high physical damage and increasing damage taken from your abilities."),
        n(1, 1, "Fists of Fury", "monk_ability_fistoffury", 3, "Pummels all targets in front of you with rapid strikes over 4 sec."),
        n(2, 1, "Touch of Karma", "ability_monk_touchofkarma", 1, "Redirects incoming damage back to the enemy target over 6 sec."),
        n(4, 1, "Storm, Earth, and Fire", "spell_nature_giftofthewaterspirit", 1, "Splits into elemental spirits capable of mimicking your strikes."),
      ],
    },
  ],

  "Demon Hunter": [
    {
      name: "Havoc",
      icon: "ability_demonhunter_specdps",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Eye Beam", "ability_demonhunter_eyebeam", 3, "Blasts all enemies directly in front of you with guaranteed critical Chaos damage."),
        n(1, 1, "Blade Dance", "ability_demonhunter_bladedance", 3, "Strike all nearby enemies for Physical damage and increase your Dodge chance by 100% for 1 sec."),
        n(2, 1, "Essence Break", "spell_shadow_ritualofsacrifice", 1, "Slash all enemies in front of you for Chaos damage and amplify Chaos Strike and Blade Dance damage."),
        n(4, 1, "Metamorphosis", "ability_demonhunter_metamorphasisdps", 1, "Leap into the air and transform into a demon, empowering Chaos Strike and Blade Dance."),
      ],
    },
    {
      name: "Vengeance",
      icon: "ability_demonhunter_spectank",
      role: "Tank",
      nodes: [
        n(0, 1, "Demon Spikes", "ability_demonhunter_demonspikes", 3, "Surge with fel power, increasing Armor and Parry chance."),
        n(1, 1, "Fiery Brand", "ability_demonhunter_fierybrand", 3, "Brand an enemy with a demonic symbol, reducing damage they deal to you by 40%."),
        n(2, 1, "Spirit Bomb", "inv_icon_shadowcouncilorb_purple", 1, "Consume Soul Fragments to blast nearby enemies and heal for a percentage of Fire damage dealt."),
        n(4, 1, "Fel Devastation", "ability_demonhunter_feldevastation", 1, "Unleash the fel within you, damaging enemies directly in front of you and healing yourself."),
      ],
    },
  ],

  Evoker: [
    {
      name: "Devastation",
      icon: "classicon_evoker_devastation",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Disintegrate", "ability_evoker_disintegrate", 3, "Tear into an enemy with a blast of blue magic over 3 sec."),
        n(1, 1, "Eternity Surge", "ability_evoker_eternitysurge", 3, "Focus your energies to release a salvo of pure Arcane energy."),
        n(2, 1, "Dragonrage", "ability_evoker_dragonrage", 1, "Unleash your draconic power, firing Pyres and granting maximum Mastery."),
      ],
    },
    {
      name: "Preservation",
      icon: "classicon_evoker_preservation",
      role: "Healer",
      nodes: [
        n(0, 1, "Echo", "ability_evoker_echo", 3, "Wrap an ally with temporal energy, duplicating your next non-Echo healing spell."),
        n(1, 1, "Dream Breath", "ability_evoker_dreambreath", 3, "Inhale, gathering the power of the Dream, and exhale to heal allies in a cone."),
        n(2, 1, "Rewind", "ability_evoker_rewind", 1, "Rewind 40% of all damage taken by allies within 40 yards in the last 5 seconds."),
      ],
    },
    {
      name: "Augmentation",
      icon: "classicon_evoker_augmentation",
      role: "Support DPS",
      nodes: [
        n(0, 1, "Ebon Might", "ability_evoker_ebonmight", 3, "Increase your closest 4 allies' primary stat and cause your eruptions to extend the buff."),
        n(1, 1, "Prescience", "ability_evoker_prescience", 3, "Grant an ally 3% critical strike chance and preferential Ebon Might targeting."),
        n(2, 1, "Breath of Eons", "ability_evoker_breathofeons", 1, "Fly to the target location, exposing Temporal Wounds on enemies in your path."),
      ],
    },
  ],
};

// ============================================================================
// 1-Click Spec Presets for Standalone Gear & Talent Planner
// ============================================================================

export const CLASS_TALENT_PRESETS: Record<string, ClassTalentPreset[]> = {
  Warrior: [
    {
      label: "Deep Fury Raid (17 / 34 / 0)",
      summary: "17 / 34 / 0",
      trees: [
        { "0:0": 3, "0:1": 2, "0:2": 3, "1:1": 5, "2:1": 1, "2:2": 3 },
        { "0:2": 5, "1:2": 5, "2:1": 1, "2:3": 5, "3:0": 5, "3:1": 2, "3:2": 5, "4:1": 1, "5:0": 4, "6:1": 1 },
        {},
      ],
    },
    {
      label: "Arms Mortal Strike (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        { "0:1": 2, "0:2": 3, "1:0": 2, "1:1": 5, "2:0": 2, "2:1": 1, "2:2": 3, "3:1": 5, "3:2": 2, "4:1": 1, "4:3": 4, "6:1": 1 },
        { "0:1": 5, "0:2": 5, "1:2": 5, "2:1": 1, "2:3": 4 },
        {},
      ],
    },
    {
      label: "Deep Prot Tank (11 / 5 / 35)",
      summary: "11 / 5 / 35",
      trees: [
        { "0:1": 5, "1:1": 5, "2:1": 1 },
        { "0:2": 5 },
        { "0:1": 5, "0:2": 5, "1:0": 2, "1:2": 5, "2:0": 1, "2:1": 1, "2:3": 5, "3:0": 3, "3:2": 2, "4:1": 1, "5:2": 4, "6:1": 1 },
      ],
    },
  ],
  Mage: [
    {
      label: "Arcane / Winter's Chill Frost (18 / 0 / 33)",
      summary: "18 / 0 / 33",
      trees: [
        { "0:0": 2, "0:1": 3, "1:1": 5, "1:2": 5, "3:3": 3 },
        {},
        { "0:1": 5, "0:2": 3, "1:0": 5, "1:2": 2, "2:0": 3, "2:1": 1, "3:0": 2, "3:1": 3, "4:1": 1, "4:2": 2, "5:2": 5, "6:1": 1 },
      ],
    },
    {
      label: "Deep Fire Ignite Raid (17 / 31 / 3)",
      summary: "17 / 31 / 3",
      trees: [
        { "0:0": 2, "1:1": 5, "1:2": 5, "2:2": 1, "3:1": 1, "3:3": 3 },
        { "0:1": 5, "1:0": 5, "1:1": 2, "1:2": 3, "2:0": 2, "2:3": 2, "3:0": 3, "3:3": 3, "4:1": 3, "5:2": 2, "6:1": 1 },
        { "0:2": 3 },
      ],
    },
  ],
  Rogue: [
    {
      label: "Combat Swords Raid (19 / 32 / 0)",
      summary: "19 / 32 / 0",
      trees: [
        { "0:0": 3, "0:2": 5, "1:0": 3, "1:1": 2, "1:3": 3, "2:0": 1, "2:2": 2 },
        { "0:0": 3, "0:1": 2, "1:1": 5, "1:2": 5, "2:1": 1, "2:3": 2, "3:2": 5, "4:1": 1, "4:2": 5, "5:1": 2, "6:1": 1 },
        {},
      ],
    },
  ],
  Priest: [
    {
      label: "PI Discipline / Holy Healer (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        { "0:1": 5, "1:0": 5, "1:1": 2, "1:2": 3, "2:1": 1, "2:2": 3, "3:1": 5, "4:1": 5, "4:2": 1, "6:1": 1 },
        { "0:0": 2, "0:1": 3, "0:2": 5, "1:2": 5, "2:3": 3, "3:1": 2 },
        {},
      ],
    },
    {
      label: "Shadow Weaving DPS (13 / 0 / 38)",
      summary: "13 / 0 / 38",
      trees: [
        { "0:1": 5, "1:0": 3, "1:1": 2, "1:2": 3 },
        {},
        { "0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "1:2": 5, "2:0": 2, "2:1": 5, "2:2": 1, "3:2": 2, "3:3": 5, "4:1": 1, "5:2": 1, "6:1": 1 },
      ],
    },
  ],
  Warlock: [
    {
      label: "SM / Ruin Raid (30 / 0 / 21)",
      summary: "30 / 0 / 21",
      trees: [
        { "0:1": 5, "0:2": 5, "1:1": 2, "1:2": 2, "1:3": 4, "2:0": 3, "3:0": 2, "3:1": 2, "4:1": 1, "5:1": 4 },
        {},
        { "0:1": 5, "0:2": 5, "1:1": 5, "2:2": 5, "4:2": 1 },
      ],
    },
  ],
  Shaman: [
    {
      label: "Deep Restoration Raid (0 / 5 / 46)",
      summary: "0 / 5 / 46",
      trees: [
        {},
        { "0:1": 5 },
        { "0:1": 5, "0:2": 5, "1:1": 3, "1:2": 5, "2:0": 3, "2:1": 5, "2:2": 1, "2:3": 3, "3:1": 5, "3:2": 5, "4:2": 1, "5:2": 4, "6:1": 1 },
      ],
    },
    {
      label: "Elemental Mastery / NS (30 / 0 / 21)",
      summary: "30 / 0 / 21",
      trees: [
        { "0:1": 5, "0:2": 5, "1:1": 3, "1:2": 2, "2:0": 1, "2:1": 4, "2:2": 5, "4:1": 1, "5:2": 4 },
        {},
        { "0:1": 5, "0:2": 5, "1:2": 5, "2:0": 3, "3:2": 2, "4:2": 1 },
      ],
    },
  ],
  Paladin: [
    {
      label: "Holy Illumination Healer (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        { "0:2": 5, "1:1": 5, "2:0": 3, "2:1": 1, "2:2": 2, "3:1": 5, "3:2": 2, "4:1": 1, "5:2": 5, "6:1": 1, "0:1": 1 },
        { "0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "2:0": 1, "2:2": 3, "2:1": 1 },
        {},
      ],
    },
  ],
  Hunter: [
    {
      label: "Marksmanship Trueshot Raid (20 / 31 / 0)",
      summary: "20 / 31 / 0",
      trees: [
        { "0:1": 5, "0:2": 5, "1:2": 3, "1:3": 2, "2:2": 5 },
        { "0:2": 5, "1:1": 5, "1:2": 5, "2:0": 1, "2:1": 1, "2:3": 3, "3:2": 5, "4:1": 3, "5:2": 2, "6:1": 1 },
        {},
      ],
    },
  ],
  Druid: [
    {
      label: "Heart of the Wild / NS (0 / 30 / 21)",
      summary: "0 / 30 / 21",
      trees: [
        {},
        { "0:1": 5, "1:0": 5, "1:2": 5, "2:0": 2, "2:1": 1, "2:2": 3, "3:1": 3, "4:2": 1, "5:1": 5 },
        { "0:1": 5, "0:2": 5, "1:0": 5, "1:1": 5, "4:0": 1 },
      ],
    },
  ],
};

// ============================================================================
// WoW Forever Legacy System (3 Perk Trees · 16-Point Per-Character Cap)
// ============================================================================

export const FOREVER_LEGACY_MAX_POINTS = 16;

// Client-verified from WoW Forever build 1.60.1.71427 (4 columns × 4 rows, horizontal left→right progression).
// `tier` = horizontal column (0..3, unlocked at 0/5/10/15 pts); `col` = vertical row (0..3).
export const FOREVER_LEGACY_TREES: TalentTreeDef[] = [
  {
    name: "Professions",
    icon: "trade_engineering",
    role: "Crafting, Gathering & Economy",
    nodes: [
      n(
        1,
        0,
        "Master Chef",
        "achievement_profession_chefhat",
        5,
        "Your cooking recipes have a 10/20/30/40/50% chance to create an extra result.",
      ),
      n(
        0,
        1,
        "Working Overtime",
        "inv_misc_pocketwatch_03",
        5,
        "Increases your chance to gain a skill increase from using any primary, secondary, or class-based tradeskill by 4/8/12/16/20%.",
      ),
      n(
        1,
        1,
        "Bartering",
        "inv_misc_coin_06",
        2,
        "Reduces the gold price of items from all vendors by 5/10%.",
      ),
      n(
        2,
        1,
        "Dedicated Study",
        "inv_misc_book_08",
        1,
        "25 sec cast · 23 hr cooldown. Increases your skill by 1 in your lowest tradeskill among your Primary and Secondary tradeskills. If you have already reached 300 skill in your two current Primary Tradeskills and all three Secondary Tradeskills, you will gain 2 to 4 of a random Elemental Essence.",
        "1:1",
      ),
      n(
        0,
        2,
        "Bountiful Harvest",
        "inv_misc_bag_18",
        5,
        "You are 20/40/60/80/100% more likely to discover Scarce materials from Mining, Herbalism, and Skinning.",
      ),
      n(
        1,
        2,
        "Performance Bonus",
        "racial_dwarf_findtreasure",
        3,
        "You have a 5/10/15% chance to receive 100% increased Merchant's Favor when you turn in a crate to the Azeroth Commerce Authority or Durotar Supply and Logistics.",
        "0:2",
      ),
      {
        tier: 2,
        col: 2,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        unknown: true,
      },
      {
        tier: 3,
        col: 2,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        req: "2:2",
        unknown: true,
      },
      n(
        1,
        3,
        "Luremaster",
        "inv_misc_basket_04",
        2,
        "While fishing with a Lure active, you have a 25/50% chance to catch an extra fish.",
      ),
    ],
  },
  {
    name: "Adventure",
    icon: "inv_misc_map_01",
    role: "Leveling, Travel & Open World",
    nodes: [
      n(
        1,
        0,
        "High Alert",
        "spell_shadow_detectlesserinvisibility",
        2,
        "Increases your ability to detect nearby targets with Stealth as if your level were increased by 1/2. Ineffective in Battlegrounds.",
      ),
      n(
        0,
        1,
        "Well Rested",
        "spell_nature_sleep",
        5,
        "Your rested experience accumulates 4/8/12/16/20% faster and your rested experience cap is increased by 4/8/12/16/20%.",
      ),
      n(
        1,
        1,
        "Talented",
        "ability_marksmanship",
        5,
        "You gain talent points every level starting at level 9/8/7/6/5 instead of starting at level 10, but you still may not have more than 51 total talent points.",
        "0:1",
      ),
      {
        tier: 2,
        col: 1,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        unknown: true,
      },
      {
        tier: 3,
        col: 1,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        req: "2:1",
        unknown: true,
      },
      n(
        0,
        2,
        "Thrill of Adventure",
        "ability_hunter_huntervswild",
        5,
        "You gain 1/2/3/4/5% of your maximum Health and Mana over 10 sec each time you deliver the killing blow to a non-trivial enemy. Ineffective in dungeons, raids, and battlegrounds.",
      ),
      n(
        1,
        2,
        "Field Guide",
        "inv_fishingchair",
        3,
        "Reduces your cooldown on adding Camp features by 8/16/25%.",
      ),
      n(
        2,
        2,
        "Frequent Flier",
        "achievement_guild_ridelikethewind",
        1,
        "You receive a 50% discount on all flight paths, and your flight path mount flies 20% faster.",
        "1:2",
      ),
      n(
        1,
        3,
        "Field Medicine",
        "inv_misc_bandage_05",
        2,
        "Reduces the duration of the Recently Bandaged effect by 5/10 sec when you use a bandage. Ineffective in dungeons, raids, and battlegrounds.",
      ),
    ],
  },
  {
    name: "Resourcefulness",
    icon: "inv_misc_coin_01",
    role: "Raiding, Reputation & Upkeep",
    nodes: [
      n(
        1,
        0,
        "For Great Honor",
        "achievement_bg_winwsg",
        5,
        "Increases Honor Points gained by 2/4/6/8/10%.",
      ),
      n(
        0,
        1,
        "Gourmand",
        "inv_misc_food_64",
        3,
        "Increases the duration of beneficial effects from eating food by 33/67/100%.",
      ),
      n(
        1,
        1,
        "Permanence",
        "spell_misc_emotionhappy",
        2,
        "Your class abilities which grant long-duration stat or attribute benefits to all party or raid members last 50/100% longer, and the benefits you gain from resting at a camp last 50/100% longer.",
        "0:1",
      ),
      {
        tier: 2,
        col: 1,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        unknown: true,
      },
      {
        tier: 3,
        col: 1,
        name: "Unknown",
        icon: "inv_misc_questionmark",
        maxRank: 1,
        desc: "Reserved placeholder node present in the WoW Forever client (not yet revealed).",
        req: "2:1",
        unknown: true,
      },
      n(
        0,
        2,
        "The Quick and the Dead",
        "spell_shadow_deadofnight",
        2,
        "Increases movement speed while dead by 5/10% and your helpful spells and abilities cost no resources for 1/2 min after being resurrected or until you enter combat.",
      ),
      n(
        2,
        2,
        "Reagent Economy",
        "inv_misc_candle_02",
        1,
        "Your class abilities no longer require reagents purchaseable from vendors.",
        "0:2",
      ),
      n(
        0,
        3,
        "Reinforce",
        "inv_misc_armorkit_17",
        5,
        "You take 8/16/24/32/40% less durability loss when you die.",
      ),
      n(
        1,
        3,
        "Diplomat",
        "inv_scroll_03",
        5,
        "Increases your reputation gains by 2/4/6/8/10%.",
      ),
    ],
  },
];

export const FOREVER_LEGACY_PRESETS: ClassTalentPreset[] = [
  {
    label: "Raider & Buffer (0 / 0 / 16)",
    summary: "0 / 0 / 16",
    trees: [
      {},
      {},
      { "0:1": 3, "0:2": 2, "0:3": 5, "1:1": 2, "1:3": 3, "2:2": 1 },
    ],
  },
  {
    label: "Fast Leveling Alt (0 / 16 / 0)",
    summary: "0 / 16 / 0",
    trees: [
      {},
      { "0:1": 5, "1:1": 5, "0:2": 5, "1:3": 1 },
      {},
    ],
  },
  {
    label: "Open-World & Flight Speed (0 / 16 / 0)",
    summary: "0 / 16 / 0",
    trees: [
      {},
      { "0:1": 5, "0:2": 5, "1:2": 3, "1:3": 2, "2:2": 1 },
      {},
    ],
  },
  {
    label: "Gatherer & Crafter (16 / 0 / 0)",
    summary: "16 / 0 / 0",
    trees: [
      { "0:1": 5, "0:2": 5, "1:1": 2, "1:2": 3, "2:1": 1 },
      {},
      {},
    ],
  },
];

// ============================================================================
// Talent Allocation, Click-Order Leveling Sequence & Validation Helpers
// ============================================================================

export function sumTreeRanks(ranks?: Record<string, number>): number {
  if (!ranks) return 0;
  let total = 0;
  for (const v of Object.values(ranks)) {
    if (typeof v === "number" && v > 0) total += v;
  }
  return total;
}

export function sanitizeTalentOrder(
  treeDefs: TalentTreeDef[],
  trees: ArmoryTalentTreeAllocation[],
  rawOrder?: ArmoryTalentOrderStep[] | null,
): ArmoryTalentOrderStep[] {
  if (!rawOrder || rawOrder.length === 0) return [];
  const counts = new Map<string, number>();
  const out: ArmoryTalentOrderStep[] = [];

  for (const step of rawOrder) {
    if (
      typeof step?.treeIdx !== "number" ||
      step.treeIdx < 0 ||
      step.treeIdx >= treeDefs.length ||
      typeof step.key !== "string"
    ) {
      continue;
    }
    const def = treeDefs[step.treeIdx];
    const alloc = trees[step.treeIdx];
    const targetRank = alloc?.ranks?.[step.key] || 0;
    if (targetRank <= 0) continue;
    const exists = def.nodes.some(
      (nd) => talentNodeKey(nd.tier, nd.col) === step.key,
    );
    if (!exists) continue;
    const uid = `${step.treeIdx}:${step.key}`;
    const used = counts.get(uid) || 0;
    if (used < targetRank) {
      counts.set(uid, used + 1);
      out.push({ treeIdx: step.treeIdx, key: step.key });
    }
  }
  return out;
}

export function deriveDefaultTalentOrder(
  treeDefs: TalentTreeDef[],
  trees: ArmoryTalentTreeAllocation[],
): ArmoryTalentOrderStep[] {
  const treeOrder = treeDefs
    .map((_, idx) => ({ idx, pts: trees[idx]?.points || 0 }))
    .sort((a, b) => b.pts - a.pts || a.idx - b.idx);

  const steps: ArmoryTalentOrderStep[] = [];
  for (const { idx: treeIdx } of treeOrder) {
    const def = treeDefs[treeIdx];
    const ranks = trees[treeIdx]?.ranks || {};
    const sortedNodes = [...def.nodes].sort(
      (a, b) => a.tier - b.tier || a.col - b.col,
    );
    for (const nd of sortedNodes) {
      const k = talentNodeKey(nd.tier, nd.col);
      const r = Math.min(nd.maxRank, ranks[k] || 0);
      for (let i = 0; i < r; i++) {
        steps.push({ treeIdx, key: k });
      }
    }
  }
  return steps;
}

export function removeLastTalentOrderStep(
  order: ArmoryTalentOrderStep[],
  treeIdx: number,
  key: string,
): ArmoryTalentOrderStep[] {
  const copy = [...order];
  for (let i = copy.length - 1; i >= 0; i--) {
    if (copy[i].treeIdx === treeIdx && copy[i].key === key) {
      copy.splice(i, 1);
      return copy;
    }
  }
  return copy;
}

export interface TalentOrderStepResolved {
  stepNumber: number; // 1-based point index
  characterLevel: number; // e.g. 10..60 for class talents, or 1..16 for legacy
  treeIdx: number;
  treeName: string;
  key: string;
  node: TalentNodeDef;
  rankAfter: number;
  maxRank: number;
}

export interface TalentOrderMilestoneGroup {
  startStep: number;
  endStep: number;
  startLevel: number;
  endLevel: number;
  treeIdx: number;
  treeName: string;
  key: string;
  node: TalentNodeDef;
  startRank: number;
  endRank: number;
  maxRank: number;
}

export function resolveTalentOrderSteps(
  treeDefs: TalentTreeDef[],
  order: ArmoryTalentOrderStep[],
  firstPointLevel = 10,
): {
  steps: TalentOrderStepResolved[];
  groups: TalentOrderMilestoneGroup[];
} {
  const runningRanks = new Map<string, number>();
  const steps: TalentOrderStepResolved[] = [];
  const groups: TalentOrderMilestoneGroup[] = [];

  for (let i = 0; i < order.length; i++) {
    const raw = order[i];
    const def = treeDefs[raw.treeIdx];
    if (!def) continue;
    const node = def.nodes.find(
      (nd) => talentNodeKey(nd.tier, nd.col) === raw.key,
    );
    if (!node) continue;
    const uid = `${raw.treeIdx}:${raw.key}`;
    const nextRank = (runningRanks.get(uid) || 0) + 1;
    runningRanks.set(uid, nextRank);

    const stepNumber = i + 1;
    const characterLevel = firstPointLevel + i;

    steps.push({
      stepNumber,
      characterLevel,
      treeIdx: raw.treeIdx,
      treeName: def.name,
      key: raw.key,
      node,
      rankAfter: nextRank,
      maxRank: node.maxRank,
    });

    const prevGroup = groups[groups.length - 1];
    if (
      prevGroup &&
      prevGroup.treeIdx === raw.treeIdx &&
      prevGroup.key === raw.key
    ) {
      prevGroup.endStep = stepNumber;
      prevGroup.endLevel = characterLevel;
      prevGroup.endRank = nextRank;
    } else {
      groups.push({
        startStep: stepNumber,
        endStep: stepNumber,
        startLevel: characterLevel,
        endLevel: characterLevel,
        treeIdx: raw.treeIdx,
        treeName: def.name,
        key: raw.key,
        node,
        startRank: nextRank,
        endRank: nextRank,
        maxRank: node.maxRank,
      });
    }
  }

  return { steps, groups };
}

export function buildEmptyLegacyTrees(): ArmoryTalentTreeAllocation[] {
  return FOREVER_LEGACY_TREES.map((t) => ({
    name: t.name,
    points: 0,
    icon: t.icon,
    ranks: {},
  }));
}

export function normalizeLegacyTrees(
  incomingTrees?: ArmoryTalentTreeAllocation[] | null,
  incomingOrder?: ArmoryTalentOrderStep[] | null,
): {
  legacyTrees: ArmoryTalentTreeAllocation[];
  legacySummary: string;
  legacyOrder: ArmoryTalentOrderStep[];
  legacySpent: number;
} {
  let remainingBudget = FOREVER_LEGACY_MAX_POINTS;
  const legacyTrees: ArmoryTalentTreeAllocation[] = FOREVER_LEGACY_TREES.map(
    (def, idx) => {
      const matched =
        incomingTrees?.find(
          (t) => t.name.toLowerCase() === def.name.toLowerCase(),
        ) || incomingTrees?.[idx];
      const cleanRanks: Record<string, number> = {};
      if (matched?.ranks) {
        for (const nd of def.nodes) {
          const k = talentNodeKey(nd.tier, nd.col);
          const rawVal = matched.ranks[k];
          if (typeof rawVal === "number" && rawVal > 0 && remainingBudget > 0) {
            const clamped = Math.min(nd.maxRank, Math.floor(rawVal), remainingBudget);
            if (clamped > 0) {
              cleanRanks[k] = clamped;
              remainingBudget -= clamped;
            }
          }
        }
      }
      const pts = sumTreeRanks(cleanRanks);
      return {
        name: def.name,
        icon: matched?.icon || def.icon,
        points: pts,
        ranks: cleanRanks,
      };
    },
  );

  const legacySpent = legacyTrees.reduce((acc, t) => acc + t.points, 0);
  const legacySummary = legacyTrees.map((t) => String(t.points)).join(" / ");
  const legacyOrder = sanitizeTalentOrder(
    FOREVER_LEGACY_TREES,
    legacyTrees,
    incomingOrder,
  );
  return { legacyTrees, legacySummary, legacyOrder, legacySpent };
}

export function buildEmptyTalentsForClass(className: string): ArmoryTalentsPayload {
  const defs = CLASS_TALENT_TREES[className] || CLASS_TALENT_TREES.Warrior;
  const trees: ArmoryTalentTreeAllocation[] = defs.map((t) => ({
    name: t.name,
    points: 0,
    icon: t.icon,
    ranks: {},
  }));
  const legacyTrees = buildEmptyLegacyTrees();
  return {
    specName: "",
    summary: trees.map(() => "0").join(" / "),
    trees,
    pointOrder: [],
    legacySummary: legacyTrees.map(() => "0").join(" / "),
    legacyTrees,
    legacyOrder: [],
  };
}

export function normalizeTalentsForClass(
  className: string,
  incoming?: ArmoryTalentsPayload | null,
): ArmoryTalentsPayload {
  const defs = CLASS_TALENT_TREES[className];
  if (!defs) {
    return (
      incoming || {
        specName: "",
        summary: "",
        trees: [],
      }
    );
  }
  const trees: ArmoryTalentTreeAllocation[] = defs.map((def, idx) => {
    const matched =
      incoming?.trees?.find(
        (t) => t.name.toLowerCase() === def.name.toLowerCase(),
      ) || incoming?.trees?.[idx];
    const cleanRanks: Record<string, number> = {};
    if (matched?.ranks) {
      const nameIndex = new Map<string, TalentNodeDef>();
      for (const nd of def.nodes) {
        nameIndex.set(nd.name.trim().toLowerCase(), nd);
      }
      for (const [k, v] of Object.entries(matched.ranks)) {
        if (typeof v !== "number" || v <= 0) continue;
        if (/^\d+:\d+$/.test(k)) {
          cleanRanks[k] = v;
        } else {
          const rawName = k.startsWith("name:") ? k.slice(5) : k;
          const hit = nameIndex.get(rawName.trim().toLowerCase());
          if (hit) {
            cleanRanks[talentNodeKey(hit.tier, hit.col)] = Math.min(
              v,
              hit.maxRank,
            );
          }
        }
      }
    }
    const sum = sumTreeRanks(cleanRanks);
    const pts = Math.max(sum, matched?.points || 0);
    return {
      name: def.name,
      icon: matched?.icon || def.icon,
      points: pts,
      ranks: cleanRanks,
    };
  });

  let bestSpec = "";
  let bestPts = 0;
  for (const t of trees) {
    if (t.points > bestPts) {
      bestPts = t.points;
      bestSpec = t.name;
    }
  }

  const pointOrder = sanitizeTalentOrder(defs, trees, incoming?.pointOrder);
  const { legacyTrees, legacySummary, legacyOrder } = normalizeLegacyTrees(
    incoming?.legacyTrees,
    incoming?.legacyOrder,
  );

  return {
    specName: bestSpec || incoming?.specName || "",
    summary: trees.map((t) => String(t.points)).join(" / "),
    trees,
    pointOrder,
    legacySummary,
    legacyTrees,
    legacyOrder,
  };
}

/**
 * Formats a WoW talent description for a specific rank (1..maxRank) so the
 * WoW GameTooltip shows "Current Rank" and "Next Rank" just like in-game WoW.
 */
export function formatTalentRankText(
  desc: string,
  targetRank: number,
  maxRank: number,
): string {
  if (maxRank <= 1) return desc;
  const r = Math.max(1, Math.min(maxRank, targetRank));
  let replaced = false;

  // 1. Slash-separated rank arrays like "15/25/35%" or "1/2/3" or "12.5/25%"
  const slashExpanded = desc.replace(
    /(\d+(?:\.\d+)?(?:\s*\/\s*\d+(?:\.\d+)?)+)(%?)/g,
    (full, series: string, pct: string) => {
      const parts = series.split("/").map((s) => s.trim());
      if (parts.length === maxRank) {
        replaced = true;
        return `${parts[r - 1]}${pct}`;
      }
      return full;
    },
  );
  if (replaced) return slashExpanded;

  // 2. Linear "by X% per rank" or "by X per rank"
  const perRankExpanded = desc.replace(
    /(\d+(?:\.\d+)?)(%?)\s+per\s+rank/gi,
    (_full, baseStr: string, pct: string) => {
      const base = parseFloat(baseStr);
      if (!Number.isFinite(base)) return _full;
      const val = Math.round(base * r * 100) / 100;
      replaced = true;
      return `${val}${pct}`;
    },
  );
  if (replaced) return perRankExpanded;

  return desc;
}

export function canIncrementTalent(
  treeDef: TalentTreeDef,
  ranks: Record<string, number>,
  node: TalentNodeDef,
  remainingTotalPoints: number,
): boolean {
  if (node.unknown) return false;
  if (remainingTotalPoints <= 0) return false;
  const key = talentNodeKey(node.tier, node.col);
  const cur = ranks[key] || 0;
  if (cur >= node.maxRank) return false;
  const treePts = sumTreeRanks(ranks);
  if (treePts < node.tier * 5) return false;
  if (node.req) {
    const reqNode = treeDef.nodes.find(
      (n) => talentNodeKey(n.tier, n.col) === node.req,
    );
    if (reqNode && (ranks[node.req] || 0) < reqNode.maxRank) {
      return false;
    }
  }
  return true;
}

export function canDecrementTalent(
  treeDef: TalentTreeDef,
  ranks: Record<string, number>,
  node: TalentNodeDef,
): boolean {
  const key = talentNodeKey(node.tier, node.col);
  const cur = ranks[key] || 0;
  if (cur <= 0) return false;

  // Cannot remove point if a dependent talent has points allocated
  for (const other of treeDef.nodes) {
    if (other.req === key && (ranks[talentNodeKey(other.tier, other.col)] || 0) > 0) {
      return false;
    }
  }

  // Simulate removing 1 point and ensure every higher tier with spent points still satisfies `tier * 5` below it
  const nextRanks = { ...ranks, [key]: cur - 1 };
  let highestActiveTier = 0;
  for (const nDef of treeDef.nodes) {
    if ((nextRanks[talentNodeKey(nDef.tier, nDef.col)] || 0) > 0) {
      if (nDef.tier > highestActiveTier) highestActiveTier = nDef.tier;
    }
  }
  for (let t = 1; t <= highestActiveTier; t++) {
    let ptsBelow = 0;
    for (const nDef of treeDef.nodes) {
      if (nDef.tier < t) {
        ptsBelow += nextRanks[talentNodeKey(nDef.tier, nDef.col)] || 0;
      }
    }
    if (ptsBelow < t * 5) return false;
  }
  return true;
}

// ============================================================================
// Live Paperdoll Gear + Enchant Stat Calculator
// ============================================================================

const BASE_CLASS_STATS_60: Record<
  string,
  {
    str: number;
    agi: number;
    sta: number;
    int: number;
    spi: number;
    baseHp: number;
    baseMana: number;
  }
> = {
  Warrior: { str: 120, agi: 80, sta: 110, int: 30, spi: 45, baseHp: 1689, baseMana: 100 },
  Paladin: { str: 105, agi: 65, sta: 100, int: 70, spi: 75, baseHp: 1381, baseMana: 1512 },
  Hunter: { str: 55, agi: 125, sta: 90, int: 65, spi: 70, baseHp: 1467, baseMana: 1720 },
  Rogue: { str: 80, agi: 130, sta: 75, int: 35, spi: 50, baseHp: 1523, baseMana: 100 },
  Priest: { str: 35, agi: 40, sta: 50, int: 120, spi: 125, baseHp: 1387, baseMana: 1436 },
  Shaman: { str: 85, agi: 55, sta: 95, int: 90, spi: 100, baseHp: 1280, baseMana: 1520 },
  Mage: { str: 30, agi: 35, sta: 45, int: 125, spi: 120, baseHp: 1360, baseMana: 1273 },
  Warlock: { str: 45, agi: 50, sta: 65, int: 110, spi: 115, baseHp: 1414, baseMana: 1373 },
  Druid: { str: 65, agi: 60, sta: 70, int: 100, spi: 110, baseHp: 1483, baseMana: 1244 },
};

export function computeAverageItemLevel(equipment: ArmoryEquippedItem[]): number {
  const valid = equipment.filter(
    (e) => e.slot !== 4 && e.slot !== 19 && e.itemLevel > 0,
  );
  if (valid.length === 0) return 0;
  const total = valid.reduce((acc, item) => acc + item.itemLevel, 0);
  return Math.round(total / valid.length);
}

export function computePlannerStats(params: {
  className: string;
  level: number;
  equipment: ArmoryEquippedItem[];
  talents?: ArmoryTalentsPayload | null;
}): ArmoryStatsPayload {
  const clsMeta =
    ARMORY_CLASSES.find(
      (c) => c.name.toLowerCase() === params.className.toLowerCase(),
    ) || ARMORY_CLASSES[0];
  const base = BASE_CLASS_STATS_60[clsMeta.name] || {
    str: 90,
    agi: 90,
    sta: 95,
    int: 85,
    spi: 80,
    baseHp: 1500,
    baseMana: 1400,
  };
  const lvScale = Math.max(0.2, Math.min(2.2, (params.level || 60) / 60));

  let strength = Math.round(base.str * lvScale);
  let agility = Math.round(base.agi * lvScale);
  let stamina = Math.round(base.sta * lvScale);
  let intellect = Math.round(base.int * lvScale);
  let spirit = Math.round(base.spi * lvScale);
  let armor = 0;
  let bonusAp = 0;
  let spellPower = 0;
  let healingPower = 0;
  let critPct = 5.0;
  let spellCritPct = 4.0;
  let hitPct = 0;
  let hastePct = 0;
  let mp5 = 0;
  let defense = Math.max(5, (params.level || 60) * 5);
  let dodgePct = 4.0;
  let parryPct = 5.0;
  let blockPct = 5.0;

  const parseStatLine = (rawLine: string) => {
    const line = rawLine.trim();
    if (!line || line.startsWith("(") || /^\(\d+\)\s*Set:/i.test(line)) return;

    let m: RegExpMatchArray | null;
    if ((m = line.match(/^(\d[\d,]*)\s+Armor$/i))) {
      armor += parseInt(m[1].replace(/,/g, ""), 10) || 0;
      return;
    }
    if ((m = line.match(/^\+?(\d+)\s+All\s+Stats$/i))) {
      const v = parseInt(m[1], 10) || 0;
      strength += v;
      agility += v;
      stamina += v;
      intellect += v;
      spirit += v;
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Strength$/i))) {
      strength += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Agility$/i))) {
      agility += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Stamina$/i))) {
      stamina += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Intellect$/i))) {
      intellect += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Spirit$/i))) {
      spirit += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/\+(\d+)\s+Attack\s+Power/i))) {
      bonusAp += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/Increases\s+attack\s+power\s+by\s+(\d+)/i))) {
      bonusAp += parseInt(m[1], 10) || 0;
      return;
    }
    if (
      (m = line.match(
        /damage\s+and\s+healing\s+done\s+by\s+magical\s+spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      )) ||
      (m = line.match(/\+(\d+)\s+Spell\s+(?:Power|Damage)/i)) ||
      (m = line.match(/Increases\s+spell\s+power\s+by\s+(\d+)/i))
    ) {
      const v = parseInt(m[1], 10) || 0;
      spellPower += v;
      healingPower += v;
      return;
    }
    if (
      (m = line.match(
        /damage\s+done\s+by\s+(?:Frost|Fire|Shadow|Nature|Arcane|Holy)\s+spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      ))
    ) {
      spellPower += parseInt(m[1], 10) || 0;
      return;
    }
    if (
      (m = line.match(
        /healing\s+done\s+by\s+(?:magical\s+)?spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      )) ||
      (m = line.match(/\+(\d+)\s+Healing/i))
    ) {
      healingPower += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/chance\s+to\s+hit\s+(?:with\s+spells\s+)?by\s+(\d+(?:\.\d+)?)%/i))) {
      hitPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/critical\s+strike\s+with\s+spells\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      spellCritPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/critical\s+strike\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      critPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/Restores\s+(\d+)\s+mana\s+per\s+5\s+sec/i)) || (m = line.match(/\+(\d+)\s+MP5/i))) {
      mp5 += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/Defense\s+\+(\d+)/i))) {
      defense += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/dodge\s+an\s+attack\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      dodgePct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/parry\s+an\s+attack\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      parryPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/block\s+attacks\s+with\s+a\s+shield\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      blockPct += parseFloat(m[1]) || 0;
    }
  };

  for (const item of params.equipment) {
    for (const ln of item.tooltipLines || []) {
      parseStatLine(ln);
    }
    if (item.enchantText) {
      parseStatLine(item.enchantText);
    }
  }

  armor += agility * 2;
  critPct = Math.round((critPct + agility / 29) * 100) / 100;
  spellCritPct = Math.round((spellCritPct + intellect / 59.5) * 100) / 100;
  dodgePct = Math.round((dodgePct + agility / 20) * 100) / 100;

  const strApMult =
    clsMeta.name === "Warrior" || clsMeta.name === "Paladin" || clsMeta.name === "Shaman" || clsMeta.name === "Druid"
      ? 2
      : 1;
  const agiApMult =
    clsMeta.name === "Rogue" || clsMeta.name === "Hunter" ? 1 : 0;
  const attackPower = Math.max(0, strength * strApMult + agility * agiApMult + bonusAp);

  const health = Math.round(base.baseHp * lvScale + Math.max(0, stamina - 20) * 10 + 20);
  const power =
    clsMeta.powerType === "Rage" || clsMeta.powerType === "Energy" || clsMeta.powerType === "Runic Power"
      ? 100
      : Math.round(base.baseMana * lvScale + Math.max(0, intellect - 20) * 15 + 20);

  return {
    health,
    power,
    powerType: clsMeta.powerType,
    armor,
    strength,
    agility,
    stamina,
    intellect,
    spirit,
    attackPower,
    spellPower,
    healingPower,
    critPct,
    spellCritPct,
    hitPct: Math.round(hitPct * 100) / 100,
    hastePct,
    mp5,
    defense,
    dodgePct,
    parryPct,
    blockPct,
  };
}

// ============================================================================
// Lightweight Stat-Weight Profiles & Item Upgrade Scoring (Pawn-style, Editable)
// ============================================================================

export type StatWeightKey =
  | "strength"
  | "agility"
  | "stamina"
  | "intellect"
  | "spirit"
  | "attackPower"
  | "spellPower"
  | "healingPower"
  | "hitPct"
  | "critPct"
  | "spellCritPct"
  | "mp5"
  | "defense"
  | "dodgePct"
  | "parryPct"
  | "blockPct"
  | "armor";

export type StatWeightsMap = Record<StatWeightKey, number>;

export interface StatWeightProfile {
  id: string;
  className: string;
  label: string;
  weights: StatWeightsMap;
}

export const STAT_WEIGHT_LABELS: { key: StatWeightKey; label: string; short: string }[] = [
  { key: "strength", label: "Strength", short: "STR" },
  { key: "agility", label: "Agility", short: "AGI" },
  { key: "stamina", label: "Stamina", short: "STA" },
  { key: "intellect", label: "Intellect", short: "INT" },
  { key: "spirit", label: "Spirit", short: "SPI" },
  { key: "attackPower", label: "Attack Power", short: "AP" },
  { key: "spellPower", label: "Spell Power", short: "SP" },
  { key: "healingPower", label: "+Healing", short: "HEAL" },
  { key: "hitPct", label: "Hit %", short: "HIT%" },
  { key: "critPct", label: "Melee Crit %", short: "CRIT%" },
  { key: "spellCritPct", label: "Spell Crit %", short: "SCRIT%" },
  { key: "mp5", label: "MP5", short: "MP5" },
  { key: "defense", label: "Defense", short: "DEF" },
  { key: "dodgePct", label: "Dodge %", short: "DODGE%" },
  { key: "parryPct", label: "Parry %", short: "PARRY%" },
  { key: "blockPct", label: "Block %", short: "BLK%" },
  { key: "armor", label: "Armor", short: "ARM" },
];

export function emptyStatWeights(): StatWeightsMap {
  return {
    strength: 0,
    agility: 0,
    stamina: 0,
    intellect: 0,
    spirit: 0,
    attackPower: 0,
    spellPower: 0,
    healingPower: 0,
    hitPct: 0,
    critPct: 0,
    spellCritPct: 0,
    mp5: 0,
    defense: 0,
    dodgePct: 0,
    parryPct: 0,
    blockPct: 0,
    armor: 0,
  };
}

function w(partial: Partial<StatWeightsMap>): StatWeightsMap {
  return { ...emptyStatWeights(), ...partial };
}

export const DEFAULT_STAT_WEIGHT_PROFILES: StatWeightProfile[] = [
  { id: "warrior_fury", className: "Warrior", label: "Fury / Arms DPS", weights: w({ strength: 2.0, agility: 1.1, attackPower: 1.0, critPct: 24, hitPct: 22, stamina: 0.3 }) },
  { id: "warrior_prot", className: "Warrior", label: "Protection Tank", weights: w({ stamina: 2.2, defense: 2.4, dodgePct: 16, parryPct: 18, blockPct: 10, strength: 1.0, agility: 1.4, hitPct: 14, armor: 0.08 }) },
  { id: "paladin_holy", className: "Paladin", label: "Holy Healer", weights: w({ healingPower: 1.0, spellPower: 0.35, intellect: 1.2, mp5: 3.4, spellCritPct: 16, stamina: 0.25 }) },
  { id: "paladin_ret", className: "Paladin", label: "Retribution DPS", weights: w({ strength: 2.0, agility: 0.9, attackPower: 1.0, critPct: 20, hitPct: 18, spellPower: 0.5, intellect: 0.4 }) },
  { id: "paladin_prot", className: "Paladin", label: "Protection Tank", weights: w({ stamina: 2.2, defense: 2.0, spellPower: 0.9, blockPct: 10, dodgePct: 14, parryPct: 14, armor: 0.08 }) },
  { id: "hunter_dps", className: "Hunter", label: "Marks / BM DPS", weights: w({ agility: 2.5, attackPower: 1.0, critPct: 26, hitPct: 24, intellect: 0.4, mp5: 0.8, stamina: 0.2 }) },
  { id: "rogue_dps", className: "Rogue", label: "Combat / Assassination", weights: w({ agility: 2.1, strength: 1.0, attackPower: 1.0, critPct: 24, hitPct: 26, stamina: 0.2 }) },
  { id: "priest_holy", className: "Priest", label: "Holy / Disc Healer", weights: w({ healingPower: 1.0, intellect: 1.1, spirit: 1.2, mp5: 3.6, spellCritPct: 11, stamina: 0.25 }) },
  { id: "priest_shadow", className: "Priest", label: "Shadow DPS", weights: w({ spellPower: 1.0, spellCritPct: 9, hitPct: 16, intellect: 0.6, spirit: 0.3, mp5: 1.2, stamina: 0.2 }) },
  { id: "shaman_ele", className: "Shaman", label: "Elemental DPS", weights: w({ spellPower: 1.0, spellCritPct: 13, hitPct: 17, intellect: 0.65, mp5: 1.4, stamina: 0.2 }) },
  { id: "shaman_enh", className: "Shaman", label: "Enhancement DPS", weights: w({ strength: 2.0, agility: 1.1, attackPower: 1.0, critPct: 21, hitPct: 20, spellPower: 0.35 }) },
  { id: "shaman_resto", className: "Shaman", label: "Restoration Healer", weights: w({ healingPower: 1.0, mp5: 3.8, intellect: 1.0, spellCritPct: 12, spirit: 0.5, stamina: 0.25 }) },
  { id: "mage_dps", className: "Mage", label: "Fire / Frost DPS", weights: w({ spellPower: 1.0, spellCritPct: 14, hitPct: 18, intellect: 0.55, spirit: 0.15, mp5: 0.8, stamina: 0.15 }) },
  { id: "warlock_dps", className: "Warlock", label: "Affliction / Destro", weights: w({ spellPower: 1.0, spellCritPct: 11, hitPct: 16, intellect: 0.45, stamina: 0.4, spirit: 0.1 }) },
  { id: "druid_feral", className: "Druid", label: "Feral Cat / Bear", weights: w({ strength: 2.0, agility: 2.0, attackPower: 1.0, critPct: 20, hitPct: 18, stamina: 1.1, armor: 0.05 }) },
  { id: "druid_balance", className: "Druid", label: "Balance DPS", weights: w({ spellPower: 1.0, spellCritPct: 13, hitPct: 16, intellect: 0.6, mp5: 1.5 }) },
  { id: "druid_resto", className: "Druid", label: "Restoration Healer", weights: w({ healingPower: 1.0, mp5: 3.5, spirit: 1.1, intellect: 0.9, spellCritPct: 8, stamina: 0.2 }) },
];

const CUSTOM_WEIGHTS_STORAGE_KEY = "lf_armory_stat_weights_v1";

export function loadSavedStatWeights(profileId: string): StatWeightsMap | null {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") {
    return null;
  }
  try {
    const raw = window.localStorage.getItem(CUSTOM_WEIGHTS_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Record<string, Partial<StatWeightsMap>>;
    if (!parsed?.[profileId]) return null;
    return { ...emptyStatWeights(), ...parsed[profileId] };
  } catch {
    return null;
  }
}

export function saveCustomStatWeights(profileId: string, weights: StatWeightsMap) {
  if (typeof window === "undefined" || typeof window.localStorage === "undefined") {
    return;
  }
  try {
    const raw = window.localStorage.getItem(CUSTOM_WEIGHTS_STORAGE_KEY);
    const parsed = raw ? (JSON.parse(raw) as Record<string, StatWeightsMap>) : {};
    parsed[profileId] = weights;
    window.localStorage.setItem(CUSTOM_WEIGHTS_STORAGE_KEY, JSON.stringify(parsed));
  } catch {
    // ignore storage quota errors
  }
}

export function parseItemTooltipStats(
  tooltipLines: string[] = [],
  enchantText = "",
): StatWeightsMap {
  const s = emptyStatWeights();
  const scan = (rawLine: string) => {
    const line = rawLine.trim();
    if (!line || line.startsWith("(") || /^\(\d+\)\s*Set:/i.test(line)) return;
    let m: RegExpMatchArray | null;
    if ((m = line.match(/^(\d[\d,]*)\s+Armor$/i))) {
      s.armor += parseInt(m[1].replace(/,/g, ""), 10) || 0;
      return;
    }
    if ((m = line.match(/^\+?(\d+)\s+All\s+Stats$/i))) {
      const v = parseInt(m[1], 10) || 0;
      s.strength += v;
      s.agility += v;
      s.stamina += v;
      s.intellect += v;
      s.spirit += v;
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Strength$/i))) {
      s.strength += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Agility$/i))) {
      s.agility += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Stamina$/i))) {
      s.stamina += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Intellect$/i))) {
      s.intellect += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if ((m = line.match(/^[+-]?(\d+)\s+Spirit$/i))) {
      s.spirit += (line.startsWith("-") ? -1 : 1) * (parseInt(m[1], 10) || 0);
      return;
    }
    if (
      (m = line.match(/\+(\d+)\s+Attack\s+Power/i)) ||
      (m = line.match(/Increases\s+attack\s+power\s+by\s+(\d+)/i))
    ) {
      s.attackPower += parseInt(m[1], 10) || 0;
      return;
    }
    if (
      (m = line.match(
        /damage\s+and\s+healing\s+done\s+by\s+magical\s+spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      )) ||
      (m = line.match(/\+(\d+)\s+Spell\s+(?:Power|Damage)/i)) ||
      (m = line.match(/Increases\s+spell\s+power\s+by\s+(\d+)/i))
    ) {
      const v = parseInt(m[1], 10) || 0;
      s.spellPower += v;
      s.healingPower += v;
      return;
    }
    if (
      (m = line.match(
        /damage\s+done\s+by\s+(?:Frost|Fire|Shadow|Nature|Arcane|Holy)\s+spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      ))
    ) {
      s.spellPower += parseInt(m[1], 10) || 0;
      return;
    }
    if (
      (m = line.match(
        /healing\s+done\s+by\s+(?:magical\s+)?spells\s+and\s+effects\s+by\s+up\s+to\s+(\d+)/i,
      )) ||
      (m = line.match(/\+(\d+)\s+Healing/i))
    ) {
      s.healingPower += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/chance\s+to\s+hit\s+(?:with\s+spells\s+)?by\s+(\d+(?:\.\d+)?)%/i))) {
      s.hitPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/critical\s+strike\s+with\s+spells\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      s.spellCritPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/critical\s+strike\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      s.critPct += parseFloat(m[1]) || 0;
      return;
    }
    if (
      (m = line.match(/Restores\s+(\d+)\s+mana\s+per\s+5\s+sec/i)) ||
      (m = line.match(/\+(\d+)\s+MP5/i))
    ) {
      s.mp5 += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/Defense\s+\+(\d+)/i))) {
      s.defense += parseInt(m[1], 10) || 0;
      return;
    }
    if ((m = line.match(/dodge\s+an\s+attack\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      s.dodgePct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/parry\s+an\s+attack\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      s.parryPct += parseFloat(m[1]) || 0;
      return;
    }
    if ((m = line.match(/block\s+attacks\s+with\s+a\s+shield\s+by\s+(\d+(?:\.\d+)?)%/i))) {
      s.blockPct += parseFloat(m[1]) || 0;
    }
  };
  for (const ln of tooltipLines) scan(ln);
  if (enchantText) scan(enchantText);
  return s;
}

export function scoreItemWithWeights(
  stats: StatWeightsMap,
  weights: StatWeightsMap,
): number {
  let score = 0;
  for (const { key } of STAT_WEIGHT_LABELS) {
    const val = stats[key] || 0;
    const wt = weights[key] || 0;
    if (val !== 0 && wt !== 0) {
      score += val * wt;
    }
  }
  return Math.round(score * 10) / 10;
}

export function diffArmoryStats(
  current: ArmoryStatsPayload,
  target: ArmoryStatsPayload,
): { label: string; delta: number; suffix: string }[] {
  const fields: { key: keyof ArmoryStatsPayload; label: string; suffix: string }[] = [
    { key: "health", label: "Health", suffix: "" },
    { key: "strength", label: "Strength", suffix: "" },
    { key: "agility", label: "Agility", suffix: "" },
    { key: "stamina", label: "Stamina", suffix: "" },
    { key: "intellect", label: "Intellect", suffix: "" },
    { key: "spirit", label: "Spirit", suffix: "" },
    { key: "attackPower", label: "Attack Power", suffix: "" },
    { key: "spellPower", label: "Spell Power", suffix: "" },
    { key: "healingPower", label: "+Healing", suffix: "" },
    { key: "critPct", label: "Melee Crit", suffix: "%" },
    { key: "spellCritPct", label: "Spell Crit", suffix: "%" },
    { key: "hitPct", label: "Hit", suffix: "%" },
    { key: "mp5", label: "MP5", suffix: "" },
    { key: "defense", label: "Defense", suffix: "" },
    { key: "dodgePct", label: "Dodge", suffix: "%" },
    { key: "armor", label: "Armor", suffix: "" },
  ];
  const out: { label: string; delta: number; suffix: string }[] = [];
  for (const f of fields) {
    const a = Number(current[f.key] ?? 0);
    const b = Number(target[f.key] ?? 0);
    const d = Math.round((b - a) * 10) / 10;
    if (Math.abs(d) >= 0.1) {
      out.push({ label: f.label, delta: d, suffix: f.suffix });
    }
  }
  return out;
}
