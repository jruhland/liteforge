# LiteForge

A tiny (~6 MB), ad-free, cross-platform **World of Warcraft** addon manager built with **Tauri v2 (Rust + Preact)**.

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
# Or with a CurseForge developer API key:
CURSEFORGE_API_KEY="your-key" pnpm tauri dev
```

Run tests:
```bash
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
```

## Downloadable Releases & APT Repository

Pushing any `v*` tag (e.g. `git tag v0.1.0 && git push origin v0.1.0`) triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to build and publish downloadable binaries to **GitHub Releases**:
- **macOS**: `.dmg` (Apple Silicon `aarch64` & Intel `x64`) + `.app.tar.gz` updater bundle
- **Windows**: `.exe` (NSIS) and `.msi`
- **Linux**: `.deb` (APT package) and `.AppImage`, plus an automated **APT repository** published to the `gh-pages` branch (`/apt`)

### Installing via APT (Debian / Ubuntu)
Once GitHub Pages is enabled on the `gh-pages` branch:
```bash
echo "deb [trusted=yes] https://jruhland.github.io/liteforge/apt ./" | sudo tee /etc/apt/sources.list.d/liteforge.list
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
2. Paste the generated public key into `src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
3. Add GitHub Repository Secrets:
   - `TAURI_SIGNING_PRIVATE_KEY` (contents of `~/.tauri/liteforge.key`)
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (if set)
   - `CURSEFORGE_API_KEY` (optional: embedded at release build time so end users never need to sign in)

### Windows Code Signing (SignPath Foundation)
Free code signing for Windows releases is provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Code Signing Policy**: Only official tagged releases built via GitHub Actions from the `jruhland/liteforge` repository are submitted for signing.
- **Privacy Policy**: LiteForge collects **zero** telemetry, analytics, or personal data. Network requests are made solely to World of Warcraft addon providers (CurseForge, WoWInterface, TukUI, GitHub) and GitHub Releases for app updates.
- **Setup**: After approval at [signpath.org](https://signpath.org/), add `SIGNPATH_API_TOKEN` and `SIGNPATH_ORGANIZATION_ID` to your GitHub Repository Secrets (and optionally set `SIGNPATH_PROJECT_SLUG` / `SIGNPATH_SIGNING_POLICY_SLUG` repository variables; defaults are `liteforge` and `release-signing`).

