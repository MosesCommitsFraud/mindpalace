import { Fragment } from "react";
import type { ProviderId, ProviderUsage } from "../../shared/api";
import { cn } from "../lib/cn";
import { useProviders } from "../lib/providers";
import { resetIn, relativeTime } from "./format";
import { Hint } from "./Hint";

// Same bar colours as DevBench's PROVIDER_PRESENTATION.
export const PROVIDER_COLOR: Record<ProviderId, string> = {
  claude: "#d97757",
  codex: "var(--contrast-foreground, var(--foreground))",
  local: "var(--muted-foreground)",
};

/** Remaining-quota bar, as DevBench's WindowBar (track inset 1.5, provider colour fill). */
export function UsageMeter({ percent, providerId, className }: { percent: number; providerId: ProviderId; className?: string }) {
  const remaining = Math.max(0, Math.min(100, 100 - percent));
  return (
    <span className={cn("relative block h-6", className)}>
      <span className="absolute inset-x-0 inset-y-2.5 rounded-full bg-muted" />
      {remaining > 0 && (
        <span className="absolute inset-y-2.5 left-0 rounded-full" style={{ width: `${remaining}%`, backgroundColor: PROVIDER_COLOR[providerId] }} />
      )}
    </span>
  );
}

export function LimitWindows({ usage }: { usage: ProviderUsage }) {
  return (
    <div className="grid grid-cols-[11rem_minmax(0,1fr)_7rem] gap-x-4 gap-y-1">
      {usage.windows.map((w) => {
        const remaining = Math.round(100 - w.usedPercent);
        return (
          <Fragment key={w.label}>
            <span className="flex min-w-0 items-center gap-2 text-xs">
              <span className="truncate text-muted-foreground">{w.label}</span>
              <span className="ms-auto shrink-0 font-medium text-foreground tabular-nums">{remaining}% übrig</span>
            </span>
            <Hint label={w.resetsAt ? `${remaining}% übrig, setzt zurück ${resetIn(w.resetsAt)}` : `${remaining}% übrig`}>
              <span className="relative h-6 cursor-default rounded-full">
                <span className="absolute inset-x-0 inset-y-1.5 rounded-full bg-muted" />
                {remaining > 0 && (
                  <span className="absolute inset-y-1.5 left-0 rounded-full" style={{ width: `${remaining}%`, backgroundColor: PROVIDER_COLOR[usage.id] }} />
                )}
              </span>
            </Hint>
            <span className="flex items-center gap-2 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
              <span className="ms-auto shrink-0">{w.resetsAt ? resetIn(w.resetsAt) : ""}</span>
            </span>
          </Fragment>
        );
      })}
    </div>
  );
}

export function usageUnavailableText(u: ProviderUsage) {
  return u.reason === "unauthenticated"
    ? (u.message ?? "Nicht angemeldet. Unter „Provider“ anmelden.")
    : u.reason === "unsupported"
      ? "Für diese Anmeldung (z. B. API-Schlüssel) gibt es keine Limit-Anzeige."
      : (u.message ?? "Nutzung konnte nicht gelesen werden.");
}

export function useUsageCheckedLabel() {
  const usage = useProviders((p) => p.usage);
  const at = usage?.[0]?.checkedAt;
  return at ? `Geprüft ${relativeTime(at)}` : "";
}
