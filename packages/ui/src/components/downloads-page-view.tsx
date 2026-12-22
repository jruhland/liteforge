import { useEffect, useState } from "react";
import { CopyIcon, DownloadIcon, ExternalLinkIcon, PackageIcon } from "./icons";
import { resolveApiBase } from "../lib/client";

export interface DownloadArtifact {
  platform: string;
  label: string;
  version: string;
  fileName: string;
  sizeBytes: number;
  directUrl: string;
  downloadUrl: string;
  publishedAt: string;
}

export interface LatestDownloadsPayload {
  latestVersion: string;
  publishedAt: string;
  releaseUrl: string;
  windows: DownloadArtifact | null;
  windowsMsi: DownloadArtifact | null;
  macosArm64: DownloadArtifact | null;
  macosX64: DownloadArtifact | null;
  linuxDeb: DownloadArtifact | null;
  linuxAppImage: DownloadArtifact | null;
  companion: DownloadArtifact | null;
}

type DetectedOs = "windows" | "macos-arm64" | "macos-x64" | "linux";

function detectClientOs(): DetectedOs {
  if (typeof navigator === "undefined") return "windows";
  const ua = (navigator.userAgent || "").toLowerCase();
  const platform = (
    (navigator as Navigator & { userAgentData?: { platform?: string } })
      .userAgentData?.platform ||
    navigator.platform ||
    ""
  ).toLowerCase();

  if (platform.includes("win") || ua.includes("windows")) {
    return "windows";
  }
  if (platform.includes("mac") || ua.includes("mac os") || ua.includes("macintosh")) {
    // Check WebGL renderer to distinguish Apple Silicon from Intel macOS
    try {
      const canvas = document.createElement("canvas");
      const gl =
        canvas.getContext("webgl") || canvas.getContext("experimental-webgl");
      if (gl && "getParameter" in gl) {
        const wgl = gl as WebGLRenderingContext;
        const ext = wgl.getExtension("WEBGL_debug_renderer_info");
        const renderer = String(
          ext ? wgl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : wgl.getParameter(wgl.RENDERER),
        ).toLowerCase();
        if (renderer.includes("intel")) return "macos-x64";
      }
    } catch {
      // Default modern macOS to Apple Silicon
    }
    return "macos-arm64";
  }
  if (platform.includes("linux") || ua.includes("linux")) {
    return "linux";
  }
  return "windows";
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

const DOWNLOADS_ORIGIN = "https://downloads.lite-forge.app";

const APT_INSTALL_SNIPPET = `echo "deb [trusted=yes] ${DOWNLOADS_ORIGIN}/apt ./" | sudo tee /etc/apt/sources.list.d/liteforge.list
sudo apt update && sudo apt install liteforge`;

export function DownloadsPageView({
  initialData,
  showToast,
}: {
  initialData?: LatestDownloadsPayload | null;
  showToast?: (msg: string, isErr?: boolean) => void;
}) {
  const [data, setData] = useState<LatestDownloadsPayload | null>(
    initialData ?? null,
  );
  const [detectedOs, setDetectedOs] = useState<DetectedOs>("windows");
  const [macArch, setMacArch] = useState<"arm64" | "x64">("arm64");
  const [copiedApt, setCopiedApt] = useState(false);

  useEffect(() => {
    const os = detectClientOs();
    setDetectedOs(os);
    if (os === "macos-x64") setMacArch("x64");
    else if (os === "macos-arm64") setMacArch("arm64");
  }, []);

  useEffect(() => {
    if (initialData) return;
    let cancelled = false;
    fetch(`${resolveApiBase()}/api/v1/downloads/latest`)
      .then((r) => (r.ok ? (r.json() as Promise<LatestDownloadsPayload>) : null))
      .then((d) => {
        if (!cancelled && d) setData(d);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [initialData]);

  const primaryInfo = (() => {
    if (detectedOs === "macos-arm64" || detectedOs === "macos-x64") {
      const art =
        macArch === "arm64"
          ? data?.macosArm64 ?? data?.macosX64
          : data?.macosX64 ?? data?.macosArm64;
      return {
        osName:
          macArch === "arm64" ? "macOS (Apple Silicon)" : "macOS (Intel)",
        href:
          macArch === "arm64"
            ? `${DOWNLOADS_ORIGIN}/latest/macos-arm64`
            : `${DOWNLOADS_ORIGIN}/latest/macos-x64`,
        artifact: art,
        subtitle: "Universal desktop app for macOS 12+ · Signed & auto-updating",
      };
    }
    if (detectedOs === "linux") {
      const art = data?.linuxDeb ?? data?.linuxAppImage;
      return {
        osName: "Linux (.deb)",
        href: `${DOWNLOADS_ORIGIN}/latest/linux-deb`,
        artifact: art,
        subtitle: "Debian / Ubuntu 64-bit package · AppImage & APT repo below",
      };
    }
    const art = data?.windows ?? data?.windowsMsi;
    return {
      osName: "Windows (64-bit)",
      href: `${DOWNLOADS_ORIGIN}/latest/windows`,
      artifact: art,
      subtitle: "Windows 10 & 11 64-bit installer · Signed & auto-updating",
    };
  })();

  const versionLabel =
    primaryInfo.artifact?.version || data?.latestVersion || "Latest";

  function copyApt() {
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      void navigator.clipboard.writeText(APT_INSTALL_SNIPPET);
    }
    setCopiedApt(true);
    showToast?.("Copied APT repository install commands");
    setTimeout(() => setCopiedApt(false), 2400);
  }

  return (
    <div className="lf-armory-wrap" style={{ maxWidth: 1040 }}>
      {/* Primary Auto-Detected OS Download Hero */}
      <section className="lf-armory-hero" style={{ alignItems: "center" }}>
        <div className="lf-armory-hero-copy">
          <span className="lf-armory-kicker">
            LITEFORGE DESKTOP · {versionLabel ? `v${versionLabel}` : "LATEST RELEASE"}
          </span>
          <h1>Download LiteForge Desktop</h1>
          <p>
            Fast native addon manager, live Auction House &amp; Combat Log
            sync, Cloud WTF backups, and the bundled{" "}
            <strong>LiteForge Companion</strong> in-game suite for WoW Forever,
            Classic, and Retail.
          </p>

          {(detectedOs === "macos-arm64" || detectedOs === "macos-x64") && (
            <div
              className="lf-kind-pills"
              role="group"
              aria-label="macOS architecture"
              style={{ marginTop: 12, display: "inline-flex" }}
            >
              <button
                type="button"
                className={macArch === "arm64" ? "active" : ""}
                onClick={() => setMacArch("arm64")}
              >
                Apple Silicon (M1–M4)
              </button>
              <button
                type="button"
                className={macArch === "x64" ? "active" : ""}
                onClick={() => setMacArch("x64")}
              >
                Intel (x64)
              </button>
            </div>
          )}
        </div>

        <div
          style={{
            display: "flex",
            flexDirection: "column",
            alignItems: "flex-end",
            gap: 8,
            minWidth: 260,
          }}
        >
          <a
            href={primaryInfo.href}
            className="lf-btn-primary"
            style={{
              textDecoration: "none",
              padding: "12px 22px",
              fontSize: "0.98rem",
              width: "100%",
              justifyContent: "center",
            }}
          >
            <DownloadIcon />
            <span>Download for {primaryInfo.osName}</span>
          </a>
          <div
            className="meta"
            style={{ fontSize: "0.8rem", textAlign: "right" }}
          >
            {primaryInfo.subtitle}
            {primaryInfo.artifact?.sizeBytes
              ? ` · ${formatBytes(primaryInfo.artifact.sizeBytes)}`
              : ""}
          </div>
          {primaryInfo.artifact?.fileName && (
            <div
              className="meta"
              style={{
                fontSize: "0.75rem",
                fontFamily: "monospace",
                opacity: 0.78,
              }}
            >
              {primaryInfo.artifact.fileName}
            </div>
          )}
        </div>
      </section>

      {/* All Platforms Grid */}
      <section className="lf-armory-block">
        <div className="lf-armory-block-head">
          <div>
            <h2>All Platforms</h2>
            <span>
              Direct links always resolve to the newest verified installer
            </span>
          </div>
          {data?.releaseUrl && (
            <a
              href={data.releaseUrl}
              target="_blank"
              rel="noopener noreferrer"
              className="lf-btn-ghost lf-btn-xs"
              style={{ textDecoration: "none" }}
            >
              <span>Release Notes</span>
              <ExternalLinkIcon />
            </a>
          )}
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))",
            gap: 14,
          }}
        >
          {/* Windows Card */}
          <div
            className="lf-section-card"
            style={{
              margin: 0,
              display: "flex",
              flexDirection: "column",
              gap: 10,
              borderColor:
                detectedOs === "windows"
                  ? "rgba(212, 168, 83, 0.45)"
                  : undefined,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <strong style={{ fontSize: "1.04rem" }}>Windows</strong>
              {data?.windows?.version && (
                <span className="lf-codex-chip">v{data.windows.version}</span>
              )}
            </div>
            <p className="meta" style={{ margin: 0, fontSize: "0.84rem" }}>
              Windows 10 &amp; 11 (64-bit). Automatic delta updates and
              one-click deep-link addon installs.
            </p>
            <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: "auto" }}>
              <a
                href={`${DOWNLOADS_ORIGIN}/latest/windows`}
                className="lf-mini-btn active"
                style={{ textDecoration: "none", justifyContent: "space-between" }}
              >
                <span>Windows Installer (.exe)</span>
                <span className="meta" style={{ fontSize: "0.78rem" }}>
                  {formatBytes(data?.windows?.sizeBytes || 0) || "Download"}
                </span>
              </a>
              {data?.windowsMsi && (
                <a
                  href={`${DOWNLOADS_ORIGIN}/latest/windows-msi`}
                  className="lf-mini-btn"
                  style={{ textDecoration: "none", justifyContent: "space-between" }}
                >
                  <span>Windows MSI Package (.msi)</span>
                  <span className="meta" style={{ fontSize: "0.78rem" }}>
                    {formatBytes(data.windowsMsi.sizeBytes) || "Download"}
                  </span>
                </a>
              )}
            </div>
          </div>

          {/* macOS Card */}
          <div
            className="lf-section-card"
            style={{
              margin: 0,
              display: "flex",
              flexDirection: "column",
              gap: 10,
              borderColor:
                detectedOs === "macos-arm64" || detectedOs === "macos-x64"
                  ? "rgba(212, 168, 83, 0.45)"
                  : undefined,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <strong style={{ fontSize: "1.04rem" }}>macOS</strong>
              {(data?.macosArm64?.version || data?.macosX64?.version) && (
                <span className="lf-codex-chip">
                  v{data?.macosArm64?.version || data?.macosX64?.version}
                </span>
              )}
            </div>
            <p className="meta" style={{ margin: 0, fontSize: "0.84rem" }}>
              Native macOS 12+ disk image for both Apple Silicon (M1–M4) and
              Intel Macs.
            </p>
            <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: "auto" }}>
              <a
                href={`${DOWNLOADS_ORIGIN}/latest/macos-arm64`}
                className="lf-mini-btn active"
                style={{ textDecoration: "none", justifyContent: "space-between" }}
              >
                <span>Apple Silicon (.dmg)</span>
                <span className="meta" style={{ fontSize: "0.78rem" }}>
                  {formatBytes(data?.macosArm64?.sizeBytes || 0) || "Download"}
                </span>
              </a>
              <a
                href={`${DOWNLOADS_ORIGIN}/latest/macos-x64`}
                className="lf-mini-btn"
                style={{ textDecoration: "none", justifyContent: "space-between" }}
              >
                <span>Intel x64 (.dmg)</span>
                <span className="meta" style={{ fontSize: "0.78rem" }}>
                  {formatBytes(data?.macosX64?.sizeBytes || 0) || "Download"}
                </span>
              </a>
            </div>
          </div>

          {/* Linux Card */}
          <div
            className="lf-section-card"
            style={{
              margin: 0,
              display: "flex",
              flexDirection: "column",
              gap: 10,
              borderColor:
                detectedOs === "linux"
                  ? "rgba(212, 168, 83, 0.45)"
                  : undefined,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <strong style={{ fontSize: "1.04rem" }}>Linux</strong>
              {(data?.linuxDeb?.version || data?.linuxAppImage?.version) && (
                <span className="lf-codex-chip">
                  v{data?.linuxDeb?.version || data?.linuxAppImage?.version}
                </span>
              )}
            </div>
            <p className="meta" style={{ margin: 0, fontSize: "0.84rem" }}>
              Debian/Ubuntu `.deb`, universal `.AppImage`, or install via our
              signed APT repository for automatic updates.
            </p>
            <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: "auto" }}>
              <a
                href={`${DOWNLOADS_ORIGIN}/latest/linux-deb`}
                className="lf-mini-btn active"
                style={{ textDecoration: "none", justifyContent: "space-between" }}
              >
                <span>Debian / Ubuntu (.deb)</span>
                <span className="meta" style={{ fontSize: "0.78rem" }}>
                  {formatBytes(data?.linuxDeb?.sizeBytes || 0) || "Download"}
                </span>
              </a>
              <a
                href={`${DOWNLOADS_ORIGIN}/latest/linux-appimage`}
                className="lf-mini-btn"
                style={{ textDecoration: "none", justifyContent: "space-between" }}
              >
                <span>Universal AppImage</span>
                <span className="meta" style={{ fontSize: "0.78rem" }}>
                  {formatBytes(data?.linuxAppImage?.sizeBytes || 0) || "Download"}
                </span>
              </a>
            </div>
          </div>
        </div>
      </section>

      {/* Linux APT Repository & Bundled Companion Addon */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(320px, 1fr))",
          gap: 14,
        }}
      >
        <section className="lf-section-card" style={{ margin: 0 }}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 8,
              marginBottom: 8,
            }}
          >
            <h3 style={{ margin: 0, fontSize: "0.98rem" }}>
              Ubuntu / Debian APT Repository
            </h3>
            <button
              type="button"
              className="lf-btn-ghost lf-btn-xs"
              onClick={copyApt}
            >
              <CopyIcon />
              <span>{copiedApt ? "Copied" : "Copy"}</span>
            </button>
          </div>
          <pre
            style={{
              margin: 0,
              padding: "10px 12px",
              borderRadius: 8,
              background: "rgba(0,0,0,0.35)",
              border: "1px solid rgba(255,255,255,0.08)",
              fontSize: "0.76rem",
              overflowX: "auto",
              lineHeight: 1.5,
            }}
          >
            <code>{APT_INSTALL_SNIPPET}</code>
          </pre>
        </section>

        <section
          className="lf-section-card"
          style={{
            margin: 0,
            display: "flex",
            flexDirection: "column",
            gap: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <PackageIcon />
            <h3 style={{ margin: 0, fontSize: "0.98rem" }}>
              LiteForge Companion Addon Suite
            </h3>
          </div>
          <p className="meta" style={{ margin: 0, fontSize: "0.84rem", lineHeight: 1.5 }}>
            Bundled and auto-updated inside LiteForge Desktop (includes{" "}
            <strong>Core</strong>, <strong>Armory</strong>,{" "}
            <strong>Codex</strong>, <strong>Cooldowns</strong>,{" "}
            <strong>Guide</strong>, and <strong>LootCouncil</strong>). Need a
            manual copy for a separate machine?
          </p>
          <div style={{ marginTop: "auto" }}>
            <a
              href={`${DOWNLOADS_ORIGIN}/latest/companion`}
              className="lf-mini-btn"
              style={{ textDecoration: "none" }}
            >
              <DownloadIcon />
              <span>
                Download LiteForgeCompanion.zip
                {data?.companion?.sizeBytes
                  ? ` (${formatBytes(data.companion.sizeBytes)})`
                  : ""}
              </span>
            </a>
          </div>
        </section>
      </div>
    </div>
  );
}
