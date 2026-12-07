// Ported from DevBench apps/web/src/components/usage/UsageLimits.tsx and UsageLimitsPooled.tsx.
// DevBench pools subscription windows across environments and accounts; Mindpalace has one local
// account per provider (ProviderUsage from window.mindpalace.providers.usage()), so every pool here
// has exactly one segment. The layout (provider heading, one card per window with the big
// "x% left" figure, pace icon, segment bar with pace tick and shared hover popover) is DevBench's.
// Dropped: reset credits, account chips, hub/HTTP quota sources, external usage links.
import { AlertTriangleIcon, GaugeIcon, TrendingDownIcon, TrendingUpIcon } from "lucide-react";
import {
  createContext,
  Fragment,
  type ReactNode,
  use,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { Popover as PopoverPrimitive } from "@base-ui/react/popover";

import type { ProviderId, ProviderUsage, UsageWindow } from "../../../shared/api";
import type { UsageProviderKind } from "../../../shared/usage/contracts";
import { Alert, AlertTitle } from "../db/alert";
import { Popover, PopoverCreateHandle, PopoverPopup, PopoverTrigger } from "../db/popover";
import { SharedTooltipTrigger } from "../db/shared-tooltip";
import { observeResize } from "./observeResize";
import { ProviderInstanceIcon } from "./ProviderMark";
import { Skeleton } from "./skeleton";
import {
  formatResetsIn,
  type LimitPace,
  paceOf,
  paceRemainingPercent,
  remainingPercent,
} from "./usageLimitMath";
import { formatUpcomingTimestamp } from "./usageLocale";
import { PROVIDER_ORDER, PROVIDER_PRESENTATION } from "./usageProviders";

const PACE: Record<LimitPace, { readonly label: string; readonly icon: typeof GaugeIcon }> = {
  ahead: {
    label: "Über dem Tempo: Verbrauch schneller, als das Zeitfenster vergeht",
    icon: TrendingUpIcon,
  },
  on: { label: "Im Tempo des Zeitfensters", icon: GaugeIcon },
  under: {
    label: "Unter dem Tempo: Reserve für den Rest des Zeitfensters",
    icon: TrendingDownIcon,
  },
};

export function barColor(driver: ProviderId): string {
  const presentation = Object.values(PROVIDER_PRESENTATION).find(
    (entry) => entry.driverKind === driver,
  );
  return presentation?.color ?? "var(--foreground)";
}

export function PaceIcon({ pace }: { readonly pace: LimitPace }) {
  const Icon = PACE[pace].icon;
  return (
    <SharedTooltipTrigger
      render={
        <span
          role="img"
          aria-label={PACE[pace].label}
          className="inline-flex text-muted-foreground"
        />
      }
      label={PACE[pace].label}
    >
      <Icon className="size-3.5" aria-hidden />
    </SharedTooltipTrigger>
  );
}

// The tick sits in a transparent gap cut from the bar, clamped so it stays inside at 0% and 100%.
// The gap is a clip-path slot rather than a mask: a mask composites its layer and re-antialiases
// the bar's rounded ends, and the polygon reaches 1px past the box so only the slot edges clip.
function paceMarkStyles(timeLeft: number | null) {
  if (timeLeft === null) return null;
  const at = `clamp(3px, ${timeLeft}%, calc(100% - 3px))`;
  const [left, right] = [`calc(${at} - 3px)`, `calc(${at} + 3px)`];
  const [near, far] = ["-1px", "calc(100% + 1px)"];
  return {
    tick: { left: at },
    gap: {
      clipPath: `polygon(${near} ${near}, ${left} ${near}, ${left} ${far}, ${right} ${far}, ${right} ${near}, ${far} ${near}, ${far} ${far}, ${near} ${far})`,
    },
    // For a track painted on an element that also draws focus rings, which a clip would cut.
    gappedTrack: {
      backgroundColor: "transparent",
      backgroundImage: `linear-gradient(to right, var(--color-muted) ${left}, transparent ${left}, transparent ${right}, var(--color-muted) ${right})`,
    },
  };
}

/**
 * Pace mark styles for the bar given the returned ref. Below 6px there is no room for the gap
 * and tick, so the bar draws neither, as the mobile bars do.
 */
export function usePaceMark(timeLeft: number | null) {
  const [bar, setBar] = useState<HTMLElement | null>(null);
  const [roomy, setRoomy] = useState(false);
  useLayoutEffect(() => {
    if (!bar) return;
    const measure = () => setRoomy(bar.getBoundingClientRect().width >= 6);
    measure();
    return observeResize(bar, measure);
  }, [bar]);
  return [setBar, roomy ? paceMarkStyles(timeLeft) : null] as const;
}

function WindowBar({
  color,
  window,
  now,
}: {
  readonly color: string;
  readonly window: UsageWindow;
  readonly now: number;
}) {
  const remaining = remainingPercent(window);
  const timeLeft = paceRemainingPercent(window, now);
  const [barRef, paceMark] = usePaceMark(timeLeft);
  const resetsIn = formatResetsIn(window, now);
  const resetsAt = window.resetsAt ? formatUpcomingTimestamp(window.resetsAt, now) : null;
  const label = window.label;
  const summary = [
    `${label}: ${remaining} % übrig`,
    timeLeft === null ? null : `${timeLeft} % des Zeitfensters übrig`,
    resetsIn,
  ]
    .filter(Boolean)
    .join(", ");

  return (
    <SharedTooltipTrigger
      render={
        <div
          ref={barRef}
          role="img"
          aria-label={summary}
          tabIndex={0}
          className="relative h-6 cursor-default rounded-full outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        />
      }
      label={
        <div className="flex flex-col gap-0.5">
          <span className="text-foreground">
            {timeLeft !== null
              ? `${remaining} % übrig · ${timeLeft} % des Zeitfensters übrig`
              : `${remaining} % übrig`}
          </span>
          {timeLeft !== null ? (
            <span className="text-muted-foreground">
              Die Linie zeigt, wo gleichmäßiger Verbrauch stünde.
            </span>
          ) : null}
          {resetsAt ? (
            <span className="text-muted-foreground">
              {resetsIn ? `Reset ${resetsAt} · ${resetsIn}` : `Reset ${resetsAt}`}
            </span>
          ) : null}
        </div>
      }
    >
      {/* Clip both layers so the gap exposes even a translucent composer surface. */}
      <div className="absolute inset-0" style={paceMark?.gap}>
        <div className="absolute inset-x-0 inset-y-1.5 rounded-full bg-muted" />
        {remaining > 0 ? (
          <div
            className="absolute inset-y-1.5 left-0 rounded-full"
            style={{ width: `${remaining}%`, backgroundColor: color }}
          />
        ) : null}
      </div>
      {paceMark ? (
        <span
          aria-hidden
          className="absolute inset-y-1 w-0.5 -translate-x-1/2 rounded-full bg-foreground"
          style={paceMark.tick}
        />
      ) : null}
    </SharedTooltipTrigger>
  );
}

/** DevBench's compact per-provider window list (composer / provider cards). */
export function LimitWindows({
  driver,
  windows,
  now,
  compact = false,
}: {
  readonly driver: ProviderId;
  readonly windows: readonly UsageWindow[];
  readonly now: number;
  readonly compact?: boolean;
}) {
  const color = barColor(driver);
  return (
    <div
      className={
        compact
          ? "grid grid-cols-[minmax(0,9rem)_minmax(3rem,1fr)_auto] gap-x-3 gap-y-0.5"
          : "grid grid-cols-[11rem_minmax(0,1fr)_7rem] gap-x-4 gap-y-1"
      }
    >
      {windows.map((window) => {
        const pace = paceOf(window, now);
        const resetsIn = formatResetsIn(window, now);
        return (
          <Fragment key={window.label}>
            <span className="flex min-w-0 items-center gap-2 text-xs">
              <span className="truncate text-muted-foreground">{window.label}</span>
              <span className="ms-auto shrink-0 font-medium text-foreground tabular-nums">
                {`${remainingPercent(window)} % übrig`}
              </span>
            </span>
            <WindowBar color={color} window={window} now={now} />
            <span className="flex items-center gap-2 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
              {pace ? <PaceIcon pace={pace} /> : null}
              <span className="ms-auto shrink-0">{resetsIn ?? ""}</span>
            </span>
          </Fragment>
        );
      })}
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Pooled view (UsageLimitsPooled.tsx), one account per provider       */
/* ------------------------------------------------------------------ */

interface LimitAccount {
  readonly driver: ProviderId;
  readonly label: string;
  readonly plan: string | undefined;
}

function Row({ label, children }: { readonly label: string; readonly children: ReactNode }) {
  return (
    <div className="grid grid-cols-[4.5rem_minmax(0,1fr)] gap-x-3">
      <span className="text-muted-foreground">{label}</span>
      <span className="min-w-0 text-foreground tabular-nums">{children}</span>
    </div>
  );
}

function SegmentPopover({
  account,
  window,
  now,
}: {
  readonly account: LimitAccount;
  readonly window: UsageWindow;
  readonly now: number;
}) {
  const remaining = remainingPercent(window);
  const timeLeft = paceRemainingPercent(window, now);
  const resetsIn = formatResetsIn(window, now, "in");
  return (
    <div className="flex w-72 max-w-[calc(100vw-3rem)] flex-col gap-2.5 text-xs">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="flex items-center gap-2 text-sm font-medium text-foreground">
          <ProviderInstanceIcon
            driverKind={account.driver}
            displayName={account.label}
            className="size-5"
            iconClassName="size-4 text-foreground/80"
          />
          <span className="truncate">{account.label}</span>
        </span>
      </div>
      <div className="flex flex-col gap-1 border-t border-border/60 pt-2.5">
        {account.plan ? <Row label="Plan">{account.plan}</Row> : null}
        <Row label="Angemeldet">Dieser Computer</Row>
      </div>
      <div className="flex flex-col gap-1 border-t border-border/60 pt-2.5">
        <Row label="Übrig">{remaining} %</Row>
        {window.resetsAt ? (
          <Row label="Reset">
            {formatUpcomingTimestamp(window.resetsAt, now)}
            {resetsIn ? ` · ${resetsIn}` : ""}
          </Row>
        ) : null}
        {timeLeft !== null ? <Row label="Soll-Tempo">{`${timeLeft} % übrig bis jetzt`}</Row> : null}
      </div>
    </div>
  );
}

/**
 * Every segment on the page shares one popover, so hovering or clicking another
 * segment moves it instead of opening a second one. The payload is the segment
 * it currently describes.
 */
type SegmentPayload = { readonly account: LimitAccount; readonly window: UsageWindow };
const SegmentPopoverContext = createContext<ReturnType<
  typeof PopoverCreateHandle<SegmentPayload>
> | null>(null);

function SegmentTriggers({
  account,
  window,
  color,
  now,
  index,
}: SegmentPayload & {
  readonly color: string;
  readonly now: number;
  readonly index: number;
}) {
  const popover = use(SegmentPopoverContext) ?? undefined;
  const payload: SegmentPayload = { account, window };
  const remaining = remainingPercent(window);
  const timeLeft = paceRemainingPercent(window, now);
  const [segmentRef, paceMark] = usePaceMark(timeLeft);
  const resetsIn = formatResetsIn(window, now);
  const refillIn = formatResetsIn(window, now, "refill");
  const segmentLabel = [
    `${account.label}: ${remaining} % übrig`,
    resetsIn,
    timeLeft === null ? null : `${timeLeft} % des Zeitfensters übrig`,
  ]
    .filter(Boolean)
    .join(", ");
  return (
    <>
      <PopoverTrigger
        handle={popover}
        payload={payload}
        openOnHover
        render={
          <button
            ref={segmentRef}
            type="button"
            style={{ gridColumn: index, gridRow: 1, ...paceMark?.gappedTrack }}
            aria-label={segmentLabel}
            className="relative h-5 min-w-0 cursor-pointer rounded-md bg-muted text-start outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background data-[popup-open]:ring-1 data-[popup-open]:ring-inset data-[popup-open]:ring-border @2xl/pool:h-8"
          />
        }
      >
        <div aria-hidden className="absolute inset-0 overflow-hidden rounded-md">
          {/* Clipped inside the rounded clip so the bar's own corners keep their antialiasing. */}
          <div className="absolute inset-0" style={paceMark?.gap}>
            <div
              aria-hidden
              className="absolute inset-y-0 left-0 rounded-md opacity-35"
              style={{ width: `${remaining}%`, backgroundColor: color }}
            />
          </div>
        </div>
        {paceMark ? (
          <span
            aria-hidden
            className="absolute inset-y-0.5 w-0.5 -translate-x-1/2 rounded-full bg-foreground"
            style={paceMark.tick}
          />
        ) : null}
        <span
          aria-hidden
          className="absolute inset-0 flex items-center justify-center overflow-hidden rounded-md text-3xs leading-none font-semibold text-foreground/80 tabular-nums @2xl/pool:hidden"
        >
          {index}
        </span>
        <div className="relative hidden h-full min-w-0 items-center gap-1.5 overflow-hidden rounded-md px-2 text-xs @2xl/pool:flex">
          {resetsIn ? (
            <span className="ms-auto flex min-w-0 items-center gap-1.5 overflow-hidden rounded-sm bg-background/85 px-1.5 py-0.5 text-2xs whitespace-nowrap text-foreground tabular-nums">
              {refillIn ?? ""}
            </span>
          ) : null}
        </div>
      </PopoverTrigger>
    </>
  );
}

function PoolWindowCard({
  account,
  window,
  color,
  now,
}: {
  readonly account: LimitAccount;
  readonly window: UsageWindow;
  readonly color: string;
  readonly now: number;
}) {
  const pace = paceOf(window, now);
  return (
    <div className="grid items-center gap-x-6 gap-y-3 rounded-lg border border-border/60 p-4 md:grid-cols-[11rem_minmax(0,1fr)]">
      <div className="flex flex-col gap-1">
        <span className="text-sm font-medium text-foreground">{window.label}</span>
        <span className="flex items-baseline gap-2">
          <span className="text-3xl font-semibold text-foreground tabular-nums">
            {remainingPercent(window)}%
          </span>
          <span className="inline-flex items-center gap-2 text-sm text-muted-foreground">
            <span>übrig</span>
            {pace ? <PaceIcon pace={pace} /> : null}
          </span>
        </span>
      </div>
      <div className="@container/pool min-w-0">
        <div className="grid gap-x-1 gap-y-1" style={{ gridTemplateColumns: "repeat(1, minmax(0, 1fr))" }}>
          <SegmentTriggers account={account} window={window} color={color} now={now} index={1} />
        </div>
      </div>
    </div>
  );
}

function PoolSection({ usage, now }: { readonly usage: ProviderUsage; readonly now: number }) {
  const color = barColor(usage.id);
  const label = PROVIDER_PRESENTATION[usage.id].label;
  const account: LimitAccount = { driver: usage.id, label, plan: usage.plan };
  return (
    <section className="flex flex-col gap-3">
      <h2 className="flex items-center gap-2 text-sm font-medium text-foreground">
        <ProviderInstanceIcon
          driverKind={usage.id}
          displayName={label}
          className="size-5"
          iconClassName="size-4 text-foreground/80"
        />
        {label}
      </h2>
      {usage.windows.map((window) => (
        <PoolWindowCard
          key={window.label}
          account={account}
          window={window}
          color={color}
          now={now}
        />
      ))}
    </section>
  );
}

export function usageUnavailableText(usage: ProviderUsage): string {
  return usage.reason === "unauthenticated"
    ? (usage.message ?? "Nicht angemeldet. Unter „Provider“ anmelden.")
    : usage.reason === "unsupported"
      ? "Für diese Anmeldung (z. B. API-Schlüssel) gibt es keine Limit-Anzeige."
      : (usage.message ?? "Nutzung konnte nicht gelesen werden.");
}

function LimitNotices({ notices }: { readonly notices: readonly string[] }) {
  if (notices.length === 0) return null;
  return (
    <Alert variant="warning" controlAlignment="first-line">
      <AlertTriangleIcon />
      {notices.map((notice) => (
        <AlertTitle key={notice} className="break-words">
          {notice}
        </AlertTitle>
      ))}
    </Alert>
  );
}

function UsageLimitsPooled({
  usage,
  now,
}: {
  readonly usage: readonly ProviderUsage[];
  readonly now: number;
}) {
  const [segmentPopover] = useState(() => PopoverCreateHandle<SegmentPayload>());
  const segmentPopoverActions = useRef<PopoverPrimitive.Root.Actions | null>(null);
  const pools = usage.filter((entry) => entry.available && entry.windows.length > 0);
  const notices = usage
    .filter((entry) => !entry.available || entry.windows.length === 0)
    .map((entry) =>
      entry.available
        ? `${PROVIDER_PRESENTATION[entry.id].label}: Keine Limits gemeldet.`
        : `${PROVIDER_PRESENTATION[entry.id].label}: ${usageUnavailableText(entry)}`,
    );
  return (
    <div className="flex flex-col gap-8">
      {pools.length === 0 && notices.length === 0 ? (
        <p className="text-sm text-muted-foreground">Kein Anbieter meldet Abo-Limits.</p>
      ) : null}
      <SegmentPopoverContext value={segmentPopover}>
        {pools.map((entry) => (
          <PoolSection key={entry.id} usage={entry} now={now} />
        ))}
      </SegmentPopoverContext>
      <Popover handle={segmentPopover} actionsRef={segmentPopoverActions}>
        {({ payload }) =>
          payload ? (
            <PopoverPopup side="top" sideOffset={6}>
              <SegmentPopover account={payload.account} window={payload.window} now={now} />
            </PopoverPopup>
          ) : null
        }
      </Popover>
      <LimitNotices notices={notices} />
    </div>
  );
}

function UsageLimitsSkeleton() {
  return (
    <div className="flex flex-col gap-8">
      {PROVIDER_ORDER.map((provider) => (
        <section key={provider} className="flex flex-col gap-3">
          <span className="flex items-center gap-2">
            <Skeleton shape="pill" className="size-5" />
            <Skeleton className="h-3.5 w-24" />
          </span>
          <Skeleton shape="card" className="h-24" />
          <Skeleton shape="card" className="h-24" />
        </section>
      ))}
    </div>
  );
}

/** Advance now only on explicit refresh to avoid page repaints from ticking. */
export function UsageLimitsSection({
  usage,
  hiddenProviders,
  now,
}: {
  readonly usage: readonly ProviderUsage[] | null;
  readonly hiddenProviders: ReadonlySet<UsageProviderKind>;
  readonly now: number;
}) {
  if (usage === null) return <UsageLimitsSkeleton />;
  const order = (id: ProviderUsage["id"]) => PROVIDER_ORDER.indexOf(id);
  const visible = usage
    .filter((entry) => !hiddenProviders.has(entry.id))
    .sort((left, right) => order(left.id) - order(right.id));
  return <UsageLimitsPooled usage={visible} now={now} />;
}
