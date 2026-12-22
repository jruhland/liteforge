import { useQuery, useQueryClient } from "@tanstack/react-query";
import { DEFAULT_SERVER_BASE, webAuthHeaders } from "../lib/client";

export interface GuildTeamSummary {
  id: number;
  name: string;
  raidDays: string;
  defaultLootRule: string;
  defaultLootRuleLabel: string;
  description: string;
}

export interface GuildRaidEventSummary {
  id: number;
  teamId: number | null;
  teamName: string;
  title: string;
  instanceName: string;
  startsAt: number;
  maxSize: number;
  lootRule: string;
  lootRuleLabel: string;
  lootNotes: string;
  allowPugs: boolean;
  discordSynced: boolean;
  reportCode?: string;
  createdBy: string;
  signups: Array<{
    id: number;
    displayName: string;
    characterName: string;
    className: string;
    specNote: string;
    role: string;
    status: string;
    isPug: boolean;
    srItem: string;
    srItemId?: number;
    note: string;
    isMine: boolean;
  }>;
}

export const guildTeamsKey = (guildId: number) => ["guild", guildId, "teams"] as const;
export const guildRaidEventsKey = (guildId: number, teamId: number | null) =>
  ["guild", guildId, "raid-events", teamId ?? "all"] as const;

export function useGuildTeams(guildId: number) {
  return useQuery({
    queryKey: guildTeamsKey(guildId),
    queryFn: async (): Promise<GuildTeamSummary[]> => {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${guildId}/teams`, {
        headers: webAuthHeaders(),
        credentials: "include",
      });
      if (!r.ok) return [];
      const d = (await r.json()) as { teams?: GuildTeamSummary[] };
      return Array.isArray(d.teams) ? d.teams : [];
    },
    staleTime: 30_000,
    enabled: guildId > 0,
  });
}

export function useGuildRaidEvents(guildId: number, teamId: number | null = null) {
  const qs = teamId ? `?team_id=${teamId}` : "";
  return useQuery({
    queryKey: guildRaidEventsKey(guildId, teamId),
    queryFn: async (): Promise<{
      events: GuildRaidEventSummary[];
      attendance: Array<{ characterName: string; confirmed: number; total: number; pct: number }>;
    }> => {
      const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/guilds/${guildId}/raid-events${qs}`, {
        headers: webAuthHeaders(),
        credentials: "include",
      });
      if (!r.ok) return { events: [], attendance: [] };
      const d = (await r.json()) as {
        events?: GuildRaidEventSummary[];
        attendance?: Array<{ characterName: string; confirmed: number; total: number; pct: number }>;
      };
      return {
        events: Array.isArray(d.events) ? d.events : [],
        attendance: Array.isArray(d.attendance) ? d.attendance : [],
      };
    },
    staleTime: 30_000,
    enabled: guildId > 0,
  });
}

export function useInvalidateGuildQueries(guildId: number) {
  const qc = useQueryClient();
  return () => {
    void qc.invalidateQueries({ queryKey: ["guild", guildId] });
  };
}
