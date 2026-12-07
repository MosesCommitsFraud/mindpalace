// Ported from DevBench apps/web/src/components/usage/usageProviders.ts.
// Mindpalace reads only Claude Code and Codex transcripts, so PROVIDER_ORDER lists just those two;
// the presentation table keeps every UsageProviderKind so shared usage types stay exhaustive.
import type { ProviderId } from "../../../shared/api";
import type { UsageProviderKind } from "../../../shared/usage/contracts";

import type { UsageMetric } from "./usageShortcuts";

type UsageProviderPresentation = {
  readonly label: string;
  readonly color: string;
  /** Mindpalace's provider id, which picks the logo; null for providers Mindpalace never reads. */
  readonly driverKind: ProviderId | null;
};

export const PROVIDER_PRESENTATION = {
  codex: {
    label: "Codex",
    color: "var(--contrast-foreground)",
    driverKind: "codex",
  },
  claude: {
    label: "Claude Code",
    color: "#d97757",
    driverKind: "claude",
  },
  grok: {
    label: "Grok",
    color: "color-mix(in oklab, var(--contrast-foreground) 72%, var(--background))",
    driverKind: null,
  },
  cursor: { label: "Grok Build", color: "#8b8b8b", driverKind: null },
  opencode: { label: "OpenCode", color: "#5b9bbd", driverKind: null },
  antigravity: { label: "Antigravity", color: "#8c7bd1", driverKind: null },
  pi: { label: "Pi", color: "#4d9f8a", driverKind: null },
  muse: { label: "Muse Code", color: "#0866ff", driverKind: null },
} satisfies Record<UsageProviderKind, UsageProviderPresentation>;

export const PROVIDER_ORDER: readonly UsageProviderKind[] = ["codex", "claude"];

export function providersWithUsage(
  totals: readonly {
    readonly provider: UsageProviderKind;
    readonly costUsd: number;
    readonly totalTokens: number;
  }[],
): readonly UsageProviderKind[] {
  const active = new Set(
    totals
      .filter((entry) => entry.totalTokens > 0 || entry.costUsd > 0)
      .map((entry) => entry.provider),
  );
  return PROVIDER_ORDER.filter((provider) => active.has(provider));
}

export function rankProvidersByMetric(
  providers: readonly UsageProviderKind[],
  totals: readonly {
    readonly provider: UsageProviderKind;
    readonly costUsd: number;
    readonly totalTokens: number;
  }[],
  metric: UsageMetric,
): readonly UsageProviderKind[] {
  const field = metric === "cost" ? "costUsd" : "totalTokens";
  const value = (provider: UsageProviderKind) =>
    totals.find((entry) => entry.provider === provider)?.[field] ?? 0;
  return [...providers].sort((left, right) => value(right) - value(left));
}
