import { createFileRoute, Link } from "@tanstack/react-router";
import { DownloadIcon, PackageIcon } from "@liteforge/ui/components/icons";
import { resolveApiBase } from "@liteforge/ui/lib/client";
import { flavorToSlug, getFlavorInfo, resolveRouteFlavor } from "@liteforge/ui/lib/flavors";
import { safeExternalHref, sanitizeClientHtml } from "@liteforge/ui/lib/safe-url";
import { buildOgMeta } from "../../lib/og";
import { useWebShell } from "../../contexts/shell-context";

interface ModDetailPayload {
  id: number;
  name: string;
  summary: string;
  author: string;
  downloadCount: number;
  thumbnailUrl?: string;
  categories: string[];
  descriptionHtml?: string;
  screenshots?: Array<{ title: string; url: string; thumbnailUrl: string }>;
  files?: Array<{
    fileId: number;
    displayName: string;
    fileName: string;
    fileDate: string;
    mirrored: boolean;
  }>;
}

function fmtDl(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
  return n > 0 ? String(n) : "Community";
}

export const Route = createFileRoute("/{-$flavor}/addons/$id")({
  loader: async ({ params }) => {
    const flavor = resolveRouteFlavor(params.flavor) ?? "forever";
    const apiBase = resolveApiBase();
    const numericId = Number(params.id);
    if (!Number.isFinite(numericId) || numericId <= 0) {
      return { flavor, id: params.id, detail: null as ModDetailPayload | null };
    }
    const [modJson, projJson] = await Promise.all([
      fetch(`${apiBase}/api/v1/cf/mods/${numericId}`)
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null),
      fetch(`${apiBase}/api/v1/cf/mods/${numericId}/project`)
        .then((r) => (r.ok ? r.json() : null))
        .catch(() => null),
    ]);
    const data = modJson?.data ?? modJson;
    if (!data?.name && !projJson?.descriptionHtml) {
      return { flavor, id: params.id, detail: null as ModDetailPayload | null };
    }
    const detail: ModDetailPayload = {
      id: numericId,
      name: data?.name || `Addon #${numericId}`,
      summary: data?.summary || "",
      author: data?.authors?.[0]?.name || "Author",
      downloadCount: Math.max(0, Number(data?.downloadCount || 0)),
      thumbnailUrl: data?.logo?.thumbnailUrl || undefined,
      categories: Array.isArray(data?.categories)
        ? data.categories.slice(0, 4).map((c: { name?: string }) => c.name || "").filter(Boolean)
        : [],
      descriptionHtml: projJson?.descriptionHtml || "",
      screenshots: Array.isArray(projJson?.screenshots) ? projJson.screenshots : [],
      files: Array.isArray(projJson?.files) ? projJson.files : [],
    };
    return { flavor, id: params.id, detail };
  },
  head: ({ loaderData }) => {
    const flLabel = getFlavorInfo(loaderData?.flavor || "forever").label;
    const d = loaderData?.detail;
    return buildOgMeta({
      title: d ? `${d.name} (${flLabel}) — LiteForge Addons` : `Addon Detail — LiteForge`,
      description: d?.summary || `Inspect and install ${flLabel} World of Warcraft addons via LiteForge.`,
      siteName: "LiteForge Addons",
      badge: `${flLabel} ADDON`,
      subtitle: d ? `by ${d.author} · ${fmtDl(d.downloadCount)} installs` : "Cached Addon Mirror",
      lines: d?.categories?.length ? d.categories.map((c) => `#${c}`) : ["1-click LiteForge Desktop install"],
    });
  },
  component: AddonDetailRouteComponent,
});

function AddonDetailRouteComponent() {
  const { flavor, id, detail } = Route.useLoaderData();
  const params = Route.useParams();
  const { activeFlavor } = useWebShell();
  const effectiveFlavor = params.flavor
    ? (resolveRouteFlavor(params.flavor) ?? flavor)
    : activeFlavor;
  const flSlug = flavorToSlug(effectiveFlavor);
  const apiBase = resolveApiBase();

  return (
    <div className="lf-codex-wrap">
      <div className="stage-body lf-codex-body" style={{ paddingTop: 22 }}>
        <div className="lf-section-card" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
          <div className="lf-guides-row-head" style={{ flexWrap: "wrap", gap: 8 }}>
            <Link
              to="/{-$flavor}/addons"
              params={{ flavor: flSlug }}
              preload="intent"
              className="lf-mini-btn"
              style={{ textDecoration: "none" }}
            >
              ← Back to Addons
            </Link>
            {detail && (
              <a
                href={`liteforge://install?addonId=${detail.id}`}
                className="lf-mini-btn active"
                style={{ textDecoration: "none" }}
              >
                <DownloadIcon />
                <span>Install in LiteForge</span>
              </a>
            )}
          </div>

          {!detail ? (
            <div className="empty-state" style={{ padding: "36px 0" }}>
              <PackageIcon />
              <p>Addon #{id} wasn&apos;t found in the mirror cache yet.</p>
            </div>
          ) : (
            <>
              <div style={{ display: "flex", gap: 14, alignItems: "center" }}>
                {detail.thumbnailUrl ? (
                  <img
                    src={detail.thumbnailUrl}
                    alt=""
                    style={{ width: 60, height: 60, borderRadius: 11, objectFit: "cover", background: "#181b28" }}
                  />
                ) : (
                  <div
                    style={{
                      width: 60,
                      height: 60,
                      borderRadius: 11,
                      background: "rgba(129, 140, 248, 0.14)",
                      border: "1px solid rgba(129, 140, 248, 0.3)",
                      display: "grid",
                      placeItems: "center",
                      color: "#c7d2fe",
                    }}
                  >
                    <PackageIcon />
                  </div>
                )}
                <div>
                  <h1 style={{ margin: 0, fontSize: "1.45rem" }}>{detail.name}</h1>
                  <div className="meta" style={{ marginTop: 3 }}>
                    by <strong>{detail.author}</strong> · {fmtDl(detail.downloadCount)}
                    {detail.downloadCount > 0 ? " installs" : ""}
                  </div>
                </div>
              </div>

              {detail.summary && (
                <p style={{ margin: 0, color: "var(--text-secondary)", fontSize: "0.95rem", lineHeight: 1.55 }}>
                  {detail.summary}
                </p>
              )}

              {detail.categories.length > 0 && (
                <div className="lf-badge-wrap">
                  {detail.categories.map((cat) => (
                    <span key={cat} className="meta" style={{ fontSize: 11.5 }}>
                      #{cat}
                    </span>
                  ))}
                </div>
              )}

              {detail.screenshots && detail.screenshots.length > 0 && (
                <div style={{ display: "flex", gap: 10, overflowX: "auto", paddingBottom: 4 }}>
                  {detail.screenshots.map((sc, i) => {
                    const href = safeExternalHref(sc.url || sc.thumbnailUrl);
                    const imgSrc = safeExternalHref(sc.thumbnailUrl || sc.url);
                    if (!href || !imgSrc) return null;
                    return (
                      <a
                        key={`${sc.url}:${i}`}
                        href={href}
                        target="_blank"
                        rel="noopener noreferrer"
                        style={{ flexShrink: 0 }}
                      >
                        <img
                          src={imgSrc}
                          alt={sc.title || detail.name}
                          loading="lazy"
                          style={{ height: 120, borderRadius: 8, border: "1px solid var(--border)" }}
                        />
                      </a>
                    );
                  })}
                </div>
              )}

              {detail.descriptionHtml && (
                <div
                  style={{
                    padding: "16px 18px",
                    borderRadius: 10,
                    background: "rgba(15, 23, 42, 0.45)",
                    border: "1px solid var(--border)",
                    fontSize: "0.92rem",
                    lineHeight: 1.62,
                    overflowX: "auto",
                  }}
                  dangerouslySetInnerHTML={{
                    __html: sanitizeClientHtml(detail.descriptionHtml),
                  }}
                />
              )}

              {detail.files && detail.files.length > 0 && (
                <div>
                  <h3 style={{ margin: "4px 0 8px", fontSize: "1rem" }}>Cached Releases</h3>
                  <table className="lf-data-table">
                    <thead>
                      <tr>
                        <th>File</th>
                        <th>Date</th>
                        <th>Status</th>
                      </tr>
                    </thead>
                    <tbody>
                      {detail.files.map((f) => (
                        <tr key={f.fileId}>
                          <td>
                            <a
                              href={`${apiBase}/api/v1/cf/mods/${detail.id}/files/${f.fileId}/download`}
                              className="lf-text-link"
                            >
                              {f.displayName || f.fileName}
                            </a>
                          </td>
                          <td className="meta">{f.fileDate || "—"}</td>
                          <td className="meta">{f.mirrored ? "Cached" : "Proxy on demand"}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
