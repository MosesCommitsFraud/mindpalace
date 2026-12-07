// Custom date picker (replaces the native <input type="date"> / "datetime-local"): a trigger that shows the date
// the way the app writes it, and a popover with quick picks, a month grid (Monday first) and optionally a time.
import { CalendarIcon, ChevronLeftIcon, ChevronRightIcon, XIcon } from "lucide-react";
import { useState } from "react";
import { cn } from "../lib/cn";
import { todayIso } from "../lib/model";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";

const WEEKDAYS = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];

const iso = (d: Date) => todayIso(d);
const parse = (s: string) => new Date(s + "T00:00:00");
const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);

/** The next given weekday (1 = Monday … 0 = Sunday), never today. */
function nextWeekday(day: number, from = new Date()): Date {
  const diff = (day - from.getDay() + 7) % 7 || 7;
  return addDays(from, diff);
}

function label(date: string, time?: string): string {
  const d = parse(date);
  const sameYear = d.getFullYear() === new Date().getFullYear();
  const text = d.toLocaleDateString("de-DE", { weekday: "short", day: "numeric", month: "short", ...(sameYear ? {} : { year: "numeric" }) });
  return time ? `${text}, ${time}` : text;
}

/** 6×7 grid of days starting on the Monday on/before the 1st of the month. */
function monthGrid(year: number, month: number): Date[] {
  const first = new Date(year, month, 1);
  const start = addDays(first, -((first.getDay() + 6) % 7));
  return Array.from({ length: 42 }, (_, i) => addDays(start, i));
}

export function DatePicker({
  value,
  onChange,
  withTime = false,
  min,
  placeholder = "Kein Datum",
  clearable = true,
  className,
  ariaLabel,
}: {
  /** "YYYY-MM-DD", or "YYYY-MM-DDTHH:mm" with withTime; "" = none. */
  value: string;
  onChange: (v: string) => void;
  withTime?: boolean;
  /** Earliest selectable day ("YYYY-MM-DD"). */
  min?: string;
  placeholder?: string;
  clearable?: boolean;
  className?: string;
  ariaLabel?: string;
}) {
  const [open, setOpen] = useState(false);
  const date = value.slice(0, 10);
  const time = withTime ? value.slice(11, 16) || "09:00" : "";
  const shown = date ? parse(date) : new Date();
  const [cursor, setCursor] = useState({ y: shown.getFullYear(), m: shown.getMonth() });
  const today = todayIso();

  const pick = (d: string, close = !withTime) => {
    onChange(withTime ? `${d}T${time}` : d);
    if (close) setOpen(false);
  };
  const disabled = (d: string) => !!min && d < min;

  const quick: [string, Date][] = [
    ["Heute", new Date()],
    ["Morgen", addDays(new Date(), 1)],
    ["Nächster Montag", nextWeekday(1)],
    ["In einer Woche", addDays(new Date(), 7)],
  ];

  return (
    <Popover
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (o) setCursor({ y: shown.getFullYear(), m: shown.getMonth() });
      }}
    >
      <PopoverTrigger
        aria-label={ariaLabel}
        className={cn(
          "inline-flex h-7.5 min-w-0 cursor-pointer items-center gap-2 rounded-lg border border-input bg-background px-2.5 text-left text-sm text-foreground shadow-xs/5 outline-none sm:h-6.5 dark:bg-input/32",
          "hover:bg-accent/50 focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/24 data-popup-open:border-ring",
          className,
        )}
      >
        <CalendarIcon className="size-3.5 shrink-0 text-muted-foreground" />
        <span className={cn("min-w-0 flex-1 truncate", !date && "text-muted-foreground")}>{date ? label(date, withTime ? time : undefined) : placeholder}</span>
        {clearable && date && (
          <span
            role="button"
            tabIndex={-1}
            aria-label="Datum entfernen"
            className="-me-1 grid size-4 shrink-0 place-items-center rounded-sm text-muted-foreground hover:bg-accent hover:text-foreground"
            onClick={(e) => {
              e.stopPropagation();
              e.preventDefault();
              onChange("");
            }}
          >
            <XIcon className="size-3" />
          </span>
        )}
      </PopoverTrigger>
      <PopoverPopup align="start" padding="compact" className="w-68">
        <div data-slot="date-picker" className="flex flex-col gap-2 select-none">
          <div className="grid grid-cols-2 gap-1">
            {quick.map(([l, d]) => {
              const v = iso(d);
              return (
                <Button key={l} size="xs" variant={v === date ? "secondary" : "ghost-muted"} className="justify-start" disabled={disabled(v)} onClick={() => pick(v, true)}>
                  {l}
                  <span className="ms-auto text-[11px] opacity-60">{d.toLocaleDateString("de-DE", { weekday: "short" })}</span>
                </Button>
              );
            })}
          </div>

          <div className="h-px bg-border" />

          <div className="flex items-center justify-between px-1">
            <span className="text-sm font-medium">{new Date(cursor.y, cursor.m, 1).toLocaleDateString("de-DE", { month: "long", year: "numeric" })}</span>
            <span className="flex gap-0.5">
              <Button size="icon-xs" variant="ghost-muted" aria-label="Vorheriger Monat" onClick={() => setCursor((c) => (c.m === 0 ? { y: c.y - 1, m: 11 } : { y: c.y, m: c.m - 1 }))}>
                <ChevronLeftIcon />
              </Button>
              <Button size="icon-xs" variant="ghost-muted" aria-label="Nächster Monat" onClick={() => setCursor((c) => (c.m === 11 ? { y: c.y + 1, m: 0 } : { y: c.y, m: c.m + 1 }))}>
                <ChevronRightIcon />
              </Button>
            </span>
          </div>

          <div className="grid grid-cols-7 gap-y-0.5 text-center">
            {WEEKDAYS.map((w) => (
              <span key={w} className="pb-1 text-[11px] font-medium text-muted-foreground">
                {w}
              </span>
            ))}
            {monthGrid(cursor.y, cursor.m).map((d) => {
              const v = iso(d);
              const inMonth = d.getMonth() === cursor.m;
              const sel = v === date;
              const off = disabled(v);
              return (
                <button
                  key={v}
                  type="button"
                  disabled={off}
                  onClick={() => pick(v)}
                  className={cn(
                    "mx-auto grid size-8 cursor-pointer place-items-center rounded-md text-sm tabular-nums outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    !inMonth && "text-muted-foreground/50",
                    inMonth && !sel && "hover:bg-accent",
                    v === today && !sel && "font-semibold text-primary ring-1 ring-inset ring-primary/40",
                    sel && "bg-primary font-medium text-primary-foreground",
                    off && "pointer-events-none opacity-30",
                  )}
                >
                  {d.getDate()}
                </button>
              );
            })}
          </div>

          {withTime && (
            <>
              <div className="h-px bg-border" />
              <div className="flex items-center gap-2 px-1">
                <span className="text-xs text-muted-foreground">Uhrzeit</span>
                <Input
                  type="time"
                  size="sm"
                  className="w-24"
                  aria-label="Uhrzeit"
                  value={time}
                  onChange={(e) => e.target.value && onChange(`${date || today}T${e.target.value}`)}
                />
                <Button size="xs" className="ms-auto" disabled={!date} onClick={() => setOpen(false)}>
                  Fertig
                </Button>
              </div>
            </>
          )}
        </div>
      </PopoverPopup>
    </Popover>
  );
}
