import { useEffect, useRef, useState } from "react";
import { WOW_CLASS_SPECS } from "./recruitment-pickers";

export interface CharacterPickerOption {
  value: string;
  name: string;
  realm?: string;
  level?: number;
  className?: string;
  specName?: string;
  role?: string;
  avgItemLevel?: number;
  guildName?: string;
  avatarUrl?: string;
}

export function classColor(className?: string): string {
  if (!className) return "#e5e7eb";
  const found = WOW_CLASS_SPECS.find(
    (c) => c.name.toLowerCase() === className.trim().toLowerCase(),
  );
  return found?.color ?? "#e5e7eb";
}

export function CharacterAvatar(props: {
  name: string;
  className?: string;
  avatarUrl?: string;
  size?: number;
}) {
  const size = props.size ?? 28;
  const [imgFailed, setImgFailed] = useState(false);
  const color = classColor(props.className);
  const initial = (props.name || "?").trim().charAt(0).toUpperCase();

  useEffect(() => {
    setImgFailed(false);
  }, [props.avatarUrl]);

  if (props.avatarUrl && !imgFailed) {
    return (
      <img
        src={props.avatarUrl}
        alt={props.name}
        width={size}
        height={size}
        loading="lazy"
        onError={() => setImgFailed(true)}
        style={{
          width: size,
          height: size,
          borderRadius: "50%",
          objectFit: "cover",
          flexShrink: 0,
          border: `1.5px solid ${color}`,
          background: "#0f172a",
        }}
      />
    );
  }

  return (
    <span
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        borderRadius: "50%",
        flexShrink: 0,
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        fontSize: Math.max(10, Math.round(size * 0.44)),
        fontWeight: 700,
        color,
        background: `${color}22`,
        border: `1.5px solid ${color}88`,
      }}
    >
      {initial}
    </span>
  );
}

function CharacterCardBody(props: { opt: CharacterPickerOption; size?: "sm" | "md" }) {
  const { opt } = props;
  const color = classColor(opt.className);
  const details: string[] = [];
  if (opt.level && opt.level > 0) details.push(`Lv ${opt.level}`);
  const specClass = [opt.specName, opt.className].filter(Boolean).join(" ");
  if (specClass) details.push(specClass);
  else if (opt.role) details.push(opt.role.toUpperCase());
  if (opt.realm) details.push(opt.realm);

  return (
    <span
      style={{
        display: "flex",
        alignItems: "center",
        gap: props.size === "sm" ? 8 : 10,
        minWidth: 0,
        flex: 1,
        textAlign: "left",
      }}
    >
      <CharacterAvatar
        name={opt.name}
        className={opt.className}
        avatarUrl={opt.avatarUrl}
        size={props.size === "sm" ? 26 : 32}
      />
      <span style={{ display: "flex", flexDirection: "column", minWidth: 0, flex: 1 }}>
        <span
          style={{
            display: "flex",
            alignItems: "center",
            gap: 6,
            minWidth: 0,
            lineHeight: 1.2,
          }}
        >
          <strong
            style={{
              color,
              fontSize: props.size === "sm" ? "0.86rem" : "0.9rem",
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
          >
            {opt.name}
          </strong>
          {opt.avgItemLevel && opt.avgItemLevel > 0 ? (
            <span
              style={{
                fontSize: "0.7rem",
                fontWeight: 600,
                padding: "1px 5px",
                borderRadius: 4,
                background: "rgba(212, 168, 83, 0.16)",
                color: "#f3d999",
                flexShrink: 0,
              }}
            >
              {opt.avgItemLevel} ilvl
            </span>
          ) : null}
        </span>
        {details.length > 0 ? (
          <span
            className="meta"
            style={{
              fontSize: "0.73rem",
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
              marginTop: 1,
            }}
          >
            {details.join(" · ")}
          </span>
        ) : null}
      </span>
    </span>
  );
}

/**
 * Rich character picker displaying portrait/face icons, class colors, realm,
 * level, spec, and average item level instead of plain HTML `<select>` options.
 */
export function CharacterPicker(props: {
  options: CharacterPickerOption[];
  value: string;
  onChange: (value: string, option?: CharacterPickerOption) => void;
  placeholder?: string;
  ariaLabel?: string;
  minWidth?: number;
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

  return (
    <div
      ref={rootRef}
      style={{
        position: "relative",
        minWidth: props.minWidth ?? 220,
        maxWidth: "100%",
      }}
    >
      <button
        type="button"
        disabled={props.disabled || props.options.length === 0}
        aria-label={props.ariaLabel ?? "Select character"}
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
          padding: "5px 10px",
          minHeight: 42,
          cursor: props.disabled || props.options.length === 0 ? "not-allowed" : "pointer",
          background: "rgba(15, 23, 42, 0.82)",
        }}
      >
        {selected ? (
          <CharacterCardBody opt={selected} size="sm" />
        ) : (
          <span className="meta" style={{ fontSize: "0.85rem" }}>
            {props.placeholder ?? "Select character…"}
          </span>
        )}
        <span aria-hidden="true" className="meta" style={{ fontSize: "0.7rem", flexShrink: 0 }}>
          {open ? "▲" : "▼"}
        </span>
      </button>

      {open ? (
        <div
          role="listbox"
          aria-label={props.ariaLabel ?? "Characters"}
          style={{
            position: "absolute",
            top: "calc(100% + 4px)",
            left: 0,
            right: 0,
            minWidth: 260,
            maxHeight: 320,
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
                  gap: 8,
                  padding: "7px 9px",
                  borderRadius: 8,
                  cursor: "pointer",
                  border: active
                    ? "1px solid rgba(212, 168, 83, 0.75)"
                    : "1px solid rgba(148, 163, 184, 0.14)",
                  background: active
                    ? "rgba(212, 168, 83, 0.14)"
                    : "rgba(30, 41, 59, 0.55)",
                }}
              >
                <CharacterCardBody opt={opt} size="md" />
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
