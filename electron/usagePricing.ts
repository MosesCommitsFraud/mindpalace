// Token pricing, ported from DevBench apps/server/src/usage/usagePricing.ts.
// Rates come from LiteLLM's model_prices_and_context_window.json (the table DevBench prices with):
// a bundled snapshot (electron/usageRatesSnapshot.json, see scripts/make-usage-rates.mjs) is the
// fallback; RatesStore refreshes it online every 24h and caches the document in userData.
import { readFile, rename, writeFile } from "node:fs/promises";
import snapshot from "./usageRatesSnapshot.json";
import type { UsageRecord, UsageSpeed, UsageTotals } from "./usageFormats";

export interface TokenRates {
  readonly inputCostPerToken: number;
  readonly outputCostPerToken: number;
  readonly cacheReadCostPerToken: number;
  readonly cacheCreationCostPerToken: number;
  /** Cache writes with a 1-hour TTL; the 5-minute rate when unpublished. */
  readonly cacheCreation1hCostPerToken: number;
}

interface SpeedRates extends TokenRates {
  readonly fast: TokenRates | null;
  readonly ultrafast: TokenRates | null;
}

/** A request whose prompt exceeds `thresholdTokens` bills every token at this tier. */
interface ContextTier {
  readonly thresholdTokens: number;
  readonly rate: SpeedRates;
}

export interface ModelRate extends SpeedRates {
  /** Sorted by descending threshold. */
  readonly contextTiers: readonly ContextTier[];
}

export type RateTable = ReadonlyMap<string, ModelRate>;

type LiteLlmEntry = Readonly<Record<string, unknown>>;

function finiteNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

// Missing cache rates fall back to input pricing, and a missing 1-hour write rate to the 5-minute one.
function readTokenRates(entry: LiteLlmEntry, suffix: string, standard?: TokenRates, outputFallback?: number): TokenRates | null {
  const input = finiteNumber(entry[`input_cost_per_token${suffix}`]);
  const output = finiteNumber(entry[`output_cost_per_token${suffix}`]) ?? outputFallback ?? null;
  if (input === null || output === null) return null;
  const cacheRate = (
    name: string,
    field: "cacheReadCostPerToken" | "cacheCreationCostPerToken" | "cacheCreation1hCostPerToken",
    fallback = input,
  ) =>
    finiteNumber(entry[`${name}${suffix}`]) ??
    (standard !== undefined && standard.inputCostPerToken > 0 ? (standard[field] / standard.inputCostPerToken) * input : fallback);
  const cacheCreationCostPerToken = cacheRate("cache_creation_input_token_cost", "cacheCreationCostPerToken");
  return {
    inputCostPerToken: input,
    outputCostPerToken: output,
    cacheReadCostPerToken: cacheRate("cache_read_input_token_cost", "cacheReadCostPerToken"),
    cacheCreationCostPerToken,
    cacheCreation1hCostPerToken: cacheRate("cache_creation_input_token_cost_above_1hr", "cacheCreation1hCostPerToken", cacheCreationCostPerToken),
  };
}

function scaleTokenRates(rates: TokenRates, multiple: number): TokenRates {
  return {
    inputCostPerToken: rates.inputCostPerToken * multiple,
    outputCostPerToken: rates.outputCostPerToken * multiple,
    cacheReadCostPerToken: rates.cacheReadCostPerToken * multiple,
    cacheCreationCostPerToken: rates.cacheCreationCostPerToken * multiple,
    cacheCreation1hCostPerToken: rates.cacheCreation1hCostPerToken * multiple,
  };
}

function fastMultiplier(entry: LiteLlmEntry): number | null {
  const specific = entry["provider_specific_entry"];
  if (typeof specific !== "object" || specific === null) return null;
  const fast = finiteNumber((specific as Record<string, unknown>)["fast"]);
  return fast !== null && fast > 0 ? fast : null;
}

function readSpeedRates(entry: LiteLlmEntry, standard: TokenRates, suffix = ""): SpeedRates {
  const multiple = fastMultiplier(entry);
  return {
    ...standard,
    fast: multiple === null ? readTokenRates(entry, `${suffix}_priority`, standard) : scaleTokenRates(standard, multiple),
    ultrafast: readTokenRates(entry, `${suffix}_ultrafast`, standard),
  };
}

const CONTEXT_TIER_INPUT_KEY = /^input_cost_per_token_above_(\d{1,7})k_tokens(?:_priority|_ultrafast)?$/;

// Fields a tier omits fall back to base rates, so a priority-only tier still prices standard requests at base.
function readContextTiers(entry: LiteLlmEntry, base: TokenRates): ContextTier[] {
  const thresholds = new Set<string>();
  for (const key of Object.keys(entry)) {
    const match = CONTEXT_TIER_INPUT_KEY.exec(key);
    if (match !== null) thresholds.add(match[1]!);
  }
  return [...thresholds]
    .map((threshold) => {
      const suffix = `_above_${threshold}k_tokens`;
      const standard = readTokenRates(entry, suffix, base, base.outputCostPerToken) ?? base;
      return { thresholdTokens: Number(threshold) * 1_000, rate: readSpeedRates(entry, standard, suffix) };
    })
    .sort((a, b) => b.thresholdTokens - a.thresholdTokens);
}

// LiteLLM prefixes for the model makers' own APIs; their price beats a cloud's or reseller's for a bare name.
const FIRST_PARTY_PROVIDERS = new Set(["anthropic", "deepseek", "gemini", "meta", "mistral", "openai", "xai"]);

/** Drops models missing input or output rates to avoid understating cost. */
export function parseRateTable(document: unknown): RateTable {
  const table = new Map<string, ModelRate>();
  if (typeof document !== "object" || document === null) return table;

  for (const [name, raw] of Object.entries(document as Record<string, unknown>)) {
    if (typeof raw !== "object" || raw === null) continue;
    const entry = raw as LiteLlmEntry;
    const standard = readTokenRates(entry, "");
    if (standard === null) continue;
    const key = normalizeRateKey(name);
    if (key.length === 0) continue;
    table.set(key, { ...readSpeedRates(entry, standard), contextTiers: readContextTiers(entry, standard) });
  }

  const aliasCandidates = new Map<string, { rate: ModelRate | null; firstParty: boolean }>();
  for (const [key, rate] of table) {
    const slash = key.indexOf("/");
    const alias = slash === -1 ? bedrockBaseModelName(key) : bareModelName(key);
    if (alias.length === 0 || alias === key || table.has(alias)) continue;
    const firstParty = slash !== -1 && FIRST_PARTY_PROVIDERS.has(key.slice(0, slash));
    const held = aliasCandidates.get(alias);
    if (held === undefined || (firstParty && !held.firstParty)) {
      aliasCandidates.set(alias, { rate, firstParty });
    } else if (held.rate !== null && firstParty === held.firstParty) {
      aliasCandidates.set(alias, { rate: mergeAliasRate(held.rate, rate), firstParty });
    }
  }
  for (const [alias, { rate }] of aliasCandidates) {
    if (rate !== null) table.set(alias, rate);
  }
  return table;
}

function sameTokenRates(a: TokenRates | null, b: TokenRates | null): boolean {
  if (a === null || b === null) return a === b;
  return (
    a.inputCostPerToken === b.inputCostPerToken &&
    a.outputCostPerToken === b.outputCostPerToken &&
    a.cacheReadCostPerToken === b.cacheReadCostPerToken &&
    a.cacheCreationCostPerToken === b.cacheCreationCostPerToken &&
    a.cacheCreation1hCostPerToken === b.cacheCreation1hCostPerToken
  );
}

// Resellers often omit speed and context tiers, so a missing tier fills from the other entry instead of conflicting.
function mergeSpeedRates(a: SpeedRates, b: SpeedRates): SpeedRates | null {
  const fast = a.fast ?? b.fast;
  const ultrafast = a.ultrafast ?? b.ultrafast;
  if (!sameTokenRates(a, b) || !sameTokenRates(fast, b.fast ?? fast) || !sameTokenRates(ultrafast, b.ultrafast ?? ultrafast)) {
    return null;
  }
  return { ...a, fast, ultrafast };
}

function mergeContextTiers(a: readonly ContextTier[], b: readonly ContextTier[]): readonly ContextTier[] | null {
  if (a.length === 0) return b;
  if (b.length === 0) return a;
  if (a.length !== b.length) return null;
  const merged: ContextTier[] = [];
  for (const [index, tier] of a.entries()) {
    const other = b[index]!;
    const rate = mergeSpeedRates(tier.rate, other.rate);
    if (tier.thresholdTokens !== other.thresholdTokens || rate === null) return null;
    merged.push({ thresholdTokens: tier.thresholdTokens, rate });
  }
  return merged;
}

function mergeAliasRate(a: ModelRate, b: ModelRate): ModelRate | null {
  const speeds = mergeSpeedRates(a, b);
  const contextTiers = mergeContextTiers(a.contextTiers, b.contextTiers);
  return speeds === null || contextTiers === null ? null : { ...speeds, contextTiers };
}

function promptTokens(totals: UsageTotals): number {
  return totals.uncachedInputTokens + totals.cachedInputTokens + totals.cacheCreationTokens;
}

// A tier without the requested speed keeps the base tier's rate for that speed.
function ratesAt(rate: ModelRate, speed: UsageSpeed, totals: UsageTotals, modelCalls?: number): TokenRates {
  // Tiers apply per request; a multi-call turn sums its calls, so compare the average.
  const prompt = promptTokens(totals) / Math.max(1, modelCalls ?? 1);
  const tier = rate.contextTiers.find((t) => prompt > t.thresholdTokens)?.rate;
  if (speed === "standard") return tier ?? rate;
  return tier?.[speed] ?? rate[speed] ?? tier ?? rate;
}

function normalizeRateKey(model: string): string {
  return model.trim().toLowerCase();
}

function bareModelName(key: string): string {
  const slash = key.lastIndexOf("/");
  return slash === -1 ? key : key.slice(slash + 1);
}

// Only Bedrock's base ID gives a bare alias; its regional (us., eu.) and GovCloud IDs carry markups.
function bedrockBaseModelName(key: string): string {
  return key.startsWith("anthropic.") ? key.slice("anthropic.".length) : key;
}

// Price Claude's bracketed context variants at the base tier, the only name the rate table knows.
function stripVariantSuffix(key: string): string {
  const bracket = key.indexOf("[");
  return bracket === -1 ? key : key.slice(0, bracket);
}

// Synthetic messages are unbilled; bare family names are generation-ambiguous and remain unpriced.
const UNPRICEABLE_MODELS = new Set(["<synthetic>", "synthetic", "opus", "sonnet", "haiku", "fable"]);

const resolvedRates = new WeakMap<RateTable, Map<string, ModelRate | null>>();

export function lookupRate(table: RateTable, model: string): ModelRate | null {
  let resolved = resolvedRates.get(table);
  if (resolved === undefined) {
    resolved = new Map();
    resolvedRates.set(table, resolved);
  }
  let rate = resolved.get(model);
  if (rate === undefined) {
    rate = resolveRate(table, model);
    resolved.set(model, rate);
  }
  return rate;
}

function resolveRate(table: RateTable, model: string): ModelRate | null {
  const key = stripVariantSuffix(normalizeRateKey(model));
  const bareName = bareModelName(key);
  if (bareName.length === 0 || UNPRICEABLE_MODELS.has(bareName)) return null;
  return table.get(key) ?? null;
}

export type UsageCostSource = "modelPriced" | "providerReported" | "unpriced";

export interface UsageCategoryCost {
  readonly input: number;
  readonly cacheRead: number;
  readonly cacheWrite: number;
  readonly output: number;
}

export type PricedRecord = Pick<UsageRecord, "model" | "totals" | "cacheCreation1hTokens" | "speed" | "modelCalls" | "reportedCostUsd"> & {
  readonly rateModel?: string;
};

function recordRate(table: RateTable, record: PricedRecord): ModelRate | null {
  const rate = record.rateModel === undefined ? null : lookupRate(table, record.rateModel);
  return rate ?? lookupRate(table, record.model);
}

export interface PricedUsage {
  readonly costUsd: number;
  readonly costSource: UsageCostSource;
  readonly categoryCostUsd: UsageCategoryCost | null;
  readonly speedPremiumUsd: number;
}

export interface PricedUsageWithSavings extends PricedUsage {
  readonly cacheSavingsUsd: number;
}

function costByCategory(record: PricedRecord, rates: TokenRates): UsageCategoryCost {
  const { totals } = record;
  const oneHour = Math.min(record.cacheCreation1hTokens ?? 0, totals.cacheCreationTokens);
  return {
    input: totals.uncachedInputTokens * rates.inputCostPerToken,
    cacheRead: totals.cachedInputTokens * rates.cacheReadCostPerToken,
    cacheWrite: (totals.cacheCreationTokens - oneHour) * rates.cacheCreationCostPerToken + oneHour * rates.cacheCreation1hCostPerToken,
    output: totals.outputTokens * rates.outputCostPerToken,
  };
}

function sumCategories(cost: UsageCategoryCost): number {
  return cost.input + cost.cacheRead + cost.cacheWrite + cost.output;
}

/** Single-pass pricing and cache-savings calculation. Reasoning tokens are part of output; never charged twice. */
export function priceUsageWithCacheSavings(table: RateTable, record: PricedRecord, overrides?: RateTable): PricedUsageWithSavings {
  const { model, totals, reportedCostUsd } = record;
  const override = overrides?.get(model.trim());
  const reported = override === undefined && reportedCostUsd !== null && Number.isFinite(reportedCostUsd) ? reportedCostUsd : null;
  const unsplit = (costUsd: number, costSource: UsageCostSource, savings: number): PricedUsageWithSavings => ({
    costUsd,
    costSource,
    categoryCostUsd: null,
    speedPremiumUsd: 0,
    cacheSavingsUsd: savings,
  });
  const rate = override ?? recordRate(table, record);
  if (rate === null) {
    return reported === null ? unsplit(0, "unpriced", 0) : unsplit(reported, "providerReported", 0);
  }

  const effectiveRates = ratesAt(rate, record.speed, totals, record.modelCalls);
  const savings = totals.cachedInputTokens * (effectiveRates.inputCostPerToken - effectiveRates.cacheReadCostPerToken);
  const listCost = costByCategory(record, effectiveRates);
  const listCostUsd = sumCategories(listCost);
  if (reported !== null && listCostUsd <= 0) return unsplit(reported, "providerReported", savings);
  const premiumUsd =
    record.speed === "standard" ? 0 : listCostUsd - sumCategories(costByCategory(record, ratesAt(rate, "standard", totals, record.modelCalls)));
  const scale = reported === null ? 1 : reported / listCostUsd;
  return {
    costUsd: reported ?? listCostUsd,
    costSource: reported === null ? "modelPriced" : "providerReported",
    categoryCostUsd: {
      input: listCost.input * scale,
      cacheRead: listCost.cacheRead * scale,
      cacheWrite: listCost.cacheWrite * scale,
      output: listCost.output * scale,
    },
    speedPremiumUsd: premiumUsd * scale,
    cacheSavingsUsd: savings,
  };
}

export function priceUsage(table: RateTable, record: PricedRecord, overrides?: RateTable): PricedUsage {
  const { cacheSavingsUsd: _savings, ...priced } = priceUsageWithCacheSavings(table, record, overrides);
  return priced;
}

/** A priceable model the table has no rate for; a newer table may list it. */
export function isUnlistedModel(table: RateTable, model: string): boolean {
  const bareName = bareModelName(stripVariantSuffix(normalizeRateKey(model)));
  return bareName.length > 0 && !UNPRICEABLE_MODELS.has(bareName) && lookupRate(table, model) === null;
}

/* ------------------------------------------------------------------ */
/* Rate table source (bundled snapshot + 24h online refresh)           */
/* ------------------------------------------------------------------ */

const LITELLM_RATES_URL = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
const LITELLM_RATES_API_URL = "https://api.github.com/repos/BerriAI/litellm/contents/model_prices_and_context_window.json?ref=main";
const RATES_TTL_MS = 24 * 60 * 60 * 1000;
const RATES_REFRESH_FLOOR_MS = 60 * 1000;

let snapshotTable: RateTable | null = null;
export function snapshotRates(): RateTable {
  snapshotTable ??= parseRateTable((snapshot as { document: unknown }).document);
  return snapshotTable;
}

export interface RatesStoreOptions {
  /** userData/usage-model-rates.json; omit to keep everything in memory. */
  cacheFile?: string;
  /** Omit to never go online (tests). */
  fetch?: typeof fetch;
  now?: () => number;
}

export interface RatesPricingInfo {
  status: "fresh" | "cached" | "unavailable";
  source: string;
  fetchedAt: string | null;
  knownModels: number;
}

/** Bundled snapshot first, then the saved document, refreshed in the background once a day. */
export class RatesStore {
  private table: RateTable = snapshotRates();
  private fetchedAtMs: number | null = null;
  /** True once a table was fetched online by this process. */
  private fresh = false;
  private lastFailedAtMs: number | null = null;
  private loaded: Promise<void> | null = null;
  private refreshing: Promise<void> | null = null;
  private readonly checkedUnlisted = new Set<string>();

  constructor(private readonly opts: RatesStoreOptions = {}) {}

  private now(): number {
    return this.opts.now?.() ?? Date.now();
  }

  private async loadSaved(): Promise<void> {
    if (!this.opts.cacheFile) return;
    try {
      const saved = JSON.parse(await readFile(this.opts.cacheFile, "utf8")) as { fetchedAtMs?: unknown; document?: unknown };
      const parsed = parseRateTable(saved.document);
      if (parsed.size > 0 && typeof saved.fetchedAtMs === "number") {
        this.table = parsed;
        this.fetchedAtMs = saved.fetchedAtMs;
      }
    } catch {
      /* none saved yet */
    }
  }

  private async fetchDocument(url: string, accept: string): Promise<unknown | null> {
    try {
      const res = await this.opts.fetch!(url, { headers: { accept }, signal: AbortSignal.timeout(10_000) });
      if (!res.ok) return null;
      const document = await res.json();
      return parseRateTable(document).size > 0 ? document : null;
    } catch {
      return null;
    }
  }

  private async refresh(): Promise<void> {
    const document =
      (await this.fetchDocument(LITELLM_RATES_URL, "application/json")) ??
      (await this.fetchDocument(LITELLM_RATES_API_URL, "application/vnd.github.raw+json"));
    if (document === null) {
      this.lastFailedAtMs = this.now();
      return;
    }
    this.table = parseRateTable(document);
    this.fetchedAtMs = this.now();
    this.fresh = true;
    this.lastFailedAtMs = null;
    if (this.opts.cacheFile) {
      const tmp = `${this.opts.cacheFile}.tmp`;
      try {
        await writeFile(tmp, JSON.stringify({ fetchedAtMs: this.fetchedAtMs, document }), "utf8");
        await rename(tmp, this.opts.cacheFile);
      } catch {
        /* cache is optional */
      }
    }
  }

  private startRefresh(maxAgeMs: number): void {
    const now = this.now();
    const stale = this.fetchedAtMs === null || now - this.fetchedAtMs >= maxAgeMs;
    const backoff = this.lastFailedAtMs !== null && now - this.lastFailedAtMs < RATES_REFRESH_FLOOR_MS;
    if (stale && !backoff && this.opts.fetch && this.refreshing === null) {
      this.refreshing = this.refresh().finally(() => {
        this.refreshing = null;
      });
    }
  }

  /** Never waits for the network: a stale or missing table refreshes in the background (DevBench awaits a cold fetch). */
  async get(): Promise<RateTable> {
    this.loaded ??= this.loadSaved();
    await this.loaded;
    this.startRefresh(RATES_TTL_MS);
    return this.table;
  }

  /**
   * A scan met models the table does not list: refetch early (once per model against a fresh
   * table, at most once a minute), like DevBench's refreshForUnlistedModels, but in the background.
   */
  noteModels(models: Iterable<string>): void {
    const unlisted = [...models].filter((m) => !this.checkedUnlisted.has(m) && isUnlistedModel(this.table, m));
    if (unlisted.length === 0) return;
    if (this.fetchedAtMs !== null && this.now() - this.fetchedAtMs < RATES_REFRESH_FLOOR_MS) {
      for (const m of unlisted) this.checkedUnlisted.add(m);
      return;
    }
    this.startRefresh(RATES_REFRESH_FLOOR_MS);
  }

  pricing(): RatesPricingInfo {
    const fetchedAtMs = this.fetchedAtMs ?? Date.parse((snapshot as { fetchedAt?: string }).fetchedAt ?? "");
    return {
      status: this.table.size === 0 ? "unavailable" : this.fresh ? "fresh" : "cached",
      source: LITELLM_RATES_URL,
      fetchedAt: Number.isFinite(fetchedAtMs) ? new Date(fetchedAtMs).toISOString() : null,
      knownModels: this.table.size,
    };
  }

  /** For tests / callers that want the fresh table. */
  async whenRefreshed(): Promise<RateTable> {
    if (this.refreshing) await this.refreshing;
    return this.table;
  }
}
