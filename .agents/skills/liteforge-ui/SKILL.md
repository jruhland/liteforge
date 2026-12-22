---
name: liteforge-ui
description: Design system, component library, accessibility, and performance rules for building LiteForge web and desktop UI. Always use when creating or editing UI components, routes, forms, tables, or modals in `src/`.
---

# LiteForge UI Design & Engineering Skill

## 1. Use the Component Library (`src/shared/components`)
Always import form controls and domain pickers from `src/shared/components` instead of writing bare, unstyled HTML inputs or duplicate dropdowns:

- **Form primitives:** `Input`, `SearchInput`, `Textarea`, `Select`, `Button` (`primary` | `secondary` | `ghost` | `danger`), `Card`, `PageMain`, `Badge`, `EmptyState`, `Skeleton`.
- **Unified Web Page Container:** `__root.tsx` wraps all route content in `<PageMain>` (`.lf-site-main`: `max-width: 1320px`, consistent `20px 24px 56px` padding matching `.lf-site-topbar-inner`). Never add conflicting narrower `max-width` or redundant top-padding hacks on child pages.
- **No Raw Database IDs in UI & Pluralized URLs:** Never display internal `#ID` / `AREA #...` / `Area ID` / `Item ID` / `Spell ID` labels anywhere in the UI — IDs belong only in URLs. Always generate pluralized Codex entity URLs (`items/{id}`, `spells/{id}`, `quests/{id}`, `npcs/{id}`, `objects/{id}`, `areas/{id}`) via `buildCodexPath()` / `codexKindToUrlSegment()`, while keeping route loaders backwards-compatible via `normalizeCodexKindParam()` redirects.
- **No-Wrap Variable-Length Badges & No Redundant Playset Labels:** Keep tag/badge pills (`white-space: nowrap; flex-shrink: 0`) inside flexible metadata rows (never narrow fixed-width columns where they wrap), and omit redundant playset/edition labels inside cards that are already filtered by the top edition selector.
- **Rich domain pickers (NEVER plain `<select>` or free-text inputs for these):**
  - Characters / players → `CharacterPicker` + `CharacterAvatar` (portrait icon, class color, realm, level, spec, ilvl).
  - Items / Soft Reserves / Wishlist → `ItemPicker` (Codex icon, quality color, ilvl/subtype metadata).
  - Raids, bosses, classes, specs, roles → `RichSelect` (title, subtitle, role/count badge, accent color, optional leading icon).
  - WoW entity links & tooltips → `WowIcon`, `WowItemTrigger`, `WowSpellTrigger`.
  - Guild recruitment → `ClassSpecNeedsPicker`, `WeeklyRaidCalendarPicker` (supports per-day times & durations).

## 2. Dark Theme Tokens & Zero White Inputs
- `:root` sets `color-scheme: dark` in `src/styles.css`.
- Always apply `.lf-input` / `.lf-select` / `.lf-textarea` (or import the matching primitive from `src/shared/components`).
- Use design tokens: `--lf-surface-input`, `--lf-surface-card`, `--lf-border-subtle`, `--lf-border-focus`, `--lf-gold`, `--lf-gold-bright`, `--lf-ink`, `--lf-ink-muted`.
- **Zero-specificity form baselines & chromeless embedded inputs:** Global element/attribute form rules in `src/styles.css` (e.g., `input[type="text"]`, `input[type="search"]`, `input:focus`) MUST be wrapped in `:where(...)` so they have `(0, 0, 0)` specificity and never override `.lf-input` or composite search wrappers. Whenever an outer wrapper owns the border/background/`:focus-within` ring (`.lf-omnibar-form`, `.lf-news-mini-search`, `.search-box`, `.lfg-search-box`, `.wcl-url-input-wrap`, `[cmdk-input]`), explicitly reset `border: none; border-radius: 0; background: transparent; padding: 0; box-shadow: none; outline: none;` (including on `:focus`) on the inner `<input>` so nested boxes never appear around placeholder text.

## 3. Navigation, Links & Accessibility (a11y)
- Every clickable navigation target (Codex browse rows, guild cards, roster members, raid logs, quest requirements, command palette items) MUST use a real `<a href={...}>` or TanStack `<Link>` so:
  - Right-click → Open in New Tab works natively.
  - Middle-click / `Cmd+Click` / `Ctrl+Click` opens a new tab natively.
  - Keyboard `Tab` + `Enter` works natively.
- To preserve instant SPA navigation without breaking browser behavior, guard `onClick` with:
  ```tsx
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
  e.preventDefault();
  navigate(...);
  ```
- Every icon-only button and form control needs an explicit `aria-label`.

## 4. Performance & Non-Blocking Routes
- Avoid blocking TanStack Router `loader:` awaits on slow API endpoints — prefer React Query (`useQuery`) with `staleTime` caching and inline `<Skeleton />` / loading states so route transitions feel instantaneous.
- Never fetch unbounded multi-megabyte JSON dumps on initial mount (always pass `limit=` and debounced `q=` for Market / Codex lists).
- **Single global search bar & Command Palette on Web:** Clicking the top-bar search bar (`.lf-omnibar-trigger` on desktop, `.lf-mobile-icon-btn` on mobile), pressing `Cmd+K` / `Ctrl+K`, or pressing `/` all open the single unified `CommandPalette` (`src/web/CommandPalette.tsx`, powered by `cmdk`, supporting `item:`, `quest:`, `spell:`, `npc:`, `object:`, `guide:` prefixes + live Codex search + page jump + flavor switcher). Never build a second inline autocomplete dropdown or a separate top-bar `⌘K` button, and keep `My Guilds` inside the signed-in player dropdown rather than as a standalone top-bar button. Pass `useGlobalSearchBar` + `onFocusGlobalSearch` from `useWebShell()` on Web Codex pages (keeping the inline search box only for Tauri desktop).
- **URL, Redirect, & HTML Security (`src/shared/safeUrl.ts`):**
  - Always sanitize URL search params in TanStack Router `validateSearch` with `sanitizeSearchText(raw, maxLen)` to strip control/bidi characters and cap length.
  - Validate every dynamic external `href` with `safeExternalHref()` / `safeLinkHref()` (never bare `href.startsWith("/")`, which allows `//evil.com`).
  - Wrap any `dangerouslySetInnerHTML` with `sanitizeClientHtml()` (backed by server-side `security::sanitize_untrusted_html()` allowlist sanitization), and serialize JSON-LD via `safeJsonLd()`.
- **Direct Web Battle.net Sign-In:** Always use `useWebShell().bnetSignInUrl` / `useWebShell().requestSignIn` (or `sharedClient.getWebBnetSignInUrl(returnTo)` in shared components), which point directly to `/api/v1/auth/bnet/authorize?return_to=...` as a same-origin relative link (SSR-safe, no `127.0.0.1` hydration mismatch). Never link Web buttons to `/auth/login` — that interstitial page is Desktop-only (`app_callback`).
- **Live-Save Settings & Preferences:** App settings and user preferences (toggles, selects, text inputs) must persist automatically on change — instant save for discrete controls, short debounce + immediate flush on blur/navigation/unload for text inputs — through a serialized write queue with a subtle `Saving…` / `Saved` indicator. Never require clicking a manual "Save Changes" button for settings.

## 5. Verification Before Release
Run all three builds before committing:
```bash
pnpm build:web && pnpm build && pnpm build:ota
```
