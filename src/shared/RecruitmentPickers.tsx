import React, { useMemo } from "react";

export const WOW_CLASS_SPECS: Array<{
  name: string;
  color: string;
  specs: string[];
}> = [
  { name: "Warrior", color: "#c69b6d", specs: ["Arms", "Fury", "Protection"] },
  { name: "Paladin", color: "#f48cba", specs: ["Holy", "Protection", "Retribution"] },
  { name: "Hunter", color: "#aad372", specs: ["Beast Mastery", "Marksmanship", "Survival"] },
  { name: "Rogue", color: "#fff468", specs: ["Assassination", "Combat", "Subtlety"] },
  { name: "Priest", color: "#e5e7eb", specs: ["Discipline", "Holy", "Shadow"] },
  { name: "Shaman", color: "#0070dd", specs: ["Elemental", "Enhancement", "Restoration"] },
  { name: "Mage", color: "#3fc7eb", specs: ["Arcane", "Fire", "Frost"] },
  { name: "Warlock", color: "#8788ee", specs: ["Affliction", "Demonology", "Destruction"] },
  { name: "Druid", color: "#ff7c0a", specs: ["Balance", "Feral", "Restoration"] },
];

const WEEK_DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;

export function parseRoleTags(raw: string): string[] {
  return raw
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
}

export const ClassSpecNeedsPicker: React.FC<{
  value: string;
  onChange: (next: string) => void;
}> = ({ value, onChange }) => {
  const selected = useMemo(() => new Set(parseRoleTags(value)), [value]);

  function toggle(label: string) {
    const next = new Set(selected);
    if (next.has(label)) {
      next.delete(label);
    } else {
      next.add(label);
    }
    onChange(Array.from(next).join(", "));
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ fontSize: 12, fontWeight: 600, color: "#e5e7eb" }}>
        Classes &amp; Specs Needed
        {selected.size > 0 ? (
          <span style={{ color: "#d4a853", marginLeft: 6 }}>({selected.size} selected)</span>
        ) : null}
      </div>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fill, minmax(195px, 1fr))",
          gap: 6,
        }}
      >
        {WOW_CLASS_SPECS.map((cls) => (
          <div
            key={cls.name}
            style={{
              padding: "6px 8px",
              borderRadius: 6,
              background: "rgba(15, 23, 42, 0.55)",
              border: "1px solid rgba(148, 163, 184, 0.16)",
              display: "flex",
              flexDirection: "column",
              gap: 4,
            }}
          >
            <div style={{ fontSize: 11, fontWeight: 700, color: cls.color }}>{cls.name}</div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
              {cls.specs.map((spec) => {
                const label = `${spec} ${cls.name}`;
                const active = selected.has(label);
                return (
                  <button
                    key={label}
                    type="button"
                    onClick={() => toggle(label)}
                    style={{
                      padding: "2px 6px",
                      fontSize: 10,
                      borderRadius: 4,
                      cursor: "pointer",
                      border: active
                        ? `1px solid ${cls.color}`
                        : "1px solid rgba(148,163,184,0.22)",
                      background: active ? `${cls.color}28` : "rgba(255,255,255,0.03)",
                      color: active ? "#f9fafb" : "#9ca3af",
                      fontWeight: active ? 700 : 500,
                    }}
                  >
                    {spec}
                  </button>
                );
              })}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
};

function parseRaidSchedule(raw: string): { days: string[]; start: string; end: string } {
  const days: string[] = [];
  const lower = raw.toLowerCase();
  for (const d of WEEK_DAYS) {
    if (new RegExp(`\\b${d.toLowerCase()}`).test(lower)) {
      days.push(d);
    }
  }
  const timeMatch = raw.match(/(\d{1,2}:\d{2})\s*[–-]\s*(\d{1,2}:\d{2})/);
  const start = timeMatch ? timeMatch[1].padStart(5, "0") : "20:00";
  const end = timeMatch ? timeMatch[2].padStart(5, "0") : "23:00";
  return { days, start, end };
}

function formatRaidSchedule(days: string[], start: string, end: string): string {
  if (days.length === 0) return "";
  return `${days.join("/")} ${start}–${end}`;
}

export const WeeklyRaidCalendarPicker: React.FC<{
  value: string;
  onChange: (next: string) => void;
}> = ({ value, onChange }) => {
  const parsed = useMemo(() => parseRaidSchedule(value), [value]);

  function toggleDay(day: string) {
    const set = new Set(parsed.days);
    if (set.has(day)) {
      set.delete(day);
    } else {
      set.add(day);
    }
    const ordered = WEEK_DAYS.filter((d) => set.has(d));
    onChange(formatRaidSchedule(ordered, parsed.start, parsed.end));
  }

  function updateTime(nextStart: string, nextEnd: string) {
    onChange(formatRaidSchedule(parsed.days, nextStart, nextEnd));
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <div style={{ fontSize: 12, fontWeight: 600, color: "#e5e7eb" }}>
        Weekly Raid Calendar
        {value ? (
          <span style={{ color: "#d4a853", marginLeft: 8, fontWeight: 500 }}>{value}</span>
        ) : null}
      </div>
      <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(7, minmax(40px, 1fr))", gap: 4 }}>
          {WEEK_DAYS.map((day) => {
            const active = parsed.days.includes(day);
            return (
              <button
                key={day}
                type="button"
                onClick={() => toggleDay(day)}
                style={{
                  padding: "6px 4px",
                  fontSize: 11,
                  fontWeight: active ? 700 : 500,
                  borderRadius: 6,
                  cursor: "pointer",
                  border: active
                    ? "1px solid rgba(212, 168, 83, 0.85)"
                    : "1px solid rgba(148, 163, 184, 0.22)",
                  background: active
                    ? "rgba(212, 168, 83, 0.22)"
                    : "rgba(15, 23, 42, 0.55)",
                  color: active ? "#f3d999" : "#9ca3af",
                }}
              >
                {day}
              </button>
            );
          })}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 12, color: "#9ca3af" }}>
          <input
            type="time"
            className="lf-input"
            aria-label="Raid start time"
            value={parsed.start}
            onChange={(e) => updateTime(e.target.value, parsed.end)}
            style={{ width: 108, padding: "4px 6px" }}
          />
          <span>to</span>
          <input
            type="time"
            className="lf-input"
            aria-label="Raid end time"
            value={parsed.end}
            onChange={(e) => updateTime(parsed.start, e.target.value)}
            style={{ width: 108, padding: "4px 6px" }}
          />
        </div>
      </div>
    </div>
  );
};
