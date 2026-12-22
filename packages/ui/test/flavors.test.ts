import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  buildCodexPath,
  codexKindToUrlSegment,
  flavorToSlug,
  normalizeCodexKindParam,
  slugToFlavor,
} from "../src/lib/flavors.ts";

describe("flavors and codex url helpers", () => {
  it("pluralizes every codex entity kind for canonical urls", () => {
    assert.equal(codexKindToUrlSegment("item"), "items");
    assert.equal(codexKindToUrlSegment("spell"), "spells");
    assert.equal(codexKindToUrlSegment("quest"), "quests");
    assert.equal(codexKindToUrlSegment("npc"), "npcs");
    assert.equal(codexKindToUrlSegment("object"), "objects");
    assert.equal(codexKindToUrlSegment("area"), "areas");
  });

  it("normalizes both singular and plural codex route params", () => {
    assert.equal(normalizeCodexKindParam("area"), "area");
    assert.equal(normalizeCodexKindParam("areas"), "area");
    assert.equal(normalizeCodexKindParam("items"), "item");
    assert.equal(normalizeCodexKindParam("unknown"), null);
  });

  it("builds pluralized codex paths scoped by game flavor", () => {
    assert.equal(
      buildCodexPath("forever", { kind: "area", id: 2159 }),
      "/forever/codex/areas/2159",
    );
    assert.equal(
      buildCodexPath("retail", { kind: "item", id: 19019 }),
      "/retail/codex/items/19019",
    );
  });

  it("round-trips game flavor slugs cleanly", () => {
    assert.equal(flavorToSlug("forever"), "forever");
    assert.equal(slugToFlavor("forever"), "forever");
    assert.equal(flavorToSlug("classic_anniversary"), "tbc");
  });
});
