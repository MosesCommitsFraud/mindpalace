import { useSyncExternalStore } from "react";

import type { ProviderId, ProviderSettings } from "../../../shared/api";

/** Built-in model list per provider (Mindpalace does not query the CLIs for models). */
export interface ProviderModel {
  readonly slug: string;
  readonly name: string;
  /** The value written to Settings.providers[id].modelQuick / modelDefault. */
  readonly value: string;
}

export const PROVIDER_MODELS: Partial<Record<ProviderId, ReadonlyArray<ProviderModel>>> = {
  claude: [
    { slug: "haiku", name: "Claude Haiku", value: "haiku" },
    { slug: "sonnet", name: "Claude Sonnet", value: "sonnet" },
    { slug: "opus", name: "Claude Opus", value: "opus" },
  ],
  codex: [
    { slug: "default", name: "CLI-Standard", value: "" },
    { slug: "gpt-5.5", name: "GPT-5.5", value: "gpt-5.5" },
    { slug: "gpt-5.4-mini", name: "GPT-5.4 mini", value: "gpt-5.4-mini" },
  ],
  // Filled at runtime from the server's GET /models (see localModelList).
  local: [],
};

/** The local server's models as ProviderModel rows, plus the configured one if the server does not list it. */
export function localModelList(serverModels: ReadonlyArray<string>, configured: string): ProviderModel[] {
  const ids = [...serverModels];
  if (configured && !ids.includes(configured)) ids.unshift(configured);
  return ids.map((id) => ({ slug: id, name: id, value: id }));
}

/** Which of the two model slots ("schnell" for short tasks, "Standard" otherwise) use this model. */
export function modelRoles(model: ProviderModel, settings: ProviderSettings): string[] {
  const roles: string[] = [];
  if (settings.modelQuick === model.value) roles.push("Schnell");
  if (settings.modelDefault === model.value) roles.push("Standard");
  return roles;
}

/* Hidden models are a local UI preference, kept per provider in localStorage. */

const STORAGE_KEY = "mindpalace.providerModels.hidden";
type Hidden = Partial<Record<ProviderId, ReadonlyArray<string>>>;
const NONE: ReadonlyArray<string> = [];

function read(): Hidden {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    return raw ? (JSON.parse(raw) as Hidden) : {};
  } catch {
    return {};
  }
}

let hidden: Hidden = read();
const listeners = new Set<() => void>();

export function setHiddenModels(id: ProviderId, next: ReadonlyArray<string>) {
  hidden = { ...hidden, [id]: [...new Set(next)] };
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(hidden));
  } catch {
    // Private mode or quota: keep the in-memory value.
  }
  for (const l of listeners) l();
}

/** Model slugs hidden from the model picker for this provider. */
export function useHiddenModels(id: ProviderId): ReadonlyArray<string> {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => hidden[id] ?? NONE,
  );
}

/** Non-reactive read, e.g. to filter a picker's options once. */
export function getHiddenModels(id: ProviderId): ReadonlyArray<string> {
  return hidden[id] ?? NONE;
}
