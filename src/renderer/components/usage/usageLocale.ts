// German copy for the shared usage formatters. DevBench routes these strings through gt-react;
// Mindpalace is German-only, so the phrases DevBench's usageFormatCopy / usageLimitsCopy /
// timestampFormat produce are written out here directly.
import type { UsageSource } from "../../../shared/usage/contracts";
import { msg } from "../../../shared/usage/i18n";
import {
  formatRelativeHourShort as formatRelativeHourShortWith,
  usageSourceMessages as usageSourceMessagesWith,
} from "../../../shared/usage/usageFormat";

export const USAGE_LOCALE = "de-DE";
/** German clocks are 24-hour; DevBench reads this from the timestamp-format setting. */
export const USAGE_HOUR12 = false;

export function formatRelativeHourShort(
  hourStart: string,
  relativeTo: string,
  timeZone: string | undefined,
  hour12: boolean,
  locale: string = USAGE_LOCALE,
): string {
  return formatRelativeHourShortWith(
    hourStart,
    relativeTo,
    timeZone,
    hour12,
    (hour, daysAgo) => (daysAgo === 0 ? `heute ${hour}` : `gestern ${hour}`),
    locale,
  );
}

export function usageSourceMessages(sources: readonly UsageSource[]): readonly string[] {
  return usageSourceMessagesWith(sources, (count) =>
    msg(
      "{count, plural, one {{count} fehlerhafter oder widersprüchlicher Nutzungseintrag wurde übersprungen; die Nutzung ist eventuell unvollständig.} other {{count} fehlerhafte oder widersprüchliche Nutzungseinträge wurden übersprungen; die Nutzung ist eventuell unvollständig.}}",
      { count },
    ),
  );
}

export function sessionsLabel(count: number, formatted: string): string {
  return count === 1 ? `${formatted} Sitzung` : `${formatted} Sitzungen`;
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** DevBench usageLimitsCopy.formatDuration: "2d 5h" / "3h 12m" / "12m". */
export function formatDuration(ms: number): string {
  const remaining = Math.max(0, ms);
  const days = Math.floor(remaining / DAY);
  const hours = Math.floor((remaining % DAY) / HOUR);
  const minutes = Math.floor((remaining % HOUR) / MINUTE);
  if (days > 0) return `${days} T. ${hours} Std.`;
  if (hours > 0) return `${hours} Std. ${minutes} Min.`;
  return `${minutes} Min.`;
}

/** DevBench timestampFormat.formatUpcomingTimestamp: today "14:30", tomorrow "morgen um 14:30". */
export function formatUpcomingTimestamp(isoDate: string, nowMs: number = Date.now()): string {
  const date = new Date(isoDate);
  if (Number.isNaN(date.getTime())) return "";
  const time = new Intl.DateTimeFormat(USAGE_LOCALE, { hour: "2-digit", minute: "2-digit" }).format(
    date,
  );
  const dayIndex = (value: Date) =>
    Math.floor(
      Date.UTC(value.getFullYear(), value.getMonth(), value.getDate()) / DAY,
    );
  const dayDiff = dayIndex(date) - dayIndex(new Date(nowMs));
  if (dayDiff === 0) return time;
  if (dayDiff === 1) return `morgen um ${time}`;
  const sameYear = date.getFullYear() === new Date(nowMs).getFullYear();
  const day = new Intl.DateTimeFormat(USAGE_LOCALE, {
    day: "numeric",
    month: "numeric",
    ...(sameYear ? {} : { year: "numeric" }),
  }).format(date);
  return `${day} ${time}`;
}
