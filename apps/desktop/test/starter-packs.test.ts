import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { STARTER_PACKS } from "../src/lib/starter-packs.ts";

describe("starter packs catalog", () => {
  it("contains unique pack ids and non-empty addon lists", () => {
    const ids = new Set<string>();
    for (const pack of STARTER_PACKS) {
      assert.ok(pack.id.length > 0);
      assert.ok(!ids.has(pack.id), `duplicate pack id: ${pack.id}`);
      ids.add(pack.id);
      assert.ok(pack.addons.length > 0);
      assert.ok(pack.recommendedFlavors.length > 0);
    }
  });
});
