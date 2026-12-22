import { useEffect, useRef, useState, type ReactNode } from "react";

export interface RichSelectOption {
  value: string;
  label: string;
  subtitle?: string;
  badge?: string;
  badgeColor?: string;
  color?: string;
  leading?: ReactNode;
}

/**
 * Reusable rich dropdown card selector for raids, bosses, classes, specs, and other
 * domain entities — styled to match `CharacterPicker` and dark theme tokens.
 */
export function RichSelect(props: {
  options: RichSelectOption[];
  value: string;
  onChange: (value: string, option?: RichSelectOption) => void;
  placeholder?: string;
  ariaLabel?: string;
  minWidth?: number;
  maxWidth?: number | string;
  compact?: boolean;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const selected = props.options.find((o) => o.value === props.value);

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

  const pad = props.compact ? "4px 8px" : "6px 10px";

  const renderBody = (opt: RichSelectOption) => (
    <span
      style={{
        display: "flex",
        alignItems: "center",
        gap: 8,
        minWidth: 0,
        flex: 1,
        textAlign: "left",
      }}
    >
      {opt.leading ? <span style={{ flexShrink: 0, display: "inline-flex" }}>{opt.leading}</span> : null}
      <span style={{ display: "flex", flexDirection: "column", minWidth: 0, flex: 1 }}>
        <span style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
          <strong
            style={{
              color: opt.color ?? "var(--lf-ink, #eef2f9)",
              fontSize: props.compact ? "0.8rem" : "0.86rem",
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
          >
            {opt.label}
          </strong>
          {opt.badge ? (
            <span
              style={{
                fontSize: "0.66rem",
                fontWeight: 700,
                textTransform: "uppercase",
                letterSpacing: "0.04em",
                padding: "1px 5px",
                borderRadius: 4,
                flexShrink: 0,
                color: opt.badgeColor ?? "#f3d999",
                background: `${opt.badgeColor ?? "#d4a853"}22`,
                border: `1px solid ${opt.badgeColor ?? "#d4a853"}55`,
              }}
            >
              {opt.badge}
            </span>
          ) : null}
        </span>
        {opt.subtitle ? (
          <span
            className="meta"
            style={{
              fontSize: "0.72rem",
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
              marginTop: 1,
            }}
          >
            {opt.subtitle}
          </span>
        ) : null}
      </span>
    </span>
  );

  return (
    <div
      ref={rootRef}
      style={{
        position: "relative",
        minWidth: props.minWidth ?? (props.compact ? 140 : 210),
        maxWidth: props.maxWidth ?? "100%",
      }}
    >
      <button
        type="button"
        disabled={props.disabled || props.options.length === 0}
        aria-label={props.ariaLabel ?? "Select option"}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="lf-input"
        style={{
          width: "100%",
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          padding: pad,
          minHeight: props.compact ? 32 : 40,
          cursor: props.disabled || props.options.length === 0 ? "not-allowed" : "pointer",
        }}
      >
        {selected ? (
          renderBody(selected)
        ) : (
          <span className="meta" style={{ fontSize: "0.84rem" }}>
            {props.placeholder ?? "Select…"}
          </span>
        )}
        <span aria-hidden="true" className="meta" style={{ fontSize: "0.66rem", flexShrink: 0 }}>
          {open ? "▲" : "▼"}
        </span>
      </button>

      {open ? (
        <div
          role="listbox"
          aria-label={props.ariaLabel ?? "Options"}
          style={{
            position: "absolute",
            top: "calc(100% + 4px)",
            left: 0,
            minWidth: "100%",
            width: "max-content",
            maxWidth: 360,
            maxHeight: 300,
            overflowY: "auto",
            zIndex: 90,
            padding: 6,
            borderRadius: 10,
            background: "#0f172a",
            border: "1px solid rgba(148, 163, 184, 0.28)",
            boxShadow: "0 14px 36px rgba(0, 0, 0, 0.58)",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          {props.options.map((opt) => {
            const active = opt.value === props.value;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={active}
                onClick={() => {
                  props.onChange(opt.value, opt);
                  setOpen(false);
                }}
                style={{
                  width: "100%",
                  display: "flex",
                  alignItems: "center",
                  padding: "6px 9px",
                  borderRadius: 8,
                  cursor: "pointer",
                  border: active
                    ? "1px solid rgba(212, 168, 83, 0.78)"
                    : "1px solid rgba(148, 163, 184, 0.14)",
                  background: active
                    ? "rgba(212, 168, 83, 0.14)"
                    : "rgba(30, 41, 59, 0.58)",
                }}
              >
                {renderBody(opt)}
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
