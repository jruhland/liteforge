# LiteForge Agent Guidelines

## Repository Structure & Conventions

LiteForge is organized as a unified **Cargo + pnpm workspace**:

```text
apps/
  addon/       WoW Companion addons (LiteForgeCompanion*)
  desktop/     Tauri desktop app (src/ frontend + src-tauri/ Rust shell)
  downloads/   Cloudflare Worker proxy for downloads.lite-forge.app (installers + APT repo)
  server/      Axum Rust API, SSR reverse proxy, migrations/, Dockerfile, fly.toml
  web/         TanStack Start web app (src/ routes/components/contexts/lib + public/)
packages/
  addon-client/  Shared Rust crate (liteforge-addon-client)
  combat-log/    Shared Rust crate (liteforge-combat-log)
  ui/            Shared TS/React package (@liteforge/ui: components/, contexts/, hooks/, lib/, styles/)
dist/          Gitignored build outputs (dist/desktop, dist/ota, dist/web, dist/addon)
product/       Product strategy, decisions, shipped log, ideas, and competitive teardowns
scripts/       Build & runtime scripts (package-ota-ui.mjs, ssr-server.mjs)
```

- **Keep the repository root clean** — only workspace manifests (`Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `tsconfig.base.json`), ignores, `AGENTS.md`, `README.md`, and `LICENSE` live at the top level.
- **TypeScript file naming & layout:** Use strictly lowercase `kebab-case` filenames (never camelCase or PascalCase) across `apps/*/src`, `packages/*/src`, and `test/`. Organize code into `components/`, `contexts/`, `hooks/`, `lib/`, `styles/`, and `routes/` under `src/`, and place unit tests under `test/`.
- **Rust tests:** Prefer colocated `*_test.rs` files linked with `#[cfg(test)] #[path = "..._test.rs"] mod tests;` (or inline `#[cfg(test)] mod tests` where appropriate), and integration tests in `tests/`.
- **Scoped dependencies:** Keep dependencies scoped to the workspace package/app that actually uses them (`@tauri-apps/*` only in `apps/desktop`, `@tanstack/react-start` and `cmdk` only in `apps/web`, shared UI in `packages/ui`).

---

## Continuous Skill Maintenance & Quality Loop

Agents working in LiteForge are **always responsible for maintaining and improving `.agents/skills/`** to raise output quality and prevent repeat mistakes:

- **Reflect after every single turn:** Ask yourself whether what you just fixed, designed, or discovered could be improved, generalized into a shared component/helper, or made repeatable for future turns.
- **Update skills immediately when you learn a durable rule or fix a recurring mistake:**
  - `.agents/skills/liteforge-ui/SKILL.md` — Design system, dark theme tokens, `@liteforge/ui` component library, real `<a>` / `<Link>` a11y rules, non-blocking `useQuery` patterns, and `Cmd+K` palette maintenance.
  - `.agents/skills/liteforge-product/SKILL.md` — How to read, interpret, and update `product/README.md`, `product/decisions.md` (decision matrix), `product/ideas.md` (rejected/needs-refinement tracker), `product/shipped.md`, and `product/competitors/*.md` (competitive matrix).
- **Name code after the product domain, never after competitors or checklists** (e.g., `guild_progress.rs`, never `raiderio_parity.rs`).
- **Keep skills concise, accurate, and grounded in actual repo paths** — delete stale guidance as the codebase evolves.

---

## Mandatory Release Policy

Whenever you make changes to LiteForge, **always commit, push, and publish a new release** as part of completing the task (unless the user explicitly asks you not to release yet).

Do not leave fixes or features sitting uncommitted or unreleased on `main`.

---

## Semantic Versioning (SemVer) Rules

LiteForge uses `MAJOR.MINOR.PATCH` (`X.Y.Z`) versioning:

- **PATCH (`X.Y.Z` → `X.Y.(Z+1)`)** — Bug fixes, UI/CSS layout or text-wrapping fixes, copy tweaks, small UX polish, performance improvements, and internal refactors that do not add new features or break compatibility.
- **MINOR (`X.Y.Z` → `X.(Y+1).0`)** — New user-facing features, views, addon providers, Companion HUD capabilities, or substantial backwards-compatible enhancements.
- **MAJOR (`X.Y.Z` → `(X+1).0.0`)** — Breaking changes to persisted user config/state, deep-link/CLI contracts, or Companion `SavedVariables` without automatic migration, or major product milestones (`1.0.0`+).

---

## Version Files (Keep in Lockstep)

Every release bump **must** update all version locations together:

1. `package.json`, `apps/desktop/package.json`, `apps/downloads/package.json`, `apps/web/package.json`, `packages/ui/package.json` — `"version": "X.Y.Z"`
2. `apps/desktop/src-tauri/tauri.conf.json` — `"version": "X.Y.Z"`
3. `apps/desktop/src-tauri/Cargo.toml` — `version = "X.Y.Z"`
4. `Cargo.lock` — `version = "X.Y.Z"` under `[[package]] name = "liteforge"`
5. `apps/addon/LiteForgeCompanion*/LiteForgeCompanion*.toc` — `## Version: X.Y.Z` (Core + `Armory`, `Codex`, `Cooldowns`, `Guide`, and `LootCouncil` child addons)

### Hot-UI OTA Compatibility (`BACKEND_API_VERSION`)

- Check `BACKEND_API_VERSION` in `apps/desktop/src-tauri/src/ota_ui.rs`.
- **Keep `BACKEND_API_VERSION` unchanged** when Rust Tauri commands and IPC payload schemas are backwards-compatible so existing users receive the update immediately via the lightweight Hot-UI OTA bundle.
- **Increment `BACKEND_API_VERSION`** whenever Rust Tauri commands or payload schemas change in a way that requires a full native binary update via the Tauri updater (`latest.json`).

---

## Release Checklist (Every Change)

1. **Verify locally** before committing:
   ```bash
   pnpm typecheck
   pnpm test
   pnpm build:all
   ```
   If Rust code under `apps/desktop/src-tauri/`, `apps/server/`, or `packages/` changed, also run:
   ```bash
   cargo test --workspace
   ```
   *(Note: `dist/` and `target/` are gitignored build outputs; never commit build artifacts.)*

2. **Bump the version** across all version files listed above according to the SemVer rules.

3. **Commit** all changes (including `AGENTS.md` or docs updates and the version bump) using Conventional Commits with the version suffix:
   ```bash
   git add -A
   git commit -m "<type>: <concise summary> (vX.Y.Z)"
   ```
   Common `<type>` prefixes: `feat`, `fix`, `ui`, `perf`, `refactor`, `ci`, `docs`, `chore`.

4. **Tag and push** to `origin` to publish the release:
   ```bash
   git tag vX.Y.Z
   git push origin main vX.Y.Z
   ```
   Pushing `vX.Y.Z` triggers `.github/workflows/release.yml`, which builds, signs, and publishes the **GitHub Release (`LiteForge vX.Y.Z`)** with Windows/Linux/macOS installers, `latest.json` (Tauri updater), `ui-bundle.zip` + `ui-manifest.json` (Hot-UI OTA updater), `LiteForgeCompanion.zip`, and the `gh-pages` APT repository.

5. **Confirm the release workflow started**:
   ```bash
   gh run list --limit 3
   ```

*(Optional hot-patch note: `.github/workflows/ota-ui.yml` also listens for `ui-v*` tags to overwrite OTA UI assets on the existing latest release in ~30s, but standard changes should always publish a full `vX.Y.Z` release unless explicitly requested otherwise. Changes under `apps/server/**`, `apps/web/**`, and `packages/**` auto-deploy via `.github/workflows/deploy-server.yml` on push to `main`.)*
