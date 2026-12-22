# Wowhead Competitive Audit — Main Page & Item Entry Page

**Date:** 2026-12-21  
**Scope:** Compare LiteForge's home page ([WebNewsHomeView.tsx](../../src/shared/WebNewsHomeView.tsx)) and Codex item entry page ([CodexView.tsx](../../src/shared/CodexView.tsx)) against Wowhead's Classic/Forever database and front-page patterns.

*(Note: As of December 2026, official Wowhead does not host a dedicated `wowhead.com/forever` subdomain — Forever databases live across community sites while Wowhead remains the gold-standard UX benchmark for Classic/Forever news + item pages.)*

---

## 1. Main Page Audit (`WebNewsHomeView.tsx` vs Wowhead Front Page)

### What's Whack Right Now
1. **Feels like a raw forum RSS feed, not a WoW command center:** The entire primary column is a single list of Blizzard blue posts (`All` / `Dev Updates` / `Patch Notes` / `Hotfixes` / `PTR` / `Forum Posts`). When news is slow or a post has a bland excerpt, the page feels empty and lifeless.
2. **Duplicate AH Movers:** `AH Movers` appears *twice* — once as a horizontal pulse strip above the fold AND again as `Top Market Movers` in the right rail.
3. **Weak visual hierarchy:** The hero card is text-only (no key art, icon strip, or featured card media). Two text-heavy spotlight cards sit below it, then a flat list.
4. **Redundant filter rows:** Both `BADGE_FILTERS` (`Dev Updates`, `Hotfixes`, …) *and* `TOPIC_FILTERS` (`All Topics`, `Hotfixes`, …) sit stacked right on top of each other — `Hotfixes` literally appears in both rows.
5. **No "Today in [Edition]" / Live Status utility:** Wowhead's front page earns daily return visits because players immediately see *what's relevant today* (active events, quick tools, guides hub, class icons) above the fold before scrolling into news.
6. **Weak discovery for LiteForge's actual differentiators:** Raid Finder, Guilds, Addons, and Guides aren't surfaced prominently in the home hero or quick-launch rail.

### High-Impact Improvements to Adopt
1. **Compact Quick-Launch Utility Bar above the fold:** One crisp horizontal row linking to core tools with icons: `Codex` · `Guides` · `Armory` · `Logs` · `Raids` · `Addons` · `Market` (no duplicate right-rail grid needed).
2. **Collapse the two overlapping filter bars into one** clean tab strip (keep `All`, `Hotfixes`, `Patch Notes`, `Dev Updates`, `Classes`, `Raids`, `Items`, `PvP` — remove duplicate `Hotfixes`).
3. **Deduplicate Market Movers:** Remove the right-rail `Top Market Movers` module (or the pulse strip) — don't render the exact same 6 items twice on one page. Note: keep AH content lightweight (per `ideas.md`, no web AH profit/alert dashboards).
4. **Add a scannable Featured Guides / Class Strip:** Class icons or top raid/dungeon guides directly linked to `/{flavor}/guides`, giving players an instant reason to return even when Blizzard hasn't posted a blue post that day.
5. **Tighten the Right Rail to 3 high-signal modules:**
   - **Trending in Codex** (items/spells/quests with hover tooltips)
   - **Recent Raid Logs** (real boss kills happening right now)
   - **Popular Packs** (community leveling routes & addon stacks)

---

## 2. Item Entry Page Audit (`CodexView.tsx` vs Wowhead Item Page)

### Real Bugs / Duplication Found Today
1. **Every source section is rendered TWICE:**
   - `<CodexItemSourcesCard>` renders a tabbed *"How to Acquire & Use"* card (Quest Reward, Dropped By, Sold By, Contained In, Crafted By, Reagent For).
   - Immediately underneath it, `CodexView.tsx` **re-renders all 4 of those exact same tables** in full (`Dropped By`, `Contained In Chests & Nodes`, `Sold By Vendors`, `Crafting & Reagents`) AND `Reward From` appears a *third* time in the right sidebar!
2. **Missing real `Quick Facts` sidebar box:** Wowhead's signature right-rail `Quick Facts` panel gives instant scannable facts in one tight box: Item Level, Req Level, Bind Type (BoP/BoE), Slot/Subclass, Vendor Sell Price, Stack Size, Item ID, Added/Updated Patch. Right now those facts are scattered inside the tooltip or missing entirely.
3. **Buttons instead of real `<a>` links on source rows:** Per `liteforge-ui`, `Dropped By` / `Sold By` / `Quest Reward` rows use `<tr onClick>` and `<button>` instead of real `<a href="/{flavor}/codex/npc/123">` — breaking middle-click, Cmd+Click, and right-click → Open in New Tab.
4. **No in-page tab jump bar / clean tabbed layout:** Wowhead separates deeper data (`Dropped By`, `Sold By`, `Contained In`, `Crafting`, `Patch History`, `Comments`) into one crisp horizontal tab bar with counts, so the page stays fast, compact, and scannable instead of a 3,000px vertical scroll.
5. **Client-side fan-out on `CodexUpgradeCard`:** Every item page fires `getMyArmoryCharacters()` + up to 6 sequential `getArmoryCharacter()` fetches even when not logged in. That should be gated on `authUser` (or fetched via a single lightweight endpoint).

### High-Impact Improvements to Adopt
1. **Single source-of-truth tabbed section:** Keep `<CodexItemSourcesCard>` (upgraded with the rich columns from the duplicate tables: Boss/Elite/Rare chips, drop confidence, coordinates, crafting cost/profit, faction badge, vendor price) and **delete the 4 duplicate tables below it + duplicate `Reward From` sidebar card**.
2. **Add a structured `Quick Facts` card in the right sidebar** (above Auction House Market):
   - Level / Required Level
   - Slot & Subclass
   - Vendor Sell Price
   - Item ID (click-to-copy) + Patch tag
   - Links: Copy in-game `/script` link, Copy Wowhead/LiteForge permalink, Add to Compare
3. **Use real `<a href>` / `<Link>` on all NPC, Quest, Object, Spell, and Item rows** with the standard Cmd/Ctrl-click guard.
4. **Gate `CodexUpgradeCard` fetches on `authUser`** so logged-out visitors never trigger 401/empty network waterfalls.
5. **Keep Comments high-visibility with an inline anchor link** from the Quick Facts / header (e.g., `Jump to Comments`).
6. **Beat Wowhead on Signal-to-Noise (In-Game Verified First):** Wowhead dumps raw DB2 tables straight into search, flooding results with cut, QA, test, monster-only, and unreleased items. LiteForge keeps Wago DB2 as an enrichment layer, strips internal placeholder junk, promotes entries observed in-game (Companion, Armory, AH scans, Loot Council, observed drops/vendors/recipes) to `crowdsourced: true`, and defaults all search/pickers to verified in-game entries with an opt-in `?unverified=1` toggle and honest detail notice.
