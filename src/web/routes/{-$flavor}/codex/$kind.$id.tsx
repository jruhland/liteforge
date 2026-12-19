import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { CodexView } from "../../../../shared/CodexView";
import { flavorToSlug } from "../../../../shared/flavors";
import { loadCodexEntityData } from "../../../codexLoader";
import { useWebShell } from "../../../shellContext";

export const Route = createFileRoute("/{-$flavor}/codex/$kind/$id")({
  loader: ({ params }) =>
    loadCodexEntityData(params.flavor, params.kind, params.id),
  head: ({ loaderData }) => {
    const title = loaderData?.seoTitle || "LiteForge Codex";
    const desc =
      loaderData?.seoDesc ||
      "Open crowdsourced World of Warcraft Codex database.";
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
      ],
    };
  },
  component: CodexEntityRouteComponent,
});

function CodexEntityRouteComponent() {
  const { flavor, entity, codex } = Route.useLoaderData();
  const navigate = useNavigate();
  const { webSession, showToast } = useWebShell();
  const flSlug = flavorToSlug(flavor);

  return (
    <CodexView
      defaultFlavor={flavor}
      initialData={codex}
      authUser={webSession?.user ?? null}
      selectedEntity={entity}
      onSelectEntity={(ent) => {
        if (!ent) {
          void navigate({
            to: "/{-$flavor}/codex",
            params: { flavor: flSlug },
          });
        } else {
          void navigate({
            to: "/{-$flavor}/codex/$kind/$id",
            params: {
              flavor: flSlug,
              kind: ent.kind,
              id: String(ent.id),
            },
          });
        }
      }}
      onJumpToMarket={(itemName, itemId) => {
        void navigate({
          to: "/{-$flavor}/market",
          params: { flavor: flSlug },
          search: {
            q: itemName,
            ...(itemId ? { item: itemId } : {}),
          },
        });
      }}
      showToast={showToast}
    />
  );
}
