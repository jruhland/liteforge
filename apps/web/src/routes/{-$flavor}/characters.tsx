import { createFileRoute, useNavigate } from "@tanstack/react-router";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import {
  MyCharactersView,
  type ArmoryDisplayView,
} from "@liteforge/ui/components/my-characters-view";
import { sanitizeSearchText } from "@liteforge/ui/lib/safe-url";
import { useWebShell } from "../../contexts/shell-context";

interface MyCharactersSearch {
  edition?: string;
  view?: ArmoryDisplayView;
}

export const Route = createFileRoute("/{-$flavor}/characters")({
  validateSearch: (search: Record<string, unknown>): MyCharactersSearch => {
    const edition = sanitizeSearchText(search.edition, 24).toLowerCase();
    const rawView = sanitizeSearchText(search.view, 12).toLowerCase();
    return {
      ...(edition ? { edition } : {}),
      ...(rawView === "list" || rawView === "cards"
        ? { view: rawView as ArmoryDisplayView }
        : {}),
    };
  },
  head: ({ params }) => {
    const fl = getFlavorInfo(resolveRouteFlavor(params.flavor) ?? "forever");
    const title = `My Characters — ${fl.label} Armory — LiteForge`;
    const desc = `View and sync your World of Warcraft characters from Battle.net and LiteForge Companion across all editions.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: MyCharactersRouteComponent,
});

function MyCharactersRouteComponent() {
  const params = Route.useParams();
  const search = Route.useSearch();
  const navigate = useNavigate();
  const {
    activeFlavor,
    webSession,
    myArmoryChars,
    setMyArmoryChars,
    requestSignIn,
    hasBnetProfileScope,
    requestBnetProfileScope,
    setPlannerSeed,
    showToast,
  } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <MyCharactersView
      flavor={effectiveFlavor}
      authUser={webSession?.user ?? null}
      hasBnetProfileScope={hasBnetProfileScope}
      initialCharacters={myArmoryChars}
      editionFilter={search.edition || "all"}
      viewMode={search.view || "cards"}
      onEditionChange={(next) => {
        void navigate({
          to: "/{-$flavor}/characters",
          params: { flavor: flSlug },
          search: {
            ...search,
            edition: next && next !== "all" ? next : undefined,
          },
          replace: true,
        });
      }}
      onViewModeChange={(next) => {
        void navigate({
          to: "/{-$flavor}/characters",
          params: { flavor: flSlug },
          search: {
            ...search,
            view: next === "list" ? "list" : undefined,
          },
          replace: true,
        });
      }}
      onRequestSignIn={requestSignIn}
      onRequestBnetProfileScope={requestBnetProfileScope}
      onCharactersSynced={(chars) => setMyArmoryChars(chars)}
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
      onNavigatePlanner={(fl) => {
        setPlannerSeed(null);
        void navigate({
          to: "/{-$flavor}/armory/planner",
          params: { flavor: flavorToSlug(fl) },
        });
      }}
      showToast={showToast}
    />
  );
}
