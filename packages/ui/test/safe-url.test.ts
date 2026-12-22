import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  safeExternalHref,
  safeInternalPath,
  sanitizeSearchText,
} from "../src/lib/safe-url.ts";

describe("safe-url helpers", () => {
  it("allows http and https external links and blocks javascript protocols", () => {
    assert.equal(
      safeExternalHref("https://lite-forge.app/forever"),
      "https://lite-forge.app/forever",
    );
    assert.equal(safeExternalHref("javascript:alert(1)"), undefined);
    assert.equal(safeExternalHref("data:text/html,hi"), undefined);
  });

  it("rejects protocol-relative internal redirects", () => {
    assert.equal(safeInternalPath("/forever/codex"), "/forever/codex");
    assert.equal(safeInternalPath("//evil.example/phish"), "/");
    assert.equal(safeInternalPath("https://evil.example"), "/");
  });

  it("strips control characters and caps search text length", () => {
    assert.equal(sanitizeSearchText("  Onyxia\u0000\u202e ", 32), "Onyxia");
    assert.equal(sanitizeSearchText("a".repeat(50), 10).length, 10);
  });
});
