// Ported from DevBench apps/web/src/components/chat/ProviderInstanceIcon.tsx.
// Mindpalace has exactly two built-in providers, so ACP registry agents, package
// icons, custom endpoints and accent-color badges are not needed.
import { memo, type CSSProperties } from "react";

import type { ProviderId } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { ClaudeAI, type Icon, OpenAI } from "../db/Icons";

const PROVIDER_ICON_BY_PROVIDER: Record<ProviderId, Icon> = {
  codex: OpenAI,
  claude: ClaudeAI,
};

const PROVIDER_TEXT_COLOR_BY_PROVIDER: Record<ProviderId, string> = {
  codex: "text-black dark:text-white",
  claude: "text-[#d97757]",
};

const BUNDLED_LOGO_COLOR_BY_PROVIDER: Partial<Record<ProviderId, string>> = {
  claude: "#d97757",
};

/** The logo's own color, or null for logos that swap between black and white per theme. */
export function providerLogoColor(driverKind: ProviderId): string | null {
  return BUNDLED_LOGO_COLOR_BY_PROVIDER[driverKind] ?? null;
}

export function providerTextColor(driverKind: ProviderId): {
  readonly className?: string;
  readonly style?: CSSProperties;
} {
  return { className: PROVIDER_TEXT_COLOR_BY_PROVIDER[driverKind] };
}

export const ProviderInstanceIcon = memo(function ProviderInstanceIcon(props: {
  driverKind: ProviderId;
  displayName: string;
  size?: "default" | "compact";
  className?: string;
  iconClassName?: string;
}) {
  const Icon = PROVIDER_ICON_BY_PROVIDER[props.driverKind];
  const iconClassName = cn(props.size === "compact" && "size-3.5", props.iconClassName);
  return (
    <span
      className={cn(
        "relative isolate z-30 inline-flex shrink-0 items-center justify-center overflow-visible",
        props.className,
      )}
    >
      <Icon className={cn("size-5 shrink-0", iconClassName)} aria-hidden />
    </span>
  );
});
