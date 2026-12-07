// Ported from DevBench apps/web/src/components/settings/ProviderAuthenticationSection.tsx.
// DevBench runs sign-in flows on the server (browser, device code, embedded
// terminal). Mindpalace opens the CLI's own sign-in in a console window, so the
// row keeps DevBench's wording and controls but drives window.mindpalace.providers.login.
import type { ProviderStatus } from "../../../shared/api";
import { PROVIDER_LABEL } from "../../lib/providers";
import { Button } from "../db/button";
import { SettingsRow } from "../db/settings/settingsLayout";
import { RedactedSensitiveText } from "./RedactedSensitiveText";
import { useProviderLogin } from "./useProviderLogin";

export function ProviderAuthenticationSection({
  provider,
  enabled,
  readOnly = false,
}: {
  readonly provider: ProviderStatus;
  readonly enabled: boolean;
  readonly readOnly?: boolean;
}) {
  const login = useProviderLogin(provider.id);
  const active = login.awaiting;
  const signedIn = provider.auth.status === "authenticated";
  const disabled = readOnly;
  const accountDescription = active
    ? "Schließe die Anmeldung im Terminalfenster ab."
    : signedIn
      ? "Angemeldet."
      : !provider.installed
        ? `Installiere ${PROVIDER_LABEL[provider.id]}, um dich anzumelden.`
        : "Melde dich auf diesem Rechner an.";

  return (
    <SettingsRow
      title="Konto"
      description={
        signedIn && !active && provider.auth.account?.trim() ? (
          <span>
            Angemeldet als{" "}
            <RedactedSensitiveText
              key={provider.auth.account}
              value={provider.auth.account}
              ariaLabel="E-Mail-Adresse ein- oder ausblenden"
              revealTooltip="Klicken, um die E-Mail-Adresse anzuzeigen"
              hideTooltip="Klicken, um die E-Mail-Adresse zu verbergen"
              className="max-w-full truncate"
            />
          </span>
        ) : (
          <span role="status">{accountDescription}</span>
        )
      }
      status={
        login.error ? (
          <p role="status" className="[overflow-wrap:anywhere]">
            {login.error}
          </p>
        ) : undefined
      }
      control={
        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
          {active ? (
            <Button size="sm" variant="ghost-muted" aria-label="Anmeldung abbrechen" disabled={disabled} onClick={login.cancel}>
              Abbrechen
            </Button>
          ) : (
            <Button
              size="sm"
              variant="outline"
              disabled={disabled || !enabled || !provider.installed}
              onClick={() => void login.start()}
            >
              {signedIn ? "Konto wechseln" : "Anmelden"}
            </Button>
          )}
        </div>
      }
    />
  );
}
