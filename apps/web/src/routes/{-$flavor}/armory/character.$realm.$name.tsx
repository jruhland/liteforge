import { createFileRoute, notFound, useNavigate } from "@tanstack/react-router";
import { ArmoryView } from "@liteforge/ui/components/armory-view";
import { sharedClient } from "@liteforge/ui/lib/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { useWebShell } from "../../../contexts/shell-context";

export const Route = createFileRoute(
  "/{-$flavor}/armory/character/$realm/$name",
)({
  loader: async ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor);
    if (!flavor) throw notFound();
    const realm = decodeURIComponent(params.realm);
    const name = decodeURIComponent(params.name);
    const character = await sharedClient
      .getArmoryCharacter(realm, name, flavor)
      .catch(() => null);
    return { flavor, realm, name, character };
  },
  head: ({ loaderData }) => {
    const fl = getFlavorInfo(
      loaderData?.character?.flavor || loaderData?.flavor || "forever",
    );
    const ch = loaderData?.character;
    const name = ch?.name || loaderData?.name || "Character";
    const realm = ch?.realm || loaderData?.realm || fl.shortLabel;
    const specBit = ch?.specName
      ? `${ch.specName}${ch.talentSummary ? ` ${ch.talentSummary}` : ""}`
      : ch?.talentSummary || "";
    const ilvlBit = ch?.avgItemLevel ? ` · iLvl ${ch.avgItemLevel}` : "";
    const title = ch
      ? `${ch.name} (${ch.realm}) — Lv ${ch.level} ${ch.race} ${ch.className}${ilvlBit} — ${fl.shortLabel} Armory`
      : `${name} (${realm}) — ${fl.shortLabel} Character Armory — LiteForge`;
    const desc = ch
      ? `Public ${fl.label} Armory profile for ${ch.name}${ch.guildName ? ` <${ch.guildName}>` : ""} on ${ch.realm}: Level ${ch.level} ${ch.race} ${ch.className}${specBit ? ` (${specBit})` : ""}${ilvlBit}. Inspect 19-slot equipped gear, enchants, stats, professions, and 3-tree talents.`
      : `Public ${fl.label} Character Armory profile for ${name} on ${realm}.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: ArmoryCharacterRouteComponent,
});

function ArmoryCharacterRouteComponent() {
  const { flavor, realm, name, character } = Route.useLoaderData();
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, webSession, setPlannerSeed } = useWebShell();

  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;

  return (
    <ArmoryView
      flavor={effectiveFlavor}
      mode="character"
      initialCharacter={character}
      characterRealm={realm}
      characterName={name}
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
      onNavigateCharacterLogs={(fl, charRealm, charName) => {
        void navigate({
          to: "/{-$flavor}/logs/character/$realm/$name",
          params: {
            flavor: flavorToSlug(fl),
            realm: charRealm,
            name: charName,
          },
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
