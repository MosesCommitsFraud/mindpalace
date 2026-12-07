// Ported from DevBench apps/web/src/components/settings/providerStatus.ts.
// Mindpalace reports a ProviderStatus per CLI instead of DevBench's ServerProvider,
// so the status key is derived here from installed/auth/message; the presentation
// rules (headline, detail, version label, update advisory) are unchanged.
import type { CliInstallProgress, ProviderId, ProviderStatus } from "../../../shared/api";

export const PROVIDER_STATUS_STYLES = {
  disabled: {
    dot: "bg-muted-foreground/50",
  },
  error: {
    dot: "bg-destructive",
  },
  neutral: {
    dot: "bg-muted-foreground",
  },
  ready: {
    dot: "bg-success",
  },
  warning: {
    dot: "bg-warning",
  },
} as const;

export type ProviderStatusKey = keyof typeof PROVIDER_STATUS_STYLES;

/** The plan is Mindpalace's counterpart to DevBench's auth label (product or plan name). */
export function providerAuthLabel(auth: ProviderStatus["auth"]): string | undefined {
  return auth.plan?.trim() || undefined;
}

/** DevBench's server-side status, derived from what the Mindpalace probe reports. */
function serverStatus(provider: ProviderStatus): "ready" | "warning" | "error" {
  if (!provider.installed) return "error";
  if (provider.auth.status === "unauthenticated") return "error";
  if (provider.auth.status === "unknown" && provider.message) return "warning";
  return "ready";
}

export function getProviderStatusKey(provider: ProviderStatus | undefined, enabled: boolean): ProviderStatusKey {
  if (!enabled) return "disabled";
  return provider ? serverStatus(provider) : "warning";
}

export function getProviderSummary(
  provider: ProviderStatus | undefined,
  enabled: boolean,
): { headline: string; detail: string | null } {
  if (!provider) {
    return {
      headline: "Prüfe Provider-Status",
      detail: "Warte auf Angaben zu Installation und Anmeldung.",
    };
  }
  if (!enabled) {
    return {
      headline: "Deaktiviert",
      detail: provider.message ?? "Dieser Provider ist installiert, wird von Mindpalace aber nicht verwendet.",
    };
  }
  if (!provider.installed) {
    return {
      headline: "Nicht gefunden",
      detail: provider.message ?? "CLI nicht im PATH gefunden.",
    };
  }
  const authLabel = providerAuthLabel(provider.auth);
  if (provider.auth.status === "unauthenticated") {
    return {
      headline: authLabel ? `Nicht angemeldet · ${authLabel}` : "Nicht angemeldet",
      detail: provider.message ?? null,
    };
  }
  const status = serverStatus(provider);
  if (status === "warning") {
    return {
      headline: "Prüfung nötig",
      detail: provider.message ?? "Der Provider ist installiert, konnte aber nicht vollständig geprüft werden.",
    };
  }
  if (provider.auth.status === "authenticated") {
    return {
      headline: authLabel ? `Angemeldet · ${authLabel}` : "Angemeldet",
      detail: provider.message ?? null,
    };
  }
  return {
    headline: "Verfügbar",
    detail: provider.message ?? null,
  };
}

export function getProviderVersionLabel(version: string | null | undefined) {
  if (!version) return null;
  return /^\d/.test(version) ? `v${version}` : version;
}

export interface ProviderVersionAdvisory {
  readonly title: string;
  readonly detail: string;
  readonly updateCommand: string | null;
  readonly emphasis: "normal" | "strong";
  readonly targetVersion: string | null;
}

/** Shell command that updates a CLI Mindpalace did not install itself. */
const SYSTEM_UPDATE_COMMAND: Partial<Record<ProviderId, string>> = {
  claude: "claude update",
  codex: "npm install -g @openai/codex@latest",
  local: "",
};

export function getProviderVersionAdvisoryPresentation(
  provider: ProviderStatus | undefined,
  enabled: boolean,
): ProviderVersionAdvisory | null {
  if (!enabled || !provider?.installed || !provider.updateAvailable) return null;
  const versionLabel = getProviderVersionLabel(provider.latestVersion);
  return {
    title: "Update verfügbar",
    detail: versionLabel
      ? `Update verfügbar: ${versionLabel} installieren.`
      : "Update verfügbar: neueste Version installieren.",
    // The managed copy updates itself in place; a system install can also be updated by hand.
    updateCommand: provider.source === "managed" ? null : (SYSTEM_UPDATE_COMMAND[provider.id] ?? null),
    emphasis: "normal",
    targetVersion: null,
  };
}

/** True while installCli is downloading, verifying or unpacking. */
export function isInstallActive(progress: CliInstallProgress | undefined): boolean {
  return !!progress && progress.phase !== "error" && progress.phase !== "done";
}

/** One line for the running install (DevBench shows the server's update message here). */
export function installProgressLabel(progress: CliInstallProgress): string {
  switch (progress.phase) {
    case "resolving":
      return "Suche neueste Version …";
    case "downloading": {
      const version = getProviderVersionLabel(progress.version);
      const percent = `${Math.round(progress.percent)} %`;
      return version ? `Lade ${version} herunter · ${percent}` : `Lade herunter · ${percent}`;
    }
    case "verifying":
      return "Prüfe Prüfsumme …";
    case "extracting":
      return "Entpacke …";
    default:
      return progress.message ?? "Starte Update …";
  }
}
