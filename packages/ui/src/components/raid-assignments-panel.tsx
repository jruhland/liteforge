import { useEffect, useMemo, useState } from "react";
import { CharacterAvatar, CharacterPicker } from "./character-picker";
import { DEFAULT_SERVER_BASE, webAuthHeaders } from "../lib/client";
import { INSTANCE_GUIDES } from "./web-guides-view";

interface RaidAssignment {
  id: number;
  bossName: string;
  slotLabel: string;
  assignedChar: string;
  roleType: string;
  note: string;
}

const TASK_ROLES = [
  ["tank", "Tank"],
  ["interrupt", "Interrupt"],
  ["dispel", "Dispel"],
  ["decurse", "Decurse"],
  ["healer_cd", "Healer CD"],
  ["soak", "Soak"],
  ["puller", "Puller"],
  ["cc", "CC / Shackle"],
] as const;

export function RaidAssignmentsPanel({
  guildId,
  eventId,
  instanceName,
  confirmedRoster,
  isMember,
}: {
  guildId: number;
  eventId: number;
  instanceName: string;
  confirmedRoster: Array<{ characterName: string; className: string; role: string }>;
  isMember: boolean;
}) {
  const [rows, setRows] = useState<RaidAssignment[]>([]);
  const [bossName, setBossName] = useState("General");
  const [roleType, setRoleType] = useState("tank");
  const [assignedChar, setAssignedChar] = useState("");
  const [note, setNote] = useState("");
  const [copied, setCopied] = useState(false);

  const bossOptions = useMemo(() => {
    const match = INSTANCE_GUIDES.find((g) => {
      const a = g.name.toLowerCase();
      const b = instanceName.toLowerCase();
      return b.length > 0 && (a.includes(b) || b.includes(a));
    });
    const names = match ? match.bosses.map((b) => b.name) : [];
    return ["General", ...names];
  }, [instanceName]);

  async function loadAssignments() {
    try {
      const r = await fetch(
        `${DEFAULT_SERVER_BASE}/api/v1/guilds/${guildId}/raid-events/${eventId}/assignments`,
      );
      if (r.ok) {
        const d = (await r.json()) as { assignments?: RaidAssignment[] };
        setRows(Array.isArray(d.assignments) ? d.assignments : []);
      }
    } catch {
      // Ignore
    }
  }

  useEffect(() => {
    void loadAssignments();
  }, [guildId, eventId]);

  async function handleAdd() {
    if (!assignedChar) return;
    const roleLabel = TASK_ROLES.find(([k]) => k === roleType)?.[1] ?? "Task";
    const r = await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${guildId}/raid-events/${eventId}/assignments`,
      {
        method: "POST",
        headers: { ...webAuthHeaders(), "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify({
          bossName,
          slotLabel: roleLabel,
          assignedChar,
          roleType,
          note,
        }),
      },
    );
    if (r.ok) {
      setNote("");
      await loadAssignments();
    }
  }

  async function handleDelete(id: number) {
    await fetch(
      `${DEFAULT_SERVER_BASE}/api/v1/guilds/${guildId}/raid-events/${eventId}/assignments/${id}`,
      {
        method: "DELETE",
        headers: webAuthHeaders(),
        credentials: "include",
      },
    );
    await loadAssignments();
  }

  async function handleCopyMrt() {
    const grouped = new Map<string, RaidAssignment[]>();
    for (const row of rows) {
      const list = grouped.get(row.bossName) ?? [];
      list.push(row);
      grouped.set(row.bossName, list);
    }
    const lines: string[] = [];
    for (const [boss, list] of grouped.entries()) {
      lines.push(`=== ${boss} ===`);
      for (const a of list) {
        lines.push(`${a.slotLabel}: ${a.assignedChar}${a.note ? ` (${a.note})` : ""}`);
      }
      lines.push("");
    }
    try {
      await navigator.clipboard.writeText(lines.join("\n").trim());
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard blocked
    }
  }

  return (
    <div style={{ marginTop: 10, padding: 10, borderRadius: 8, background: "rgba(0,0,0,0.22)", border: "1px solid rgba(212,168,83,0.2)" }}>
      <div className="lf-guides-row-head" style={{ marginBottom: 8 }}>
        <strong style={{ fontSize: 12, color: "#d4a853" }}>
          Boss Assignments ({rows.length})
        </strong>
        {rows.length > 0 ? (
          <button type="button" className="lf-mini-btn" onClick={() => void handleCopyMrt()}>
            {copied ? "Copied MRT Note!" : "Copy as MRT Note"}
          </button>
        ) : null}
      </div>

      {isMember ? (
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 8 }}>
          <select className="lf-input" aria-label="Select boss" value={bossName} onChange={(e) => setBossName(e.target.value)}>
            {bossOptions.map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          <select className="lf-input" aria-label="Select assignment role" value={roleType} onChange={(e) => setRoleType(e.target.value)}>
            {TASK_ROLES.map(([id, lbl]) => (
              <option key={id} value={id}>
                {lbl}
              </option>
            ))}
          </select>
          <CharacterPicker
            ariaLabel="Assign confirmed player"
            minWidth={220}
            value={assignedChar}
            onChange={(val) => setAssignedChar(val)}
            placeholder={confirmedRoster.length === 0 ? "No confirmed signups" : "Select player…"}
            disabled={confirmedRoster.length === 0}
            options={confirmedRoster.map((s) => ({
              value: s.characterName,
              name: s.characterName,
              className: s.className,
              role: s.role,
            }))}
          />
          <input
            className="lf-input"
            placeholder="Note (e.g. Skull)"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            style={{ width: 140 }}
          />
          <button
            type="button"
            className="lf-btn-primary"
            disabled={!assignedChar}
            onClick={() => void handleAdd()}
          >
            Assign
          </button>
        </div>
      ) : null}

      {rows.length === 0 ? (
        <div className="meta">No boss assignments set yet.</div>
      ) : (
        <div style={{ display: "grid", gap: 4 }}>
          {rows.map((a) => (
            <div
              key={a.id}
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                fontSize: 12,
                padding: "4px 6px",
                borderRadius: 4,
                background: "rgba(255,255,255,0.03)",
              }}
            >
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <strong style={{ color: "#d4a853" }}>{a.bossName}</strong> · {a.slotLabel}:
                <CharacterAvatar name={a.assignedChar} size={18} />
                <strong>{a.assignedChar}</strong>
                {a.note ? <span className="meta"> ({a.note})</span> : null}
              </span>
              {isMember ? (
                <button
                  type="button"
                  className="lf-mini-btn"
                  onClick={() => void handleDelete(a.id)}
                >
                  ×
                </button>
              ) : null}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
