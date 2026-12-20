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

## Codex & World Data
- **Passive Crowdsourced Codex Collector** (`addon/LiteForgeCompanion_Codex/Codex.lua`, perf overhaul `v0.48.1`) — Local-first SavedVariables spool, SHA-256 dedupe, auto-upload every 10 minutes under Battle.net auth. `O(1)` tracked-count trimming & throttled back-scan ticker.
- **Quest Chains, Wilson Drop CIs, Quest-Only Isolation, EV/Kill, `/way` Macros & Recipe Profit Links** (`v0.49.0`).
- **Interactive Zone Maps & Rare Finder Atlas** (`v0.53.0`).
- **Dungeon & Raid Encounter Guides, News Topic Filters & Omnibar Quick-Prefixes** (`v0.52.0`).
- **Guides Hub (1–60 class/spec guides, train-vs-skip, community routes)** (`v0.51.0`).

## Combat Logs & Raid Prep
- **3-Layer Cloud Log Deduplication & Live Logging** (`v0.46.0`) — Exact SHA-256, cross-player `pull_fingerprint` dedupe, partial-upload merging, 30s live polling into one report code.
- **Raid Prep & AH Consumable Cost Checker** (`v0.48.0`) — `Buffs & Consumables` tab in LogsView.

## Auction House Market
- **Ruleset-Scoped AH Uploads & 10m Auto-Sync** — Uses ruleset for WoW Forever, server for Retail/Classic; SHA-256 file hashing; BattleTag attribution.
- **Historic OHLC Candles & Trends** (`server/src/main.rs`).

## Desktop App, Companion & Cloud Sync
- **Automatic Background Companion Updates** (`v0.48.1`) — Auto-updates installed `LiteForgeCompanion` suites on every discovered client; manual buttons limited to fresh installs only.
- **Private Cloud WTF Backups** (`v0.44.0`) — Tied to Battle.net login, tagged with original computer info, SHA-256 deduplicated.
- **SQLite Tuning & Guide Polling Polish** (`v0.49.5`) — `busy_timeout = 5000`, `mmap_size = 256MB`, `codex_items` `equip_loc`/`updated_at` indexes, `document.hidden` guard on 4s Guide poll.
- **Hot-UI OTA Updates** (`BACKEND_API_VERSION = 32`).
