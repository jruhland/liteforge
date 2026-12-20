import { useMemo, useState } from "react";
import { CommunityGuidesPanel } from "./CommunityGuidesPanel";
import { getFlavorInfo } from "./flavors";
import type { WebCommunityPackSummary } from "./types";
import { WebRaidPlannerView } from "./WebRaidPlannerView";

export interface ClassGuideSpec {
  key: string;
  specName: string;
  role: string;
  summary: string;
  statPriority: string;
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
        role: "Ranged DPS / Solo King",
        summary:
          "Lowest downtime in 1–60. Your pet holds threat on elites and multi-pulls while you weave Auto Shot and Serpent Sting.",
        statPriority: "Agility > Stamina > Attack Power > Intellect",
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
        role: "Ranged DPS / Sustain",
        summary:
          "Fear/dot-juggle or drain-tank with Siphon Life + Life Tap. Virtually zero eating or drinking from 24 to 60.",
        statPriority: "Spell Power > Stamina > Shadow Power > Spirit",
        trainAlways: [
          "Corruption & Curse of Agony",
          "Immolate (for openers)",
          "Drain Life & Life Tap",
          "Siphon Life (30) & Dark Pact (40)",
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
        role: "Ranged DPS / AoE & Control",
        summary:
          "Safest caster leveling spec. Shatter combos, Ice Barrier, and Blizzard slow make soloing elites and dungeon groups effortless.",
        statPriority: "Intellect > Spell Power > Stamina > Spirit",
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
        role: "Melee DPS (2H Cleave)",
        summary:
          "Highest solo kill speed once you unlock Sweeping Strikes (30) and Mortal Strike (40). Always prioritize your weapon upgrade.",
        statPriority: "Weapon DPS > Strength > Stamina > Agility",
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
          "Mocking Blow / Challenged Shout unless tanking",
          "High-rank Hamstring (use Rank 1)",
        ],
        talentTip:
          "Improved Overpower -> Deep Wounds -> Sweeping Strikes -> Mortal Strike.",
      },
      {
        key: "prot",
        specName: "Protection",
        role: "Tank (Dungeon & Multi-Pull)",
        summary:
          "Instant dungeon groups and safe 2–3 mob pulls with Revenge + Shield Slam scaling. Great choice for duo or dungeon-heavy leveling.",
        statPriority: "Stamina > Strength > Block Value > Agility",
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
        role: "Melee DPS (2H Auto)",
        summary:
          "Steady, safe soloing with Seal of Command and minimal downtime. Strongest with a slow two-handed weapon.",
        statPriority: "Weapon DPS > Strength > Stamina > Agility",
        trainAlways: [
          "Seal of Command (20) & Seal of Righteousness",
          "Judgement & Blessing of Might / Wisdom",
          "Holy Light / Flash of Light (top rank)",
          "Divine Shield & Lay on Hands",
          "Hammer of Justice & Purify/Cleanse",
          "Sanctity Aura & Retribution Aura",
        ],
        skipToSaveGold: [
          "Seal of Light / Wisdom unless AoE grinding",
          "Turn Undead / Exorcism early niche ranks",
          "High-rank Hammer of Justice (stun duration scales slowly)",
        ],
        talentTip:
          "Benediction -> Seal of Command -> Pursuit of Justice -> Vengeance.",
      },
      {
        key: "prot",
        specName: "Protection",
        role: "Tank / AoE Grinder",
        summary:
          "Shines in dungeon spam and AoE grinding undead/melee camps with Consecration, Blessing of Sanctuary, and Retribution Aura.",
        statPriority: "Stamina > Intellect > Strength > Spell Power",
        trainAlways: [
          "Consecration (keep current rank)",
          "Retribution Aura & Devotion Aura",
          "Blessing of Sanctuary (30) & Wisdom",
          "Holy Shield (40) & Seal of Light",
          "Righteous Fury & Hammer of Justice",
        ],
        skipToSaveGold: [
          "Seal of Command (unless swapping 2H)",
          "High-rank Judgement if mana-starved",
        ],
        talentTip:
          "Take Consecration in Holy early (11 pts), then Redoubt, Precision, Blessing of Sanctuary, and Holy Shield.",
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
        role: "Melee DPS",
        summary:
          "Top single-target melee leveling with Blade Flurry, Adrenaline Rush, and reliable Riposte parries.",
        statPriority: "Weapon DPS > Agility > Strength > Stamina",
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
          "Precision + Dual Wield Spec + Riposte -> Blade Flurry -> Sword Spec -> Adrenaline Rush.",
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
        role: "Melee DPS / Hybrid",
        summary:
          "Zero downtime thanks to shifting out to Regrowth/Rejuvenation while energy regenerates, plus Feline Swiftness at 20.",
        statPriority: "Agility > Strength > Stamina > Intellect",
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
          "Ferocity -> Feral Instinct -> Feline Swiftness -> Omen of Clarity -> Leader of the Pack.",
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
        role: "Ranged DPS / Healer",
        summary:
          "Power Word: Shield + Mind Blast + SW:P + wand finishes give smooth, zero-water kills. Spirit Tap carries your entire mana bar.",
        statPriority: "Wand DPS > Spirit > Spell Power > Intellect",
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
        role: "Melee DPS / Hybrid",
        summary:
          "Strong burst with Rockbiter/Windfury Weapon and Shock weaving, plus Ghost Wolf at 20 for fast zone travel.",
        statPriority: "Weapon DPS > Strength > Agility > Intellect",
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
          "Shield Spec / Ancestral Knowledge -> Flurry -> Stormstrike.",
      },
    ],
  },
];

const FOREVER_ROUTE_MILESTONES = [
  { range: "1–12", zones: "Starting Zones", note: "Fast class quests & weapon upgrades first." },
  { range: "12–22", zones: "Barrens / Westfall / Darkshore", note: "Keep quest log lean under the 40-quest cap." },
  { range: "22–34", zones: "Ashenvale / Stonetalon / Duskwood / Wetlands", note: "Unlock mount prep & key travel forms." },
  { range: "34–46", zones: "STV / Desolace / Arathi / Dustwallow", note: "Prioritize green/yellow chain hubs for gold efficiency." },
  { range: "46–56", zones: "Tanaris / Un'Goro / Felwood / Plaguelands", note: "Skip low-XP fillers; prep turn-ins." },
  { range: "57–60", zones: "Mount Hyjal", note: "Enter Mount Hyjal as early as 57 for peak XP/hr & upgrades." },
];

export interface EncounterBoss {
  name: string;
  tank: string;
  healer: string;
  dps: string;
}

export interface InstanceGuide {
  id: string;
  name: string;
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
  onOpenCodex?: (q?: string, kind?: string) => void;
  onOpenPlanner?: (classId: string) => void;
  onOpenPacks?: () => void;
  onOpenMarket?: () => void;
  onOpenLogs?: () => void;
}

export function WebGuidesView({
  activeFlavor,
  initialPacks,
  onOpenCodex,
  onOpenPlanner,
  onOpenPacks,
  onOpenMarket,
  onOpenLogs,
}: WebGuidesViewProps) {
  const flInfo = getFlavorInfo(activeFlavor);
  const [guideTab, setGuideTab] = useState<"leveling" | "encounters" | "raid-planner" | "community">("leveling");
  const [instanceFilter, setInstanceFilter] = useState<"all" | "dungeon" | "raid">("all");
  const [selectedInstanceId, setSelectedInstanceId] = useState("onyxia");
  const [selectedClassId, setSelectedClassId] = useState("hunter");
  const [selectedSpecKey, setSelectedSpecKey] = useState("bm");
  const [searchQuery, setSearchQuery] = useState("");

  const filteredInstances = useMemo(
    () =>
      INSTANCE_GUIDES.filter(
        (inst) => instanceFilter === "all" || inst.type === instanceFilter,
      ),
    [instanceFilter],
  );
  const activeInstance = useMemo(
    () =>
      filteredInstances.find((i) => i.id === selectedInstanceId) ??
      filteredInstances[0] ??
      INSTANCE_GUIDES[0],
    [filteredInstances, selectedInstanceId],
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
            {flInfo.label} · 1–60 Leveling &amp; Gold Efficiency
          </span>
          <h1>Class Guides &amp; Leveling Routes</h1>
          <p className="meta">
            Opinionated leveling specs, what to train vs. skip to save gold, and
            community-shared leveling routes wired directly into Codex &amp; the
            Talent Planner.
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
          onClick={() => setGuideTab("leveling")}
        >
          Class &amp; 1–60 Leveling
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "encounters" ? "active" : ""}`}
          onClick={() => setGuideTab("encounters")}
        >
          Dungeons &amp; Raids ({INSTANCE_GUIDES.length})
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "raid-planner" ? "active" : ""}`}
          onClick={() => setGuideTab("raid-planner")}
        >
          Raid &amp; Dual-Spec Planner
        </button>
        <button
          type="button"
          className={`lf-mini-btn ${guideTab === "community" ? "active" : ""}`}
          onClick={() => setGuideTab("community")}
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
                  onClick={() => setInstanceFilter(t)}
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
                onClick={() => setSelectedInstanceId(inst.id)}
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
                {onOpenCodex && (
                  <button
                    type="button"
                    className="lf-mini-btn"
                    onClick={() => onOpenCodex(activeInstance.bosses[0]?.name || activeInstance.name, "npc")}
                  >
                    Lookup Bosses in Codex →
                  </button>
                )}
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
                    {onOpenCodex && (
                      <button
                        type="button"
                        className="lf-text-link"
                        onClick={() => onOpenCodex(boss.name, "npc")}
                      >
                        Loot &amp; Codex →
                      </button>
                    )}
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
                onClick={() => setSelectedSpecKey(sp.key)}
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
              <span className="meta">Talent Path:</span>{" "}
              <span>{activeSpec.talentTip}</span>
            </div>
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

      {/* Leveling Route Milestones */}
      <section className="lf-section-card lf-guides-section">
        <div className="lf-guides-row-head">
          <h4>1–60 Zone Progression ({flInfo.label})</h4>
          {onOpenPacks && (
            <button
              type="button"
              className="lf-text-link"
              onClick={onOpenPacks}
            >
              Pull Routes in Desktop / Packs →
            </button>
          )}
        </div>
        <div className="lf-guides-milestones">
          {FOREVER_ROUTE_MILESTONES.map((m) => (
            <div key={m.range} className="lf-guides-milestone-card">
              <span className="lf-guides-lvl-badge">{m.range}</span>
              <strong>{m.zones}</strong>
              <span className="meta">{m.note}</span>
            </div>
          ))}
        </div>
      </section>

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
