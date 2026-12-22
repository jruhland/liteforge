import { useEffect, useRef, useState } from "react";
import { sharedClient } from "../lib/client";
import type { CodexSearchHit } from "../lib/types";
import { qualityHex } from "./ui";
import { WowIcon } from "./wow-tooltip";

/**
 * Shared Codex-backed item picker displaying icon thumbnails, quality colors,
 * and subtitle metadata instead of plain text inputs.
 */
export function ItemPicker(props: {
  flavor: string;
  value: string;
  itemId?: number;
  onChange: (name: string, itemId: number, hit?: CodexSearchHit) => void;
  placeholder?: string;
  minWidth?: number;
  ariaLabel?: string;
}) {
  const [hits, setHits] = useState<CodexSearchHit[]>([]);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const q = props.value.trim();
    if (!open || q.length < 2) {
      setHits([]);
      return;
    }
    let cancelled = false;
    const t = setTimeout(() => {
      void sharedClient
        .searchCodex({
          q,
          kind: "item",
          flavor: props.flavor || "forever",
          limit: 8,
        })
        .then((res) => {
          if (!cancelled) setHits(res.results ?? []);
        })
        .catch(() => {
          if (!cancelled) setHits([]);
        });
    }, 180);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [props.value, props.flavor, open]);

  useEffect(() => {
    if (!open) return;
    const onDocClick = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div
      ref={rootRef}
      style={{ position: "relative", minWidth: props.minWidth ?? 210, maxWidth: "100%" }}
    >
      <input
        className="lf-input"
        aria-label={props.ariaLabel ?? "Search Codex item"}
        placeholder={props.placeholder ?? "Search Codex item…"}
        value={props.value}
        onFocus={() => setOpen(true)}
        onChange={(e) => {
          props.onChange(e.target.value, 0);
          setOpen(true);
        }}
        style={{ width: "100%" }}
      />
      {open && hits.length > 0 ? (
        <div
          role="listbox"
          aria-label="Codex item matches"
          style={{
            position: "absolute",
            top: "calc(100% + 4px)",
            left: 0,
            right: 0,
            minWidth: 260,
            maxHeight: 300,
            overflowY: "auto",
            zIndex: 80,
            padding: 6,
            borderRadius: 10,
            background: "#0f172a",
            border: "1px solid rgba(148, 163, 184, 0.28)",
            boxShadow: "0 14px 36px rgba(0, 0, 0, 0.55)",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          {hits.map((h) => (
            <button
              key={h.id}
              type="button"
              role="option"
              aria-selected={props.itemId === h.id}
              onClick={() => {
                props.onChange(h.name, h.id, h);
                setOpen(false);
                setHits([]);
              }}
              style={{
                width: "100%",
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "6px 8px",
                borderRadius: 8,
                cursor: "pointer",
                textAlign: "left",
                border: "1px solid rgba(148, 163, 184, 0.14)",
                background: "rgba(30, 41, 59, 0.6)",
              }}
            >
              <WowIcon icon={h.icon} size={26} />
              <span style={{ display: "flex", flexDirection: "column", minWidth: 0, flex: 1 }}>
                <strong
                  style={{
                    color: qualityHex(h.quality),
                    fontSize: "0.84rem",
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }}
                >
                  {h.name}
                </strong>
                {h.subtitle || h.level > 0 ? (
                  <span
                    className="meta"
                    style={{
                      fontSize: "0.72rem",
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                    }}
                  >
                    {[h.level > 0 ? `ilvl ${h.level}` : "", h.subtitle]
                      .filter(Boolean)
                      .join(" · ")}
                  </span>
                ) : null}
              </span>
            </button>
          ))}
        </div>
      ) : null}
    </div>
  );
}
