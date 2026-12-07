// Pure reminder / recurrence logic shared by the renderer (data changes, menus) and main (scheduler).
import type { Entry, Recurrence, ReminderItem } from "./api";

export const MINUTE = 60_000;
export const HOUR = 60 * MINUTE;
const DAY_MS = 24 * HOUR;

/* ---------------- dates (local time) ---------------- */

export function isoOf(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function parseIso(iso: string): Date {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, (m || 1) - 1, d || 1);
}

export function addDaysIso(iso: string, n: number): string {
  const d = parseIso(iso);
  d.setDate(d.getDate() + n);
  return isoOf(d);
}

/** Local timestamp of "YYYY-MM-DD" at "HH:MM". */
export function dateAt(iso: string, hhmm: string): number {
  const d = parseIso(iso);
  const [h, m] = (hhmm || "00:00").split(":").map(Number);
  d.setHours(h || 0, m || 0, 0, 0);
  return d.getTime();
}

export function timeOf(ts: number): string {
  const d = new Date(ts);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function daysBetween(a: string, b: string): number {
  return Math.round((parseIso(b).getTime() - parseIso(a).getTime()) / DAY_MS);
}

/** Default reminder for a task due on `due` at the configured time; null when off or already past. */
export function defaultRemindAt(due: string | null | undefined, time: string | null | undefined, now = Date.now()): number | null {
  if (!due || !time || !/^\d{1,2}:\d{2}$/.test(time)) return null;
  const t = dateAt(due, time);
  return t > now ? t : null;
}

/* ---------------- recurrence ---------------- */

const KINDS = ["daily", "weekly", "monthly", "weekdays"] as const;

/** "weekly", "weekly:2", "" -> Recurrence | null (used for the AI field and select values). */
export function parseRecurrence(raw: unknown): Recurrence | null {
  if (raw && typeof raw === "object") {
    const r = raw as Partial<Recurrence>;
    if (!KINDS.includes(r.kind as (typeof KINDS)[number])) return null;
    const interval = Math.max(1, Math.min(99, Math.round(Number(r.interval) || 1)));
    return interval > 1 && r.kind !== "weekdays" ? { kind: r.kind!, interval } : { kind: r.kind! };
  }
  if (typeof raw !== "string") return null;
  const m = /^\s*(daily|weekly|monthly|weekdays)\s*(?::\s*(\d+))?\s*$/i.exec(raw);
  if (!m) return null;
  return parseRecurrence({ kind: m[1].toLowerCase() as Recurrence["kind"], interval: m[2] ? Number(m[2]) : 1 });
}

export function recurrenceToString(r: Recurrence | null | undefined): string {
  if (!r) return "";
  return r.interval && r.interval > 1 ? `${r.kind}:${r.interval}` : r.kind;
}

export function recurrenceLabel(r: Recurrence | null | undefined): string {
  if (!r) return "Nicht wiederholen";
  const n = r.interval ?? 1;
  switch (r.kind) {
    case "daily":
      return n > 1 ? `Alle ${n} Tage` : "Täglich";
    case "weekdays":
      return "Werktags (Mo–Fr)";
    case "weekly":
      return n > 1 ? `Alle ${n} Wochen` : "Wöchentlich";
    case "monthly":
      return n > 1 ? `Alle ${n} Monate` : "Monatlich";
  }
}

function addMonthsIso(iso: string, months: number, anchorDay: number): string {
  const d = parseIso(iso);
  const target = new Date(d.getFullYear(), d.getMonth() + months, 1);
  const last = new Date(target.getFullYear(), target.getMonth() + 1, 0).getDate();
  target.setDate(Math.min(anchorDay, last));
  return isoOf(target);
}

function step(iso: string, r: Recurrence, anchorDay: number): string {
  const n = Math.max(1, r.interval ?? 1);
  switch (r.kind) {
    case "daily":
      return addDaysIso(iso, n);
    case "weekly":
      return addDaysIso(iso, 7 * n);
    case "monthly":
      return addMonthsIso(iso, n, anchorDay);
    case "weekdays": {
      let next = addDaysIso(iso, 1);
      while ([0, 6].includes(parseIso(next).getDay())) next = addDaysIso(next, 1);
      return next;
    }
  }
}

/**
 * Due date of the next occurrence after completing a task due on `due` (null = today).
 * Always lands after `today`, so a late completion does not create an already overdue task.
 */
export function nextOccurrence(due: string | null, r: Recurrence, today: string): string {
  const base = due ?? today;
  const anchor = parseIso(base).getDate();
  let next = step(base, r, anchor);
  for (let i = 0; next <= today && i < 5000; i++) next = step(next, r, anchor);
  return next;
}

/**
 * Reminder for the next occurrence: keeps the old reminder's time of day and its offset to the
 * due date (e.g. "the day before at 17:00"); without one, falls back to the default time.
 */
export function shiftReminder(remindAt: number | null, oldDue: string | null, newDue: string, defaultTime: string, now = Date.now()): number | null {
  if (remindAt != null) {
    const remindIso = isoOf(new Date(remindAt));
    const offset = oldDue ? daysBetween(oldDue, remindIso) : 0;
    const t = dateAt(addDaysIso(newDue, offset), timeOf(remindAt));
    return t > now ? t : defaultRemindAt(newDue, defaultTime, now);
  }
  return defaultRemindAt(newDue, defaultTime, now);
}

/* ---------------- snooze presets (DevBench-style menu) ---------------- */

export interface SnoozeOption {
  id: string;
  label: string;
  /** Right-aligned detail, e.g. "14:32" or "Di." */
  detail: string;
  until: number;
}

const WD_SHORT = ["So.", "Mo.", "Di.", "Mi.", "Do.", "Fr.", "Sa."];

function clock(ts: number): string {
  const d = new Date(ts);
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** The reminder menu's quick choices, soonest first; passed ones (e.g. "Heute 18:00" at 19:00) are left out. */
export function snoozeOptions(now = Date.now()): SnoozeOption[] {
  const today = isoOf(new Date(now));
  const tomorrow = addDaysIso(today, 1);
  let monday = addDaysIso(today, 1);
  while (parseIso(monday).getDay() !== 1) monday = addDaysIso(monday, 1);
  const raw: SnoozeOption[] = [
    { id: "10m", label: "In 10 Min.", detail: "", until: now + 10 * MINUTE },
    { id: "1h", label: "In 1 Std.", detail: "", until: now + HOUR },
    { id: "3h", label: "In 3 Std.", detail: "", until: now + 3 * HOUR },
    { id: "today18", label: "Heute 18:00", detail: "", until: dateAt(today, "18:00") },
    { id: "tomorrow9", label: "Morgen 9:00", detail: WD_SHORT[parseIso(tomorrow).getDay()], until: dateAt(tomorrow, "09:00") },
    { id: "monday9", label: "Montag 9:00", detail: parseIso(monday).toLocaleDateString("de-DE", { day: "numeric", month: "short" }), until: dateAt(monday, "09:00") },
  ];
  const seen = new Set<number>();
  return raw
    .filter((o) => o.until > now + MINUTE)
    .map((o) => (o.detail ? o : { ...o, detail: clock(o.until) }))
    .filter((o) => (seen.has(o.until) ? false : (seen.add(o.until), true)))
    .sort((a, b) => a.until - b.until);
}

/** "Später" choices on the native notification. */
export const NOTIFICATION_SNOOZE = ["In 10 Min.", "In 1 Std.", "Morgen 9:00"] as const;

export function notificationSnoozeUntil(index: number, now = Date.now()): number {
  if (index === 1) return now + HOUR;
  if (index === 2) return dateAt(addDaysIso(isoOf(new Date(now)), 1), "09:00");
  return now + 10 * MINUTE;
}

/** "heute 9:00", "morgen 9:00", "Mo., 8. Dez., 9:00" */
export function formatReminder(ts: number, now = Date.now()): string {
  const iso = isoOf(new Date(ts));
  const today = isoOf(new Date(now));
  if (iso === today) return `heute ${clock(ts)}`;
  if (iso === addDaysIso(today, 1)) return `morgen ${clock(ts)}`;
  const d = new Date(ts);
  const sameYear = d.getFullYear() === new Date(now).getFullYear();
  return `${d.toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short", ...(sameYear ? {} : { year: "numeric" }) })}, ${clock(ts)}`;
}

/* ---------------- scheduling ---------------- */

/** Entries whose reminder still matters: set, not archived, tasks not done. */
export function scheduledEntries(entries: Entry[]): Entry[] {
  return entries.filter((e) => e.remindAt != null && !e.archived && !(e.kind === "aufgabe" && e.done));
}

export function reminderKey(r: Pick<ReminderItem, "entryId" | "at">): string {
  return `${r.entryId}@${r.at}`;
}

/** Reminders older than this when first seen (app was off for a week) are marked as shown without a notification. */
export const MAX_LATE_MS = 7 * DAY_MS;

/**
 * Picks the reminders to show now: due (at <= now), not shown before. Missed ones within MAX_LATE_MS
 * are caught up (after sleep / restart); older ones are returned as `silent` to be marked shown.
 */
export function selectDueReminders(
  items: ReminderItem[],
  fired: Record<string, number>,
  now: number,
  maxLateMs = MAX_LATE_MS,
): { fire: ReminderItem[]; silent: ReminderItem[] } {
  const fire: ReminderItem[] = [];
  const silent: ReminderItem[] = [];
  const seen = new Set<string>();
  for (const it of [...items].sort((a, b) => a.at - b.at)) {
    const key = reminderKey(it);
    if (it.at > now || fired[key] || seen.has(key)) continue;
    seen.add(key);
    (now - it.at > maxLateMs ? silent : fire).push(it);
  }
  return { fire, silent };
}

/** Drops "shown" markers older than `keepMs`. */
export function pruneFired(fired: Record<string, number>, now: number, keepMs = 60 * DAY_MS): Record<string, number> {
  return Object.fromEntries(Object.entries(fired).filter(([, at]) => now - at < keepMs));
}
