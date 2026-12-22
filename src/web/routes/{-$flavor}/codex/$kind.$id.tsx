import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { CodexView } from "../../../../shared/CodexView";
import { flavorToSlug } from "../../../../shared/flavors";
import { buildCodexOgMeta, loadCodexEntityData } from "../../../codexLoader";
import { useWebShell } from "../../../shellContext";

export const Route = createFileRoute("/{-$flavor}/codex/$kind/$id")({
  loader: ({ params }) =>
    loadCodexEntityData(params.flavor, params.kind, params.id),
  head: ({ loaderData }) => buildCodexOgMeta(loaderData),
  component: CodexEntityRouteComponent,
});

function CodexEntityRouteComponent() {
  const { flavor, entity, codex } = Route.useLoaderData();
  const navigate = useNavigate();
  const { webSession, focusGlobalSearch, showToast } = useWebShell();
  const flSlug = flavorToSlug(flavor);

  return (
    <CodexView
      defaultFlavor={flavor}
      initialData={codex}
      useGlobalSearchBar
      onFocusGlobalSearch={focusGlobalSearch}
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
