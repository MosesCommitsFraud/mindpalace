import { ArchiveIcon, CircleCheckIcon, FileJsonIcon, FolderIcon, LightbulbIcon, ListTodoIcon, UsersIcon } from "lucide-react";
import { useSyncExternalStore, type ReactNode } from "react";
import type { MindpalaceData } from "../../shared/api";
import { fromGedankenbuch, isGedankenbuchBackup, normalizeData } from "../lib/model";
import { getState, replaceData, showToast } from "../lib/store";
import { Button } from "./db/button";
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle } from "./db/dialog";

/*
 * Import / migration: reads a Mindpalace backup (mindpalace.json or ZIP) or a backup of the old
 * Gedankenbuch artifact (gedankenbuch.json, "Gedankenbuch <Datum>.zip" or its localStorage state),
 * shows what was recognised, and merges it on confirmation (one undoable step).
 */

interface Pending {
  source: "gedankenbuch" | "mindpalace";
  data: MindpalaceData;
}

let pending: Pending | null = null;
const listeners = new Set<() => void>();
function setPending(p: Pending | null) {
  pending = p;
  for (const l of listeners) l();
}

export async function importBackup() {
  let text: string | null;
  try {
    text = await window.mindpalace.storage.importJson();
  } catch (e) {
    showToast(e instanceof Error ? e.message.replace(/^Error invoking remote method '[^']+': (Error: )?/, "") : "Die Datei konnte nicht gelesen werden.");
    return;
  }
  if (!text) return;
  try {
    const raw = JSON.parse(text);
    const gb = isGedankenbuchBackup(raw);
    const data = gb ? fromGedankenbuch(raw, []) : normalizeData(raw);
    if (!data.topics.length && !data.entries.length) return showToast("In der Datei wurden keine Themen oder Einträge gefunden.");
    setPending({ source: gb ? "gedankenbuch" : "mindpalace", data });
  } catch {
    showToast("Die Datei ist keine gültige Sicherung (Mindpalace oder Gedankenbuch, als ZIP oder JSON).");
  }
}

function apply(p: Pending) {
  const cur = getState().data;
  const inc = p.data;
  const tIds = new Set(inc.topics.map((t) => t.id));
  const eIds = new Set(inc.entries.map((e) => e.id));
  const label = `${inc.entries.length} Einträge und ${inc.topics.length} Themen ${p.source === "gedankenbuch" ? "aus dem Gedankenbuch übernommen" : "importiert"}`;
  replaceData(label, {
    ...cur,
    topics: [...cur.topics.filter((t) => !tIds.has(t.id)), ...inc.topics],
    entries: [...cur.entries.filter((e) => !eIds.has(e.id)), ...inc.entries],
    assignees: [...new Set([...cur.assignees, ...inc.assignees])],
  });
  setPending(null);
  showToast(`${label}.`, { undo: true });
}

export function ImportDialog() {
  const p = useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => pending,
  );
  return (
    <Dialog open={!!p} onOpenChange={(o) => !o && setPending(null)}>
      {p && <ImportPreview p={p} />}
    </Dialog>
  );
}

function ImportPreview({ p }: { p: Pending }) {
  const cur = getState().data;
  const { topics, entries, assignees } = p.data;
  const active = entries.filter((e) => !e.archived);
  const thoughts = active.filter((e) => e.kind === "gedanke");
  const tasks = active.filter((e) => e.kind === "aufgabe");
  const openTasks = tasks.filter((t) => !t.done);
  const archived = entries.filter((e) => e.archived);
  const unsorted = active.filter((e) => !e.topicId);
  const subTopics = topics.filter((t) => t.parentId);
  const archivedTopics = topics.filter((t) => t.archived);
  const curT = new Set(cur.topics.map((t) => t.id));
  const curE = new Set(cur.entries.map((e) => e.id));
  const updates = topics.filter((t) => curT.has(t.id)).length + entries.filter((e) => curE.has(e.id)).length;
  const newPeople = assignees.filter((a) => !cur.assignees.includes(a));
  const people = [...new Set(entries.map((e) => e.assignee).filter(Boolean))] as string[];

  return (
    <DialogPopup className="max-w-lg">
      <DialogHeader>
        <DialogTitle>{p.source === "gedankenbuch" ? "Aus dem Gedankenbuch übernehmen" : "Sicherung importieren"}</DialogTitle>
        <DialogDescription>
          {p.source === "gedankenbuch"
            ? "Die Datei stammt aus dem alten Gedankenbuch-Artifact. Das wurde darin erkannt:"
            : "Das wurde in der Mindpalace-Sicherung erkannt:"}
        </DialogDescription>
      </DialogHeader>
      <DialogPanel>
        <div className="flex flex-col gap-4">
          <div className="overflow-hidden rounded-xl border bg-card">
            <Stat icon={<FolderIcon />} label="Themen" value={topics.length} detail={join([subTopics.length && `${subTopics.length} Unterthemen`, archivedTopics.length && `${archivedTopics.length} archiviert`])} />
            <Stat icon={<LightbulbIcon />} label="Gedanken" value={thoughts.length} detail={join([thoughts.filter((t) => t.bullets.length).length && `${thoughts.filter((t) => t.bullets.length).length} mit Stichpunkten`, thoughts.filter((t) => t.pinned).length && `${thoughts.filter((t) => t.pinned).length} angeheftet`])} />
            <Stat icon={<ListTodoIcon />} label="Aufgaben" value={tasks.length} detail={join([`${openTasks.length} offen`, tasks.length - openTasks.length && `${tasks.length - openTasks.length} erledigt`, openTasks.filter((t) => t.urgent).length && `${openTasks.filter((t) => t.urgent).length} dringend`])} />
            <Stat icon={<ArchiveIcon />} label="Archiv" value={archived.length} />
            <Stat icon={<UsersIcon />} label="Bearbeiter" value={people.length} detail={people.slice(0, 8).join(", ")} />
          </div>
          <ul className="flex flex-col gap-1.5 text-xs text-muted-foreground">
            {unsorted.length > 0 && <Note>{unsorted.length} Einträge ohne Thema landen unter „Unsortiert“.</Note>}
            {newPeople.length > 0 && <Note>Neue Kürzel werden angelegt: {newPeople.join(", ")}.</Note>}
            {updates > 0 ? (
              <Note>{updates} Themen oder Einträge gibt es schon; sie werden mit dem Stand aus der Datei überschrieben.</Note>
            ) : (
              <Note>Nichts davon gibt es schon. Vorhandene Daten bleiben unverändert.</Note>
            )}
            <Note>Rückgängig ist danach mit Ctrl+Z möglich.</Note>
          </ul>
        </div>
      </DialogPanel>
      <DialogFooter>
        <Button variant="ghost" onClick={() => setPending(null)}>
          Abbrechen
        </Button>
        <Button onClick={() => apply(p)}>
          <FileJsonIcon /> {topics.length + entries.length} übernehmen
        </Button>
      </DialogFooter>
    </DialogPopup>
  );
}

function join(parts: (string | number | false | null | undefined)[]) {
  return parts.filter((x): x is string => typeof x === "string" && !!x).join(", ");
}

function Stat({ icon, label, value, detail }: { icon: ReactNode; label: string; value: number; detail?: string }) {
  return (
    <div className="flex items-center gap-3 border-b px-4 py-2.5 last:border-b-0 [&_svg]:size-4 [&_svg]:shrink-0 [&_svg]:text-muted-foreground">
      {icon}
      <span className="text-sm text-foreground">{label}</span>
      <span className="min-w-0 flex-1 truncate text-end text-xs text-muted-foreground">{detail}</span>
      <span className="w-10 shrink-0 text-end text-sm font-medium tabular-nums text-foreground">{value}</span>
    </div>
  );
}

function Note({ children }: { children: ReactNode }) {
  return (
    <li className="flex gap-2">
      <CircleCheckIcon className="mt-px size-3.5 shrink-0" />
      <span>{children}</span>
    </li>
  );
}
