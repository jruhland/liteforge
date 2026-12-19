import type { LogsRouteState } from "../shared/LogsView";

export function buildLogsPathFromState(next: LogsRouteState): string {
  if (next.mode === "rankings") {
    return "/logs/rankings";
  }
  if (next.mode === "character" && next.charName) {
    const realm = encodeURIComponent(next.charRealm || "Forever");
    const name = encodeURIComponent(next.charName);
    return `/logs/character/${realm}/${name}`;
  }
  if (next.reportCode && next.reportCode !== "LOCAL") {
    return next.fightId
      ? `/logs/report/${next.reportCode}/${next.fightId}`
      : `/logs/report/${next.reportCode}`;
  }
  return "/logs";
}
