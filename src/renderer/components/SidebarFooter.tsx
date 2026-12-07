import { AlertCircleIcon, ArchiveIcon, FolderCheckIcon, MessagesSquareIcon, DownloadIcon, FolderOpenIcon, LoaderIcon, SettingsIcon, UploadIcon } from "lucide-react";
import { useEffect, useState } from "react";
import type { UpdateState } from "../../shared/api";
import { cn } from "../lib/cn";
import { buildBackupZip } from "../lib/markdown";
import { useProviders } from "../lib/providers";
import { getState, showToast, useStore } from "../lib/store";
import { importBackup } from "./ImportDialog";
import { setView, useView } from "../lib/view";
import { attachEntry } from "../lib/chat";
import { useEntryDrop } from "../lib/dnd";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from "./db/menu";
import { Hint } from "./Hint";
import { relativeTime } from "./format";

export async function exportBackup() {
  const { name, bytes } = await buildBackupZip(getState().data);
  const path = await window.mindpalace.storage.exportZip(name, bytes);
  if (path) showToast(`Sicherung gespeichert: ${path}`);
}

/** DevBench footer: square sidebar icon buttons (SidebarMenuButton size="icon"). */
const ICON_BTN =
  "inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-(--control-radius) text-sidebar-muted-foreground/80 outline-hidden ring-ring hover:bg-sidebar-row-hover hover:text-sidebar-foreground focus-visible:ring-2 focus-visible:ring-inset active:bg-sidebar-row-active data-popup-open:bg-sidebar-row-hover data-popup-open:text-sidebar-foreground [&_svg]:size-4 [&_svg]:text-(--sidebar-icon-color) hover:[&_svg]:text-sidebar-foreground";

export function SidebarFooter() {
  const chatOpen = useView((v) => v.chatOpen);
  // Dropping an entry here opens "Fragen" with the entry as context.
  const drop = useEntryDrop((id) => {
    attachEntry(id);
    setView({ chatOpen: true, search: "", sidebarOpen: false });
  });
  return (
    <div className="flex shrink-0 flex-col gap-1 px-2 pt-1 pb-2">
      <UpdateCapsule />
      <div className="flex min-w-0 items-center gap-1">
        {/* "Fragen" (chat over all entries) lives here, apart from the topic navigation. */}
        <button
          type="button"
          onClick={() => setView({ chatOpen: !chatOpen, search: "" })}
          {...drop.props}
          aria-pressed={chatOpen}
          className={cn(
            "inline-flex h-8 min-w-0 flex-1 cursor-pointer items-center gap-2 rounded-(--control-radius) px-2 text-sm font-medium text-sidebar-foreground/90 outline-hidden ring-ring hover:bg-sidebar-row-hover focus-visible:ring-2 focus-visible:ring-inset [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-(--sidebar-icon-color)",
            chatOpen && "bg-sidebar-row-selected shadow-xs/5 ring-1 ring-inset ring-sidebar-border/70",
            drop.over && "bg-primary/8 ring-1 ring-inset ring-primary/60",
          )}
        >
          <MessagesSquareIcon />
          <span className="truncate">Fragen</span>
        </button>
        <SaveState />
        <Menu>
          <Hint label="Sicherung und Import">
            <MenuTrigger className={ICON_BTN} aria-label="Sicherung und Import">
              <ArchiveIcon />
            </MenuTrigger>
          </Hint>
          <MenuPopup side="top" align="end">
            <MenuItem onClick={() => void exportBackup()}>
              <DownloadIcon />
              Sicherung exportieren (ZIP)
            </MenuItem>
            <MenuItem onClick={() => void importBackup()}>
              <UploadIcon />
              Sicherung oder Gedankenbuch importieren …
            </MenuItem>
            <MenuSeparator />
            <MenuItem onClick={() => void window.mindpalace.storage.openFolder()}>
              <FolderOpenIcon />
              Datenordner öffnen
            </MenuItem>
          </MenuPopup>
        </Menu>
        <Hint label="Einstellungen">
          <button className={ICON_BTN} aria-label="Einstellungen" onClick={() => setView({ settingsOpen: "general" })}>
            <SettingsIcon />
          </button>
        </Hint>
      </div>
    </div>
  );
}

/** Save state: one quiet icon (local folder with a check) and the details in the tooltip; only problems get words. */
export function SaveState() {
  const save = useStore((s) => s.saveState);
  const path = useStore((s) => s.dataPath);
  useMinuteTick();
  const when = save.status === "saved" && save.at ? ` ${relativeTime(save.at)}` : "";
  const hint =
    save.status === "error"
      ? (save.error ?? "Speichern fehlgeschlagen")
      : save.status === "saving"
        ? "Speichert …"
        : `Lokal gespeichert${when}${path ? ` in ${path}` : ""}. Klicken öffnet den Ordner.`;
  const error = save.status === "error";
  return (
    <Hint label={hint} side="top">
      <button
        type="button"
        aria-label={error ? "Nicht gespeichert" : save.status === "saving" ? "Speichert" : "Gespeichert"}
        onClick={() => void window.mindpalace.storage.openFolder()}
        className={cn(ICON_BTN, error && "w-auto gap-1.5 px-2 text-xs text-destructive-foreground")}
      >
        {save.status === "saving" ? (
          <LoaderIcon className="animate-spin" />
        ) : error ? (
          <>
            <AlertCircleIcon className="text-destructive!" />
            Nicht gespeichert
          </>
        ) : (
          <FolderCheckIcon />
        )}
      </button>
    </Hint>
  );
}

function useMinuteTick() {
  const [, set] = useState(0);
  useEffect(() => {
    const t = setInterval(() => set((n) => n + 1), 30_000);
    return () => clearInterval(t);
  }, []);
}

/** Mirrors DevBench's SidebarUpdateCapsule: a round control that widens to show its label and action. */
function UpdateCapsule() {
  const st = useProviders((p) => p.update);
  if (st.status === "disabled" || st.status === "idle" || st.status === "upToDate" || st.status === "checking") return null;
  const failed = st.status === "error";
  const label =
    st.status === "available"
      ? `Update ${st.version}`
      : st.status === "downloading"
        ? `Lädt ${Math.round(st.percent)} %`
        : st.status === "ready"
          ? `${st.version} bereit`
          : "Update fehlgeschlagen";
  const action = st.status === "available" ? "Laden" : st.status === "ready" ? "Neu starten" : failed ? "Erneut" : null;
  const run = () => {
    if (st.status === "available") void window.mindpalace.updates.download();
    else if (st.status === "ready") void window.mindpalace.updates.install();
    else if (failed) void window.mindpalace.updates.check();
  };
  return (
    <div
      className={cn(
        "relative flex h-8 min-w-8 shrink-0 items-center justify-between rounded-full bg-sidebar-control-surface text-sidebar-foreground",
        failed && "ring-1 ring-destructive/40 ring-inset",
      )}
      title={failed ? st.message : undefined}
    >
      <button type="button" aria-label={label} onClick={run} className="absolute inset-0 cursor-pointer rounded-full outline-hidden ring-ring hover:bg-sidebar-row-hover focus-visible:ring-2 focus-visible:ring-inset" />
      <span className={cn("pointer-events-none relative min-w-0 truncate pl-3 text-xs", failed && "text-destructive")}>{label}</span>
      {action ? (
        <span className="pointer-events-none relative shrink-0 pr-3 pl-1.5 text-xs underline decoration-muted-foreground/60 underline-offset-3">{action}</span>
      ) : (
        <span className="pointer-events-none relative grid size-8 shrink-0 place-items-center">
          <LoaderIcon className="size-3.5 animate-spin" />
        </span>
      )}
      {st.status === "downloading" && (
        <span className="pointer-events-none absolute inset-x-3 bottom-1 h-0.5 overflow-hidden rounded-full bg-foreground/10">
          <span className="block h-full bg-primary" style={{ width: `${st.percent}%` }} />
        </span>
      )}
    </div>
  );
}

export function updateLabel(st: UpdateState): string {
  switch (st.status) {
    case "disabled":
      return st.reason;
    case "idle":
      return st.checkedAt ? `Zuletzt geprüft ${relativeTime(st.checkedAt)}` : "Noch nicht geprüft";
    case "checking":
      return "Suche nach Updates …";
    case "available":
      return `Version ${st.version} ist verfügbar.`;
    case "downloading":
      return `Lädt ${st.version} … ${Math.round(st.percent)} %`;
    case "ready":
      return `Version ${st.version} ist bereit. Neu starten, um sie zu installieren.`;
    case "upToDate":
      return `Aktuell, geprüft ${relativeTime(st.checkedAt)}`;
    case "error":
      return st.message;
  }
}

