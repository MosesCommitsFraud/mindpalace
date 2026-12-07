// Ported from DevBench packages/shared/src/usageLimits.ts (remainingPercent, elapsedShare,
// paceRemainingPercent, paceOf, resetCountdown) and usageLimitsCopy.ts (formatResetsIn), over
// Mindpalace's UsageWindow (windowMinutes for DevBench's windowDurationMins, resetsAt nullable).
import type { UsageWindow } from "../../../shared/api";
import { formatDuration } from "./usageLocale";

const MINUTE = 60_000;

export function remainingPercent(window: UsageWindow): number {
  return Math.round(100 - Math.max(0, Math.min(100, window.usedPercent)));
}

function resetMillis(window: UsageWindow): number | null {
  if (!window.resetsAt) return null;
  const at = Date.parse(window.resetsAt);
  return Number.isFinite(at) ? at : null;
}

export function elapsedShare(window: UsageWindow, now: number): number | null {
  const resetsAt = resetMillis(window);
  if (resetsAt === null || window.windowMinutes === undefined) return null;
  const length = window.windowMinutes * MINUTE;
  if (length <= 0) return null;
  return Math.max(0, Math.min(1, (length - (resetsAt - now)) / length));
}

// Bars show quota remaining, so even pace tracks time remaining.
export function paceRemainingPercent(window: UsageWindow, now: number): number | null {
  const elapsed = elapsedShare(window, now);
  return elapsed === null ? null : Math.round((1 - elapsed) * 100);
}

export type LimitPace = "ahead" | "on" | "under";

export function paceOf(window: UsageWindow, now: number): LimitPace | null {
  const elapsed = elapsedShare(window, now);
  if (elapsed === null) return null;
  const gap = window.usedPercent - elapsed * 100;
  if (gap > 5) return "ahead";
  if (gap < -5) return "under";
  return "on";
}

type ResetCountdown =
  | { readonly kind: "now" }
  | { readonly kind: "momentarily" }
  | { readonly kind: "in"; readonly ms: number };

export function resetCountdown(window: UsageWindow, now: number): ResetCountdown | null {
  const resetsAt = resetMillis(window);
  if (resetsAt === null) return null;
  if (resetsAt <= now) return { kind: "now" };
  if (resetsAt - now < MINUTE) return { kind: "momentarily" };
  return { kind: "in", ms: resetsAt - now };
}

export function formatResetsIn(
  window: UsageWindow,
  now: number,
  style: "full" | "in" | "refill" = "full",
): string | null {
  const countdown = resetCountdown(window, now);
  if (countdown === null) return null;
  if (countdown.kind === "now") return "wird jetzt zurückgesetzt";
  if (countdown.kind === "momentarily") return "Wird gleich zurückgesetzt";
  const duration = formatDuration(countdown.ms);
  if (style === "in") return `in ${duration}`;
  if (style === "refill") return `↻ ${duration}`;
  return `Reset in ${duration}`;
}
