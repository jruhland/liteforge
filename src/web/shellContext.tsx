import { createServerFn } from "@tanstack/react-start";
import { getRequestHeader } from "@tanstack/react-start/server";
import { createContext, useContext } from "react";
import type { PlannerDraftSeed } from "../shared/ArmoryView";
import { resolveApiBase } from "../shared/client";
import type {
  ArmoryCharacterSummary,
  SharedAuthSession,
  SharedAuthUser,
} from "../shared/types";

export const getServerSessionUser = createServerFn({ method: "GET" }).handler(
  async (): Promise<SharedAuthUser | null> => {
    const cookie = getRequestHeader("cookie");
    if (!cookie || !cookie.includes("lf_session=")) {
      return null;
    }
    try {
      const resp = await fetch(`${resolveApiBase()}/api/v1/auth/me`, {
        headers: {
          Accept: "application/json",
          Cookie: cookie,
        },
      });
      if (!resp.ok) return null;
      const user = (await resp.json()) as SharedAuthUser;
      return user?.id && user?.battletag ? user : null;
    } catch {
      return null;
    }
  },
);

export interface WebShellContextValue {
  activeFlavor: string;
  setActiveFlavor: (flavor: string) => void;
  webSession: SharedAuthSession | null;
  setWebSession: (sess: SharedAuthSession | null) => void;
  hasBnetProfileScope: boolean;
  requestBnetProfileScope: () => void;
  myArmoryChars: ArmoryCharacterSummary[];
  setMyArmoryChars: (chars: ArmoryCharacterSummary[]) => void;
  plannerSeed: PlannerDraftSeed | null;
  setPlannerSeed: (seed: PlannerDraftSeed | null) => void;
  focusGlobalSearch: (prefill?: string) => void;
  openGuildsModal: () => void;
  showToast: (msg: string, isErr?: boolean) => void;
}

export const WebShellContext = createContext<WebShellContextValue>({
  activeFlavor: "forever",
  setActiveFlavor: () => {},
  webSession: null,
  setWebSession: () => {},
  hasBnetProfileScope: true,
  requestBnetProfileScope: () => {},
  myArmoryChars: [],
  setMyArmoryChars: () => {},
  plannerSeed: null,
  setPlannerSeed: () => {},
  focusGlobalSearch: () => {},
  openGuildsModal: () => {},
  showToast: () => {},
});

export function useWebShell(): WebShellContextValue {
  return useContext(WebShellContext);
}
