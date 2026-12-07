// Ported from DevBench apps/web/src/components/usage/UsagePage.tsx (strings in German).
//
// DevBench mounts this page in its own AppRouteModal (header with the topbar content and a close
// button). Mindpalace shows it as the "Nutzung" page inside the settings modal, which already has
// its own close button, so UsageSettingsPage renders DevBench's usage header strip without
// AppRouteModalClose, followed by the same ScrollArea + WorkspacePageContainer width="wide" body.
//
// Dropped against DevBench: the environment filter and everything multi-environment (one local
// environment here), usage access prompts, model price overrides ("Model prices" menu item and the
// model dialog's "Set price"), ChatGPT shared usage, and the usage keyboard shortcuts.
import { ChevronDownIcon, InfoIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import type { UsageProviderKind, UsageSummaryInput } from "../../../shared/usage/contracts";
import {
  enumerateDays,
  enumerateHourStarts,
  formatCount,
  formatDateTimeShort,
  formatDayShort,
  formatPercent,
  formatTokens,
  formatUsd,
  makeWindow,
} from "../../../shared/usage/usageFormat";
import {
  isModelCostUnknown,
  type DailyTotals,
  type HourlyTotals,
  type MergedUsage,
} from "../../../shared/usage/usageMerge";
import { cn } from "../../lib/cn";
import { refreshUsage, useProviders } from "../../lib/providers";
import { Button, InlineButton } from "../db/button";
import { Menu, MenuCheckboxItem, MenuPopup, MenuSeparator, MenuTrigger } from "../db/menu";
import { Popover, PopoverPopup, PopoverTrigger } from "../db/popover";
import { ScrollArea } from "../db/scroll-area";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "../db/select";
import {
  WorkspaceBreadcrumb,
  WorkspaceBreadcrumbItem,
  WorkspaceBreadcrumbSeparator,
} from "../db/settings/SettingsBreadcrumb";
import { WorkspacePageContainer } from "../db/settings/settingsLayout";
import { Toggle, ToggleGroup } from "../db/toggle-group";
import { ProviderMark } from "./ProviderMark";
import { RefreshIcon } from "./RefreshIcon";
import { Skeleton } from "./skeleton";
import { UsageLimitsSection } from "./UsageLimits";
import { SpeedPremium, UsageModelDialog } from "./UsageModelDialog";
import { UsageProviderChart } from "./UsageProviderChart";
import { UsageShareBar } from "./UsageShareBar";
import {
  breakdownHourLabel,
  costTypeSegments,
  modelShare,
  sortModelsByTokens,
  speedCostSegments,
  tokenTypeSegments,
} from "./usageBreakdown";
import { sessionsLabel, USAGE_HOUR12, USAGE_LOCALE, usageSourceMessages } from "./usageLocale";
import {
  readUsagePagePreferences,
  saveUsagePagePreferences,
  type UsagePagePreferences,
} from "./usagePagePreferences";
import {
  PROVIDER_ORDER,
  PROVIDER_PRESENTATION,
  providersWithUsage,
  rankProvidersByMetric,
} from "./usageProviders";
import { METRIC_OPTIONS, WINDOW_OPTIONS, type UsageMetric } from "./usageShortcuts";
import { useLocalUsage, type ShownUsage } from "./useLocalUsage";

function isUsageMetric(value: string | null | undefined): value is UsageMetric {
  return METRIC_OPTIONS.some((option) => option.value === value);
}

function isUsageWindowDays(value: number): value is UsagePagePreferences["windowDays"] {
  return WINDOW_OPTIONS.some((option) => option.days === value);
}

function usageLoading(showingKept: boolean, refreshingUsage: boolean) {
  // One local environment: it either has the shown window's answer or it is loading every provider.
  const loading = showingKept || refreshingUsage;
  return { partial: loading, everyProvider: loading, providers: new Set<UsageProviderKind>() };
}

export function UsageSettingsPage() {
  const [preferences, setPreferences] = useState(readUsagePagePreferences);
  const hour12 = USAGE_HOUR12;
  const locale = USAGE_LOCALE;
  const [windowSelection, setWindowSelection] = useState(() => ({
    days: preferences.windowDays,
    window: makeWindow(
      preferences.windowDays,
      undefined,
      preferences.windowDays === 1 ? "hour" : "day",
    ),
  }));
  const metric = preferences.metric;
  const showingLimits = metric === "limits";
  const [refreshTarget, setRefreshTarget] = useState<UsageSummaryInput | null>(null);
  const [refreshingLimits, setRefreshingLimits] = useState(false);
  const [limitsNow, setLimitsNow] = useState(() => Date.now());
  const refreshingLimitsRef = useRef(false);
  const [selectedModelKey, setSelectedModelKey] = useState<string | null>(null);
  const hiddenProviders = new Set(preferences.hiddenProviders);
  const { days: windowDays, window } = windowSelection;
  const isPast24Hours = windowDays === 1;
  const { shown, error, stale } = useLocalUsage(window, hiddenProviders);
  const limitsUsage = useProviders((p) => p.usage);
  const refreshingUsage = refreshTarget === window && stale && error === null;
  const isRefreshing = showingLimits ? refreshingLimits : refreshingUsage;
  const shownWindow = shown?.window ?? window;
  const shownHourly = shownWindow.resolution === "hour";
  const showingKept = shown !== null && shown.window !== window;

  const updatePreferences = (patch: Partial<UsagePagePreferences>) => {
    const nextPreferences = { ...preferences, ...patch };
    setPreferences(nextPreferences);
    saveUsagePagePreferences(nextPreferences);
  };
  const selectWindow = (days: number) => {
    if (!isUsageWindowDays(days)) return;
    updatePreferences({ windowDays: days });
    setWindowSelection({
      days,
      window: makeWindow(days, undefined, days === 1 ? "hour" : "day"),
    });
  };
  const selectMetric = (nextMetric: UsageMetric) => {
    if (nextMetric === "limits") setLimitsNow(Date.now());
    updatePreferences({ metric: nextMetric });
  };
  const refreshLimits = () => {
    if (refreshingLimitsRef.current) return;
    refreshingLimitsRef.current = true;
    setRefreshingLimits(true);
    // Settled so the timestamp still advances when a refresh throws.
    void refreshUsage()
      .catch((cause: unknown) => console.error("Could not refresh usage limits.", cause))
      .finally(() => {
        refreshingLimitsRef.current = false;
        setRefreshingLimits(false);
        setLimitsNow(Date.now());
      });
  };

  const refreshWindow = () => {
    if (showingLimits) {
      refreshLimits();
      return;
    }
    if (refreshingUsage) return;
    // A new window object makes useLocalUsage read again; the figures stay up, dimmed, meanwhile.
    const nextWindow = makeWindow(windowDays, undefined, isPast24Hours ? "hour" : "day");
    setWindowSelection({ days: windowDays, window: nextWindow });
    setRefreshTarget(nextWindow);
  };

  // Refreshes provider limits when the Limits view opens, as DevBench does on connect.
  useEffect(() => {
    if (showingLimits) refreshLimits();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only on entering the Limits view
  }, [showingLimits]);

  const days = enumerateDays(shownWindow.sinceDay, shownWindow.untilDay);
  const hours =
    shownWindow.sinceTime === undefined || shownWindow.untilTime === undefined
      ? []
      : enumerateHourStarts(shownWindow.sinceTime, shownWindow.untilTime);

  const windowLabel =
    shownHourly && shownWindow.sinceTime !== undefined && shownWindow.untilTime !== undefined
      ? `${formatDateTimeShort(shownWindow.sinceTime, shownWindow.timeZone, hour12, locale)} bis ${formatDateTimeShort(shownWindow.untilTime, shownWindow.timeZone, hour12, locale)}`
      : `${formatDayShort(shownWindow.sinceDay, locale)} bis ${formatDayShort(shownWindow.untilDay, locale)}`;
  const windowOptionLabel = WINDOW_OPTIONS.find((option) => option.days === windowDays)?.label;
  const metricOptionLabel = METRIC_OPTIONS.find((option) => option.value === metric)?.label;
  const refreshLabel = showingLimits ? "Limits aktualisieren" : "Nutzung aktualisieren";
  const topbarContent = (
    <div className="grid w-full min-w-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 py-2 @4xl/usage-header:flex">
      <WorkspaceBreadcrumb ariaLabel="Nutzung" className="min-w-0">
        <WorkspaceBreadcrumbItem>
          <h1>Nutzung</h1>
        </WorkspaceBreadcrumbItem>
        <WorkspaceBreadcrumbSeparator />
        <WorkspaceBreadcrumbItem current className="min-w-10">
          <UsageProviderFilter
            hiddenProviders={hiddenProviders}
            onChange={(next) => updatePreferences({ hiddenProviders: next })}
          />
        </WorkspaceBreadcrumbItem>
      </WorkspaceBreadcrumb>
      {!showingLimits ? (
        <span className="hidden min-w-0 truncate text-xs text-muted-foreground @7xl/usage-header:block">
          {windowLabel}
        </span>
      ) : null}
      <div className="ms-auto hidden shrink-0 items-center justify-end gap-2 @4xl/usage-header:flex">
        {/* Limits are always current, so they have no period. The period sits before the metric
            tabs so dropping it never moves them. */}
        {showingLimits ? null : (
          <ToggleGroup
            aria-label="Zeitraum"
            variant="segmented"
            value={[String(windowDays)]}
            onValueChange={(next) => {
              const value = next[0];
              if (value) selectWindow(Number(value));
            }}
          >
            {WINDOW_OPTIONS.map((option) => (
              <Toggle key={option.days} value={String(option.days)} title={option.label}>
                {option.label}
              </Toggle>
            ))}
          </ToggleGroup>
        )}
        <ToggleGroup
          aria-label="Kennzahl"
          variant="segmented"
          value={[metric]}
          onValueChange={(next) => {
            const value = next[0];
            if (isUsageMetric(value)) selectMetric(value);
          }}
        >
          {METRIC_OPTIONS.map((option) => (
            <Toggle key={option.value} value={option.value} title={option.label}>
              {option.label}
            </Toggle>
          ))}
        </ToggleGroup>
        <Button
          onClick={refreshWindow}
          aria-label={refreshLabel}
          title={refreshLabel}
          aria-busy={isRefreshing}
          disabled={isRefreshing}
          size="icon-sm"
          variant="ghost"
        >
          <RefreshIcon size="sm" refreshing={isRefreshing} />
        </Button>
      </div>
      <div className="ms-auto flex shrink-0 items-center justify-end gap-1 @4xl/usage-header:hidden">
        {showingLimits ? null : (
          <Select value={String(windowDays)} onValueChange={(value) => selectWindow(Number(value))}>
            <SelectTrigger
              aria-label="Zeitraum"
              size="compact"
              variant="ghost"
              className="w-auto min-w-0"
            >
              <SelectValue>{windowOptionLabel}</SelectValue>
            </SelectTrigger>
            <SelectPopup align="end" alignItemWithTrigger={false}>
              {WINDOW_OPTIONS.map((option) => (
                <SelectItem key={option.days} value={String(option.days)}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectPopup>
          </Select>
        )}
        <Select
          value={metric}
          onValueChange={(value) => {
            if (isUsageMetric(value)) selectMetric(value);
          }}
        >
          <SelectTrigger
            aria-label="Kennzahl"
            size="compact"
            variant="ghost"
            className="w-auto min-w-0"
          >
            <SelectValue>{metricOptionLabel}</SelectValue>
          </SelectTrigger>
          <SelectPopup align="end" alignItemWithTrigger={false}>
            {METRIC_OPTIONS.map((option) => (
              <SelectItem key={option.value} value={option.value}>
                {option.label}
              </SelectItem>
            ))}
          </SelectPopup>
        </Select>
        <Button
          onClick={refreshWindow}
          aria-label={refreshLabel}
          aria-busy={isRefreshing}
          disabled={isRefreshing}
          size="icon-sm"
          variant="ghost"
        >
          <RefreshIcon size="sm" refreshing={isRefreshing} />
        </Button>
      </div>
    </div>
  );

  const selectedModel =
    selectedModelKey === null || shown === null
      ? undefined
      : shown.merged.models.find(
          (candidate) => `${candidate.provider}:${candidate.model}` === selectedModelKey,
        );

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <header className="@container/usage-header flex min-h-12 shrink-0 items-center gap-1 border-b ps-5 pe-2">
        {topbarContent}
      </header>

      <ScrollArea className="min-h-0 flex-1" observeContent>
        <WorkspacePageContainer width="wide">
          {showingLimits ? (
            <UsageLimitsSection
              usage={limitsUsage}
              hiddenProviders={hiddenProviders}
              now={limitsNow}
            />
          ) : shown === null && error === null ? (
            <UsageSkeleton />
          ) : shown === null ? (
            <div className="space-y-2 py-12 text-center text-sm text-muted-foreground">
              <p>{error}</p>
            </div>
          ) : (
            <UsageOverview
              shown={shown}
              error={error}
              hour12={hour12}
              days={days}
              hours={hours}
              showingKept={showingKept}
              metric={metric === "tokens" ? "tokens" : "cost"}
              refreshingUsage={refreshingUsage}
              onSelectModel={setSelectedModelKey}
            />
          )}
        </WorkspacePageContainer>
      </ScrollArea>
      {showingLimits || selectedModel === undefined || shown === null ? null : (
        <UsageModelDialog
          model={selectedModel}
          summary={shown.summary}
          metric={metric === "tokens" ? "tokens" : "cost"}
          chartWindow={{
            days,
            hours,
            resolution: shownHourly ? "hour" : "day",
            timeZone: shownWindow.timeZone,
            referenceTime: shownWindow.untilTime,
            hour12,
          }}
          onClose={() => setSelectedModelKey(null)}
        />
      )}
    </div>
  );
}

function UsageOverview({
  shown,
  error,
  hour12,
  days,
  hours,
  showingKept,
  metric,
  refreshingUsage,
  onSelectModel,
}: {
  readonly shown: ShownUsage;
  readonly error: string | null;
  readonly hour12: boolean;
  readonly days: readonly string[];
  readonly hours: readonly string[];
  readonly showingKept: boolean;
  readonly metric: "tokens" | "cost";
  readonly refreshingUsage: boolean;
  readonly onSelectModel: (key: string) => void;
}) {
  const locale = USAGE_LOCALE;
  const { merged, window: shownWindow } = shown;
  const [breakdown, setBreakdown] = useState<"model" | "time">("model");
  const shownHourly = shownWindow.resolution === "hour";
  const loading = usageLoading(showingKept, refreshingUsage);
  const loadingPartial = loading.partial === true;
  const loadingProviders = new Set(
    PROVIDER_ORDER.filter((provider) => loading.everyProvider || loading.providers.has(provider)),
  );
  const providersWithData = new Set(providersWithUsage(merged.providers));
  const activeProviders = [...PROVIDER_ORDER].filter(
    (provider) => providersWithData.has(provider) || loading.providers.has(provider),
  );
  const chartLoadingProviders = new Set(
    activeProviders.filter((provider) => loadingProviders.has(provider)),
  );
  const sourceMessages = [
    ...(error === null ? [] : [error]),
    ...usageSourceMessages(shown.summary.sources),
  ];
  const breakdownPeriods: readonly (DailyTotals | HourlyTotals)[] = [
    ...(shownHourly ? merged.hourly : merged.daily),
  ].reverse();
  const breakdownModels =
    breakdown === "model" && metric === "tokens"
      ? sortModelsByTokens(merged.models)
      : merged.models;
  const breakdownPeak = breakdownModels.reduce(
    (peak, model) => Math.max(peak, metric === "tokens" ? model.totalTokens : model.costUsd),
    0,
  );
  const rankedProviders = rankProvidersByMetric(activeProviders, merged.providers, metric);

  return (
    <div aria-busy={loadingPartial} className="flex flex-col gap-6">
      {sourceMessages.map((message) => (
        <p key={message} className="mb-4 text-sm text-muted-foreground">
          {message}
        </p>
      ))}
      <section className="grid gap-6 lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)]">
        <div className="flex min-w-0 flex-col gap-5">
          <div className="flex flex-col gap-1">
            <p
              className={cn(
                "text-4xl font-semibold text-foreground tabular-nums",
                figureClass(loadingPartial),
              )}
            >
              {metric === "cost"
                ? formatUsd(merged.costUsd, locale)
                : formatTokens(merged.totalTokens)}
            </p>
            <p className="inline-flex items-center gap-1 text-xs text-muted-foreground">
              <span>
                <span className={figureClass(loadingPartial)}>
                  {sessionsLabel(merged.sessions, formatCount(merged.sessions, locale))}
                </span>
                {metric === "cost" && " · API-Schätzung"}
              </span>
              {metric === "cost" && merged.costQuality.unpricedShare > 0 && (
                <Popover>
                  <PopoverTrigger
                    openOnHover
                    render={<InlineButton tone="muted" />}
                    aria-label="Details zu Nutzung ohne Preis"
                  >
                    <InfoIcon className="size-3" aria-hidden />
                  </PopoverTrigger>
                  <PopoverPopup side="top" tooltipStyle>
                    Die API-Schätzung lässt {formatPercent(merged.costQuality.unpricedShare)} der
                    Einträge ohne Preis aus.
                  </PopoverPopup>
                </Popover>
              )}
            </p>
          </div>

          {rankedProviders.map((provider) => {
            const totals = merged.providers.find((entry) => entry.provider === provider);
            const share = metric === "cost" ? (totals?.costShare ?? 0) : (totals?.tokenShare ?? 0);
            const providerSessions = totals?.sessions ?? 0;
            const sessionLabel = sessionsLabel(
              providerSessions,
              formatCount(providerSessions, locale),
            );
            const providerLoading = loadingProviders.has(provider);
            const awaitingData = providerLoading && !providersWithData.has(provider);
            return (
              <div key={provider} className="flex flex-col gap-1">
                <dl className="flex items-baseline justify-between gap-4">
                  <dt className="flex min-w-0 items-center gap-2 text-sm text-foreground">
                    <span
                      aria-hidden
                      className="size-2 shrink-0 rounded-full"
                      style={{ backgroundColor: PROVIDER_PRESENTATION[provider].color }}
                    />
                    <ProviderMark provider={provider} className="size-4" />
                    <span className="flex min-w-0 items-baseline gap-1.5">
                      <span className="truncate">{PROVIDER_PRESENTATION[provider].label}</span>
                      <span
                        className={cn(
                          "shrink-0 whitespace-nowrap text-2xs text-muted-foreground tabular-nums",
                          figureClass(providerLoading),
                          awaitingData && "invisible",
                        )}
                      >
                        {sessionLabel}
                      </span>
                    </span>
                  </dt>
                  <dd
                    className={cn(
                      "shrink-0 text-sm font-medium text-foreground tabular-nums",
                      figureClass(providerLoading),
                    )}
                  >
                    {awaitingData
                      ? "-"
                      : metric === "cost"
                        ? formatUsd(totals?.costUsd ?? 0, locale)
                        : formatTokens(totals?.totalTokens ?? 0)}
                  </dd>
                </dl>
                <p
                  className={cn(
                    "text-xs text-muted-foreground",
                    figureClass(providerLoading),
                    awaitingData && "invisible",
                  )}
                >
                  {metric === "cost"
                    ? `${formatPercent(share)} der Kosten · ${formatTokens(totals?.totalTokens ?? 0)} ${Math.round(totals?.totalTokens ?? 0) === 1 ? "Token" : "Tokens"}`
                    : `${formatPercent(share)} der Tokens · ${formatUsd(totals?.costUsd ?? 0, locale)}`}
                </p>
              </div>
            );
          })}
        </div>

        <div className="flex min-w-0 flex-col gap-3">
          <h2 className="text-sm font-medium text-foreground">
            {shownHourly
              ? metric === "tokens"
                ? "Verarbeitete Tokens pro Stunde"
                : "Kosten pro Stunde"
              : metric === "tokens"
                ? "Verarbeitete Tokens pro Tag"
                : "Kosten pro Tag"}
          </h2>
          <UsageProviderChart
            providers={activeProviders}
            loadingProviders={chartLoadingProviders}
            days={days}
            daily={merged.daily}
            hours={hours}
            hourly={merged.hourly}
            metric={metric}
            referenceTime={shownWindow.untilTime}
            resolution={shownHourly ? "hour" : "day"}
            timeZone={shownWindow.timeZone}
            hour12={hour12}
          />
        </div>
      </section>

      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-medium text-foreground">Summen</h2>
        <dl className="grid grid-cols-2 gap-x-6 gap-y-4 py-1 md:grid-cols-5">
          <Metric
            loading={loadingPartial}
            label="Verarbeitete Tokens"
            value={formatTokens(merged.totalTokens)}
          />
          <Metric
            loading={loadingPartial}
            label="Eingabe aus Cache"
            value={formatTokens(merged.cachedInputTokens)}
          />
          <Metric
            loading={loadingPartial}
            label="Eingabe ohne Cache"
            value={formatTokens(merged.uncachedInputTokens)}
          />
          <Metric
            loading={loadingPartial}
            label="Ausgabe"
            value={formatTokens(merged.outputTokens)}
          />
          <Metric
            loading={loadingPartial}
            label="Cache-Ersparnis"
            value={formatUsd(merged.costQuality.cacheSavingsUsd, locale)}
          />
        </dl>
      </section>

      {merged.totalTokens > 0 ? (
        <section
          className={cn("grid gap-x-12 gap-y-8 lg:grid-cols-2", figureClass(loadingPartial))}
        >
          {metric === "tokens" ? (
            <UsageShareBar
              label="Tokens nach Art"
              segments={tokenTypeSegments(merged)}
              format={formatTokens}
            />
          ) : (
            <>
              <UsageShareBar
                label="Kosten nach Art"
                segments={costTypeSegments(merged.categoryCost)}
                format={(value: number) => formatUsd(value, locale)}
              />
              {merged.speedCost.fast + merged.speedCost.ultrafast > 0 ? (
                <UsageShareBar
                  label="Kosten nach Tempo"
                  segments={speedCostSegments(merged.speedCost)}
                  format={(value: number) => formatUsd(value, locale)}
                  aside={<SpeedPremium premiumUsd={merged.speedCost.premium} />}
                />
              ) : null}
            </>
          )}
        </section>
      ) : null}

      <section className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-sm font-medium text-foreground">Aufschlüsselung</h2>
          <ToggleGroup
            aria-label="Aufschlüsselung"
            variant="segmented"
            value={[breakdown]}
            onValueChange={(next) => {
              const value = next[0];
              if (value === "model" || value === "time") setBreakdown(value);
            }}
          >
            {(
              [
                { value: "model", label: "Modell" },
                { value: "time", label: shownHourly ? "Stunde" : "Tag" },
              ] as const
            ).map((option) => (
              <Toggle key={option.value} value={option.value}>
                {option.label}
              </Toggle>
            ))}
          </ToggleGroup>
        </div>

        {breakdown === "model" ? (
          <BreakdownByModel
            models={breakdownModels}
            peak={breakdownPeak}
            metric={metric}
            loadingProviders={loadingProviders}
            onSelectModel={onSelectModel}
          />
        ) : (
          <div
            className="overflow-x-auto outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
            role="region"
            aria-label="Aufschlüsselung nach Zeit"
            tabIndex={0}
          >
            <table className="w-full text-sm whitespace-nowrap">
              <colgroup>
                <col className="w-2/5" />
              </colgroup>
              <thead>
                <tr className="border-b border-border text-left text-xs text-muted-foreground">
                  <th className="py-2 pl-2 font-normal">{shownHourly ? "Stunde" : "Tag"}</th>
                  {activeProviders.map((provider) => (
                    <th key={provider} className="py-2 pl-4 text-right font-normal">
                      {PROVIDER_PRESENTATION[provider].label}
                    </th>
                  ))}
                  <th className="py-2 pl-4 text-right font-normal">Gesamt</th>
                  <th className="py-2 pr-2 pl-4 text-right font-normal">Tokens</th>
                </tr>
              </thead>
              <tbody>
                {breakdownPeriods.length === 0 ? (
                  <tr>
                    <td
                      colSpan={activeProviders.length + 3}
                      className="py-6 text-center text-muted-foreground"
                    >
                      Keine Aktivität in diesem Zeitraum.
                    </td>
                  </tr>
                ) : (
                  breakdownPeriods.map((period) => (
                    <tr
                      key={"hourStart" in period ? period.hourStart : period.day}
                      className="border-b border-border/50 transition-colors hover:bg-muted/50"
                    >
                      <td className="py-2 pl-2 text-foreground">
                        {"hourStart" in period
                          ? breakdownHourLabel(
                              period.hourStart,
                              hours,
                              shownWindow.timeZone,
                              hour12,
                              locale,
                            )
                          : formatDayShort(period.day, locale)}
                      </td>
                      {activeProviders.map((provider) => (
                        <td
                          key={provider}
                          className={cn(
                            "py-2 pl-4 text-right text-muted-foreground tabular-nums",
                            figureClass(loadingProviders.has(provider)),
                          )}
                        >
                          {formatUsd(period.byProvider.get(provider)?.costUsd ?? 0, locale)}
                        </td>
                      ))}
                      <td
                        className={cn(
                          "py-2 pl-4 text-right text-foreground tabular-nums",
                          figureClass(loadingPartial),
                        )}
                      >
                        {formatUsd(period.costUsd, locale)}
                      </td>
                      <td
                        className={cn(
                          "py-2 pr-2 pl-4 text-right text-muted-foreground tabular-nums",
                          figureClass(loadingPartial),
                        )}
                      >
                        {formatTokens(period.totalTokens)}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}

function BreakdownByModel({
  models,
  peak,
  metric,
  loadingProviders,
  onSelectModel,
}: {
  readonly models: MergedUsage["models"];
  readonly peak: number;
  readonly metric: "tokens" | "cost";
  readonly loadingProviders: ReadonlySet<UsageProviderKind>;
  readonly onSelectModel: (key: string) => void;
}) {
  const locale = USAGE_LOCALE;
  return (
    <table className="w-full text-sm">
      <thead>
        <tr className="border-b border-border text-right text-xs text-muted-foreground">
          <th className="py-2 pr-3 pl-2 text-left font-normal">#</th>
          <th className="w-full py-2 text-left font-normal">Modell</th>
          <th className="py-2 pl-6 font-normal">Kosten</th>
          <th className="hidden py-2 pl-6 font-normal sm:table-cell">Anteil</th>
          <th className="py-2 pr-2 pl-6 font-normal">Tokens</th>
        </tr>
      </thead>
      <tbody>
        {models.length === 0 ? (
          <tr>
            <td colSpan={5} className="py-6 text-center text-muted-foreground">
              Keine Aktivität in diesem Zeitraum.
            </td>
          </tr>
        ) : (
          models.map((model, index) => {
            const key = `${model.provider}:${model.model}`;
            const value = metric === "tokens" ? model.totalTokens : model.costUsd;
            const hasBar = value > 0 && peak > 0;
            const share = modelShare(model, metric);
            const rowFigures = figureClass(loadingProviders.has(model.provider));
            return (
              <tr
                key={key}
                className="relative border-b border-border/50 text-right whitespace-nowrap text-muted-foreground tabular-nums transition-colors hover:bg-muted/50 has-focus-visible:bg-muted/50"
              >
                <td className="py-2.5 pr-3 pl-2 text-left text-xs">{index + 1}</td>
                <td className="py-2.5 text-left whitespace-normal">
                  <button
                    type="button"
                    onClick={() => onSelectModel(key)}
                    className={cn(
                      "flex items-center gap-2 text-left text-foreground outline-none after:absolute after:inset-0",
                      !hasBar && "py-1",
                    )}
                  >
                    <ProviderMark provider={model.provider} className="size-3.5" />
                    {model.model}
                  </button>
                  {hasBar ? (
                    <div aria-hidden className={cn("mt-1.5 h-0.5 max-w-48", rowFigures)}>
                      <div
                        className="h-full rounded-full"
                        style={{
                          width: `max(0.5rem, ${(value / peak) * 100}%)`,
                          backgroundColor: PROVIDER_PRESENTATION[model.provider].color,
                        }}
                      />
                    </div>
                  ) : null}
                </td>
                <td className={cn("py-2.5 pl-6 text-foreground", rowFigures)}>
                  {isModelCostUnknown(model) ? (
                    <span className="text-muted-foreground">Ohne Preis</span>
                  ) : (
                    formatUsd(model.costUsd, locale)
                  )}
                </td>
                <td className={cn("hidden py-2.5 pl-6 sm:table-cell", rowFigures)}>
                  {share === null ? "" : formatPercent(share)}
                </td>
                <td className={cn("py-2.5 pr-2 pl-6", rowFigures)}>
                  {formatTokens(model.totalTokens)}
                </td>
              </tr>
            );
          })
        )}
      </tbody>
    </table>
  );
}

function figureClass(loading: boolean) {
  return cn("transition-opacity", loading && "opacity-40 delay-150");
}

function Metric({
  label,
  value,
  loading,
}: {
  readonly label: string;
  readonly value: string;
  readonly loading: boolean;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd
        className={cn("text-base font-medium text-foreground tabular-nums", figureClass(loading))}
      >
        {value}
      </dd>
    </div>
  );
}

function UsageProviderFilter({
  hiddenProviders,
  onChange,
}: {
  readonly hiddenProviders: ReadonlySet<UsageProviderKind>;
  readonly onChange: (hiddenProviders: readonly UsageProviderKind[]) => void;
}) {
  const visible = PROVIDER_ORDER.filter((provider) => !hiddenProviders.has(provider));
  const label =
    visible.length === PROVIDER_ORDER.length
      ? "Alle Anbieter"
      : visible.length === 0
        ? "Keine Anbieter"
        : visible.length === 1
          ? PROVIDER_PRESENTATION[visible[0]!].label
          : `${visible.length} Anbieter`;

  return (
    <Menu>
      <MenuTrigger render={<InlineButton />} className="group/usage-provider min-w-0 max-w-full">
        <span className="min-w-0 truncate">{label}</span>
        <ChevronDownIcon
          className="size-3.5 shrink-0 text-muted-foreground opacity-60 transition-opacity group-hover/usage-provider:opacity-100 group-focus-visible/usage-provider:opacity-100 group-data-popup-open/usage-provider:opacity-100"
          aria-hidden
        />
      </MenuTrigger>
      <MenuPopup align="start">
        <MenuCheckboxItem
          checked={PROVIDER_ORDER.every((provider) => !hiddenProviders.has(provider))}
          closeOnClick={false}
          onCheckedChange={(checked) => onChange(checked ? [] : PROVIDER_ORDER)}
        >
          Alle Anbieter
        </MenuCheckboxItem>
        <MenuSeparator />
        {PROVIDER_ORDER.map((provider) => (
          <MenuCheckboxItem
            key={provider}
            checked={!hiddenProviders.has(provider)}
            closeOnClick={false}
            onCheckedChange={(checked) =>
              onChange(
                PROVIDER_ORDER.filter((entry) =>
                  entry === provider ? !checked : hiddenProviders.has(entry),
                ),
              )
            }
          >
            <span className="flex min-w-0 items-center gap-2">
              <ProviderMark provider={provider} className="size-3.5" />
              <span className="truncate">{PROVIDER_PRESENTATION[provider].label}</span>
            </span>
          </MenuCheckboxItem>
        ))}
      </MenuPopup>
    </Menu>
  );
}

export function UsageSkeleton() {
  return (
    <>
      <section className="grid gap-6 lg:grid-cols-[minmax(0,18rem)_minmax(0,1fr)]">
        <div className="flex flex-col gap-5">
          <div className="flex flex-col gap-1">
            <Skeleton className="h-10 w-36" />
            <Skeleton className="h-4 w-32" />
          </div>
          {PROVIDER_ORDER.map((provider) => (
            <div key={provider} className="flex flex-col gap-1">
              <div className="flex min-h-5 items-center justify-between gap-4">
                <span className="flex items-center gap-2">
                  <Skeleton shape="pill" className="size-2 shrink-0" />
                  <Skeleton shape="pill" className="size-4 shrink-0" />
                  <Skeleton className="h-3.5 w-20" />
                </span>
                <Skeleton className="h-3.5 w-14" />
              </div>
              <Skeleton className="h-4 w-36" />
            </div>
          ))}
        </div>

        <div className="flex flex-col gap-3">
          <Skeleton className="h-5 w-24" />
          <div className="flex flex-col gap-1">
            <Skeleton className="ml-16 h-56" />
            <Skeleton className="ml-16 h-4" />
          </div>
        </div>
      </section>

      <section className="flex flex-col gap-2">
        <h2 className="text-sm font-medium text-foreground">Summen</h2>
        <MetricSkeletons
          labels={[
            "Verarbeitete Tokens",
            "Eingabe aus Cache",
            "Eingabe ohne Cache",
            "Ausgabe",
            "Cache-Ersparnis",
          ]}
        />
      </section>

      <section className="grid gap-x-12 gap-y-8 lg:grid-cols-2">
        <div className="flex flex-col gap-2.5">
          <Skeleton className="h-5 w-28" />
          <Skeleton className="h-2" />
          <Skeleton className="h-4 w-72" />
        </div>
      </section>

      <section className="flex flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-sm font-medium text-foreground">Aufschlüsselung</h2>
          <Skeleton shape="card" className="h-7 w-28" />
        </div>
        <Skeleton className="h-44" />
      </section>
    </>
  );
}

function MetricSkeletons({ labels }: { readonly labels: readonly string[] }) {
  return (
    <div className="grid grid-cols-2 gap-x-6 gap-y-4 py-1 md:grid-cols-5">
      {labels.map((label) => (
        <div key={label} className="flex flex-col gap-0.5">
          <span className="text-xs text-muted-foreground">{label}</span>
          <Skeleton className="h-6 w-16" />
        </div>
      ))}
    </div>
  );
}
