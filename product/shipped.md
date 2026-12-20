# Shipped Features

Concise inventory of implemented LiteForge capabilities (check here before proposing "new" features).

## Armory & Talent / Legacy Planners
- **Character Armory & Public Links** (`v0.43.x`–`v0.49.3`) — Synced via Battle.net and LiteForge Companion; public shareable URLs.
- **Standalone Gear & Talent Planner** (`v0.45.0`+) — Tabbed WoW-style frames (no vertical scrolling), click-order leveling sequence (`pointOrder`, `legacyOrder`), mobile first-tap-to-inspect tooltips.
- **WoW Forever 16-pt Legacy Trees** (`v0.45.0`, exact client fix `v0.49.1`, always visible `v0.49.3`) — Verified against client build `1.60.1.71427` (`4×4` horizontal grid, left→right tiers, 6 reserved `?` Unknown placeholders, exact values).
- **Client-Verified Class Talent Trees & Build Compare** (`v0.54.0`) — All 9 Classic classes / 27 trees / 467 nodes extracted from build `1.60.1.71427`, legal 51-pt presets, and `⇄ Compare Build…` diff overlay.
- **Individual Battle.net Talent Rank Import** (`v0.49.2`) — Parses `sp["talents"]` from Battle.net `/specializations` and resolves `"name:..."` keys onto the talent grid.
- **Upgrade Checklist (BiS Diff) & Stat-Weight Profiles** (`v0.48.0`) — Editable Pawn-style weights, upgrade scoring in slot picker, Codex drop sources.
- **Armory → Codex Ingestion** (`v0.49.4`) — Both Battle.net and Companion syncs feed equipped items into Codex.
- **Armory Reputations, PvP Standing & Public Crafter Directory** (`v0.56.0`) — Separate disableable `LiteForgeCompanion_Armory` child addon captures factions, PvP rank/HKs/honor, and known profession recipes (`TRADE_SKILL_SHOW` / `CRAFT_SHOW`), indexed in `crafter_recipes` and searchable via `GET /api/v1/armory/crafters` inside Armory.
- **Codex Factions** (`v0.58.0`) — `codex_factions` table automatically populated from synced character reputations, exposed via `GET /api/v1/db/factions`, and browsable under the `Factions` tab in CodexView.
- **Metadata-Driven Codex ↔ Guides Linking** (`v0.59.0`–`v0.60.0`) — `src/shared/guideLinks.ts` derives guide links directly from `CLASS_GUIDES` & `INSTANCE_GUIDES` plus automatic back-link extraction from guide text (`/codex/<kind>/<id>` & `codex:<kind>:<id>`).
- **Community-Authored Guides with Review Queue & Scopes** (`v0.63.0`) — `server/src/guides.rs` + `src/shared/CommunityGuidesPanel.tsx`: Battle.net-authenticated markdown guide creation/editing with `private` (instant, author-only), `guild` (instant, guild-member-scoped), and `public` (review-gated via `LITEFORGE_ADMIN_BATTLETAGS` queue) visibility. Auto-indexes Codex back-links into `community_guide_backlinks` surfaced on every Codex detail page via `GET /api/v1/db/guides-for`.

## Codex & World Data
- **Passive Crowdsourced Codex Collector** (`addon/LiteForgeCompanion_Codex/Codex.lua`, perf overhaul `v0.48.1`) — Local-first SavedVariables spool, SHA-256 dedupe, auto-upload every 10 minutes under Battle.net auth. `O(1)` tracked-count trimming & throttled back-scan ticker.
- **Quest Chains, Wilson Drop CIs, Quest-Only Isolation, EV/Kill, `/way` Macros & Recipe Profit Links** (`v0.49.0`).
- **Interactive Zone Maps & Rare Finder Atlas** (`v0.53.0`) — `/{flavor}/maps` with level-band filters, `ZoneMinimap`, Rare/Boss/Drop/NPC/Quest/Object tabs, and shareable `?zone=` URLs.
- **Dungeon & Raid Encounter Guides, News Topic Filters & Omnibar Quick-Prefixes** (`v0.52.0`) — Tank/Healer/DPS boss callouts (no Molten Core), Blue Post topic/class pills + weekly digest count, and `item:`, `quest:`, `spell:`, `npc:`, `object:`, `guide:` Omnibar prefixes.
- **Guides Hub (1–60 class/spec guides, train-vs-skip, community routes)** (`v0.51.0`) — `/{flavor}/guides` covering all 9 classes (incl. Warrior Arms/Prot & Paladin Ret/Prot), gold-saving train/skip lists, 40-quest cap & Hyjal 57+ milestones, and live community leveling packs.
- **Companion Quest-Only & Recipe Harvesting, Spell Rank Progression & Item Compare Drawer** (`v0.50.0`) — `Codex.lua` tracks `qKills`/`qDrops`/`qOpens` and `TRADE_SKILL_SHOW` recipes forwarded through `src-tauri/src/codex.rs` → `server/src/codex_db.rs`; Spell pages show sibling rank progression & recipe cross-links; Item pages support pinning up to 3 items in a side-by-side compare drawer.
- **Generic OpenGraph PNG WoW Tooltip Cards** (`v0.55.0`) — Zero-dependency pure-Rust 1200×630 PNG card renderer (`server/src/og_card.rs`) serving real tooltip cards at `GET /api/v1/og/codex/{flavor}/{kind}/{id}.png` and generic cards at `GET /api/v1/og/card.png`, driven by a single abstracted `buildOgMeta()` helper (`src/web/og.ts`) for Discord/Slack/iMessage/X embeds.
- **Deep Market ↔ Codex Integration, Icons & Hover Tooltips** (`v0.41.0`–`v0.41.1`) — Beveled WoW item icons, cursor-tracking in-game hover tooltips, and interactive zone minimaps across Market and Codex.
- **Threaded Codex Comments & Privacy-Safe Attribution** — Replies, voting, tombstones, and entity cross-links with BattleTag discriminators stripped from all public UI.

## News, Navigation & Platform
- **Consumer Web Redesign & News Blue Post Tracker** (`v0.42.x`–`v0.47.0`) — News-first landing page with Featured Lead Hero, 2-Card Spotlight, AH Movers Pulse Strip, flavor-themed atmospheres, exact-only `News` active nav, clean wordmark-free topbar, and subroute flavors (`/forever`, `/classic`, `/retail`, etc.) via TanStack Start.
- **Unified Battle.net OAuth, Profile Scope & Forever Sync** (`v0.43.1`–`v0.44.1`) — Shared desktop ↔ web session login with `openid wow.profile`, slim dismissible top-bar scope-upgrade banner, and realmless `{name}-{surname}` Forever character sync.
- **Community Addon & Leveling Packs** — Public / Private / Guild visibility sharing, search, download, and desktop sync.
- **Modular Companion Child Addons** — Core suite with independently disableable `LiteForgeCompanion_Cooldowns`, `LiteForgeCompanion_Guide`, `LiteForgeCompanion_Codex`, and `LiteForgeCompanion_Armory`.

## Combat Logs & Raid Prep
- **3-Layer Cloud Log Deduplication & Live Logging** (`v0.46.0`) — Exact SHA-256, cross-player `pull_fingerprint` dedupe, partial-upload merging, 30s live polling into one report code.
- **Visual Death & Cooldown Timeline Scrubber** (`src/shared/LogsView.tsx`) — Interactive range scrubber over pull DPS/HPS with nearby-death badges and clickable red death pins jumping straight to the 12s event recap.
- **Boss Room Replay & Dungeon Run-Line Minimap** (`crates/combat-log/src/lib.rs`, `src/shared/FightReplayViewer.tsx`) — Extracts WoW Advanced Combat Logging world coordinates `(posX, posY, uiMapID, hp%)` into compact 2s replay frames and renders both a minimal WarcraftLogs-style boss room arena (role rings, HP hover, movement trails) and a full-dungeon run-line path overlaid on zone/dungeon minimaps with Play/Pause/1×–4× scrubber controls.
- **Pull-by-Pull Comparison Tool** (`src/shared/LogCompareAndSpeedruns.tsx`, `src/shared/LogsView.tsx`) — Compare any two pulls side-by-side inside a combat log report (`Compare Pulls` tab) with Raid DPS/HPS/Duration/Deaths deltas and per-player DPS diff table.
- **Dungeon Speedrun & Fastest-Kill Leaderboards** (`server/src/logs_server.rs`, `src/shared/LogCompareAndSpeedruns.tsx`) — `GET /api/v1/logs/speedruns` ranks fastest full clears and fastest boss kills per flavor, linking straight into each report and its Replay.
- **Generic Raid & Dual-Spec Planner** (`src/shared/WebRaidPlannerView.tsx`, `src/shared/WebGuidesView.tsx`) — New `Raid & Dual-Spec Planner` tab in `/{flavor}/guides` to build rosters by class, primary spec & dual spec, toggle live swaps, check buff/utility/dispel coverage, and overlay official boss encounter guides.
- **Guild Home Hub & Boss Kill Progression Rankings** (`/{flavor}/guilds`, `/{flavor}/guild/:slug`, `server/src/packs_auth.rs`) — Public kill leaderboard ranked by unique boss kills, total kills, and best clear time; guild home with boss progression matrix, recent guild combat logs, and shared packs.
- **Guild Recruitment Board, Loot Wishlists & Raid Recap Discord Webhooks** (`v0.65.0`) — `server/src/guild_ops.rs` + `src/shared/GuildOpsPanel.tsx`: open guild recruitment posts with 1-click Battle.net applications and accept/decline controls; per-boss "Who Needs What?" loot wishlists and loot award history; pure-Rust 1200×630 Raid Recap PNG cards (`GET /api/v1/og/raid-recap/{code}.png`) and HTTPS-validated Discord webhook integration with test sends.
- **Guild Raid Event Signups, Discord Account Linking, Multi-Team Guilds & Loot Rules** (`v0.66.0`) — `server/src/guild_raids.rs` + `src/shared/GuildRaidEventsPanel.tsx`: Discord OAuth2 account linking (`user_discord_links`, alongside Battle.net), multiple raid teams per guild (`guild_teams`), loot rules (`MS > OS`, `SR`, `+1`, `Loot Council`, `Not Set`), PUG fill support, attendance % rollups, and **auto-updating Discord webhook embeds** edited in-place (`PATCH`) on every signup change.
- **Codex-Backed Soft Reserves & Standalone `LiteForgeCompanion_LootCouncil` Addon** (`v0.67.0`) — Soft Reserve picker now searches live Codex items and persists `sr_item_id` linking straight to `/forever/codex/item/{id}`. Standalone disableable `LiteForgeCompanion_LootCouncil` addon (`/lflc`) provides an ultra-light dark-gold in-game Loot Council with live `LFLC1` raid voting (`BiS`/`Major`/`Minor`/`OS`/`Pass`), priority sorting, 1-click awards, and `LiteForgeCompanionDB.lootCouncil.awards` persistence.
- **Desktop Loot Council Auto-Sync & Installable Discord App Interactions** (`v0.68.0`) — Background 10-minute uploader in `src-tauri/src/companion.rs` forwards unsent `LiteForgeCompanionDB.lootCouncil.awards` (SHA-256 local dedup) to `POST /api/v1/guilds/{id}/loot-awards` (server-side idempotent dedup + response tag formatting). New `server/src/discord_app.rs` adds `POST /api/v1/discord/interactions` (Ed25519 signature verification via `ed25519-dalek`, `PING`, `/raid-list`, `/raid-signup`, and `lf_signup:*` buttons) and `GET /api/v1/discord/app-info`.
- **Raid Prep & AH Consumable Cost Checker** (`v0.48.0`) — `Buffs & Consumables` tab in LogsView.

## Auction House Market
- **Ruleset-Scoped AH Uploads & 10m Auto-Sync** — Uses ruleset for WoW Forever, server for Retail/Classic; SHA-256 file hashing; BattleTag attribution.
- **Historic OHLC Candles & Trends** (`server/src/main.rs`).

## Desktop App, Companion & Cloud Sync
- **Automatic Background Companion Updates** (`v0.48.1`) — Auto-updates installed `LiteForgeCompanion` suites on every discovered client; manual buttons limited to fresh installs only.
- **Private Cloud WTF Backups** (`v0.44.0`) — Tied to Battle.net login, tagged with original computer info, SHA-256 deduplicated.
- **SQLite Tuning & Guide Polling Polish** (`v0.49.5`) — `busy_timeout = 5000`, `mmap_size = 256MB`, `codex_items` `equip_loc`/`updated_at` indexes, `document.hidden` guard on 4s Guide poll.
- **Hot-UI OTA Updates** (`BACKEND_API_VERSION = 32`).
- **Self-Hosted Addon Mirror, Blob Storage & Hybrid FTS5 + Vector Search** (`server/src/addon_mirror.rs`) — SQLite FTS5 BM25 + 128-dim char-trigram/token cosine vector hybrid search with category/flavor filtering, SHA-256 deduplicated gzip blob storage (`{data_dir}/addon_blobs/xx/sha.bin.gz`), auth-gated ingest (`/api/v1/addon-mirror/*`), and drop-in CurseForge-compatible API routes (`/api/v1/cf/mods/search`, `/api/v1/cf/mods/{id}`, `/api/v1/cf/mods`, `/api/v1/cf/fingerprints/{game_id}`, `/api/v1/cf/mods/{id}/files/{file_id}/download`).
