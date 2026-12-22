import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { resolve } from "node:path";

const root = process.cwd();
const pkg = JSON.parse(readFileSync(resolve(root, "package.json"), "utf8"));
const outDir = resolve(root, "dist/ota");
const jsPath = resolve(outDir, "ui-bundle.js");
const cssPath = resolve(outDir, "ui-bundle.css");
const zipPath = resolve(outDir, "ui-bundle.zip");
const manifestPath = resolve(outDir, "ui-manifest.json");

if (!existsSync(jsPath)) {
  throw new Error(
    "dist/ota/ui-bundle.js not found — run pnpm --filter @liteforge/desktop build:ota first",
  );
}
if (!existsSync(cssPath)) {
  writeFileSync(cssPath, "");
}

// Extract BACKEND_API_VERSION from Rust source so manifest is always in lockstep
const otaRs = readFileSync(
  resolve(root, "apps/desktop/src-tauri/src/ota_ui.rs"),
  "utf8",
);
const apiVerMatch = otaRs.match(/BACKEND_API_VERSION:\s*u32\s*=\s*(\d+)/);
const backendApiVersion = apiVerMatch ? Number(apiVerMatch[1]) : 2;

// Create ui-bundle.zip using platform zip (or PowerShell Compress-Archive on Windows)
if (process.platform === "win32") {
  execFileSync(
    "powershell",
    [
      "-NoProfile",
      "-Command",
      `Compress-Archive -Path '${jsPath}','${cssPath}' -DestinationPath '${zipPath}' -Force`,
    ],
    { stdio: "inherit" },
  );
} else {
  execFileSync("zip", ["-j", "-9", zipPath, jsPath, cssPath], {
    stdio: "inherit",
  });
}

const zipBytes = readFileSync(zipPath);
const sha256 = createHash("sha256").update(zipBytes).digest("hex");

const manifest = {
  uiVersion: pkg.version,
  backendApiVersion,
  sha256,
  bundleUrl:
    "https://github.com/jruhland/liteforge/releases/latest/download/ui-bundle.zip",
  notes: `LiteForge UI v${pkg.version} (Over-The-Air hot bundle)`,
};

writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n");
console.log(
  `Packaged OTA UI v${pkg.version} (API v${backendApiVersion}, ${(zipBytes.length / 1024).toFixed(1)} KB, sha256=${sha256.slice(0, 12)}...)`,
);
