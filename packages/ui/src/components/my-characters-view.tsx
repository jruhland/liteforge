import { useEffect, useMemo, useState } from "react";
import { GridIcon, ListIcon } from "./icons";
import { buildPublicCharacterArmoryPath } from "./armory-view";
import { formatPublicHandle, isTauriDesktop, sharedClient } from "../lib/client";
import { flavorToSlug, GAME_FLAVORS, getFlavorInfo } from "../lib/flavors";
import type { ArmoryCharacterSummary, SharedAuthUser } from "../lib/types";
import { wowClassColor } from "./ui";
import { WowIcon } from "./wow-tooltip";

export type ArmoryDisplayView = "cards" | "list";

export interface MyCharactersViewProps {
  flavor: string;
  authUser?: SharedAuthUser | null;
  hasBnetProfileScope?: boolean;
  initialCharacters?: ArmoryCharacterSummary[];
  editionFilter?: string;
  viewMode?: ArmoryDisplayView;
  onEditionChange?: (next: string) => void;
  onViewModeChange?: (next: ArmoryDisplayView) => void;
  onRequestSignIn?: () => void;
  onRequestBnetProfileScope?: () => void;
  onCharactersSynced?: (chars: ArmoryCharacterSummary[]) => void;
  onNavigateCharacter?: (flavor: string, realmSlug: string, name: string) => void;
  onNavigatePlanner?: (flavor: string) => void;
  showToast?: (msg: string, isErr?: boolean) => void;
}

function publicOrigin(): string {
  if (typeof window !== "undefined" && !isTauriDesktop() && window.location?.origin) {
    return window.location.origin;
  }
  return "https://lite-forge.app";
}

export function MyCharactersView({
  flavor,
  authUser = null,
  hasBnetProfileScope,
  initialCharacters,
  editionFilter = "all",
  viewMode: controlledView,
  onEditionChange,
  onViewModeChange,
  onRequestSignIn,
  onRequestBnetProfileScope,
  onCharactersSynced,
  onNavigateCharacter,
  onNavigatePlanner,
  showToast,
}: MyCharactersViewProps) {
  const flInfo = getFlavorInfo(flavor);
  const [chars, setChars] = useState<ArmoryCharacterSummary[]>(
    () => initialCharacters ?? [],
  );
  const [loading, setLoading] = useState(Boolean(authUser) && !initialCharacters?.length);
  const [syncingBnet, setSyncingBnet] = useState(false);
  const [syncNotice, setSyncNotice] = useState<string | null>(null);
  const [internalScope, setInternalScope] = useState<string>(editionFilter);
  const [internalView, setInternalView] = useState<ArmoryDisplayView>(
    controlledView ?? "cards",
  );

  const scope = onEditionChange ? editionFilter : internalScope;
  const viewMode = controlledView ?? internalView;

  function setScope(next: string) {
    setInternalScope(next);
    onEditionChange?.(next);
  }

  function setView(next: ArmoryDisplayView) {
    setInternalView(next);
    onViewModeChange?.(next);
  }

  useEffect(() => {
    if (initialCharacters && initialCharacters.length > 0 && chars.length === 0) {
      setChars(initialCharacters);
    }
  }, [initialCharacters]);

  useEffect(() => {
    if (!authUser) {
      setChars([]);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    sharedClient
      .getMyArmoryCharacters()
      .then((res) => {
        if (cancelled) return;
        const list = res.characters || [];
        setChars(list);
        onCharactersSynced?.(list);
        setLoading(false);
      })
      .catch(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [authUser?.id]);

  async function handleSyncBattleNet() {
    if (!authUser) {
      onRequestSignIn?.();
      return;
    }
    if (hasBnetProfileScope === false && onRequestBnetProfileScope) {
      onRequestBnetProfileScope();
      return;
    }
    setSyncingBnet(true);
    setSyncNotice(null);
    try {
      const res = await sharedClient.syncBnetCharacters();
      if (res.requiresReauth) {
        (onRequestBnetProfileScope ?? onRequestSignIn)?.();
        return;
      }
      const list = res.characters || [];
      setChars(list);
      onCharactersSynced?.(list);
      const count = res.syncedCount ?? list.length;
      const foreverCount = list.filter((c) => c.flavor === "forever").length;
      const msg =
        count > 0
          ? `Synced ${count} character${count === 1 ? "" : "s"} from Battle.net${foreverCount > 0 ? ` (${foreverCount} WoW Forever)` : ""}.`
          : "Battle.net sync complete (0 characters returned).";
      setSyncNotice(msg);
      showToast?.(msg);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.toLowerCase().includes("scope") && onRequestBnetProfileScope) {
        onRequestBnetProfileScope();
        return;
      }
      setSyncNotice(msg);
      showToast?.(msg, true);
    } finally {
      setSyncingBnet(false);
    }
  }

  function copyPublicUrl(relPath: string) {
    const full = `${publicOrigin()}${relPath}`;
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(full);
    }
    showToast?.("Public Armory link copied!");
  }

  const sortedChars = useMemo(
    () =>
      [...chars].sort(
        (a, b) =>
          b.level - a.level ||
          b.avgItemLevel - a.avgItemLevel ||
          a.name.localeCompare(b.name),
      ),
    [chars],
  );

  const flavorTabs = useMemo(() => {
    const counts = new Map<string, number>();
    for (const c of sortedChars) {
      counts.set(c.flavor, (counts.get(c.flavor) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([fl, count]) => ({
        flavor: fl,
        label: GAME_FLAVORS.find((f) => f.id === fl)?.shortLabel ?? fl,
        count,
      }))
      .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label));
  }, [sortedChars]);

  const effectiveScope =
    scope !== "all" && flavorTabs.some((t) => t.flavor === scope)
      ? scope
      : "all";

  const visibleChars = useMemo(
    () =>
      effectiveScope === "all"
        ? sortedChars
        : sortedChars.filter((c) => c.flavor === effectiveScope),
    [sortedChars, effectiveScope],
  );

  return (
    <div className="lf-armory-wrap">
      <section className="lf-armory-hero">
        <div className="lf-armory-hero-copy">
          <span className="lf-armory-kicker">
            MY SYNCED CHARACTERS · {flInfo.shortLabel.toUpperCase()}
          </span>
          <h1>My Characters</h1>
          <p>
            All characters synced from Battle.net or{" "}
            <strong>LiteForge Companion</strong> across your WoW editions. Click
            any character to inspect their Armory profile or share their public
            link.
          </p>
        </div>

        <div className="lf-armory-hero-actions">
          {authUser ? (
            <button
              type="button"
              className="lf-btn-primary"
              disabled={syncingBnet}
              onClick={() => void handleSyncBattleNet()}
            >
              {syncingBnet
                ? "Syncing Battle.net..."
                : "↻ Sync Battle.net Characters"}
            </button>
          ) : onRequestSignIn ? (
            <button
              type="button"
              className="lf-btn-primary"
              onClick={onRequestSignIn}
            >
              Sign in with Battle.net
            </button>
          ) : null}
          <a
            href={`/${flavorToSlug(flavor)}/armory/planner`}
            className="lf-btn-ghost"
            style={{ textDecoration: "none" }}
            onClick={(e) => {
              if (
                !onNavigatePlanner ||
                e.metaKey ||
                e.ctrlKey ||
                e.shiftKey ||
                e.altKey ||
                e.button !== 0
              ) {
                return;
              }
              e.preventDefault();
              onNavigatePlanner(flavor);
            }}
          >
            ⚒ Gear &amp; Talent Planner
          </a>
        </div>
      </section>

      {syncNotice && (
        <div className="lf-armory-alert info">
          <span>{syncNotice}</span>
        </div>
      )}

      {!authUser ? (
        <section className="lf-armory-block">
          <div className="lf-armory-empty-box" style={{ padding: "28px 20px" }}>
            <p style={{ margin: "0 0 8px", fontWeight: 600 }}>
              Sign in with Battle.net to view and sync your characters.
            </p>
            <p className="meta" style={{ margin: "0 0 14px" }}>
              Your WoW Forever, Classic Era, TBC, MoP, and Retail rosters appear
              here automatically once synced.
            </p>
            {onRequestSignIn && (
              <button
                type="button"
                className="lf-btn-primary"
                onClick={onRequestSignIn}
              >
                Sign in with Battle.net
              </button>
            )}
          </div>
        </section>
      ) : (
        <section className="lf-armory-block">
          <div className="lf-armory-block-head">
            <div>
              <h2>
                {formatPublicHandle(authUser.battletag)}&apos;s Roster (
                {visibleChars.length})
              </h2>
              <span>
                Click any character to open their public Armory page
              </span>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: 10,
                flexWrap: "wrap",
              }}
            >
              {flavorTabs.length > 1 && (
                <div className="lf-kind-pills">
                  {flavorTabs.map((t) => (
                    <button
                      key={t.flavor}
                      type="button"
                      className={effectiveScope === t.flavor ? "active" : ""}
                      onClick={() => setScope(t.flavor)}
                    >
                      {t.label} ({t.count})
                    </button>
                  ))}
                  <button
                    type="button"
                    className={effectiveScope === "all" ? "active" : ""}
                    onClick={() => setScope("all")}
                  >
                    All ({sortedChars.length})
                  </button>
                </div>
              )}

              <div className="lf-view-toggle" role="group" aria-label="View mode">
                <button
                  type="button"
                  className={`lf-view-toggle-btn ${viewMode === "cards" ? "active" : ""}`}
                  aria-label="Rich card view"
                  title="Rich card view"
                  onClick={() => setView("cards")}
                >
                  <GridIcon />
                </button>
                <button
                  type="button"
                  className={`lf-view-toggle-btn ${viewMode === "list" ? "active" : ""}`}
                  aria-label="Simple list view"
                  title="Simple list view"
                  onClick={() => setView("list")}
                >
                  <ListIcon />
                </button>
              </div>
            </div>
          </div>

          {loading ? (
            <div className="lf-armory-empty-box">Loading your characters...</div>
          ) : visibleChars.length === 0 ? (
            <div className="lf-armory-empty-box">
              <p>
                No characters synced to{" "}
                <strong>{formatPublicHandle(authUser.battletag)}</strong> yet.
              </p>
              <p style={{ fontSize: 13, opacity: 0.8, marginTop: 4 }}>
                Click <strong>Sync Battle.net Characters</strong> above or run{" "}
                <code>LiteForgeCompanion</code> with LiteForge Desktop for live
                in-game snapshots.
              </p>
            </div>
          ) : viewMode === "list" ? (
            <table className="lf-data-table">
              <thead>
                <tr>
                  <th>Character</th>
                  <th>Class / Spec</th>
                  <th>Realm &amp; Guild</th>
                  <th>Edition</th>
                  <th style={{ textAlign: "right" }}>Level / iLvl</th>
                  <th style={{ width: 78, textAlign: "right" }}>Share</th>
                </tr>
              </thead>
              <tbody>
                {visibleChars.map((ch) => {
                  const col = wowClassColor(ch.className);
                  const relPath = buildPublicCharacterArmoryPath(
                    ch.flavor,
                    ch.realmSlug,
                    ch.name,
                  );
                  const navName =
                    ch.flavor === "forever"
                      ? ch.name.trim().toLowerCase().replace(/\s+/g, "-")
                      : ch.name;
                  return (
                    <tr
                      key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                      className="clickable"
                      onClick={(e) => {
                        if ((e.target as HTMLElement)?.closest("a, button")) return;
                        onNavigateCharacter?.(ch.flavor, ch.realmSlug, navName);
                      }}
                    >
                      <td>
                        <a
                          href={relPath}
                          onClick={(e) => {
                            if (
                              !onNavigateCharacter ||
                              e.metaKey ||
                              e.ctrlKey ||
                              e.shiftKey ||
                              e.altKey ||
                              e.button !== 0
                            ) {
                              return;
                            }
                            e.preventDefault();
                            onNavigateCharacter(ch.flavor, ch.realmSlug, navName);
                          }}
                          style={{
                            display: "inline-flex",
                            alignItems: "center",
                            gap: 8,
                            color: col,
                            fontWeight: 700,
                            textDecoration: "none",
                          }}
                        >
                          <WowIcon
                            icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                            size={22}
                            alt={ch.className}
                          />
                          <span>{ch.name}</span>
                        </a>
                      </td>
                      <td>
                        <span>
                          {ch.race} {ch.className}
                          {ch.specName ? ` · ${ch.specName}` : ""}
                        </span>
                      </td>
                      <td className="meta">
                        {ch.guildName ? `<${ch.guildName}> · ` : ""}
                        {ch.realm}
                      </td>
                      <td className="meta">
                        {GAME_FLAVORS.find((f) => f.id === ch.flavor)
                          ?.shortLabel || ch.flavor}
                      </td>
                      <td style={{ textAlign: "right", whiteSpace: "nowrap" }}>
                        <span>Lv {ch.level}</span>
                        {ch.avgItemLevel > 0 ? (
                          <span
                            className="lf-armory-ilvl-chip"
                            style={{ marginLeft: 8 }}
                          >
                            iLvl {ch.avgItemLevel}
                          </span>
                        ) : null}
                      </td>
                      <td style={{ textAlign: "right" }}>
                        <button
                          type="button"
                          className="lf-btn-ghost lf-btn-xs"
                          title="Copy Public Armory URL"
                          onClick={(e) => {
                            e.stopPropagation();
                            copyPublicUrl(relPath);
                          }}
                        >
                          Share
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : (
            <div className="lf-armory-cards-grid">
              {visibleChars.map((ch) => {
                const col = wowClassColor(ch.className);
                const relPath = buildPublicCharacterArmoryPath(
                  ch.flavor,
                  ch.realmSlug,
                  ch.name,
                );
                const navName =
                  ch.flavor === "forever"
                    ? ch.name.trim().toLowerCase().replace(/\s+/g, "-")
                    : ch.name;
                return (
                  <div
                    key={`${ch.flavor}:${ch.realmSlug}:${ch.name}`}
                    className="lf-armory-char-card"
                    style={{ borderColor: `${col}44` }}
                    onClick={(e) => {
                      if ((e.target as HTMLElement)?.closest("a, button")) return;
                      onNavigateCharacter?.(ch.flavor, ch.realmSlug, navName);
                    }}
                  >
                    <a
                      href={relPath}
                      className="lf-armory-card-main"
                      style={{ textDecoration: "none", color: "inherit", flex: 1, minWidth: 0 }}
                      onClick={(e) => {
                        if (
                          !onNavigateCharacter ||
                          e.metaKey ||
                          e.ctrlKey ||
                          e.shiftKey ||
                          e.altKey ||
                          e.button !== 0
                        ) {
                          return;
                        }
                        e.preventDefault();
                        onNavigateCharacter(ch.flavor, ch.realmSlug, navName);
                      }}
                    >
                      {ch.avatarUrl ? (
                        <img
                          src={ch.avatarUrl}
                          alt={ch.name}
                          className="lf-armory-card-avatar"
                          style={{ borderColor: col }}
                        />
                      ) : (
                        <WowIcon
                          icon={`classicon_${ch.className.toLowerCase().replace(/\s+/g, "")}`}
                          size={38}
                          alt={ch.className}
                        />
                      )}
                      <div className="lf-armory-card-meta">
                        <div className="lf-armory-card-top">
                          <strong style={{ color: col }}>{ch.name}</strong>
                          {ch.avgItemLevel > 0 ? (
                            <span className="lf-armory-ilvl-chip">
                              iLvl {ch.avgItemLevel}
                            </span>
                          ) : null}
                        </div>
                        <span>
                          Lv {ch.level} {ch.race} {ch.className}
                          {ch.specName ? ` · ${ch.specName}` : ""}
                        </span>
                        <span className="lf-armory-card-sub">
                          {ch.guildName ? `<${ch.guildName}> · ` : ""}
                          {ch.realm} ·{" "}
                          {GAME_FLAVORS.find((f) => f.id === ch.flavor)
                            ?.shortLabel || ch.flavor}
                        </span>
                      </div>
                    </a>
                    <button
                      type="button"
                      className="lf-btn-ghost lf-btn-xs"
                      title="Copy Public Armory URL"
                      onClick={(e) => {
                        e.stopPropagation();
                        copyPublicUrl(relPath);
                      }}
                    >
                      Share
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      )}
    </div>
  );
}
