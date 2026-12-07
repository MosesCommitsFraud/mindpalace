// Ported 1:1 from DevBench apps/web/src/components/chat/ComposerSurface.tsx, ComposerControl.tsx
// and the send/stop buttons of ComposerPrimaryActions.tsx (banner/stash/stage-backdrop variants dropped).

import { mergeProps } from "@base-ui/react/merge-props";
import { Select as SelectPrimitive } from "@base-ui/react/select";
import { useRender } from "@base-ui/react/use-render";
import type { ComponentProps } from "react";

import { cn } from "../../lib/cn";
import { Spinner } from "./spinner";

/* ---------------- ComposerSurface ---------------- */

function Shell({ className, ...props }: ComponentProps<"div">) {
  return (
    <div
      data-slot="composer-shell"
      className={cn(
        "@container/composer-surface group/composer-surface relative isolate w-full",
        "[--chat-composer-glass-surface:var(--card)] [--chat-composer-outline:rgb(0_0_0/8%)]",
        "dark:[--chat-composer-glass-surface:var(--surface-raised)] dark:[--chat-composer-highlight:rgb(255_255_255/3%)] dark:[--chat-composer-outline:color-mix(in_srgb,var(--color-white)_5%,transparent)]",
        "[html[data-theme-id]_&]:[--chat-composer-glass-surface:var(--app-theme-surface-raised)] [html[data-theme-id]_&]:[--chat-composer-outline:var(--app-theme-toolbar-border)]",
        "dark:[html[data-theme-id]_&]:[--chat-composer-highlight:color-mix(in_srgb,var(--app-theme-input)_12%,transparent)] dark:[html[data-theme-id]_&]:[--chat-composer-outline:color-mix(in_srgb,var(--app-theme-input)_30%,var(--background))]",
        "before:pointer-events-none before:absolute before:inset-0 before:z-0 before:rounded-2xl before:bg-(--chat-composer-glass-surface)/(--glass-opacity) before:backdrop-blur-(--glass-blur) before:backdrop-saturate-(--glass-saturation)",
        "not-supports-[((backdrop-filter:blur(1px))_or_(-webkit-backdrop-filter:blur(1px)))]:before:bg-(--chat-composer-glass-surface)",
        className,
      )}
      {...props}
    />
  );
}

const outlineClasses =
  "after:pointer-events-none after:absolute after:inset-0 after:rounded-[inherit] after:border after:border-(--chat-composer-outline) dark:after:inset-shadow-2xs dark:after:inset-shadow-(color:--chat-composer-highlight)";

function Host({ className, ...props }: ComponentProps<"div">) {
  return <div data-slot="composer-host" className={cn("relative z-10 w-full rounded-2xl shadow-composer after:z-1 dark:shadow-none", outlineClasses, className)} {...props} />;
}

function Main({ className, ...props }: ComponentProps<"div">) {
  return <div data-chat-composer-main-surface="true" className={cn("group relative z-10 rounded-2xl p-px", className)} {...props} />;
}

/** Prompt area: DevBench data-chat-composer-body. */
function Body({ className, ...props }: ComponentProps<"div">) {
  return <div data-chat-composer-body="true" className={cn("relative px-4 pb-2 pt-3.5 sm:pt-4", className)} {...props} />;
}

/** Footer row: controls right-aligned next to the primary action. */
function Footer({ className, children, primary }: { className?: string; children?: React.ReactNode; primary: React.ReactNode }) {
  return (
    <div data-chat-composer-footer="true" className={cn("flex min-w-0 flex-nowrap items-center overflow-visible px-2 pb-2", className)}>
      <div data-chat-composer-actions="right" className="flex min-w-0 flex-1 flex-nowrap items-center justify-end gap-2">
        <div data-chat-composer-footer-controls="true" className="relative flex min-w-0 flex-1 flex-wrap items-center justify-end gap-0.5 gap-y-1">
          {children}
        </div>
        {primary}
      </div>
    </div>
  );
}

export const ComposerSurface = { Shell, Host, Main, Body, Footer };

/** DevBench composer-tiptap editor classes, applied to a plain textarea. */
export const COMPOSER_EDITOR =
  "-m-1 block max-h-52 min-h-[calc(2lh+--spacing(2))] w-[calc(100%+--spacing(2))] resize-none overflow-y-auto p-1 whitespace-pre-wrap wrap-break-word bg-transparent text-base leading-relaxed text-foreground outline-none placeholder:text-placeholder sm:text-sm";

/* ---------------- ComposerControl ---------------- */

export type ComposerControlSize = "sm" | "xs";

function composerControlClassName(size: ComposerControlSize, className?: string) {
  return cn(
    "relative inline-flex shrink-0 cursor-pointer items-center justify-center whitespace-nowrap rounded-(--control-radius) border border-transparent text-base outline-none hover:bg-accent data-pressed:bg-accent data-popup-open:bg-accent focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background disabled:pointer-events-none disabled:opacity-64 data-disabled:pointer-events-none data-disabled:opacity-64 pointer-coarse:after:absolute pointer-coarse:after:size-full pointer-coarse:after:min-h-11 pointer-coarse:after:min-w-11 [&:active:not([aria-haspopup])]:scale-[0.97] [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg]:-mx-0.5 [&_svg[data-composer-control-icon]]:mx-0",
    size === "xs"
      ? "h-7 gap-1 px-1.75 font-normal text-foreground/70 text-sm hover:text-foreground dark:text-muted-foreground sm:h-6 sm:text-xs [&_svg:not([class*='size-'])]:size-4 sm:[&_svg:not([class*='size-'])]:size-3.5 [&_svg]:mx-0"
      : "h-7 gap-1.5 px-2 font-medium text-foreground/80 [&_svg:not([class*='text-'])]:text-muted-foreground hover:text-foreground sm:text-sm [&_svg:not([class*='size-'])]:size-4.5 sm:[&_svg:not([class*='size-'])]:size-4",
    "aria-pressed:bg-accent aria-pressed:text-accent-foreground aria-pressed:hover:bg-accent/80",
    className,
  );
}

export function ComposerControl({ className, size = "sm", render, ...props }: useRender.ComponentProps<"button"> & { size?: ComposerControlSize }) {
  return useRender({
    defaultTagName: "button",
    props: mergeProps<"button">({ className: composerControlClassName(size, className), type: render ? undefined : ("button" as const) }, props),
    render,
  });
}

export function ComposerSelectControl({
  className,
  children,
  size = "sm",
  ...props
}: Omit<SelectPrimitive.Trigger.Props, "className"> & { className?: string; size?: ComposerControlSize }) {
  return (
    <SelectPrimitive.Trigger className={composerControlClassName(size, className)} {...props}>
      {children}
    </SelectPrimitive.Trigger>
  );
}

/* ---------------- primary actions ---------------- */

export function ComposerSendButton({ busy, className, ...props }: ComponentProps<"button"> & { busy?: boolean }) {
  return (
    <button
      type="button"
      className={cn(
        "relative isolate flex h-9 w-9 items-center justify-center overflow-hidden rounded-full shadow-xs transition-all duration-150 enabled:cursor-pointer enabled:inset-shadow-control-highlight hover:scale-105 active:inset-shadow-control-pressed active:shadow-none disabled:pointer-events-none disabled:shadow-none disabled:hover:scale-100 sm:h-8 sm:w-8 [&_svg]:pointer-events-none",
        "bg-message-action text-message-action-foreground enabled:shadow-message-action/24 hover:bg-message-action-hover disabled:bg-foreground/12 disabled:text-muted-foreground",
        className,
      )}
      aria-busy={busy || undefined}
      {...props}
    >
      {busy ? (
        <Spinner className="size-4" aria-hidden="true" />
      ) : (
        <svg width="14" height="14" viewBox="0 0 14 14" fill="none" aria-hidden="true">
          {/* Optically centered: the arrow head carries the visual weight, so the glyph sits 0.75px low. */}
          <path d="M7 12.25V3.25M7 3.25L3 7.25M7 3.25L11 7.25" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      )}
    </button>
  );
}

export function ComposerStopButton({ className, ...props }: ComponentProps<"button">) {
  return (
    <button
      type="button"
      className={cn(
        "flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full bg-destructive/90 text-white shadow-xs shadow-destructive/24 inset-shadow-control-highlight transition-colors duration-150 hover:bg-destructive active:inset-shadow-control-pressed active:shadow-none disabled:cursor-default disabled:opacity-64 disabled:hover:bg-destructive/90 [&_svg]:pointer-events-none",
        className,
      )}
      {...props}
    >
      <svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
        <rect x="2" y="2" width="8" height="8" rx="1.5" />
      </svg>
    </button>
  );
}
