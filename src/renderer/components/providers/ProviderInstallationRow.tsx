// Mindpalace-specific Setup row: where the CLI comes from (managed copy vs. an
// existing install) and the install/update action. Wording follows DevBench's
// Codex runtime description ("Managed by DevBench · v…", "Using your installed Codex").
import { DownloadIcon } from "lucide-react";

import type { ProviderId, ProviderStatus } from "../../../shared/api";
import { installCli, PROVIDER_LABEL, useProviders } from "../../lib/providers";
import { showToast } from "../../lib/store";
import { Button } from "../db/button";
import { SettingsRow } from "../db/settings/settingsLayout";
import { Spinner } from "../db/spinner";
import { getProviderVersionLabel, installProgressLabel, isInstallActive } from "./providerStatus";

export async function runProviderInstall(id: ProviderId) {
  const res = await installCli(id);
  if (res.ok) showToast(`${PROVIDER_LABEL[id]} ${getProviderVersionLabel(res.version) ?? res.version} installiert.`);
  else showToast(`${PROVIDER_LABEL[id]} konnte nicht installiert werden: ${res.error}`);
  return res;
}

export function installationDescription(provider: ProviderStatus | undefined, id: ProviderId): string {
  const label = PROVIDER_LABEL[id];
  const version = getProviderVersionLabel(provider?.version);
  if (!provider) return "Prüfe Installation …";
  if (!provider.installed) return `Mindpalace lädt ${label} herunter und hält es aktuell.`;
  if (provider.source === "managed") return version ? `Von Mindpalace verwaltet · ${version}.` : "Von Mindpalace verwaltet.";
  if (provider.source === "custom") return version ? `Eigener Programmpfad · ${version}.` : "Eigener Programmpfad.";
  return version ? `Nutzt dein installiertes ${label} · ${version}.` : `Nutzt dein installiertes ${label}.`;
}

export function ProviderInstallationRow({
  id,
  provider,
  readOnly = false,
}: {
  readonly id: ProviderId;
  readonly provider: ProviderStatus | undefined;
  readonly readOnly?: boolean;
}) {
  const progress = useProviders((p) => p.install[id]);
  const installing = isInstallActive(progress);
  const failed = progress?.phase === "error" ? (progress.message ?? "Installation fehlgeschlagen.") : null;

  const action = !provider
    ? null
    : !provider.installed
      ? "Installieren"
      : provider.source === "managed"
        ? provider.updateAvailable
          ? `${getProviderVersionLabel(provider.latestVersion) ?? "Update"} installieren`
          : null
        : provider.source === "system"
          ? "Verwaltete Version installieren"
          : null;

  return (
    <SettingsRow
      title="Installation"
      description={installing ? installProgressLabel(progress!) : installationDescription(provider, id)}
      status={
        provider?.binaryPath || failed ? (
          <>
            {provider?.binaryPath ? <code className="text-xs [overflow-wrap:anywhere]">{provider.binaryPath}</code> : null}
            {failed ? (
              <p role="alert" className="pt-1 text-xs text-destructive-foreground [overflow-wrap:anywhere]">
                {failed}
              </p>
            ) : null}
          </>
        ) : undefined
      }
      control={
        action || installing ? (
          <Button
            size="sm"
            variant={provider?.installed ? "ghost" : "outline"}
            disabled={readOnly || installing}
            onClick={() => void runProviderInstall(id)}
          >
            {installing ? <Spinner /> : <DownloadIcon />}
            {installing ? "Wird installiert" : action}
          </Button>
        ) : undefined
      }
    />
  );
}
