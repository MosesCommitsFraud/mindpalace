// Reminder scheduler: keeps the renderer-pushed schedule, checks every 30 s and on wake, shows native
// notifications with "Erledigt" / "Später" actions and reports interactions back to the renderer.
import { app, Notification, powerMonitor } from "electron";
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { ReminderAction, ReminderItem } from "../src/shared/api";
import { NOTIFICATION_SNOOZE, notificationSnoozeUntil, pruneFired, reminderKey, selectDueReminders } from "../src/shared/reminders";
import { getSettings } from "./settings";

const TICK_MS = 30_000;
/** More due at once (e.g. after a long sleep) are folded into one summary notification. */
const MAX_INDIVIDUAL = 4;

interface Deps {
  icon: () => string | undefined;
  /** Bring the main window to front and deliver an action to the renderer. */
  dispatch: (a: ReminderAction, focus: boolean) => void;
}

let schedule: ReminderItem[] = [];
let fired: Record<string, number> = {};
let deps: Deps | null = null;
/** Keeps shown notifications alive so their click/action handlers are not garbage collected. */
const live = new Map<string, Notification>();

const stateFile = () => path.join(app.getPath("userData"), "reminders.json");

function loadFired() {
  try {
    const raw = JSON.parse(readFileSync(stateFile(), "utf8")) as { fired?: Record<string, number> };
    fired = raw.fired && typeof raw.fired === "object" ? raw.fired : {};
  } catch {
    fired = {};
  }
}

function saveFired() {
  try {
    fired = pruneFired(fired, Date.now());
    const tmp = `${stateFile()}.tmp`;
    writeFileSync(tmp, JSON.stringify({ fired }), "utf8");
    renameSync(tmp, stateFile());
  } catch (e) {
    console.warn("[reminders] could not save state", (e as Error).message);
  }
}

function sanitize(items: unknown): ReminderItem[] {
  if (!Array.isArray(items)) return [];
  return items
    .filter((x): x is ReminderItem => !!x && typeof x === "object" && typeof (x as ReminderItem).entryId === "string" && Number.isFinite((x as ReminderItem).at))
    .map((x) => ({ entryId: x.entryId, topicId: typeof x.topicId === "string" ? x.topicId : null, at: x.at, title: String(x.title ?? "").slice(0, 200), body: String(x.body ?? "").slice(0, 300) }))
    .slice(0, 5000);
}

function show(item: ReminderItem): void {
  const n = new Notification({
    title: item.title || "Erinnerung",
    body: item.body,
    icon: deps?.icon(),
    silent: false,
    // Windows: one button plus a "Später" choice box with its own submit button.
    actions: [
      { type: "button", text: "Erledigt" },
      { type: "selection", text: "Später", items: [...NOTIFICATION_SNOOZE] },
    ],
  });
  const key = reminderKey(item);
  const base = { entryId: item.entryId, topicId: item.topicId };
  n.on("click", () => deps?.dispatch({ type: "open", ...base }, true));
  n.on("action", (details: Electron.Event<Electron.NotificationActionEventParams>, legacyIndex?: number, legacySelection?: number) => {
    const actionIndex = details?.actionIndex ?? legacyIndex ?? 0;
    const selectionIndex = details?.selectionIndex ?? legacySelection ?? -1;
    if (selectionIndex >= 0 || actionIndex === 1) deps?.dispatch({ type: "snooze", ...base, until: notificationSnoozeUntil(Math.max(0, selectionIndex)) }, false);
    else deps?.dispatch({ type: "done", ...base }, false);
    live.delete(key);
  });
  n.on("close", () => live.delete(key));
  n.on("failed", (_e, err) => console.warn("[reminders] notification failed", err));
  live.set(key, n);
  n.show();
  console.log(`[reminders] notify "${item.title}" (${new Date(item.at).toISOString()})`);
}

function showSummary(items: ReminderItem[]): void {
  const n = new Notification({
    title: `${items.length} weitere Erinnerungen`,
    body: items.slice(0, 4).map((i) => i.title).join("\n"),
    icon: deps?.icon(),
  });
  n.on("click", () => deps?.dispatch({ type: "open", entryId: items[0].entryId, topicId: items[0].topicId }, true));
  live.set(`summary@${Date.now()}`, n);
  n.show();
  console.log(`[reminders] notify summary (${items.length})`);
}

export function tick(now = Date.now()): ReminderItem[] {
  const { fire, silent } = selectDueReminders(schedule, fired, now);
  if (!fire.length && !silent.length) return [];
  for (const it of [...fire, ...silent]) fired[reminderKey(it)] = now;
  const enabled = getSettings().notifications.enabled && Notification.isSupported();
  if (enabled && fire.length) {
    fire.slice(0, MAX_INDIVIDUAL).forEach(show);
    if (fire.length > MAX_INDIVIDUAL) showSummary(fire.slice(MAX_INDIVIDUAL));
  }
  saveFired();
  return enabled ? fire : [];
}

export function setSchedule(items: unknown): void {
  schedule = sanitize(items);
  tick();
}

export function testNotification(): boolean {
  if (!Notification.isSupported()) return false;
  const n = new Notification({ title: "Mindpalace", body: "So sehen Erinnerungen aus. Klick öffnet den Eintrag.", icon: deps?.icon() });
  live.set(`test@${Date.now()}`, n);
  n.show();
  console.log("[reminders] test notification");
  return true;
}

export function initReminders(d: Deps): void {
  deps = d;
  loadFired();
  setInterval(() => tick(), TICK_MS);
  // After sleep / lock the interval may have been suspended: check right away.
  powerMonitor.on("resume", () => setTimeout(() => tick(), 2000));
  powerMonitor.on("unlock-screen", () => tick());
}
