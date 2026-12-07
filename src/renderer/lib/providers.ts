import { useSyncExternalStore } from "react";
import type { CliInstallProgress, LocalModelCaps, ProviderId, ProviderStatus, ProviderUsage, Settings, UpdateState } from "../../shared/api";
import type { CatalogModel } from "../../shared/modelCatalog";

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
  void refreshLocalCaps();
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

/* Per-model icon hints and measured effort levels of the local server (electron/localCaps.ts). */

let localCaps: LocalModelCaps[] = [];
let capsRequested = false;
let capsSeq = 0;
const capsListeners = new Set<() => void>();

export async function refreshLocalCaps(refresh = false): Promise<LocalModelCaps[]> {
  capsRequested = true;
  const seq = ++capsSeq;
  try {
    const next = await window.mindpalace.providers.localCaps(refresh);
    if (seq === capsSeq) {
      localCaps = next;
      for (const l of capsListeners) l();
    }
  } catch {
    /* keep the last answer */
  }
  return localCaps;
}

/** Caps of all served models; the first use asks the main process once. */
export function useLocalCaps(): LocalModelCaps[] {
  return useSyncExternalStore(
    (l) => {
      capsListeners.add(l);
      if (!capsRequested) void refreshLocalCaps();
      return () => capsListeners.delete(l);
    },
    () => localCaps,
  );
}

export function useLocalModelCaps(model: string | null | undefined): LocalModelCaps | undefined {
  const caps = useLocalCaps();
  return model ? caps.find((c) => c.id === model) : undefined;
}

export type LocalIcon = { kind: "brand"; key: string; url: string } | { kind: "image"; url: string } | null;

/** The automatic icon of a local model: brand mark from its name, root or HF org, else the org's avatar. */
export function useLocalAutoIcon(model: string | null | undefined): LocalIcon {
  const caps = useLocalModelCaps(model);
  // Keys come from the main process (it reads model-icons/index.json): fetch() cannot read file:// pages' files.
  if (caps?.iconKey) return { kind: "brand", key: caps.iconKey, url: `./model-icons/${caps.iconKey}.svg` };
  if (caps?.avatarDataUrl) return { kind: "image", url: caps.avatarDataUrl };
  return null;
}

const LOCAL_EFFORT_LABELS: Record<string, string> = { minimal: "Minimal", low: "Niedrig", medium: "Mittel", high: "Hoch", xhigh: "Sehr hoch", max: "Max" };

export function localEffortLabel(level: string): string {
  return LOCAL_EFFORT_LABELS[level] ?? level;
}

/** A catalog entry for a local model, so the picker's effort column and glyph work as for the CLIs. */
export function localCatalogModel(model: string, caps: LocalModelCaps | undefined): CatalogModel {
  return {
    provider: "local",
    slug: model,
    name: model,
    status: "current",
    aliases: [],
    efforts: (caps?.efforts ?? []).map((id) => ({ id, label: localEffortLabel(id), ...(id === caps?.effortDefault ? { isDefault: true } : {}) })),
    fastMode: false,
  };
}
