import { useEffect, useRef, useState } from "react";
import {
  ArchiveIcon,
  ArchiveRestoreIcon,
  ArrowRightLeftIcon,
  CornerDownRightIcon,
  FlameIcon,
  GripVerticalIcon,
  ListTreeIcon,
  MoreHorizontalIcon,
  PencilIcon,
  PinIcon,
  PlusIcon,
  SparklesIcon,
  Trash2Icon,
  UserRoundIcon,
  XIcon,
} from "lucide-react";
import type { Entry } from "../../shared/api";
import {
  addSubtask,
  addSubtasks,
  archiveEntries,
  deleteSubtask,
  moveEntry,
  toggleDone,
  toggleSubtask,
  trashEntry,
  unarchiveEntry,
  updateEntry,
  updateSubtask,
} from "../lib/actions";
import { buildStepsPrompt, buildStructurePrompt, runAi, STEPS_SCHEMA, STRUCTURE_SCHEMA } from "../lib/ai";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { assigneeHue, displayTitle, formatDate, formatDue, isOverdue, parseAssigneeTag, pathLabel, topicPath } from "../lib/model";
import { commit, showToast, useStore } from "../lib/store";
import { setView, useView } from "../lib/view";
import { Badge } from "./db/badge";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger, MenuGroupLabel } from "./db/menu";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { Spinner } from "./db/spinner";
import { Textarea } from "./db/textarea";
import { Hint } from "./Hint";
import { SimpleSelect } from "./SimpleSelect";
import { TaskCheck } from "./TaskCheck";
import { TopicPickerList } from "./TopicPicker";

export function AssigneePill({ code, className }: { code: string; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex h-5 shrink-0 items-center rounded-sm px-1.5 text-2xs font-semibold tracking-wide",
        "bg-[oklch(0.95_0.035_var(--hue))] text-[oklch(0.45_0.12_var(--hue))] dark:bg-[oklch(0.3_0.06_var(--hue))] dark:text-[oklch(0.85_0.08_var(--hue))]",
        className,
      )}
      style={{ ["--hue" as string]: assigneeHue(code) }}
    >
      {code}
    </span>
  );
}

function AssigneePicker({ entry }: { entry: Entry }) {
  const assignees = useStore((s) => s.data.assignees);
  return (
    <Menu>
      <MenuTrigger
        className={cn("inline-flex h-5 cursor-pointer items-center rounded-sm outline-none", !entry.assignee && "opacity-0 group-hover/entry:opacity-100 data-popup-open:opacity-100")}
        onClick={(e) => e.stopPropagation()}
      >
        {entry.assignee ? (
          <AssigneePill code={entry.assignee} />
        ) : (
          <span className="inline-flex h-5 items-center rounded-sm border border-dashed border-input px-1.5 text-2xs text-muted-foreground">+ Bearbeiter</span>
        )}
      </MenuTrigger>
      <MenuPopup align="end">
        <MenuGroupLabel>Bearbeiter</MenuGroupLabel>
        {assignees.map((a) => (
          <MenuItem key={a} onClick={() => updateEntry(entry.id, { assignee: a }, `Bearbeiter ${a}`)}>
            <UserRoundIcon />
            {a}
          </MenuItem>
        ))}
        <MenuSeparator />
        <MenuItem disabled={!entry.assignee} onClick={() => updateEntry(entry.id, { assignee: null }, "Bearbeiter entfernt")}>
          <XIcon />
          Ohne Bearbeiter
        </MenuItem>
      </MenuPopup>
    </Menu>
  );
}

/** "Stichwort: Inhalt" gets a bold keyword. */
export function Bullet({ text }: { text: string }) {
  const m = /^([^:]{1,32}):\s+(.*)$/s.exec(text);
  return (
    <li className="marker:text-muted-foreground/60">
      {m ? (
        <>
          <span className="font-medium text-foreground">{m[1]}:</span> {m[2]}
        </>
      ) : (
        text
      )}
    </li>
  );
}

export function EntryRow({
  entry,
  groupTopicId,
  sortable,
  onDragStartRow,
  onDragOverRow,
  onDropRow,
  dropIndicator,
  archiveView,
}: {
  entry: Entry;
  groupTopicId: string | null;
  sortable?: boolean;
  onDragStartRow?: (e: React.DragEvent) => void;
  onDragOverRow?: (e: React.DragEvent) => void;
  onDropRow?: (e: React.DragEvent) => void;
  dropIndicator?: "before" | "after" | null;
  archiveView?: boolean;
}) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const expanded = useView((v) => !!v.expanded[entry.id]);
  const focus = useView((v) => v.focusEntry === entry.id);
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState<null | "steps" | "structure">(null);
  const [addingSub, setAddingSub] = useState(false);
  const [askComplete, setAskComplete] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const aiAvailable = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);

  useEffect(() => {
    if (focus && ref.current) {
      ref.current.scrollIntoView({ block: "center", behavior: "smooth" });
      const t = setTimeout(() => setView({ focusEntry: null }), 1600);
      return () => clearTimeout(t);
    }
  }, [focus]);

  const pathNames = topicPath(d.idx, entry.topicId).map((t) => t.name);
  const title = displayTitle(entry.title, pathNames);
  const isTask = entry.kind === "aufgabe";
  const subDone = entry.subtasks.filter((s) => s.done).length;
  let relPath = "";
  if (entry.topicId !== groupTopicId) {
    const depth = groupTopicId ? topicPath(d.idx, groupTopicId).length : 0;
    relPath = entry.topicId ? pathLabel(d.idx, entry.topicId, depth) : "Unsortiert";
  }
  const expand = (v?: boolean) => setView((s) => ({ expanded: { ...s.expanded, [entry.id]: v ?? !s.expanded[entry.id] } }));

  async function suggestSteps() {
    setBusy("steps");
    try {
      const res = await runAi<{ steps: string[] }>("steps", buildStepsPrompt(entry, pathLabel(d.idx, entry.topicId)), STEPS_SCHEMA);
      const existing = new Set(entry.subtasks.map((s) => s.text.toLowerCase()));
      const steps = res.steps.map((s) => s.trim()).filter((s) => s && !existing.has(s.toLowerCase()));
      if (steps.length) {
        addSubtasks(entry.id, steps);
        expand(true);
      } else showToast("Keine neuen Schritte gefunden.");
    } catch (err) {
      showToast(`Schritte vorschlagen fehlgeschlagen: ${(err as Error).message}`);
    } finally {
      setBusy(null);
    }
  }

  async function structure() {
    setBusy("structure");
    try {
      const res = await runAi<{ title: string; core: string; bullets: string[] }>("structure", buildStructurePrompt(entry, pathLabel(d.idx, entry.topicId)), STRUCTURE_SCHEMA);
      updateEntry(entry.id, { title: res.title || entry.title, body: res.core, bullets: res.bullets }, `„${entry.title}“ strukturiert`);
      showToast("Gedanke strukturiert", { undo: true });
      expand(true);
    } catch (err) {
      showToast(`Strukturieren fehlgeschlagen: ${(err as Error).message}`);
    } finally {
      setBusy(null);
    }
  }

  if (editing) return <EntryEditor entry={entry} onClose={() => setEditing(false)} />;

  const showSubtasks = isTask && (expanded || addingSub);

  return (
    <div
      ref={ref}
      onDragOver={onDragOverRow}
      onDrop={onDropRow}
      className={cn(
        "group/entry relative flex items-start gap-2.5 px-3 py-2.5 transition-colors hover:bg-accent/40 sm:px-4",
        focus && "animate-[pulse_1.2s_ease-out_1] bg-primary/6",
        dropIndicator === "before" && "shadow-[inset_0_2px_0_var(--primary)]",
        dropIndicator === "after" && "shadow-[inset_0_-2px_0_var(--primary)]",
      )}
    >
      <span
        draggable={!archiveView}
        onDragStart={
          sortable
            ? onDragStartRow
            : (e) => {
                e.dataTransfer.setData("application/x-mp-entry", entry.id);
                e.dataTransfer.effectAllowed = "move";
              }
        }
        className={cn(
          "absolute inset-y-0 left-0 flex w-3 cursor-grab items-center justify-center text-muted-foreground/60 opacity-0 sm:w-4",
          sortable && "group-hover/entry:opacity-100",
        )}
      >
        <GripVerticalIcon className="size-3" />
      </span>
      <span className="flex h-5 shrink-0 items-center">
        {isTask ? (
          <TaskCheck checked={entry.done} urgent={entry.urgent} onChange={() => toggleDone(entry.id)} />
        ) : entry.pinned ? (
          <PinIcon className="size-3.5 text-primary" />
        ) : (
          <span className="mx-[5px] size-1.5 rounded-full bg-muted-foreground/35" />
        )}
      </span>

      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-start gap-2">
          <button
            onClick={() => expand()}
            onDoubleClick={() => setEditing(true)}
            className={cn(
              "min-w-0 flex-1 cursor-pointer text-left text-sm leading-5 font-medium text-foreground [overflow-wrap:anywhere] outline-none",
              entry.done && "font-normal text-muted-foreground line-through",
            )}
          >
            {title || <span className="text-muted-foreground italic">Ohne Titel</span>}
          </button>
          <div className="flex h-5 shrink-0 items-center gap-1.5 text-xs text-muted-foreground">
            {relPath && (
              <Hint label={pathLabel(d.idx, entry.topicId)}>
                <Badge variant="outline" className="max-w-48 truncate font-normal text-muted-foreground">
                  {relPath}
                </Badge>
              </Hint>
            )}
            {entry.urgent && !entry.done && (
              <Badge variant="error" className="font-medium">
                Dringend
              </Badge>
            )}
            {entry.subtasks.length > 0 && (
              <span className="inline-flex items-center gap-1.5 tabular-nums">
                <span className="h-1 w-8 overflow-hidden rounded-full bg-muted">
                  <span className="block h-full rounded-full bg-primary" style={{ width: `${(subDone / entry.subtasks.length) * 100}%` }} />
                </span>
                {subDone}/{entry.subtasks.length}
              </span>
            )}
            {entry.due && !entry.done && <span className={cn("whitespace-nowrap tabular-nums", isOverdue(entry) ? "font-medium text-destructive" : "text-foreground/70")}>{formatDue(entry.due)}</span>}
            {isTask && !archiveView && <AssigneePicker entry={entry} />}
            {isTask && archiveView && entry.assignee && <AssigneePill code={entry.assignee} />}
          </div>
        </div>

        {!expanded && (entry.body || entry.bullets.length > 0) && (
          <button onClick={() => expand(true)} className="mt-0.5 flex w-full max-w-[100ch] min-w-0 cursor-pointer items-center gap-2 text-left text-xs text-muted-foreground">
            <span className="truncate">{entry.body || entry.bullets[0]}</span>
            {entry.bullets.length > 0 && <span className="shrink-0 text-foreground/60">{entry.bullets.length} Punkte ▸</span>}
          </button>
        )}
        {expanded && (entry.body || entry.bullets.length > 0) && (
          <div className="mt-1 max-w-[100ch] text-[13px] leading-relaxed text-foreground/80 select-text">
            {entry.body && <p className="whitespace-pre-wrap">{entry.body}</p>}
            {entry.bullets.length > 0 && (
              <ul className="mt-1 list-disc space-y-0.5 ps-4">
                {entry.bullets.map((b, i) => (
                  <Bullet key={i} text={b} />
                ))}
              </ul>
            )}
          </div>
        )}

        {showSubtasks && (
          <div className="mt-2 flex max-w-[100ch] flex-col gap-0.5">
            {entry.subtasks.map((s) => (
              <SubtaskRow
                key={s.id}
                entryId={entry.id}
                sub={s}
                onToggle={() => {
                  if (toggleSubtask(entry.id, s.id)) setAskComplete(true);
                }}
              />
            ))}
            <SubtaskAdd autoFocus={addingSub} onAdd={(t) => addSubtask(entry.id, t)} onDone={() => setAddingSub(false)} />
          </div>
        )}
        {askComplete && !entry.done && (
          <div className="mt-2 flex items-center gap-2 rounded-lg bg-primary/8 px-2.5 py-1.5 text-xs text-foreground/80">
            Alle Unteraufgaben erledigt.
            <Button size="xs" variant="link" className="h-auto px-0 text-primary" onClick={() => (toggleDone(entry.id), setAskComplete(false))}>
              Aufgabe abhaken
            </Button>
            <Button size="xs" variant="link" className="h-auto px-0 text-muted-foreground" onClick={() => setAskComplete(false)}>
              Nicht jetzt
            </Button>
          </div>
        )}
      </div>

      {/* Hover actions: a small glass toolbar like DevBench's row actions. */}
      <div
        className={cn(
          "dropdown-glass absolute top-1.5 right-2 z-10 hidden items-center gap-0.5 rounded-lg p-0.5 group-hover/entry:flex has-data-popup-open:flex",
          busy && "flex",
        )}
        onClick={(e) => e.stopPropagation()}
      >
        {busy && (
          <span className="inline-flex items-center gap-1.5 px-1.5 text-xs text-muted-foreground">
            <Spinner className="size-3" /> {busy === "steps" ? "Schritte …" : "Strukturiere …"}
          </span>
        )}
        {archiveView ? (
          <Button size="xs" variant="ghost" onClick={() => unarchiveEntry(entry.id)}>
            <ArchiveRestoreIcon /> Zurückholen
          </Button>
        ) : (
          <>
            {isTask && !entry.done && (
              <Act label="Unteraufgabe" onClick={() => (setAddingSub(true), expand(true))}>
                <CornerDownRightIcon />
              </Act>
            )}
            {isTask && !entry.done && aiAvailable && (
              <Act label="Unteraufgaben vorschlagen (KI)" onClick={suggestSteps} disabled={!!busy}>
                <SparklesIcon />
              </Act>
            )}
            {!isTask && aiAvailable && (entry.body.length > 60 || entry.bullets.length > 0) && (
              <Act label="Strukturieren (KI)" onClick={structure} disabled={!!busy}>
                <ListTreeIcon />
              </Act>
            )}
            {isTask && !entry.done && (
              <Act
                label={entry.urgent ? "Nicht mehr dringend" : "Dringend"}
                active={entry.urgent ? "text-destructive" : undefined}
                onClick={() => updateEntry(entry.id, { urgent: !entry.urgent }, entry.urgent ? "Dringend entfernt" : "Als dringend markiert")}
              >
                <FlameIcon />
              </Act>
            )}
            {!isTask && (
              <Act
                label={entry.pinned ? "Loslösen" : "Anheften"}
                active={entry.pinned ? "text-primary" : undefined}
                onClick={() => updateEntry(entry.id, { pinned: !entry.pinned }, entry.pinned ? "Losgelöst" : "Angeheftet")}
              >
                <PinIcon />
              </Act>
            )}
            <Act label="Bearbeiten" onClick={() => setEditing(true)}>
              <PencilIcon />
            </Act>
            <MovePopover entry={entry} />
            <Menu>
              <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Mehr" />}>
                <MoreHorizontalIcon />
              </MenuTrigger>
              <MenuPopup align="end">
                {(!isTask || entry.done) && (
                  <MenuItem onClick={() => archiveEntries([entry.id])}>
                    <ArchiveIcon />
                    Archivieren
                  </MenuItem>
                )}
                <MenuItem variant="destructive" onClick={() => trashEntry(entry.id)}>
                  <Trash2Icon />
                  In den Papierkorb
                </MenuItem>
              </MenuPopup>
            </Menu>
          </>
        )}
      </div>
    </div>
  );
}

function Act({ label, onClick, children, disabled, active }: { label: string; onClick: () => void; children: React.ReactNode; disabled?: boolean; active?: string }) {
  return (
    <Hint label={label}>
      <Button size="icon-xs" variant="ghost-muted" aria-label={label} disabled={disabled} onClick={onClick} className={active}>
        {children}
      </Button>
    </Hint>
  );
}

function MovePopover({ entry }: { entry: Entry }) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Hint label="Thema ändern">
        <PopoverTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Thema ändern" />}>
          <ArrowRightLeftIcon />
        </PopoverTrigger>
      </Hint>
      <PopoverPopup align="end" className="w-72 p-0">
        <TopicPickerList
          current={entry.topicId}
          onPick={(id) => {
            moveEntry(entry.id, id);
            setOpen(false);
          }}
        />
      </PopoverPopup>
    </Popover>
  );
}

function SubtaskRow({ entryId, sub, onToggle }: { entryId: string; sub: { id: string; text: string; done: boolean }; onToggle: () => void }) {
  const [edit, setEdit] = useState(false);
  const [text, setText] = useState(sub.text);
  return (
    <div className="group/sub flex min-h-6 items-center gap-2 rounded-md pe-1 text-[13px]">
      <TaskCheck size="sm" checked={sub.done} onChange={onToggle} />
      {edit ? (
        <input
          autoFocus
          value={text}
          onChange={(e) => setText(e.target.value)}
          onBlur={() => {
            if (text.trim() && text !== sub.text) updateSubtask(entryId, sub.id, text.trim());
            setEdit(false);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") (e.target as HTMLInputElement).blur();
            if (e.key === "Escape") (setText(sub.text), setEdit(false));
          }}
          className="h-6 min-w-0 flex-1 bg-transparent outline-none"
        />
      ) : (
        <span onDoubleClick={() => setEdit(true)} className={cn("min-w-0 flex-1 text-foreground/85", sub.done && "text-muted-foreground line-through")}>
          {sub.text}
        </span>
      )}
      <Button size="icon-micro" variant="ghost-muted" className="opacity-0 group-hover/sub:opacity-100" aria-label="Unteraufgabe löschen" onClick={() => deleteSubtask(entryId, sub.id)}>
        <XIcon />
      </Button>
    </div>
  );
}

function SubtaskAdd({ onAdd, onDone, autoFocus }: { onAdd: (t: string) => void; onDone: () => void; autoFocus?: boolean }) {
  const [v, setV] = useState("");
  return (
    <form
      className="flex min-h-6 items-center gap-2 text-[13px]"
      onSubmit={(e) => {
        e.preventDefault();
        if (v.trim()) onAdd(v.trim());
        setV("");
      }}
    >
      <PlusIcon className="size-3.5 text-muted-foreground" />
      <input
        autoFocus={autoFocus}
        value={v}
        placeholder="Unteraufgabe hinzufügen"
        onChange={(e) => setV(e.target.value)}
        onBlur={() => !v && onDone()}
        onKeyDown={(e) => e.key === "Escape" && (setV(""), onDone())}
        className="h-6 min-w-0 flex-1 bg-transparent outline-none placeholder:text-muted-foreground"
      />
    </form>
  );
}

/* ---------------- Editor ---------------- */

function EntryEditor({ entry, onClose }: { entry: Entry; onClose: () => void }) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const [kind, setKind] = useState(entry.kind);
  const [title, setTitle] = useState(entry.title);
  const [body, setBody] = useState(entry.body);
  const [bullets, setBullets] = useState(entry.bullets.join("\n"));
  const [due, setDue] = useState(entry.due ?? "");
  const [urgent, setUrgent] = useState(entry.urgent);
  const [assignee, setAssignee] = useState(entry.assignee ?? "");
  const [topicId, setTopicId] = useState(entry.topicId);
  const [pickOpen, setPickOpen] = useState(false);

  function save() {
    const parsed = parseAssigneeTag(title);
    commit(`„${parsed.text || entry.title}“ bearbeitet`, (dd) => {
      const e = dd.entries.find((x) => x.id === entry.id);
      if (!e) return;
      e.kind = kind;
      e.title = parsed.text.trim() || e.title;
      e.body = body.trim();
      e.bullets = kind === "gedanke" ? bullets.split("\n").map((b) => b.replace(/^[-•*]\s*/, "").trim()).filter(Boolean) : [];
      e.due = kind === "aufgabe" && due ? due : null;
      e.urgent = kind === "aufgabe" && urgent;
      const a = kind === "aufgabe" ? (parsed.assignee ?? assignee) || null : null;
      e.assignee = a;
      if (a && !dd.assignees.includes(a)) dd.assignees.push(a);
      e.topicId = topicId;
      e.updatedAt = Date.now();
    });
    onClose();
  }

  return (
    <div
      className="flex flex-col gap-3 bg-card px-3 py-3 sm:px-4"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) save();
      }}
    >
      <div className="flex flex-wrap items-center gap-2">
        <SimpleSelect
          className="w-32"
          value={kind}
          onChange={setKind}
          options={[
            { value: "aufgabe", label: "Aufgabe" },
            { value: "gedanke", label: "Gedanke" },
          ]}
        />
        <Popover open={pickOpen} onOpenChange={setPickOpen}>
          <PopoverTrigger render={<Button size="sm" variant="outline" className="max-w-80 justify-start font-normal" />}>
            <span className="truncate">{pathLabel(d.idx, topicId)}</span>
          </PopoverTrigger>
          <PopoverPopup align="start" className="w-72 p-0">
            <TopicPickerList current={topicId} onPick={(id) => (setTopicId(id), setPickOpen(false))} />
          </PopoverPopup>
        </Popover>
      </div>
      <Input autoFocus value={title} onChange={(e) => setTitle(e.target.value)} placeholder="Titel" className="font-medium" />
      <Textarea value={body} onChange={(e) => setBody(e.target.value)} placeholder={kind === "gedanke" ? "Kernsatz" : "Beschreibung"} />
      {kind === "gedanke" && (
        <Textarea value={bullets} onChange={(e) => setBullets(e.target.value)} placeholder="Stichpunkte, einer pro Zeile (z. B. „Offen: Rücksprache mit MS“)" />
      )}
      {kind === "aufgabe" && (
        <div className="flex flex-wrap items-center gap-2">
          <Input type="date" size="sm" className="w-40" value={due} onChange={(e) => setDue(e.target.value)} />
          <SimpleSelect
            className="w-36"
            value={assignee}
            onChange={setAssignee}
            options={[{ value: "", label: "Kein Bearbeiter" }, ...[...new Set([...data.assignees, ...(entry.assignee ? [entry.assignee] : [])])].map((a) => ({ value: a, label: a }))]}
          />
          <Button size="sm" variant={urgent ? "destructive-outline" : "outline"} onClick={() => setUrgent(!urgent)}>
            <FlameIcon /> Dringend
          </Button>
        </div>
      )}
      <div className="text-xs text-muted-foreground">
        Erstellt {formatDate(entry.createdAt)} · geändert {formatDate(entry.updatedAt)}
        {entry.original && (
          <details className="mt-1">
            <summary className="cursor-pointer">Ursprüngliche Notiz</summary>
            <p className="mt-1 rounded-lg bg-muted px-2.5 py-1.5 whitespace-pre-wrap select-text">{entry.original}</p>
          </details>
        )}
      </div>
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={onClose}>
          Abbrechen
        </Button>
        <Button size="sm" onClick={save}>
          Speichern
        </Button>
      </div>
    </div>
  );
}
