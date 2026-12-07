// Plain-TypeScript port of DevBench packages/contracts/src/usage.ts (Effect Schemas -> types).
// Names are kept identical so the ported usageMerge / usageFormat / UI code compiles unchanged.

/** Bump for incompatible UsageSummary changes; skipped unknown array variants need no bump. */
export const USAGE_CONTRACT_VERSION = 6 as const;

export const USAGE_MERGE_COMPATIBLE_SINCE = 4 as const;

export type EnvironmentId = string & { readonly __brand?: "EnvironmentId" };

/** Mindpalace has exactly one environment: this machine. */
export const LOCAL_ENVIRONMENT_ID = "local" as EnvironmentId;

export type UsageProviderKind = "claude" | "codex" | "grok" | "cursor" | "opencode" | "antigravity" | "pi" | "muse";

/** "YYYY-MM-DD" */
export type UsageDay = string & { readonly __brand?: "UsageDay" };
const USAGE_DAY_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
export const UsageDay = {
  make(value: string): UsageDay {
    const trimmed = value.trim();
    if (!USAGE_DAY_PATTERN.test(trimmed)) throw new Error(`Invalid UsageDay '${value}'`);
    return trimmed as UsageDay;
  },
  is(value: unknown): value is UsageDay {
    return typeof value === "string" && USAGE_DAY_PATTERN.test(value);
  },
};

export type UsageResolution = "day" | "hour";

export type UsageCostSource = "providerReported" | "modelPriced" | "unpriced";

/** Sum uncached input, cache reads, and cache writes for input totals; reasoning is already included in output. */
export interface UsageTokenTotals {
  readonly uncachedInputTokens: number;
  readonly cachedInputTokens: number;
  readonly cacheCreationTokens: number;
  readonly outputTokens: number;
  readonly reasoningTokens: number;
}

export interface UsageCategoryCost {
  readonly input: number;
  readonly cacheRead: number;
  readonly cacheWrite: number;
  readonly output: number;
}

export interface UsageBucket {
  readonly day: UsageDay;
  /** ISO instant of the hour's start (hourly resolution only). */
  readonly hourStart?: string;
  readonly provider: UsageProviderKind;
  readonly model: string;
  readonly sourcePath?: string;
  readonly totals: UsageTokenTotals;
  readonly costUsd: number;
  readonly cacheSavingsUsd: number;
  readonly categoryCostUsd?: UsageCategoryCost;
  readonly fastCostUsd?: number;
  readonly ultrafastCostUsd?: number;
  readonly speedPremiumUsd?: number;
  readonly costSource: UsageCostSource;
  readonly records: number;
  readonly unpricedRecords: number;
  /** Absent from older servers; merges then estimate it from the unpriced record share. */
  readonly unpricedTokens?: number;
  readonly sessions: number;
}

export interface UsageSourceFingerprint {
  readonly hostId: string;
  readonly provider: UsageProviderKind;
  readonly resolvedHomePath: string;
  /** Transcript directory device:inode distinguishes machines sharing a hostname and home path. */
  readonly volumeId: string;
  readonly physicalSourceId?: string;
}

export type UsageSourceStatus = "ok" | "missing" | "partial" | "failed";

export interface UsageSource {
  readonly fingerprint: UsageSourceFingerprint;
  readonly status: UsageSourceStatus;
  readonly scannedFiles: number;
  readonly skippedFiles: number;
  readonly malformedRecords: number;
  /** Total this count; bucket counts double-count sessions spanning days or models. */
  readonly distinctSessions: number;
  readonly message: string | null;
  /** Cached response during refresh; repeat with awaitRefresh for fresh data. */
  readonly refreshing?: true;
}

export type UsagePricingStatus = "fresh" | "cached" | "unavailable";

export interface UsagePricing {
  readonly status: UsagePricingStatus;
  readonly source: string;
  readonly fetchedAt: string | null;
  readonly knownModels: number;
}

export interface UsageModelSelector {
  readonly provider?: string;
  readonly model: string;
}

export interface UsageModelFilter {
  readonly include?: readonly UsageModelSelector[];
  readonly exclude?: readonly UsageModelSelector[];
}

export interface UsageSummaryInput {
  readonly sinceDay: UsageDay;
  readonly untilDay: UsageDay;
  /** IANA bucketing zone; offsets fail across DST boundaries. */
  readonly timeZone: string;
  readonly resolution?: UsageResolution;
  readonly sinceTime?: string;
  readonly untilTime?: string;
  readonly awaitRefresh?: boolean;
  readonly provisional?: boolean;
  /** Reuse a completed scan covering this window when it finished within this many milliseconds. */
  readonly maxStaleMs?: number;
  readonly modelFilter?: UsageModelFilter;
}

export interface UsageAccessRequest {
  readonly instanceId: string;
  readonly driver: string;
  readonly provider: UsageProviderKind;
  readonly paths: readonly string[];
}

export interface UsageSummary {
  readonly contractVersion: number;
  readonly readAt: string;
  readonly timeZone: string;
  readonly sinceDay: UsageDay;
  readonly untilDay: UsageDay;
  readonly buckets: readonly UsageBucket[];
  readonly sources: readonly UsageSource[];
  readonly pricing: UsagePricing;
  readonly scanDurationMs: number;
  readonly modelFilter?: UsageModelFilter;
  readonly accessRequests?: readonly UsageAccessRequest[];
}
