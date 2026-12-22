import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, type ReactNode } from "react";
import { DEFAULT_SERVER_BASE, webAuthHeaders } from "../lib/client";

export interface AccountArmoryCharacter {
  id: number;
  name: string;
  realm: string;
  realmSlug?: string;
  flavor: string;
  level: number;
  race?: string;
  className: string;
  faction?: string;
  guildName?: string;
  specName?: string;
  avgItemLevel?: number;
  avatarUrl?: string;
}

export interface AccountContextValue {
  isLoaded: boolean;
  isAuthed: boolean;
  characters: AccountArmoryCharacter[];
  bnetNeedsReauth: boolean;
  refreshCharacters: () => void;
}

const DEFAULT_VALUE: AccountContextValue = {
  isLoaded: false,
  isAuthed: false,
  characters: [],
  bnetNeedsReauth: false,
  refreshCharacters: () => {},
};

const AccountContext = createContext<AccountContextValue | null>(null);

export const ACCOUNT_CHARS_QUERY_KEY = ["account", "my-characters"] as const;

async function fetchMyArmoryCharacters(): Promise<{
  isAuthed: boolean;
  characters: AccountArmoryCharacter[];
  bnetNeedsReauth: boolean;
}> {
  const r = await fetch(`${DEFAULT_SERVER_BASE}/api/v1/armory/my-characters`, {
    headers: webAuthHeaders(),
    credentials: "include",
  });
  if (r.status === 401) {
    return { isAuthed: false, characters: [], bnetNeedsReauth: false };
  }
  if (!r.ok) {
    return { isAuthed: false, characters: [], bnetNeedsReauth: false };
  }
  const d = (await r.json()) as {
    characters?: AccountArmoryCharacter[];
    bnetNeedsReauth?: boolean;
  };
  return {
    isAuthed: true,
    characters: Array.isArray(d.characters) ? d.characters : [],
    bnetNeedsReauth: Boolean(d.bnetNeedsReauth),
  };
}

/**
 * Single authoritative source of truth for Battle.net auth & synced Armory characters.
 * Backed by TanStack Query so Armory, Guilds, Recruitment, and Raid Events stay in lockstep
 * without duplicate per-component `useState` fetches.
 */
export function AccountProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const q = useQuery({
    queryKey: ACCOUNT_CHARS_QUERY_KEY,
    queryFn: fetchMyArmoryCharacters,
    staleTime: 60_000,
    retry: false,
  });

  const value: AccountContextValue = q.data
    ? {
        isLoaded: true,
        isAuthed: q.data.isAuthed,
        characters: q.data.characters,
        bnetNeedsReauth: q.data.bnetNeedsReauth,
        refreshCharacters: () => {
          void queryClient.invalidateQueries({ queryKey: ACCOUNT_CHARS_QUERY_KEY });
        },
      }
    : {
        ...DEFAULT_VALUE,
        isLoaded: !q.isLoading,
        refreshCharacters: () => {
          void queryClient.invalidateQueries({ queryKey: ACCOUNT_CHARS_QUERY_KEY });
        },
      };

  return <AccountContext.Provider value={value}>{children}</AccountContext.Provider>;
}

/**
 * Reads the shared `AccountContext` if wrapped in `<AccountProvider>`, otherwise
 * falls back cleanly to a shared React Query subscription (desktop/standalone safe).
 */
export function useAccount(): AccountContextValue {
  const ctx = useContext(AccountContext);
  const queryClient = useQueryClient();
  const fallback = useQuery({
    queryKey: ACCOUNT_CHARS_QUERY_KEY,
    queryFn: fetchMyArmoryCharacters,
    staleTime: 60_000,
    retry: false,
    enabled: ctx === null,
  });

  if (ctx !== null) return ctx;
  return {
    isLoaded: !fallback.isLoading,
    isAuthed: fallback.data?.isAuthed ?? false,
    characters: fallback.data?.characters ?? [],
    bnetNeedsReauth: fallback.data?.bnetNeedsReauth ?? false,
    refreshCharacters: () => {
      void queryClient.invalidateQueries({ queryKey: ACCOUNT_CHARS_QUERY_KEY });
    },
  };
}
