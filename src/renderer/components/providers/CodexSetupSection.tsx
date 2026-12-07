// Ported from DevBench apps/web/src/components/settings/CodexSetupSection.tsx
// (settings presentation of ManagedCodexSetup). DevBench installs Codex and runs
// the ChatGPT OAuth flow on its server; Mindpalace installs via installCli and
// signs in through `codex login` in a console window. The account row, its
// wording and its controls follow DevBench; account pickers, handoffs, callback
// URLs and logout are not available here.
import type { ProviderStatus } from "../../../shared/api";
import { useProviders } from "../../lib/providers";
import { Button } from "../db/button";
import { OpenAI } from "../db/Icons";
import { SettingsRow } from "../db/settings/settingsLayout";
import { runProviderInstall } from "./ProviderInstallationRow";
import { installProgressLabel, isInstallActive } from "./providerStatus";
import { RedactedSensitiveText } from "./RedactedSensitiveText";
import { useProviderLogin } from "./useProviderLogin";

function ChatGptConnectionButton({ children, ...props }: React.ComponentProps<typeof Button>) {
  return (
    <Button {...props}>
      <OpenAI className="size-4 shrink-0" aria-hidden="true" />
      {children ?? "Mit ChatGPT fortfahren"}
    </Button>
  );
}

export function CodexSetupSection({
  provider,
  enabled,
  readOnly = false,
}: {
  readonly provider: ProviderStatus | undefined;
  readonly enabled: boolean;
  readonly readOnly?: boolean;
}) {
  const login = useProviderLogin("codex");
  const progress = useProviders((p) => p.install.codex);
  const installActive = isInstallActive(progress);
  const installed = provider?.installed === true;
  const authenticated = provider?.auth.status === "authenticated";
  const updateAvailable = installed && provider?.source === "managed" && provider.updateAvailable;
  const authActive = login.awaiting;
  const unavailable = readOnly || !enabled || !provider;
  const busy = authActive || installActive;
  // As in DevBench's managed setup, install failures show under the account row.
  const error = login.error ?? (progress?.phase === "error" ? (progress.message ?? "Installation fehlgeschlagen.") : null);

  const setup = async () => {
    if (unavailable || busy) return;
    if (!installed) {
      const res = await runProviderInstall("codex");
      if (!res.ok) return;
    }
    await login.start();
  };

  const accountDescription = installActive ? (
    installProgressLabel(progress!)
  ) : authActive ? (
    "Schließe die Anmeldung im Terminalfenster ab."
  ) : authenticated ? (
    provider?.auth.account?.trim() ? (
      <>
        Angemeldet als{" "}
        <RedactedSensitiveText
          value={provider.auth.account.trim()}
          ariaLabel="E-Mail-Adresse ein- oder ausblenden"
          revealTooltip="Klicken, um die E-Mail-Adresse anzuzeigen"
          hideTooltip="Klicken, um die E-Mail-Adresse zu verbergen"
        />
        .
      </>
    ) : (
      "Mit ChatGPT angemeldet."
    )
  ) : (
    "Nutze dein ChatGPT-Abo."
  );

  return (
    <section aria-label="Codex-Einrichtung" className="divide-y divide-border/50">
      <SettingsRow
        title="ChatGPT-Konto"
        description={accountDescription}
        control={
          <div className="flex max-w-88 flex-wrap items-center justify-end gap-2">
            {authActive ? (
              <>
                <Button size="sm" variant="outline" disabled>
                  Anmeldung läuft …
                </Button>
                <Button size="sm" variant="ghost" disabled={readOnly} onClick={login.cancel}>
                  Abbrechen
                </Button>
              </>
            ) : installActive ? (
              <Button size="sm" variant="outline" disabled>
                Wird eingerichtet …
              </Button>
            ) : authenticated ? (
              <>
                {updateAvailable ? (
                  <Button size="sm" variant="outline" disabled={unavailable || busy} onClick={() => void runProviderInstall("codex")}>
                    Codex aktualisieren
                  </Button>
                ) : null}
                <Button size="sm" variant="outline" disabled={unavailable || busy} onClick={() => void login.start()}>
                  Konto wechseln
                </Button>
              </>
            ) : (
              <ChatGptConnectionButton size="sm" disabled={unavailable || busy} onClick={() => void setup()}>
                Mit ChatGPT fortfahren
              </ChatGptConnectionButton>
            )}
          </div>
        }
      />
      {error ? (
        <p role="alert" className="px-3 py-2 text-xs text-destructive sm:px-4">
          {error}
        </p>
      ) : null}
    </section>
  );
}
