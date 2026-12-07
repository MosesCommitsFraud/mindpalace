import { useSyncExternalStore } from "react";
import type { CliInstallProgress, ProviderId, ProviderStatus, ProviderUsage, Settings, UpdateState } from "../../shared/api";

interface PState {
  status: ProviderStatus[] | null;
  usage: ProviderUsage[] | null;
  loadingStatus: boolean;
  loadingUsage: boolean;
  install: Partial<Record<ProviderId, CliInstallProgress>>;
  update: UpdateState;
  version: string;
}

let s: PState = {
  status: null,
  usage: null,
  loadingStatus: false,
  loadingUsage: false,
  install: {},
  update: { status: "idle", checkedAt: null },
  version: "",
};
const ls = new Set<() => void>();
const set = (p: Partial<PState>) => {
  s = { ...s, ...p };
  for (const l of ls) l();
};

export function useProviders<T>(sel: (p: PState) => T): T {
  return useSyncExternalStore(
    (l) => {
      ls.add(l);
      return () => ls.delete(l);
    },
    () => sel(s),
  );
}

export async function refreshStatus() {
  set({ loadingStatus: true });
  try {
    set({ status: await window.mindpalace.providers.status() });
  } finally {
    set({ loadingStatus: false });
  }
}

export async function refreshUsage() {
  set({ loadingUsage: true });
  try {
    set({ usage: await window.mindpalace.providers.usage() });
  } finally {
    set({ loadingUsage: false });
  }
}

export async function installCli(id: ProviderId) {
  set({ install: { ...s.install, [id]: { id, phase: "resolving", percent: 0 } } });
  const res = await window.mindpalace.providers.install(id);
  if (!res.ok) set({ install: { ...s.install, [id]: { id, phase: "error", percent: 0, message: res.error } } });
  else set({ install: { ...s.install, [id]: undefined } });
  await refreshStatus();
  return res;
}

let started = false;
export function startProviderWatch() {
  if (started) return;
  started = true;
  void window.mindpalace.appVersion().then((version) => set({ version }));
  void refreshStatus();
  void refreshUsage();
  setInterval(() => void refreshUsage(), 5 * 60_000);
  setInterval(() => void refreshStatus(), 30 * 60_000);
  window.mindpalace.providers.onInstallProgress((p) => set({ install: { ...s.install, [p.id]: p } }));
  void window.mindpalace.updates.state().then((update) => set({ update }));
  window.mindpalace.updates.onState((update) => set({ update }));
}

export const PROVIDER_LABEL: Record<ProviderId, string> = { claude: "Claude Code", codex: "Codex", local: "Lokales Modell" };

/** The provider's name for the UI: the local model's display name (e.g. "Talos"), otherwise the CLI label. */
export function providerLabel(id: ProviderId, settings: Settings | null | undefined): string {
  if (id === "local") return settings?.providers.local?.displayName?.trim() || PROVIDER_LABEL.local;
  return PROVIDER_LABEL[id];
}

/** All providers in list order (settings page, Allgemein picker, onboarding). */
export const PROVIDER_IDS: readonly ProviderId[] = ["claude", "codex", "local"];

/* Local model ids from GET {baseUrl}/models, shared by the provider page and the Allgemein picker. */

let localModels: { list: string[]; loading: boolean } = { list: [], loading: false };
const lm = new Set<() => void>();

export async function refreshLocalModels(): Promise<string[]> {
  localModels = { ...localModels, loading: true };
  for (const l of lm) l();
  let list: string[] = [];
  try {
    list = await window.mindpalace.providers.localModels();
  } finally {
    localModels = { list, loading: false };
    for (const l of lm) l();
  }
  return list;
}

export function useLocalModels(): { list: string[]; loading: boolean } {
  return useSyncExternalStore(
    (l) => {
      lm.add(l);
      return () => lm.delete(l);
    },
    () => localModels,
  );
}
