import { createFileRoute, redirect, useNavigate } from "@tanstack/react-router";
import { CodexView } from "@liteforge/ui/components/codex-view";
import {
  codexKindToUrlSegment,
  flavorToSlug,
  normalizeCodexKindParam,
  resolveRouteFlavor,
} from "@liteforge/ui/lib/flavors";
import { buildCodexOgMeta, loadCodexEntityData } from "../../lib/codex-loader";
import { useWebShell } from "../../contexts/shell-context";

export const Route = createFileRoute("/{-$flavor}/$kind/$id")({
  beforeLoad: ({ params }) => {
    const normKind = normalizeCodexKindParam(params.kind);
    const fl = resolveRouteFlavor(params.flavor);
    if (normKind && fl) {
      throw redirect({
        to: "/{-$flavor}/codex/$kind/$id",
        params: {
          flavor: flavorToSlug(fl),
          kind: codexKindToUrlSegment(normKind),
          id: params.id,
        },
        replace: true,
      });
    }
  },
  loader: ({ params }) =>
    loadCodexEntityData(params.flavor, params.kind, params.id),
  head: ({ loaderData }) => buildCodexOgMeta(loaderData),
  component: ShortCodexEntityRouteComponent,
});

function ShortCodexEntityRouteComponent() {
  const { flavor, entity, codex } = Route.useLoaderData();
  const navigate = useNavigate();
  const { activeRegion, webSession, focusGlobalSearch, showToast } =
    useWebShell();
  const flSlug = flavorToSlug(flavor);

  return (
    <CodexView
      defaultFlavor={flavor}
      initialData={codex}
      activeRegion={activeRegion}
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
              kind: codexKindToUrlSegment(ent.kind),
              id: String(ent.id),
            },
          });
        }
      }}
      showToast={showToast}
    />
  );
}
