import { flavorToSlug } from "@liteforge/ui/lib/flavors";
import type { LogsRouteState } from "@liteforge/ui/components/logs-view";

export function buildLogsPathFromState(
  next: LogsRouteState,
  flavor?: string | null,
): string {
  const prefix = `/${flavorToSlug(flavor || "forever")}`;
  if (next.mode === "rankings") {
    return `${prefix}/logs/rankings`;
  }
  if (next.mode === "character" && next.charName) {
    const realm = encodeURIComponent(next.charRealm || "Forever");
    const name = encodeURIComponent(next.charName);
    return `${prefix}/logs/character/${realm}/${name}`;
  }
  if (next.reportCode && next.reportCode !== "LOCAL") {
    const cleanPlayer = next.player?.trim();
    if (cleanPlayer && next.fightId) {
      const base = `${prefix}/logs/report/${next.reportCode}/${next.fightId}/player/${encodeURIComponent(cleanPlayer)}`;
      if (next.tab && next.tab !== "summary") {
        return `${base}?tab=${encodeURIComponent(next.tab)}`;
      }
      return base;
    }
    const base = next.fightId
      ? `${prefix}/logs/report/${next.reportCode}/${next.fightId}`
      : `${prefix}/logs/report/${next.reportCode}`;
    const qs = new URLSearchParams();
    if (cleanPlayer) {
      qs.set("player", cleanPlayer);
    }
    if (next.tab && next.tab !== "damage") {
      qs.set("tab", next.tab);
    }
    const queryStr = qs.toString();
    return queryStr ? `${base}?${queryStr}` : base;
  }
  return `${prefix}/logs`;
}
