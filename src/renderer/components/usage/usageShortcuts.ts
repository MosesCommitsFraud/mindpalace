// Ported from DevBench apps/web/src/components/usage/usageShortcuts.ts.
// Mindpalace shows Usage inside its settings modal and has no keybinding system, so the
// options keep their shape but carry no shortcut commands.
import type { UsageChartMetric } from "./UsageProviderChart";

export type UsageMetric = UsageChartMetric | "limits";
export const METRIC_OPTIONS = [
  { value: "cost", label: "Kosten" },
  { value: "tokens", label: "Tokens" },
  { value: "limits", label: "Limits" },
] as const satisfies readonly { value: UsageMetric; label: string }[];

export const WINDOW_OPTIONS = [
  { days: 1, label: "24 Std." },
  { days: 7, label: "7 Tage" },
  { days: 30, label: "30 Tage" },
  { days: 90, label: "90 Tage" },
] as const;
