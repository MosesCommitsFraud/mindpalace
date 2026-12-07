// Ported from DevBench apps/web/src/components/settings/ProviderSetupSection.tsx
// (ProviderSetupSection + ProviderSetupActions' "Runtime" row). DevBench installs
// runtimes on its server with cancel/remove; Mindpalace installs via installCli,
// which can neither be cancelled nor removed, so those controls are omitted. The
// row layout, status line, progress bar and button column are unchanged.
import type { ReactNode } from "react";

import type { ProviderId, ProviderStatus } from "../../../shared/api";
import { installCli, PROVIDER_LABEL, useProviders } from "../../lib/providers";
import { showToast } from "../../lib/store";
import { Button } from "../db/button";
import { SettingsRow } from "../db/settings/settingsLayout";
import { getProviderVersionLabel, installProgressLabel, isInstallActive } from "./providerStatus";

function providerLabel(id: ProviderId): string {
  return (PROVIDER_LABEL as Partial<Record<ProviderId, string>>)[id] ?? id;
}

export async function runProviderInstall(id: ProviderId) {
  const label = providerLabel(id);
  const res = await installCli(id);
  if (res.ok) showToast(`${label} ${getProviderVersionLabel(res.version) ?? res.version} installiert.`);
  else showToast(`${label} konnte nicht installiert werden: ${res.error}`);
  return res;
}

const SETUP_ROW_CLASS_NAME =
  "@max-lg/setup:[&>div:first-child]:flex @max-lg/setup:[&>div:first-child]:items-stretch @max-lg/setup:[&>div:first-child]:gap-3";

/** DevBench's setup section wrapper: compact rows, flat corners, hairline dividers. */
export function ProviderSetupSection({ label, children }: { readonly label: string; readonly children: ReactNode }) {
  return (
    <section
      aria-label={label}
      className="@container/setup divide-y divide-border/50 text-xs [&_[data-slot=settings-row]]:rounded-none"
    >
      {children}
    </section>
  );
}

/** Setup's "Runtime" row: where the CLI comes from and the install/update action. */
export function ProviderInstallationRow({
  id,
  provider,
  readOnly = false,
}: {
  readonly id: ProviderId;
  readonly provider: ProviderStatus | undefined;
  readonly readOnly?: boolean;
}) {
  const label = providerLabel(id);
  const progress = useProviders((p) => p.install[id]);
  const installActive = isInstallActive(progress);
  const failed = progress?.phase === "error" ? (progress.message ?? "Installation fehlgeschlagen.") : null;
  const installed = provider?.installed === true;
  const usesCustomBinary = provider?.source === "custom";
  const version = getProviderVersionLabel(provider?.version);

  const installationStatusMessage = installActive
    ? installProgressLabel(progress!)
    : provider === undefined
      ? `Prüfe die ${label}-Laufzeit.`
      : installed
        ? version
          ? `Installiert · ${version}.`
          : "Installiert."
        : usesCustomBinary
          ? "Die eingestellte Laufzeit ist nicht verfügbar."
          : "Nicht installiert.";

  const actionLabel =
    provider === undefined || usesCustomBinary
      ? null
      : failed
        ? "Installation wiederholen"
        : !installed
          ? `${label} installieren`
          : provider.source === "managed"
            ? provider.updateAvailable
              ? `${label} aktualisieren`
              : `${label} neu installieren`
            : "Verwaltete Laufzeit installieren";

  return (
    <div className="divide-y divide-border/50">
      {/* Keep the live region first so sibling divider rules do not add a divider after the last visible row. */}
      <p className="sr-only" role="status">
        {installActive ? "Installation läuft." : null}
      </p>
      <SettingsRow
        title="Laufzeit"
        className={SETUP_ROW_CLASS_NAME}
        description={`${label} installieren und verwalten.`}
        status={
          <div className="space-y-2">
            {usesCustomBinary ? (
              <p className="text-muted-foreground">
                Nutzt den eigenen Programmpfad unten. Die Installation behält diesen Pfad.
              </p>
            ) : provider?.source === "system" ? (
              <p className="text-muted-foreground">Nutzt dein installiertes {label}.</p>
            ) : provider?.source === "managed" ? (
              <p className="text-muted-foreground">Von Mindpalace verwaltet.</p>
            ) : null}
          </div>
        }
        control={
          <div className="flex w-full min-w-0 flex-col gap-2 @min-[32rem]/settings-row:w-56 @min-[32rem]/settings-row:text-right">
            <p role="status" className="min-h-4 text-muted-foreground tabular-nums">
              {installationStatusMessage}
            </p>
            <div className="h-1">
              {progress?.phase === "downloading" ? (
                <progress
                  aria-label={`${label} herunterladen`}
                  // Forced-colors mode repaints the track and fill as Canvas; use system colors instead.
                  className="block h-1 w-full appearance-none overflow-hidden rounded-full bg-muted forced-colors:border [&::-moz-progress-bar]:rounded-full [&::-moz-progress-bar]:bg-primary forced-colors:[&::-moz-progress-bar]:bg-[Highlight] [&::-webkit-progress-bar]:rounded-full [&::-webkit-progress-bar]:bg-muted [&::-webkit-progress-value]:rounded-full [&::-webkit-progress-value]:bg-primary forced-colors:[&::-webkit-progress-value]:bg-[Highlight]"
                  value={progress.percent}
                  max={100}
                />
              ) : null}
            </div>
            <div className="grid min-h-7 grid-cols-[1.75rem_minmax(0,1fr)] gap-2">
              <div className="col-start-2 row-start-1 grid">
                {installActive ? (
                  <Button size="sm" variant="outline" disabled>
                    Wird installiert …
                  </Button>
                ) : actionLabel ? (
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={readOnly}
                    onClick={() => void runProviderInstall(id)}
                  >
                    {actionLabel}
                  </Button>
                ) : null}
              </div>
            </div>
          </div>
        }
      />
      {failed ? (
        <div className="grid gap-2 px-3 py-3 sm:px-4">
          <p role="alert" className="text-destructive [overflow-wrap:anywhere]">
            {failed}
          </p>
        </div>
      ) : null}
    </div>
  );
}
