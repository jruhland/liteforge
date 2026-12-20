# Product & UX Decisions

Durable principles learned from user feedback. Check these before designing or shipping new work.

## Data Authenticity
- **Match the real WoW Forever client exactly.** Never ship hand-authored approximations for talent trees, Legacy grids, empty placeholders, ranks, or prerequisites when client data or a verified mirror (`wowforevertalents.com`, build `1.60.1.71427`) is available.
- **Be honest about gaps.** If Battle.net doesn't return data (e.g., Legacy perks or pre-fix talent ranks), surface a concise explanatory state instead of showing silent empty grids.
- **Opportunistic Codex ingestion.** Any cheap, authentic data source we already touch (e.g., Battle.net & Companion Armory syncs) should feed Codex automatically.

## Auth, Sync & Attribution
- **Battle.net login required for all uploads** (market scans, combat logs, Codex, WTF backups). Attribute uploads by BattleTag, never computer username.
- **Local-first spooling.** Companion writes to local disk when signed out so discoveries catch up automatically after login.
- **Auto-sync everything safely.** SHA-256 hash files/batches to prevent duplicates and run lightweight background checks instead of forcing manual upload clicks.

## UX & Noise Reduction
- **Zero useless badge clutter.** No `"Live Verified"`, `"WoW Forever"` on Forever views, `"Patch X.Y.Z"` chips, `"Verified"`, or `"Verified BattleTag"` pills. Only render badges that carry real gameplay signal (`Boss`, `Elite`, `Rare`, profession names, actual numbers/percentages).
- **Auto-update installed Companion suites.** Update `LiteForgeCompanion` automatically on desktop startup/update for every client where it is already installed. Show install buttons **only** for fresh installs.
- **WoW-authentic tabbed frames.** Avoid endless scrolling in Character/Talent/Legacy frames; support mobile first-tap-to-inspect (never spend a talent point on the first tap on touch devices).

## Performance & Maintenance
- **Low addon CPU budget.** Avoid `O(N)` full-table scans on writes, avoid per-item timer closure spam, and throttle background scans gently.
- **Pause non-essential desktop polling when hidden** (`document.hidden`).
- **Keep `BACKEND_API_VERSION` unchanged** whenever Rust IPC contracts stay backwards-compatible so changes ship instantly via Hot-UI OTA.
- **Avoid heavy reverse-engineering maintenance burdens** (e.g., full combat sims).
