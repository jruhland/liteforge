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

type WeekDay = (typeof WEEK_DAYS)[number];
type DayTimeRange = { start: string; end: string };
type DayScheduleMap = Partial<Record<WeekDay, DayTimeRange>>;

const DEFAULT_DAY_TIME: DayTimeRange = { start: "20:00", end: "23:00" };

function parseTimeRange(segment: string): DayTimeRange | null {
  const m = segment.match(/(\d{1,2}:\d{2})\s*[–-]\s*(\d{1,2}:\d{2})/);
  if (!m) return null;
  return {
    start: m[1].padStart(5, "0"),
    end: m[2].padStart(5, "0"),
  };
}

function parseRaidSchedule(raw: string): DayScheduleMap {
  const map: DayScheduleMap = {};
  if (!raw || !raw.trim()) return map;

  // Support both comma/semicolon-separated per-day entries ("Tue 20:00–23:00, Sun 17:00–21:00")
  // and legacy grouped entries ("Tue/Thu 20:00–23:00").
  const fallback = parseTimeRange(raw) ?? DEFAULT_DAY_TIME;
  const segments = raw
    .split(/[,;\n]+/)
    .map((s) => s.trim())
    .filter(Boolean);

  for (const seg of segments) {
    const segLower = seg.toLowerCase();
    const segRange = parseTimeRange(seg) ?? fallback;
    for (const d of WEEK_DAYS) {
      if (new RegExp(`\\b${d.toLowerCase()}`).test(segLower)) {
        map[d] = { ...segRange };
      }
    }
  }
  return map;
}

function formatRaidSchedule(map: DayScheduleMap): string {
  const groups = new Map<string, WeekDay[]>();
  for (const d of WEEK_DAYS) {
    const range = map[d];
    if (!range) continue;
    const key = `${range.start}–${range.end}`;
    const list = groups.get(key) ?? [];
    list.push(d);
    groups.set(key, list);
  }
  if (groups.size === 0) return "";
  return Array.from(groups.entries())
    .map(([range, days]) => `${days.join("/")} ${range}`)
    .join(", ");
}

function formatDurationHours(start: string, end: string): string {
  const [sh, sm] = start.split(":").map(Number);
  const [eh, em] = end.split(":").map(Number);
  if ([sh, sm, eh, em].some((n) => !Number.isFinite(n))) return "";
  let mins = eh * 60 + em - (sh * 60 + sm);
  if (mins <= 0) mins += 24 * 60;
  const hrs = mins / 60;
  return Number.isInteger(hrs) ? `${hrs}h` : `${hrs.toFixed(1).replace(/\.0$/, "")}h`;
}

export const WeeklyRaidCalendarPicker: React.FC<{
  value: string;
  onChange: (next: string) => void;
}> = ({ value, onChange }) => {
  const schedule = useMemo(() => parseRaidSchedule(value), [value]);
  const activeDays = WEEK_DAYS.filter((d) => Boolean(schedule[d]));

  function toggleDay(day: WeekDay) {
    const next: DayScheduleMap = { ...schedule };
    if (next[day]) {
      delete next[day];
    } else {
      // Seed new day from the last configured day's hours for quick setup
      const seed =
        activeDays.length > 0
          ? schedule[activeDays[activeDays.length - 1]] ?? DEFAULT_DAY_TIME
          : DEFAULT_DAY_TIME;
      next[day] = { ...seed };
    }
    onChange(formatRaidSchedule(next));
  }

  function updateDayTime(day: WeekDay, field: "start" | "end", time: string) {
    const cur = schedule[day] ?? DEFAULT_DAY_TIME;
    const next: DayScheduleMap = {
      ...schedule,
      [day]: { ...cur, [field]: time },
    };
    onChange(formatRaidSchedule(next));
  }

  function applyTimeToAll(source: DayTimeRange) {
    const next: DayScheduleMap = {};
    for (const d of activeDays) {
      next[d] = { ...source };
    }
    onChange(formatRaidSchedule(next));
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div style={{ fontSize: 12, fontWeight: 600, color: "#e5e7eb" }}>
        Weekly Raid Calendar
        {value ? (
          <span style={{ color: "#d4a853", marginLeft: 8, fontWeight: 500 }}>{value}</span>
        ) : null}
      </div>

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(7, minmax(40px, 1fr))",
          gap: 4,
          maxWidth: 420,
        }}
      >
        {WEEK_DAYS.map((day) => {
          const active = Boolean(schedule[day]);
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

      {activeDays.length > 0 ? (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {activeDays.map((day) => {
            const range = schedule[day] ?? DEFAULT_DAY_TIME;
            const dur = formatDurationHours(range.start, range.end);
            return (
              <div
                key={day}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  flexWrap: "wrap",
                  fontSize: 12,
                  color: "#9ca3af",
                }}
              >
                <span
                  style={{
                    width: 34,
                    fontWeight: 700,
                    color: "#f3d999",
                  }}
                >
                  {day}
                </span>
                <input
                  type="time"
                  className="lf-input"
                  aria-label={`${day} raid start time`}
                  value={range.start}
                  onChange={(e) => updateDayTime(day, "start", e.target.value)}
                  style={{ width: 108, padding: "4px 6px" }}
                />
                <span>to</span>
                <input
                  type="time"
                  className="lf-input"
                  aria-label={`${day} raid end time`}
                  value={range.end}
                  onChange={(e) => updateDayTime(day, "end", e.target.value)}
                  style={{ width: 108, padding: "4px 6px" }}
                />
                {dur ? (
                  <span
                    className="meta"
                    style={{ fontSize: 11, minWidth: 28, color: "#cbd5e1" }}
                  >
                    {dur}
                  </span>
                ) : null}
                {activeDays.length > 1 ? (
                  <button
                    type="button"
                    className="lf-mini-btn"
                    title={`Copy ${day}'s hours to all selected days`}
                    onClick={() => applyTimeToAll(range)}
                    style={{ fontSize: 11, padding: "3px 7px" }}
                  >
                    Apply to all
                  </button>
                ) : null}
                <button
                  type="button"
                  className="lf-mini-btn"
                  aria-label={`Remove ${day}`}
                  onClick={() => toggleDay(day)}
                  style={{ fontSize: 11, padding: "3px 7px" }}
                >
                  ×
                </button>
              </div>
            );
          })}
        </div>
      ) : null}
    </div>
  );
};
