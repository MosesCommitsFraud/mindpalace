// Mindpalace's stand-in for DevBench's state/usage useUsage: one local environment, read through
// window.mindpalace.providers.usageSummary. Like DevBench it keeps the last answered window on
// screen ("shown") while a new window loads, so the page dims figures instead of blanking.
import { useEffect, useMemo, useRef, useState } from "react";

import {
  LOCAL_ENVIRONMENT_ID,
  USAGE_CONTRACT_VERSION,
  type UsageProviderKind,
  type UsageSummary,
  type UsageSummaryInput,
} from "../../../shared/usage/contracts";
import { mergeUsage, type MergedUsage } from "../../../shared/usage/usageMerge";

interface Answer {
  readonly window: UsageSummaryInput;
  readonly summary: UsageSummary | null;
  readonly error: string | null;
  /** The window the error belongs to; the figures may be an older window's. */
  readonly errorWindow: UsageSummaryInput | null;
}

export interface ShownUsage {
  readonly window: UsageSummaryInput;
  readonly summary: UsageSummary;
  readonly merged: MergedUsage;
}

function errorText(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  return message.replace(/^Error invoking remote method '[^']+': (Error: )?/, "");
}

function withoutHidden(
  summary: UsageSummary,
  hiddenProviders: ReadonlySet<UsageProviderKind>,
): UsageSummary {
  if (hiddenProviders.size === 0) return summary;
  return {
    ...summary,
    buckets: summary.buckets.filter((bucket) => !hiddenProviders.has(bucket.provider)),
    sources: summary.sources.filter((source) => !hiddenProviders.has(source.fingerprint.provider)),
  };
}

export function useLocalUsage(
  input: UsageSummaryInput,
  hiddenProviders: ReadonlySet<UsageProviderKind>,
) {
  const [answer, setAnswer] = useState<Answer | null>(null);
  const requestRef = useRef(0);

  const load = (next: UsageSummaryInput) => {
    const request = ++requestRef.current;
    return window.mindpalace.providers.usageSummary(next).then(
      (summary) => {
        if (request === requestRef.current) setAnswer({ window: next, summary, error: null, errorWindow: null });
      },
      (error: unknown) => {
        if (request === requestRef.current) {
          // Keep the last answered figures (and their window); report the error for this one.
          setAnswer((previous) => ({
            window: previous?.summary ? previous.window : next,
            summary: previous?.summary ?? null,
            error: errorText(error),
            errorWindow: next,
          }));
        }
      },
    );
  };

  useEffect(() => {
    void load(input);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- load is stable in behavior
  }, [input]);

  const hiddenKey = [...hiddenProviders].sort().join(",");
  const shown = useMemo<ShownUsage | null>(() => {
    if (answer?.summary == null) return null;
    const summary = withoutHidden(answer.summary, hiddenProviders);
    return {
      window: answer.window,
      summary,
      merged: mergeUsage(
        [{ environmentId: LOCAL_ENVIRONMENT_ID, label: "Lokal", summary }],
        USAGE_CONTRACT_VERSION,
      ),
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- hiddenKey stands for hiddenProviders
  }, [answer, hiddenKey]);

  return {
    shown,
    error: answer !== null && answer.errorWindow === input ? answer.error : null,
    /** True while the shown figures belong to another window than the requested one. */
    stale: answer === null || answer.window !== input,
    refresh: load,
  };
}
