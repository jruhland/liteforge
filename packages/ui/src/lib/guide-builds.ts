import {
  buildEmptyLegacyTrees,
  CLASS_TALENT_TREES,
  deriveDefaultTalentOrder,
  FOREVER_LEGACY_PRESETS,
  FOREVER_LEGACY_TREES,
  normalizeLegacyTrees,
  normalizeTalentsForClass,
  sumTreeRanks,
  talentNodeKey,
} from "./armory-talents";
import type {
  ArmoryEquippedItem,
  ArmoryTalentOrderStep,
  ArmoryTalentsPayload,
  ArmoryTalentTreeAllocation,
} from "./types";

/**
 * Compact declarative talent-order step: `[treeIdx, "tier:col", rankCount]`.
 * Expands into a validated 1..51 point sequence (`ArmoryTalentOrderStep[]`) and
 * builds the exact `ArmoryTalentsPayload` automatically.
 */
export type TalentOrderSegment = readonly [number, string, number];

export interface BisGearSlotEntry {
  slot: number;
  slotLabel: string;
  itemId: number;
  name: string;
  source: string;
  enchant?: string;
  /** True when the item is BoE or crafted and worth tracking on the Auction House. */
  tradable?: boolean;
  alt?: {
    itemId: number;
    name: string;
    source: string;
  };
}

export interface BisBuildGuide {
  id: string; // e.g. "fury", "prot", "mm"
  presetKey: string; // e.g. "bis-warrior-fury"
  classId: string; // lowercase e.g. "warrior"
  className: string; // canonical e.g. "Warrior"
  specName: string;
  role: string;
  summary: string;
  statPriority: string;
  consumables: string[];
  rotation: string[];
  /** Explicit point-by-point 51-pt order for the spec's endgame talent tree. */
  talentSegments: TalentOrderSegment[];
  /** Recommended Forever Legacy Perk preset index (`FOREVER_LEGACY_PRESETS`). */
  legacyPresetIndex: number;
  preRaidBis: BisGearSlotEntry[];
  phase1Bis: BisGearSlotEntry[];
}

export interface LevelingBuildGuide {
  id: string; // e.g. "arms", "bm"
  presetKey: string; // e.g. "leveling-warrior-arms"
  classId: string;
  className: string;
  specName: string;
  role: string;
  summary: string;
  statPriority: string;
  rotation: string[];
  trainAlways: string[];
  skipToSaveGold: string[];
  /** Explicit Level 10 → Level 60 point-by-point talent order (51 pts). */
  talentSegments: TalentOrderSegment[];
  /** Recommended Forever Legacy Perk preset index (`FOREVER_LEGACY_PRESETS`). */
  legacyPresetIndex: number;
}

export interface GuideClassMeta {
  id: string;
  name: string;
  color: string;
  icon: string;
}

export const GUIDE_CLASSES: GuideClassMeta[] = [
  { id: "warrior", name: "Warrior", color: "#c69b6d", icon: "classicon_warrior" },
  { id: "paladin", name: "Paladin", color: "#f48cba", icon: "classicon_paladin" },
  { id: "hunter", name: "Hunter", color: "#aad372", icon: "classicon_hunter" },
  { id: "rogue", name: "Rogue", color: "#fff468", icon: "classicon_rogue" },
  { id: "priest", name: "Priest", color: "#ffffff", icon: "classicon_priest" },
  { id: "shaman", name: "Shaman", color: "#0070dd", icon: "classicon_shaman" },
  { id: "mage", name: "Mage", color: "#3fc7eb", icon: "classicon_mage" },
  { id: "warlock", name: "Warlock", color: "#8788ee", icon: "classicon_warlock" },
  { id: "druid", name: "Druid", color: "#ff7c0a", icon: "classicon_druid" },
];

export function buildTalentsFromSegments(
  className: string,
  segments: TalentOrderSegment[],
  legacyPresetIndex = 0,
): ArmoryTalentsPayload {
  const treeDefs = CLASS_TALENT_TREES[className] || CLASS_TALENT_TREES.Warrior;
  const ranksPerTree: Record<string, number>[] = treeDefs.map(() => ({}));
  const pointOrder: ArmoryTalentOrderStep[] = [];

  for (const [treeIdx, key, count] of segments) {
    if (!ranksPerTree[treeIdx]) continue;
    for (let i = 0; i < count; i++) {
      ranksPerTree[treeIdx][key] = (ranksPerTree[treeIdx][key] || 0) + 1;
      pointOrder.push({ treeIdx, key });
    }
  }

  const trees: ArmoryTalentTreeAllocation[] = treeDefs.map((def, idx) => ({
    name: def.name,
    icon: def.icon,
    points: sumTreeRanks(ranksPerTree[idx]),
    ranks: ranksPerTree[idx],
  }));

  const legPreset =
    FOREVER_LEGACY_PRESETS[legacyPresetIndex] ?? FOREVER_LEGACY_PRESETS[0];
  const legTrees: ArmoryTalentTreeAllocation[] = legPreset
    ? FOREVER_LEGACY_TREES.map((def, idx) => {
        const src = legPreset.trees[idx] || {};
        const clean: Record<string, number> = {};
        for (const nd of def.nodes) {
          const k = talentNodeKey(nd.tier, nd.col);
          const v = src[k] || 0;
          if (v > 0) clean[k] = Math.min(nd.maxRank, v);
        }
        return {
          name: def.name,
          icon: def.icon,
          points: sumTreeRanks(clean),
          ranks: clean,
        };
      })
    : buildEmptyLegacyTrees();
  const legOrder = deriveDefaultTalentOrder(FOREVER_LEGACY_TREES, legTrees);
  const legNorm = normalizeLegacyTrees(legTrees, legOrder);

  return normalizeTalentsForClass(className, {
    specName: "",
    summary: trees.map((t) => t.points).join(" / "),
    trees,
    pointOrder,
    legacyTrees: legNorm.legacyTrees,
    legacySummary: legNorm.legacySummary,
    legacyOrder: legNorm.legacyOrder,
  });
}

export function buildEquipmentSeedFromBis(
  slots: BisGearSlotEntry[],
): ArmoryEquippedItem[] {
  return slots.map((s) => ({
    slot: s.slot,
    itemId: s.itemId,
    name: s.name,
    quality: 3,
    itemLevel: 60,
    reqLevel: 60,
    icon: "",
    equipLoc: "",
    typeLabel: "",
    subtypeLabel: "",
    enchantId: 0,
    enchantText: s.enchant || "",
  }));
}

// ============================================================================
// 1–60 Leveling Build Guides (Client-Verified WoW Forever 1.60.1 Talent Trees)
// Every build has an explicit, prerequisite-legal Level 10 → 60 talent sequence.
// ============================================================================

export const LEVELING_BUILD_GUIDES: LevelingBuildGuide[] = [
  // ---- HUNTER ----
  {
    id: "bm",
    presetKey: "leveling-hunter-bm",
    classId: "hunter",
    className: "Hunter",
    specName: "Beast Mastery (1–60)",
    role: "Ranged DPS / Solo Pet",
    summary:
      "Fastest, zero-downtime 1–60 solo leveling spec. Rush pet threat, Ferocity, Intimidation, and Bestial Wrath at 40, then finish with Marksmanship Lethal Attacks & Efficiency.",
    statPriority: "Ranged Weapon DPS > Agility > Stamina > Intellect",
    rotation: [
      "Send your pet in with Hunter's Mark up so it locks immediate threat.",
      "Apply Serpent Sting early, then weave Auto Shot cleanly between movement.",
      "Use Bestial Wrath + Intimidation on elites or double pulls.",
      "Feign Death to drop bad pulls and drink/eat zero downtime.",
    ],
    trainAlways: [
      "Hunter's Mark & Serpent Sting",
      "Mend Pet, Revive Pet & Pet Training",
      "Aspect of the Cheetah (20) & Aspect of the Hawk",
      "Feign Death (30) & Multi-Shot",
      "Bestial Wrath (40)",
    ],
    skipToSaveGold: [
      "Wing Clip ranks past 1",
      "Eyes of the Beast & Beast Lore",
      "Track Hidden / niche Track spells",
      "High-rank Mongoose Bite & Raptor Strike",
    ],
    legacyPresetIndex: 1,
    // 31 BM / 20 MM (51 pts)
    talentSegments: [
      [0, "0:1", 5], // Lv 10-14: Deadly Aspects 5/5
      [0, "0:2", 5], // Lv 15-19: Endurance Training 5/5
      [0, "1:0", 2], // Lv 20-21: Focused Fire 2/2
      [0, "2:1", 1], // Lv 22: Bestial Swiftness 1/1
      [0, "2:0", 2], // Lv 23-24: Pathfinding 2/2
      [0, "2:2", 5], // Lv 25-29: Unleashed Fury 5/5
      [0, "3:2", 5], // Lv 30-34: Ferocity 5/5
      [0, "4:1", 1], // Lv 35: Intimidation 1/1 (req 2:1)
      [0, "4:0", 2], // Lv 36-37: Spirit Bond 2/2
      [0, "4:3", 2], // Lv 38-39: Bestial Discipline 2/2
      [0, "6:1", 1], // Lv 40: Bestial Wrath 1/1 (req 4:1)
      [1, "0:2", 5], // Lv 41-45: Lethal Attacks 5/5
      [1, "1:1", 5], // Lv 46-50: Efficiency 5/5
      [1, "1:2", 5], // Lv 51-55: Careful Aim 5/5
      [1, "3:2", 5], // Lv 56-60: Mortal Shots 5/5 (req 1:2)
    ],
  },

  // ---- WARRIOR ----
  {
    id: "arms",
    presetKey: "leveling-warrior-arms",
    classId: "warrior",
    className: "Warrior",
    specName: "Arms 2H Cleave (1–60)",
    role: "Melee DPS (2H)",
    summary:
      "Slow two-handed cleave build built around Cruelty, Anger Management, Sweeping Strikes, and Mortal Strike. Always prioritize your highest top-end 2H weapon.",
    statPriority: "2H Weapon DPS > Strength > Stamina > Agility",
    rotation: [
      "Keep Battle Shout up and open every pull with Charge.",
      "Use Overpower immediately on dodges and Sweeping Strikes on 2-mob pulls.",
      "Press Mortal Strike on cooldown at 40+ and dump extra rage into Whirlwind.",
      "Use Rank 1 Hamstring to kite melee mobs between slow 2H swings.",
    ],
    trainAlways: [
      "Battle Shout, Heroic Strike & Overpower",
      "Hamstring (Rank 1) & Charge",
      "Sweeping Strikes (30) & Whirlwind (36)",
      "Mortal Strike (40) & Execute",
      "Berserker Rage & Intercept",
    ],
    skipToSaveGold: [
      "Thunder Clap ranks past 1",
      "Hamstring ranks past 1",
      "Mocking Blow & Challenging Shout",
      "Early Slam ranks",
    ],
    legacyPresetIndex: 1,
    // 31 Arms / 20 Fury (51 pts)
    talentSegments: [
      [1, "0:2", 5], // Lv 10-14: Cruelty 5/5
      [0, "0:2", 3], // Lv 15-17: Improved Rend 3/3
      [0, "0:0", 2], // Lv 18-19: Improved Heroic Strike 2/3
      [0, "1:1", 3], // Lv 20-22: Improved Tactical Mastery 3/3
      [0, "1:3", 2], // Lv 23-24: Improved Overpower 2/2
      [0, "2:1", 1], // Lv 25: Anger Management 1/1 (req 1:1)
      [0, "2:2", 3], // Lv 26-28: Deep Wounds 3/3 (req 0:2)
      [0, "1:0", 1], // Lv 29: Improved Charge 1/2
      [0, "3:1", 3], // Lv 30-32: Two-Handed Weapon Specialization 3/3
      [0, "3:2", 2], // Lv 33-34: Impale 2/2 (req 2:2)
      [0, "4:1", 1], // Lv 35: Sweeping Strikes 1/1
      [0, "4:2", 5], // Lv 36-40: Weaponmaster 5/5
      [0, "4:0", 2], // Lv 41-42: Bloodthrill 2/2
      [0, "3:0", 1], // Lv 43: Spearing Strike 1/1
      [0, "5:0", 1], // Lv 44: Improved Slam 1/2
      [0, "6:1", 1], // Lv 45: Mortal Strike 1/1 (req 4:1)
      [1, "0:1", 5], // Lv 46-50: Booming Voice 5/5
      [1, "1:2", 5], // Lv 51-55: Unbridled Wrath 5/5
      [1, "2:3", 5], // Lv 56-60: Enrage 5/5
    ],
  },
  {
    id: "prot",
    presetKey: "leveling-warrior-prot",
    classId: "warrior",
    className: "Warrior",
    specName: "Protection Dungeon Tank (1–60)",
    role: "Dungeon Tank",
    summary:
      "Fast dungeon-cleave tank build centered on Shield Specialization rage generation, Last Stand, Improved Revenge, and Shield Slam.",
    statPriority: "Stamina > Strength > Block Value > Agility",
    rotation: [
      "Keep Battle Shout & Demoralizing Shout active before pulls.",
      "Use Shield Block to force Revenge procs and press Revenge every time it lights up.",
      "Lead with Shield Slam at 40+ and weave Sunder Armor on kill targets.",
      "Save Taunt, Shield Bash, and Concussion Blow for caster interrupts & peels.",
    ],
    trainAlways: [
      "Sunder Armor, Revenge & Taunt",
      "Shield Block, Shield Bash & Disarm",
      "Battle Shout & Demoralizing Shout",
      "Last Stand & Shield Slam (40)",
    ],
    skipToSaveGold: [
      "Slam & high-rank Heroic Strike",
      "Rend ranks past 14",
      "Hamstring past Rank 1",
    ],
    legacyPresetIndex: 1,
    // 11 Arms / 5 Fury / 35 Prot (51 pts)
    talentSegments: [
      [2, "0:1", 5], // Lv 10-14: Shield Specialization 5/5
      [2, "1:0", 5], // Lv 15-19: Anticipation 5/5
      [2, "2:0", 1], // Lv 20: Last Stand 1/1
      [2, "2:1", 2], // Lv 21-22: Master of Defense 2/2 (req 0:1)
      [2, "2:3", 3], // Lv 23-25: Defiance 3/3
      [2, "3:0", 3], // Lv 26-28: Improved Sunder Armor 3/3
      [2, "1:2", 3], // Lv 29-31: Improved Revenge 3/3
      [2, "3:1", 1], // Lv 32: Vanguard 1/1
      [2, "4:1", 1], // Lv 33: Concussion Blow 1/1
      [2, "4:2", 3], // Lv 34-36: Focused Rage 3/3
      [2, "5:2", 5], // Lv 37-41: Bastion 5/5
      [2, "6:1", 1], // Lv 42: Shield Slam 1/1 (req 4:1)
      [2, "0:0", 2], // Lv 43-44: Improved Bloodrage 2/2
      [1, "0:2", 5], // Lv 45-49: Cruelty 5/5
      [0, "0:0", 3], // Lv 50-52: Improved Heroic Strike 3/3
      [0, "0:1", 2], // Lv 53-54: Deflection 2/5
      [0, "1:1", 3], // Lv 55-57: Improved Tactical Mastery 3/3
      [0, "1:0", 2], // Lv 58-59: Improved Charge 2/2
      [0, "2:1", 1], // Lv 60: Anger Management 1/1 (req 1:1)
    ],
  },

  // ---- MAGE ----
  {
    id: "frost",
    presetKey: "leveling-mage-frost",
    classId: "mage",
    className: "Mage",
    specName: "Frost Shatter & AoE (1–60)",
    role: "Ranged DPS / AoE Control",
    summary:
      "Unrivaled control, mana efficiency, and AoE farming. Rush Improved Frostbolt, Shatter, Ice Block, and Ice Barrier, then finish with Arcane Concentration (Clearcasting).",
    statPriority: "Intellect > Spell Power > Stamina > Spirit",
    rotation: [
      "Pre-cast Ice Barrier; open with max-range Frostbolt.",
      "Root approaching melee with Rank 1 Frost Nova → step back → Shatter Frostbolt + Ice Lance / Cone of Cold.",
      "Use Improved Blizzard on 3+ grouped melee pulls for huge XP/hr.",
      "Use Cold Snap and Evocation on cooldown to eliminate drinking downtime.",
    ],
    trainAlways: [
      "Frostbolt (every rank) & Frost Nova (Rank 1 only!)",
      "Blink (20), Evocation (20) & Conjure Water/Food",
      "Blizzard & Cone of Cold",
      "Ice Block (30) & Ice Barrier (40)",
    ],
    skipToSaveGold: [
      "Fireball & Arcane Missiles past 14",
      "Frost Nova ranks past 1",
      "Dampen Magic & Amplify Magic",
    ],
    legacyPresetIndex: 1,
    // 18 Arcane / 0 Fire / 33 Frost (51 pts)
    talentSegments: [
      [2, "0:1", 5], // Lv 10-14: Improved Frostbolt 5/5
      [2, "0:2", 3], // Lv 15-17: Precision 3/3
      [2, "1:2", 2], // Lv 18-19: Improved Frost Nova 2/2
      [2, "1:0", 5], // Lv 20-24: Ice Shards 5/5
      [2, "2:0", 3], // Lv 25-27: Frost Channeling 3/3
      [2, "2:2", 1], // Lv 28: Ice Lance 1/1
      [2, "2:1", 2], // Lv 29-30: Improved Blizzard 2/3
      [2, "3:3", 3], // Lv 31-33: Shatter 3/3
      [2, "3:1", 1], // Lv 34: Ice Block 1/1
      [2, "3:0", 2], // Lv 35-36: Arctic Reach 2/2
      [2, "4:1", 1], // Lv 37: Cold Snap 1/1
      [2, "4:2", 2], // Lv 38-39: Fingers of Frost 2/2 (req 2:2)
      [2, "6:1", 1], // Lv 40: Ice Barrier 1/1
      [2, "1:3", 2], // Lv 41-42: Permafrost 2/3
      [0, "0:1", 5], // Lv 43-47: Improved Channeling 5/5
      [0, "1:2", 5], // Lv 48-52: Arcane Concentration 5/5
      [0, "2:1", 3], // Lv 53-55: Arcane Impact 3/3
      [0, "1:0", 2], // Lv 56-57: Arcane Subtlety 2/2
      [0, "3:2", 3], // Lv 58-60: Arcane Meditation 3/3 (req 1:2)
    ],
  },

  // ---- PRIEST ----
  {
    id: "shadow",
    presetKey: "leveling-priest-shadow",
    classId: "priest",
    className: "Priest",
    specName: "Shadow Wand & Spirit Tap (1–60)",
    role: "Ranged DPS / Zero-Drink Sustain",
    summary:
      "The smoothest caster leveling build in WoW: open immediately with Wand Specialization (2/2) + Spirit Tap (5/5) for nonstop pulling, then drive straight down Shadow to Shadowform.",
    statPriority: "Wand DPS > Spirit > Spell Power > Intellect",
    rotation: [
      "Pre-shield with Power Word: Shield and keep Inner Fire + Fortitude active.",
      "Open with Mind Blast → Shadow Word: Pain → Mind Flay.",
      "Finish mobs with your Wand so Spirit Tap triggers inside the 5-second rule.",
      "Toggle Shadowform at 40 for massive shadow damage & physical mitigation.",
    ],
    trainAlways: [
      "Power Word: Shield & Shadow Word: Pain",
      "Mind Blast & Mind Flay",
      "Inner Fire & Power Word: Fortitude",
      "Flash Heal / Renew & Shadowform (40)",
    ],
    skipToSaveGold: [
      "Smite & Holy Fire past 20",
      "Mind Vision, Fade & Mana Burn",
      "High-rank Lesser Heal once Flash Heal unlocks",
    ],
    legacyPresetIndex: 1,
    // 13 Disc / 0 Holy / 38 Shadow (51 pts)
    talentSegments: [
      [0, "0:1", 2], // Lv 10-11: Wand Specialization 2/2
      [2, "0:2", 5], // Lv 12-16: Spirit Tap 5/5
      [2, "0:0", 5], // Lv 17-21: Shadow Focus 5/5
      [2, "1:2", 2], // Lv 22-23: Improved Shadow Word: Pain 2/2
      [2, "1:0", 3], // Lv 24-26: Improved Mind Blast 3/5
      [2, "2:2", 1], // Lv 27: Mind Flay 1/1
      [2, "2:3", 2], // Lv 28-29: Improved Mind Flay 2/2 (req 2:2)
      [2, "1:3", 2], // Lv 30-31: Shadow Reach 2/2
      [2, "3:1", 1], // Lv 32: Vampiric Embrace 1/1
      [2, "3:2", 3], // Lv 33-35: Shadow Weaving 3/3
      [2, "3:0", 5], // Lv 36-40: Dark Inspiration 5/5
      [2, "5:2", 5], // Lv 41-45: Darkness 5/5
      [2, "6:1", 1], // Lv 46: Shadowform 1/1 (req 3:1)
      [2, "4:2", 2], // Lv 47-48: Devouring Contagion 2/2
      [2, "4:0", 1], // Lv 49: Silence 1/1
      [0, "0:2", 5], // Lv 50-54: Twin Disciplines 5/5
      [0, "1:2", 3], // Lv 55-57: Mental Strength 3/5
      [0, "2:3", 3], // Lv 58-60: Meditation 3/3
    ],
  },

  // ---- ROGUE ----
  {
    id: "combat",
    presetKey: "leveling-rogue-combat",
    classId: "rogue",
    className: "Rogue",
    specName: "Combat Swords (1–60)",
    role: "Melee DPS (Dual-Wield)",
    summary:
      "Reliable front-facing dual-wield leveling with Riposte disarms, Blade Flurry cleave, Hack and Slash sword procs, and Adrenaline Rush.",
    statPriority: "Main-Hand Weapon DPS > Agility > Strength > Stamina",
    rotation: [
      "Keep Instant Poison on both weapons; open with Sinister Strike.",
      "Keep Slice and Dice rolling with 1–2 combo points.",
      "Press Riposte immediately whenever you parry to disarm and burst cheaply.",
      "Pair Blade Flurry + Adrenaline Rush + Evasion on 2-mob pulls.",
    ],
    trainAlways: [
      "Sinister Strike, Eviscerate & Slice and Dice",
      "Riposte, Evasion, Sprint & Vanish",
      "Blade Flurry (30) & Adrenaline Rush (40)",
      "Instant Poison (always latest rank)",
    ],
    skipToSaveGold: [
      "Backstab & Ambush while Combat",
      "Early Rupture & Garrote ranks",
      "Feint & Distract extras",
    ],
    legacyPresetIndex: 1,
    // 19 Assassination / 32 Combat (51 pts)
    talentSegments: [
      [1, "0:1", 2], // Lv 10-11: Efficient Strikes 2/2
      [1, "0:0", 3], // Lv 12-14: Coup de Grace 3/3
      [1, "1:1", 3], // Lv 15-17: Deflection 3/3
      [1, "1:2", 3], // Lv 18-20: Precision 3/3
      [1, "2:1", 1], // Lv 21: Riposte 1/1 (req 1:1)
      [1, "2:0", 2], // Lv 22-23: Endurance 2/2
      [1, "1:3", 1], // Lv 24: Improved Sprint 1/2
      [1, "3:2", 2], // Lv 25-26: Weapon Expertise 2/2 (req 1:2)
      [1, "3:3", 3], // Lv 27-29: Aggression 3/3
      [1, "4:1", 1], // Lv 30: Blade Flurry 1/1
      [1, "4:0", 2], // Lv 31-32: Dual Wield Specialization 2/2
      [1, "4:2", 5], // Lv 33-37: Hack and Slash 5/5
      [1, "5:2", 3], // Lv 38-40: Flash of Steel 3/5
      [1, "6:1", 1], // Lv 41: Adrenaline Rush 1/1 (req 4:1)
      [0, "0:2", 5], // Lv 42-46: Malice 5/5
      [0, "0:1", 2], // Lv 47-48: Remorseless Attacks 2/2
      [0, "1:0", 3], // Lv 49-51: Ruthlessness 3/3
      [0, "1:3", 3], // Lv 52-54: Improved Slice and Dice 3/3
      [0, "2:2", 2], // Lv 55-56: Lethality 2/2 (req 0:2)
      [0, "2:0", 2], // Lv 57-58: Vigor 2/2
      [0, "3:0", 2], // Lv 59-60: Vile Poisons 2/5
    ],
  },

  // ---- WARLOCK ----
  {
    id: "affliction",
    presetKey: "leveling-warlock-affliction",
    classId: "warlock",
    className: "Warlock",
    specName: "Affliction Drain Tank (1–60)",
    role: "Ranged DPS / Self-Sustain",
    summary:
      "Unstoppable chain-pulling drain-tank build. Instant Corruption + Improved Drains + Fel Concentration + Siphon Life let you Life Tap freely and never stop to drink.",
    statPriority: "Spell Power > Stamina > Shadow Power > Intellect",
    rotation: [
      "Open with Immolate → instant Corruption → Bane of Agony → Siphon Life.",
      "Channel Drain Life through Fel Concentration while DoTs melt the mob.",
      "Life Tap between pulls to convert regenerated HP straight into mana.",
      "Juggle extra adds with Fear / Howl of Terror cleanly.",
    ],
    trainAlways: [
      "Corruption, Immolate & Siphon Life",
      "Drain Life & Life Tap",
      "Fear, Howl of Terror & Death Coil",
      "Voidwalker / Felhunter key grimoires",
    ],
    skipToSaveGold: [
      "Curse of Recklessness / Tongues past 1",
      "Drain Mana & Detect Invisibility",
      "Early Rain of Fire & Searing Pain",
    ],
    legacyPresetIndex: 1,
    // 31 Affliction / 20 Demo (51 pts)
    talentSegments: [
      [0, "0:2", 5], // Lv 10-14: Improved Corruption 5/5
      [0, "0:0", 2], // Lv 15-16: Improved Life Tap 2/2
      [0, "0:1", 3], // Lv 17-19: Suppression 3/5
      [0, "1:2", 3], // Lv 20-22: Improved Drains 3/3
      [0, "1:1", 2], // Lv 23-24: Soul Harvest 2/2
      [0, "2:1", 3], // Lv 25-27: Fel Concentration 3/3
      [0, "2:0", 2], // Lv 28-29: Improved Bane of Agony 2/2
      [0, "3:1", 2], // Lv 30-31: Nightfall 2/2
      [0, "3:0", 3], // Lv 32-34: Malevolence 3/5
      [0, "4:1", 1], // Lv 35: Siphon Life 1/1
      [0, "5:2", 4], // Lv 36-39: Shadow Mastery 4/5
      [0, "6:1", 1], // Lv 40: Wrack 1/1 (req 4:1)
      [1, "0:2", 5], // Lv 41-45: Demonic Embrace 5/5
      [1, "0:3", 5], // Lv 46-50: Unholy Power 5/5
      [1, "1:2", 3], // Lv 51-53: Fel Vitality 3/3
      [1, "1:0", 2], // Lv 54-55: Demonic Aegis 2/2
      [1, "2:2", 2], // Lv 56-57: Master Summoner 2/2
      [1, "2:1", 1], // Lv 58: Demonic Sacrifice 1/1
      [1, "3:2", 1], // Lv 59: Fel Domination 1/1 (req 2:2)
      [1, "3:0", 1], // Lv 60: Decimation 1/2
    ],
  },

  // ---- PALADIN ----
  {
    id: "ret",
    presetKey: "leveling-paladin-ret",
    classId: "paladin",
    className: "Paladin",
    specName: "Retribution 2H (1–60)",
    role: "Melee DPS / Hybrid Sustain",
    summary:
      "Fast 2H solo leveling with Seal of Command, Pursuit of Justice movement speed, Two-Handed Weapon Specialization, and Unsealed Wrath.",
    statPriority: "2H Weapon DPS > Strength > Stamina > Agility",
    rotation: [
      "Keep Blessing of Might (or Wisdom) and Retribution Aura active.",
      "Maintain Seal of Command on slow 2H weapons and Judge into Hammer of Justice.",
      "Heal cleanly between pulls with Flash of Light / Holy Light.",
      "Use Divine Shield + Lay on Hands to trivialize dangerous elites.",
    ],
    trainAlways: [
      "Seal of Command, Seal of Righteousness & Judgement",
      "Blessing of Might / Wisdom & Retribution Aura",
      "Holy Light / Flash of Light & Cleanse",
      "Hammer of Justice, Divine Shield & Lay on Hands",
    ],
    skipToSaveGold: [
      "Turn Undead & Exorcism early ranks",
      "Seal of Light / Wisdom unless AoE pulling",
      "High-rank Hammer of Justice",
    ],
    legacyPresetIndex: 1,
    // 11 Holy / 9 Prot / 31 Ret (51 pts)
    talentSegments: [
      [2, "0:2", 5], // Lv 10-14: Benediction 5/5
      [2, "1:0", 2], // Lv 15-16: Improved Judgement 2/2
      [2, "1:1", 3], // Lv 17-19: Conviction 3/3
      [2, "2:2", 1], // Lv 20: Seal of Command 1/1
      [2, "2:3", 2], // Lv 21-22: Pursuit of Justice 2/2
      [2, "1:2", 3], // Lv 23-25: Sanctified Judgement 3/3
      [2, "3:3", 3], // Lv 26-28: Two-Handed Weapon Specialization 3/3
      [2, "3:1", 1], // Lv 29: Sacred Arbiter 1/1
      [2, "4:2", 3], // Lv 30-32: Vengeance 3/3 (req 2:2)
      [2, "4:1", 1], // Lv 33: Repentance 1/1
      [2, "2:0", 1], // Lv 34: Vindication 1/3
      [2, "5:2", 5], // Lv 35-39: Champion of the Light 5/5
      [2, "6:1", 1], // Lv 40: Unsealed Wrath 1/1 (req 4:1)
      [0, "0:2", 5], // Lv 41-45: Divine Strength 5/5
      [0, "1:2", 5], // Lv 46-50: Improved Seals 5/5
      [0, "2:0", 1], // Lv 51: Divine Favor 1/1
      [1, "0:2", 5], // Lv 52-56: Redoubt 5/5
      [1, "1:0", 3], // Lv 57-59: Precision 3/3
      [1, "1:3", 1], // Lv 60: Sacred Duty 1/2
    ],
  },
  {
    id: "prot",
    presetKey: "leveling-paladin-prot",
    classId: "paladin",
    className: "Paladin",
    specName: "Protection AoE Tank (1–60)",
    role: "AoE Pulls & Dungeon Tank",
    summary:
      "Multi-mob AoE grinding & dungeon tanking powered by Redoubt, Precision, Holy Shield, Reckoning, and Shieldsworn.",
    statPriority: "Stamina > Intellect > Strength > Spell Power",
    rotation: [
      "Keep Righteous Fury, Retribution Aura, and Blessing of Wisdom active.",
      "Open multi-pulls with Consecration and keep Holy Shield up on cooldown.",
      "Maintain Seal of Light or Wisdom to sustain HP & mana through big packs.",
    ],
    trainAlways: [
      "Consecration & Holy Shield",
      "Righteous Fury, Retribution Aura & Blessing of Wisdom",
      "Seal of Light & Hammer of Justice",
    ],
    skipToSaveGold: [
      "Seal of Command while tanking",
      "High-rank Judgement when mana-tight",
    ],
    legacyPresetIndex: 1,
    // 11 Holy / 31 Prot / 9 Ret (51 pts)
    talentSegments: [
      [1, "0:2", 5], // Lv 10-14: Redoubt 5/5
      [1, "1:0", 3], // Lv 15-17: Precision 3/3
      [1, "1:3", 2], // Lv 18-19: Sacred Duty 2/2
      [1, "2:2", 2], // Lv 20-21: Shield Specialization 2/2 (req 0:2)
      [1, "2:3", 5], // Lv 22-26: Toughness 5/5
      [1, "2:0", 1], // Lv 27: Templar's Bulwark 1/1
      [1, "3:1", 3], // Lv 28-30: Improved Righteous Fury 3/3
      [1, "4:1", 1], // Lv 31: Holy Shield 1/1
      [1, "4:2", 5], // Lv 32-36: Reckoning 5/5
      [1, "5:2", 3], // Lv 37-39: Iron Creed 3/3
      [1, "6:1", 1], // Lv 40: Shieldsworn 1/1 (req 4:1)
      [0, "0:1", 5], // Lv 41-45: Spiritual Focus 5/5
      [0, "0:2", 5], // Lv 46-50: Divine Strength 5/5
      [0, "2:0", 1], // Lv 51: Divine Favor 1/1
      [2, "0:2", 5], // Lv 52-56: Benediction 5/5
      [2, "1:1", 3], // Lv 57-59: Conviction 3/3
      [2, "1:0", 1], // Lv 60: Improved Judgement 1/2
    ],
  },

  // ---- DRUID ----
  {
    id: "feral",
    presetKey: "leveling-druid-feral",
    classId: "druid",
    className: "Druid",
    specName: "Feral Cat / Bear (1–60)",
    role: "Melee DPS / Hybrid Tank",
    summary:
      "Fast Cat Form movement with Feral Swiftness at 20, zero drinking downtime via shift-healing, and huge sustained damage with Leader of the Pack & Primal Bite.",
    statPriority: "Agility > Strength > Stamina > Intellect",
    rotation: [
      "Keep Mark of the Wild and Thorns up before engaging.",
      "Build combo points with Claw/Rake in Cat Form; close kills with Ferocious Bite.",
      "Shift out to Regrowth/Rejuvenation when needed while Energy regenerates.",
      "Use Bear Form + Feral Charge to tank dungeons or tough elites effortlessly.",
    ],
    trainAlways: [
      "Cat Form (20), Travel Form (30) & Bear Form",
      "Claw, Rake, Rip & Ferocious Bite",
      "Mark of the Wild, Thorns & Regrowth/Rejuvenation",
    ],
    skipToSaveGold: [
      "Moonfire past 20, Wrath & Starfire",
      "Entangling Roots past Rank 1",
      "Soothe Animal & Hibernate extras",
    ],
    legacyPresetIndex: 1,
    // 0 Balance / 31 Feral / 20 Resto (51 pts)
    talentSegments: [
      [1, "0:1", 5], // Lv 10-14: Ferocity 5/5
      [1, "0:2", 5], // Lv 15-19: Furor 5/5
      [1, "1:0", 2], // Lv 20-21: Feral Swiftness 2/2
      [1, "1:1", 3], // Lv 22-24: Feral Instinct 3/3
      [1, "2:1", 2], // Lv 25-26: Savage Fury 2/2
      [1, "2:3", 2], // Lv 27-28: Sharpened Claws 2/2
      [1, "2:2", 1], // Lv 29: Feral Charge 1/1
      [1, "3:0", 3], // Lv 30-32: Predatory Strikes 3/3
      [1, "3:3", 2], // Lv 33-34: Blood Frenzy 2/2 (req 2:3)
      [1, "4:1", 1], // Lv 35: Leader of the Pack 1/1
      [1, "5:0", 4], // Lv 36-39: Rend and Tear 4/5 (req 3:0)
      [1, "6:1", 1], // Lv 40: Primal Bite 1/1 (req 4:1)
      [2, "0:2", 5], // Lv 41-45: Heart of the Wild 5/5
      [2, "1:0", 5], // Lv 46-50: Naturalist 5/5
      [2, "1:2", 3], // Lv 51-53: Natural Shapeshifter 3/3
      [2, "2:2", 5], // Lv 54-58: Gift of Nature 5/5
      [2, "1:1", 2], // Lv 59-60: Reflection 2/3
    ],
  },

  // ---- SHAMAN ----
  {
    id: "enhancement",
    presetKey: "leveling-shaman-enhancement",
    classId: "shaman",
    className: "Shaman",
    specName: "Enhancement Melee (1–60)",
    role: "Melee DPS / Shock Hybrid",
    summary:
      "Front-loaded burst with Lightning Shield, Flurry attack speed, Stormstrike, and Maelstrom Weapon procs — leaving mana open for instant Healing Wave resets.",
    statPriority: "Weapon DPS > Strength > Agility > Intellect",
    rotation: [
      "Maintain Rockbiter (or Windfury at 30) and Lightning Shield before pulling.",
      "Open with Flame Shock / Earth Shock to front-load damage, then let melee + Flurry finish.",
      "Press Stormstrike on cooldown and spend Maelstrom Weapon stacks on instant Lightning Bolt or Healing Wave.",
    ],
    trainAlways: [
      "Rockbiter / Windfury Weapon (30)",
      "Earth Shock, Flame Shock & Lightning Shield",
      "Ghost Wolf (20) & Healing Wave",
      "Stormstrike",
    ],
    skipToSaveGold: [
      "High-rank Lightning Bolt / Chain Lightning early",
      "Sentry Totem & Far Sight",
      "Situational Resist Totems while leveling",
    ],
    legacyPresetIndex: 1,
    // 0 Ele / 31 Enh / 20 Resto (51 pts)
    talentSegments: [
      [1, "0:1", 5], // Lv 10-14: Thundering Strikes 5/5
      [1, "0:2", 5], // Lv 15-19: Ancestral Knowledge 5/5
      [1, "1:1", 3], // Lv 20-22: Mental Dexterity 3/3
      [1, "1:2", 3], // Lv 23-25: Improved Lightning Shield 3/3
      [1, "2:0", 3], // Lv 26-28: Elemental Weapons 3/3
      [1, "2:2", 1], // Lv 29: Shamanistic Focus 1/1
      [1, "3:2", 1], // Lv 30: Stormstrike 1/1
      [1, "3:1", 5], // Lv 31-35: Flurry 5/5 (req 1:1)
      [1, "4:1", 2], // Lv 36-37: Mental Quickness 2/2
      [1, "4:2", 2], // Lv 38-39: Improved Stormstrike 2/2 (req 3:2)
      [1, "6:1", 1], // Lv 40: Rage of the Farseer 1/1 (req 4:1)
      [2, "0:2", 5], // Lv 41-45: Tidal Focus 5/5
      [2, "0:1", 5], // Lv 46-50: Improved Healing Wave 5/5
      [2, "1:2", 5], // Lv 51-55: Totemic Focus 5/5
      [2, "2:2", 1], // Lv 56: Water Shield 1/1
      [2, "3:0", 4], // Lv 57-60: Tidal Mastery 4/5
    ],
  },
];

// ============================================================================
// Level 60 Best-in-Slot (BiS) Builds & Gear Guides (Pre-Raid & Phase 1 Raid)
// All itemIds verified against live WoW Forever Codex (`/api/v1/db/item/{id}`).
// ============================================================================

export const BIS_BUILD_GUIDES: BisBuildGuide[] = [
  // ---- WARRIOR: FURY DPS ----
  {
    id: "fury",
    presetKey: "bis-warrior-fury",
    classId: "warrior",
    className: "Warrior",
    specName: "Fury Dual-Wield DPS",
    role: "Melee DPS",
    summary:
      "Top single-target & cleave raid DPS. Hit 6% Hit with weapon skill (or 9% without), stack Crit & Attack Power, and chain Bloodthirst + Whirlwind inside Death Wish & Flurry windows.",
    statPriority: "Weapon Skill (305+) > Hit (6%/9%) > Crit > Attack Power / Strength",
    consumables: [
      "Elixir of the Mongoose",
      "Juju Power / Elixir of Giants",
      "Winterfall Firewater / Juju Might",
      "Elemental Sharpening Stone (OH)",
      "Mighty Rage Potion",
    ],
    rotation: [
      "Press Bloodthirst on cooldown (highest AP scaling button).",
      "Press Whirlwind on cooldown; prioritize Heroic Strike to queue off-hand hit smoothing.",
      "Pop Death Wish + Recklessness during Execute (<20% HP) with Mighty Rage Potion.",
    ],
    legacyPresetIndex: 0,
    // 17 Arms / 34 Fury
    talentSegments: [
      [1, "0:2", 5], // Cruelty 5/5
      [1, "0:1", 5], // Booming Voice 5/5
      [1, "1:2", 5], // Unbridled Wrath 5/5
      [1, "2:0", 3], // Furious Precision 3/3
      [1, "2:3", 2], // Enrage 2/5
      [1, "3:0", 5], // Dual Wield Spec 5/5
      [1, "3:1", 1], // Reckless Swings 1/1
      [1, "4:1", 1], // Death Wish 1/1
      [1, "4:0", 1], // Imp Berserker Rage 1/2
      [1, "5:0", 2], // Imp Whirlwind 2/2
      [1, "5:2", 3], // Flurry 3/3
      [1, "6:1", 1], // Bloodthirst 1/1 (req 4:1)
      [0, "0:2", 3], // Imp Rend 3/3
      [0, "0:0", 3], // Imp Heroic Strike 3/3
      [0, "1:1", 3], // Imp Tactical Mastery 3/3
      [0, "1:3", 2], // Imp Overpower 2/2
      [0, "2:1", 1], // Anger Management 1/1
      [0, "2:2", 3], // Deep Wounds 3/3
      [0, "3:2", 2], // Impale 2/2
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 12640, name: "Lionheart Helm", source: "Blacksmithing (BoE)", enchant: "+8 Strength", tradable: true, alt: { itemId: 13404, name: "Mask of the Unforgiven", source: "Stratholme Live" } },
      { slot: 2, slotLabel: "Neck", itemId: 15411, name: "Mark of Fordring", source: "Quest: In Dreams", alt: { itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" } },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Pyroguard Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron Rivendare", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 11726, name: "Savage Gladiator Chain", source: "BRD Arena — Gorosh", enchant: "+4 All Stats", alt: { itemId: 14637, name: "Cadaverous Armor", source: "Scholomance" } },
      { slot: 9, slotLabel: "Wrist", itemId: 12936, name: "Battleborn Armbraces", source: "UBRS — Warchief Rend", enchant: "+9 Strength", alt: { itemId: 13400, name: "Vambraces of the Sadist", source: "Stratholme Live" } },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+7 Strength / +15 Agi", tradable: true, alt: { itemId: 14551, name: "Edgemaster's Handguards", source: "World BoE (Non-Human/Orc)" } },
      { slot: 6, slotLabel: "Waist", itemId: 13959, name: "Omokk's Girth Restrainer", source: "LBRS Quest", alt: { itemId: 13142, name: "Brigam Girdle", source: "UBRS Trash" } },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true, alt: { itemId: 14554, name: "Cloudkeeper Legplates", source: "World BoE" } },
      { slot: 8, slotLabel: "Feet", itemId: 12555, name: "Battlechaser's Greaves", source: "BRD — High Interrogator", enchant: "Minor Speed", alt: { itemId: 14616, name: "Bloodmail Boots", source: "Scholomance" } },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon — Princess Theradras" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13098, name: "Painweaver Band", source: "UBRS — General Drakkisath" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD — Emperor / Angerforge" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest: General Drakkisath's Demise" },
      { slot: 16, slotLabel: "Main Hand", itemId: 12940, name: "Dal'Rend's Sacred Charge", source: "UBRS — Warchief Rend", enchant: "Crusader", alt: { itemId: 11684, name: "Ironfoe", source: "BRD — Emperor Thaurissan" } },
      { slot: 17, slotLabel: "Off Hand", itemId: 12939, name: "Dal'Rend's Tribal Guardian", source: "UBRS — Warchief Rend", enchant: "Crusader", alt: { itemId: 15806, name: "Mirah's Song", source: "Scholomance Quest" } },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East", alt: { itemId: 12651, name: "Blackcrow", source: "LBRS — Shadow Hunter Vosh'gajin" } },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 12640, name: "Lionheart Helm", source: "Blacksmithing (BoE)", enchant: "+8 Strength", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18404, name: "Onyxia Tooth Pendant", source: "Onyxia's Lair — Head Quest" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Pyroguard Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron Rivendare", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 11726, name: "Savage Gladiator Chain", source: "BRD Arena — Gorosh", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 12936, name: "Battleborn Armbraces", source: "UBRS — Warchief Rend", enchant: "+9 Strength" },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+7 Strength", tradable: true, alt: { itemId: 14551, name: "Edgemaster's Handguards", source: "World BoE (Non-Human/Orc)" } },
      { slot: 6, slotLabel: "Waist", itemId: 13959, name: "Omokk's Girth Restrainer", source: "LBRS Quest", alt: { itemId: 13142, name: "Brigam Girdle", source: "UBRS" } },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true, alt: { itemId: 14554, name: "Cloudkeeper Legplates", source: "World BoE" } },
      { slot: 8, slotLabel: "Feet", itemId: 12555, name: "Battlechaser's Greaves", source: "BRD — High Interrogator", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon — Princess Theradras" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13098, name: "Painweaver Band", source: "UBRS — General Drakkisath" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD — Emperor / Angerforge" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 17075, name: "Vis'kag the Bloodletter", source: "Onyxia's Lair — Onyxia", enchant: "Crusader", alt: { itemId: 17068, name: "Deathbringer", source: "Onyxia's Lair — Onyxia" } },
      { slot: 17, slotLabel: "Off Hand", itemId: 15806, name: "Mirah's Song", source: "Scholomance Quest", enchant: "Crusader", alt: { itemId: 12939, name: "Dal'Rend's Tribal Guardian", source: "UBRS" } },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East" },
    ],
  },

  // ---- WARRIOR: PROTECTION TANK ----
  {
    id: "prot",
    presetKey: "bis-warrior-prot",
    classId: "warrior",
    className: "Warrior",
    specName: "Protection Main Tank",
    role: "Raid Tank",
    summary:
      "High-mitigation, high-TPS raid tank pairing Defiance, Shield Slam, and Bastion with hit-capped threat pieces so DPS can open immediately.",
    statPriority: "Hit (6%/9%) > Stamina > Armor / Defense > Strength > Block Value",
    consumables: [
      "Flask of the Titans",
      "Elixir of Superior Defense",
      "Elixir of Fortitude",
      "Stoneshield Potion",
      "Elixir of the Mongoose",
    ],
    rotation: [
      "Open with Shield Slam → Revenge → Sunder Armor while keeping Shield Block up on melee bosses.",
      "Keep Demoralizing Shout and Thunder Clap active to cut incoming raid tank damage.",
      "Dump surplus rage into Heroic Strike without starving Shield Slam cooldowns.",
    ],
    legacyPresetIndex: 0,
    // 11 Arms / 5 Fury / 35 Prot
    talentSegments: [
      [2, "0:1", 5], [2, "0:0", 2], [2, "1:0", 5], [2, "1:2", 3],
      [2, "2:0", 1], [2, "2:1", 2], [2, "2:3", 3], [2, "3:0", 3],
      [2, "3:1", 1], [2, "4:1", 1], [2, "4:2", 3], [2, "5:2", 5],
      [2, "6:1", 1],
      [1, "0:2", 5],
      [0, "0:0", 3], [0, "0:1", 2], [0, "1:1", 3], [0, "1:0", 2], [0, "2:1", 1],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 12620, name: "Enchanted Thorium Helm", source: "Blacksmithing (BoE)", enchant: "+100 Health", tradable: true, alt: { itemId: 16731, name: "Helm of Valor", source: "Scholomance" } },
      { slot: 2, slotLabel: "Neck", itemId: 13091, name: "Medallion of Grand Marshal Morris", source: "World BoE", tradable: true },
      { slot: 3, slotLabel: "Shoulder", itemId: 14552, name: "Stockade Pauldrons", source: "World BoE", enchant: "+5 All Resistances", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18495, name: "Redoubt Cloak", source: "Dire Maul North", enchant: "+70 Armor" },
      { slot: 5, slotLabel: "Chest", itemId: 12895, name: "Breastplate of the Chromatic Flight", source: "UBRS Quest", enchant: "+100 Health", alt: { itemId: 18503, name: "Kromcrush's Chestplate", source: "Dire Maul North" } },
      { slot: 9, slotLabel: "Wrist", itemId: 16735, name: "Bracers of Valor", source: "UBRS Trash (BoE)", enchant: "+9 Stamina", tradable: true },
      { slot: 10, slotLabel: "Hands", itemId: 13072, name: "Stonegrip Gauntlets", source: "World BoE", enchant: "+7 Agility", tradable: true, alt: { itemId: 16737, name: "Gauntlets of Valor", source: "Stratholme" } },
      { slot: 6, slotLabel: "Waist", itemId: 13142, name: "Brigam Girdle", source: "UBRS Trash" },
      { slot: 7, slotLabel: "Legs", itemId: 12619, name: "Enchanted Thorium Leggings", source: "Blacksmithing (BoE)", enchant: "+100 Health", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 14549, name: "Boots of Avoidance", source: "World BoE", enchant: "Minor Speed", tradable: true },
      { slot: 11, slotLabel: "Ring 1", itemId: 11669, name: "Naglering", source: "BRD — Golem Lord Argelmach" },
      { slot: 12, slotLabel: "Ring 2", itemId: 15855, name: "Ring of Protection", source: "Quest: In Dreams" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11810, name: "Force of Will", source: "BRD — Emperor Thaurissan" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 17774, name: "Mark of the Chosen", source: "Maraudon Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18348, name: "Quel'Serrar", source: "Foror's Compendium + Onyxia", enchant: "Crusader", alt: { itemId: 15806, name: "Mirah's Song", source: "Scholomance Quest" } },
      { slot: 17, slotLabel: "Off Hand", itemId: 12602, name: "Draconian Deflector", source: "UBRS — General Drakkisath", enchant: "+7 Stamina", alt: { itemId: 1168, name: "Skullflame Shield", source: "World BoE" } },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16963, name: "Helm of Wrath", source: "Onyxia's Lair — Onyxia", enchant: "+100 Health" },
      { slot: 2, slotLabel: "Neck", itemId: 18404, name: "Onyxia Tooth Pendant", source: "Onyxia's Lair — Head Quest" },
      { slot: 3, slotLabel: "Shoulder", itemId: 14552, name: "Stockade Pauldrons", source: "World BoE", enchant: "+5 All Resistances", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18495, name: "Redoubt Cloak", source: "Dire Maul North", enchant: "+70 Armor" },
      { slot: 5, slotLabel: "Chest", itemId: 12895, name: "Breastplate of the Chromatic Flight", source: "UBRS Quest", enchant: "+100 Health" },
      { slot: 9, slotLabel: "Wrist", itemId: 16735, name: "Bracers of Valor", source: "UBRS (BoE)", enchant: "+9 Stamina", tradable: true },
      { slot: 10, slotLabel: "Hands", itemId: 13072, name: "Stonegrip Gauntlets", source: "World BoE", enchant: "+7 Agility", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 13142, name: "Brigam Girdle", source: "UBRS Trash" },
      { slot: 7, slotLabel: "Legs", itemId: 12619, name: "Enchanted Thorium Leggings", source: "Blacksmithing (BoE)", enchant: "+100 Health", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 14549, name: "Boots of Avoidance", source: "World BoE", enchant: "Minor Speed", tradable: true },
      { slot: 11, slotLabel: "Ring 1", itemId: 11669, name: "Naglering", source: "BRD — Argelmach" },
      { slot: 12, slotLabel: "Ring 2", itemId: 15855, name: "Ring of Protection", source: "Quest: In Dreams" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11810, name: "Force of Will", source: "BRD — Emperor" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 11815, name: "Hand of Justice", source: "BRD — Threat Swap" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18348, name: "Quel'Serrar", source: "Onyxia's Lair Quest", enchant: "Crusader" },
      { slot: 17, slotLabel: "Off Hand", itemId: 12602, name: "Draconian Deflector", source: "UBRS — Drakkisath", enchant: "+7 Stamina" },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East" },
    ],
  },

  // ---- HUNTER: MARKSMANSHIP RAID ----
  {
    id: "mm",
    presetKey: "bis-hunter-mm",
    classId: "hunter",
    className: "Hunter",
    specName: "Marksmanship Raid DPS",
    role: "Ranged DPS / Trueshot Aura",
    summary:
      "Raid-standard Trueshot Aura build pairing Sniper Shot, Mortal Shots, and Ranged Weapon Specialization with hit-capped Agility & Crit gear.",
    statPriority: "Hit (9%) > Agility > Crit > Ranged Attack Power",
    consumables: [
      "Elixir of the Mongoose",
      "Grilled Squid (+10 Agi)",
      "Major Mana Potion",
      "Demonic Rune",
    ],
    rotation: [
      "Keep Hunter's Mark and Trueshot Aura active for your melee group.",
      "Weave Aimed Shot / Sniper Shot and Multi-Shot cleanly between Auto Shot swing timers — never clip Auto Shot.",
      "Use Rapid Fire during opening burst and Feign Death to reset threat cleanly.",
    ],
    legacyPresetIndex: 0,
    // 20 BM / 31 MM
    talentSegments: [
      [1, "0:2", 5], [1, "0:0", 3], [1, "1:1", 5], [1, "1:2", 5],
      [1, "2:0", 2], [1, "3:1", 1], [1, "3:2", 5], [1, "4:2", 3],
      [1, "5:2", 1], [1, "6:1", 1],
      [0, "0:1", 5], [0, "0:2", 5], [0, "1:0", 2], [0, "2:2", 5],
      [0, "3:2", 3],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13404, name: "Mask of the Unforgiven", source: "Stratholme Live", enchant: "+8 Agility" },
      { slot: 2, slotLabel: "Neck", itemId: 15411, name: "Mark of Fordring", source: "Quest: In Dreams" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron Rivendare", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 11726, name: "Savage Gladiator Chain", source: "BRD Arena", enchant: "+4 All Stats", alt: { itemId: 14637, name: "Cadaverous Armor", source: "Scholomance" } },
      { slot: 9, slotLabel: "Wrist", itemId: 13211, name: "Slashclaw Bracers", source: "LBRS — Gizrul", enchant: "+9 Stamina" },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+15 Agility", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 18393, name: "Warpwood Binding", source: "Dire Maul West" },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Agility", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 13967, name: "Windreaver Greaves", source: "Scholomance — Kirtonos", enchant: "+7 Agility" },
      { slot: 11, slotLabel: "Ring 1", itemId: 18500, name: "Tarnished Elven Ring", source: "Dire Maul North Tribute" },
      { slot: 12, slotLabel: "Ring 2", itemId: 17713, name: "Blackstone Ring", source: "Maraudon — Princess" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18473, name: "Royal Seal of Eldre'Thalas", source: "Dire Maul Class Book" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18520, name: "Barbarous Blade", source: "Dire Maul North Tribute", enchant: "+25 Agility", alt: { itemId: 18737, name: "Bone Slicing Hatchet", source: "Stratholme" } },
      { slot: 18, slotLabel: "Ranged", itemId: 18738, name: "Carapace Spine Crossbow", source: "Stratholme — Nerub'enkan", enchant: "+7 Scope Damage", alt: { itemId: 12651, name: "Blackcrow", source: "LBRS" } },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16939, name: "Dragonstalker's Helm", source: "Onyxia's Lair — Onyxia", enchant: "+8 Agility" },
      { slot: 2, slotLabel: "Neck", itemId: 18404, name: "Onyxia Tooth Pendant", source: "Onyxia's Lair — Head Quest" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron Rivendare", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 11726, name: "Savage Gladiator Chain", source: "BRD Arena", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 13211, name: "Slashclaw Bracers", source: "LBRS — Gizrul", enchant: "+9 Stamina" },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+15 Agility", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 18393, name: "Warpwood Binding", source: "Dire Maul West" },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Agility", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 13967, name: "Windreaver Greaves", source: "Scholomance", enchant: "+7 Agility" },
      { slot: 11, slotLabel: "Ring 1", itemId: 18500, name: "Tarnished Elven Ring", source: "Dire Maul North Tribute" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13098, name: "Painweaver Band", source: "UBRS — Drakkisath" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18473, name: "Royal Seal of Eldre'Thalas", source: "Dire Maul Class Book" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18520, name: "Barbarous Blade", source: "Dire Maul North", enchant: "+25 Agility" },
      { slot: 18, slotLabel: "Ranged", itemId: 18738, name: "Carapace Spine Crossbow", source: "Stratholme", enchant: "+7 Scope Damage" },
    ],
  },

  // ---- ROGUE: COMBAT SWORDS ----
  {
    id: "combat",
    presetKey: "bis-rogue-combat",
    classId: "rogue",
    className: "Rogue",
    specName: "Combat Swords Raid DPS",
    role: "Melee DPS",
    summary:
      "Sustained boss & cleave DPS built around 100% Slice and Dice uptime, Hack and Slash sword procs, Blade Flurry, and Adrenaline Rush.",
    statPriority: "Weapon Skill (305+) > Hit (6%/9%) > Agility > Crit > Attack Power",
    consumables: [
      "Elixir of the Mongoose",
      "Thistle Tea",
      "Instant Poison VI",
      "Grilled Squid / Smoked Desert Dumplings",
    ],
    rotation: [
      "Keep Slice and Dice active at 100% uptime above all else.",
      "Build combo points with Sinister Strike and spend excess 5-CP windows on Eviscerate.",
      "Align Blade Flurry + Adrenaline Rush with boss burn phases and Thistle Tea.",
    ],
    legacyPresetIndex: 0,
    // 19 Assa / 32 Combat
    talentSegments: [
      [1, "0:1", 2], [1, "0:0", 3], [1, "1:1", 3], [1, "1:2", 3],
      [1, "2:1", 1], [1, "2:0", 2], [1, "1:3", 1], [1, "3:2", 2],
      [1, "3:3", 3], [1, "4:1", 1], [1, "4:0", 2], [1, "4:2", 5],
      [1, "5:2", 3], [1, "6:1", 1],
      [0, "0:2", 5], [0, "0:1", 2], [0, "1:0", 3], [0, "1:3", 3],
      [0, "2:2", 2], [0, "2:0", 2], [0, "3:0", 2],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13404, name: "Mask of the Unforgiven", source: "Stratholme Live", enchant: "+8 Agility" },
      { slot: 2, slotLabel: "Neck", itemId: 15411, name: "Mark of Fordring", source: "Quest: In Dreams" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 14637, name: "Cadaverous Armor", source: "Scholomance", enchant: "+4 All Stats", alt: { itemId: 16721, name: "Shadowcraft Tunic", source: "UBRS" } },
      { slot: 9, slotLabel: "Wrist", itemId: 16710, name: "Shadowcraft Bracers", source: "Scholomance (BoE)", enchant: "+9 Strength", tradable: true },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+15 Agility", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 16713, name: "Shadowcraft Belt", source: "UBRS (BoE)", tradable: true },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Agility", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 16711, name: "Shadowcraft Boots", source: "Scholomance — Rattlegore", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon — Princess" },
      { slot: 12, slotLabel: "Ring 2", itemId: 18500, name: "Tarnished Elven Ring", source: "Dire Maul North Tribute" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD — Emperor / Angerforge" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 12940, name: "Dal'Rend's Sacred Charge", source: "UBRS — Warchief Rend", enchant: "Crusader" },
      { slot: 17, slotLabel: "Off Hand", itemId: 12939, name: "Dal'Rend's Tribal Guardian", source: "UBRS — Warchief Rend", enchant: "Crusader", alt: { itemId: 15806, name: "Mirah's Song", source: "Scholomance Quest" } },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16908, name: "Bloodfang Hood", source: "Onyxia's Lair — Onyxia", enchant: "+8 Agility" },
      { slot: 2, slotLabel: "Neck", itemId: 18404, name: "Onyxia Tooth Pendant", source: "Onyxia's Lair — Head Quest" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 14637, name: "Cadaverous Armor", source: "Scholomance", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 16710, name: "Shadowcraft Bracers", source: "Scholomance (BoE)", enchant: "+9 Strength", tradable: true },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+15 Agility", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 16713, name: "Shadowcraft Belt", source: "UBRS (BoE)", tradable: true },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Agility", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 16711, name: "Shadowcraft Boots", source: "Scholomance", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13098, name: "Painweaver Band", source: "UBRS — Drakkisath" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 17075, name: "Vis'kag the Bloodletter", source: "Onyxia's Lair — Onyxia", enchant: "Crusader" },
      { slot: 17, slotLabel: "Off Hand", itemId: 15806, name: "Mirah's Song", source: "Scholomance Quest", enchant: "Crusader" },
      { slot: 18, slotLabel: "Ranged", itemId: 18323, name: "Satyr's Bow", source: "Dire Maul East" },
    ],
  },

  // ---- MAGE: ARCANE / FROST RAID ----
  {
    id: "frost",
    presetKey: "bis-mage-frost",
    classId: "mage",
    className: "Mage",
    specName: "Arcane / Frost Raid DPS",
    role: "Ranged Caster DPS",
    summary:
      "Phase 1 raid staple combining Winter's Chill + Ice Shards + Arcane Concentration & Arcane Power burst on fire-resistant or early raid encounters.",
    statPriority: "Spell Hit (up to 16%) > Spell Power / Frost Damage > Spell Crit > Intellect",
    consumables: [
      "Flask of Supreme Power",
      "Greater Arcane Elixir",
      "Elixir of Frost Power",
      "Brilliant Wizard Oil",
      "Major Mana Potion & Mana Ruby",
    ],
    rotation: [
      "Keep Arcane Intellect & Mage Armor active; maintain Frostbolt uptime throughout the pull.",
      "Pair Arcane Power + Trinket on pull once tank establishes threat.",
      "Use Mana Ruby + Major Mana Potion + Evocation cleanly to stay casting non-stop.",
    ],
    legacyPresetIndex: 0,
    // 31 Arcane / 0 Fire / 20 Frost
    talentSegments: [
      [0, "0:1", 5], [0, "0:2", 3], [0, "1:0", 2], [0, "1:2", 5],
      [0, "2:1", 3], [0, "3:2", 3], [0, "4:1", 1], [0, "4:2", 5],
      [0, "5:2", 3], [0, "6:1", 1],
      [2, "0:1", 5], [2, "0:2", 3], [2, "1:0", 5], [2, "2:0", 3],
      [2, "2:2", 1], [2, "3:3", 3],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 22267, name: "Spellweaver's Turban", source: "UBRS — General Drakkisath", enchant: "+18 Spell Power", alt: { itemId: 18727, name: "Crimson Felt Hat", source: "Stratholme Live" } },
      { slot: 2, slotLabel: "Neck", itemId: 12103, name: "Star of Mystaria", source: "Stratholme Live — Balnazzar" },
      { slot: 3, slotLabel: "Shoulder", itemId: 11782, name: "Boreal Mantle", source: "BRD — Warder Stilgiss", enchant: "+18 Spell Power", alt: { itemId: 11624, name: "Kentic Amice", source: "BRD" } },
      { slot: 15, slotLabel: "Back", itemId: 13386, name: "Archivist Cape", source: "Stratholme — Archivist Galford", enchant: "+5 All Resistances" },
      { slot: 5, slotLabel: "Chest", itemId: 14152, name: "Robe of the Archmage", source: "Tailoring (BoP)", enchant: "+100 Mana", alt: { itemId: 14136, name: "Robe of Winter Night", source: "Tailoring (BoE)" } },
      { slot: 9, slotLabel: "Wrist", itemId: 18497, name: "Sublime Wristguards", source: "Dire Maul North", enchant: "+7 Intellect" },
      { slot: 10, slotLabel: "Hands", itemId: 13253, name: "Hands of Power", source: "LBRS — Quartermaster Zigris", enchant: "+20 Frost Power" },
      { slot: 6, slotLabel: "Waist", itemId: 11662, name: "Ban'thok Sash", source: "BRD Arena — Ok'thor" },
      { slot: 7, slotLabel: "Legs", itemId: 13170, name: "Skyshroud Leggings", source: "LBRS — Highlord Omokk", enchant: "+18 Spell Power" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD — Golem Lord Argelmach", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 942, name: "Freezing Band", source: "World BoE", tradable: true, alt: { itemId: 13001, name: "Maiden's Circle", source: "World BoE" } },
      { slot: 12, slotLabel: "Ring 2", itemId: 12543, name: "Songstone of Ironforge", source: "BRD Princess Quest (A)", alt: { itemId: 12545, name: "Eye of Orgrimmar", source: "BRD Princess Quest (H)" } },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed Runewatcher" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13968, name: "Eye of the Beast", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18534, name: "Rod of the Ogre Magi", source: "Dire Maul North Tribute", enchant: "+30 Spell Power", alt: { itemId: 13964, name: "Witchblade", source: "Scholomance" } },
      { slot: 18, slotLabel: "Ranged", itemId: 13938, name: "Bonecreeper Stylus", source: "Scholomance — Darkmaster Gandling" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16914, name: "Netherwind Crown", source: "Onyxia's Lair — Onyxia", enchant: "+18 Spell Power", alt: { itemId: 22267, name: "Spellweaver's Turban", source: "UBRS" } },
      { slot: 2, slotLabel: "Neck", itemId: 18814, name: "Choker of the Fire Lord", source: "Raid Drop", alt: { itemId: 12103, name: "Star of Mystaria", source: "Stratholme" } },
      { slot: 3, slotLabel: "Shoulder", itemId: 11782, name: "Boreal Mantle", source: "BRD — Warder Stilgiss", enchant: "+18 Spell Power" },
      { slot: 15, slotLabel: "Back", itemId: 17078, name: "Sapphiron Drape", source: "Onyxia's Lair — Onyxia", enchant: "+5 All Resistances" },
      { slot: 5, slotLabel: "Chest", itemId: 14152, name: "Robe of the Archmage", source: "Tailoring (BoP)", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 18497, name: "Sublime Wristguards", source: "Dire Maul North", enchant: "+7 Intellect" },
      { slot: 10, slotLabel: "Hands", itemId: 13253, name: "Hands of Power", source: "LBRS", enchant: "+20 Frost Power" },
      { slot: 6, slotLabel: "Waist", itemId: 11662, name: "Ban'thok Sash", source: "BRD Arena" },
      { slot: 7, slotLabel: "Legs", itemId: 13170, name: "Skyshroud Leggings", source: "LBRS", enchant: "+18 Spell Power" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 942, name: "Freezing Band", source: "World BoE", tradable: true },
      { slot: 12, slotLabel: "Ring 2", itemId: 13001, name: "Maiden's Circle", source: "World BoE", tradable: true },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13968, name: "Eye of the Beast", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18534, name: "Rod of the Ogre Magi", source: "Dire Maul North", enchant: "+30 Spell Power" },
      { slot: 18, slotLabel: "Ranged", itemId: 13938, name: "Bonecreeper Stylus", source: "Scholomance" },
    ],
  },

  // ---- WARLOCK: DESTRUCTION / RUIN ----
  {
    id: "destro",
    presetKey: "bis-warlock-destro",
    classId: "warlock",
    className: "Warlock",
    specName: "Affliction / Ruin Raid DPS",
    role: "Ranged Caster DPS",
    summary:
      "Classic SM/Ruin raid powerhouse combining Shadow Mastery + Nightfall instant Shadow Bolts + Ruin (+100% crit damage bonus).",
    statPriority: "Spell Hit (up to 16%) > Shadow / Spell Power > Spell Crit > Intellect",
    consumables: [
      "Flask of Supreme Power",
      "Elixir of Shadow Power",
      "Greater Arcane Elixir",
      "Brilliant Wizard Oil",
      "Dark / Demonic Rune",
    ],
    rotation: [
      "Apply assigned raid Curse (Elements / Shadows / Recklessness) immediately on pull.",
      "Keep Corruption rolling for Nightfall procs, then spam Shadow Bolt.",
      "Use Life Tap on movement GCDs so your healer's passive HoTs top you for free.",
    ],
    legacyPresetIndex: 0,
    // 30 Affliction / 0 Demo / 21 Destro
    talentSegments: [
      [0, "0:2", 5], [0, "0:1", 5], [0, "0:0", 2], [0, "1:0", 2],
      [0, "1:2", 3], [0, "2:1", 3], [0, "3:1", 2], [0, "3:0", 3],
      [0, "5:2", 5],
      [2, "0:1", 5], [2, "0:2", 5], [2, "1:1", 3], [2, "1:2", 2],
      [2, "2:1", 5], [2, "2:2", 1],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 22267, name: "Spellweaver's Turban", source: "UBRS — Drakkisath", enchant: "+18 Spell Power", alt: { itemId: 18727, name: "Crimson Felt Hat", source: "Stratholme Live" } },
      { slot: 2, slotLabel: "Neck", itemId: 12103, name: "Star of Mystaria", source: "Stratholme Live" },
      { slot: 3, slotLabel: "Shoulder", itemId: 14112, name: "Felcloth Shoulders", source: "Tailoring (BoE)", enchant: "+18 Spell Power", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 13386, name: "Archivist Cape", source: "Stratholme Live", enchant: "+5 All Resistances" },
      { slot: 5, slotLabel: "Chest", itemId: 14153, name: "Robe of the Void", source: "Tailoring (BoP)", enchant: "+4 All Stats", alt: { itemId: 14136, name: "Robe of Winter Night", source: "Tailoring (BoE)" } },
      { slot: 9, slotLabel: "Wrist", itemId: 18497, name: "Sublime Wristguards", source: "Dire Maul North", enchant: "+7 Intellect" },
      { slot: 10, slotLabel: "Hands", itemId: 18407, name: "Felcloth Gloves", source: "Tailoring (BoE)", enchant: "+20 Shadow Power", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 11662, name: "Ban'thok Sash", source: "BRD Arena" },
      { slot: 7, slotLabel: "Legs", itemId: 13170, name: "Skyshroud Leggings", source: "LBRS — Omokk", enchant: "+18 Spell Power" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD — Argelmach", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 13001, name: "Maiden's Circle", source: "World BoE", tradable: true },
      { slot: 12, slotLabel: "Ring 2", itemId: 12543, name: "Songstone of Ironforge", source: "BRD Quest (A)", alt: { itemId: 12545, name: "Eye of Orgrimmar", source: "BRD Quest (H)" } },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13968, name: "Eye of the Beast", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 13964, name: "Witchblade", source: "Scholomance — Gandling", enchant: "+30 Spell Power", alt: { itemId: 18534, name: "Rod of the Ogre Magi", source: "Dire Maul North" } },
      { slot: 17, slotLabel: "Off Hand", itemId: 11904, name: "Spirit of Aquementas", source: "Un'Goro Quest Chain" },
      { slot: 18, slotLabel: "Ranged", itemId: 13396, name: "Skul's Ghastly Touch", source: "Stratholme — Skul", alt: { itemId: 13938, name: "Bonecreeper Stylus", source: "Scholomance" } },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16929, name: "Nemesis Skullcap", source: "Onyxia's Lair — Onyxia", enchant: "+18 Spell Power" },
      { slot: 2, slotLabel: "Neck", itemId: 18814, name: "Choker of the Fire Lord", source: "Raid Drop", alt: { itemId: 12103, name: "Star of Mystaria", source: "Stratholme" } },
      { slot: 3, slotLabel: "Shoulder", itemId: 14112, name: "Felcloth Shoulders", source: "Tailoring (BoE)", enchant: "+18 Spell Power", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 17078, name: "Sapphiron Drape", source: "Onyxia's Lair — Onyxia", enchant: "+5 All Resistances" },
      { slot: 5, slotLabel: "Chest", itemId: 14153, name: "Robe of the Void", source: "Tailoring (BoP)", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 18497, name: "Sublime Wristguards", source: "Dire Maul North", enchant: "+7 Intellect" },
      { slot: 10, slotLabel: "Hands", itemId: 18407, name: "Felcloth Gloves", source: "Tailoring (BoE)", enchant: "+20 Shadow Power", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 11662, name: "Ban'thok Sash", source: "BRD Arena" },
      { slot: 7, slotLabel: "Legs", itemId: 13170, name: "Skyshroud Leggings", source: "LBRS", enchant: "+18 Spell Power" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 13001, name: "Maiden's Circle", source: "World BoE", tradable: true },
      { slot: 12, slotLabel: "Ring 2", itemId: 12543, name: "Songstone of Ironforge", source: "BRD Quest" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13968, name: "Eye of the Beast", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 18534, name: "Rod of the Ogre Magi", source: "Dire Maul North", enchant: "+30 Spell Power" },
      { slot: 18, slotLabel: "Ranged", itemId: 13396, name: "Skul's Ghastly Touch", source: "Stratholme — Skul" },
    ],
  },

  // ---- PRIEST: DISCIPLINE / HOLY RAID HEALER ----
  {
    id: "holy",
    presetKey: "bis-priest-holy",
    classId: "priest",
    className: "Priest",
    specName: "Discipline / Holy Raid Healer",
    role: "Raid Healer",
    summary:
      "Power Infusion + Meditation + Inspiration raid healer maximizing Bonus Healing, MP5, and Spirit-scaled throughput.",
    statPriority: "Bonus Healing > MP5 > Intellect > Spirit",
    consumables: [
      "Major Mana Potion",
      "Demonic / Dark Rune",
      "Mageblood Potion",
      "Brilliant Mana Oil",
      "Nightfin Soup",
    ],
    rotation: [
      "Pre-cast downranked Heal (Rank 2–4) on tanks to maintain 100% Inspiration uptime.",
      "Use Power Infusion on your top Mage or Warlock during burst windows.",
      "Spot-heal raid spikes with Flash Heal and Prayer of Healing on grouped damage.",
    ],
    legacyPresetIndex: 0,
    // 31 Disc / 20 Holy
    talentSegments: [
      [0, "0:0", 5], [0, "0:2", 5], [0, "1:2", 5], [0, "2:1", 1],
      [0, "2:2", 3], [0, "2:3", 3], [0, "3:2", 1], [0, "4:1", 1],
      [0, "4:2", 3], [0, "5:2", 3], [0, "6:1", 1],
      [1, "0:1", 3], [1, "0:2", 5], [1, "1:2", 5], [1, "2:3", 3],
      [1, "3:1", 3], [1, "2:0", 1],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13102, name: "Cassandra's Grace", source: "World BoE", enchant: "+24 Healing", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD — Ramstein" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking / Cloth Alt", enchant: "+33 Healing", alt: { itemId: 22234, name: "Mantle of Lost Hope", source: "BRD — Roccor" } },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 14154, name: "Truefaith Vestments", source: "Tailoring (BoP)", enchant: "+100 Mana", alt: { itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron" } },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 12554, name: "Hands of the Exalted Herald", source: "BRD — Princess", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East — Alzzin" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West — Illyanna", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD — Argelmach", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS — Urok Doomhowl" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed Runewatcher" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18371, name: "Mindtap Talisman", source: "Dire Maul West — Magister Kalendris" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD — Seven Dwarves", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North Tribute" },
      { slot: 18, slotLabel: "Ranged", itemId: 13938, name: "Bonecreeper Stylus", source: "Scholomance" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16921, name: "Halo of Transcendence", source: "Onyxia's Lair — Onyxia", enchant: "+24 Healing" },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 22234, name: "Mantle of Lost Hope", source: "BRD — Roccor", enchant: "+33 Healing" },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 14154, name: "Truefaith Vestments", source: "Tailoring (BoP)", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 12554, name: "Hands of the Exalted Herald", source: "BRD — Princess", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 11822, name: "Omnicast Boots", source: "BRD", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 17064, name: "Shard of the Scale", source: "Onyxia's Lair — Onyxia", alt: { itemId: 18371, name: "Mindtap Talisman", source: "Dire Maul West" } },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
      { slot: 18, slotLabel: "Ranged", itemId: 13938, name: "Bonecreeper Stylus", source: "Scholomance" },
    ],
  },

  // ---- PALADIN: HOLY RAID HEALER ----
  {
    id: "holy",
    presetKey: "bis-paladin-holy",
    classId: "paladin",
    className: "Paladin",
    specName: "Holy Raid Healer",
    role: "Tank Healer / Blessings",
    summary:
      "Unmatched single-target tank healer with near-infinite mana via Illumination crit refunds, Blessing of Salvation/Kings, and Cleanse utility.",
    statPriority: "Bonus Healing > Spell Crit > Intellect > MP5",
    consumables: [
      "Major Mana Potion",
      "Demonic / Dark Rune",
      "Mageblood Potion",
      "Brilliant Mana Oil",
    ],
    rotation: [
      "Keep assigned Blessings (Salvation / Kings / Wisdom / Might) active across the raid.",
      "Chain-cast Flash of Light on tanks and use Divine Favor + max-rank Holy Light for emergencies.",
      "Prioritize Cleanse on magic/poison/disease mechanics immediately.",
    ],
    legacyPresetIndex: 0,
    // 31 Holy / 20 Prot
    talentSegments: [
      [0, "0:1", 5], [0, "0:2", 5], [0, "1:0", 3], [0, "1:1", 2],
      [0, "2:0", 1], [0, "2:1", 5], [0, "3:0", 2], [0, "3:1", 2],
      [0, "4:1", 1], [0, "5:2", 4], [0, "6:1", 1],
      [1, "0:1", 5], [1, "0:2", 5], [1, "1:1", 2], [1, "1:3", 2],
      [1, "2:2", 2], [1, "2:3", 4],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13102, name: "Cassandra's Grace", source: "World BoE", enchant: "+24 Healing", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron Rivendare", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North Tribute", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18371, name: "Mindtap Talisman", source: "Dire Maul West" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD — Seven Dwarves", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16955, name: "Judgement Crown", source: "Onyxia's Lair — Onyxia", enchant: "+24 Healing" },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 17064, name: "Shard of the Scale", source: "Onyxia's Lair — Onyxia" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
  },

  // ---- SHAMAN: RESTORATION RAID HEALER ----
  {
    id: "resto",
    presetKey: "bis-shaman-resto",
    classId: "shaman",
    className: "Shaman",
    specName: "Restoration Raid Healer",
    role: "Raid Healer / Totems",
    summary:
      "Chain Heal raid throughput + Windfury Totem twisting & Mana Tide Totem support.",
    statPriority: "Bonus Healing > MP5 > Intellect > Spell Crit",
    consumables: [
      "Major Mana Potion",
      "Demonic / Dark Rune",
      "Mageblood Potion",
      "Brilliant Mana Oil",
    ],
    rotation: [
      "Keep Windfury Totem (melee group) and Mana Spring / Healing Stream active at all times.",
      "Bounce Chain Heal (Rank 1 & Rank 3) across clustered melee and raid damage.",
      "Use Nature's Swiftness + max-rank Healing Wave for instant tank saves.",
    ],
    legacyPresetIndex: 0,
    // 0 Ele / 5 Enh / 46 Resto
    talentSegments: [
      [2, "0:1", 5], [2, "0:2", 5], [2, "1:0", 3], [2, "1:1", 3],
      [2, "1:2", 5], [2, "2:0", 3], [2, "2:1", 3], [2, "2:2", 1],
      [2, "3:0", 5], [2, "3:1", 5], [2, "3:2", 1], [2, "4:1", 3],
      [2, "4:2", 1], [2, "5:2", 2], [2, "6:1", 1],
      [1, "0:2", 5],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13102, name: "Cassandra's Grace", source: "World BoE", enchant: "+24 Healing", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18371, name: "Mindtap Talisman", source: "Dire Maul West" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16947, name: "Helmet of Ten Storms", source: "Onyxia's Lair — Onyxia", enchant: "+24 Healing" },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 17064, name: "Shard of the Scale", source: "Onyxia's Lair — Onyxia" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
  },

  // ---- DRUID: RESTORATION & FERAL ----
  {
    id: "resto",
    presetKey: "bis-druid-resto",
    classId: "druid",
    className: "Druid",
    specName: "Restoration Raid Healer",
    role: "Raid Healer / Utility",
    summary:
      "Flexible HoT & Swiftmend / Wild Growth raid healer providing Mark of the Wild, Faerie Fire, Innervate, and Rebirth.",
    statPriority: "Bonus Healing > MP5 > Intellect > Spirit",
    consumables: [
      "Major Mana Potion",
      "Demonic / Dark Rune",
      "Mageblood Potion",
      "Brilliant Mana Oil",
    ],
    rotation: [
      "Keep Mark of the Wild & Faerie Fire active; Innervate your highest-burn Priest early.",
      "Layer Rejuvenation + Wild Growth across raid damage and downrank Healing Touch on tanks.",
      "Hold Nature's Swiftness + Healing Touch (Max Rank) for instant tank saves.",
    ],
    legacyPresetIndex: 0,
    // 20 Balance / 0 Feral / 31 Resto
    talentSegments: [
      [2, "0:1", 5], [2, "0:2", 5], [2, "1:0", 5], [2, "1:1", 2],
      [2, "2:2", 5], [2, "3:2", 3], [2, "3:3", 1], [2, "4:0", 1],
      [2, "4:1", 3], [2, "6:1", 1],
      [0, "0:1", 5], [0, "0:2", 5], [0, "1:0", 3], [0, "1:2", 2],
      [0, "1:1", 2], [0, "2:2", 1], [0, "3:0", 1], [0, "1:3", 1],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 13102, name: "Cassandra's Grace", source: "World BoE", enchant: "+24 Healing", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS — Jed" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 18371, name: "Mindtap Talisman", source: "Dire Maul West" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 16900, name: "Stormrage Cover", source: "Onyxia's Lair — Onyxia", enchant: "+24 Healing" },
      { slot: 2, slotLabel: "Neck", itemId: 18723, name: "Animated Chain Necklace", source: "Stratholme UD" },
      { slot: 3, slotLabel: "Shoulder", itemId: 15061, name: "Living Shoulders", source: "Leatherworking (BoE)", enchant: "+33 Healing", tradable: true },
      { slot: 15, slotLabel: "Back", itemId: 18510, name: "Hide of the Wild", source: "Leatherworking (BoE)", enchant: "+5 All Resistances", tradable: true },
      { slot: 5, slotLabel: "Chest", itemId: 13346, name: "Robes of the Exalted", source: "Stratholme — Baron", enchant: "+100 Mana" },
      { slot: 9, slotLabel: "Wrist", itemId: 13969, name: "Loomguard Armbraces", source: "Scholomance", enchant: "+24 Healing" },
      { slot: 10, slotLabel: "Hands", itemId: 18527, name: "Harmonious Gauntlets", source: "Dire Maul North", enchant: "+30 Healing" },
      { slot: 6, slotLabel: "Waist", itemId: 18327, name: "Whipvine Cord", source: "Dire Maul East" },
      { slot: 7, slotLabel: "Legs", itemId: 18386, name: "Padre's Trousers", source: "Dire Maul West", enchant: "+24 Healing" },
      { slot: 8, slotLabel: "Feet", itemId: 18507, name: "Boots of the Full Moon", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 16058, name: "Fordring's Seal", source: "Quest: In Dreams" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13178, name: "Rosewine Circle", source: "LBRS" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 12930, name: "Briarwood Reed", source: "UBRS" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 17064, name: "Shard of the Scale", source: "Onyxia's Lair — Onyxia" },
      { slot: 16, slotLabel: "Main Hand", itemId: 11923, name: "The Hammer of Grace", source: "BRD", enchant: "+55 Healing" },
      { slot: 17, slotLabel: "Off Hand", itemId: 18523, name: "Brightly Glowing Stone", source: "Dire Maul North" },
    ],
  },
  {
    id: "feral",
    presetKey: "bis-druid-feral",
    classId: "druid",
    className: "Druid",
    specName: "Feral Cat DPS / Off-Tank",
    role: "Melee DPS / Flex Off-Tank",
    summary:
      "Leader of the Pack melee crit aura + powershifting Wolfshead Helm Cat DPS with instant Bear Off-Tank capability.",
    statPriority: "Hit (9%) > Strength > Agility > Crit > Attack Power",
    consumables: [
      "Elixir of the Mongoose",
      "Juju Power / Elixir of Giants",
      "Manual Crowd Pummeler charges",
      "Major Mana Potion (for Powershifting)",
    ],
    rotation: [
      "Keep Faerie Fire (Feral) up and shred behind the boss using Wolfshead Helm powershifting.",
      "Spend 5 combo points on Ferocious Bite / Primal Bite when Energy is low before shifting.",
      "Pop Bear Form + Feral Charge seamlessly whenever a raid add needs an off-tank.",
    ],
    legacyPresetIndex: 0,
    // 0 Balance / 31 Feral / 20 Resto
    talentSegments: [
      [1, "0:1", 5], [1, "0:2", 5], [1, "1:0", 2], [1, "1:1", 3],
      [1, "2:1", 2], [1, "2:3", 2], [1, "2:2", 1], [1, "3:0", 3],
      [1, "3:3", 2], [1, "4:1", 1], [1, "5:0", 4], [1, "6:1", 1],
      [2, "0:2", 5], [2, "1:0", 5], [2, "1:2", 3], [2, "2:2", 5], [2, "1:1", 2],
    ],
    preRaidBis: [
      { slot: 1, slotLabel: "Head", itemId: 8345, name: "Wolfshead Helm", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 15411, name: "Mark of Fordring", source: "Quest: In Dreams" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 14637, name: "Cadaverous Armor", source: "Scholomance", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 12966, name: "Blackmist Armguards", source: "UBRS — The Beast", enchant: "+9 Strength" },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+7 Strength", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 13252, name: "Cloudrunner Girdle", source: "LBRS — Quartermaster Zigris" },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 18506, name: "Mongoose Boots", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon" },
      { slot: 12, slotLabel: "Ring 2", itemId: 18500, name: "Tarnished Elven Ring", source: "Dire Maul North Tribute" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 9449, name: "Manual Crowd Pummeler", source: "Gnomeregan — Crowd Pummeler 9-60", enchant: "Iron Counterweight", alt: { itemId: 943, name: "Warden Staff", source: "World BoE (Bear Tank)" } },
    ],
    phase1Bis: [
      { slot: 1, slotLabel: "Head", itemId: 8345, name: "Wolfshead Helm", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true },
      { slot: 2, slotLabel: "Neck", itemId: 18404, name: "Onyxia Tooth Pendant", source: "Onyxia's Lair — Head Quest" },
      { slot: 3, slotLabel: "Shoulder", itemId: 12927, name: "Truestrike Shoulders", source: "UBRS — Emberseer", enchant: "+30 Attack Power" },
      { slot: 15, slotLabel: "Back", itemId: 13340, name: "Cape of the Black Baron", source: "Stratholme — Baron", enchant: "+3 Agility" },
      { slot: 5, slotLabel: "Chest", itemId: 14637, name: "Cadaverous Armor", source: "Scholomance", enchant: "+4 All Stats" },
      { slot: 9, slotLabel: "Wrist", itemId: 12966, name: "Blackmist Armguards", source: "UBRS — The Beast", enchant: "+9 Strength" },
      { slot: 10, slotLabel: "Hands", itemId: 15063, name: "Devilsaur Gauntlets", source: "Leatherworking (BoE)", enchant: "+7 Strength", tradable: true },
      { slot: 6, slotLabel: "Waist", itemId: 13252, name: "Cloudrunner Girdle", source: "LBRS" },
      { slot: 7, slotLabel: "Legs", itemId: 15062, name: "Devilsaur Leggings", source: "Leatherworking (BoE)", enchant: "+8 Strength", tradable: true },
      { slot: 8, slotLabel: "Feet", itemId: 18506, name: "Mongoose Boots", source: "Dire Maul North", enchant: "Minor Speed" },
      { slot: 11, slotLabel: "Ring 1", itemId: 17713, name: "Blackstone Ring", source: "Maraudon" },
      { slot: 12, slotLabel: "Ring 2", itemId: 13098, name: "Painweaver Band", source: "UBRS — Drakkisath" },
      { slot: 13, slotLabel: "Trinket 1", itemId: 11815, name: "Hand of Justice", source: "BRD" },
      { slot: 14, slotLabel: "Trinket 2", itemId: 13965, name: "Blackhand's Breadth", source: "UBRS Quest" },
      { slot: 16, slotLabel: "Main Hand", itemId: 9449, name: "Manual Crowd Pummeler", source: "Gnomeregan", enchant: "Iron Counterweight", alt: { itemId: 943, name: "Warden Staff", source: "World BoE (Bear Tank)" } },
    ],
  },
];

export interface ResolvedGuidePreset {
  presetKey: string;
  title: string;
  notes: string;
  className: string;
  talents: ArmoryTalentsPayload;
  equipment: ArmoryEquippedItem[];
}

/**
 * Resolves a shareable `?preset=<key>` query parameter into a full Armory Planner seed
 * (talents + Level 10–60 click order + BiS equipment if applicable).
 */
export function resolveGuidePresetSeed(
  presetKey?: string | null,
): ResolvedGuidePreset | null {
  if (!presetKey) return null;
  const norm = presetKey.trim().toLowerCase();

  const lvl = LEVELING_BUILD_GUIDES.find(
    (g) => g.presetKey.toLowerCase() === norm,
  );
  if (lvl) {
    return {
      presetKey: lvl.presetKey,
      title: `${lvl.className} — ${lvl.specName}`,
      notes: `${lvl.summary} Stat priority: ${lvl.statPriority}.`,
      className: lvl.className,
      talents: buildTalentsFromSegments(
        lvl.className,
        lvl.talentSegments,
        lvl.legacyPresetIndex,
      ),
      equipment: [],
    };
  }

  const bis = BIS_BUILD_GUIDES.find((g) => g.presetKey.toLowerCase() === norm);
  if (bis) {
    return {
      presetKey: bis.presetKey,
      title: `${bis.className} — ${bis.specName} (BiS)`,
      notes: `${bis.summary} Stat priority: ${bis.statPriority}.`,
      className: bis.className,
      talents: buildTalentsFromSegments(
        bis.className,
        bis.talentSegments,
        bis.legacyPresetIndex,
      ),
      equipment: buildEquipmentSeedFromBis(bis.phase1Bis),
    };
  }

  return null;
}
