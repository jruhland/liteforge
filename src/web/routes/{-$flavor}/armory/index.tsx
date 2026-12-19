import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { ArmoryView } from "../../../../shared/ArmoryView";
import { sharedClient } from "../../../../shared/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../../shared/flavors";
import { useWebShell } from "../../../shellContext";

export const Route = createFileRoute("/{-$flavor}/armory/")({
  loader: ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor);
    if (!flavor) throw notFound();
    return { flavor };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(loaderData?.flavor || "forever");
    const title = `${fl.label} Character Armory & Gear / Talent Planner — LiteForge`;
    const desc = `Browse public synced ${fl.label} character Armory profiles, inspect 19-slot equipment & enchants, or theorycraft shareable builds in the standalone Gear & 3-Tree Talent Planner.`;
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
  const navigate = useNavigate();
  const {
    activeFlavor,
    setActiveFlavor,
    webSession,
    hasBnetProfileScope,
    requestBnetProfileScope,
    setMyArmoryChars,
    setPlannerSeed,
  } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const loginUrl = sharedClient.getWebServerLoginUrl(
    `/${flavorToSlug(effectiveFlavor)}/armory`,
  );

  return (
    <ArmoryView
      flavor={effectiveFlavor}
      mode="hub"
      authUser={webSession?.user ?? null}
      hasBnetProfileScope={hasBnetProfileScope}
      onRequestSignIn={() => {
        if (typeof window !== "undefined") window.location.href = loginUrl;
      }}
      onRequestBnetProfileScope={requestBnetProfileScope}
      onCharactersSynced={(chars) => setMyArmoryChars(chars)}
      onFlavorChange={(nextFl) => {
        setActiveFlavor(nextFl);
        void navigate({
          to: "/{-$flavor}/armory",
          params: { flavor: flavorToSlug(nextFl) },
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
            kind: "item",
            id: String(itemId),
          },
        });
      }}
    />
  );
}
