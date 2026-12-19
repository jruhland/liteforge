import { sharedClient } from "../shared/client";
import type { WebMarketInitialData } from "../shared/WebMarketView";

export async function loadMarketSsrData(
  flavor = "forever",
  preferredRealm?: string,
): Promise<WebMarketInitialData> {
  const realms = await sharedClient.listRealms().catch(() => []);

  let selectedIdx = 0;
  if (preferredRealm) {
    const byRealm = realms.findIndex(
      (r) => r.realm.toLowerCase() === preferredRealm.toLowerCase(),
    );
    if (byRealm >= 0) selectedIdx = byRealm;
  } else {
    const byFlavor = realms.findIndex((r) => r.flavor === flavor);
    if (byFlavor >= 0) selectedIdx = byFlavor;
  }

  const target = realms[selectedIdx];
  const marketResp = target
    ? await sharedClient
        .getRealmMarket({
          flavor: target.flavor,
          region: target.region,
          ruleset: target.ruleset,
          realm: target.realm,
          days: 30,
        })
        .catch(() => null)
    : null;

  return {
    realms,
    selectedIdx,
    items: marketResp?.items ?? [],
  };
}
