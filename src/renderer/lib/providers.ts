import { useSyncExternalStore } from "react";
import type { CliInstallProgress, ProviderId, ProviderStatus, ProviderUsage, UpdateState } from "../../shared/api";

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

export const PROVIDER_LABEL: Record<ProviderId, string> = { claude: "Claude Code", codex: "Codex" };
