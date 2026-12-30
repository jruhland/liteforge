export interface OgMetaInput {
  title: string;
  description: string;
  siteName?: string;
  themeColor?: string;
  /** Explicit image URL (e.g. `/api/v1/og/codex/forever/item/19019.png`). When omitted, auto-generates a generic card via `/api/v1/og/card.png`. */
  imageUrl?: string;
  /** Optional generic card details when `imageUrl` is not explicitly provided. */
  badge?: string;
  subtitle?: string;
  lines?: string[];
}

const DEFAULT_ORIGIN = "https://lite-forge.app";

export function buildGenericOgCardUrl(input: {
  title: string;
  subtitle?: string;
  badge?: string;
  accent?: string;
  lines?: string[];
}): string {
  const params = new URLSearchParams();
  params.set("title", input.title.slice(0, 80));
  if (input.subtitle) params.set("subtitle", input.subtitle.slice(0, 120));
  if (input.badge) params.set("badge", input.badge.slice(0, 40));
  if (input.accent) params.set("accent", input.accent);
  if (input.lines && input.lines.length > 0) {
    params.set(
      "lines",
      input.lines
        .map((l) => l.trim())
        .filter(Boolean)
        .slice(0, 8)
        .join("|")
        .slice(0, 480),
    );
  }
  return `${DEFAULT_ORIGIN}/api/v1/og/card.png?${params.toString()}`;
}

export function buildCodexOgCardUrl(
  flavor: string,
  kind: string,
  id: number,
): string {
  return `${DEFAULT_ORIGIN}/api/v1/og/codex/${encodeURIComponent(flavor)}/${encodeURIComponent(kind)}/${encodeURIComponent(String(id))}.png`;
}

/**
 * Single abstracted OpenGraph + Twitter/Slack/Discord rich preview builder.
 * Every route can call this to automatically emit a 1200x630 PNG tooltip card.
 */
export function buildOgMeta(input: OgMetaInput) {
  const title = input.title.trim() || "LiteForge";
  const description =
    input.description.trim() ||
    "World of Warcraft Codex, Guides, Maps & Raid Logs.";
  const themeColor = input.themeColor || "#c59b45";
  const imageUrl =
    input.imageUrl ||
    buildGenericOgCardUrl({
      title,
      subtitle: input.subtitle,
      badge: input.badge || input.siteName || "LITEFORGE",
      accent: themeColor,
      lines: input.lines,
    });

  return {
    meta: [
      { title },
      { name: "description", content: description },
      { property: "og:type", content: "website" },
      { property: "og:site_name", content: input.siteName || "LiteForge" },
      { property: "og:title", content: title },
      { property: "og:description", content: description },
      { property: "og:image", content: imageUrl },
      { property: "og:image:type", content: "image/png" },
      { property: "og:image:width", content: "1200" },
      { property: "og:image:height", content: "630" },
      { property: "og:image:alt", content: title },
      { name: "twitter:card", content: "summary_large_image" },
      { name: "twitter:title", content: title },
      { name: "twitter:description", content: description },
      { name: "twitter:image", content: imageUrl },
      { name: "theme-color", content: themeColor },
    ],
  };
}
