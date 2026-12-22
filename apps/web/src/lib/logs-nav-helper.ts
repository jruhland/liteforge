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
    const base = next.fightId
      ? `${prefix}/logs/report/${next.reportCode}/${next.fightId}`
      : `${prefix}/logs/report/${next.reportCode}`;
    const qs = new URLSearchParams();
    if (next.player && next.player.trim()) {
      qs.set("player", next.player.trim());
    }
    if (next.tab && next.tab !== "damage") {
      qs.set("tab", next.tab);
    }
    const queryStr = qs.toString();
    return queryStr ? `${base}?${queryStr}` : base;
  }
  return `${prefix}/logs`;
}
