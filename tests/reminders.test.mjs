import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const r = await loadModule("src/shared/reminders.ts");

test("parseRecurrence / recurrenceToString round-trip and reject junk", () => {
  assert.deepEqual(r.parseRecurrence("weekly"), { kind: "weekly" });
  assert.deepEqual(r.parseRecurrence("weekly:2"), { kind: "weekly", interval: 2 });
  assert.deepEqual(r.parseRecurrence(" Monthly : 3 "), { kind: "monthly", interval: 3 });
  assert.deepEqual(r.parseRecurrence({ kind: "daily", interval: 1 }), { kind: "daily" });
  assert.deepEqual(r.parseRecurrence({ kind: "weekdays", interval: 4 }), { kind: "weekdays" });
  assert.equal(r.parseRecurrence(""), null);
  assert.equal(r.parseRecurrence("jährlich"), null);
  assert.equal(r.parseRecurrence({ kind: "yearly" }), null);
  assert.equal(r.parseRecurrence(null), null);
  assert.equal(r.recurrenceToString({ kind: "weekly", interval: 2 }), "weekly:2");
  assert.equal(r.recurrenceToString(null), "");
  assert.equal(r.recurrenceLabel({ kind: "weekly", interval: 2 }), "Alle 2 Wochen");
  assert.equal(r.recurrenceLabel({ kind: "daily" }), "Täglich");
});

test("nextOccurrence: daily / weekly / weekdays / monthly", () => {
  const today = "2026-12-07"; // Monday
  assert.equal(r.nextOccurrence("2026-12-07", { kind: "daily" }, today), "2026-12-08");
  assert.equal(r.nextOccurrence("2026-12-07", { kind: "daily", interval: 3 }, today), "2026-12-10");
  assert.equal(r.nextOccurrence("2026-12-07", { kind: "weekly" }, today), "2026-12-14");
  assert.equal(r.nextOccurrence("2026-12-07", { kind: "weekly", interval: 2 }, today), "2026-12-21");
  // Friday -> Monday
  assert.equal(r.nextOccurrence("2026-12-11", { kind: "weekdays" }, today), "2026-12-14");
  assert.equal(r.nextOccurrence("2026-12-07", { kind: "weekdays" }, today), "2026-12-08");
  assert.equal(r.nextOccurrence("2026-12-15", { kind: "monthly" }, today), "2027-01-15");
  // end of month is clamped, but the anchor day is kept for the following month
  assert.equal(r.nextOccurrence("2027-01-31", { kind: "monthly" }, "2027-01-31"), "2027-02-28");
  assert.equal(r.nextOccurrence("2026-10-31", { kind: "monthly", interval: 3 }, "2026-10-31"), "2027-01-31");
});

test("nextOccurrence: late completion skips to the future, no due date starts today", () => {
  const today = "2026-12-07";
  assert.equal(r.nextOccurrence("2026-11-30", { kind: "daily" }, today), "2026-12-08");
  assert.equal(r.nextOccurrence("2026-11-23", { kind: "weekly" }, today), "2026-12-14");
  assert.equal(r.nextOccurrence(null, { kind: "weekly" }, today), "2026-12-14");
  // completed early: next is one period after the original due date
  assert.equal(r.nextOccurrence("2026-12-20", { kind: "weekly" }, today), "2026-12-27");
});

test("defaultRemindAt and shiftReminder keep time of day and offset", () => {
  const now = new Date(2026, 11, 7, 12, 0).getTime();
  assert.equal(r.defaultRemindAt("2026-12-08", "09:00", now), new Date(2026, 11, 8, 9, 0).getTime());
  assert.equal(r.defaultRemindAt("2026-12-07", "09:00", now), null, "already past");
  assert.equal(r.defaultRemindAt("2026-12-08", "", now), null, "off");
  assert.equal(r.defaultRemindAt(null, "09:00", now), null);
  // reminder the day before at 17:30 moves with the due date
  const before = new Date(2026, 11, 7, 17, 30).getTime();
  assert.equal(r.shiftReminder(before, "2026-12-08", "2026-12-15", "09:00", now), new Date(2026, 11, 14, 17, 30).getTime());
  assert.equal(r.shiftReminder(null, "2026-12-08", "2026-12-15", "09:00", now), new Date(2026, 11, 15, 9, 0).getTime());
  assert.equal(r.shiftReminder(null, "2026-12-08", "2026-12-15", "", now), null);
});

test("snoozeOptions: sorted, future only, passed 'Heute 18:00' dropped", () => {
  const morning = new Date(2026, 11, 7, 10, 0).getTime(); // Monday
  const ids = r.snoozeOptions(morning).map((o) => o.id);
  assert.deepEqual(ids, ["10m", "1h", "3h", "today18", "tomorrow9", "monday9"]);
  const evening = new Date(2026, 11, 7, 19, 0).getTime();
  const opts = r.snoozeOptions(evening);
  assert.ok(!opts.some((o) => o.id === "today18"));
  for (let i = 1; i < opts.length; i++) assert.ok(opts[i].until > opts[i - 1].until);
  // Sunday evening: "Morgen 9:00" and "Montag 9:00" are the same time -> deduplicated
  const sunday = new Date(2026, 11, 13, 20, 0).getTime();
  const sun = r.snoozeOptions(sunday);
  assert.equal(sun.filter((o) => o.until === new Date(2026, 11, 14, 9, 0).getTime()).length, 1);
  assert.equal(r.notificationSnoozeUntil(2, morning), new Date(2026, 11, 8, 9, 0).getTime());
  assert.equal(r.notificationSnoozeUntil(0, morning), morning + 10 * 60_000);
});

test("scheduledEntries: only set reminders on open, unarchived entries", () => {
  const base = { kind: "aufgabe", done: false, archived: false, remindAt: 1 };
  const list = [
    { ...base, id: "a" },
    { ...base, id: "done", done: true },
    { ...base, id: "arch", archived: true },
    { ...base, id: "none", remindAt: null },
    { ...base, id: "thought", kind: "gedanke", done: true },
  ];
  assert.deepEqual(r.scheduledEntries(list).map((e) => e.id), ["a", "thought"]);
});

test("selectDueReminders: due and not yet shown, too old ones silent, duplicates once", () => {
  const now = 1_000_000_000_000;
  const it = (entryId, at) => ({ entryId, topicId: null, at, title: entryId, body: "" });
  const items = [it("future", now + 60_000), it("due", now - 1000), it("dup", now - 5000), it("dup", now - 5000), it("old", now - 8 * 86_400_000), it("shown", now - 10)];
  const fired = { [r.reminderKey(it("shown", now - 10))]: now - 5 };
  const { fire, silent } = r.selectDueReminders(items, fired, now);
  assert.deepEqual(fire.map((x) => x.entryId), ["dup", "due"]);
  assert.deepEqual(silent.map((x) => x.entryId), ["old"]);
  // snoozing changes `at` -> new key -> fires again
  assert.equal(r.selectDueReminders([it("shown", now - 1)], fired, now).fire.length, 1);
  assert.deepEqual(Object.keys(r.pruneFired({ a: now - 61 * 86_400_000, b: now }, now)), ["b"]);
});
