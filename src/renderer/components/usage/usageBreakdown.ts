// Ported from DevBench apps/web/src/components/usage/usageBreakdown.ts.
import type { UsageTokenTotals } from "../../../shared/usage/contracts";
import { formatDateTimeShort, formatHourShort } from "../../../shared/usage/usageFormat";
import {
  isModelCostUnknown,
  type CategoryCost,
  type ModelTotals,
  type SpeedCost,
} from "../../../shared/usage/usageMerge";

import type { ShareSegment } from "./UsageShareBar";

// A 24-hour window across spring-forward opens and closes on the same wall hour; date those two rows.
export function breakdownHourLabel(
  hourStart: string,
  hours: readonly string[],
  timeZone: string,
  hour12: boolean,
  locale?: string,
) {
  const label = (hour: string) => formatHourShort(hour, timeZone, hour12, locale);
  const first = hours[0];
  const last = hours.at(-1);
  const endsCollide =
    first !== undefined && last !== undefined && first !== last && label(first) === label(last);
  return endsCollide && (hourStart === first || hourStart === last)
    ? formatDateTimeShort(hourStart, timeZone, hour12, locale)
    : label(hourStart);
}

export function sortModelsByTokens(models: readonly ModelTotals[]) {
  return [...models].sort(
    (left, right) => right.totalTokens - left.totalTokens || right.costUsd - left.costUsd,
  );
}

/** Unknown cost yields null cost share; unpriced models still have token shares. */
export function modelShare(model: ModelTotals, metric: "cost" | "tokens"): number | null {
  if (metric === "tokens") return model.tokenShare;
  return isModelCostUnknown(model) ? null : model.costShare;
}

/** Returns null without input; cache writes count as misses because input was fully processed. */
export function cacheHitRate({ tokens }: ModelTotals): number | null {
  const input = tokens.uncachedInputTokens + tokens.cachedInputTokens + tokens.cacheCreationTokens;
  return input === 0 ? null : tokens.cachedInputTokens / input;
}

/** Effective USD per million priced tokens, or `null` when none were priced. */
export function costPerMillionTokens(model: ModelTotals): number | null {
  const pricedTokens = model.totalTokens - model.unpricedTokens;
  return pricedTokens <= 0 || isModelCostUnknown(model)
    ? null
    : (model.costUsd / pricedTokens) * 1_000_000;
}

const ink = (percent: number) =>
  `color-mix(in oklab, var(--foreground) ${percent}%, var(--background))`;

const TYPE_COLORS = {
  input: ink(60),
  cacheRead: ink(30),
  cacheWrite: ink(72),
  output: ink(100),
  other: ink(44),
};

export function costTypeSegments(cost: CategoryCost): readonly ShareSegment[] {
  return [
    { label: "Eingabe", value: cost.input, color: TYPE_COLORS.input },
    { label: "Cache-Lesen", value: cost.cacheRead, color: TYPE_COLORS.cacheRead },
    { label: "Cache-Schreiben", value: cost.cacheWrite, color: TYPE_COLORS.cacheWrite },
    { label: "Ausgabe", value: cost.output, color: TYPE_COLORS.output },
    {
      label: "Sonstiges",
      value: cost.unsplit >= 0.005 ? cost.unsplit : 0,
      color: TYPE_COLORS.other,
    },
  ];
}

export function tokenTypeSegments(
  tokens: Omit<UsageTokenTotals, "reasoningTokens">,
): readonly ShareSegment[] {
  return [
    { label: "Eingabe", value: tokens.uncachedInputTokens, color: TYPE_COLORS.input },
    { label: "Cache-Lesen", value: tokens.cachedInputTokens, color: TYPE_COLORS.cacheRead },
    { label: "Cache-Schreiben", value: tokens.cacheCreationTokens, color: TYPE_COLORS.cacheWrite },
    { label: "Ausgabe", value: tokens.outputTokens, color: TYPE_COLORS.output },
  ];
}

export function speedCostSegments(cost: SpeedCost): readonly ShareSegment[] {
  return [
    { label: "Standard", value: cost.standard, color: ink(34) },
    { label: "Schnell", value: cost.fast, color: ink(66) },
    { label: "Ultraschnell", value: cost.ultrafast, color: ink(100) },
  ];
}
