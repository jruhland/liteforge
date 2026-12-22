import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { ArmoryView } from "@liteforge/ui/components/armory-view";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { useWebShell } from "../../../contexts/shell-context";

interface ArmorySearchParams {
  q?: string;
  class?: string;
  view?: "cards" | "list";
}

export const Route = createFileRoute("/{-$flavor}/armory/")({
  validateSearch: (search: Record<string, unknown>): ArmorySearchParams => {
    const q = sanitizeSearchText(search.q, 80);
    const cls = sanitizeSearchText(search.class, 24);
    const rawView = sanitizeSearchText(search.view, 12).toLowerCase();
    return {
      ...(q ? { q } : {}),
      ...(cls ? { class: cls } : {}),
      ...(rawView === "list" || rawView === "cards"
        ? { view: rawView as "cards" | "list" }
        : {}),
    };
  },
  loader: ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor);
    if (!flavor) throw notFound();
    return { flavor };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const title = `${fl.label} Character Armory Search — LiteForge`;
    const desc = `Search live synced ${fl.label} character Armory profiles, inspect 19-slot equipment & enchants, or theorycraft shareable builds in the Gear & 3-Tree Talent Planner.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: ArmoryIndexRouteComponent,
});

function ArmoryIndexRouteComponent() {
  const { flavor } = Route.useLoaderData();
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const {
    activeFlavor,
    setActiveFlavor,
    webSession,
    requestSignIn,
    hasBnetProfileScope,
    requestBnetProfileScope,
    setMyArmoryChars,
    setPlannerSeed,
  } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <ArmoryView
      flavor={effectiveFlavor}
      mode="hub"
      initialQuery={search.q ?? ""}
      initialClassFilter={search.class ?? ""}
      viewMode={search.view ?? "cards"}
      onHubFilterChange={({ q, className, view }) => {
        const trimmedQ = (q ?? "").trim();
        void navigate({
          to: "/{-$flavor}/armory",
          params: { flavor: flSlug },
          search: {
            ...(trimmedQ ? { q: trimmedQ } : {}),
            ...(className ? { class: className } : {}),
            ...(view === "list" ? { view: "list" } : {}),
          },
          replace: true,
        });
      }}
      authUser={webSession?.user ?? null}
      hasBnetProfileScope={hasBnetProfileScope}
      onRequestSignIn={requestSignIn}
      onRequestBnetProfileScope={requestBnetProfileScope}
      onCharactersSynced={(chars) => setMyArmoryChars(chars)}
      onFlavorChange={(nextFl) => {
        setActiveFlavor(nextFl);
        void navigate({
          to: "/{-$flavor}/armory",
          params: { flavor: flavorToSlug(nextFl) },
        });
      }}
      onNavigateMyCharacters={(fl) => {
        void navigate({
          to: "/{-$flavor}/characters",
          params: { flavor: flavorToSlug(fl) },
        });
      }}
      onNavigateCharacter={(fl, realmSlug, name) => {
        void navigate({
          to: "/{-$flavor}/armory/character/$realm/$name",
          params: {
            flavor: flavorToSlug(fl),
            realm: realmSlug,
            name,
          },
        });
      }}
      onNavigateBuild={(fl, code) => {
        void navigate({
          to: "/{-$flavor}/armory/build/$code",
          params: {
            flavor: flavorToSlug(fl),
            code,
          },
        });
      }}
      onNavigatePlanner={(fl, seed) => {
        setPlannerSeed(seed ?? null);
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flavorToSlug(fl) },
        });
      }}
      onNavigateCodexItem={(fl, itemId) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flavorToSlug(fl),
            kind: "items",
            id: String(itemId),
          },
        });
      }}
    />
  );
}
