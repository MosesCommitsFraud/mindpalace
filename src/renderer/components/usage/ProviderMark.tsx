// The usage page's provider logo, as DevBench's UsagePage ProviderMark over
// chat/ProviderInstanceIcon. Mindpalace only has the Claude and OpenAI marks; other
// usage providers (never read here) fall back to a neutral dot.
import type { ProviderId } from "../../../shared/api";
import type { UsageProviderKind } from "../../../shared/usage/contracts";
import { cn } from "../../lib/cn";
import { ClaudeAI, type Icon, OpenAI } from "../db/Icons";
import { PROVIDER_PRESENTATION } from "./usageProviders";

// The local model has no usage history or limits, so it never shows up here (neutral dot if it did).
const PROVIDER_ICON: Partial<Record<ProviderId, Icon>> = { codex: OpenAI, claude: ClaudeAI };

export function ProviderInstanceIcon({
  driverKind,
  className,
  iconClassName,
}: {
  readonly driverKind: ProviderId | null;
  /** Kept for DevBench's call shape; DevBench uses it for custom-instance badges. */
  readonly displayName: string;
  readonly className?: string;
  readonly iconClassName?: string;
}) {
  const Icon = driverKind === null ? null : PROVIDER_ICON[driverKind];
  return (
    <span
      className={cn(
        "relative isolate inline-flex shrink-0 items-center justify-center overflow-visible",
        className,
      )}
    >
      {Icon ? (
        <Icon className={cn("size-5 shrink-0", iconClassName)} aria-hidden />
      ) : (
        <span aria-hidden className={cn("size-5 shrink-0 rounded-full bg-muted", iconClassName)} />
      )}
    </span>
  );
}

export function ProviderMark({
  provider,
  className,
}: {
  readonly provider: UsageProviderKind;
  readonly className: string;
}) {
  const presentation = PROVIDER_PRESENTATION[provider];
  return (
    <ProviderInstanceIcon
      driverKind={presentation.driverKind}
      displayName={presentation.label}
      iconClassName={className}
    />
  );
}
