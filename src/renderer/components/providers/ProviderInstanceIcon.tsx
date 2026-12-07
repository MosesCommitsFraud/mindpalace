// Ported from DevBench apps/web/src/components/chat/ProviderInstanceIcon.tsx.
// Mindpalace has two built-in CLI providers plus one local OpenAI-compatible server
// (its own icon or DevBench's ServerIcon), so ACP registry agents, package icons and
// accent-color badges are not needed.
import { memo, type CSSProperties } from "react";

import type { ProviderId } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { ClaudeAI, type Icon, OpenAI } from "../db/Icons";
import { LocalModelIcon } from "../ProviderIcon";

// The local model's icon (own, detected per model, or DevBench's ServerIcon) is rendered by LocalModelIcon.
const LocalIcon: Icon = ({ className }) => <LocalModelIcon className={className} />;

const PROVIDER_ICON_BY_PROVIDER: Partial<Record<ProviderId, Icon>> = {
  codex: OpenAI,
  claude: ClaudeAI,
  local: LocalIcon,
};

const PROVIDER_TEXT_COLOR_BY_PROVIDER: Partial<Record<ProviderId, string>> = {
  codex: "text-black dark:text-white",
  claude: "text-[#d97757]",
  local: "text-foreground/80",
};

const BUNDLED_LOGO_COLOR_BY_PROVIDER: Partial<Record<ProviderId, string>> = {
  claude: "#d97757",
};

// A letter with the combining marks after it, which NFC cannot always fold into one character.
const glyphs = (word: string) => word.match(/\P{M}\p{M}*/gu) ?? [];

/** DevBench's providerInstanceInitials (packages/client-runtime/src/state/providerInstanceDisplay.ts). */
export function providerInstanceInitials(label: string): string {
  const toWords = (text: string) =>
    text
      .split(/\s+/u)
      .map((word) => word.replace(/^['’]+|['’]+$/gu, ""))
      .filter(Boolean);
  let words = toWords(label.normalize("NFC").replace(/[^\P{P}'’]+/gu, " "));
  if (words.length === 1) words = toWords(words[0]!.replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2"));
  if (words.length === 0) return "";
  if (words.length === 1) return glyphs(words[0]!).slice(0, 2).join("").toUpperCase();
  return words
    .slice(0, 2)
    .map((word) => glyphs(word)[0]?.toUpperCase() ?? "")
    .join("");
}

/** The logo's own color, or null for logos that swap between black and white per theme. */
export function providerLogoColor(driverKind: ProviderId): string | null {
  return BUNDLED_LOGO_COLOR_BY_PROVIDER[driverKind] ?? null;
}

export function providerTextColor(driverKind: ProviderId): {
  readonly className?: string;
  readonly style?: CSSProperties;
} {
  const className = PROVIDER_TEXT_COLOR_BY_PROVIDER[driverKind];
  return className ? { className } : {};
}

export const ProviderInstanceIcon = memo(function ProviderInstanceIcon(props: {
  driverKind: ProviderId;
  displayName: string;
  size?: "default" | "compact";
  className?: string;
  iconClassName?: string;
  badgeClassName?: string;
  indicatorBackground?: string;
  /** Local provider: the model whose detected icon to show (default: the configured model). */
  model?: string | null;
}) {
  const Icon = PROVIDER_ICON_BY_PROVIDER[props.driverKind] ?? null;
  const indicatorBackground = props.indicatorBackground ?? "var(--card)";
  const iconClassName = cn(props.size === "compact" && "size-3.5", props.iconClassName);
  const initials = providerInstanceInitials(props.displayName);
  return (
    <span
      className={cn(
        "relative isolate z-30 inline-flex shrink-0 items-center justify-center overflow-visible",
        props.className,
      )}
    >
      {props.driverKind === "local" ? (
        <LocalModelIcon model={props.model} className={cn("size-5 shrink-0", iconClassName)} />
      ) : Icon ? (
        <Icon className={cn("size-5 shrink-0", iconClassName)} aria-hidden />
      ) : (
        // The tile is a size container: below ~18px it keeps one letter and drops the mark.
        <span
          className={cn(
            "@container relative flex size-5 shrink-0 items-center justify-center rounded-md border bg-card text-4xs font-semibold leading-none text-foreground",
            iconClassName,
          )}
          aria-hidden
        >
          {Array.from(initials)[0]}
          <span className="@max-[1.1rem]:hidden">{Array.from(initials).slice(1).join("")}</span>
          <span
            className={cn(
              "pointer-events-none absolute right-[-0.3125rem] bottom-[-0.3125rem] z-10 flex size-3 items-center justify-center rounded-full border bg-card text-foreground shadow-sm @max-[1.1rem]:hidden",
              props.badgeClassName,
            )}
            style={{ borderColor: indicatorBackground }}
          >
            <OpenAI className="size-2" />
          </span>
        </span>
      )}
    </span>
  );
});
