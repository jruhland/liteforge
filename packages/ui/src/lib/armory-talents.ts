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
// Client-verified from WoW Forever build 1.60.1.71427 (all 9 Classic classes, 27 trees, 467 talents).
  Warrior: [
    {
      name: "Arms",
      icon: "ability_rogue_eviscerate",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Improved Heroic Strike", "ability_rogue_ambush", 3, "Reduces the cost of your Heroic Strike ability by 1/2/3 Rage."),
        n(0, 1, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1/2/3/4/5%."),
        n(0, 2, "Improved Rend", "ability_gouge", 3, "Increases the Bleed damage done by your Rend ability by 12/23/35%."),
        n(1, 0, "Improved Charge", "ability_warrior_charge", 2, "Increases the Rage generated by your Charge ability by 3/6."),
        n(1, 1, "Improved Tactical Mastery", "spell_nature_enchantarmor", 3, "Tactical Mastery lets you retain up to an additional 5/10/15 Rage when you change stances."),
        n(1, 3, "Improved Overpower", "inv_sword_05", 2, "Increases the critical strike chance of your Overpower ability by 25/50%."),
        n(2, 1, "Anger Management", "spell_holy_blessingofstamina", 1, "Generates 1 Rage every 3 sec while in combat, and reduces Rage loss while out of combat by 30%.", "1:1"),
        n(2, 2, "Deep Wounds", "ability_backstab", 3, "Your critical strikes cause your opponent to Bleed, dealing 20/40/60% of your melee weapon's average damage over 12 sec.", "0:2"),
        n(3, 0, "Spearing Strike", "inv_spear_01", 1, "Melee Range · Instant · 15 sec cooldown. A brutal attack that generates 15 Rage and deals 75% weapon damage. Deals an additional 75% weapon damage against Giants, Dragonkin, mounted targets, and targets with an active Physical damage Absorb effect. Mounted targets are dismounted."),
        n(3, 1, "Two-Handed Weapon Specialization", "inv_axe_09", 3, "Increases the damage you deal with two-handed melee weapons by 2/4/6%."),
        n(3, 2, "Impale", "ability_searingarrow", 2, "Increases the critical strike damage bonus of your abilities by 10/20%.", "2:2"),
        n(4, 0, "Bloodthrill", "inv_sword_01", 2, "Grants your Main Hand melee attacks against enemies afflicted by your Rend a 10/20% chance to allow an activation of Overpower."),
        n(4, 1, "Sweeping Strikes", "ability_rogue_slicedice", 1, "30 Rage · Instant · 30 sec cooldown. Your next 5 melee attacks strike an additional nearby opponent."),
        n(4, 2, "Weaponmaster", "garrison_weaponupgrade", 5, "Gives your melee weapon attacks a benefit depending on the weapon.\\n\\n Axe/Polearm: Increases your\\n critical strike chance by 1/2/3/4/5%.\\n\\n Mace/Staff: Your attacks ignore\\n 3/6/9/12/15% of your target's armor.\\n\\n Sword: Your successful melee\\n attacks have a 1/2/3/4/5% chance to\\n trigger an extra attack on the\\n target."),
        n(5, 0, "Improved Slam", "ability_warrior_decisivestrike", 2, "Reduces the cooldown of your Slam ability by 2.5/5 sec, the cast time and global cooldown by 0.25/0.5 sec, and Slam no longer interrupts or delays your melee swing."),
        n(5, 2, "Improved Hamstring", "ability_shockwave", 3, "Gives your Hamstring ability a 5/10/15% chance to immobilize the target for 5 sec."),
        n(6, 1, "Mortal Strike", "ability_warrior_savageblow", 1, "30 Rage · Melee Range · Instant · 6 sec cooldown. A vicious strike that deals 150% weapon damage plus 85 and wounds the target, reducing the effectiveness of any healing by 50% for 10 sec.", "4:1"),
      ],
    },
    {
      name: "Fury",
      icon: "ability_warrior_innerrage",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Booming Voice", "spell_nature_purge", 5, "Increases the area of effect of your Shouts by 10/20/30/40/50% and reduces the Rage cost by of your Shouts and Howls by 5/10/15/20/25%."),
        n(0, 2, "Cruelty", "ability_rogue_eviscerate", 5, "Improves your chance to get a critical strike with melee attacks by 1/2/3/4/5%."),
        n(1, 1, "Lingering Rage", "ability_warrior_secondwind", 5, "Increases the time before your Rage begins to decay after leaving combat by 2/4/6/8/10 sec."),
        n(1, 2, "Unbridled Wrath", "spell_nature_stoneclawtotem", 5, "Gives you a 12/24/36/48/60% chance to generate 1 additional Rage when you deal melee damage with a weapon."),
        n(2, 0, "Furious Precision", "ability_warrior_incite", 3, "Increases your chance to hit with off-hand attacks by 4/7/10%."),
        n(2, 1, "Piercing Howl", "spell_shadow_deathscream", 1, "10 Rage · Instant. Causes all enemies within 10 yds to be Dazed, reducing movement speed by 50% for 6 sec."),
        n(2, 2, "Blood Craze", "spell_shadow_summonimp", 3, "Regenerates 1/2/3% of your total Health over 6 sec after being the victim of a critical strike or suffering more than 20% of your maximum Health from a single attack."),
        n(2, 3, "Enrage", "spell_shadow_unholyfrenzy", 5, "Gives you a 30% chance to deal 2/4/6/8/10% increased Physical damage after being the victim of any damaging attack, and a 100% chance to deal 5/10/15/20/25% increased Physical damage after being the victim of a Critical Strike. Lasts 12 sec."),
        n(3, 0, "Dual Wield Specialization", "ability_dualwield", 5, "Increases the damage done by your off-hand weapon by 5/10/15/20/25% and the Rage generated by your off-hand attacks by 10/20/30/40/50%."),
        n(3, 1, "Reckless Swings", "ability_warrior_bloodfrenzy", 1, "25% of base power · Instant · 15 sec cooldown. Your next 4 melee attacks generate 5 additional Rage. Lasts 8 sec."),
        n(3, 3, "Improved Execute", "inv_sword_48", 2, "Reduces the Rage cost of your Execute ability by 3/5."),
        n(4, 0, "Improved Berserker Rage", "spell_nature_ancestralguardian", 2, "Your Berserker Rage ability will instantly generate 5/10 Rage and has a 50/100% chance to remove all movement impairing effects when activated."),
        n(4, 1, "Death Wish", "spell_shadow_deathpact", 1, "10 Rage · Instant · 3 min cooldown. When activated, increases your Physical damage done by 20% and makes you immune to Fear effects, but increases all damage you take by 5%. Lasts 30 sec."),
        n(4, 2, "Gore Drinker", "racial_troll_berserk", 2, "Your Enrage, Berserker Rage, Bloodrage, Death Wish, Reckless Swings, and Bloodthirst abilities cause your next 3 melee attacks to restore 0.5/1% of your maximum Health.", "2:2"),
        n(4, 3, "Improved Intercept", "ability_rogue_sprint", 2, "Reduces the cooldown of your Intercept ability by 5/10 sec."),
        n(5, 0, "Improved Whirlwind", "ability_whirlwind", 2, "Reduces the cooldown of your Whirlwind ability by 1/2 sec and increases the damage it deals to the closest enemy by 15/30%."),
        n(5, 2, "Flurry", "ability_ghoulfrenzy", 3, "Increases your melee attack speed by 10/20/30% for your next 3 swings after dealing a melee critical strike."),
        n(6, 1, "Bloodthirst", "spell_nature_bloodlust", 1, "30 Rage · Melee Range · Instant · 6 sec cooldown. Instantly attack the target causing damage equal to 45% of your Attack Power plus 30 and increasing your movement speed by 10% for 10 sec.", "4:1"),
      ],
    },
    {
      name: "Protection",
      icon: "inv_shield_06",
      role: "Tank",
      nodes: [
        n(0, 0, "Improved Bloodrage", "ability_racial_bloodrage", 2, "Increases all the Rage generated by your Bloodrage ability by 25/50%."),
        n(0, 1, "Shield Specialization", "inv_shield_06", 5, "Increases your chance to Block attacks with your shield by 1/2/3/4/5% and grants you a 20/40/60/80/100% chance to generate 5 Rage when you Block."),
        n(0, 2, "Iron Will", "spell_magic_magearmor", 3, "Reduces the duration of Stun and Fear effects inflicted on you by 5/10/15%."),
        n(1, 0, "Anticipation", "spell_nature_mirrorimage", 5, "Increases your Defense Skill by 4/8/12/16/20."),
        n(1, 2, "Improved Revenge", "ability_warrior_revenge", 3, "Increases damage dealt by your Revenge ability by 20/40/60%."),
        n(1, 3, "Improved Thunder Clap", "ability_thunderclap", 3, "Reduces the Rage cost of your Thunder Clap ability by 2/4/6."),
        n(2, 0, "Last Stand", "spell_holy_ashestoashes", 1, "Instant · 3 min cooldown. When activated, this ability temporarily grants you 30% of your maximum health for 20 sec. After the effect expires, the health is lost."),
        n(2, 1, "Master of Defense", "ability_warrior_shieldguard", 2, "Grants you a 50/100% chance to generate 5 Rage when you Dodge or Parry while a shield is equipped.", "0:1"),
        n(2, 2, "Improved Disarm", "ability_warrior_disarm", 3, "Reduces the cooldown of your Disarm ability by 7/13/20 secs."),
        n(2, 3, "Defiance", "ability_warrior_innerrage", 3, "Increases all threat generated in Defensive stance by an additional 7/13/20% while a shield is equipped."),
        n(3, 0, "Improved Sunder Armor", "ability_warrior_sunder", 3, "Reduces the Rage cost of your Sunder Armor ability by 1/2/3."),
        n(3, 1, "Vanguard", "ability_warrior_shieldcharge", 1, "Your Charge ability is now usable while in Defensive Stance."),
        n(3, 2, "Improved Shield Bash", "ability_warrior_shieldbash", 2, "Gives your Shield Bash ability a 50/100% chance to Silence the target for 3 sec."),
        n(4, 0, "Improved Shield Wall", "ability_warrior_shieldwall", 2, "Reduces the cooldown of your Shield Wall ability by 5.5/11 min."),
        n(4, 1, "Concussion Blow", "ability_thunderbolt", 1, "10 Rage · Melee Range · Instant · 45 sec cooldown. Stuns the target for 5 sec."),
        n(4, 2, "Focused Rage", "ability_warrior_focusedrage", 3, "Reduces the Rage cost of your offensive abilities by 1/2/3."),
        n(5, 2, "Bastion", "inv_shield_04", 5, "Increases all damage you deal by 2/4/6/8/10% while a shield is equipped."),
        n(6, 1, "Shield Slam", "inv_shield_05", 1, "20 Rage · Melee Range · Instant · 6 sec cooldown. Slam the target with your shield, causing 421 to 439 damage, increased by your Block Value, and has a 50% chance of dispelling 1 magic effect on the target. Causes a very high amount of threat.", "4:1"),
      ],
    },
  ],

  Paladin: [
    {
      name: "Holy",
      icon: "spell_holy_holybolt",
      role: "Healer",
      nodes: [
        n(0, 1, "Spiritual Focus", "spell_arcane_blink", 5, "Gives your Flash of Light, Holy Light, and Light's Vigil spells a 14/28/42/56/70% chance to not lose casting time when you take damage."),
        n(0, 2, "Divine Strength", "ability_golemthunderclap", 5, "Increases your Strength by 2/4/6/8/10%."),
        n(1, 0, "Healing Light", "spell_holy_holybolt", 3, "Increases the amount healed by your Holy Light, Flash of Light, and Holy Shock spells by 4/8/12%."),
        n(1, 1, "Reverence", "spell_holy_divineillumination", 2, "Allows 15/30% of your Mana regeneration to continue while casting."),
        n(1, 2, "Improved Seals", "ability_thunderbolt", 5, "Increases the damage done by your Seals and Judgements by 3/6/9/12/15%."),
        n(1, 3, "Purifying Power", "spell_holy_purifyingpower", 2, "Reduces the mana cost of your Cleanse and Purify spells by 10/20% and reduces the cooldown of your Exorcism and Holy Wrath spells by 17/33%."),
        n(2, 0, "Divine Favor", "spell_holy_heal", 1, "4% of base mana · Instant · 2 min cooldown. When activated, gives your next Flash of Light, Holy Light, or Holy Shock spell a 100% critical effect chance."),
        n(2, 1, "Illumination", "spell_holy_greaterheal", 5, "After getting a critical effect from your Flash of Light, Holy Light, Light's Vigil, or Holy Shock heal spell you have a 20/40/60/80/100% chance to gain Mana equal to 70% of the base cost of the spell.", "1:1"),
        n(2, 2, "Holy Conduit", "spell_holy_devineaegis", 2, "Reduces the mana cost of your Consecration, Holy Wrath, Exorcism, and Hammer of Wrath spells by 20/40%."),
        n(3, 0, "Divine Precision", "spell_holy_mindsooth", 2, "Improves your chance to hit with Holy spells by 4/8%, and reduces the duration of Silence effects on you by 10/20%."),
        n(3, 1, "Infusion of Light", "ability_paladin_infusionoflight", 2, "Your Holy Shock and Flash of Light critical hits reduce the cast time of your Holy Light by 0.5/1 sec for 15 sec."),
        n(3, 2, "Oath of Light", "spell_holy_greaterblessingoflight", 1, "8% of base mana · 40 yd range · Instant. Swear an Oath to protect target ally for 1 hour, increasing the healing of your Holy Light on them by up to 600, your Flash of Light by up to 350, and your Holy Shock by up to 600. Only one Oath of Light may be sworn by the Paladin at any one time."),
        n(4, 0, "Consecrated Ground", "spell_holy_innerfire", 2, "Gives your Holy spells 5/10% increased damage against the first 4 enemies that enter your Consecration."),
        n(4, 1, "Holy Shock", "spell_holy_searinglight", 1, "160 Mana · 20 yd range · Instant · 10 sec cooldown. Blasts the target with Holy energy, causing 129 to 139 Holy damage to an enemy, or 264 to 284 healing to an ally."),
        n(4, 2, "Boundless Light", "ability_paladin_sacredcleansing", 2, "Increases the critical strike chance of your Holy Shock spell by 15/30% when cast on allies not affected by your Oath of Light."),
        n(5, 2, "Holy Power", "spell_holy_power", 5, "Increases the critical strike healing bonus of your Holy spells by 10/20/30/40/50%."),
        n(6, 1, "Light's Vigil", "ability_paladin_judgementofthepure", 1, "585 Mana · 40 yd range · 1.5 sec cast · 6 sec cooldown. Applies Light's Vigil to a friendly target for 30 sec. The caster's next Holy Shock on the target incurs no cooldown and heals the target and their party for 325 to 344. Only one Vigil per Paladin may be active in each party.", "4:1"),
      ],
    },
    {
      name: "Protection",
      icon: "spell_holy_devotionaura",
      role: "Tank",
      nodes: [
        n(0, 1, "Divine Intellect", "spell_nature_sleep", 5, "Increases your total Intellect by 2/4/6/8/10%."),
        n(0, 2, "Redoubt", "ability_defend", 5, "Damaging melee attacks against you have a 10% chance to increase your chance to block by 6/12/18/24/30%. Lasts 10 sec or 5 blocks."),
        n(1, 0, "Precision", "ability_rogue_ambush", 3, "Improves your chance to hit by 1/2/3%."),
        n(1, 1, "Guardian's Favor", "spell_holy_sealofprotection", 2, "Reduces the cooldown of your Blessing of Protection by 1/2 min and increases the duration of your Blessing of Freedom by 3/6 sec."),
        n(1, 3, "Sacred Duty", "spell_holy_divineintervention", 2, "Reduces the cooldown of your Divine Shield, Divine Protection, and Templar's Bulwark spells by 30/60 sec, and reduces the duration of Forbearance by 5/10 sec."),
        n(2, 0, "Templar's Bulwark", "ability_paladin_shieldofthetemplar", 1, "110 Mana · Instant · 5 min cooldown. When activated, this ability grants you an absorb shield equal to 100% of your maximum health for 8 sec. Applies Forbearance for 1 min. Cannot be cast while Forbearance is active."),
        n(2, 1, "Improved Hammer of Justice", "spell_holy_sealofmight", 3, "Decreases the cooldown of your Hammer of Justice spell by 5/10/15 sec."),
        n(2, 2, "Shield Specialization", "inv_shield_06", 2, "Increases the amount of damage absorbed by your shield by 15/30%, and gives your blocks a 50/100% chance to restore 4% of your maximum Mana. May only occur once every 3 sec.", "0:2"),
        n(2, 3, "Toughness", "spell_holy_devotion", 5, "Increases your armor value from items by 2/4/6/8/10%."),
        n(3, 0, "Swift Judgement", "ability_paladin_judgementred", 1, "10 yd range · Instant · 1 min cooldown. Unleash the energy of a Seal spell upon an enemy. Does not consume the Seal. Refer to individual Seals for Judgement effect. Does not share a cooldown with your Judgement ability.", "2:0"),
        n(3, 1, "Improved Righteous Fury", "spell_holy_sealoffury", 3, "While Righteous Fury is active, all damage taken is reduced by 4/8/12%."),
        n(3, 2, "Anticipation", "spell_magic_lesserinvisibilty", 5, "Increases your Defense Skill by 4/8/12/16/20."),
        n(4, 0, "Stoicism", "spell_holy_stoicism", 2, "Reduces the duration of Stun and Charm effects on you by 10/20%."),
        n(4, 1, "Holy Shield", "spell_holy_blessingofprotection", 1, "100 Mana · Instant · 10 sec cooldown. Increases chance to block by 30% for 10 sec, and deals 62 Holy damage for each attack blocked while active. Damage caused by Holy Shield causes 20% additional threat. Each block expends a charge. 4 charges."),
        n(4, 2, "Reckoning", "spell_holy_blessingofstrength", 5, "Gives you a 8/16/24/32/40% chance after Blocking and a 20/40/60/80/100% chance after receiving a non-periodic critical strike to gain an extra attack. Stores up to 4 extra attacks. Cannot occur from Blocks more than once every 1.5 sec."),
        n(5, 2, "Iron Creed", "spell_holy_improvedresistanceauras", 3, "Increases the threat generated by your Holy Strike ability by 10/20/30%. While Righteous Fury is active, Holy Strike also reduces your damage taken by 2/4/6% for 6 sec."),
        n(6, 1, "Shieldsworn", "spell_holy_greaterblessingofsanctuary", 1, "Reduces the cooldown of your Holy Strike ability by 4 sec. Additionally, Holy Strike now strikes with your shield, triggering your active Holy Shield and Shield Specialization talents without consuming their charges or triggering their cooldowns, and allowing you to Block spells for 6 sec.", "4:1"),
      ],
    },
    {
      name: "Retribution",
      icon: "spell_holy_auraoflight",
      role: "Melee DPS",
      nodes: [
        n(0, 1, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1/2/3/4/5%."),
        n(0, 2, "Benediction", "spell_frost_windwalkon", 5, "Reduces the Mana cost of all instant cast spells and abilities by 2/4/6/8/10%."),
        n(1, 0, "Improved Judgement", "spell_holy_righteousfury", 2, "Decreases the cooldown of your Judgement ability by 1/2 sec."),
        n(1, 1, "Conviction", "spell_holy_retributionaura", 3, "Improves your chance to get a critical strike with all spells and attacks by 2/4/6%."),
        n(1, 2, "Sanctified Judgement", "ability_paladin_judgementblue", 3, "Gives your Judgement ability a 33/66/100% chance to return 20/40/60% of the Mana cost of the judged seal."),
        n(2, 0, "Vindication", "spell_holy_vindication", 3, "Gives the Paladin's damaging melee attacks a chance to reduce the target's Strength and Agility by 5% for 10 sec."),
        n(2, 1, "Unyielding Faith", "spell_holy_unyieldingfaith", 2, "Reduces the duration of Fear and Disorient effects on you by 15/30%."),
        n(2, 2, "Seal of Command", "ability_warrior_innerrage", 1, "65 Mana · Instant. Gives the Paladin a chance to deal additional Holy damage equal to 70% of normal weapon damage. Only one Seal can be active on the Paladin at any one time. Lasts 30 sec.\\n\\nUnleashing this Seal's energy will judge an enemy, instantly causing 74 Holy damage, 136 to 148 if the target is stunned or incapacitated."),
        n(2, 3, "Pursuit of Justice", "spell_holy_persuitofjustice", 2, "Increases movement speed and mounted movement speed by 8/15%. This does not stack with other movement speed increasing effects."),
        n(3, 0, "Eye for an Eye", "spell_holy_eyeforaneye", 2, "All critical strikes against you cause 5/10% of the damage taken to the attacker as well. The damage caused by Eye for an Eye will not exceed 50% of the Paladin's total health."),
        n(3, 1, "Sacred Arbiter", "inv_sword_08", 1, "Increases the damage of your Holy Strike ability by 20% and causes it to refresh all Judgement effects on the target."),
        n(3, 3, "Two-Handed Weapon Specialization", "inv_hammer_04", 3, "Increases the Physical and Holy damage you deal by 2/4/6%, and reduces all threat you generate by 7/14/20% while a two-handed melee weapon is equipped."),
        n(4, 0, "Turn Evil", "spell_holy_turnundead", 2, "Reduces the cast time of your Turn Undead spell by 0.5/1 sec, its cooldown by 5/10 sec, and allows it to affect Demons."),
        n(4, 1, "Repentance", "spell_holy_prayerofhealing", 1, "60 Mana · 20 yd range · Instant · 1 min cooldown. Puts the enemy target in a state of meditation, incapacitating them for up to 6 sec. Any damage caused will awaken the target. Only works against Humanoids."),
        n(4, 2, "Vengeance", "ability_racial_avatar", 3, "Increases your Physical and Holy damage dealt by 1/2/3% for 30 sec after landing a non-periodic critical strike. Stacks up to 5 times.", "2:2"),
        n(5, 2, "Champion of the Light", "ability_paladin_enlightenedjudgements", 5, "Increases your spell damage by up to 12/24/36/48/60% of your Intellect, and reduces the cast time of your Hammer of Wrath by 0.2/0.4/0.6/0.8/1 sec."),
        n(6, 1, "Unsealed Wrath", "spell_holy_blessedresillience", 1, "Your melee attacks store a copy of your active Seal for 15 sec, stacking up to 3 times. Landing an attack with a different Seal consumes all stacks, giving the stored Seal its normal chance to activate once per stack.", "4:1"),
      ],
    },
  ],

  Hunter: [
    {
      name: "Beast Mastery",
      icon: "ability_hunter_beasttaming",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Deadly Aspects", "spell_nature_ravenform", 5, "While Aspect of the Hawk is active, Auto Shot has a 2/4/6/8/10% chance of increasing ranged attack speed by 30% for 12 sec. While Aspect of the Beast is active, all melee auto attacks have a 2/4/6/8/10% chance of increasing melee attack speed by 30% for 12 sec."),
        n(0, 2, "Endurance Training", "spell_nature_reincarnation", 5, "Increases the Health and Armor of your pets by 3/6/9/12/15%."),
        n(1, 0, "Focused Fire", "inv_weapon_crossbow_10", 2, "Increases all damage you and your pet deal by 1/2% while your pet is active."),
        n(1, 1, "Improved Aspect of the Monkey", "ability_hunter_aspectofthemonkey", 3, "100 yd range · Instant. Increases the Dodge bonus of your Aspect of the Monkey by 2/4/6%. Additionally, your pet gains 50% of the effect of your Aspect of the Monkey ability."),
        n(1, 2, "Improved Revive Pet", "ability_hunter_beastsoothe", 2, "Revive Pet's casting time is reduced by 3/6 sec, mana cost is reduced by 20/40%, and increases the health your pet returns with by an additional 15/30%."),
        n(2, 0, "Pathfinding", "ability_mount_jungletiger", 2, "Increases the speed bonus of your Aspect of the Cheetah and Aspect of the Pack by 3/6%."),
        n(2, 1, "Bestial Swiftness", "ability_druid_dash", 1, "Increases the movement speed of your pets by 30%."),
        n(2, 2, "Unleashed Fury", "ability_bullrush", 5, "Increases the damage done by your pets and hawks by 3/6/9/12/15%."),
        n(3, 0, "Improved Mend Pet", "ability_hunter_mendpet", 2, "Gives your Mend Pet spell a 15/50% chance of cleansing 1 Curse, Disease, Magic, or Poison effect from your pet each time it heals and reduces the Mana cost by 10/20%."),
        n(3, 2, "Ferocity", "inv_misc_monsterclaw_04", 5, "Increases the critical strike chance of your pets and hawks by 2/4/6/8/10%."),
        n(3, 3, "Summon Hawk", "ability_hunter_animalhandler", 1, "11% of base mana · 35 yd range · Instant · 6 sec cooldown. Command a hawk to dive-bomb your targeted enemy, dealing (24 + 4% of Ranged Attack Power) Physical damage and continuing its assault for 18 sec. Only 2 hawks can be active at once. Summon Hawk shares its cooldown with Arcane Shot."),
        n(4, 0, "Spirit Bond", "ability_druid_demoralizingroar", 2, "While your pet is active, you and your pet will regenerate 1% of total health every 10/5 sec."),
        n(4, 1, "Intimidation", "ability_devour", 1, "8% of base mana · 100 yd range · Instant · 1 min cooldown. Command your pet to Stun the target for 3 sec on its next successful attack, which also gains 100% increased critical strike chance. Generates high threat.", "2:1"),
        n(4, 3, "Bestial Discipline", "spell_nature_abolishmagic", 2, "Increases the Focus regeneration of your pets by 10/20% and allows 25/50% of your Mana regeneration to continue while casting."),
        n(5, 2, "Frenzy", "inv_misc_monsterclaw_03", 5, "Gives your pet a 20/40/60/80/100% chance to gain a 30% attack speed increase for 8 sec after dealing a critical strike.", "3:2"),
        n(6, 1, "Bestial Wrath", "ability_druid_ferociousbite", 1, "12% of base mana · 100 yd range · Instant · 2 min cooldown. Send your pet into a rage causing 50% additional damage for 18 sec. While enraged, the beast does not feel pity or remorse or fear and it cannot be stopped unless killed.", "4:1"),
      ],
    },
    {
      name: "Marksmanship",
      icon: "ability_marksmanship",
      role: "Ranged DPS",
      nodes: [
        n(0, 0, "Hawk Eye", "ability_townwatch", 3, "Increases the range of your ranged weapons by 2/4/6 yards."),
        n(0, 1, "Improved Concussive Shot", "spell_frost_stun", 5, "Gives your Concussive Shot a 4/8/12/16/20% chance to stun the target for 3 sec."),
        n(0, 2, "Lethal Attacks", "ability_searingarrow", 5, "Increases your critical strike chance with all attacks by 1/2/3/4/5%."),
        n(1, 0, "Improved Stings", "ability_hunter_quickshot", 3, "Increases the damage of your Serpent Sting ability by 6/13/20%, reduces the cooldown of your Viper Sting ability by 2/4/6 sec, and increases the duration of your Scorpid Sting ability by 15/30/45 sec."),
        n(1, 1, "Efficiency", "spell_frost_wizardmark", 5, "Reduces the Mana cost of your Shots, Stings, and melee abilities by 3/6/9/12/15%."),
        n(1, 2, "Careful Aim", "ability_hunter_zenarchery", 5, "Increases your Attack Power by 20/40/60/80/100% of your Intellect."),
        n(2, 0, "Rapid Killing", "ability_hunter_rapidkilling", 2, "Reduces the cooldown on your Rapid Fire ability by 1/2 min. In addition, when you kill a non-trivial enemy or it dies while afflicted by your Serpent Sting, you gain Rapid Killing, increasing the damage of your next Shot ability within 20 sec by 10/20%."),
        n(2, 1, "Improved Arcane Shot", "ability_impalingbolt", 5, "Reduces the cooldown of your Arcane Shot by 0.3/0.6/0.9/1.2/1.5 sec. Does not affect the cooldown of abilities which share a cooldown with Arcane Shot."),
        n(2, 3, "Lone Wolf", "ability_mount_whitedirewolf", 1, "You deal 15% increased damage with all attacks while you do not have an active pet."),
        n(3, 1, "Trueshot Aura", "ability_trueshot", 1, "180 Mana · Instant. Increases the Ranged Attack Power of party or raid members within 45 yds by 15."),
        n(3, 2, "Mortal Shots", "ability_piercedamage", 5, "Increases the critical strike damage bonus on all ranged abilities by 6/12/18/24/30%.", "1:2"),
        n(4, 0, "Rapid Recuperation", "ability_hunter_rapidregeneration", 2, "Afflicting a target with Serpent Sting allows 25/50% of your Mana Regeneration to continue while casting for 15 sec, increased to 50/100% when Rapid Killing is consumed.", "2:0"),
        n(4, 2, "Barrage", "ability_upgrademoonglaive", 3, "Increases the damage done by your Multi-Shot, Aimed Shot, and Volley abilities by 5/10/15%."),
        n(4, 3, "Scatter Shot", "ability_golemstormbolt", 1, "8% of base mana · 15 yd range · Instant · 30 sec cooldown. A short-range shot that deals 50% weapon damage and disorients the target for 4 sec. Any damage caused will remove the effect. Turns off your attack when used."),
        n(5, 2, "Ranged Weapon Specialization", "inv_weapon_rifle_06", 5, "Increases the damage you deal with ranged weapons by 1/2/3/4/5%."),
        n(6, 1, "Sniper Shot", "hunter_pvp_snipershot", 1, "365 Mana · 45 yd range · 4 sec cast · 15 sec cooldown. A long-range shot that deals ranged damage plus 320 and increases the range of your next 3 Shots by 10 yards for 10 sec.", "3:1"),
      ],
    },
    {
      name: "Survival",
      icon: "ability_hunter_swiftstrike",
      role: "Ranged DPS",
      nodes: [
        n(0, 1, "Improved Tracking", "inv_misc_head_dragon_black", 5, "While tracking Beasts, Demons, Dragonkin, Elementals, Giants, Humanoids, or Undead, all damage you deal to the tracked creature type is increased by 1/2/3/4/5%."),
        n(0, 2, "Deflection", "ability_parry", 5, "Increases your Parry chance by 1/2/3/4/5%."),
        n(1, 0, "Entrapment", "spell_nature_stranglevines", 5, "When your traps are triggered, all affected targets are Entrapped, preventing them from moving for 1/2/3/4/5 sec."),
        n(1, 1, "Savage Strikes", "ability_racial_bloodrage", 2, "Increases the critical strike chance of all your melee abilities by 2/4%."),
        n(1, 2, "Survivalist", "spell_shadow_twilight", 5, "Increases your total Health by 2/4/6/8/10%."),
        n(1, 3, "Improved Wing Clip", "ability_rogue_trip", 3, "Gives your Wing Clip ability a 7/13/20% chance to immobilize the target for 5 sec."),
        n(2, 0, "Clever Traps", "spell_nature_timestop", 2, "Increases the duration of Freezing and Frost trap effects by 15/30% and the damage of Immolation and Explosive trap effects by 15/30%."),
        n(2, 1, "Surefooted", "ability_kick", 3, "Increases your hit chance by 1/2/3% and reduces the duration of movement impairing effects on you by 10/20/30%."),
        n(2, 2, "Deterrence", "ability_whirlwind", 1, "Instant · 5 min cooldown. When activated, increases your Dodge and Parry chance by 25% for 10 sec."),
        n(3, 0, "Survival Tactics", "ability_ensnare", 2, "Increases your chance to hit with your Trap and Feign Death abilities by 5/10%."),
        n(3, 1, "Predator's Edge", "ability_dualwield", 5, "Increases your melee ability critical strike damage by 6/12/18/24/30% and your Off Hand weapon damage by 10/20/30/40/50%."),
        n(3, 2, "Counterattack", "ability_warrior_challange", 1, "30 Mana · Melee Range · Instant · 5 sec cooldown. A strike that becomes active after parrying an opponent's attack. This attack deals 50% weapon damage plus 26 and immobilizes the target for 5 sec. Counterattack cannot be blocked, dodged, or parried.", "2:2"),
        n(4, 0, "Resourcefulness", "ability_hunter_resourcefulness", 2, "Reduces the mana cost of your Trap abilities and melee abilities by 30/60%. In addition, your critical strikes have a 50/100% chance to allow 50% of your Mana regeneration to continue while casting for 30 sec."),
        n(4, 1, "Expose Prey", "ability_hunter_swiftstrike", 2, "Grants your melee and ranged attacks against enemies afflicted by Hunter's Mark a 5/10% chance to allow an activation of Mongoose Bite. Lasts 10 sec."),
        n(4, 2, "Survivalist's Discipline", "ability_hunter_mastertactitian", 2, "Reduces the cooldown of your Trap and Deterrence abilities by 20/40%."),
        n(4, 3, "Strider Kick", "ability_hunter_pet_tallstrider", 1, "5.81% of base mana · Melee Range · Instant · 8 sec cooldown. A powerful kick that deals 100% melee weapon damage and increases movement speed by 30% for 3 sec. Strider Kick shares its cooldown with Aimed Shot and Multi-Shot."),
        n(5, 2, "Lightning Reflexes", "spell_nature_invisibilty", 5, "Increases your Agility by 3/6/9/12/15%."),
        n(6, 1, "Lacerating Strikes", "ability_gouge", 1, "Your Mongoose Bite also causes the target to Bleed for damage equal to 40% of the damage done by Mongoose Bite over 21 sec", "4:1"),
      ],
    },
  ],

  Rogue: [
    {
      name: "Assassination",
      icon: "ability_rogue_eviscerate",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Improved Gouge", "ability_gouge", 3, "Increases the duration of your Gouge ability by 0.5/1/1.5 sec."),
        n(0, 1, "Remorseless Attacks", "ability_fiegndead", 2, "After killing a non-trivial enemy, gives you a 20/40% increased critical strike chance on your next Sinister Strike, Backstab, Ambush, Mutilate, or Ghostly Strike. Lasts 20 sec."),
        n(0, 2, "Malice", "ability_racial_bloodrage", 5, "Increases your critical strike chance with all attacks and Poisons by 1/2/3/4/5%."),
        n(1, 0, "Ruthlessness", "ability_druid_disembowel", 3, "Gives your finishing moves a 20/40/60% chance to add a Combo Point to your target."),
        n(1, 1, "Improved Expose Armor", "ability_warrior_riposte", 2, "Reduces the Energy cost of your Expose Armor ability by 10, and refunds 2 Combo Points when cast with 5 Combo Points."),
        n(1, 3, "Improved Slice and Dice", "ability_rogue_slicedice", 3, "Increases the duration of your Slice and Dice ability by 15/30/45%."),
        n(2, 0, "Vigor", "spell_nature_earthbindtotem", 2, "Increases your maximum Energy by 5/10."),
        n(2, 1, "Blood Splatter", "ability_rogue_rupture", 1, "Increases the duration of your Rupture ability by 6 sec and your Garrote ability by 9 sec."),
        n(2, 2, "Lethality", "ability_criticalstrike", 2, "Increases the critical strike damage bonus of your Sinister Strike, Gouge, Backstab, Mutilate, Ghostly Strike, and Hemorrhage abilities by 10/20%.", "0:2"),
        n(3, 0, "Vile Poisons", "ability_rogue_feigndeath", 5, "Increases the damage dealt by your poisons by 4/8/12/16/20% and gives your poisons an additional 8/16/24/32/40% chance to resist dispel effects."),
        n(3, 1, "Cold Blood", "spell_ice_lament", 1, "Instant · 3 min cooldown. When activated, increases the critical strike chance of your next Sinister Strike, Backstab, Ambush, Eviscerate, or Mutilate by 100%."),
        n(3, 2, "Improved Poisons", "ability_poisons", 5, "Increases the chance to apply Poisons to your target by 2/4/6/8/10%, and gives Poison applications a 10/20/30/40/50% chance to not consume a charge."),
        n(4, 0, "Relentless Strikes", "ability_warrior_decisivestrike", 5, "Your finishing moves have a 4/8/12/16/20% chance per Combo Point to restore 25 Energy."),
        n(4, 1, "Venom", "inv_sword_31", 1, "Causes your Shank ability to increase your Poison damage by 30% and your chance to apply Poisons by 20% for 6 sec."),
        n(4, 2, "Improved Kidney Shot", "ability_rogue_kidneyshot", 2, "Enemies Stunned by your Kidney Shot ability take 5/10% increased damage from your poisons and attacks."),
        n(5, 2, "Seal Fate", "spell_shadow_chilltouch", 3, "Your critical strikes from abilities that add Combo Points have a 33/66/100% chance to add an additional Combo Point."),
        n(6, 1, "Mutilate", "ability_rogue_deadlybrew", 1, "60 Energy · Melee Range · Instant. Instantly attacks with both weapons for 100% weapon damage plus an additional 44 with each weapon. Damage increased by 50% against Poisoned targets. Awards 2 Combo Points.", "4:1"),
      ],
    },
    {
      name: "Combat",
      icon: "ability_backstab",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Coup de Grace", "ability_rogue_eviscerate", 3, "Increases the damage done by your Eviscerate ability by 7/13/20%, and the damage and storage rate of your Death Mark ability by 7/13/20%."),
        n(0, 1, "Efficient Strikes", "spell_shadow_ritualofsacrifice", 2, "Reduces the Energy cost of your Sinister Strike and Hemorrhage abilities by 3/5."),
        n(0, 2, "Lightning Reflexes", "spell_nature_invisibilty", 5, "Increases your Dodge chance by 1/2/3/4/5%."),
        n(1, 0, "Puncturing Wounds", "ability_backstab", 3, "Increases the critical strike chance of your Backstab by 10/20/30% and your Mutilate by 5/10/15%, and gives Backstab a 15/30/45% chance to add an additional Combo Point."),
        n(1, 1, "Deflection", "ability_parry", 3, "Increases your Parry chance by 2/4/6%."),
        n(1, 2, "Precision", "ability_marksmanship", 3, "Improves your chance to hit by 1/2/3%."),
        n(1, 3, "Improved Sprint", "ability_rogue_sprint", 2, "Gives a 50/100% chance to remove all movement impairing effects when you activate your Sprint ability."),
        n(2, 0, "Endurance", "spell_shadow_shadowward", 2, "Reduces the cooldown of your Sprint and Evasion abilities by 30/60%."),
        n(2, 1, "Riposte", "ability_warrior_challange", 1, "10 Energy · Melee Range · Instant · 6 sec cooldown. A strike that becomes active after parrying an opponent's attack. This attack deals 150% weapon damage and disarms the target for 6 sec.", "1:1"),
        n(2, 3, "Composure", "ability_rogue_fleetfooted", 2, "Increases the Energy cost reduction of your Poised ability by 5/10."),
        n(3, 0, "Improved Kick", "ability_kick", 2, "Gives your Kick ability a 50/100% chance to Silence the target for 2 sec."),
        n(3, 1, "Flawless Execution", "inv_sword_35", 1, "Reduces the Energy cost of your Eviscerate ability by 15."),
        n(3, 2, "Weapon Expertise", "spell_holy_blessingofstrength", 2, "Reduces the chance for your attacks to be Dodged or Parried by 1/2%.", "1:2"),
        n(3, 3, "Aggression", "ability_racial_avatar", 3, "Increases the damage of your Sinister Strike and Eviscerate abilities by 10/20/30%."),
        n(4, 0, "Dual Wield Specialization", "ability_dualwield", 2, "Increases the damage done by your off-hand weapon by 50/100%."),
        n(4, 1, "Blade Flurry", "ability_warrior_punishingblow", 1, "25 Energy · Instant · 2 min cooldown. Increases your melee attack speed by 20% and your melee attacks strike an additional nearby opponent. Lasts 15 sec."),
        n(4, 2, "Hack and Slash", "inv_sword_27", 5, "Gives your melee weapon attacks a benefit depending on the weapon.\\n\\n Axe/Sword: Your successful\\n melee attacks have a 1/2/3/4/5% chance\\n to trigger an extra attack on the\\n target.\\n\\n Dagger/Fist: Increases your\\n critical strike chance by 1/2/3/4/5%.\\n\\n Mace: Your attacks ignore 3/6/9/12/15% of\\n your target's armor."),
        n(5, 2, "Flash of Steel", "ability_rogue_restlessblades", 5, "Increases the Energy generated by your Shank ability by 3/6/9/12/15 and reduces its cooldown by 0.4/0.8/1.2/1.6/2 sec."),
        n(6, 1, "Adrenaline Rush", "spell_shadow_shadowworddominate", 1, "Instant · 5 min cooldown. Increases your Energy regeneration rate by 100% for 15 sec.", "4:1"),
      ],
    },
    {
      name: "Subtlety",
      icon: "ability_stealth",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Setup", "spell_nature_mirrorimage", 3, "Gives you a 15/30/45% chance to add a Combo Point to your target after Dodging their attack or fully resisting one of their spells."),
        n(0, 1, "Master of Deception", "spell_shadow_charm", 3, "Reduces the chance enemies have to detect you while in Stealth mode as if you were 3 levels higher."),
        n(0, 2, "Opportunity", "ability_warrior_warcry", 5, "Increases the damage dealt by your Backstab, Garrote, Ambush, and Mutilate abilities by 4/8/12/16/20%."),
        n(1, 0, "Dirty Deeds", "spell_shadow_summonsuccubus", 2, "Reduces the Energy cost of your Cheap Shot and Garrote abilities by 10/20, and your Garrote ability no longer requires you to be behind your target."),
        n(1, 1, "Camouflage", "ability_stealth", 3, "Reduces your speed penalty from your Stealth ability by 5/10/15% and reduces its cooldown by 2/4/6 sec."),
        n(1, 2, "Improved Ambush", "ability_rogue_ambush", 3, "Increases the critical strike chance of your Ambush ability by 15/30/45%."),
        n(1, 3, "Dirty Tricks", "ability_sap", 2, "Reduces the Energy cost of your Sap and Blind abilities by 25/50%."),
        n(2, 0, "Initiative", "spell_shadow_fumble", 3, "Gives you a 33/67/100% chance to add an additional combo point to your target when using your Ambush, Garrote, or Cheap Shot ability."),
        n(2, 1, "Premeditation", "spell_shadow_possession", 1, "20 yd range · Instant · 2 min cooldown. Adds 2 Combo Points to your target. You must add to or use those combo points within 20 sec or the combo points are lost."),
        n(2, 2, "Serrated Blades", "inv_sword_17", 3, "Causes your attacks to ignore 3/6/9% of your target's Armor and increases the damage dealt by your Rupture ability by 10/20/30%."),
        n(3, 0, "Elusiveness", "spell_magic_lesserinvisibilty", 2, "Reduces the cooldown of your Vanish and Blind abilities by 45/90 sec."),
        n(3, 1, "Ghostly Strike", "spell_shadow_curse", 1, "40 Energy · Melee Range · Instant · 20 sec cooldown. A strike that deals 125% (180% if a Dagger is equipped in your Main Hand) weapon damage, increases your chance to dodge by 15% for 7 sec, and causes your next Ambush or Garrote cast within 7 sec to not require Stealth. Awards 1 combo point."),
        n(3, 3, "Quick Getaway", "ability_rogue_blackjack", 2, "Increases the maximum number of targets you may have Sapped by 1, and increases your movement speed by 15/30% for 3 sec after Sapping a target.", "1:3"),
        n(4, 0, "Heightened Senses", "ability_ambush", 2, "Increases your Stealth detection as if you were 3 levels higher and reduces your chance to be hit by spells and ranged attacks by 4%."),
        n(4, 1, "Preparation", "spell_shadow_antishadow", 1, "Instant · 10 min cooldown. When activated, this ability immediately finishes the cooldown on your other Rogue abilities."),
        n(4, 2, "Hemorrhage", "spell_shadow_lifedrain", 1, "35 Energy · Melee Range · Instant. An instant strike that deals 145% weapon damage (210% if a Dagger is equipped) and causes the target to take 40% increased Rupture and Garrote damage from the Rogue. Lasts 15 sec. Awards 1 Combo Point.", "2:2"),
        n(5, 2, "Boot Knife", "inv_sword_32", 5, "Grants your Shank ability a 20/40/60/80/100% chance to add 2 Combo Points to the target and cause your next Finishing Move to cost 10 less Energy."),
        n(6, 1, "Death Mark", "ability_creature_cursed_02", 1, "25 Energy / 1 Power · 20 yd range · Instant · 10 sec cooldown. Finishing move that marks the target, storing a portion of the damage dealt by your attacks per Combo Point. Garrote and Rupture damage is stored at twice the rate. After 6 sec, the stored damage is dealt, up to a maximum increased by Attack Power and Critical Strike chance:\\n 1 point : 12% stored, (248 + 6% of Attack Power) × (1 + critical strike chance) damage cap\\n 2 points: 24% stored, (401 + 12% of Attack Power) × (1 + critical strike chance) damage cap\\n 3 points: 36% stored, (554 + 18% of Attack Power) × (1 + critical strike chance) damage cap\\n 4 points: 48% stored, (707 + 24% of Attack Power) × (1 + critical strike chance) damage cap\\n 5 points: 60% stored, (860 + 30% of Attack Power) × (1 + critical strike chance) damage cap", "4:1"),
      ],
    },
  ],

  Priest: [
    {
      name: "Discipline",
      icon: "spell_holy_wordfortitude",
      role: "Healer / Support",
      nodes: [
        n(0, 0, "Power in Light", "spell_holy_searinglight", 5, "Your Smite and Penance spells deal 2/4/6/8/10% increased damage to targets afflicted with your Holy Fire or Shadow Word: Pain."),
        n(0, 1, "Wand Specialization", "inv_wand_01", 2, "Increases your damage with Wands by 13/25%."),
        n(0, 2, "Twin Disciplines", "spell_holy_sealofvengeance", 5, "Increases the damage and healing of your instant cast spells by 1/2/3/4/5%."),
        n(1, 0, "Silent Resolve", "spell_nature_manaregentotem", 3, "Reduces the threat generated by your spells by 10/20/30% and reduces the duration of Stun, Fear, and Silence effects inflicted on you by 5/10/15%."),
        n(1, 1, "Holy Precision", "spell_holy_divineillumination", 3, "Improves your chance to hit with Holy spells by 6/12/18%."),
        n(1, 2, "Mental Strength", "spell_nature_enchantarmor", 5, "Increases your total Intellect by 2/4/6/8/10%."),
        n(1, 3, "Martyrdom", "spell_nature_tranquility", 2, "Gives you a 50/100% chance to gain Focused Casting for 6 sec after being the victim of a melee or ranged critical strike. The Focused Casting effect prevents you from losing casting time when taking damage and increases your resistance to Interrupt effects by 20%."),
        n(2, 0, "Mental Agility", "ability_hibernation", 3, "Reduces the mana cost of your Smite, Holy Fire, and instant cast spells by 3/7/10%."),
        n(2, 1, "Inner Focus", "spell_frost_windwalkon", 1, "Instant · 3 min cooldown. When activated, reduces the Mana cost of your next spell by 100% and increases its critical effect chance by 25% if it is a non-periodic spell and capable of a critical effect."),
        n(2, 2, "Improved Power Word: Shield", "spell_holy_powerwordshield", 3, "Increases the damage absorbed by your Power Word: Shield by 7/14/20%."),
        n(2, 3, "Meditation", "spell_nature_sleep", 3, "Allows 17/33/50% of your Mana regeneration to continue while casting."),
        n(3, 0, "Improved Inner Fire", "spell_holy_innerfire", 3, "Increases the Armor bonus of your Inner Fire spell by 15/30/45% and increases its total charges by 4/8/12."),
        n(3, 1, "Improved Mana Burn", "spell_shadow_manaburn", 2, "Reduces the casting time of your Mana Burn spell by 0.5/1 sec."),
        n(3, 2, "Soul Warding", "spell_holy_pureofheart", 1, "Reduces the cooldown on your Power Word: Shield spell by 4 sec and reduces its mana cost by 60%.", "2:2"),
        n(4, 1, "Penance", "spell_holy_penance", 1, "150 Mana · 36 yd range · Channeled · 12 sec cooldown. Launches a volley of holy light at the target, causing 45 Holy damage to an enemy, or 260 healing to an ally, instantly and every 1 sec for 2 sec."),
        n(4, 2, "Renewed Hope", "spell_holy_holyprotection", 5, "Your heals from Flash Heal, Lesser Heal, Heal, Greater Heal, and Penance gain 2/4/6/8/10% increased critical strike chance when cast on targets with Weakened Soul, and reduce the remaining duration of Weakened Soul on their target by 1/2/3/4/5 sec.", "3:2"),
        n(5, 2, "Divine Aegis", "spell_holy_devineaegis", 3, "Your non-periodic critical heals create a protective shield on the target, absorbing 5/10/15% of the amount healed. Shields up to 1200 damage and lasts 12 sec."),
        n(6, 1, "Power Infusion", "spell_holy_powerinfusion", 1, "20% of base mana · 30 yd range · Instant · 3 min cooldown. Infuses the Priest and their target with power, increasing their spell damage and healing done by 20% for 15 sec.", "4:1"),
      ],
    },
    {
      name: "Holy",
      icon: "spell_holy_guardianspirit",
      role: "Healer",
      nodes: [
        n(0, 0, "Twilight Focus", "spell_holy_healingfocus", 3, "Gives your spells a 23/47/70% chance to not lose casting time when you take damage."),
        n(0, 1, "Improved Renew", "spell_holy_renew", 3, "Increases the amount healed by your Renew spell by 5/10/15%."),
        n(0, 2, "Holy Specialization", "spell_holy_sealofsalvation", 5, "Increases the critical effect chance of your Holy spells by 1/2/3/4/5%."),
        n(1, 1, "Spell Warding", "spell_holy_spellwarding", 5, "Reduces all spell damage taken by 2/4/6/8/10%."),
        n(1, 2, "Divine Fury", "spell_holy_sealofwrath", 5, "Reduces the casting time of your Smite, Holy Fire, Heal, and Greater Heal spells by 0.1/0.2/0.3/0.4/0.5 sec."),
        n(2, 0, "Holy Nova", "spell_holy_holynova", 1, "185 Mana · Instant. Causes an explosion of holy light around the caster, causing 26 to 30 Holy damage to all enemy targets within 10 yards and healing all party members within 10 yards for 50 to 57. These effects cause no threat."),
        n(2, 1, "Blessed Recovery", "spell_holy_blessedrecovery", 3, "After being struck by a melee or ranged critical hit, or suffering more than 30% of your maximum Health from a single attack, heal 8/17/25% of the damage taken over 6 sec. Refreshing this effect carries over any remaining healing."),
        n(2, 3, "Inspiration", "spell_holy_layonhands", 3, "Your non-periodic critical heals increase your target's Armor by 8/17/25% for 15 sec."),
        n(3, 0, "Holy Reach", "spell_holy_purify", 2, "Increases the range of your Smite and Holy Fire spells and the radius of your Prayer of Healing and Holy Nova spells by 10/20%."),
        n(3, 1, "Improved Healing", "spell_holy_heal02", 3, "Reduces the Mana cost of your Lesser Heal, Heal, Greater Heal, Penance, and Prayer of Mending spells by 5/10/15%."),
        n(3, 2, "Searing Light", "spell_holy_searinglightpriest", 2, "Increases your Holy damage done by 2/5%, and gives a 5/10% chance each time your Holy Fire spell deals periodic damage for your next Holy Nova to cost no Mana.", "1:2"),
        n(3, 3, "Holy Binding", "spell_holy_blindingheal", 1, "Each time you heal a target other than yourself with Flash Heal, you are healed for 50% as much. This healing generates no threat."),
        n(4, 0, "Litany of Light", "inv_scroll_07", 2, "When you cast a healing spell, gain Mana equal to 5/10% of the base cost of the spell if your previous heal was a different spell."),
        n(4, 1, "Spirit of Redemption", "inv_enchant_essenceeternallarge", 1, "Upon death, the priest becomes the Spirit of Redemption for 15 sec. The Spirit of Redemption cannot move, attack, be attacked or targeted by any spells or effects. While in this form the priest can cast any healing spell free of cost. When the effect ends, the priest dies."),
        n(4, 2, "Spiritual Guidance", "spell_holy_spiritualguidence", 5, "Increases your spell healing by up to 5/10/15/20/25% of your total Spirit and your spell damage by up to 1/3/5/6/8% of your total Spirit."),
        n(5, 2, "Spiritual Healing", "spell_nature_moonglow", 3, "Increases the amount healed by your spells by 3/7/10%."),
        n(6, 1, "Prayer of Mending", "spell_holy_prayerofmendingtga", 1, "210 Mana · 40 yd range · Instant · 10 sec cooldown. Places a spell on the target that heals them for (172 + 42.9% of healing power) the next time they take damage or receive non-periodic healing. When the heal occurs, Prayer of Mending jumps to a party or raid member within 20 yards. Jumps up to 5 times and lasts 30 sec after each jump. This spell can only be placed on one target at a time per caster.", "4:1"),
      ],
    },
    {
      name: "Shadow",
      icon: "spell_shadow_shadowwordpain",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Shadow Focus", "spell_shadow_burningspirit", 5, "Improves your chance to hit with Shadow spells by 1/2/3/4/5%."),
        n(0, 1, "Blackout", "spell_shadow_gathershadows", 5, "Gives your Shadow damage spells a 2/4/6/8/10% chance to stun the target for 3 sec."),
        n(0, 2, "Spirit Tap", "spell_shadow_requiem", 5, "Gives you a 20/40/60/80/100% chance to increase your Spirit by 100% for 15 sec after killing a non-trivial target or when an enemy afflicted by your Vampiric Embrace dies. For the duration, 50% of your Mana regeneration will continue while casting."),
        n(1, 0, "Improved Mind Blast", "spell_shadow_unholyfrenzy", 5, "Reduces the cooldown of your Mind Blast spell by 0.5/1/1.5/2/2.5 sec."),
        n(1, 2, "Improved Shadow Word: Pain", "spell_shadow_shadowwordpain", 2, "Increases the duration of your Shadow Word: Pain spell by 3/6 sec."),
        n(1, 3, "Shadow Reach", "spell_shadow_chilltouch", 2, "Increases the range of your offensive Shadow spells by 10/20%."),
        n(2, 1, "Improved Psychic Scream", "spell_shadow_psychicscream", 2, "Reduces the cooldown of your Psychic Scream spell by 2/4 sec.", "0:1"),
        n(2, 2, "Mind Flay", "spell_shadow_siphonmana", 1, "45 Mana · 20 yd range · Channeled. Assault the target's mind with Shadow energy, causing 63 Shadow damage over 3 sec and slowing their movement speed by 50%."),
        n(2, 3, "Improved Mind Flay", "spell_shadow_soulleech_2", 2, "Each instance of damage of Mind Flay deals 18/35% more damage than its previous instance of damage.", "2:2"),
        n(3, 0, "Dark Inspiration", "spell_warlock_demonsoul", 5, "Your Mind Blast and fully channeled Mind Flay causes Dark Inspiration, increasing yours and your party's Spirit by 3/6/9/12/15% for 10 sec."),
        n(3, 1, "Vampiric Embrace", "spell_shadow_unsummonbuilding", 1, "40 Mana · 30 yd range · Instant · 30 sec cooldown. Afflicts your target with Shadow energy that causes all party members to be healed for 10% of any Shadow spell damage you deal for 30 sec. You receive 100% increased healing on yourself from this effect."),
        n(3, 2, "Shadow Weaving", "spell_shadow_blackplague", 3, "Your Shadow damage spells have a 33/67/100% chance to increase the Shadow damage the target takes from you by 3% for 15 sec, stacking up to 5 times."),
        n(4, 0, "Silence", "spell_shadow_impphaseshift", 1, "225 Mana · 20 yd range · Instant · 45 sec cooldown. Silences the target, preventing them from casting spells for 5 sec and interrupting their spellcasts for 3 sec."),
        n(4, 2, "Devouring Contagion", "spell_shadow_devouringplague.", 2, "Reduces the mana cost of your Devouring Plague by 25/50%.\\n\\nTargets that die while Devouring Plague is active spreads it, jumping to 2 nearby enemies within 5/10 yds for the remaining duration."),
        n(5, 0, "Early Demise", "spell_shadow_demonicfortitude", 2, "Increases Shadow Word: Death's critical strike chance on targets at or below 20% health by 15/30%."),
        n(5, 2, "Darkness", "spell_shadow_twilight", 5, "Increases your Shadow damage done by 2/4/6/8/10%."),
        n(6, 1, "Shadowform", "spell_shadow_shadowform", 1, "40% of base mana · Instant · 1.5 sec cooldown. Assume Shadowform, increasing your Shadow damage by 10%, reducing the Mana cost of all Shadow spells by 50%, increasing the critical strike damage bonus of your Shadow spells by 100%, and reducing Physical damage taken by you by 15%. However, you may not cast healing spells while in this form.", "3:1"),
      ],
    },
  ],

  Shaman: [
    {
      name: "Elemental",
      icon: "spell_nature_lightning",
      role: "Caster DPS",
      nodes: [
        n(0, 1, "Convection", "spell_nature_wispsplode", 5, "Reduces the mana cost of your Shock, Lightning Bolt, and Chain Lightning spells by 2/4/6/8/10%."),
        n(0, 2, "Concussion", "spell_nature_earthshock", 5, "Increases the damage done by your Lightning Bolt, Chain Lightning, and Earth Shock spells by 1/2/3/4/5%."),
        n(1, 0, "Elemental Devastation", "spell_fire_elementaldevastation", 3, "Your Critical Strikes with direct damage spells increase your chance to get a Critical Strike with melee attacks by 3/6/9% for 10 sec."),
        n(1, 1, "Reverberation", "spell_frost_frostward", 5, "Reduces the cooldown of your Shock spells by 0.2/0.4/0.6/0.8/1 sec."),
        n(1, 2, "Elemental Alacrity", "spell_lightning_lightningbolt01", 3, "Reduces the cast time of your Lightning Bolt and Chain Lightning spells by 0.17/0.33/0.5 sec."),
        n(1, 3, "Call of Flame", "spell_fire_immolation", 3, "Increases the damage done by your Fire Totems and by your Flame Shock and Fire Nova spells by 5/10/15%, as well as increases the duration of your Flame Shock spell by 3/6/9 sec."),
        n(2, 0, "Elemental Focus", "spell_shadow_manaburn", 1, "Gives you a 10% chance to enter a Clearcasting state after casting any Fire, Frost, or Nature damage spell. The Clearcasting state reduces the mana cost of your next damage spell by 100%."),
        n(2, 1, "Elemental Warding", "spell_nature_spiritarmor", 3, "Reduces damage taken from Fire, Frost, and Nature effects by 3/7/10%."),
        n(3, 0, "Trial by Fire", "spell_fire_sealoffire", 2, "Increases the damage done by your Fire Nova spell by 10/20% and reduces its cooldown by 2/4 sec, and increases the duration of your Magma Totem by 10/20 sec."),
        n(3, 1, "Eye of the Storm", "spell_nature_eyeofthestorm", 3, "Gives your Lightning Bolt and Chain Lightning spells a 23/47/70% chance to not lose casting time when you take damage."),
        n(3, 3, "Earthbound", "spell_nature_stranglevines", 1, "Your Earthbind Totem Immobilizes nearby targets for 5 sec when cast."),
        n(4, 0, "Elemental Reach", "spell_nature_stormreach", 2, "Increases the range of your Lightning Bolt, Chain Lightning, and Fire Nova spells by 3/6 yards."),
        n(4, 1, "Call of Thunder", "spell_nature_callstorm", 1, "Increases the critical strike chance of your Lightning Bolt and Chain Lightning spells by 5%."),
        n(4, 2, "Lightning Overload", "spell_nature_lightningoverload", 3, "Gives your Lightning Bolt and Chain Lightning spells a 10/20/30% chance to cast a second, similar spell on the same target at no additional cost that causes half damage and no threat.", "1:2"),
        n(5, 2, "Elemental Fury", "spell_fire_volcano", 5, "Increases the critical strike damage bonus of your Searing and Magma Totems and your Fire, Frost, and Nature spells by 20/40/60/80/100%.", "4:2"),
        n(6, 1, "Lightning Mastery", "spell_nature_unrelentingstorm", 1, "Instant · 2 min cooldown. Gain mastery over Lightning, reducing the cast time of your Lightning Bolt spell by 0.5 sec, and removing the cooldown from your Chain Lightning spell. Lasts 15 sec.", "4:1"),
      ],
    },
    {
      name: "Enhancement",
      icon: "spell_nature_lightningshield",
      role: "Melee DPS",
      nodes: [
        n(0, 0, "Earth's Grasp", "spell_nature_stoneclawtotem", 2, "Increases the health of your Stoneclaw Totem by 25/50% and the radius of your Earthbind Totem by 10/20%."),
        n(0, 1, "Thundering Strikes", "ability_thunderbolt", 5, "Improves your chance to get a critical strike with all spells and attacks by 1/2/3/4/5%."),
        n(0, 2, "Ancestral Knowledge", "spell_shadow_grimward", 5, "Increases your Intellect by 2/4/6/8/10%."),
        n(1, 0, "Guardian Totems", "spell_nature_stoneskintotem", 2, "Increases the amount of damage reduced by your Stoneskin Totem and Windwall Totem by 10/20% and reduces the cooldown of your Grounding Totem by 1/2 sec."),
        n(1, 1, "Mental Dexterity", "spell_nature_mentalquickness", 3, "Increases your Attack Power by an amount equal to 33/66/100% of your Intellect."),
        n(1, 2, "Improved Lightning Shield", "spell_nature_lightningshield", 3, "Increases the damage done by your Lightning Shield orbs by 5/10/15%."),
        n(2, 0, "Elemental Weapons", "spell_fire_flametounge", 3, "Increases the melee attack power bonus of your Rockbiter Weapon by 7/13/20%, your Windfury Weapon effect by 13/27/40% and increases the damage caused by your Flametongue Weapon and Frostbrand Weapon by 5/10/15%."),
        n(2, 2, "Shamanistic Focus", "spell_nature_elementalabsorption", 1, "Reduces the mana cost of your Shock and Lightning Shield spells by 45%."),
        n(2, 3, "Anticipation", "spell_nature_mirrorimage", 3, "Increases your chance to dodge by an additional 2/4/6%."),
        n(3, 0, "Toughness", "spell_holy_devotion", 5, "Increases your Stamina by 2/4/6/8/10%."),
        n(3, 1, "Flurry", "ability_ghoulfrenzy", 5, "Increases your attack speed by 6/12/18/24/30% for your next 3 swings after dealing a melee critical strike.", "1:1"),
        n(3, 2, "Stormstrike", "ability_shaman_stormstrike", 1, "8% of base mana · Melee Range · Instant · 8 sec cooldown. Instantly strike for 100% weapon damage and increase the damage you deal to the target with your next Lightning Bolt, Chain Lightning, or Earth Shock spell by 20% for 12 sec."),
        n(3, 3, "Improved Ghost Wolf", "spell_nature_spiritwolf", 2, "Reduces the cast time of your Ghost Wolf spell by 1/3 sec, and Ghost Wolf may be used indoors."),
        n(4, 0, "Spirit Weapons", "ability_parry", 1, "Gives a chance to parry enemy melee attacks, reduces all threat generated by your attacks by 30% while Rockbiter Weapon is not active, and increases all threat generated by 30% while Rockbiter Weapon is active."),
        n(4, 1, "Mental Quickness", "spell_nature_sleep", 2, "Increases your spell damage and healing by up to 15/30% of your Intellect."),
        n(4, 2, "Improved Stormstrike", "spell_shaman_improvedstormstrike", 2, "When you Stormstrike, you have a 50/100% chance to gain 50% mana regeneration while casting spells for 15 sec, and Stormstrike's cooldown has a 50/100% chance to reset each time you Dodge or Parry.", "3:2"),
        n(5, 2, "Maelstrom Weapon", "spell_shaman_maelstromweapon", 5, "Increases your chance to hit with spells by 1/3/5/7/9% and when you deal damage with a melee attack, you have a (10/11.67/13.33/15/16.67 × main-hand weapon speed)% chance (based on weapon speed) to reduce the cast time and Mana cost of your next Lightning Bolt spell by 20% and to increase its damage by 3/6/9/12/15%. Stacks up to 5 times. Lasts 30 sec."),
        n(6, 1, "Rage of the Farseer", "spell_nature_bloodlust", 1, "Instant · 3 min cooldown. Increases your attack speed by 30% for 25 sec.", "4:1"),
      ],
    },
    {
      name: "Restoration",
      icon: "spell_nature_magicimmunity",
      role: "Healer",
      nodes: [
        n(0, 1, "Improved Healing Wave", "spell_nature_magicimmunity", 5, "Reduces the casting time of your Healing Wave spell by 0.1/0.2/0.3/0.4/0.5 sec."),
        n(0, 2, "Tidal Focus", "spell_frost_manarecharge", 5, "Reduces the Mana cost of your healing spells by 2/4/6/8/10% and improves your chance to hit by 1/2/3/4/5%."),
        n(1, 0, "Mindfulness", "spell_nature_sleep", 3, "Allows 17/33/50% of your Mana regeneration to continue while casting."),
        n(1, 1, "Natural Grace", "spell_nature_healingtouch", 3, "Reduces the threat generated by your spells by 5/10/15%."),
        n(1, 2, "Totemic Focus", "spell_nature_moonglow", 5, "Reduces the Mana cost of your totems and any spells that summon or move them by 5/10/15/20/25%."),
        n(1, 3, "Improved Reincarnation", "spell_nature_reincarnation", 2, "Reduces the cooldown of your Reincarnation spell by 10/20 min, increases your maximum health by 2/4%, and increases the amount of health and Mana you reincarnate with by an additional 10/20%."),
        n(2, 0, "Ancestral Healing", "spell_nature_undyingstrength", 3, "Increases your target's armor value by 8/17/25% for 15 sec after getting a critical effect from one of your healing spells."),
        n(2, 1, "Healing Focus", "spell_nature_healingwavelesser", 3, "Gives your healing spells a 23/47/70% chance to not lose casting time when you take damage."),
        n(2, 2, "Water Shield", "ability_shaman_watershield", 1, "The caster is surrounded by 3 globes of water. When a spell, melee, or ranged attack hits the caster or when one of the caster's spells gets a critical result, 2% of maximum mana is restored to the caster, expending one water globe. Only one globe will activate every few seconds. Lasts 10 min.\\n\\nOnly one Elemental Shield can be active on the Shaman at any one time."),
        n(3, 0, "Tidal Mastery", "spell_nature_tranquility", 5, "Increases the critical effect chance of your healing spells by 1/2/3/4/5%."),
        n(3, 1, "Restorative Totems", "spell_nature_manaregentotem", 5, "Increases the effect of your Mana Spring Totem by 5/10/15/20/25% and increases the effect of your Healing Stream Totem by 10/20/30/40/50%."),
        n(3, 2, "Mana Tide Totem", "spell_frost_summonwaterelemental", 1, "10 Mana · Instant · 5 min cooldown. Summons a Mana Tide Totem with 5 health at the feet of the caster for 12 sec that restores 110 mana every 3 seconds to group members within 30 yards."),
        n(4, 1, "Healing Way", "spell_nature_healingway", 3, "Increases the amount healed by your Healing Wave spell by 8/17/25%."),
        n(4, 2, "Nature's Swiftness", "spell_nature_ravenform", 1, "Instant · 3 min cooldown. When activated, your next Nature spell with a casting time less than 10 sec. becomes an instant cast spell."),
        n(5, 2, "Purification", "spell_frost_wizardmark", 5, "Increases the effectiveness of your healing spells by 2/4/6/8/10% and reduces the cast time of Healing Wave and Chain Heal by 0.1/0.2/0.3/0.4/0.5 sec."),
        n(6, 1, "Riptide", "spell_nature_riptide", 1, "150 Mana · 40 yd range · Instant · 8 sec cooldown. Heals a friendly target for 445 over 15 sec, and increases the effectiveness of your Chain Heal casts directly on that target by 50%.", "4:1"),
      ],
    },
  ],

  Mage: [
    {
      name: "Arcane",
      icon: "spell_holy_magicalsentry",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Wand Specialization", "inv_wand_01", 2, "Increases your damage with Wands by 13/25%."),
        n(0, 1, "Improved Channeling", "spell_nature_starfall", 5, "Gives your Arcane Missiles spell a 20/40/60/80/100% chance and your Arcane Blast and Arcane Wrath spells a 14/28/42/56/70% chance to not lose casting time when you take damage."),
        n(0, 2, "Arcane Resilience", "spell_arcane_arcaneresilience", 3, "Increases your Armor by an amount equal to 25/50/75% of your Intellect."),
        n(1, 0, "Arcane Subtlety", "spell_holy_dispelmagic", 2, "Reduces your target's resistance to all your spells by 8/15 and reduces the threat caused by your Arcane spells by 15/30%."),
        n(1, 1, "Magic Absorption", "spell_nature_astralrecalgroup", 2, "Increases all your resistances by 5/10 and causes all spells you fully resist to restore 1/2% of your total mana. Cannot trigger more often than 1 time per sec."),
        n(1, 2, "Arcane Concentration", "spell_shadow_manaburn", 5, "Gives you a 2/4/6/8/10% chance of entering a Clearcasting state after any damage spell hits a target. The Clearcasting state reduces the mana cost of your next damage spell by 100%."),
        n(1, 3, "Missile Barrage", "ability_mage_missilebarrage", 2, "Gives your Arcane Blast spell a 20/40% chance, and your Arcane Wrath, Fireball, Frostbolt, and Frostfire Bolt spells a 10/20% chance to reduce the channeled duration of your next Arcane Missiles spell by 50%, reduce the Mana cost by 100%, and missiles fire every 0.5 sec."),
        n(2, 0, "Arcane Geometry", "inv_ability_mage_radiantspark", 2, "Increases the range of your Arcane spells by 3/6 yards."),
        n(2, 1, "Arcane Impact", "spell_nature_wispsplode", 3, "Increases the critical strike chance of your Arcane spells by 2/4/6%."),
        n(2, 3, "Arcane Blast", "spell_arcane_blast", 1, "15% of base mana · 30 yd range · 1.5 sec cast. Blasts the target with energy, dealing 33 to 39 Arcane damage. Each time you cast Arcane Blast, you gain 12% of your Intellect as Spell Damage and the mana cost of Arcane Blast is increased by 100%. Effect stacks up to 4 times and lasts 18 sec from time of initial application."),
        n(3, 0, "Arcane Shielding", "spell_shadow_detectlesserinvisibility", 2, "Decreases the Mana lost per point of damage taken when your Mana Shield spell is active by 17/33% and increases the resistances granted by your Mage Armor spell by 25/50%."),
        n(3, 1, "Improved Counterspell", "spell_frost_iceshock", 2, "Your Counterspell also Silences the target for 2/4 sec."),
        n(3, 2, "Arcane Meditation", "spell_shadow_siphonmana", 3, "Allows 17/33/50% of your Mana regeneration to continue while casting.", "1:2"),
        n(3, 3, "Arcane Wrath", "ability_mage_netherwindpresence", 1, "140 Mana · 30 yd range · 3.5 sec cast · 6 sec cooldown. Launches a projectile of pure Arcane energy at the enemy target, causing 121 to 147 Arcane damage. This spell gains additional Spell Damage equal to 5% of your maximum Mana.", "2:3"),
        n(4, 1, "Presence of Mind", "spell_nature_enchantarmor", 1, "Instant · 3 min cooldown. When activated, your next Mage spell with a casting time less than 10 sec becomes an instant cast spell."),
        n(4, 2, "Arcane Mind", "spell_shadow_charm", 5, "Increases your Intellect by 2/4/6/8/10% and increases the critical strike damage bonus of your Arcane spells by 20/40/60/80/100%."),
        n(5, 2, "Arcane Instability", "spell_shadow_teleport", 3, "Increases the damage done by your spells by 1/2/3% and your critical strike chance by 1/2/3%."),
        n(6, 1, "Arcane Power", "spell_nature_lightning", 1, "Instant · 3 min cooldown. For the next 15 sec, your spells deal 30% more damage while costing 30% more mana to cast.", "4:1"),
      ],
    },
    {
      name: "Fire",
      icon: "spell_fire_firebolt02",
      role: "Caster DPS",
      nodes: [
        n(0, 1, "Incineration", "spell_fire_flameshock", 5, "Increases the critical strike chance of your Fire Blast, Ice Lance, Arcane Blast, and Scorch spells by 2/4/6/8/10%."),
        n(0, 2, "Accelerant", "spell_fire_flamebolt", 5, "Reduces the casting time of your Fireball, Frostfire Bolt, and Arcane Wrath spells by 0.1/0.2/0.3/0.4/0.5 sec."),
        n(1, 0, "Ignite", "spell_fire_incinerate", 5, "Your critical strikes from Fire damage spells cause the target to burn for an additional 8/16/24/32/40% of your spell's damage over 4 sec."),
        n(1, 1, "Flame Throwing", "spell_fire_flare", 2, "Increases the range of your Fire spells by 3/6 yards."),
        n(1, 2, "Impact", "spell_fire_meteorstorm", 3, "Gives your Fire spells a 3/7/10% chance to stun the target for 2 sec."),
        n(2, 0, "Burning Soul", "spell_fire_fire", 3, "Gives your Fire spells a 23/47/70% chance to not lose casting time when you take damage and reduces the threat caused by your Fire spells by 10/20/30%."),
        n(2, 1, "Improved Flamestrike", "spell_fire_selfdestruct", 3, "Increases the critical strike chance of your Flamestrike spell by 5/10/15%."),
        n(2, 2, "Pyroblast", "spell_fire_fireball02", 1, "125 Mana · 35 yd range · 6 sec cast. Hurls an immense fiery boulder that causes 100 to 132 Fire damage and an additional 44 Fire damage over 12 sec."),
        n(2, 3, "Improved Fire Blast", "spell_fire_lavaspawn", 2, "Reduces the cooldown of your Fire Blast spell by 1/2 sec and increases its range by 8/15 yards."),
        n(3, 0, "Improved Scorch", "spell_fire_soulburn", 3, "Your Scorch spell has a 33/67/100% chance to cause your target to be vulnerable to Fire damage. This vulnerability increases all Fire damage you deal to your target by 3% and lasts 30 sec, stacking up to 5 times."),
        n(3, 1, "Improved Fire Ward", "spell_fire_firearmor", 2, "Causes your Fire Ward to have a 10/20% chance to reflect Fire spells while active."),
        n(3, 2, "Heating Up", "spell_fire_firebolt", 1, "Non-periodic critical strikes with Fireball, Frostfire Bolt, Fire Blast, and Scorch reduce the cast time of your next Pyroblast cast within 20 sec by 25%, stacking up to 3 times. Fire Blast grants an additional stack every time it deals damage.", "2:2"),
        n(3, 3, "Master of Elements", "spell_fire_masterofelements", 3, "Your Fire and Frost critical strikes will refund 10/20/30% of their base mana cost."),
        n(4, 1, "Critical Mass", "spell_nature_wispheal", 3, "Increases the critical strike chance of your Fire spells by 2/4/6%."),
        n(4, 2, "Blast Wave", "spell_holy_excorcism_02", 1, "215 Mana · Instant · 45 sec cooldown. A wave of flame radiates outward from the caster, damaging all enemies caught within the blast for 153 to 185 Fire damage, and Dazing them for 50% reduced movement speed for 6 sec."),
        n(5, 2, "Fire Power", "spell_fire_immolation", 3, "Increases the damage done by your Fire spells by 1/2/3% per your Fire effects on the target, up to a maximum increase of 4/8/12%. Effects which mix multiple schools of magic do not qualify."),
        n(6, 1, "Combustion", "spell_fire_sealoffire", 1, "Instant · 3 min cooldown. When activated, this spell causes each of your Fire damage spell hits to increase your critical strike chance with Fire damage spells by 10%. This effect lasts until you have caused 3 non-periodic critical strikes with Fire spells.", "4:1"),
      ],
    },
    {
      name: "Frost",
      icon: "spell_frost_frostbolt02",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Frost Warding", "spell_frost_frostward", 2, "Increases the Armor and resistances granted by your Frost Armor and Ice Armor spells by 15/30%, gives your Frost Ward a 10/20% chance to negate the warded damage spell, and increases the amount absorbed by your Ice Barrier and Frost Ward by 10/20%."),
        n(0, 1, "Improved Frostbolt", "spell_frost_frostbolt02", 5, "Reduces the casting time of your Frostbolt spell by 0.1/0.2/0.3/0.4/0.5 sec."),
        n(0, 2, "Precision", "spell_ice_magicdamage", 3, "Improves your chance to hit with all spells by 2/4/6%."),
        n(1, 0, "Ice Shards", "spell_frost_iceshard", 5, "Increases the critical strike damage bonus of your Frost spells by 20/40/60/80/100%."),
        n(1, 1, "Frostbite", "spell_frost_frostarmor", 3, "Gives your Chill effects a 5/10/15% chance to Freeze the target for 5 sec."),
        n(1, 2, "Improved Frost Nova", "spell_frost_freezingbreath", 2, "Reduces the cooldown of your Frost Nova spell by 2/4 sec."),
        n(1, 3, "Permafrost", "spell_frost_wisp", 3, "Increases the duration of your Chill effects by 11/22/33% and reduces the target's speed by an additional 3/7/10%."),
        n(2, 0, "Frost Channeling", "spell_frost_stun", 3, "Reduces the mana cost of your Frost spells by 5/10/15% and reduces the threat caused by your Frost spells by 10/20/30%."),
        n(2, 1, "Improved Blizzard", "spell_frost_icestorm", 3, "Adds a Chill effect to your Blizzard spell. This effect lowers the target's movement speed by 15/25/40% for 1.5 sec."),
        n(2, 2, "Ice Lance", "spell_frost_frostblast", 1, "45 Mana · 30 yd range · Instant · 8 sec cooldown. Deals 28 to 33 Frost damage to an enemy target. Deals 300% increased damage to Frozen targets."),
        n(3, 0, "Arctic Reach", "spell_shadow_darkritual", 2, "Increases the range of your Frostbolt, Ice Lance, and Blizzard spells and the radius of your Frost Nova and Cone of Cold spells by 10/20%."),
        n(3, 1, "Ice Block", "spell_frost_frost", 1, "15 Mana · Instant · 5 min cooldown. You become encased in a block of ice, protecting you from all physical attacks and spells for 10 sec, but during that time you cannot attack, move, or cast spells."),
        n(3, 3, "Shatter", "spell_frost_frostshock", 3, "Increases the critical strike chance of all your spells against Frozen targets by 17/33/50%."),
        n(4, 0, "Improved Cone of Cold", "spell_frost_glacier", 3, "Increases the damage dealt by your Cone of Cold spell by 12/23/35%."),
        n(4, 1, "Cold Snap", "spell_frost_wizardmark", 1, "Instant · 10 min cooldown. Finishes the remaining cooldown on all your other Frost spells."),
        n(4, 2, "Fingers of Frost", "ability_mage_wintersgrasp", 2, "Gives your Chill effects a 15% chance to grant you the Fingers of Frost effect, which treats your next 2 spells cast as if the target were Frozen. Lasts 15 sec.", "2:2"),
        n(5, 2, "Winter's Chill", "spell_frost_chillingblast", 5, "Gives your Frostbolt and Fingers of Frost empowered Ice Lance spells a 20/40/60/80/100% chance to apply Winter's Chill, increasing the target's damage taken from your next Cone of Cold by 20% and it gains an additional 7% of your spell damage, stacking up to 5 times. Frostbolt's chance is reduced for ranks with shorter base cast times."),
        n(6, 1, "Ice Barrier", "spell_ice_lament", 1, "305 Mana · Instant · 30 sec cooldown. Shield yourself, absorbing (537 + 10% of Frost Spell Power) damage and increasing your Frost damage by 15% for 1 min. While shielded, your Frost damage is increased by an additional 5% and you do not lose casting time when you take damage.", "4:1"),
      ],
    },
  ],

  Warlock: [
    {
      name: "Affliction",
      icon: "spell_shadow_deathcoil",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Improved Life Tap", "spell_shadow_burningspirit", 2, "Increases the amount of Mana awarded by your Life Tap spell by 10/20%."),
        n(0, 1, "Suppression", "spell_shadow_unsummonbuilding", 5, "Improves your chance to hit by 1/2/3/4/5% and reduces all threat you generate by 4/8/12/16/20%."),
        n(0, 2, "Improved Corruption", "spell_shadow_abominationexplosion", 5, "Reduces the casting time of your Corruption spell by 0.4/0.8/1.2/1.6/2 sec and increases the damage it deals by 2/4/6/8/10%."),
        n(1, 0, "Grim Reach", "spell_shadow_callofbone", 2, "Increases the range of your Affliction spells by 10/20%."),
        n(1, 1, "Soul Harvest", "inv_elemental_primal_shadow", 2, "Killing a non-trivial target afflicted by your Drain Soul increases your Mana regeneration by 50/100% for 10 sec and allows 50/100% of normal Mana regeneration to continue while casting."),
        n(1, 2, "Improved Drains", "spell_shadow_haunting", 3, "Increases Health drained, damage done, or Mana drained by your Drain Life, Drain Soul, and Drain Mana spells by 7/13/20%."),
        n(2, 0, "Improved Bane of Agony", "spell_shadow_curseofsargeras", 2, "Increases the damage done by your Bane of Agony by 5/10%."),
        n(2, 1, "Fel Concentration", "spell_shadow_fingerofdeath", 3, "Gives your Drain Life, Drain Mana, Drain Soul, and Wrack spells a 23/47/70% chance to not lose casting time when you take damage."),
        n(2, 2, "Amplify Curse", "spell_shadow_contagion", 1, "Instant · 3 min cooldown. Increases the effect of your next Curse of Weakness or Bane of Agony by 50%, or your next Curse of Exhaustion by 20%. Lasts 30 sec."),
        n(2, 3, "Pandemic", "spell_shadow_unstableaffliction_2", 3, "Increases the critical strike damage bonus of your Corruption, Bane of Agony, Bane of Doom, Drain Soul, Drain Life, Siphon Life, and Wrack spells by 33/67/100%."),
        n(3, 0, "Malevolence", "spell_shadow_focusedpower", 5, "Increases the critical effect chance of your Shadow spells by 1/2/3/4/5%."),
        n(3, 1, "Nightfall", "spell_shadow_twilight", 2, "Gives your Corruption, Drain Soul, Drain Life, and Wrack spells a 2/4% chance to cause you to enter a Shadow Trance after damaging the opponent. The Shadow Trance reduces the casting time of your next Shadow Bolt spell by 100%."),
        n(3, 2, "Curse of Exhaustion", "spell_shadow_grimward", 1, "8% of base mana · 30 yd range · Instant. Reduces the target's movement speed by 30% for 12 sec. Only one Curse per Warlock can be active on any one target.", "2:2"),
        n(4, 1, "Siphon Life", "spell_shadow_requiem", 1, "150 Mana · 30 yd range · Instant. Transfers 11 health from the target to the caster every 3 sec. Lasts 30 sec."),
        n(4, 2, "Soul Siphon", "spell_shadow_lifedrain02", 3, "Increases the damage done or health drained by your Drain Life, Drain Soul, and Wrack spells by 4/8/12% per each of your Corruption, Siphon Life, and Bane of Agony effects active on the target, up to a maximum increase of 12/24/36%."),
        n(5, 2, "Shadow Mastery", "spell_shadow_shadetruesight", 5, "Increases the damage dealt or life drained by your Shadow spells by 2/4/6/8/10%."),
        n(6, 1, "Wrack", "ability_deathknight_hemorrhagicfever", 1, "200 Mana · 30 yd range · Channeled. Tears the target apart from within for 6 sec, inflicting 60 Shadow damage every 1 sec. While channeling, your Siphon Life, Corruption, and Bane of Agony effects on the target deal their periodic damage 100% faster.", "4:1"),
      ],
    },
    {
      name: "Demonology",
      icon: "spell_shadow_metamorphosis",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Improved Health Funnel", "spell_shadow_lifedrain", 2, "Increases the amount of health transferred by your Health Funnel spell by 20/40%, reduces its health cost by 15/30%, and reduces all threat your Health Funnel generates by 50/100%. Allows Health Funnel to be used regardless of your demon's health."),
        n(0, 1, "Improved Imp", "spell_shadow_summonimp", 3, "Increases the damage of your Imp's Firebolt spell by 10/20/30% and the effect of its Fire Shield spell by 10/20/30%."),
        n(0, 2, "Demonic Embrace", "spell_shadow_metamorphosis", 5, "Increases your total Stamina by 3/6/9/12/15%."),
        n(0, 3, "Unholy Power", "spell_shadow_shadowworddominate", 5, "Increases all damage done by your Imp, Voidwalker, Succubus, Incubus, and Felhunter pets by 2/4/6/8/10%."),
        n(1, 0, "Demonic Aegis", "spell_shadow_ragingscream", 2, "Increases the effectiveness of your Demon Skin and Demon Armor spells by 15/30%."),
        n(1, 1, "Improved Voidwalker", "spell_shadow_summonvoidwalker", 3, "Increases the effectiveness of your Voidwalker's Torment, Consume Shadows, Sacrifice, and Suffering spells by 10/20/30%."),
        n(1, 2, "Fel Vitality", "spell_shadow_demonictactics", 3, "Increases the maximum health and Mana of your Imp, Voidwalker, Succubus, Incubus, and Felhunter by 5/10/15%, and increases your maximum Mana by 5/10/15%."),
        n(1, 3, "Demonic Energies", "spell_shadow_felmending", 2, "You heal your pet for 8/15% of all spell damage you deal. When you gain Mana from Life Tap, your summoned demon gains 50/100% of the Mana you gain."),
        n(2, 0, "Improved Sayaad", "ability_warlock_randomizesuccubusincubus", 3, "Increases the effect of your Succubus' and Incubus' Lash of Pain and Soothing Kiss spells by 10/20/30%, and increases the duration of your Succubus' and Incubus' Seduction and Lesser Invisibility spells by 10/20/30%."),
        n(2, 1, "Demonic Sacrifice", "spell_shadow_psychicscream", 1, "100 yd range · Instant. When activated, sacrifices your summoned Demon to enhance the opposing aspect of your power, granting you an effect that lasts 2 hrs. The effect is canceled if any Demon is summoned.\\n\\nImp: Increases your Shadow damage by 15%.\\n\\nVoidwalker: Restores 2% of your total Mana every 4 sec.\\n\\nSuccubus/Incubus: Increases your Fire damage by 15%.\\n\\nFelhunter: Restores 3% of your total Health every 4 sec."),
        n(2, 2, "Master Summoner", "spell_shadow_impphaseshift", 2, "Reduces the casting time of your Imp, Voidwalker, Succubus, Incubus, and Felhunter Summoning spells by 2/4 sec and the Mana cost by 20/40%."),
        n(3, 0, "Decimation", "spell_fire_fireball02", 2, "Reduces the cooldown of your Soul Fire spell by 45/90%. When you cast Shadow Bolt or Searing Pain on an enemy below 35% health, they deal 3/6% increased damage, and for the next 10 sec your Soul Fire spell has its cast time reduced by 20/40% and costs no Soul Shards."),
        n(3, 2, "Fel Domination", "spell_nature_removecurse", 1, "Instant · 5 min cooldown. Your next Imp, Voidwalker, Succubus, Incubus, or Felhunter Summon spell has its casting time reduced by 5.5 sec and its Mana cost reduced by 50%.", "2:2"),
        n(3, 3, "Demonic Brand", "ability_demonhunter_chaoticimprint_fire", 3, "Your Searing Pain generates 17/33/50% less threat and brands the target for 10 sec. Your pet's next 2/4/6 attacks against the target deal (65 + 7.8% of the higher of Fire and Shadow Spell Power) to (68 + 7.8% of the higher of Fire and Shadow Spell Power) Fire or Shadow damage based on the pet. If Shadow damage is dealt, it has high threat."),
        n(4, 0, "Improved Felhunter", "spell_shadow_summonfelhunter", 3, "Increases the Attack Power reduction of your Felhunter's Tainted Blood, the healing of its Devour Magic, and the detection level of its Paranoia by 10/20/30%, and reduces the cooldown of its Spell Lock by 2/4/6 sec."),
        n(4, 1, "Soul Link", "spell_shadow_gathershadows", 1, "20% of base mana · 100 yd range · Instant. When active, 30% of all damage taken by the caster is taken by your Imp, Voidwalker, Succubus, Incubus, or Felhunter Demon instead. In addition, both the Demon and the master will inflict 3% more damage. Lasts as long as the Demon is active.", "2:1"),
        n(4, 2, "Demonic Knowledge", "spell_shadow_improvedvampiricembrace", 3, "Increases your spell damage and your Demon pet's spell damage by up to 33/67/100% of your level while you have a summoned Demon pet active."),
        n(5, 2, "Master Demonologist", "spell_shadow_shadowpact", 5, "Grants both the Warlock and the summoned demon an effect as long as that demon is active.\\n\\nImp - Increases Fire damage done by 2/4/6/8/10%.\\n\\nVoidwalker - Reduces Physical damage taken by 2/4/6/8/10%.\\n\\nSuccubus/Incubus - Increases Shadow damage done by 2/4/6/8/10%.\\n\\nFelhunter - Reduces Magic damage taken by 2/4/6/8/10%."),
        n(6, 1, "Demonic Pact", "inv_ability_soulharvesterwarlock_demonicsoul", 1, "Your Demonic Sacrifice effect is no longer cancelled by summoning a different Demon pet. Resummoning the sacrificed pet will still cancel the effect.", "4:1"),
      ],
    },
    {
      name: "Destruction",
      icon: "spell_shadow_rainoffire",
      role: "Caster DPS",
      nodes: [
        n(0, 0, "Destructive Reach", "spell_shadow_corpseexplode", 2, "Increases the range of your Destruction spells by 10/20%."),
        n(0, 1, "Improved Shadow Bolt", "spell_shadow_shadowbolt", 5, "Your Shadow Bolt critical strikes increase Shadow damage taken by the target from your attacks by 4/8/12/16/20% for 12 sec."),
        n(0, 2, "Bane", "spell_shadow_deathpact", 5, "Reduces the casting time of your Shadow Bolt, Immolate, and Incinerate spells by 0.1/0.2/0.3/0.4/0.5 sec and your Soul Fire spell by 0.4/0.8/1.2/1.6/2 sec."),
        n(1, 0, "Molten Skin", "ability_mage_moltenarmor", 5, "Reduces all damage taken by 2/4/6/8/10%."),
        n(1, 1, "Cataclysm", "spell_fire_windsofwoe", 3, "Reduces the Mana cost of your Destruction spells by 3/6/10%."),
        n(1, 2, "Aftermath", "spell_fire_fire", 5, "Increases the initial damage of your Immolate spell by 10/20/30/40/50% and your Conflagrate spell has a 20/40/60/80/100% chance to Daze the target, reducing the target's movement speed by 50% for 5 sec."),
        n(2, 1, "Ruin", "spell_shadow_shadowwordpain", 5, "Increases the critical strike damage bonus of your Destruction spells by 20/40/60/80/100%."),
        n(2, 2, "Shadowburn", "spell_shadow_scourgebuild", 1, "105 Mana · 30 yd range · Instant · 15 sec cooldown. Instantly blasts the target for 65 to 74 Shadow damage. If a non-trivial target dies within 8 sec of being hit with Shadowburn, the caster gains a Soul Shard."),
        n(3, 0, "Intensity", "spell_fire_lavaspawn", 3, "Gives your Destruction spells a 23/47/70% chance to not lose casting time when you take damage."),
        n(3, 1, "Agonizing Flames", "spell_fire_soulburn", 3, "Increases the critical strike chance of your Searing Pain spell by 3/7/10% and the damage done by all your Destruction spells by 3/7/10%."),
        n(3, 2, "Conflagrate", "spell_fire_fireball", 1, "100 Mana · 30 yd range · Instant · 10 sec cooldown. Ignites a target that is already afflicted by your Immolate spell, dealing 87 to 112 Fire damage and consuming your Immolate effect."),
        n(4, 0, "Pyroclasm", "spell_fire_volcano", 2, "Gives your Soul Fire spell a 13/26% chance to Stun the target for 3 sec, and your Rain of Fire and Hellfire spells a 13/26% chance over their duration to Stun targets they damage for 3 sec.", "3:0"),
        n(4, 1, "Bane of Havoc", "ability_warlock_baneofhavoc", 1, "5% of base mana · 30 yd range · Instant. Afflicts the target for 5 min, causing 15% of all damage done by the Warlock to other targets to also be dealt to the cursed target. Bane of Havoc is limited to 1 target, and only one Bane per Warlock can be active on any one target."),
        n(4, 2, "Fire and Brimstone", "spell_fire_meteorstorm", 3, "Increases the critical strike chance of your Conflagrate spell by 8/17/25%.", "3:2"),
        n(5, 2, "Shadow and Flame", "spell_fire_playingwithfire", 5, "Hitting an enemy with Conflagrate increases all Shadow damage you deal by 4/8/12/16/20% for 20 sec, and hitting an enemy with Shadowburn increases all Fire damage you deal by 4/8/12/16/20% for 20 sec. In addition, Conflagrate has a 20/40/60/80/100% chance not to consume Immolate, and Shadowburn has a 20/40/60/80/100% chance to instantly refund a Soul Shard."),
        n(6, 1, "Incinerate", "spell_fire_burnout", 1, "205 Mana · 30 yd range · 2.5 sec cast. Deals 99 to 115 Fire damage to your target and an additional 25% damage if the target is afflicted by Immolate.", "4:1"),
      ],
    },
  ],

  Druid: [
    {
      name: "Balance",
      icon: "spell_nature_starfall",
      role: "Caster DPS",
      nodes: [
        n(0, 1, "Starlight Wrath", "spell_nature_abolishmagic", 5, "Reduces the cast time of your Wrath and Starfire spells by 0.1/0.2/0.3/0.4/0.5 sec and the Mana cost of your Wrath spell by 10/20/30/40/50%."),
        n(0, 2, "Genesis", "spell_arcane_arcane03", 5, "Increases the periodic damage and healing done by your spells and abilities by 2/4/6/8/10%."),
        n(1, 0, "Moonglow", "spell_nature_sentinal", 3, "Reduces the Mana cost of your damaging spells by 8/17/25%."),
        n(1, 1, "Moon and Stars", "spell_nature_starfall", 2, "Increases the damage and critical strike chance of your Moonfire spell by 5/10% and gives your Starfire spell a 50/100% chance not to lose casting time from taking damage."),
        n(1, 2, "Nature's Majesty", "inv_staff_01", 2, "Increases your critical strike chance with spells and melee attacks by 2/4%."),
        n(1, 3, "Nature's Reach", "spell_nature_naturetouchgrow", 2, "Increases the range of your offensive Balance spells by 10/20% and improves your chance to hit by 2/4%."),
        n(2, 0, "Improved Entangling Roots", "spell_nature_stranglevines", 3, "Increases the damage done by your Entangling Roots spell by 25/50/75%, and its victims can take up to 25/50/75% more damage without interrupting the effect."),
        n(2, 2, "Nature's Splendor", "spell_nature_natureresistancetotem", 1, "Increases the duration of your Moonfire and Rejuvenation spells by 3 sec, your Regrowth spell by 6 sec, and your Insect Swarm spell by 2 sec."),
        n(3, 0, "Insect Swarm", "spell_nature_insectswarm", 1, "45 Mana · 30 yd range · Instant. The enemy target is swarmed by insects, decreasing their chance to hit with attacks by 2% and causing 48 Nature damage over 12 sec."),
        n(3, 1, "Vengeance", "spell_nature_purge", 5, "Increases the critical strike damage bonus of your Arcane and Nature spells by 20/40/60/80/100%.", "1:1"),
        n(3, 2, "Improved Starfire", "spell_arcane_starfire", 2, "Your Starfire spell has a 8/15% chance to stun its target for 3 sec."),
        n(4, 0, "Overgrowth", "inv_misc_herb_15", 2, "Increases the maximum number of targets you may have affected by Entangling Roots by 1/2."),
        n(4, 1, "Nature's Grace", "spell_nature_naturesblessing", 1, "All non-periodic spell criticals grace you with a blessing of nature, increasing your spellcasting speed and reducing your global cooldown by 10% for 3 sec."),
        n(4, 2, "Eclipse", "ability_druid_eclipse", 3, "Increases the critical strike chance of your Wrath spell by 7/13/20%, and your Wrath spell reduces the cast time of your next 2 Starfire spells by 0.17/0.33/0.5 sec. Stores up to 4 charges. Lasts 15 sec."),
        n(5, 1, "Dreamstate", "ability_druid_dreamstate", 5, "When you cast Innervate on a target other than yourself, you gain 20/40/60/80/100% of the effect as well."),
        n(6, 1, "Moonkin Form", "spell_nature_forceofnature", 1, "35% of base mana · Instant. Shapeshift into Moonkin Form, increasing Arcane and Nature damage done by 10%, Omen of Clarity's chance to trigger by 100%, Armor contribution from items by 360%, and all party or raid members within 45 yards have their Critical Strike chance increased by 3%. Also protects the caster from Polymorph effects and prevents the use of healing spells.\\n\\nThe act of shapeshifting frees the caster of Polymorph and Movement Impairing effects."),
      ],
    },
    {
      name: "Feral Combat",
      icon: "ability_racial_bearform",
      role: "Tank / Melee",
      nodes: [
        n(0, 1, "Ferocity", "ability_hunter_pet_hyena", 5, "Reduces the cost of your Maul, Primal Bite, Swipe, Claw, and Rake abilities by 1/2/3/4/5 Rage or Energy."),
        n(0, 2, "Furor", "spell_holy_blessingofstamina", 5, "Gives you a 20/40/60/80/100% chance to gain 10 Rage when shapeshifting into Bear Form or Dire Bear Form. Shapeshifting into Cat Form restores 20/40/60/80/100% of the Energy you had when last in Cat Form, plus 2/4/6/8/10 Energy per second spent outside Bear Form or Dire Bear Form, up to 20/40/60/80/100 Energy."),
        n(1, 0, "Feral Swiftness", "spell_nature_spiritwolf", 2, "Increases your movement speed while in Cat Form by 15/30%, and increases your chance to Dodge by 2/4%."),
        n(1, 1, "Feral Instinct", "ability_ambush", 3, "Increases damage done by your Swipe ability by 30% and reduces the chance enemies have to detect you while Prowling as if you were 3 levels higher."),
        n(1, 2, "Brutal Impact", "ability_druid_bash", 2, "Increases the stun duration of your Bash and Pounce abilities by 0.5/1 sec and reduces the cooldown of Bash by 15/30 sec."),
        n(1, 3, "Thick Hide", "inv_misc_pelt_bear_03", 3, "While in Bear Form, Cat Form, Dire Bear Form, or Moonkin Form, you gain 1/2/3 additional base Armor per level and another 1/2/3 base Armor for each point of defense skill beyond five times your level. This amount can be further increased by multipliers from those forms."),
        n(2, 0, "Shredding Attacks", "spell_shadow_vampiricaura", 3, "Reduces the Energy cost of your Shred ability by 6/12/18 and reduces the Rage cost of your Lacerate ability by 1/2/3."),
        n(2, 1, "Savage Fury", "ability_druid_ravage", 2, "Increases the damage caused by your Claw, Rake, Shred, Maul, and Swipe abilities by 5/10%."),
        n(2, 2, "Feral Charge", "ability_hunter_pet_bear", 1, "5 Rage · 25 yd range · Instant · 15 sec cooldown. Requires Bear Form, Dire Bear Form.\\nCharge an enemy, immobilizing them and interrupting any spell they are casting for 4 sec.\\n\\nLeap behind an enemy."),
        n(2, 3, "Sharpened Claws", "inv_misc_monsterclaw_04", 2, "Increases your critical strike chance while in Bear Form, Dire Bear Form, or Cat Form by 3/6%."),
        n(3, 0, "Predatory Strikes", "ability_hunter_pet_cat", 3, "Increases your melee Attack Power in Cat Form, Bear Form, and Dire Bear Form by 50/100/150% of your level."),
        n(3, 1, "Lacerate", "ability_druid_lacerate", 1, "15 Rage · Melee Range · Instant. Lacerates the enemy target, making them bleed for 20 damage over 15 sec plus 20% weapon damage per existing application of Lacerate on the target. Causes a high amount of threat. This effect stacks up to 5 times on the same target.", "2:1"),
        n(3, 2, "Predatory Discipline", "spell_druid_savagery", 1, "Your Ferocious Bite ability no longer converts extra Energy into damage, but still deals extra damage based on your excess Energy."),
        n(3, 3, "Blood Frenzy", "ability_ghoulfrenzy", 2, "Gives you a 50/100% chance to gain an additional 5 Rage any time you get a critical strike while in Bear Form or Dire Bear Form. In addition, your non-periodic critical strikes from Cat Form abilities that generate Combo Points have a 50/100% chance to add an additional Combo Point.", "2:3"),
        n(4, 1, "Leader of the Pack", "spell_nature_unyeildingstamina", 1, "While in Cat Form, Bear Form, or Dire Bear Form, the Leader of the Pack increases the Critical Strike chance of all party or raid members within 45 yards by 3%."),
        n(4, 3, "Natural Instinct", "ability_druid_predatoryinstincts", 2, "Increases the critical strike damage bonus of your melee abilities by 10/20% and increases your spell healing by 12/25% of your Intellect."),
        n(5, 0, "Rend and Tear", "ability_druid_primalagression", 5, "Increases damage done by your melee abilities on Bleeding targets by 3/6/9/12/15%.", "3:0"),
        n(5, 3, "Natural Reaction", "ability_bullrush", 5, "Increases your dodge chance by 2/4/6/8/10%, and gives you a 20/40/60/80/100% chance to gain 5 Rage each time you dodge."),
        n(6, 1, "Primal Bite", "ability_racial_cannibalize", 1, "20 Rage · Melee Range · Instant · 6 sec cooldown. Bite the target, dealing 100% normal damage plus 42 and generating a high amount of threat.", "4:1"),
        n(6, 2, "Shifting Power", "spell_druid_displacement", 1, "55% of base mana · Instant · 8 sec cooldown. Instantly convert 55% of Base Mana into 40 Energy. Shifting Power's cost is reduced by effects that reduce the cost of Shapeshifting.", "3:2"),
      ],
    },
    {
      name: "Restoration",
      icon: "spell_nature_healingtouch",
      role: "Healer",
      nodes: [
        n(0, 1, "Nature's Focus", "spell_nature_healingwavegreater", 5, "Gives your Arcane and Nature spells a 14/28/42/56/70% chance to not lose casting time when you take damage."),
        n(0, 2, "Heart of the Wild", "spell_holy_blessingofagility", 5, "Increases your Intellect by 2/4/6/8/10%. In addition, while in Bear Form or Dire Bear Form your Stamina is increased by 4/8/12/16/20% and while in Cat Form your Strength is increased by 2/4/6/8/10%."),
        n(1, 0, "Naturalist", "spell_nature_healingtouch", 5, "Reduces the cast time of your Healing Touch and Wild Growth spells by 0.1/0.2/0.3/0.4/0.5 sec and increases all damage you deal by 2/4/6/8/10%."),
        n(1, 1, "Reflection", "spell_frost_windwalkon", 3, "Allows 17/33/50% of your Mana regeneration to continue while casting."),
        n(1, 2, "Natural Shapeshifter", "spell_nature_wispsplode", 3, "Reduces the mana cost of all shapeshifting by 10/20/30%."),
        n(2, 1, "Subtlety", "ability_eyeoftheowl", 3, "Reduces the threat generated by your Nature and Arcane spells by 10/20/30%."),
        n(2, 2, "Gift of Nature", "spell_nature_protectionformnature", 5, "Increases the effect of all your healing spells by 2/4/6/8/10%."),
        n(2, 3, "Bloom", "inv_misc_herb_felblossom", 1, "When your Rejuvenation or Regrowth spell expires due to its duration, the target is instantly healed for an amount equal to 100% of your Spirit. If either spell expires due to being dispelled, the target is healed for 50% of your Spirit instead."),
        n(3, 1, "Tranquil Spirit", "spell_holy_elunesgrace", 5, "Reduces the mana cost of your Healing Touch and Tranquility spells by 2/4/6/8/10%."),
        n(3, 2, "Improved Rejuvenation", "spell_nature_rejuvenation", 3, "Increases the effect of your Rejuvenation spell by 5/10/15%."),
        n(3, 3, "Swiftmend", "inv_relics_idolofrejuvenation", 1, "20% of base mana · 40 yd range · Instant · 15 sec cooldown. Instantly heals a target with your active Rejuvenation or Regrowth effect for an amount equal to the full duration of the periodic effect."),
        n(4, 0, "Nature's Swiftness", "spell_nature_ravenform", 1, "Instant · 3 min cooldown. When activated, your next Nature spell becomes an instant cast spell.", "1:0"),
        n(4, 1, "Living Spirit", "spell_nature_giftofthewaterspirit", 3, "Increases your Spirit by 5/10/15%."),
        n(4, 3, "Improved Tranquility", "spell_nature_tranquility", 2, "Reduces threat caused by Tranquility by 50/100% and its cooldown by 30/60%."),
        n(5, 2, "Improved Regrowth", "spell_nature_resistnature", 5, "Increases the critical effect chance of your Regrowth spell by 10/20/30/40/50%.", "3:2"),
        n(6, 1, "Wild Growth", "ability_druid_flourish", 1, "550 Mana · 40 yd range · 3 sec cast · 6 sec cooldown. Heals the target and their party for 336 over 7 sec. Party members must be within 43.5 yards of target. The amount healed is applied quickly at first, and slows down as Wild Growth reaches its full duration.", "4:1"),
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
      label: "Fury / Arms (17 / 34 / 0)",
      summary: "17 / 34 / 0",
      trees: [
        {"0:0": 3, "0:1": 5, "0:2": 3, "1:0": 2, "1:1": 3, "1:3": 1},
        {"0:1": 5, "0:2": 5, "1:1": 5, "1:2": 5, "2:0": 3, "2:1": 1, "2:2": 3, "2:3": 5, "3:0": 2},
        {},
      ],
    },
    {
      label: "Arms Mortal Strike (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        {"0:0": 3, "0:1": 5, "0:2": 3, "1:0": 2, "1:1": 3, "1:3": 2, "2:1": 1, "2:2": 3, "3:0": 1, "3:1": 3, "3:2": 2, "4:0": 2, "4:1": 1},
        {"0:1": 5, "0:2": 5, "1:1": 5, "1:2": 5},
        {},
      ],
    },
    {
      label: "Protection Tank (11 / 5 / 35)",
      summary: "11 / 5 / 35",
      trees: [
        {"0:0": 3, "0:1": 5, "0:2": 3},
        {"0:1": 5},
        {"0:0": 2, "0:1": 5, "0:2": 3, "1:0": 5, "1:2": 3, "1:3": 3, "2:0": 1, "2:1": 2, "2:2": 3, "2:3": 3, "3:0": 3, "3:1": 1, "3:2": 1},
      ],
    },
  ],
  Paladin: [
    {
      label: "Holy Healer (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "1:2": 5, "1:3": 2, "2:0": 1, "2:1": 5, "2:2": 2, "3:0": 1},
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "1:3": 2, "2:0": 1, "2:1": 2},
        {},
      ],
    },
    {
      label: "Protection Tank (11 / 31 / 9)",
      summary: "11 / 31 / 9",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 1},
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "1:3": 2, "2:0": 1, "2:1": 3, "2:2": 2, "2:3": 5, "3:0": 1, "3:1": 2},
        {"0:1": 5, "0:2": 4},
      ],
    },
    {
      label: "Retribution DPS (11 / 9 / 31)",
      summary: "11 / 9 / 31",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 1},
        {"0:1": 5, "0:2": 4},
        {"0:1": 5, "0:2": 5, "1:0": 2, "1:1": 3, "1:2": 3, "2:0": 3, "2:1": 2, "2:2": 1, "2:3": 2, "3:0": 2, "3:1": 1, "3:3": 2},
      ],
    },
  ],
  Hunter: [
    {
      label: "Marksmanship Raid (20 / 31 / 0)",
      summary: "20 / 31 / 0",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 2, "1:1": 3, "1:2": 2, "2:0": 2, "2:1": 1},
        {"0:0": 3, "0:1": 5, "0:2": 5, "1:0": 3, "1:1": 5, "1:2": 5, "2:0": 2, "2:1": 3},
        {},
      ],
    },
    {
      label: "Beast Mastery (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 2, "1:1": 3, "1:2": 2, "2:0": 2, "2:1": 1, "2:2": 5, "3:0": 2, "3:2": 4},
        {"0:0": 3, "0:1": 5, "0:2": 5, "1:0": 3, "1:1": 4},
        {},
      ],
    },
  ],
  Rogue: [
    {
      label: "Combat Swords (19 / 32 / 0)",
      summary: "19 / 32 / 0",
      trees: [
        {"0:0": 3, "0:1": 2, "0:2": 5, "1:0": 3, "1:1": 2, "1:3": 3, "2:0": 1},
        {"0:0": 3, "0:1": 2, "0:2": 5, "1:0": 3, "1:1": 3, "1:2": 3, "1:3": 2, "2:0": 2, "2:1": 1, "2:3": 2, "3:0": 2, "3:1": 1, "3:2": 2, "3:3": 1},
        {},
      ],
    },
    {
      label: "Assassination (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        {"0:0": 3, "0:1": 2, "0:2": 5, "1:0": 3, "1:1": 2, "1:3": 3, "2:0": 2, "2:1": 1, "2:2": 2, "3:0": 5, "3:1": 1, "3:2": 2},
        {"0:0": 3, "0:1": 2, "0:2": 5, "1:0": 3, "1:1": 3, "1:2": 3, "1:3": 1},
        {},
      ],
    },
  ],
  Priest: [
    {
      label: "Discipline / Holy (31 / 20 / 0)",
      summary: "31 / 20 / 0",
      trees: [
        {"0:0": 5, "0:1": 2, "0:2": 5, "1:0": 3, "1:1": 3, "1:2": 5, "1:3": 2, "2:0": 3, "2:1": 1, "2:2": 2},
        {"0:0": 3, "0:1": 3, "0:2": 5, "1:1": 5, "1:2": 4},
        {},
      ],
    },
    {
      label: "Shadow DPS (13 / 0 / 38)",
      summary: "13 / 0 / 38",
      trees: [
        {"0:0": 5, "0:1": 2, "0:2": 5, "1:0": 1},
        {},
        {"0:0": 5, "0:1": 5, "0:2": 5, "1:0": 5, "1:2": 2, "1:3": 2, "2:1": 2, "2:2": 1, "2:3": 2, "3:0": 5, "3:1": 1, "3:2": 3},
      ],
    },
  ],
  Shaman: [
    {
      label: "Restoration Raid (0 / 5 / 46)",
      summary: "0 / 5 / 46",
      trees: [
        {},
        {"0:0": 2, "0:1": 3},
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 3, "1:2": 5, "1:3": 2, "2:0": 3, "2:1": 3, "2:2": 1, "3:0": 5, "3:1": 5, "3:2": 1, "4:1": 3, "4:2": 1, "5:2": 1},
      ],
    },
    {
      label: "Elemental / Resto (30 / 0 / 21)",
      summary: "30 / 0 / 21",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 5, "1:2": 3, "1:3": 3, "2:0": 1, "2:1": 3, "3:0": 2},
        {},
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 3, "1:2": 5},
      ],
    },
  ],
  Mage: [
    {
      label: "Arcane / Frost (18 / 0 / 33)",
      summary: "18 / 0 / 33",
      trees: [
        {"0:0": 2, "0:1": 5, "0:2": 3, "1:0": 2, "1:1": 2, "1:2": 4},
        {},
        {"0:0": 2, "0:1": 5, "0:2": 3, "1:0": 5, "1:1": 3, "1:2": 2, "1:3": 3, "2:0": 3, "2:1": 3, "2:2": 1, "3:0": 2, "3:1": 1},
      ],
    },
    {
      label: "Fire Raid (17 / 31 / 3)",
      summary: "17 / 31 / 3",
      trees: [
        {"0:0": 2, "0:1": 5, "0:2": 3, "1:0": 2, "1:1": 2, "1:2": 3},
        {"0:1": 5, "0:2": 5, "1:0": 5, "1:1": 2, "1:2": 3, "2:0": 3, "2:1": 3, "2:2": 1, "2:3": 2, "3:0": 2},
        {"0:0": 2, "0:1": 1},
      ],
    },
  ],
  Warlock: [
    {
      label: "Affliction / Destro (30 / 0 / 21)",
      summary: "30 / 0 / 21",
      trees: [
        {"0:0": 2, "0:1": 5, "0:2": 5, "1:0": 2, "1:1": 2, "1:2": 3, "2:0": 2, "2:1": 3, "2:2": 1, "2:3": 3, "3:0": 2},
        {},
        {"0:0": 2, "0:1": 5, "0:2": 5, "1:0": 5, "1:1": 3, "1:2": 1},
      ],
    },
    {
      label: "Destruction Raid (17 / 0 / 34)",
      summary: "17 / 0 / 34",
      trees: [
        {"0:0": 2, "0:1": 5, "0:2": 5, "1:0": 2, "1:1": 2, "1:2": 1},
        {},
        {"0:0": 2, "0:1": 5, "0:2": 5, "1:0": 5, "1:1": 3, "1:2": 5, "2:1": 5, "2:2": 1, "3:0": 3},
      ],
    },
  ],
  Druid: [
    {
      label: "Feral / Resto (0 / 30 / 21)",
      summary: "0 / 30 / 21",
      trees: [
        {},
        {"0:1": 5, "0:2": 5, "1:0": 2, "1:1": 3, "1:2": 2, "1:3": 3, "2:0": 3, "2:1": 2, "2:2": 1, "2:3": 2, "3:0": 2},
        {"0:1": 5, "0:2": 5, "1:0": 5, "1:1": 3, "1:2": 3},
      ],
    },
    {
      label: "Restoration Healer (20 / 0 / 31)",
      summary: "20 / 0 / 31",
      trees: [
        {"0:1": 5, "0:2": 5, "1:0": 3, "1:1": 2, "1:2": 2, "1:3": 2, "2:0": 1},
        {},
        {"0:1": 5, "0:2": 5, "1:0": 5, "1:1": 3, "1:2": 3, "2:1": 3, "2:2": 5, "2:3": 1, "3:1": 1},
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
    const defLow = def.name.trim().toLowerCase();
    const matched =
      incoming?.trees?.find((t) => {
        const tLow = t.name.trim().toLowerCase();
        return tLow === defLow || tLow.startsWith(defLow) || defLow.startsWith(tLow);
      }) ||
      (incoming?.trees?.length === defs.length ? incoming.trees[idx] : undefined);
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
