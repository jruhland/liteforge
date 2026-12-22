import { useEffect, useMemo, useState } from "react";
import { CommunityGuidesPanel } from "./CommunityGuidesPanel";
import { resolveApiBase } from "./client";
import { buildCodexPath, getFlavorInfo } from "./flavors";
import type { WebCommunityPackSummary } from "./types";
import { WebRaidPlannerView } from "./WebRaidPlannerView";

export interface ClassGuideSpec {
  key: string;
  specName: string;
  role: string;
  summary: string;
  statPriority: string;
  rotation: string[];
  trainAlways: string[];
  skipToSaveGold: string[];
  talentTip: string;
}

export interface ClassGuideEntry {
  id: string;
  name: string;
  color: string;
  specs: ClassGuideSpec[];
}

export const CLASS_GUIDES: ClassGuideEntry[] = [
  {
    id: "hunter",
    name: "Hunter",
    color: "#aad372",
    specs: [
      {
        key: "bm",
        specName: "Beast Mastery",
        role: "Ranged DPS / Pet Build",
        summary:
          "Pet-driven single-target and multi-pull build with minimal downtime. Keep your pet holding threat while weaving Auto Shot timers cleanly.",
        statPriority: "Agility > Stamina > Attack Power > Intellect",
        rotation: [
          "Open with Hunter's Mark and send your pet in to establish threat.",
          "Apply Serpent Sting immediately, then weave Auto Shot between movement.",
          "Use Bestial Wrath + Intimidation on elites or double-pulls.",
          "Clip Mend Pet only when needed; Feign Death to reset bad threat or drop combat.",
        ],
        trainAlways: [
          "Auto Shot / Arcane Shot (early ranks)",
          "Serpent Sting (top rank)",
          "Mend Pet & Revive Pet",
          "Aspect of the Cheetah (20) & Hawk",
          "Bestial Wrath (40)",
          "Hunter's Mark & Feign Death (30)",
        ],
        skipToSaveGold: [
          "Wing Clip ranks past 1",
          "Eyes of the Beast / Beast Lore",
          "Track Hidden / situational Track ranks",
          "High-rank Mongoose Bite & Raptor Strike",
        ],
        talentTip:
          "Go straight to Bestial Wrath & Intimidation before picking up Aimed Shot or mana efficiency.",
      },
    ],
  },
  {
    id: "warlock",
    name: "Warlock",
    color: "#8788ee",
    specs: [
      {
        key: "affliction",
        specName: "Affliction (Drain Tank)",
        role: "Ranged DPS / Sustain Build",
        summary:
          "Self-sustaining DoT & drain-tank build powered by Siphon Life and Life Tap. Keep rolling casts so your health and mana bars stay full.",
        statPriority: "Spell Power > Stamina > Shadow Power > Spirit",
        rotation: [
          "Open with Immolate (cast time) → Corruption → Siphon Life while your pet tags.",
          "Channel Drain Life through Fel Concentration while DoTs tick.",
          "Weave Fear / Howl of Terror on extra adds to dot-juggle cleanly.",
          "Life Tap between pulls to convert regenerated HP straight into mana.",
        ],
        trainAlways: [
          "Corruption & Siphon Life (30)",
          "Immolate (for openers)",
          "Drain Life & Life Tap",
          "Dark Pact (40)",
          "Fear / Howl of Terror",
          "Summon Felhunter / Voidwalker (keep key grimoires)",
        ],
        skipToSaveGold: [
          "Curse of Recklessness / Tongues past 1",
          "Drain Mana & Detect Invisibility",
          "Searing Pain / Rain of Fire early ranks",
          "Unnecessary Succubus/Imp damage books",
        ],
        talentTip:
          "Prioritize Improved Corruption (5/5), Improved Drain Life, Fel Concentration, and Siphon Life.",
      },
    ],
  },
  {
    id: "mage",
    name: "Mage",
    color: "#3fc7eb",
    specs: [
      {
        key: "frost",
        specName: "Frost",
        role: "Ranged DPS / Control & Shatter",
        summary:
          "Control-focused caster build built around Shatter crits, Ice Barrier uptime, and safe AoE pulls with Blizzard and Cone of Cold.",
        statPriority: "Intellect > Spell Power > Stamina > Spirit",
        rotation: [
          "Pre-cast Ice Barrier before pulling; open with Frostbolt at max range.",
          "Follow with Frostbolt spam; use Rank 1 Frostbolt to refresh slows cheaply.",
          "When targets close in: Frost Nova (Rank 1) → step back → Shatter Frostbolt + Cone of Cold.",
          "Pop Cold Snap / Ice Block on emergencies; Evocation on cooldown to reset mana.",
        ],
        trainAlways: [
          "Frostbolt (every rank)",
          "Frost Nova (Rank 1 stays cheap!)",
          "Blink (20) & Evocation (20)",
          "Cone of Cold & Blizzard (AoE)",
          "Conjure Water / Food (latest rank)",
          "Ice Barrier (40) & Cold Snap",
        ],
        skipToSaveGold: [
          "Fireball / Arcane Missiles after 14",
          "Dampen Magic / Amplify Magic",
          "Mana Shield early ranks",
          "Frost Nova ranks past 1 (only root matters)",
        ],
        talentTip:
          "Rush Shatter + Ice Block + Ice Barrier. Keep Rank 1 Frostbolt handy for fast kiting slows.",
      },
    ],
  },
  {
    id: "warrior",
    name: "Warrior",
    color: "#c69b6d",
    specs: [
      {
        key: "arms",
        specName: "Arms",
        role: "Melee DPS (2H Cleave Build)",
        summary:
          "Slow two-handed cleave build built around Overpower procs, Sweeping Strikes, and Mortal Strike. Always prioritize your highest top-end weapon.",
        statPriority: "Weapon DPS > Strength > Stamina > Agility",
        rotation: [
          "Keep Battle Shout active; open with Charge into target.",
          "Press Mortal Strike on cooldown and dump rage into Whirlwind on 2+ mobs.",
          "On dodges, immediately press Overpower; weave Sweeping Strikes on multi-pulls.",
          "Execute below 20% HP if you have excess rage; use Hamstring (Rank 1) to kite between swings.",
        ],
        trainAlways: [
          "Heroic Strike / Battle Shout",
          "Rend (early) & Overpower",
          "Hamstring (Rank 1 for kiting)",
          "Sweeping Strikes (30) & Whirlwind (36)",
          "Mortal Strike (40) & Execute",
          "Berserker Rage & Intercept",
        ],
        skipToSaveGold: [
          "Slam early ranks",
          "Thunder Clap past 1",
          "Mocking Blow / Challenging Shout unless tanking",
          "High-rank Hamstring (use Rank 1)",
        ],
        talentTip:
          "Improved Overpower → Deep Wounds → Sweeping Strikes → Mortal Strike.",
      },
      {
        key: "prot",
        specName: "Protection",
        role: "Tank (Sword & Board Build)",
        summary:
          "High-mitigation tank build scaling off Revenge efficiency, Shield Block, and Shield Slam for multi-mob pulls and dungeon groups.",
        statPriority: "Stamina > Strength > Block Value > Agility",
        rotation: [
          "Keep Battle Shout and Demoralizing Shout up before heavy swings.",
          "Press Shield Slam on cooldown as your primary threat button.",
          "Use Shield Block to force Revenge procs and press Revenge every time it lights up.",
          "Fill spare GCDs with Sunder Armor; save Taunt, Shield Bash, and Concussion Blow for control.",
        ],
        trainAlways: [
          "Sunder Armor & Revenge",
          "Taunt & Shield Block",
          "Shield Bash & Disarm",
          "Demoralizing Shout & Battle Shout",
          "Shield Slam (40) & Last Stand",
          "Concussion Blow",
        ],
        skipToSaveGold: [
          "Slam & high-rank Heroic Strike (Revenge/Sunder win)",
          "Rend past 14",
          "Hamstring past 1",
        ],
        talentTip:
          "Grab Shield Specialization, Toughness, Last Stand, Defiance, and Shield Slam first.",
      },
    ],
  },
  {
    id: "paladin",
    name: "Paladin",
    color: "#f48cba",
    specs: [
      {
        key: "ret",
        specName: "Retribution",
        role: "Melee DPS (2H Auto Build)",
        summary:
          "Slow two-handed auto-attack build built around Seal of Command procs, Judgement timing, and zero-downtime self-healing.",
        statPriority: "Weapon DPS > Strength > Stamina > Agility",
        rotation: [
          "Keep Blessing of Might (or Wisdom) and Retribution Aura active.",
          "Activate Seal of Command before engaging; let slow 2H swings fish for procs.",
          "Judge when Hammer of Justice is up for guaranteed burst, then immediately re-seal.",
          "Use Flash of Light / Holy Light cleanly between pulls; save Divine Shield + Lay on Hands for emergencies.",
        ],
        trainAlways: [
          "Seal of Command (20) & Seal of Righteousness",
          "Judgement & Blessing of Might / Wisdom",
          "Holy Light / Flash of Light (top rank)",
          "Divine Shield & Lay on Hands",
          "Hammer of Justice & Purify/Cleanse",
          "Retribution Aura",
        ],
        skipToSaveGold: [
          "Seal of Light / Wisdom unless AoE pulling",
          "Turn Undead / Exorcism early niche ranks",
          "High-rank Hammer of Justice (stun duration scales slowly)",
        ],
        talentTip:
          "Benediction → Seal of Command → Pursuit of Justice → Vengeance.",
      },
      {
        key: "prot",
        specName: "Protection",
        role: "Tank / AoE Pull Build",
        summary:
          "Block-and-reflective-damage tank build designed around Consecration, Holy Shield, and Retribution Aura for multi-target pulls.",
        statPriority: "Stamina > Intellect > Strength > Spell Power",
        rotation: [
          "Keep Righteous Fury, Retribution Aura, and Blessing of Wisdom up before pulling.",
          "Drop Consecration at the start of multi-mob pulls to lock AoE threat.",
          "Keep Holy Shield active on cooldown for block mitigation and reflective damage.",
          "Maintain Seal of Light or Wisdom and Judge only when mana permits.",
        ],
        trainAlways: [
          "Consecration (keep current rank)",
          "Retribution Aura & Devotion Aura",
          "Blessing of Wisdom & Righteous Fury",
          "Holy Shield (40) & Seal of Light",
          "Hammer of Justice",
        ],
        skipToSaveGold: [
          "Seal of Command (unless swapping 2H)",
          "High-rank Judgement if mana-starved",
        ],
        talentTip:
          "Take Consecration in Holy early (11 pts), then Redoubt, Precision, and Holy Shield.",
      },
    ],
  },
  {
    id: "rogue",
    name: "Rogue",
    color: "#fff468",
    specs: [
      {
        key: "combat",
        specName: "Combat Swords",
        role: "Melee DPS (Dual-Wield Build)",
        summary:
          "Sustained single-target and two-target cleave build centered on Slice and Dice uptime, Riposte disarms, and Blade Flurry windows.",
        statPriority: "Weapon DPS > Agility > Strength > Stamina",
        rotation: [
          "Apply Instant Poison to both weapons; open with Sinister Strike.",
          "Get Slice and Dice up early with 1–2 combo points and keep it rolling.",
          "Press Riposte immediately whenever you parry to disarm and burst cheaply.",
          "Finish with Eviscerate; pair Blade Flurry + Adrenaline Rush + Evasion on big pulls.",
        ],
        trainAlways: [
          "Sinister Strike & Eviscerate",
          "Slice and Dice & Riposte (20)",
          "Evasion, Sprint & Vanish",
          "Blade Flurry (30) & Adrenaline Rush (40)",
          "Instant Poison (always buy latest)",
        ],
        skipToSaveGold: [
          "Backstab / Ambush while Combat",
          "Rupture & Garrote early ranks",
          "Feint / Distract / Pick Pocket extras",
        ],
        talentTip:
          "Precision + Dual Wield Spec + Riposte → Blade Flurry → Sword Spec → Adrenaline Rush.",
      },
    ],
  },
  {
    id: "druid",
    name: "Druid",
    color: "#ff7c0a",
    specs: [
      {
        key: "feral",
        specName: "Feral (Cat)",
        role: "Melee DPS / Hybrid Build",
        summary:
          "Fast Cat Form combo-point build with effortless sustain — shift out to top yourself while energy ticks back up in the background.",
        statPriority: "Agility > Strength > Stamina > Intellect",
        rotation: [
          "Keep Mark of the Wild and Thorns active before pulling.",
          "In Cat Form, build combo points with Claw (or Shred from behind on procs).",
          "Use Rip on high-HP targets or Ferocious Bite to close out quick kills.",
          "Shift out to Regrowth / Rejuvenation only when low, then return to Cat with full energy.",
        ],
        trainAlways: [
          "Claw / Shred / Ferocious Bite (32)",
          "Rake & Rip (early)",
          "Regrowth / Rejuvenation & Healing Touch",
          "Mark of the Wild & Thorns",
          "Travel Form (30) & Cat Form (20)",
        ],
        skipToSaveGold: [
          "Moonfire past 20 / Starfire / Wrath",
          "Entangling Roots past 1",
          "Soothe Animal / Hibernate extras",
        ],
        talentTip:
          "Ferocity → Feral Instinct → Feline Swiftness → Omen of Clarity → Leader of the Pack.",
      },
    ],
  },
  {
    id: "priest",
    name: "Priest",
    color: "#ffffff",
    specs: [
      {
        key: "shadow",
        specName: "Shadow (Wand Spec)",
        role: "Ranged DPS / Sustain Build",
        summary:
          "Zero-water wand-and-DoT build powered by Power Word: Shield, Spirit Tap mana recovery, and Shadowform scaling at 40.",
        statPriority: "Wand DPS > Spirit > Spell Power > Intellect",
        rotation: [
          "Pre-shield with Power Word: Shield and keep Inner Fire + Fortitude active.",
          "Open with Mind Blast → Shadow Word: Pain (plus Mind Flay once unlocked).",
          "Finish with your wand to stay inside the 5-second rule and trigger Spirit Tap.",
          "Toggle Shadowform at 40 for flat damage + physical mitigation; Psychic Scream on emergencies.",
        ],
        trainAlways: [
          "Power Word: Shield & Shadow Word: Pain",
          "Mind Blast & Mind Flay (20)",
          "Flash Heal / Renew & Lesser/Greater Heal",
          "Inner Fire & Power Word: Fortitude",
          "Shadowform (40) & Psychic Scream",
        ],
        skipToSaveGold: [
          "Smite / Holy Fire past 20",
          "Mind Vision / Fade high ranks",
          "Mana Burn & Mind Soothe",
        ],
        talentTip:
          "First 10 points: 5/5 Wand Specialization (Disc) + 5/5 Spirit Tap (Shadow). Nothing beats this opener.",
      },
    ],
  },
  {
    id: "shaman",
    name: "Shaman",
    color: "#0070dd",
    specs: [
      {
        key: "enhancement",
        specName: "Enhancement",
        role: "Melee DPS / Shock Hybrid Build",
        summary:
          "Burst melee build weaving Rockbiter/Windfury procs, front-loaded Shocks, and Lightning Shield while preserving mana for Healing Wave.",
        statPriority: "Weapon DPS > Strength > Agility > Intellect",
        rotation: [
          "Keep Rockbiter (or Windfury at 30) on your weapon and Lightning Shield active.",
          "Open with Flame Shock or a single Earth Shock to front-load threat and burst.",
          "Press Stormstrike on cooldown (40+) and let white swings fish for Windfury/Flurry.",
          "Stop casting shocks early so mana regenerates for instant Healing Wave resets between pulls.",
        ],
        trainAlways: [
          "Rockbiter / Windfury Weapon (30)",
          "Earth Shock / Flame Shock",
          "Lightning Shield & Healing Wave",
          "Ghost Wolf (20) & Water Walking",
          "Stormstrike (40)",
        ],
        skipToSaveGold: [
          "High-rank Lightning Bolt / Chain Lightning",
          "Sentry Totem / Far Sight",
          "Situational Resist Totems early",
        ],
        talentTip:
          "Shield Spec / Ancestral Knowledge → Flurry → Stormstrike.",
      },
    ],
  },
];

export interface GuidesBackendConfig {
  flavor: string;
  version: number;
  headline: string;
  tagline: string;
  inGameCallout: string;
  milestonesTitle: string;
  routeMilestones: Array<{ range: string; zones: string; note: string }>;
}

export interface EncounterBoss {
  name: string;
  tank: string;
  healer: string;
  dps: string;
}

export interface InstanceGuide {
  id: string;
  name: string;
  codexAreaId?: number;
  type: "dungeon" | "raid";
  levelRange: string;
  zone: string;
  players: string;
  summary: string;
  bosses: EncounterBoss[];
}

export const INSTANCE_GUIDES: InstanceGuide[] = [
  {
    id: "deadmines",
    name: "The Deadmines",
    codexAreaId: 1581,
    type: "dungeon",
    levelRange: "17–26",
    zone: "Westfall",
    players: "5-player",
    summary: "Iconic early Alliance dungeon (accessible to Horde via Stranglethorn run). Strong early weapon and leather upgrades.",
    bosses: [
      { name: "Rhahk'Zor", tank: "Hold against the wall to limit knockback.", healer: "Steady tank healing through heavy swings.", dps: "Burn guards first, then single-target." },
      { name: "Mr. Smite", tank: "Expect two brief stuns when he swaps weapons.", healer: "Pre-shield or HoT before the 66% / 33% stuns.", dps: "Watch threat right after Smite returns from chest." },
      { name: "Edwin VanCleef", tank: "Pick up stealthed guards at 50% HP immediately.", healer: "Save a cooldown for the 4-mob phase.", dps: "CC or cleave the guards, then finish VanCleef." },
    ],
  },
  {
    id: "sm",
    name: "Scarlet Monastery",
    codexAreaId: 796,
    type: "dungeon",
    levelRange: "28–44",
    zone: "Tirisfal Glades",
    players: "5-player",
    summary: "Four compact wings (GY, Library, Armory, Cathedral) — best dungeon XP/hr and classic weapon quest rewards in the 30s.",
    bosses: [
      { name: "Arcanist Doan", tank: "Interrupt Arcane Explosion if able; pull back from center.", healer: "Step outside Detonation bubble.", dps: "Run behind pillars or out of room during AoE bubble." },
      { name: "Herod", tank: "Face away from group; move out of Whirlwind.", healer: "Top off melee after Whirlwind ticks.", dps: "Wait out Whirlwind; kill weak adds cleanly." },
      { name: "High Inquisitor Whitemane", tank: "Control Mograine, then swap onto Whitemane after Sleep.", healer: "Dispel/top group after Mass Resurrection.", dps: "Interrupt Whitemane's Heal and burn her fast." },
    ],
  },
  {
    id: "zf",
    name: "Zul'Farrak",
    codexAreaId: 1176,
    type: "dungeon",
    levelRange: "42–50",
    zone: "Tanaris",
    players: "5-player",
    summary: "Fast outdoor dungeon packed with high-XP quests and the iconic pyramid event. Great 44–49 dungeon bracket.",
    bosses: [
      { name: "Antu'sul", tank: "Keep away from hatchling eggs.", healer: "Watch spike damage during enrage.", dps: "Kill healing ward totems immediately." },
      { name: "Witch Doctor Zum'rah", tank: "Grab freshly raised zombies cleanly.", healer: "Keep HoTs rolling during add waves.", dps: "Interrupt Healing Wave; kill wards & zombies." },
      { name: "Chief Ukorz Sandscalp", tank: "Hold both bosses slightly separated.", healer: "Prepare for Cleave + Execute spike.", dps: "Focus Ruuzlu first, then finish Ukorz." },
    ],
  },
  {
    id: "brd",
    name: "Blackrock Depths",
    codexAreaId: 1584,
    type: "dungeon",
    levelRange: "52–60",
    zone: "Blackrock Mountain",
    players: "5-player",
    summary: "Massive pre-raid hub with key attunements, fire resist pieces, and BiS trinkets.",
    bosses: [
      { name: "General Angerforge", tank: "Position by ramp to catch reinforcements.", healer: "Burst heal at 40% HP add call.", dps: "AoE/cleave guards quickly before finishing boss." },
      { name: "Emperor Dagran Thaurissan", tank: "Watch Avatar of Flame immunity window.", healer: "Keep tank topped; dispellable magic if needed.", dps: "Keep Princess alive for loot/quest credit; stop DPS during immunity." },
    ],
  },
  {
    id: "strat",
    name: "Stratholme",
    codexAreaId: 2017,
    type: "dungeon",
    levelRange: "58–60",
    zone: "Eastern Plaguelands",
    players: "5-player",
    summary: "Two wings (Live & Undead) dropping pre-raid BiS, Righteous Orbs, and the Baron mount.",
    bosses: [
      { name: "Balnazzar", tank: "Expect Sleep/Mind Control swaps; hold aggro fast.", healer: "Position safely to avoid silence interrupts.", dps: "CC mind-controlled allies rather than killing them." },
      { name: "Baron Rivendare", tank: "Keep near center so skeletons funnel cleanly.", healer: "Watch Unholy Aura ticking damage.", dps: "Immediately clear skeleton waves to stop boss heal." },
    ],
  },
  {
    id: "onyxia",
    name: "Onyxia's Lair",
    codexAreaId: 2159,
    type: "raid",
    levelRange: "60",
    zone: "Dustwallow Marsh",
    players: "40-player",
    summary: "Single-boss dragon lair rewarding Tier 2 helms and strong weapons. Clean positioning trivializes the fight.",
    bosses: [
      { name: "Onyxia", tank: "Phase 1: face to North wall, never stand behind tail. Phase 3: manage Fear with Fear Ward / Stance Dance.", healer: "Keep MT topped through Flame Breath; spot heal whelp tanks.", dps: "Phase 1: strict threat throttle. Phase 2: dodge Deep Breath & burst whelps. Phase 3: resume throttle after landing." },
    ],
  },
  {
    id: "zg",
    name: "Zul'Gurub",
    codexAreaId: 1977,
    type: "raid",
    levelRange: "60",
    zone: "Stranglethorn Vale",
    players: "20-player",
    summary: "Fast 20-man catch-up raid with strong weapons, head/leg enchants, and flexible 3-day lockout.",
    bosses: [
      { name: "High Priestess Jeklik", tank: "Chain-interrupt Great Heal during bat phase.", healer: "Keep raid out of Fire Bombs.", dps: "Clear bats quickly; assign dedicated kick rotation." },
      { name: "Hakkar the Soulflayer", tank: "Hold steady; swap cleanly on Mind Control.", healer: "Heavy raid healing during Blood Siphon.", dps: "Stand in Corrupted Blood poison just before Siphon to deny Hakkar's heal." },
    ],
  },
  {
    id: "bwl",
    name: "Blackwing Lair",
    codexAreaId: 2677,
    type: "raid",
    levelRange: "60",
    zone: "Blackrock Mountain",
    players: "40-player",
    summary: "Tier 2 flagship raid demanding tight threat management, Onyxia Scale Cloaks, and coordinated tank swaps.",
    bosses: [
      { name: "Razorgore the Untamed", tank: "Kite/hold dragonkin and mages smoothly around platform.", healer: "Avoid healing aggro near spawn doors.", dps: "Keep orb controller safe and peel fast." },
      { name: "Vaelastrasz the Corrupt", tank: "High-TPS rotation; swap smoothly before Burning Adrenaline kills MT.", healer: "Pre-heal tanks & raid-wide Fire Nova ticks.", dps: "Wait 2–3s for tank threat, then go all-out; run out on Burning Adrenaline." },
      { name: "Nefarian", tank: "Equip Onyxia Scale Cloak; kite/position during Warrior/Hunter class calls.", healer: "Keep MT up through Shadow Flame; adapt to Priest class call.", dps: "AoE bone constructs smoothly in Phase 3." },
    ],
  },
  {
    id: "naxx",
    name: "Naxxramas",
    codexAreaId: 3456,
    type: "raid",
    levelRange: "60",
    zone: "Eastern Plaguelands",
    players: "40-player",
    summary: "Pinnacle Classic 40-man raid across four wings culminating in Sapphiron and Kel'Thuzad.",
    bosses: [
      { name: "Patchwerk", tank: "Main tank + 2–3 Hateful Strike soakers kept topped above 75% HP.", healer: "Pre-cast big heals nonstop on Hateful tanks.", dps: "Pure DPS race — bring full consumables." },
      { name: "Sapphiron", tank: "Keep Frost Resist cap; position cleanly around Ice Blocks.", healer: "Heavy constant raid-wide healing through Frost Aura.", dps: "Hide behind Ice Blocks for Frost Breath; decurse immediately." },
      { name: "Kel'Thuzad", tank: "Separate adds in Phase 1; kick Frostbolt in Phase 2.", healer: "Spread out to avoid Frost Blast chains.", dps: "Hard interrupt rotation on Frostbolt; avoid Void Zones." },
    ],
  },
];

export interface WebGuidesViewProps {
  activeFlavor: string;
  initialPacks: WebCommunityPackSummary[];
  initialTab?: "leveling" | "encounters" | "raid-planner" | "community";
  initialClass?: string;
  initialSpec?: string;
  initialInstance?: string;
  initialInstanceFilter?: "all" | "dungeon" | "raid";
  onStateChange?: (next: {
    tab?: "encounters" | "raid-planner" | "community";
    class?: string;
    spec?: string;
    instance?: string;
    filter?: "dungeon" | "raid";
  }) => void;
  onOpenCodex?: (q?: string, kind?: string) => void;
  onOpenCodexEntity?: (kind: "item" | "spell" | "quest" | "npc" | "object" | "area", id: number) => void;
  onOpenPlanner?: (classId: string) => void;
  onOpenPacks?: () => void;
  onOpenMarket?: () => void;
  onOpenLogs?: () => void;
}

export function WebGuidesView({
  activeFlavor,
  initialPacks,
  initialTab,
  initialClass,
  initialSpec,
  initialInstance,
  initialInstanceFilter,
  onStateChange,
  onOpenCodex,
  onOpenCodexEntity,
  onOpenPlanner,
  onOpenPacks,
  onOpenMarket,
  onOpenLogs,
}: WebGuidesViewProps) {
  const flInfo = getFlavorInfo(activeFlavor);
  const [guidesCfg, setGuidesCfg] = useState<GuidesBackendConfig | null>(null);
  const [guideTab, setGuideTab] = useState<"leveling" | "encounters" | "raid-planner" | "community">(
    initialTab || "leveling",
  );

  useEffect(() => {
    let cancelled = false;
    void fetch(
      `${resolveApiBase()}/api/v1/config/guides?flavor=${encodeURIComponent(activeFlavor)}`,
    )
      .then((r) => (r.ok ? r.json() : null))
      .then((d: GuidesBackendConfig | null) => {
        if (!cancelled) setGuidesCfg(d);
      })
      .catch(() => {
        if (!cancelled) setGuidesCfg(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activeFlavor]);
  const [instanceFilter, setInstanceFilter] = useState<"all" | "dungeon" | "raid">(
    initialInstanceFilter || "all",
  );
  const [selectedInstanceId, setSelectedInstanceId] = useState(
    initialInstance || "onyxia",
  );
  const [selectedClassId, setSelectedClassId] = useState(
    initialClass || "hunter",
  );
  const [selectedSpecKey, setSelectedSpecKey] = useState(
    initialSpec || "bm",
  );
  const [searchQuery, setSearchQuery] = useState("");

  const pushState = (patch: Partial<{
    tab: "leveling" | "encounters" | "raid-planner" | "community";
    class: string;
    spec: string;
    instance: string;
    filter: "all" | "dungeon" | "raid";
  }>) => {
    const nextTab = patch.tab ?? guideTab;
    const nextClass = patch.class ?? selectedClassId;
    const nextSpec = patch.spec ?? selectedSpecKey;
    const nextInst = patch.instance ?? selectedInstanceId;
    const nextFilter = patch.filter ?? instanceFilter;
    onStateChange?.({
      tab: nextTab !== "leveling" ? nextTab : undefined,
      class: nextClass !== "hunter" ? nextClass : undefined,
      spec: nextSpec !== "bm" ? nextSpec : undefined,
      instance: nextInst !== "onyxia" ? nextInst : undefined,
      filter: nextFilter !== "all" ? nextFilter : undefined,
    });
  };

  const flavorInstances = useMemo(
    () =>
      activeFlavor === "forever"
        ? INSTANCE_GUIDES.filter(
            (inst) => inst.id !== "zg" && inst.id !== "bwl" && inst.id !== "naxx",
          )
        : INSTANCE_GUIDES,
    [activeFlavor],
  );
  const filteredInstances = useMemo(
    () =>
      flavorInstances.filter(
        (inst) => instanceFilter === "all" || inst.type === instanceFilter,
      ),
    [flavorInstances, instanceFilter],
  );
  const activeInstance = useMemo(
    () =>
      filteredInstances.find((i) => i.id === selectedInstanceId) ??
      filteredInstances[0] ??
      flavorInstances[0],
    [filteredInstances, selectedInstanceId, flavorInstances],
  );

  const activeClass = useMemo(
    () => CLASS_GUIDES.find((c) => c.id === selectedClassId) ?? CLASS_GUIDES[0],
    [selectedClassId],
  );
  const activeSpec = useMemo(
    () =>
      activeClass.specs.find((s) => s.key === selectedSpecKey) ??
      activeClass.specs[0],
    [activeClass, selectedSpecKey],
  );

  const levelingPacks = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return initialPacks
      .filter((p) => p.kind === "leveling")
      .filter((p) => {
        if (!q) return true;
        return (
          p.name.toLowerCase().includes(q) ||
          (p.tagline || "").toLowerCase().includes(q) ||
          (p.description || "").toLowerCase().includes(q)
        );
      })
      .slice(0, 12);
  }, [initialPacks, searchQuery]);

  return (
    <div className="lf-guides-shell">
      <section className="lf-guides-hero">
        <div>
          <span className="lf-guides-kicker">
            {flInfo.label} · {guidesCfg?.headline || "Class Builds & Rotations"}
          </span>
          <h1>{guidesCfg?.headline || "Class Builds & Rotations"}</h1>
          <p className="meta">
            {guidesCfg?.tagline ||
              "Opinionated specs, openers, core rotations, and train-vs-skip lists for every class."}
          </p>
        </div>
        <div className="lf-guides-hero-actions">
          {onOpenPlanner && (
            <button
              type="button"
              className="lf-mini-btn active"
              onClick={() => onOpenPlanner(activeClass.id)}
            >
              Open {activeClass.name} Talents →
            </button>
          )}
          {onOpenCodex && (
            <button
              type="button"
              className="lf-mini-btn"
              onClick={() => onOpenCodex("")}
            >
              Browse Codex
            </button>
          )}
          {onOpenMarket && (
            <button
              type="button"
              className="lf-mini-btn"
              onClick={onOpenMarket}
            >
              Check AH Prices
            </button>
          )}
        </div>
      </section>

      {/* Section Mode Toggle */}
      <div className="lf-guides-spec-tabs">
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "leveling" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("leveling");
            pushState({ tab: "leveling" });
          }}
        >
          Class &amp; 1–60 Leveling
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "encounters" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("encounters");
            pushState({ tab: "encounters" });
          }}
        >
          Dungeons &amp; Raids ({flavorInstances.length})
        </button>
        <a
          href={`/${activeFlavor}/raid-planner`}
          className="lf-mini-btn"
          style={{ textDecoration: "none", display: "inline-flex", alignItems: "center" }}
        >
          Raid Planner →
        </a>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "community" ? "active" : ""}`}
          onClick={() => {
            setGuideTab("community");
            pushState({ tab: "community" });
          }}
        >
          Community Guides
        </button>
      </div>

      {guideTab === "community" ? (
        <CommunityGuidesPanel flavor={activeFlavor} />
      ) : guideTab === "raid-planner" ? (
        <WebRaidPlannerView flavor={activeFlavor} />
      ) : guideTab === "encounters" ? (
        <section className="lf-guides-section">
          <div className="lf-guides-row-head">
            <div className="lf-guides-spec-tabs">
              {(["all", "dungeon", "raid"] as const).map((t) => (
                <button
                  key={t}
                  type="button"
                  className={`lf-guides-class-pill ${instanceFilter === t ? "active" : ""}`}
                  onClick={() => {
                    setInstanceFilter(t);
                    pushState({ filter: t });
                  }}
                >
                  {t === "all" ? "All Instances" : t === "dungeon" ? "Dungeons" : "Raids"}
                </button>
              ))}
            </div>
            {onOpenLogs && (
              <button
                type="button"
                className="lf-text-link"
                onClick={onOpenLogs}
              >
                Browse Top Raid Logs →
              </button>
            )}
          </div>

          <div className="lf-guides-class-bar">
            {filteredInstances.map((inst) => (
              <button
                key={inst.id}
                type="button"
                className={`lf-guides-class-pill ${activeInstance.id === inst.id ? "active" : ""}`}
                onClick={() => {
                  setSelectedInstanceId(inst.id);
                  pushState({ instance: inst.id });
                }}
              >
                <span className="lf-guides-lvl-badge" style={{ padding: "1px 6px" }}>
                  {inst.levelRange}
                </span>
                {inst.name}
              </button>
            ))}
          </div>

          <div className="lf-section-card">
            <div className="lf-guides-spec-head">
              <div>
                <h2 style={{ margin: 0 }}>{activeInstance.name}</h2>
                <span className="meta">
                  {activeInstance.players} · {activeInstance.zone} · Lv{" "}
                  {activeInstance.levelRange}
                </span>
              </div>
              <div className="lf-guides-hero-actions">
                {activeInstance.codexAreaId ? (
                  <a
                    href={buildCodexPath(activeFlavor, {
                      kind: "area",
                      id: activeInstance.codexAreaId,
                    })}
                    className="lf-mini-btn"
                    style={{ textDecoration: "none" }}
                    onClick={(e) => {
                      if (
                        !onOpenCodexEntity ||
                        e.metaKey ||
                        e.ctrlKey ||
                        e.shiftKey ||
                        e.altKey ||
                        e.button !== 0
                      ) {
                        return;
                      }
                      e.preventDefault();
                      onOpenCodexEntity("area", activeInstance.codexAreaId!);
                    }}
                  >
                    Map &amp; Codex Entry →
                  </a>
                ) : onOpenCodex ? (
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => onOpenCodex(activeInstance.name)}
                  >
                    Search in Codex →
                  </button>
                ) : null}
                {onOpenLogs && (
                  <button
                    type="button"
                    className="lf-mini-btn active"
                    onClick={onOpenLogs}
                  >
                    View Logs →
                  </button>
                )}
              </div>
            </div>
            <p className="lf-guides-summary">{activeInstance.summary}</p>
            <div className="lf-guides-boss-list">
              {activeInstance.bosses.map((boss) => (
                <div key={boss.name} className="lf-guides-boss-card">
                  <div className="lf-guides-row-head">
                    <strong>{boss.name}</strong>
                    <a
                      href={`/${flInfo.slug}/codex?q=${encodeURIComponent(boss.name)}`}
                      className="lf-text-link"
                      onClick={(e) => {
                        if (
                          !onOpenCodex ||
                          e.metaKey ||
                          e.ctrlKey ||
                          e.shiftKey ||
                          e.altKey ||
                          e.button !== 0
                        ) {
                          return;
                        }
                        e.preventDefault();
                        onOpenCodex(boss.name);
                      }}
                    >
                      Loot &amp; Codex →
                    </a>
                  </div>
                  <div className="lf-guides-role-grid">
                    <div>
                      <span className="lf-guides-role-tag tank">Tank</span>
                      <span>{boss.tank}</span>
                    </div>
                    <div>
                      <span className="lf-guides-role-tag healer">Healer</span>
                      <span>{boss.healer}</span>
                    </div>
                    <div>
                      <span className="lf-guides-role-tag dps">DPS</span>
                      <span>{boss.dps}</span>
                    </div>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </section>
      ) : (
      <>
      {/* Class Selector */}
      <section className="lf-guides-section">
        <div className="lf-guides-class-bar">
          {CLASS_GUIDES.map((cls) => (
            <button
              key={cls.id}
              type="button"
              className={`lf-guides-class-pill ${cls.id === activeClass.id ? "active" : ""}`}
              style={
                cls.id === activeClass.id
                  ? { borderColor: cls.color, color: cls.color }
                  : undefined
              }
              onClick={() => {
                setSelectedClassId(cls.id);
                setSelectedSpecKey(cls.specs[0].key);
                pushState({ class: cls.id, spec: cls.specs[0].key });
              }}
            >
              <span
                className="lf-guides-class-dot"
                style={{ backgroundColor: cls.color }}
              />
              {cls.name}
            </button>
          ))}
        </div>

        {activeClass.specs.length > 1 && (
          <div className="lf-guides-spec-tabs">
            {activeClass.specs.map((sp) => (
              <button
                key={sp.key}
                type="button"
                className={`lf-mini-btn ${sp.key === activeSpec.key ? "active" : ""}`}
                onClick={() => {
                  setSelectedSpecKey(sp.key);
                  pushState({ spec: sp.key });
                }}
              >
                {sp.specName}
              </button>
            ))}
          </div>
        )}

        <div className="lf-guides-detail-grid">
          <div className="lf-section-card lf-guides-overview-card">
            <div className="lf-guides-spec-head">
              <div>
                <h2 style={{ color: activeClass.color, margin: 0 }}>
                  {activeClass.name} — {activeSpec.specName}
                </h2>
                <span className="meta">{activeSpec.role}</span>
              </div>
              {onOpenPlanner && (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => onOpenPlanner(activeClass.id)}
                >
                  Plan Talents →
                </button>
              )}
            </div>
            <p className="lf-guides-summary">{activeSpec.summary}</p>
            <div className="lf-guides-stat-line">
              <span className="meta">Stat Priority:</span>{" "}
              <strong>{activeSpec.statPriority}</strong>
            </div>
            <div className="lf-guides-stat-line">
              <span className="meta">Talent Priority:</span>{" "}
              <span>{activeSpec.talentTip}</span>
            </div>
            <div style={{ marginTop: 12 }}>
              <span className="meta" style={{ display: "block", marginBottom: 6 }}>
                Core Rotation &amp; Opener
              </span>
              <ol className="lf-guides-list" style={{ paddingLeft: 18, margin: 0 }}>
                {activeSpec.rotation.map((step) => (
                  <li key={step} style={{ marginBottom: 4 }}>{step}</li>
                ))}
              </ol>
            </div>
            {guidesCfg?.inGameCallout && (
              <div
                style={{
                  marginTop: 14,
                  padding: "10px 12px",
                  borderRadius: 8,
                  background: "rgba(99, 102, 241, 0.10)",
                  border: "1px solid rgba(99, 102, 241, 0.28)",
                  fontSize: "0.86rem",
                }}
              >
                {guidesCfg.inGameCallout}
              </div>
            )}
          </div>

          <div className="lf-section-card">
            <h4>Train Always (High Value)</h4>
            <ul className="lf-guides-list train">
              {activeSpec.trainAlways.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ul>
          </div>

          <div className="lf-section-card">
            <h4>Skip While Leveling (Save Gold)</h4>
            <ul className="lf-guides-list skip">
              {activeSpec.skipToSaveGold.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ul>
          </div>
        </div>
      </section>

      {/* Leveling Route Milestones (strictly backend-driven per game flavor) */}
      {(guidesCfg?.routeMilestones?.length ?? 0) > 0 && (
      <section className="lf-section-card lf-guides-section">
        <div className="lf-guides-row-head">
          <h4>{guidesCfg!.milestonesTitle || `Progression (${flInfo.label})`}</h4>
          {onOpenPacks && (
            <button
              type="button"
              className="lf-text-link"
              onClick={onOpenPacks}
            >
              Open In-Game Path &amp; Packs →
            </button>
          )}
        </div>
        <div className="lf-guides-milestones">
          {guidesCfg!.routeMilestones.map((m) => (
            <div key={m.range} className="lf-guides-milestone-card">
              <span className="lf-guides-lvl-badge">{m.range}</span>
              <strong>{m.zones}</strong>
              <span className="meta">{m.note}</span>
            </div>
          ))}
        </div>
      </section>
      )}

      {/* Community Shared Leveling Guides */}
      <section className="lf-section-card lf-guides-section">
        <div className="lf-guides-row-head">
          <h4>Community Leveling Routes ({levelingPacks.length})</h4>
          <input
            type="search"
            className="lf-input"
            style={{ maxWidth: 260 }}
            placeholder="Filter community routes…"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
          />
        </div>
        {levelingPacks.length === 0 ? (
          <p className="meta">
            No public leveling packs match yet. Share your own route from
            LiteForge Desktop or browse all{" "}
            {onOpenPacks ? (
              <button
                type="button"
                className="lf-text-link"
                onClick={onOpenPacks}
              >
                Community Packs
              </button>
            ) : (
              "Community Packs"
            )}
            .
          </p>
        ) : (
          <div className="lf-guides-packs-grid">
            {levelingPacks.map((pk) => (
              <div key={pk.id} className="lf-guides-pack-card">
                <div className="lf-guides-pack-head">
                  <strong>{pk.name}</strong>
                  <span className="meta">{pk.downloads} pulls</span>
                </div>
                {(pk.tagline || pk.description) && (
                  <p className="meta" style={{ margin: "4px 0 8px" }}>
                    {pk.tagline || pk.description}
                  </p>
                )}
                <div className="lf-guides-pack-foot meta">
                  <span>{pk.itemCount} steps</span>
                  {onOpenPacks && (
                    <button
                      type="button"
                      className="lf-text-link"
                      onClick={onOpenPacks}
                    >
                      Open Pack →
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
      </>
      )}
    </div>
  );
}
