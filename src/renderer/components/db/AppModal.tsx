// Controlled port of DevBench components/AppRouteModal.tsx (the large Settings / Usage
// modal). Router, command-palette and workspace-focus integration are removed; the
// backdrop, viewport, popup classes and close button are unchanged.
import { Dialog as DialogPrimitive } from "@base-ui/react/dialog";
import { XIcon } from "lucide-react";
import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";

import { Button } from "./button";
import { DialogBackdrop } from "./dialog";
import { closeOpenPopups } from "./open-popups";
import { SharedTooltipTrigger } from "./shared-tooltip";
import { useNativeTitlebarHeight } from "./hooks/windowControlsOverlay";

export function AppModal({
  open,
  onClose,
  label,
  children,
}: {
  open: boolean;
  onClose: () => void;
  label: string;
  children: ReactNode;
}) {
  const backdropPressRef = useRef(false);
  const popupRef = useRef<HTMLDivElement>(null);
  const nativeTitlebarHeight = useNativeTitlebarHeight();
  // Popups opened before the modal would stay drawn above it.
  useEffect(() => {
    if (open) closeOpenPopups();
  }, [open]);

  return (
    <DialogPrimitive.Root
      open={open}
      disablePointerDismissal
      onOpenChange={(nextOpen, eventDetails) => {
        if (nextOpen) return;
        if (eventDetails.reason === "escape-key" && eventDetails.event.repeat) {
          return eventDetails.cancel();
        }
        blurFocusedWithin(popupRef.current);
        onClose();
      }}
    >
      <DialogPrimitive.Portal>
        <DialogBackdrop />
        <DialogPrimitive.Viewport
          style={
            {
              "--app-modal-titlebar-height": `${nativeTitlebarHeight}px`,
              "--app-modal-top-inset": `max(env(safe-area-inset-top), ${nativeTitlebarHeight}px)`,
              "--app-modal-sm-top": `max(1.5rem, ${nativeTitlebarHeight}px)`,
            } as CSSProperties
          }
          className="fixed inset-0 z-50 flex items-center justify-center [-webkit-app-region:no-drag] sm:p-6 sm:pt-(--app-modal-sm-top) lg:p-10"
          onPointerDown={(event) => {
            backdropPressRef.current = event.target === event.currentTarget;
          }}
          onPointerUp={(event) => {
            if (event.target !== event.currentTarget) backdropPressRef.current = false;
          }}
          onClick={(event) => {
            if (backdropPressRef.current && event.target === event.currentTarget) {
              blurFocusedWithin(popupRef.current);
              onClose();
            }
            backdropPressRef.current = false;
          }}
        >
          <DialogPrimitive.Popup
            ref={popupRef}
            initialFocus={popupRef}
            aria-label={label}
            data-slot="dialog-popup"
            data-app-modal=""
            className="relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden bg-background max-sm:pt-(--app-modal-top-inset) max-sm:pb-safe text-foreground outline-none transition-[opacity,scale] duration-150 ease-out [-webkit-app-region:no-drag] data-ending-style:scale-[0.985] data-ending-style:opacity-0 data-starting-style:scale-[0.985] data-starting-style:opacity-0 sm:max-h-[60rem] sm:max-w-[80rem] sm:rounded-2xl sm:border sm:shadow-2xl/40"
          >
            <div
              aria-hidden
              className="absolute inset-x-0 top-0 hidden h-(--app-modal-titlebar-height) [-webkit-app-region:drag] max-sm:block"
            />
            {children}
          </DialogPrimitive.Popup>
        </DialogPrimitive.Viewport>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

function blurFocusedWithin(container: HTMLElement | null) {
  const focused = document.activeElement;
  if (focused instanceof HTMLElement && container?.contains(focused)) focused.blur();
}

/** DevBench: AppRouteModalClose. */
export function AppModalClose({
  label = "Schließen",
  tooltip = "Schließen (Esc)",
}: {
  label?: string;
  tooltip?: ReactNode;
}) {
  return (
    <SharedTooltipTrigger
      render={
        <DialogPrimitive.Close aria-label={label} render={<Button size="icon-sm" variant="ghost" />} />
      }
      label={tooltip}
      side="bottom"
    >
      <XIcon />
    </SharedTooltipTrigger>
  );
}

/**
 * The Settings modal frame from DevBench routes/_chat.settings.tsx: nav column on the left,
 * a 48px header with breadcrumb and close button, and the scrolling content below.
 */
export function AppModalSplitLayout({
  nav,
  header,
  headerActions,
  children,
}: {
  nav: ReactNode;
  header: ReactNode;
  headerActions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="relative flex min-h-0 flex-1">
      {nav}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <header className="flex h-12 shrink-0 items-center gap-3 border-b ps-5 pe-2">
          {header}
          <div className="ms-auto flex shrink-0 items-center gap-1">
            {headerActions}
            <AppModalClose />
          </div>
        </header>
        <div className="min-h-0 flex flex-1 flex-col">{children}</div>
      </div>
    </div>
  );
}
