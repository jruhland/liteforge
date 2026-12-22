import { useQuery } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";
import { resolveApiBase, webAuthHeaders } from "@liteforge/ui/lib/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import {
  WebGuildHubView,
  type GuildHubPayload,
} from "@liteforge/ui/components/web-guild-hub-view";
import { buildOgMeta } from "../../lib/og";

async function fetchGuildHub(slug: string, flavor: string): Promise<GuildHubPayload | null> {
  const apiBase = resolveApiBase();
  const res = await fetch(
    `${apiBase}/api/v1/guilds/${encodeURIComponent(slug)}/hub?flavor=${encodeURIComponent(flavor)}`,
    { headers: webAuthHeaders(), credentials: "include" },
  ).catch(() => null);
  if (!res || !res.ok) return null;
  return (await res.json()) as GuildHubPayload;
}

export const Route = createFileRoute("/{-$flavor}/guild/$slug")({
  head: ({ params }) => {
    const flLabel = getFlavorInfo(resolveRouteFlavor(params.flavor) ?? "forever").label;
    const readableName = decodeURIComponent(params.slug).replace(/-/g, " ");
    return buildOgMeta({
      title: `${readableName} — ${flLabel} Guild Hub — LiteForge`,
      description: `Public ${flLabel} guild profile, roster, recruitment, boss kill progression, and raid logs for ${readableName}.`,
      siteName: "LiteForge Guilds",
      badge: `${flLabel} GUILD`,
      subtitle: readableName,
      lines: [
        "Public roster & Armory links",
        "Boss kill progression & raid logs",
      ],
    });
  },
  component: GuildHubRouteComponent,
});

function GuildHubRouteComponent() {
  const params = Route.useParams();
  const flavor = resolveRouteFlavor(params.flavor) ?? "forever";
  const navigate = useNavigate();
  const flSlug = flavorToSlug(flavor);

  const { data, isLoading } = useQuery({
    queryKey: ["guild", "hub", flavor, params.slug],
    queryFn: () => fetchGuildHub(params.slug, flavor),
    staleTime: 60_000,
  });

  if (isLoading && !data) {
    return (
      <div className="lf-atlas-shell" aria-busy="true">
        <div className="lf-section-card" style={{ padding: 24 }}>
          <div className="meta">Loading guild profile…</div>
        </div>
      </div>
    );
  }

  if (!data) {
    return (
      <div className="lf-atlas-shell">
        <div className="lf-section-card" style={{ padding: 24 }}>
          <h2 style={{ marginTop: 0 }}>Guild Not Found</h2>
          <p className="meta">
            This guild profile does not exist for {getFlavorInfo(flavor).label}.
          </p>
          <a href={`/${flSlug}/guilds`} className="lf-btn-primary" style={{ textDecoration: "none", display: "inline-flex" }}>
            ← Back to Guild Rankings
          </a>
        </div>
      </div>
    );
  }

  return (
    <WebGuildHubView
      data={data}
      onBackToRankings={() => {
        void navigate({
          to: "/{-$flavor}/guilds",
          params: { flavor: flSlug },
        });
      }}
      onOpenReport={(code, fightId) => {
        if (fightId) {
          void navigate({
            to: "/{-$flavor}/logs/report/$code/$fight",
            params: { flavor: flSlug, code, fight: String(fightId) },
          });
        } else {
          void navigate({
            to: "/{-$flavor}/logs/report/$code",
            params: { flavor: flSlug, code },
          });
        }
      }}
      onOpenPacks={() => {
        void navigate({
          to: "/{-$flavor}/packs",
          params: { flavor: flSlug },
        });
      }}
    />
  );
}
