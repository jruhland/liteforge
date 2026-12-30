import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  DEFAULT_SERVER_BASE,
  canonicalizeCustomServerBase,
  resolveServerBase,
} from "../src/lib/server-url.ts";

describe("server base URL canonicalization", () => {
  it("clears built-in and retired LiteForge hosts to null so future defaults apply automatically", () => {
    for (const builtinOrLegacy of [
      "",
      null,
      undefined,
      "https://liteforge-market.fly.dev",
      "https://liteforge-market.fly.dev/",
      "https://liteforge.fly.dev",
      "https://liteforge.gg",
      "https://www.liteforge.gg/",
      "http://lite-forge.app/",
      "https://www.lite-forge.app",
      "https://lite-forge.app",
      "https://lite-forge.app/",
      "liteforge-market.fly.dev",
    ]) {
      assert.equal(canonicalizeCustomServerBase(builtinOrLegacy), null);
      assert.equal(resolveServerBase(builtinOrLegacy), DEFAULT_SERVER_BASE);
    }
  });

  it("preserves custom loopback and self-hosted overrides without trailing slashes", () => {
    assert.equal(
      canonicalizeCustomServerBase("http://127.0.0.1:8080/"),
      "http://127.0.0.1:8080",
    );
    assert.equal(
      resolveServerBase("http://127.0.0.1:8080/"),
      "http://127.0.0.1:8080",
    );
    assert.equal(
      canonicalizeCustomServerBase("https://custom.example.com///"),
      "https://custom.example.com",
    );
  });
});
