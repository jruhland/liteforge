import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  classifyReleaseAsset,
  normalizePlatformAlias,
  resolveUpstreamPath,
} from "../src/worker.ts";

describe("downloads proxy routing", () => {
  it("routes /apt/* to gh-pages apt repo without exposing github urls", () => {
    const rel = resolveUpstreamPath("/apt/Release");
    assert.equal(rel.kind, "proxy");
    assert.equal(rel.target, "https://jruhland.github.io/liteforge/apt/Release");

    const deb = resolveUpstreamPath("/apt/LiteForge_0.107.2_amd64.deb");
    assert.equal(deb.kind, "proxy");
    assert.equal(deb.cacheTtl, 86400);
  });

  it("routes /latest/<platform> and /v<ver>/<file> cleanly", () => {
    const win = resolveUpstreamPath("/latest/windows");
    assert.equal(win.kind, "latest-platform");
    assert.equal(win.platform, "windows");

    const ver = resolveUpstreamPath("/v0.107.2/LiteForge_0.107.2_x64-setup.exe");
    assert.equal(ver.kind, "proxy");
    assert.equal(
      ver.target,
      "https://github.com/jruhland/liteforge/releases/download/v0.107.2/LiteForge_0.107.2_x64-setup.exe",
    );

    const latestFile = resolveUpstreamPath("/latest/download/latest.json");
    assert.equal(latestFile.kind, "proxy");
    assert.equal(
      latestFile.target,
      "https://github.com/jruhland/liteforge/releases/latest/download/latest.json",
    );
  });

  it("blocks path traversal and classifies release assets accurately", () => {
    assert.equal(resolveUpstreamPath("/apt/../secret").kind, "not-found");
    assert.equal(resolveUpstreamPath("/latest/download/../x").kind, "not-found");
    assert.equal(classifyReleaseAsset("LiteForge_0.107.2_aarch64.dmg"), "macos-arm64");
    assert.equal(classifyReleaseAsset("LiteForge_0.107.2_x64.dmg"), "macos-x64");
    assert.equal(classifyReleaseAsset("LiteForge_0.107.2_x64-setup.exe"), "windows");
    assert.equal(classifyReleaseAsset("LiteForge_0.107.2_x64-setup.exe.sig"), null);
    assert.equal(normalizePlatformAlias("mac-arm64"), "macos-arm64");
  });
});
