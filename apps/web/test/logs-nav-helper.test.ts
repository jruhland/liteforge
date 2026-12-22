import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { buildLogsPathFromState } from "../src/lib/logs-nav-helper.ts";

describe("buildLogsPathFromState", () => {
  it("builds report, fight, rankings, and character urls", () => {
    assert.equal(
      buildLogsPathFromState({ mode: "reports" }, "forever"),
      "/forever/logs",
    );
    assert.equal(
      buildLogsPathFromState({ mode: "rankings" }, "forever"),
      "/forever/logs/rankings",
    );
    assert.equal(
      buildLogsPathFromState(
        { mode: "reports", reportCode: "ABC123", fightId: 4 },
        "forever",
      ),
      "/forever/logs/report/ABC123/4",
    );
    assert.equal(
      buildLogsPathFromState(
        { mode: "character", charRealm: "Nightslayer", charName: "Kaizoku" },
        "forever",
      ),
      "/forever/logs/character/Nightslayer/Kaizoku",
    );
  });
});
