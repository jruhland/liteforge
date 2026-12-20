# Competitor Analysis: Raider.IO (`raiderio.com`)

> Catalogued `2026-12-20` to benchmark parity gaps and identify where LiteForge can decisively outperform Raider.IO across **WoW Forever**, **Classic**, and **Retail**.

## What Raider.IO Does Well (Core Pillars)
1. **Character & Guild Progression Profiles** — Unified profiles showing raid clear status (e.g. `8/8`), boss kill counts, difficulty breakdowns, realm/region/world ranks, and historical tier snapshots.
2. **Leaderboards & Rankings** — Global, regional, and realm leaderboards for Mythic+ score (Retail), raid progression clears, and dungeon timing/speedruns.
3. **Race to World First / Live Progress** — Real-time boss kill & wipe tracking, pull counts, and media coverage during new raid tier launches.
4. **Recruitment Marketplace (Guild ↔ Player)** — Searchable directory of recruiting guilds (schedule, roles needed, raid size, loot system) AND players advertising "Looking for Guild", with direct web links.
5. **In-Game Tooltip Addon + Desktop Sync Client** — Companion desktop app continuously refreshes a lightweight in-game DB so unit hover tooltips & Group Finder show live progression, score, and recruitment status automatically.
6. **External Links & Ecosystem** — Links characters/kills out to Armory & Warcraft Logs (does **not** own combat logs, Codex, guides, or addon management).

---

## Parity Matrix: LiteForge vs. Raider.IO

| Capability | Raider.IO | LiteForge (Today) | Gap / Opportunity |
|---|---|---|---|
| **Guild Kill Progression Rankings** | Global / Region / Realm, per tier & difficulty | `/{flavor}/guilds` rankings from logged kills | Add **realm/region filters**, **pull count**, and **first-kill timestamp** breakdowns |
| **Dungeon Speedrun & Kill Leaderboards** | M+ score & timed keys (Retail) | `GET /api/v1/logs/speedruns` (fastest kills & runs) | Build a **unified Dungeons/Raids Score & Speedrun leaderboard** page per flavor (Retail M+ score + Forever/Classic dungeon speedrun rating) |
| **Guild Recruitment Board** | Guild posts + LFGuild player cards + filters | Recruitment posts + 1-click applications (`guild_ops.rs`) | Add **"Looking for Guild" player cards** (auto-populated from synced Armory characters) + **role/day/flavor filters** |
| **Raid & Boss History on Character Profiles** | Per-boss kill counts, best times, parses | Armory gear/talents + Logs + Guild Ledger | Surface **per-boss kill count & fastest kill** directly on Armory character profiles |
| **In-Game Hover Tooltips (Companion)** | Progression, score & recruitment tags in tooltip/LFG | `LiteForgeCompanion` suite (Core, Armory, Codex, Cooldowns, Guide, LootCouncil) | Add a lightweight **tooltip data snapshot** synced by LiteForge Desktop (`LiteForgeCompanion_Armory` or `Core`) showing Guild, raid progress & recruiting status in-game |
| **Live Raid Progression Feed (RWF-style)** | Live pull counter, best %, kill alerts | Live Combat Logging + Discord webhooks | Optional **guild live-progress ticker** on `/{flavor}/guilds` during active raids |
| **Combat Log Analysis & Boss Replays** | ❌ Links out to WCL | ✅ Built-in parser, pull compare, boss room replays & run lines | **LiteForge advantage** — single click from progression rank → actual replay |
| **Codex / Item Database & Drop Rates** | ❌ Links out to Wowhead | ✅ Native crowdsourced Codex, quest chains, Wilson CIs & item patch history | **LiteForge advantage** — integrated gear upgrade card & soft-reserves |
| **Addon Manager & Self-Hosted Mirror** | ❌ Separate from CurseForge | ✅ Native Tauri manager + `/api/v1/cf` read-through mirror + hybrid search | **LiteForge advantage** — already runs the desktop client players install |
| **Class Guides & Raid Planner** | ❌ Basic/external | ✅ Backend-driven class builds, rotations, auto 5-man groups & boss assignments | **LiteForge advantage** |
| **Guild Loot & Attendance Ledger** | ❌ None | ✅ Pure factual ledger with log attendance + officer overrides | **LiteForge advantage** |

---

## Where LiteForge Beats Raider.IO (Do Not Lose Focus)
- **Zero-redirect all-in-one loop:** Raider.IO sends players to **3+ other sites** (Wowhead for items, WCL for logs, CurseForge for addons, Google Sheets for raid planning/loot). LiteForge owns the entire vertical natively — fast, ad-free, and backed by one desktop app + one Battle.net login.
- **WoW Forever-first authenticity:** Raider.IO is heavily Retail/M+-centric; LiteForge owns WoW Forever's exact rulesets, custom dungeons, realmless character model, and 1.60.1 data natively.

## High-Value Next Steps (Parity → Leapfrog)
1. **In-Game Tooltip Snapshot via LiteForge Desktop** — Sync a compact read-only progress/recruitment snapshot into `LiteForgeCompanion` so hovering a player or LFG applicant shows raid progress, dungeon speedrun bests, and whether their guild is recruiting — directly matching Raider.IO's #1 viral adoption loop.
2. **"Looking for Guild" Player Profiles** — Reuse synced Armory characters so players can flip one toggle (`LFG`) with preferred role/days/raid times instead of typing out forum posts.
3. **Character Profile Boss Kills & Best Times** — Join `logs_server` kill records onto Armory character pages (pure factual: kill count, fastest kill, latest log link).
4. **Live Raid Progress Strip on `/{flavor}/guilds`** — Surface active live-logged guilds with current boss & best pull during raid nights.
5. **Flavor-Specific Progression Filters** — Add realm/ruleset + difficulty/tier filtering on `/{flavor}/guilds` and dungeon speedrun leaderboards.
