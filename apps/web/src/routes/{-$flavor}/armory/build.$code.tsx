import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { ArmoryView } from "@liteforge/ui/components/armory-view";
import { formatPublicHandle, sharedClient } from "@liteforge/ui/lib/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/armory/build/$code")({
  loader: async ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor);
    if (!flavor) throw notFound();
    const code = decodeURIComponent(params.code);
    const build = await sharedClient.getArmoryBuild(code).catch(() => null);
    return { flavor, code, build };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(
      loaderData?.build?.flavor || loaderData?.flavor || "forever",
    );
    const b = loaderData?.build;
    const specBit = b?.specName
      ? `${b.specName}${b.talentSummary ? ` ${b.talentSummary}` : ""}`
      : b?.talentSummary || "";
    const ilvlBit = b?.avgItemLevel ? ` · Avg iLvl ${b.avgItemLevel}` : "";
    const title = b
      ? `${b.title} — Lv ${b.level} ${b.className}${ilvlBit} — ${fl.shortLabel} Armory Build`
      : `Shared Gear & Talent Build — ${fl.shortLabel} Armory — LiteForge`;
    const desc = b
      ? `${fl.label} gear & 3-tree talent build by ${formatPublicHandle(b.authorName)}: Level ${b.level} ${b.race} ${b.className}${specBit ? ` (${specBit})` : ""}${ilvlBit}. ${b.notes || "Inspect equipment tooltips, calculated stats, and fork in the LiteForge Armory Planner."}`
      : `Public shareable ${fl.label} gear and talent planner build on LiteForge.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: ArmoryBuildRouteComponent,
});

function ArmoryBuildRouteComponent() {
  const { flavor, code, build } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, setPlannerSeed } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;

  return (
    <ArmoryView
      flavor={effectiveFlavor}
      mode="build"
      initialBuild={build}
      buildCode={code}
      authUser={webSession?.user ?? null}
      onNavigateHub={(fl) => {
        void navigate({
          to: "/{-$flavor}/armory",
          params: { flavor: flavorToSlug(fl) },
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
