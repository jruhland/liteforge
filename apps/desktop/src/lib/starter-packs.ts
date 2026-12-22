import type { ProviderKind, WowFlavor } from "./types";

export interface StarterPackAddon {
  provider: ProviderKind;
  externalId: string;
  name: string;
  role: string;
}

export interface StarterPack {
  id: string;
  name: string;
  tagline: string;
  badge: string;
  recommendedFlavors: WowFlavor[];
  addons: StarterPackAddon[];
}

export const STARTER_PACKS: StarterPack[] = [
  {
    id: "mplus-raiding",
    name: "Mythic+ & Raiding Essentials",
    tagline:
      "Boss timers, dungeon alerts, custom auras, nameplates, and M+ score tracking for endgame groups.",
    badge: "Endgame",
    recommendedFlavors: ["retail", "retail_ptr", "retail_beta"],
    addons: [
      {
        provider: "git_hub",
        externalId: "BigWigsMods/BigWigs",
        name: "BigWigs Bossmods",
        role: "Raid boss timers",
      },
      {
        provider: "git_hub",
        externalId: "BigWigsMods/LittleWigs",
        name: "LittleWigs",
        role: "Dungeon & M+ boss alerts",
      },
      {
        provider: "git_hub",
        externalId: "WeakAuras/WeakAuras2",
        name: "WeakAuras",
        role: "Custom combat auras & HUDs",
      },
      {
        provider: "git_hub",
        externalId: "Tercioo/Plater-Nameplates",
        name: "Plater Nameplates",
        role: "Threat, castbars & debuffs",
      },
      {
        provider: "git_hub",
        externalId: "RaiderIO/raiderio-addon",
        name: "Raider.IO",
        role: "M+ score & raid progress",
      },
      {
        provider: "git_hub",
        externalId: "tullamods/OmniCC",
        name: "OmniCC",
        role: "Cooldown timers on buttons",
      },
    ],
  },
  {
    id: "classic-leveling",
    name: "Classic & Anniversary Leveling",
    tagline:
      "Essential quest markers, clean bags, enhanced world map, and boss alerts for Classic realms.",
    badge: "Classic",
    recommendedFlavors: ["classic", "classic_era", "classic_anniversary", "forever"],
    addons: [
      {
        provider: "git_hub",
        externalId: "Questie/Questie",
        name: "Questie",
        role: "Map quest markers & objectives",
      },
      {
        provider: "git_hub",
        externalId: "DeadlyBossMods/DBM-Retail",
        name: "Deadly Boss Mods (DBM)",
        role: "Dungeon & raid timers",
      },
      {
        provider: "git_hub",
        externalId: "Cidan/BetterBags",
        name: "BetterBags",
        role: "Categorized all-in-one bags",
      },
      {
        provider: "git_hub",
        externalId: "Nevcairiel/Mapster",
        name: "Mapster",
        role: "Map coordinates & fog reveal",
      },
      {
        provider: "git_hub",
        externalId: "tullamods/Dominos",
        name: "Dominos",
        role: "Lightweight action bars",
      },
      {
        provider: "git_hub",
        externalId: "tullamods/OmniCC",
        name: "OmniCC",
        role: "Numeric cooldown text",
      },
    ],
  },
  {
    id: "minimalist-ui",
    name: "Clean Minimalist UI",
    tagline:
      "Complete dark UI overhaul with ElvUI, crisp nameplates, categorized bags, and silent Lua error capture.",
    badge: "All Flavors",
    recommendedFlavors: [
      "retail",
      "classic",
      "classic_era",
      "classic_anniversary",
      "forever",
    ],
    addons: [
      {
        provider: "tuk_ui",
        externalId: "elvui",
        name: "ElvUI",
        role: "Complete modern UI suite",
      },
      {
        provider: "git_hub",
        externalId: "Tercioo/Plater-Nameplates",
        name: "Plater Nameplates",
        role: "Customizable nameplates",
      },
      {
        provider: "git_hub",
        externalId: "Cidan/BetterBags",
        name: "BetterBags",
        role: "Categorized inventory",
      },
      {
        provider: "git_hub",
        externalId: "funkydude/BugSack",
        name: "BugSack",
        role: "Silent Lua error sack",
      },
      {
        provider: "git_hub",
        externalId: "funkydude/BasicChatMods",
        name: "BasicChatMods",
        role: "Clean chat copy & URLs",
      },
    ],
  },
  {
    id: "combat-qol",
    name: "Combat & Quality of Life",
    tagline:
      "Modular Blizzard-friendly upgrade with rotation helper, unit frames, action bars, and CVar tuning.",
    badge: "All Flavors",
    recommendedFlavors: [
      "retail",
      "classic",
      "classic_era",
      "classic_anniversary",
      "forever",
    ],
    addons: [
      {
        provider: "git_hub",
        externalId: "DeadlyBossMods/DBM-Retail",
        name: "Deadly Boss Mods (DBM)",
        role: "Boss encounter warnings",
      },
      {
        provider: "git_hub",
        externalId: "Hekili/hekili",
        name: "Hekili Priority Helper",
        role: "Rotation recommendations",
      },
      {
        provider: "git_hub",
        externalId: "Nevcairiel/Bartender4",
        name: "Bartender4",
        role: "Flexible action bars",
      },
      {
        provider: "git_hub",
        externalId: "Nevcairiel/ShadowedUnitFrames",
        name: "Shadowed Unit Frames",
        role: "Clean unit & raid frames",
      },
      {
        provider: "git_hub",
        externalId: "tullamods/tullaRange",
        name: "tullaRange",
        role: "Out-of-range button tinting",
      },
      {
        provider: "git_hub",
        externalId: "sylvanaar/prat-3-0",
        name: "Prat 3.0",
        role: "Enhanced chat & history",
      },
      {
        provider: "git_hub",
        externalId: "Stanzilla/AdvancedInterfaceOptions",
        name: "AdvancedInterfaceOptions",
        role: "Hidden WoW CVar settings",
      },
    ],
  },
];
