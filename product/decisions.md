# Product & UX Decisions

Durable principles learned from user feedback. Check these before designing or shipping new work.

## Data Authenticity
- **Match the real WoW Forever client exactly.** Never ship hand-authored approximations for talent trees, Legacy grids, empty placeholders, ranks, or prerequisites when client data or a verified mirror (`wowforevertalents.com`, build `1.60.1.71427`) is available.
- **Guide quest steps must use real Codex quest levels, never only section headers.** `forever_guide.json` historically lacked structured `targetLevel` / `minLevel`, causing higher-level quests (e.g., `Wet Job` #79974, Lv 32 / min 30) to inherit surrounding Lv 24 section levels. Always set explicit `targetLevel` on quest steps that exceed their section level and match the real categories (`accept`, `turn-in`, `objectives`) when level-gating.
- **Guide travel & grind optimization.** Prefer grinding out the remainder of a level in the current zone over long low-value travel, account for class teleport shortcuts (Druid `Teleport: Moonglade`, Mage `Teleport`, Shaman `Astral Recall`), and surface Hearthstone bind location near trainers/active hubs.
- **Identify every quest strictly by numeric `questId`.** Guide completion must overlay real WoW completion state (`IsQuestFlaggedCompleted(id)`, `GetQuestsCompleted()`, live quest log) directly onto `questId` — never guess completion from titles, nearby steps, or heuristic frontier sweeps.
- **Be honest about gaps.** If Battle.net doesn't return data (e.g., Legacy perks or pre-fix talent ranks), surface a concise explanatory state instead of showing silent empty grids.
- **Opportunistic Codex ingestion.** Any cheap, authentic data source we already touch (e.g., Battle.net & Companion Armory syncs) should feed Codex automatically.
- **Modular passive data mining via separate child addons.** New collectors (like `LiteForgeCompanion_Armory` for Reputations, PvP, and known profession recipes) belong in their own disableable child addon rather than bloating existing modules.

## Auth, Sync & Attribution
- **Battle.net login required for all uploads** (market scans, combat logs, Codex, WTF backups). Attribute uploads by BattleTag, never computer username.
- **Local-first spooling.** Companion writes to local disk when signed out so discoveries catch up automatically after login.
- **Auto-sync everything safely.** SHA-256 hash files/batches to prevent duplicates and run lightweight background checks instead of forcing manual upload clicks.

## UX & Noise Reduction
- **Zero useless badge clutter.** No `"Live Verified"`, `"WoW Forever"` on Forever views, `"Patch X.Y.Z"` chips, `"Verified"`, or `"Verified BattleTag"` pills. Only render badges that carry real gameplay signal (`Boss`, `Elite`, `Rare`, profession names, actual numbers/percentages).
- **Auto-update installed Companion suites.** Update `LiteForgeCompanion` automatically on desktop startup/update for every client where it is already installed. Show install buttons **only** for fresh installs.
- **WoW-authentic tabbed frames.** Avoid endless scrolling in Character/Talent/Legacy frames; support mobile first-tap-to-inspect (never spend a talent point on the first tap on touch devices).

## Performance & Maintenance
- **Low addon CPU budget (near-0 idle overhead, no busy loops).** Avoid permanent `OnUpdate` polling loops or continuous tickers unless strictly unavoidable — prefer pure WoW events (`PLAYER_ENTERING_WORLD`, `ZONE_CHANGED*`, `QUEST_*`, `PLAYER_LEVEL_UP`, etc.) and self-clearing one-shot handlers (`SetScript("OnUpdate", nil)`). Also avoid `O(N)` full-table scans on writes and per-item timer closure spam.
- **Pause non-essential desktop polling when hidden** (`document.hidden`).
- **Keep `BACKEND_API_VERSION` unchanged** whenever Rust IPC contracts stay backwards-compatible so changes ship instantly via Hot-UI OTA.
- **Avoid heavy reverse-engineering maintenance burdens** (e.g., full combat sims).
- **Abstract OpenGraph & rich embeds once.** Use the single `buildOgMeta()` helper (`src/web/og.ts`) backed by `server/src/og_card.rs` (`/api/v1/og/card.png` and `/api/v1/og/codex/...png`) so every current and future page gets rich Discord/Slack PNG previews automatically with zero per-page boilerplate.

## Scope & Feature Guardrails
- **Never expose user BattleTags on public UI.** Strip `#12345` discriminators everywhere in public Codex comments, packs, and uploads.
- **No web-only Auction House tools/alerts.** Keep AH utility inside the addon/desktop; use Guides for economy advice.
- **No contributor bounty boards.** Natural Companion usage plus client data mining handles Codex coverage.
- **Strict WoW Forever content fidelity.** No Molten Core in Forever guides/encounters; respect the 40-quest cap; route players to Mount Hyjal as early as level 57.
- **Avoid features better handled in-game.** Skip personal alt lockout/cooldown trackers and quest/attunement checklists in favor of collaborative web/log/planning tools (pull comparisons, speedrun leaderboards, raid/dual-spec planning).
- **Backend-driven game data & configuration (no frontend hardcoding).** Game mechanics that change across patches (classes, specs, buffs/utilities, boss encounter overlays, recommended tank/healer formulas, guide configs) must live in persistent server storage (`game_config` SQLite table via `GET /api/v1/config/*`). The frontend renders purely off backend configs and formulas so balance/patch updates never require frontend rewrites.
- **Version observed Codex items with patch tags.** Store immutable revisions in `codex_item_revisions` whenever an observed item's stats, quality, vendor price, name, or tooltip lines change so patch history is preserved automatically.
- **Never accept client-uploaded addon binaries.** Addon mirroring must happen exclusively via server-side read-through proxy from trusted upstreams (CurseForge/GitHub/WoWI), deduplicated by `content_hash` and blob SHA-256 — never trust user-uploaded `.zip` files.
- **Guilds are auto-synced Groups keyed by `GameScope`.** Never require players to manually create an in-game guild — Battle.net and Companion Armory syncs automatically upsert and auto-join `kind = 'guild'` groups using canonical `GameScope` (`ruleset` on Forever, `realm` elsewhere). Manual groups are `custom` or `creator` groups (not called "guilds"), and creator groups underpin LiteForge's ad-free monetization model by supporting private/paid addon and pack distribution via `community_packs.guild_id` + `visibility`.

## Data-First Inference Principle (Zero Hardcoded Content Lists)
- LiteForge is a **data-first index**: raids, instances, and boss lists must be **inferred directly from indexed data** (`log_reports`, `log_fights`, and `codex_npcs` scoped by `flavor`), never controlled via hardcoded allowlists or denylists.
- **Data-first inference:** Never hardcode raid allowlists/denylists inside backend defaults; infer raids, instances, and boss lists directly from indexed data (`log_reports`, `log_fights`, and `codex_npcs` scoped by `flavor`).
- **WAL Read Pool & Bounded TTL Caching:** Always route read-heavy HTTP handlers through `state.db_readers` / `state.codex_readers` inside `spawn_blocking`, throttle background bulk syncs with inter-chunk sleeps (not `yield_now()`), and keep in-memory caches strictly bounded (`ttl_cache.rs`) for `512 MB` single-vCPU Fly headroom.
- **Single-draft release preparation:** `.github/workflows/release.yml` must create the draft release once in `prepare-release` before parallel platform matrix jobs run so GitHub never creates duplicate draft releases for the same tag.
- **Unified Codex Knowledge Graph (`codex_entries` + `codex_edges`):** Just as all Codex entities live in `codex_entries` (`V001`), all relationships between entities (`drops`, `contains`, `sells`, `rewards`, `requires`, `starts`, `creates`, `reagent`, `disenchants_into`, `currency_for`, `teaches`, etc.) MUST be modeled as directed edges in `codex_edges` (`V006`) with forward + reverse indexes. Never create new one-off typed join tables or giant embedded JSON arrays for entity relationships.
- **In-Game Verified First (No Unverified Datamine Pollution):** Unlike Wowhead, LiteForge treats Wago DB2 sync as a silent enrichment/reference layer (`crowdsourced: false`) and filters out Blizzard dev/QA/placeholder/monster DB2 rows (`[PH]`, `[DNT]`, `zzOLD`, `Monster - `, `DEPRECATED`, etc.). Default Codex search, pickers, and upgrade queries only surface items & spells confirmed in-game (`crowdsourced: true` via Companion Codex, Armory gear, Auction House scans, Loot Council awards, or observed graph edges). Direct `#ID` lookups and an explicit opt-in `?unverified=1` toggle still resolve datamined-only entries with an honest inline notice.
- **Defense-in-Depth Security Baseline:** Never use regex/blocklist HTML sanitization — all untrusted HTML (addon descriptions, forum blue posts) must pass through the strict allowlist sanitizer (`security::sanitize_untrusted_html` on server + `sanitizeClientHtml` on client). All OAuth `state` tokens must use OS CSPRNG (`random_hex`), all `return_to` redirects must pass `validate_relative_return_to` (blocking `//`, `\`, control chars, and `<>"'`), all embedded script JSON must escape `<`/`>`/`&`, cookie mutations require a verified same-origin header, and public SSR caches must emit `Vary: Cookie, Accept-Encoding`.
