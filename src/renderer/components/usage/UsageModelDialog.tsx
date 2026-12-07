// Ported from DevBench apps/web/src/components/usage/UsageModelDialog.tsx.
// Mindpalace has no price overrides, so the "Set price" footer action is dropped; the footer
// still says how many tokens have no known price.
import {
  LOCAL_ENVIRONMENT_ID,
  USAGE_CONTRACT_VERSION,
  type UsageSummary,
} from "../../../shared/usage/contracts";
import { formatPercent, formatTokens, formatUsd } from "../../../shared/usage/usageFormat";
import { isModelCostUnknown, mergeUsage, type ModelTotals } from "../../../shared/usage/usageMerge";
import {
  Dialog,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from "../db/dialog";
import { ProviderInstanceIcon } from "./ProviderMark";
import { UsageProviderChart, type UsageChartMetric } from "./UsageProviderChart";
import { UsageShareBar } from "./UsageShareBar";
import {
  cacheHitRate,
  costPerMillionTokens,
  costTypeSegments,
  speedCostSegments,
  tokenTypeSegments,
} from "./usageBreakdown";
import { USAGE_LOCALE } from "./usageLocale";
import { PROVIDER_PRESENTATION } from "./usageProviders";

export interface UsageChartWindow {
  readonly days: readonly string[];
  readonly hours: readonly string[];
  readonly resolution: "day" | "hour";
  readonly timeZone: string;
  readonly referenceTime: string | undefined;
  readonly hour12: boolean;
}

export function UsageModelDialog({
  model,
  summary,
  metric,
  chartWindow,
  onClose,
}: {
  readonly model: ModelTotals;
  readonly summary: UsageSummary;
  readonly metric: UsageChartMetric;
  readonly chartWindow: UsageChartWindow;
  readonly onClose: () => void;
}) {
  const locale = USAGE_LOCALE;
  const usage = mergeUsage(
    [
      {
        environmentId: LOCAL_ENVIRONMENT_ID,
        label: "Lokal",
        summary: {
          ...summary,
          buckets: summary.buckets.filter(
            (bucket) => bucket.provider === model.provider && bucket.model === model.model,
          ),
        },
      },
    ],
    USAGE_CONTRACT_VERSION,
  );
  const providers = [model.provider];
  const presentation = PROVIDER_PRESENTATION[model.provider];
  const costUnknown = isModelCostUnknown(model);
  const hitRate = cacheHitRate(model);
  const perMillion = costPerMillionTokens(model);
  const stats = [
    { label: "Kosten", value: costUnknown ? "Ohne Preis" : formatUsd(model.costUsd, locale) },
    { label: "Tokens", value: formatTokens(model.totalTokens) },
    perMillion === null ? null : { label: "Pro 1 Mio. Tokens", value: formatUsd(perMillion, locale) },
    hitRate === null ? null : { label: "Cache-Treffer", value: formatPercent(hitRate) },
  ].filter((stat) => stat !== null);

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <DialogPopup className="max-w-3xl">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <ProviderInstanceIcon
              driverKind={presentation.driverKind}
              displayName={presentation.label}
              iconClassName="size-5"
            />
            <DialogTitle>{model.model}</DialogTitle>
          </div>
          <DialogDescription>
            {presentation.label}
            {costUnknown ? "" : ` · ${formatPercent(model.costShare)} der Kosten`}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-8">
            <dl className="grid grid-cols-2 gap-x-6 gap-y-4 sm:grid-cols-4">
              {stats.map((stat) => (
                <div key={stat.label} className="flex min-w-0 flex-col gap-0.5">
                  <dt className="text-xs text-muted-foreground">{stat.label}</dt>
                  <dd className="text-2xl font-semibold text-foreground">{stat.value}</dd>
                </div>
              ))}
            </dl>

            {/* Unpriced cost is unknown, not zero, so its trend shows tokens. */}
            <UsageProviderChart
              providers={providers}
              days={chartWindow.days}
              daily={usage.daily}
              hours={chartWindow.hours}
              hourly={usage.hourly}
              metric={costUnknown ? "tokens" : metric}
              referenceTime={chartWindow.referenceTime}
              resolution={chartWindow.resolution}
              timeZone={chartWindow.timeZone}
              hour12={chartWindow.hour12}
            />

            <div className="grid gap-x-10 gap-y-8 sm:grid-cols-2">
              {costUnknown ? null : (
                <UsageShareBar
                  label="Kosten nach Art"
                  segments={costTypeSegments(usage.categoryCost)}
                  format={(value: number) => formatUsd(value, locale)}
                />
              )}
              <UsageShareBar
                label="Tokens nach Art"
                segments={tokenTypeSegments(model.tokens)}
                format={formatTokens}
              />
              {usage.speedCost.fast + usage.speedCost.ultrafast > 0 ? (
                <UsageShareBar
                  label="Kosten nach Tempo"
                  segments={speedCostSegments(usage.speedCost)}
                  format={(value: number) => formatUsd(value, locale)}
                  aside={<SpeedPremium premiumUsd={usage.speedCost.premium} />}
                />
              ) : null}
            </div>
          </div>
        </DialogPanel>
        {model.unpricedTokens > 0 ? (
          <DialogFooter variant="bare" className="items-center sm:justify-between">
            <span className="text-xs text-muted-foreground sm:flex-1">
              {Math.round(model.unpricedTokens) === 1
                ? `${formatTokens(model.unpricedTokens)} Token hat keinen bekannten Preis`
                : `${formatTokens(model.unpricedTokens)} Tokens haben keinen bekannten Preis`}
            </span>
          </DialogFooter>
        ) : null}
      </DialogPopup>
    </Dialog>
  );
}

export function SpeedPremium({ premiumUsd }: { readonly premiumUsd: number }) {
  return (
    <span className="text-xs text-muted-foreground">
      Aufpreis{" "}
      <span className="text-foreground tabular-nums">{formatUsd(premiumUsd, USAGE_LOCALE)}</span>
    </span>
  );
}
