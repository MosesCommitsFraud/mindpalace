// Reminder UI (DevBench snooze look): bell indicator + menu with presets, custom date/time dialog,
// source badge for imported entries, and the renderer side of the main-process scheduler.
import { useEffect, useId, useRef, useState } from "react";
import { BellIcon, BellOffIcon, CalendarClockIcon, Link2Icon, MailIcon, MessageSquareTextIcon, RepeatIcon, TextIcon } from "lucide-react";
import type { Entry, ImportSource, ReminderItem } from "../../shared/api";
import { dateAt, formatReminder, isoOf, recurrenceLabel, scheduledEntries, snoozeOptions, timeOf } from "../../shared/reminders";
import { completeFromReminder, setReminder } from "../lib/actions";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { SOURCE_LABEL } from "../lib/importer";
import { pathLabel } from "../lib/model";
import { getState, useStore } from "../lib/store";
import { select, setView } from "../lib/view";
import { Button } from "./db/button";
import { DatePicker } from "./DatePicker";
import { Dialog, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle, DialogDescription } from "./db/dialog";
import { Input } from "./db/input";
import { Label } from "./db/label";
import { Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuItemDetail, MenuPopup, MenuSeparator, MenuTrigger } from "./db/menu";
import { Hint } from "./Hint";

/* ---------------- menu items (used in the bell menu and the row's "Mehr" submenu) ---------------- */

export function ReminderMenuItems({ entry }: { entry: Entry }) {
  // Resolved while the menu renders, so each opening reads a fresh time (like DevBench's snooze menu).
  const options = snoozeOptions();
  return (
    <>
      <MenuGroup>
        <MenuGroupLabel>Erinnern</MenuGroupLabel>
        {options.map((o) => (
          <MenuItem key={o.id} onClick={() => setReminder(entry.id, o.until)}>
            {o.label}
            <MenuItemDetail>{o.detail}</MenuItemDetail>
          </MenuItem>
        ))}
      </MenuGroup>
      <MenuSeparator />
      <MenuItem
        onClick={async () => {
          const at = await requestCustomReminder(entry);
          if (at) setReminder(entry.id, at);
        }}
      >
        <CalendarClockIcon />
        Benutzerdefiniert …
      </MenuItem>
      {entry.remindAt != null && (
        <MenuItem onClick={() => setReminder(entry.id, null)}>
          <BellOffIcon />
          Erinnerung entfernen
          <MenuItemDetail>{formatReminder(entry.remindAt)}</MenuItemDetail>
        </MenuItem>
      )}
    </>
  );
}

/** Bell + time in the row's meta line; click opens the reminder menu. Past reminders are not shown. */
export function ReminderBell({ entry }: { entry: Entry }) {
  const [, force] = useState(0);
  const upcoming = entry.remindAt != null && entry.remindAt > Date.now() && !(entry.kind === "aufgabe" && entry.done);
  // Re-render when the reminder passes, so the bell disappears without other changes.
  useEffect(() => {
    if (!upcoming || entry.remindAt == null) return;
    const ms = entry.remindAt - Date.now() + 500;
    if (ms > 2 ** 31 - 1) return;
    const t = setTimeout(() => force((n) => n + 1), ms);
    return () => clearTimeout(t);
  }, [upcoming, entry.remindAt]);
  if (!upcoming) return null;
  return (
    <Menu>
      <Hint label={`Erinnerung ${formatReminder(entry.remindAt!)}`}>
        <MenuTrigger
          onClick={(e) => e.stopPropagation()}
          className="inline-flex h-5 cursor-pointer items-center gap-1 rounded-sm px-1 text-xs whitespace-nowrap text-foreground/70 tabular-nums outline-none hover:bg-accent hover:text-foreground data-popup-open:bg-accent"
          aria-label="Erinnerung"
        >
          <BellIcon className="size-3" />
          {shortWhen(entry.remindAt!)}
        </MenuTrigger>
      </Hint>
      <MenuPopup align="end">
        <ReminderMenuItems entry={entry} />
      </MenuPopup>
    </Menu>
  );
}

function shortWhen(ts: number): string {
  const s = formatReminder(ts);
  // "Mo., 8. Dez., 9:00" -> "8. Dez." keeps the meta line short; today/tomorrow show the time.
  if (s.startsWith("heute") || s.startsWith("morgen")) return s;
  return new Date(ts).toLocaleDateString("de-DE", { day: "numeric", month: "short" });
}

export function RecurrenceMark({ entry }: { entry: Entry }) {
  if (!entry.recurrence || entry.done) return null;
  return (
    <Hint label={`Wiederholt sich: ${recurrenceLabel(entry.recurrence)}`}>
      <span className="inline-flex h-5 items-center text-foreground/60" aria-label={recurrenceLabel(entry.recurrence)}>
        <RepeatIcon className="size-3" />
      </span>
    </Hint>
  );
}

const SOURCE_ICON: Record<ImportSource, typeof MailIcon> = { outlook: MailIcon, mail: MailIcon, teams: MessageSquareTextIcon, web: Link2Icon, text: TextIcon };

export function SourceBadge({ entry, className }: { entry: Entry; className?: string }) {
  if (!entry.source) return null;
  const Icon = SOURCE_ICON[entry.source];
  return (
    <Hint label={entry.original || `Importiert aus ${SOURCE_LABEL[entry.source]}`}>
      <span className={cn("inline-flex h-5 items-center text-muted-foreground", className)} aria-label={`Aus ${SOURCE_LABEL[entry.source]}`}>
        <Icon className="size-3.5" />
      </span>
    </Hint>
  );
}

/* ---------------- custom date/time dialog (DevBench CustomSnoozeDialog) ---------------- */

type Req = { entry: Entry; resolve: (at: number | null) => void };
let request: Req | null = null;
const reqListeners = new Set<() => void>();

export function requestCustomReminder(entry: Entry): Promise<number | null> {
  request?.resolve(null);
  return new Promise((resolve) => {
    request = { entry, resolve };
    for (const l of reqListeners) l();
  });
}

function finish(at: number | null) {
  const r = request;
  request = null;
  for (const l of reqListeners) l();
  r?.resolve(at);
}

export function CustomReminderDialogHost() {
  const [, force] = useState(0);
  useEffect(() => {
    const l = () => force((n) => n + 1);
    reqListeners.add(l);
    return () => {
      reqListeners.delete(l);
    };
  }, []);
  return request ? <CustomReminderDialog key={request.entry.id} entry={request.entry} /> : null;
}

function CustomReminderDialog({ entry }: { entry: Entry }) {
  const id = useId();
  const initial = entry.remindAt && entry.remindAt > Date.now() ? entry.remindAt : entry.due ? dateAt(entry.due, "09:00") : Date.now() + 3_600_000;
  const start = initial > Date.now() ? initial : Date.now() + 3_600_000;
  const [date, setDate] = useState(isoOf(new Date(start)));
  const [time, setTime] = useState(timeOf(start));
  const [error, setError] = useState<string | null>(null);
  return (
    <Dialog open onOpenChange={(open) => !open && finish(null)}>
      <DialogPopup className="sm:max-w-md">
        <form
          className="flex min-h-0 flex-col"
          onSubmit={(e) => {
            e.preventDefault();
            const at = /^\d{4}-\d{2}-\d{2}$/.test(date) && /^\d{2}:\d{2}$/.test(time) ? dateAt(date, time) : NaN;
            if (!Number.isFinite(at) || at <= Date.now()) return setError("Wähle ein Datum und eine Uhrzeit in der Zukunft.");
            finish(at);
          }}
        >
          <DialogHeader>
            <DialogTitle>Erinnerung</DialogTitle>
            <DialogDescription className="truncate">Wann soll Mindpalace an „{entry.title}“ erinnern?</DialogDescription>
          </DialogHeader>
          <DialogPanel>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div className="flex min-w-0 flex-col items-stretch gap-2 text-sm font-medium">
                Datum
                <DatePicker
                  className="h-8 w-full sm:h-8"
                  ariaLabel="Datum"
                  clearable={false}
                  min={isoOf(new Date())}
                  value={date}
                  onChange={(v) => (setDate(v), setError(null))}
                />
              </div>
              <Label className="flex min-w-0 flex-col items-stretch" htmlFor={`${id}-time`}>
                Uhrzeit
                <Input nativeInput id={`${id}-time`} type="time" required value={time} onChange={(e) => (setTime(e.target.value), setError(null))} />
              </Label>
            </div>
            {error && <p className="text-xs text-destructive-foreground">{error}</p>}
          </DialogPanel>
          <DialogFooter>
            <Button type="button" variant="ghost" onClick={() => finish(null)}>
              Abbrechen
            </Button>
            <Button type="submit">Erinnern</Button>
          </DialogFooter>
        </form>
      </DialogPopup>
    </Dialog>
  );
}

/* ---------------- scheduler bridge ---------------- */

export function buildSchedule(entries: Entry[]): ReminderItem[] {
  const d = derived(getState().data);
  return scheduledEntries(entries).map((e) => {
    const due = e.due ? `fällig ${new Date(e.due + "T00:00:00").toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short" })}` : "";
    return {
      entryId: e.id,
      topicId: e.topicId,
      at: e.remindAt!,
      title: e.title || "Erinnerung",
      body: [pathLabel(d.idx, e.topicId), due, e.recurrence ? recurrenceLabel(e.recurrence) : ""].filter(Boolean).join("\n"),
    };
  });
}

/** Pushes the reminder list to main on every data change and applies notification actions. */
export function useReminderSync() {
  const data = useStore((s) => s.data);
  const ready = useStore((s) => s.ready && !!s.settings?.dataDir);
  const last = useRef("");
  useEffect(() => {
    if (!ready) return;
    const t = setTimeout(() => {
      const items = buildSchedule(data.entries);
      const json = JSON.stringify(items);
      if (json === last.current) return;
      last.current = json;
      window.mindpalace.reminders.setSchedule(items);
    }, 300);
    return () => clearTimeout(t);
  }, [data, ready]);

  useEffect(
    () =>
      window.mindpalace.reminders.onAction((a) => {
        const exists = getState().data.entries.some((e) => e.id === a.entryId);
        if (!exists) return;
        if (a.type === "done") completeFromReminder(a.entryId);
        else if (a.type === "snooze") setReminder(a.entryId, a.until);
        else {
          setView({ settingsOpen: false });
          select(a.topicId ? { type: "topic", id: a.topicId } : { type: "unsorted" });
          setView((v) => ({ focusEntry: a.entryId, expanded: { ...v.expanded, [a.entryId]: true } }));
        }
      }),
    [],
  );
}
