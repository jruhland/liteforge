import { createFileRoute } from "@tanstack/react-router";
import { resolveApiBase } from "@liteforge/ui/lib/client";
import {
  DownloadsPageView,
  type LatestDownloadsPayload,
} from "@liteforge/ui/components/downloads-page-view";
import { buildOgMeta } from "../lib/og";
import { useWebShell } from "../contexts/shell-context";

export const Route = createFileRoute("/downloads")({
  loader: async () => {
    try {
      const r = await fetch(`${resolveApiBase()}/api/v1/downloads/latest`);
      if (!r.ok) return { downloads: null as LatestDownloadsPayload | null };
      const downloads = (await r.json()) as LatestDownloadsPayload;
      return { downloads };
    } catch {
      return { downloads: null as LatestDownloadsPayload | null };
    }
  },
  head: ({ loaderData }) => {
    const ver = loaderData?.downloads?.latestVersion;
    return buildOgMeta({
      title: `Download LiteForge Desktop${ver ? ` v${ver}` : ""} — Windows, macOS & Linux`,
      description:
        "Download LiteForge Desktop for Windows, macOS (Apple Silicon & Intel), and Linux. Fast WoW addon manager with bundled LiteForge Companion suite, live Auction House & Combat Log sync, and Cloud WTF backups.",
      siteName: "LiteForge Downloads",
      badge: ver ? `v${ver}` : "LATEST",
      subtitle: "Windows · macOS · Linux",
      lines: [
        "Auto-detects your OS for 1-click latest download",
        "Bundled LiteForge Companion addon suite",
        "Supports WoW Forever, Classic Era, TBC, MoP & Retail",
      ],
    });
  },
  component: DownloadsRouteComponent,
});

function DownloadsRouteComponent() {
  const { downloads } = Route.useLoaderData();
  const { showToast } = useWebShell();
  return <DownloadsPageView initialData={downloads} showToast={showToast} />;
}
