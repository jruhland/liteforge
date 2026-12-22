const UPSTREAM_GH_PAGES = "https://jruhland.github.io/liteforge";
const UPSTREAM_GH_REPO = "https://github.com/jruhland/liteforge";
const UPSTREAM_GH_API =
  "https://api.github.com/repos/jruhland/liteforge/releases?per_page=10";
const PUBLIC_DOWNLOADS_PAGE = "https://lite-forge.app/downloads";

interface GhAsset {
  name: string;
  browser_download_url: string;
}

interface GhRelease {
  tag_name: string;
  draft: boolean;
  prerelease: boolean;
  assets?: GhAsset[];
}

export function classifyReleaseAsset(name: string): string | null {
  const low = name.toLowerCase();
  if (low.endsWith(".sig") || low.endsWith(".json") || low.endsWith(".tar.gz")) {
    return null;
  }
  if (low === "liteforgecompanion.zip") return "companion";
  if (low.endsWith("-setup.exe") || low.endsWith(".exe")) return "windows";
  if (low.endsWith(".msi")) return "windows-msi";
  if (low.endsWith(".dmg")) {
    return low.includes("aarch64") || low.includes("arm64")
      ? "macos-arm64"
      : "macos-x64";
  }
  if (low.endsWith(".deb")) return "linux-deb";
  if (low.endsWith(".appimage")) return "linux-appimage";
  return null;
}

export function normalizePlatformAlias(raw: string): string | null {
  switch (raw.trim().toLowerCase()) {
    case "windows":
    case "win":
    case "exe":
      return "windows";
    case "windows-msi":
    case "msi":
      return "windows-msi";
    case "macos-arm64":
    case "mac-arm64":
    case "macos":
    case "mac":
      return "macos-arm64";
    case "macos-x64":
    case "mac-intel":
    case "macos-intel":
      return "macos-x64";
    case "linux-deb":
    case "deb":
    case "linux":
      return "linux-deb";
    case "linux-appimage":
    case "appimage":
      return "linux-appimage";
    case "companion":
    case "addon":
      return "companion";
    default:
      return null;
  }
}

export function resolveUpstreamPath(pathname: string): {
  kind: "redirect" | "proxy" | "latest-platform" | "not-found";
  target?: string;
  platform?: string;
  cacheTtl?: number;
} {
  const clean = pathname.replace(/\/{2,}/g, "/");
  if (clean === "/" || clean === "") {
    return { kind: "redirect", target: PUBLIC_DOWNLOADS_PAGE };
  }

  // APT repository: /apt/* -> gh-pages /apt/*
  if (clean === "/apt") {
    return { kind: "redirect", target: "https://downloads.lite-forge.app/apt/" };
  }
  if (clean.startsWith("/apt/")) {
    const rest = clean.slice("/apt/".length);
    if (!rest || rest.includes("..")) return { kind: "not-found" };
    const isDeb = rest.endsWith(".deb");
    return {
      kind: "proxy",
      target: `${UPSTREAM_GH_PAGES}/apt/${rest}`,
      cacheTtl: isDeb ? 86400 : 300,
    };
  }

  // Latest release direct asset filename: /latest/download/<file>
  if (clean.startsWith("/latest/download/")) {
    const file = clean.slice("/latest/download/".length);
    if (!file || file.includes("/") || file.includes("..")) {
      return { kind: "not-found" };
    }
    return {
      kind: "proxy",
      target: `${UPSTREAM_GH_REPO}/releases/latest/download/${encodeURIComponent(file)}`,
      cacheTtl: 180,
    };
  }

  // Latest release by platform alias: /latest/<platform>
  if (clean.startsWith("/latest/")) {
    const rawPlatform = clean.slice("/latest/".length).replace(/\/$/, "");
    const platform = normalizePlatformAlias(rawPlatform);
    if (!platform) return { kind: "not-found" };
    return { kind: "latest-platform", platform };
  }

  // Versioned release asset: /v<semver>/<file>
  const verMatch = clean.match(/^\/(v[0-9A-Za-z._-]+)\/([^/]+)$/);
  if (verMatch) {
    const [, tag, file] = verMatch;
    if (file.includes("..")) return { kind: "not-found" };
    return {
      kind: "proxy",
      target: `${UPSTREAM_GH_REPO}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(file)}`,
      cacheTtl: 86400,
    };
  }

  return { kind: "not-found" };
}

function buildProxiedResponse(
  upstream: Response,
  cacheControl: string,
  fileName?: string,
): Response {
  const headers = new Headers();
  for (const key of [
    "content-type",
    "content-length",
    "etag",
    "last-modified",
    "accept-ranges",
    "content-range",
  ]) {
    const val = upstream.headers.get(key);
    if (val) headers.set(key, val);
  }
  if (fileName) {
    headers.set("content-disposition", `attachment; filename="${fileName}"`);
  }
  headers.set("cache-control", cacheControl);
  headers.set("x-content-type-options", "nosniff");
  return new Response(upstream.body, {
    status: upstream.status,
    statusText: upstream.statusText,
    headers,
  });
}

async function fetchLatestAssetForPlatform(
  platform: string,
): Promise<{ url: string; fileName: string } | null> {
  const resp = await fetch(UPSTREAM_GH_API, {
    headers: {
      "User-Agent": "LiteForge-Downloads/1.0",
      Accept: "application/vnd.github+json",
    },
    cf: { cacheEverything: true, cacheTtl: 180 },
  } as RequestInit);
  if (!resp.ok) return null;
  const releases = (await resp.json()) as GhRelease[];
  const fallbacks: Record<string, string[]> = {
    windows: ["windows", "windows-msi"],
    "windows-msi": ["windows-msi", "windows"],
    "macos-arm64": ["macos-arm64", "macos-x64"],
    "macos-x64": ["macos-x64", "macos-arm64"],
    "linux-deb": ["linux-deb", "linux-appimage"],
    "linux-appimage": ["linux-appimage", "linux-deb"],
    companion: ["companion"],
  };
  const wanted = fallbacks[platform] ?? [platform];
  for (const targetKind of wanted) {
    for (const rel of releases) {
      if (rel.draft || rel.prerelease) continue;
      for (const asset of rel.assets ?? []) {
        if (classifyReleaseAsset(asset.name) === targetKind) {
          return { url: asset.browser_download_url, fileName: asset.name };
        }
      }
    }
  }
  return null;
}

export default {
  async fetch(request: Request): Promise<Response> {
    if (request.method !== "GET" && request.method !== "HEAD") {
      return new Response("Method Not Allowed", { status: 405 });
    }

    const url = new URL(request.url);
    const route = resolveUpstreamPath(url.pathname);

    if (route.kind === "redirect" && route.target) {
      return Response.redirect(route.target, 302);
    }

    if (route.kind === "proxy" && route.target) {
      const upstream = await fetch(route.target, {
        method: request.method,
        redirect: "follow",
        headers: {
          "User-Agent": "LiteForge-Downloads/1.0",
          ...(request.headers.get("range")
            ? { Range: request.headers.get("range")! }
            : {}),
        },
        cf: { cacheEverything: true, cacheTtl: route.cacheTtl ?? 300 },
      } as RequestInit);

      const ttl = route.cacheTtl ?? 300;
      const cacheHeader =
        ttl >= 86400
          ? "public, max-age=86400, immutable"
          : `public, max-age=${ttl}, stale-while-revalidate=600`;
      const isDownloadAsset =
        !url.pathname.startsWith("/apt/") &&
        !url.pathname.endsWith(".json");
      const fileName = isDownloadAsset
        ? decodeURIComponent(url.pathname.split("/").pop() || "")
        : undefined;
      return buildProxiedResponse(upstream, cacheHeader, fileName);
    }

    if (route.kind === "latest-platform" && route.platform) {
      const resolved = await fetchLatestAssetForPlatform(route.platform);
      if (!resolved) {
        return Response.redirect(PUBLIC_DOWNLOADS_PAGE, 302);
      }
      const upstream = await fetch(resolved.url, {
        method: request.method,
        redirect: "follow",
        headers: {
          "User-Agent": "LiteForge-Downloads/1.0",
          ...(request.headers.get("range")
            ? { Range: request.headers.get("range")! }
            : {}),
        },
        cf: { cacheEverything: true, cacheTtl: 300 },
      } as RequestInit);
      return buildProxiedResponse(
        upstream,
        "public, max-age=180, stale-while-revalidate=600",
        resolved.fileName,
      );
    }

    return new Response("Not Found", { status: 404 });
  },
};
