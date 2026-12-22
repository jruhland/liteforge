import { useEffect, useMemo, useState } from "react";
import {
  CloudIcon,
  DownloadIcon,
  ExternalLinkIcon,
  MonitorIcon,
  RefreshIcon,
  TrashIcon,
  UserIcon,
} from "./icons";
import { formatPublicHandle, sharedClient } from "../lib/client";
import { getFlavorInfo } from "../lib/flavors";
import type { SharedAuthUser, SharedCloudWtfBackup } from "../lib/types";

export interface CloudWtfBackupsModalProps {
  open: boolean;
  onClose: () => void;
  activeFlavor: string;
  authUser: SharedAuthUser | null;
  loginUrl?: string;
  showToast?: (msg: string, isErr?: boolean) => void;
}

function formatBytes(n: number): string {
  if (n >= 1_048_576) return `${(n / 1_048_576).toFixed(1)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${n} B`;
}

export function CloudWtfBackupsModal(props: CloudWtfBackupsModalProps) {
  const [backups, setBackups] = useState<SharedCloudWtfBackup[]>([]);
  const [totalBytes, setTotalBytes] = useState(0);
  const [maxPerFlavor, setMaxPerFlavor] = useState(15);
  const [loading, setLoading] = useState(false);
  const [flavorFilter, setFlavorFilter] = useState<string>("all");
  const [downloadingId, setDownloadingId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  async function refresh() {
    if (!props.authUser) {
      setBackups([]);
      setTotalBytes(0);
      return;
    }
    setLoading(true);
    try {
      const res = await sharedClient.listCloudWtfBackups();
      setBackups(res.backups || []);
      setTotalBytes(res.totalBytes || 0);
      if (res.maxBackupsPerFlavor) {
        setMaxPerFlavor(res.maxBackupsPerFlavor);
      }
    } catch (err) {
      props.showToast?.(
        err instanceof Error ? err.message : String(err),
        true,
      );
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    if (!props.open) return;
    setConfirmDeleteId(null);
    void refresh();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") props.onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [props.open, props.authUser?.id]);

  const flavorCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const b of backups) {
      counts.set(b.flavor, (counts.get(b.flavor) ?? 0) + 1);
    }
    return Array.from(counts.entries());
  }, [backups]);

  const filteredBackups = useMemo(() => {
    if (flavorFilter === "all") return backups;
    return backups.filter((b) => b.flavor === flavorFilter);
  }, [backups, flavorFilter]);

  if (!props.open) return null;

  async function handleDownload(b: SharedCloudWtfBackup) {
    setDownloadingId(b.id);
    try {
      await sharedClient.downloadCloudWtfBackup(b);
      props.showToast?.(`Downloading "${b.label}" (.zip)`);
    } catch (err) {
      props.showToast?.(
        err instanceof Error ? err.message : String(err),
        true,
      );
    } finally {
      setDownloadingId(null);
    }
  }

  async function handleDelete(b: SharedCloudWtfBackup) {
    setDeletingId(b.id);
    try {
      await sharedClient.deleteCloudWtfBackup(b.id);
      setBackups((prev) => prev.filter((x) => x.id !== b.id));
      setTotalBytes((prev) => Math.max(0, prev - (b.sizeBytes || 0)));
      setConfirmDeleteId(null);
      props.showToast?.(`Deleted Cloud WTF snapshot "${b.label}"`);
    } catch (err) {
      props.showToast?.(
        err instanceof Error ? err.message : String(err),
        true,
      );
    } finally {
      setDeletingId(null);
    }
  }

  return (
    <div className="lf-modal-backdrop" onClick={props.onClose}>
      <div
        className="lf-modal-card"
        style={{ maxWidth: "680px", width: "94vw" }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "10px",
            marginBottom: "10px",
          }}
        >
          <h3
            style={{
              margin: 0,
              display: "flex",
              alignItems: "center",
              gap: "8px",
            }}
          >
            <CloudIcon />
            <span>My Cloud WTF Backups</span>
          </h3>
          <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
            {props.authUser && (
              <button
                type="button"
                className="lf-mini-btn"
                disabled={loading}
                onClick={() => void refresh()}
                title="Refresh Cloud WTF snapshots"
              >
                <RefreshIcon />
                <span>{loading ? "Loading…" : "Refresh"}</span>
              </button>
            )}
            <button
              type="button"
              className="lf-mini-btn"
              onClick={props.onClose}
            >
              Close
            </button>
          </div>
        </div>

        <p
          className="meta"
          style={{ marginTop: 0, marginBottom: "14px", lineHeight: 1.5 }}
        >
          Private <code>WTF/</code> snapshots linked strictly to your Battle.net
          account — tagged with the computer where each backup was originally
          created so you can restore or download your ElvUI, WeakAuras, and
          addon profiles on any machine.
        </p>

        {!props.authUser ? (
          <div
            className="lf-section-card"
            style={{ textAlign: "center", padding: "24px" }}
          >
            <p style={{ margin: "0 0 12px" }}>
              Sign in with Battle.net to view and download your private Cloud
              WTF Backups.
            </p>
            {props.loginUrl && (
              <a
                href={props.loginUrl}
                className="lf-top-signin-btn"
                style={{ display: "inline-flex", textDecoration: "none" }}
              >
                <UserIcon />
                <span>Sign In with Battle.net</span>
              </a>
            )}
          </div>
        ) : (
          <>
            <div
              className="lf-section-card"
              style={{
                padding: "10px 14px",
                marginBottom: "12px",
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: "10px",
                flexWrap: "wrap",
              }}
            >
              <div style={{ fontSize: "12.5px" }}>
                Account:{" "}
                <strong>
                  {formatPublicHandle(props.authUser.battletag)}
                </strong>{" "}
                · <strong>{backups.length}</strong> snapshot
                {backups.length === 1 ? "" : "s"} ·{" "}
                <strong>{formatBytes(totalBytes)}</strong> stored
              </div>
              <div className="meta">
                Up to {maxPerFlavor} snapshots per WoW edition (SHA-256
                deduplicated)
              </div>
            </div>

            {flavorCounts.length > 1 && (
              <div
                style={{
                  display: "flex",
                  gap: "6px",
                  flexWrap: "wrap",
                  marginBottom: "12px",
                }}
              >
                <button
                  type="button"
                  className={`lf-mini-btn ${flavorFilter === "all" ? "active" : ""}`}
                  onClick={() => setFlavorFilter("all")}
                >
                  All Editions ({backups.length})
                </button>
                {flavorCounts.map(([fl, count]) => (
                  <button
                    key={fl}
                    type="button"
                    className={`lf-mini-btn ${flavorFilter === fl ? "active" : ""}`}
                    onClick={() => setFlavorFilter(fl)}
                  >
                    {getFlavorInfo(fl).shortLabel} ({count})
                  </button>
                ))}
              </div>
            )}

            {loading && backups.length === 0 ? (
              <div className="meta" style={{ padding: "18px 0" }}>
                Loading your Cloud WTF backups…
              </div>
            ) : filteredBackups.length === 0 ? (
              <div
                className="lf-section-card"
                style={{ padding: "20px", textAlign: "center" }}
              >
                <div style={{ fontWeight: 700, marginBottom: "6px" }}>
                  No Cloud WTF Backups Saved Yet
                </div>
                <p
                  className="meta"
                  style={{ margin: "0 0 14px", lineHeight: 1.5 }}
                >
                  Open <strong>WTF Backups</strong> in LiteForge Desktop while
                  signed into Battle.net to create a 1-click snapshot — it will
                  sync here automatically with your computer&apos;s info.
                </p>
                <a
                  href="https://github.com/jruhland/liteforge/releases/latest"
                  target="_blank"
                  rel="noopener noreferrer"
                  className="lf-mini-btn"
                  style={{ display: "inline-flex", textDecoration: "none" }}
                >
                  <DownloadIcon />
                  <span>Get LiteForge Desktop</span>
                  <ExternalLinkIcon />
                </a>
              </div>
            ) : (
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: "8px",
                  maxHeight: "56vh",
                  overflowY: "auto",
                  paddingRight: "2px",
                }}
              >
                {filteredBackups.map((b) => {
                  const ts = b.originalTs || b.uploadedAt || 0;
                  const flInfo = getFlavorInfo(b.flavor);
                  return (
                    <div
                      key={b.id}
                      className="lf-section-card"
                      style={{
                        padding: "12px 14px",
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        gap: "12px",
                        flexWrap: "wrap",
                      }}
                    >
                      <div style={{ minWidth: 0, flex: "1 1 260px" }}>
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: "7px",
                            flexWrap: "wrap",
                          }}
                        >
                          <strong style={{ fontSize: "13.5px" }}>
                            {b.label}
                          </strong>
                          <span className="lf-codex-chip">
                            {b.clientName || flInfo.shortLabel}
                          </span>
                          <span className="lf-codex-chip">
                            {formatBytes(b.sizeBytes)}
                          </span>
                        </div>
                        <div
                          className="meta"
                          style={{
                            marginTop: "5px",
                            display: "flex",
                            alignItems: "center",
                            gap: "8px",
                            flexWrap: "wrap",
                          }}
                        >
                          <span>
                            {ts > 0
                              ? new Date(ts * 1000).toLocaleString()
                              : "Unknown date"}
                          </span>
                          {(b.machineName || b.machineOs) && (
                            <span
                              className="wtf-machine-pill remote"
                              title={
                                b.sha256
                                  ? `Originally updated on ${b.machineName || "Computer"} • SHA-256 ${b.sha256.slice(0, 12)}…`
                                  : undefined
                              }
                            >
                              <MonitorIcon />
                              <span>
                                {b.machineName || "Computer"}
                                {b.machineOs ? ` · ${b.machineOs}` : ""}
                                {b.machineArch ? ` (${b.machineArch})` : ""}
                              </span>
                            </span>
                          )}
                        </div>
                      </div>

                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: "6px",
                          flexWrap: "wrap",
                        }}
                      >
                        <button
                          type="button"
                          className="lf-mini-btn"
                          disabled={downloadingId === b.id}
                          onClick={() => void handleDownload(b)}
                          title="Download WTF backup .zip archive"
                        >
                          <DownloadIcon />
                          <span>
                            {downloadingId === b.id
                              ? "Downloading…"
                              : "Download .zip"}
                          </span>
                        </button>
                        {confirmDeleteId === b.id ? (
                          <>
                            <button
                              type="button"
                              className="lf-mini-btn danger"
                              disabled={deletingId === b.id}
                              onClick={() => void handleDelete(b)}
                            >
                              <span>
                                {deletingId === b.id
                                  ? "Deleting…"
                                  : "Confirm Delete"}
                              </span>
                            </button>
                            <button
                              type="button"
                              className="lf-mini-btn"
                              onClick={() => setConfirmDeleteId(null)}
                            >
                              <span>Cancel</span>
                            </button>
                          </>
                        ) : (
                          <button
                            type="button"
                            className="lf-mini-btn"
                            onClick={() => setConfirmDeleteId(b.id)}
                            title="Delete Cloud WTF snapshot"
                          >
                            <TrashIcon />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
