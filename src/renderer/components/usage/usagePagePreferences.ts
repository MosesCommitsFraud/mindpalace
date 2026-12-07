// Ported from DevBench apps/web/src/components/usage/usagePagePreferences.ts
// (Effect Schema validation replaced by a hand-written guard).
import type { UsageProviderKind } from "../../../shared/usage/contracts";

import { PROVIDER_PRESENTATION } from "./usageProviders";

const STORAGE_KEY = "mindpalace:usage-page-preferences:v1";

export interface UsagePagePreferences {
  readonly metric: "cost" | "tokens" | "limits";
  readonly windowDays: 1 | 7 | 30 | 90;
  readonly hiddenProviders?: readonly UsageProviderKind[];
}

const DEFAULT_PREFERENCES: UsagePagePreferences = { metric: "limits", windowDays: 30 };

function isPreferences(value: unknown): value is UsagePagePreferences {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Record<string, unknown>;
  return (
    (candidate.metric === "cost" || candidate.metric === "tokens" || candidate.metric === "limits") &&
    [1, 7, 30, 90].includes(candidate.windowDays as number) &&
    (candidate.hiddenProviders === undefined ||
      (Array.isArray(candidate.hiddenProviders) &&
        candidate.hiddenProviders.every(
          (provider) => typeof provider === "string" && provider in PROVIDER_PRESENTATION,
        )))
  );
}

export function readUsagePagePreferences(): UsagePagePreferences {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return DEFAULT_PREFERENCES;
    const parsed: unknown = JSON.parse(raw);
    return isPreferences(parsed) ? parsed : DEFAULT_PREFERENCES;
  } catch (error) {
    console.error("Could not read Usage page preferences.", error);
    return DEFAULT_PREFERENCES;
  }
}

export function saveUsagePagePreferences(preferences: UsagePagePreferences): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(preferences));
  } catch (error) {
    console.error("Could not save Usage page preferences.", error);
  }
}
