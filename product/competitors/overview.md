# LiteForge Competitive Landscape Overview

Living snapshot comparing LiteForge against the 7 major tools WoW players stitch together today — tracking where LiteForge already wins, what gaps have been closed, and what high-value differentiators remain.

> **LiteForge's core edge across all 7:** Zero ads, one Battle.net + Discord login, canonical `GameScope` (`flavor` + `ruleset` / `realm`), auto-synced Guild Groups, passive `SavedVariables` ingestion, Postgres-backed Codex/Logs/Armory, and native WoW Forever fidelity.

For deeper teardowns, see [raiderio.md](./raiderio.md) and [wowhead.md](./wowhead.md).

---

## Summary Matrix

| Competitor | Core Role | Remaining Standout Gap | Where LiteForge Already Competes / Wins |
|---|---|---|---|
| **Wago.io** | UI strings, WeakAuras, Plater, ElvUI, MDT routes | **Large public library & automatic versioned string updates/diffs** | Class/spec-matched **UI & Macros** string hub (`v0.75.0`), Community Addon Packs, shareable leveling routes (`LFG1`), and ad-free Creator Groups (`v0.82.0`) |
| **Warcraft Logs** | Combat log analysis, parses, rankings | **Deep historical percentile analytics & cross-tier spec meta** | Live logging, 3-layer SHA-256 + pull-fingerprint dedupe, Boss Parses matrix & PB replay links on Armory (`v0.75.0`), boss replays, pull compare, speedrun leaderboards |
| **Raid-Helper** | Discord raid signups & event management | **Recurring event templates & automated attendance CSV export** | Native Discord slash commands & RSVP buttons with Armory alt autocomplete (`v0.87.0`–`v0.88.0`), auto-updating webhook embeds, multi-team guilds, Codex-backed SR, Public PUG Raid Finder (`v0.82.0`) |
| **CurseForge** | Addon discovery, distribution, updater | **Long-tail catalog breadth & automated creator payout/entitlement publishing** | Native ~6 MB Rust updater, self-hosted read-through addon mirror with hybrid vector search, shareable addon pages + stack builder (`v0.89.0`), ad-free Creator Groups |
| **Method.gg** | High-end raid guides, boss strat pages, race coverage | **Top-player editorial curation & visual phase diagrams** | Community-authored guides with review queue + `private`/`guild`/`public` scopes, Codex back-links, BiS & 1–60 leveling guides (`v0.107.0`), Boss Assignment Sheets with MRT Note export (`v0.82.0`), Race to World First sidebar (`v0.106.4`) |
| **RCLootCouncil** | In-game loot voting & council history | **Advanced multi-guild council ruleset presets & audit workflows** | Ultra-light standalone `LiteForgeCompanion_LootCouncil` (`/lflc`), live `LFLC1` voting, automatic Desktop → Server guild sync, Armory **Loot & Reserves** tab with CSV/JSON export (`v0.75.0`) |
| **Wowhead** | Encyclopedia, dressing room, news, comments | **Interactive 3D Model Viewer / Dressing Room & comprehensive quest/NPC/spell coverage at scale** | Fast ad-free Codex on Postgres, automated `wago.tools` DB2 sync + patch revisions, threaded comments, Wilson drop CIs, Armory + Gear/Talent Planner, US/EU Blue Tracker + RSS & in-place Discord sync (`v0.106.0`) |

---

## Per-Competitor Notes

### 1. Wago.io
- **Closed since initial audit:** Shipped the class/spec **UI & Macros** string hub (`v0.75.0`) and **Creator Groups** gated `ui_strings` publishing (`v0.82.0`).
- **Remaining gap:** Richer version history/diffs, dependency metadata, and easy discovery across community UI/macro strings.

### 2. Warcraft Logs
- **Closed since initial audit:** Shipped **Armory Boss Parses** (`v0.75.0`) surfacing per-boss PB %, kills, fastest kill, and direct PB report/replay links right on live Armory character pages, plus explicit Raid Event ↔ Combat Log linking (`v0.89.0`).
- **Remaining gap:** Multi-tier historical parse trends and deeper raid-wide death/consumable/buff comparisons.

### 3. Raid-Helper
- **Closed since initial audit:** Shipped Ed25519 Discord Interactions, `/raids signup` with Armory character autocomplete (`v0.87.0`–`v0.88.0`), Public PUG Raid Finder (`v0.82.0`), and per-character **Loot & Reserves** history (`v0.75.0`).
- **Remaining gap:** Recurring raid event templates and one-click attendance CSV exports for raid leads.

### 4. CurseForge
- **Closed since initial audit:** Shipped self-hosted addon mirror, hybrid vector search, shareable `/{flavor}/addons/$id` pages, and 1-click Addon Stack Builder (`v0.89.0`).
- **Remaining gap:** Self-serve author portal for publishing private/paid addon or config releases inside a Creator Group with automated payout/entitlement gating.

### 5. Method.gg
- **Closed since initial audit:** Shipped structured **Boss Assignment Sheets** tied to confirmed raid signups with 1-click MRT Note export (`v0.82.0`), Race to World First rankings on the home hub (`v0.106.4`), and BiS & 1–60 leveling build guides (`v0.107.0`).
- **Remaining gap:** Visual encounter phase diagrams and top-player editorial depth.

### 6. RCLootCouncil
- **Closed since initial audit:** Shipped Armory **Loot & Reserves** tab showing every awarded item (`guild_loot_awards`), active Soft Reserves, and CSV/JSON export (`v0.75.0`) alongside automatic Desktop Loot Council sync.
- **Remaining gap:** Customizable council ruleset templates and richer officer audit filters.

### 7. Wowhead
- **Closed since initial audit:** Shipped automated `wago.tools` DB2 sync, unified Postgres Codex indexing, pluralized canonical URLs, multi-region Blue Tracker with RSS + Discord webhook sync, and direct Guide ↔ Codex area/loot cross-links.
- **Remaining gap:** Visual character/outfit preview (2D Blizzard `render_url` or 3D Dressing Room) and deeper datamined quest/NPC/spell cross-referencing. See [wowhead.md](./wowhead.md) for the detailed item/home audit.
