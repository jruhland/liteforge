# LiteForge

A tiny (~6 MB), ad-free, cross-platform **World of Warcraft** addon manager, web platform, and companion suite built with **Rust + Tauri v2 + React + TanStack Start**.

## Workspace Layout
- `apps/addon/` — World of Warcraft Companion addons (`LiteForgeCompanion*`)
- `apps/desktop/` — Tauri desktop app (`src/` frontend + `src-tauri/` Rust shell)
- `apps/downloads/` — Cloudflare Worker proxy for `downloads.lite-forge.app` (installers + APT repo)
- `apps/server/` — Axum Rust API, SSR reverse proxy, Postgres migrations, `Dockerfile`, and `fly.toml`
- `apps/web/` — TanStack Start web app
- `packages/addon-client/` — Shared Rust addon wire/mirror crate (`liteforge-addon-client`)
- `packages/combat-log/` — Shared Rust combat log parser & Raid Coach crate (`liteforge-combat-log`)
- `packages/ui/` — Shared TypeScript/React component & library workspace package (`@liteforge/ui`)
- `dist/` — Build outputs (`dist/web`, `dist/desktop`, `dist/ota`, `dist/addon`)
- `product/` — Product strategy, decisions, shipped log, and competitive matrix
- `scripts/` — Build & SSR runtime scripts

## Features
- **Lightweight & Self-Contained**: Native OS WebView (~5–8 MB binary), zero Overwolf bloat, zero ads, zero telemetry.
- **Cross-Platform Client Discovery**: Automatically finds WoW installations (`_retail_`, `_classic_`, `_classic_era_`, `_anniversary_`, `_ptr_`, `_beta_`) on **Windows**, **macOS**, and **Linux** (Wine / Lutris / Steam Proton / Bottles) via `product.db` and standard paths, plus manual folder selection.
- **Multi-Provider WoW Support**:
  - **CurseForge** (Core API v1 + MurmurHash2 folder fingerprinting + `allowModDistribution` manual fallback)
  - **WoWInterface** (`api.mmoui.com` — no API key required)
  - **TukUI / ElvUI** (`api.tukui.org` — no API key required)
  - **GitHub Releases** (supports `BigWigsMods/packager` `release.json` — paste `owner/repo`)
  - **Local `.zip` Installer** (safe multi-folder extraction with Zip-Slip protection, preserves `WTF/`)
- **Cryptographic Self-Updating**: Built-in `tauri-plugin-updater` checks GitHub Releases (`latest.json`) and verifies Ed25519 signatures.

## Local Development

```bash
pnpm install
# Run in dev mode:
pnpm tauri dev
# Or with your own CurseForge API key (default: fetched from cf.polymc.org):
CURSEFORGE_API_KEY="your-key" pnpm tauri dev
```

Run tests and builds:
```bash
pnpm typecheck
pnpm test
pnpm build:all
cargo test --workspace
```

## Downloadable Releases & APT Repository

Pushing any `v*` tag (e.g. `git tag v0.1.0 && git push origin v0.1.0`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to build and publish downloadable binaries to **GitHub Releases**:
- **macOS**: `.dmg` (Apple Silicon `aarch64` & Intel `x64`) + `.app.tar.gz` updater bundle
- **Windows**: `.exe` (NSIS) and `.msi`
- **Linux**: `.deb` (APT package) and `.AppImage`, plus an automated **APT repository** published to the `gh-pages` branch (`/apt`)

### Installing via APT (Debian / Ubuntu)
```bash
echo "deb [trusted=yes] https://downloads.lite-forge.app/apt ./" | sudo tee /etc/apt/sources.list.d/liteforge.list
sudo apt update && sudo apt install liteforge
```
Or install a downloaded `.deb` directly:
```bash
sudo apt install ./LiteForge_*_amd64.deb
```

### Enabling Signed Self-Updates (Optional)
1. Generate an Ed25519 signing keypair once:
   ```bash
   pnpm tauri signer generate -w ~/.tauri/liteforge.key
   ```
2. Paste the generated public key into `apps/desktop/src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
3. Add GitHub Repository Secrets:
   - `TAURI_SIGNING_PRIVATE_KEY` (contents of `~/.tauri/liteforge.key`)
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (if set)

### Windows Code Signing (Azure Trusted Signing)
To sign Windows `.exe`/`.msi` releases in GitHub Actions with Microsoft's cloud HSM (**Azure Trusted Signing**, ~$9.99/mo, no USB token required), add these GitHub Repository Secrets:
- `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`
- `AZURE_SIGNING_ENDPOINT` (e.g. `https://eus.codesigning.azure.net/`)
- `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_CERT_PROFILE`

Releases build and publish automatically even before these secrets are configured.

