import { AlertCircleIcon, ArrowDownToLineIcon, CheckIcon, DownloadIcon, FolderOpenIcon, LoaderIcon, RefreshCwIcon, Settings2Icon, UploadIcon } from "lucide-react";
import type { UpdateState } from "../../shared/api";
import { cn } from "../lib/cn";
import { buildBackupZip } from "../lib/markdown";
import { fromGedankenbuch, isGedankenbuchBackup, normalizeData } from "../lib/model";
import { useProviders } from "../lib/providers";
import { getState, replaceData, showToast, useStore } from "../lib/store";
import { setView } from "../lib/view";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger } from "./db/menu";
import { Hint } from "./Hint";
import { relativeTime } from "./format";

export async function exportBackup() {
  const { name, bytes } = await buildBackupZip(getState().data);
  const path = await window.mindpalace.storage.exportZip(name, bytes);
  if (path) showToast(`Sicherung gespeichert: ${path}`);
}

export async function importBackup() {
  const text = await window.mindpalace.storage.importJson();
  if (!text) return;
  try {
    const raw = JSON.parse(text);
    const incoming = isGedankenbuchBackup(raw) ? fromGedankenbuch(raw, getState().data.assignees) : normalizeData(raw);
    if (!incoming.topics.length && !incoming.entries.length) return showToast("In der Datei wurden keine Einträge gefunden.");
    const cur = getState().data;
    const tIds = new Set(incoming.topics.map((t) => t.id));
    const eIds = new Set(incoming.entries.map((e) => e.id));
    replaceData(`${incoming.entries.length} Einträge und ${incoming.topics.length} Themen importiert`, {
      ...cur,
      topics: [...cur.topics.filter((t) => !tIds.has(t.id)), ...incoming.topics],
      entries: [...cur.entries.filter((e) => !eIds.has(e.id)), ...incoming.entries],
      assignees: [...new Set([...cur.assignees, ...incoming.assignees])],
    });
    showToast(`${incoming.entries.length} Einträge und ${incoming.topics.length} Themen importiert.`, { undo: true });
  } catch {
    showToast("Die Datei ist keine gültige Sicherung (mindpalace.json oder gedankenbuch.json).");
  }
}

const ROUND =
  "inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full text-(--sidebar-icon-color) outline-hidden ring-ring transition-colors hover:bg-sidebar-row-hover hover:text-sidebar-foreground focus-visible:ring-2 focus-visible:ring-inset data-popup-open:bg-sidebar-row-hover [&_svg]:size-4";

export function SidebarFooter() {
  return (
    <div className="flex shrink-0 items-center gap-1 border-t border-sidebar-border p-2">
      <Hint label="Einstellungen">
        <button className={ROUND} aria-label="Einstellungen" onClick={() => setView({ settingsOpen: "general" })}>
          <Settings2Icon />
        </button>
      </Hint>
      <Menu>
        <Hint label="Sicherung">
          <MenuTrigger className={ROUND} aria-label="Sicherung">
            <ArrowDownToLineIcon />
          </MenuTrigger>
        </Hint>
        <MenuPopup side="top" align="start">
          <MenuItem onClick={() => void exportBackup()}>
            <DownloadIcon />
            Sicherung exportieren (ZIP)
          </MenuItem>
          <MenuItem onClick={() => void importBackup()}>
            <UploadIcon />
            Sicherung importieren …
          </MenuItem>
          <MenuSeparator />
          <MenuItem onClick={() => void window.mindpalace.storage.openFolder()}>
            <FolderOpenIcon />
            Datenordner öffnen
          </MenuItem>
        </MenuPopup>
      </Menu>
      <UpdateCapsule />
    </div>
  );
}

/** Subtle save state for the top bar ("Gespeichert"), like DevBench's quiet status text. */
export function SaveState() {
  const save = useStore((s) => s.saveState);
  const path = useStore((s) => s.dataPath);
  if (save.status === "idle") return null;
  return (
    <Hint label={save.status === "error" ? (save.error ?? "Fehler") : (path ?? "")} side="bottom">
      <span className={cn("inline-flex shrink-0 items-center gap-1 text-xs text-muted-foreground", save.status === "error" && "text-destructive")}>
        {save.status === "saving" ? <LoaderIcon className="size-3 animate-spin" /> : save.status === "error" ? <AlertCircleIcon className="size-3" /> : <CheckIcon className="size-3" />}
        {save.status === "saving" ? "Speichert …" : save.status === "error" ? "Nicht gespeichert" : "Gespeichert"}
      </span>
    </Hint>
  );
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
        "relative ml-auto flex h-8 min-w-8 shrink-0 items-center justify-end rounded-full bg-sidebar-control-surface text-sidebar-foreground",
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
      return `Aktuell · geprüft ${relativeTime(st.checkedAt)}`;
    case "error":
      return st.message;
  }
}

void RefreshCwIcon;
