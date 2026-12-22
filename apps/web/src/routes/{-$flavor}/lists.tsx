import { createFileRoute, useNavigate } from "@tanstack/react-router";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { MyListsView } from "@liteforge/ui/components/my-lists-view";
import { useWebShell } from "../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/lists")({
  head: ({ params }) => {
    const fl = getFlavorInfo(resolveRouteFlavor(params.flavor) ?? "forever");
    const title = `My Lists — ${fl.label} Codex & Auction House — LiteForge`;
    const desc = `Manage your saved ${fl.label} item lists and watchlists, then open them directly in Codex with live Auction House price trends.`;
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: MyListsRouteComponent,
});

function MyListsRouteComponent() {
  const params = Route.useParams();
  const navigate = useNavigate();
  const { activeFlavor, showToast } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? activeFlavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);

  return (
    <MyListsView
      flavor={effectiveFlavor}
      onOpenListInCodex={(listId) => {
        void navigate({
          to: "/{-$flavor}/codex",
          params: { flavor: flSlug },
          search: { list: listId },
        });
      }}
      onOpenCodexItem={(itemId, fl) => {
        void navigate({
          to: "/{-$flavor}/codex/$kind/$id",
          params: {
            flavor: flavorToSlug(fl || effectiveFlavor),
            kind: "items",
            id: String(itemId),
          },
        });
      }}
      showToast={showToast}
    />
  );
}
