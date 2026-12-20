# LiteForge Competitive Breakdown

Living snapshot of how LiteForge compares against the 7 major tools WoW players stitch together today, focusing on **one standout capability each competitor has that we don't yet** and how LiteForge closes the gap with a unified, ad-free platform.

> **LiteForge's core edge across all 7:** Zero ads, one Battle.net + Discord login, canonical `GameScope` (`flavor` + `ruleset` / `realm`), auto-synced Guild Groups, passive `SavedVariables` ingestion, and native WoW Forever fidelity.

---

## Summary Matrix

| Competitor | Core Role | Great Feature They Have That We Don't | Where LiteForge Already Competes / Wins |
|---|---|---|---|
| **Wago.io** | UI strings, WeakAuras, Plater, ElvUI, MDT routes | **Versioned, 1-click copyable UI/config string hub** with dependency/class filtering, ratings, and creator packs | Community addon packs & shareable leveling routes (`LFG1`), plus Creator Groups for ad-free private/paid distribution |
| **Warcraft Logs** | Combat log analysis, parses, rankings | **Character parse profile page** (per-boss Best %, All-Stars/Avg, kill count, fastest kill, and direct replay link per character) | Live logging, SHA-256 cross-player dedupe, boss replays, pull compare, speedrun leaderboards |
| **Raid-Helper** | Discord raid signups & event management | **Native Discord slash commands & RSVP button embeds** with zero-friction setup across huge servers + **attendance export** | Auto-updating webhook embeds, Discord OAuth linking, `/api/v1/discord/interactions`, multi-team guilds, Codex-backed SR |
| **CurseForge** | Addon discovery, distribution, updater | **Massive long-tail catalog & instant patch-day author publishing** (plus creator payouts) | Fast native Rust updater, self-hosted read-through addon mirror with FTS5 + vector search, ad-free Creator Groups |
| **Method.gg** | High-end raid guides, boss strat pages, race coverage | **Structured, visually polished boss/class editorial hub** authored by top players with clear phase-by-phase assignments | Community-authored guides with review queue + `private`/`guild`/`public` scopes, Codex back-links, encounter role callouts |
| **RCLootCouncil** | In-game loot voting & council history | **Mature council ruleset customization & exportable loot-award history** (per-character received loot, CSV/JSON/Discord export, reason codes) | Standalone ultra-light `LiteForgeCompanion_LootCouncil` (`/lflc`), live `LFLC1` raid voting, automatic Desktop → Server guild sync |
| **Wowhead** | Encyclopedia, dressing room, news, comments | **Interactive 3D Model Viewer / Dressing Room & comprehensive quest/NPC/spell cross-referencing at massive scale** | Fast ad-free Codex, automated `wago.tools` DB2 sync + patch revisions, threaded comments, Wilson drop CIs, Armory + Gear Planner |

---

## Per-Competitor Deep Dive

### 1. Wago.io
- **What makes them sticky:** Players visit Wago before every tier to grab a class WeakAura pack, Plater profile, ElvUI string, or dungeon route in 1 click, with version history and class/spec tags.
- **Gap for LiteForge:** Our **Addon Packs** share installed addons, and **Guides** share markdown, but we don't host **versioned, 1-click copyable in-game strings** (macros, WeakAura/Plater/ElvUI imports, raid note MRT templates) tied to a character's class/spec.
- **Strategic fit:** Directly feeds our **Creator Groups** monetization model (free public strings + private/paid creator bundles with zero ads).

### 2. Warcraft Logs
- **What makes them sticky:** Every raider checks *their own* WCL character page for green/blue/purple/orange/pink parse badges next to each boss, total kills, and a direct jump into the pull where they got their PB.
- **Gap for LiteForge:** We already store `log_rankings` and `log_reports`, **but our Armory character page doesn't surface a character's personal boss parse matrix or link back to their PB report/replay**.
- **Strategic fit:** Turns every live Armory URL into the single link players paste in Discord/recruitment apps.

### 3. Raid-Helper
- **What makes them sticky:** Instant Discord-native signups (`Join`, `Tentative`, `Absence`, class/spec emoji buttons), recurring event templates, and CSV attendance exports for raid leads.
- **Gap for LiteForge:** We built the Interactions endpoint and auto-updating embeds, but we don't yet have **recurring event templates** or **per-character RSVP / Loot / SR history** surfaced cleanly on the character page.

### 4. CurseForge
- **What makes them sticky:** First-class author portal, instant CDN updates, and creator revenue sharing (funded by ads).
- **Gap for LiteForge:** Our read-through mirror covers public addons cleanly, but authors can't yet publish **private/paid addon or config releases** directly inside their own **Creator Group** with an automated payout-ready entitlement gate.

### 5. Method.gg
- **What makes them sticky:** High-trust, clean phase-by-phase raid strategy articles and class-authored guides with cohesive visual presentation and gear/consumable callouts.
- **Gap for LiteForge:** We have Community Guides + review queue + Guild scoping, but we lack **rich structured boss assignment sheets** (e.g., cooldown/soak/interrupt rotation templates tied to a Guild Raid Event's actual signed-up roster).

### 6. RCLootCouncil
- **What makes them sticky:** Battle-tested council workflow where officers can inspect a player's **recent received loot**, filter by raid/boss/response (`BiS`, `Major`, `Minor`, `OS`), and export history (CSV/JSON) for transparency.
- **Gap for LiteForge:** We sync `LootCouncil` awards to `guild_loot_awards`, but **neither the character's live Armory page nor an exportable ledger** surfaces "What has this character actually received, and what are their active Soft Reserves?"

### 7. Wowhead
- **What makes them sticky:** Decades of user comments, every item/quest/spell cross-linked, **3D Dressing Room / character preview**, and instant patch-day datamining.
- **Gap for LiteForge:** Our automated `wago.tools` DB2 sync + patch revisions + Codex comments close the data/speed gap cleanly; the standout Wowhead UX feature we lack is a **rich visual character preview / outfit & transmog inspection** (even 2D Blizzard `render_url` + full stat/enchant/gem diff view).

---

## Top Character-Value Priorities (Derived From Above)
1. **Armory Boss Parse Matrix & PB Replay Links** *(Warcraft Logs gap)* — Surface each live character's real best parse %, kills, fastest kill, and direct link to the PB report/replay straight from `log_rankings`.
2. **Armory "Loot & Active Reserves" Tab + Export** *(RCLootCouncil + Raid-Helper gap)* — Show every item awarded to that character (`guild_loot_awards`), active Soft Reserves on upcoming guild raids, and CSV/JSON export for council transparency.
3. **Class/Spec UI & Macro String Hub (Linked on Armory + Creator Groups)** *(Wago.io + CurseForge gap)* — Host versioned, 1-click copyable macro/UI/weak-aura/MRT strings scoped by `GameScope` + class/spec, with free public and paid/invite-only Creator Group gating.
