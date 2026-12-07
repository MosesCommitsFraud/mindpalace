import { useEffect, useRef, useState } from "react";
import {
  ArchiveIcon,
  ArchiveRestoreIcon,
  ArrowRightLeftIcon,
  BellIcon,
  CalendarIcon,
  CheckIcon,
  CopyIcon,
  FolderIcon,
  LightbulbIcon,
  CornerDownRightIcon,
  GripVerticalIcon,
  Link2Icon,
  ListTreeIcon,
  MoreHorizontalIcon,
  PencilIcon,
  PinIcon,
  PlusIcon,
  Trash2Icon,
  UserRoundIcon,
  UserRoundPlusIcon,
  XIcon,
} from "lucide-react";
import type { Entry, Priority } from "../../shared/api";
import {
  addSubtask,
  addSubtasks,
  archiveEntries,
  deleteSubtask,
  linkEntries,
  moveEntry,
  setPriority,
  toggleDone,
  toggleSubtask,
  trashEntry,
  unarchiveEntry,
  unlinkEntries,
  updateEntry,
  updateSubtask,
} from "../lib/actions";
import { buildStepsPrompt, buildStructurePrompt, runAi, STEPS_SCHEMA, STRUCTURE_SCHEMA } from "../lib/ai";
import { cn } from "../lib/cn";
import { beginEntryDrag, setDragGhost } from "../lib/dnd";
import { derived } from "../lib/derive";
import { assigneeHue, displayTitle, priorityFields, todayIso, formatDate, formatDue, isOverdue, parseAssigneeTag, pathLabel, topicPath } from "../lib/model";
import { commit, getState, showToast, useStore } from "../lib/store";
import { copyEntry } from "../lib/exportTasks";
import { setView, useView } from "../lib/view";
import { Badge } from "./db/badge";
import { Button } from "./db/button";
import { DatePicker } from "./DatePicker";
import { Input } from "./db/input";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger, MenuGroupLabel, useContextMenu } from "./db/menu";
import { defaultRemindAt, formatReminder, isoOf, parseRecurrence, recurrenceLabel, recurrenceToString, timeOf } from "../../shared/reminders";
import { defaultReminderTime } from "../lib/actions";
import { RecurrenceMark, ReminderBell, ReminderMenuItems, SourceBadge } from "./Reminders";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { Spinner } from "./db/spinner";
import { Textarea } from "./db/textarea";
import { AiIcon } from "./AiIcon";
import { Hint } from "./Hint";
import { SimpleSelect } from "./SimpleSelect";
import { TaskCheck } from "./TaskCheck";
import { PriorityIcon, PriorityOptions, PrioritySelect, priorityLabel } from "./PriorityIcon";
import { AssigneeAvatar, AssigneeChips } from "./Assignee";
import { TopicPickerList } from "./TopicPicker";
import { EntryPickerList, LinkChip } from "./EntryChip";

import { AssigneePill } from "./Assignee";
import { hueStyle, TOPIC_TILE_TINT, useTopicHue } from "./TopicIcon";
export { AssigneePill };

/** Avatar of the assignee (click = change). Without one, a "+ person" icon for the hover slot. */
function AssigneePicker({ entry, empty }: { entry: Entry; empty?: boolean }) {
  const assignees = useStore((s) => s.data.assignees);
  return (
    <Menu>
      <Hint label={entry.assignee ? `Bearbeiter: ${entry.assignee}` : "Bearbeiter zuweisen"}>
        {empty ? (
          <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Bearbeiter zuweisen" />} onClick={(e) => e.stopPropagation()}>
            <UserRoundPlusIcon />
          </MenuTrigger>
        ) : (
          <MenuTrigger className="inline-flex h-5 cursor-pointer items-center rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring" onClick={(e) => e.stopPropagation()}>
            <AssigneePill code={entry.assignee!} />
          </MenuTrigger>
        )}
      </Hint>
      <MenuPopup align="end">
        <MenuGroupLabel>Bearbeiter</MenuGroupLabel>
        {assignees.length === 0 && <div className="px-2 py-1.5 text-xs text-muted-foreground">Noch keine Bearbeiter angelegt.</div>}
        {assignees.map((a) => (
          <MenuItem key={a} onClick={() => updateEntry(entry.id, { assignee: a }, `Bearbeiter ${a}`)}>
            <AssigneePill code={a} className="min-w-9 justify-center" />
            {entry.assignee === a && <CheckIcon className="ms-auto size-3.5" />}
          </MenuItem>
        ))}
        {entry.assignee && (
          <>
            <MenuSeparator />
            <MenuItem onClick={() => updateEntry(entry.id, { assignee: null }, "Bearbeiter entfernt")}>
              <XIcon />
              Ohne Bearbeiter
            </MenuItem>
          </>
        )}
      </MenuPopup>
    </Menu>
  );
}

/** Small ring that fills with the done share of the subtasks. */
function ProgressRing({ done, total }: { done: number; total: number }) {
  const r = 5;
  const c = 2 * Math.PI * r;
  return (
    <svg viewBox="0 0 14 14" className="size-3.5 shrink-0 -rotate-90" aria-hidden>
      <circle cx="7" cy="7" r={r} fill="none" stroke="currentColor" strokeOpacity="0.25" strokeWidth="2" />
      <circle cx="7" cy="7" r={r} fill="none" stroke="var(--primary)" strokeWidth="2" strokeLinecap="round" strokeDasharray={`${(done / total) * c} ${c}`} />
    </svg>
  );
}

/**
 * Subtask progress: one segment per subtask (a continuous bar past 10), filled segments shift from orange to green
 * as the task gets done; a check once everything is ticked. On narrow rows it shrinks to the ring.
 */
function SubtaskMeter({ done, total, onClick }: { done: number; total: number; onClick: () => void }) {
  const share = total ? done / total : 0;
  const complete = total > 0 && done === total;
  // Hue walks from orange (45) to green (150) with the share done.
  const style = { ["--meter-hue" as string]: Math.round(45 + 105 * share) } as React.CSSProperties;
  const FILL = "bg-[oklch(0.74_0.17_var(--meter-hue))] dark:bg-[oklch(0.76_0.16_var(--meter-hue))]";
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      style={style}
      className={cn(
        "inline-flex h-5 shrink-0 cursor-pointer items-center gap-1.5 rounded-md border px-1.5 text-xs font-medium whitespace-nowrap tabular-nums transition-colors",
        complete
          ? "border-[oklch(0.85_0.07_150)] bg-[oklch(0.96_0.04_150)] text-[oklch(0.45_0.12_150)] dark:border-[oklch(0.42_0.08_150)] dark:bg-[oklch(0.3_0.06_150)] dark:text-[oklch(0.85_0.1_150)]"
          : "border-border/70 bg-background/60 text-foreground/75 hover:border-border hover:text-foreground",
      )}
    >
      <span className="@md/entry:hidden">
        <ProgressRing done={done} total={total} />
      </span>
      {complete ? (
        <CheckIcon className="hidden size-3 @md/entry:block" strokeWidth={3} aria-hidden />
      ) : total <= 10 ? (
        <span className="hidden items-center gap-0.5 @md/entry:flex" aria-hidden>
          {Array.from({ length: total }, (_, i) => (
            <span key={i} className={cn("h-2.5 w-2 rounded-[3px] transition-colors", i < done ? FILL : "bg-foreground/12")} />
          ))}
        </span>
      ) : (
        <span className="hidden h-2.5 w-20 overflow-hidden rounded-full bg-foreground/12 @md/entry:block" aria-hidden>
          <span className={cn("block h-full rounded-full", FILL)} style={{ width: `${Math.round(share * 100)}%` }} />
        </span>
      )}
      <span>
        {done}
        <span className="opacity-55">/{total}</span>
      </span>
    </button>
  );
}

const CHIP = "inline-flex h-5 shrink-0 items-center gap-1 rounded-md border border-border/70 bg-background/60 px-1.5 text-xs whitespace-nowrap text-muted-foreground [&_svg]:size-3 [&_svg]:shrink-0";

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
  const [linkOpen, setLinkOpen] = useState(false);
  const [moveOpen, setMoveOpen] = useState(false);
  const ctx = useContextMenu();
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
  const topicTint = useTopicHue(entry.topicId);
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
      // The whole row drags: into another topic (folders, breadcrumbs, sidebar) or into "Fragen".
      draggable={!archiveView}
      onDragStart={
        archiveView
          ? undefined
          : (e) => {
              setDragGhost(e);
              beginEntryDrag(entry.id);
              if (sortable && onDragStartRow) onDragStartRow(e);
              else {
                e.dataTransfer.setData("application/x-mp-entry", entry.id);
                e.dataTransfer.effectAllowed = "move";
              }
            }
      }
      onDragOver={onDragOverRow}
      onDrop={onDropRow}
      onContextMenu={archiveView ? undefined : ctx.onContextMenu}
      className={cn(
        "group/entry @container/entry relative flex items-start gap-2.5 px-3 py-2.5 transition-colors select-none hover:bg-accent/40 sm:px-4",
        !archiveView && "active:cursor-grabbing",
        focus && "animate-[pulse_1.2s_ease-out_1] bg-primary/6",
        dropIndicator === "before" && "shadow-[inset_0_2px_0_var(--primary)]",
        dropIndicator === "after" && "shadow-[inset_0_-2px_0_var(--primary)]",
      )}
    >
      <span
        aria-hidden
        className={cn(
          "absolute inset-y-0 left-0 flex w-3 cursor-grab items-center justify-center text-muted-foreground/60 opacity-0 sm:w-4",
          sortable && "group-hover/entry:opacity-100",
        )}
      >
        <GripVerticalIcon className="size-3" />
      </span>
      <span className="flex h-5 shrink-0 items-center">
        {isTask ? (
          <TaskCheck checked={entry.done} urgent={entry.priority === 4} onChange={() => toggleDone(entry.id)} />
        ) : entry.pinned ? (
          <PinIcon className="size-3.5 text-primary" />
        ) : (
          <LightbulbIcon className="size-3.5 text-muted-foreground/55" aria-label="Gedanke" />
        )}
      </span>

      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-start gap-2">
          {isTask && !entry.done && entry.priority > 0 && (
            <span className="flex h-5 shrink-0 items-center">{archiveView ? <PriorityMark entry={entry} /> : <PriorityPicker entry={entry} />}</span>
          )}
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
          {/* Meta as compact chips; fewer and smaller on narrow rows (container queries), never wrapped. */}
          <div className="flex h-5 shrink-0 items-center gap-1.5">
            {relPath && (
              <Hint label={pathLabel(d.idx, entry.topicId)}>
                <span className={cn(CHIP, "hidden max-w-44 @xl/entry:inline-flex", topicTint !== null && TOPIC_TILE_TINT)} style={hueStyle(topicTint)}>
                  <FolderIcon />
                  <span className="truncate">{relPath}</span>
                </span>
              </Hint>
            )}
            {entry.subtasks.length > 0 && (
              <Hint label={`${subDone} von ${entry.subtasks.length} Unteraufgaben erledigt${showSubtasks ? "" : " – anzeigen"}`}>
                <span className="inline-flex shrink-0">
                  <SubtaskMeter done={subDone} total={entry.subtasks.length} onClick={() => expand()} />
                </span>
              </Hint>
            )}
            <span className="hidden items-center gap-1.5 text-muted-foreground empty:hidden @md/entry:inline-flex">
              <SourceBadge entry={entry} />
              {!archiveView && <ReminderBell entry={entry} />}
              <RecurrenceMark entry={entry} />
            </span>
            {entry.due && !entry.done && <span className={cn("text-xs whitespace-nowrap tabular-nums", isOverdue(entry) ? "font-medium text-destructive" : "text-foreground/70")}>{formatDue(entry.due)}</span>}
            {isTask && entry.assignee && (archiveView ? <AssigneePill code={entry.assignee} /> : <AssigneePicker entry={entry} />)}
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

        {(entry.links ?? []).length > 0 && (
          <div className="mt-1.5 flex flex-wrap items-center gap-1">
            <Link2Icon className="size-3 shrink-0 text-muted-foreground" aria-label="Verknüpft mit" />
            {(entry.links ?? [])
              .map((id) => data.entries.find((x) => x.id === id))
              .filter((x): x is Entry => !!x)
              .map((x) => (
                <LinkChip key={x.id} entry={x} onUnlink={archiveView ? undefined : () => unlinkEntries(entry.id, x.id)} />
              ))}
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

      {/* Hover actions: an in-flow slot at the end of the row, so they never cover the meta. Narrow rows keep only "Mehr". */}
      <div
        className={cn(
          // Takes no room until the row is hovered, then slides open and pushes the meta aside.
          "flex h-5 max-w-0 shrink-0 items-center gap-0.5 overflow-hidden opacity-0 transition-[max-width,opacity,margin] duration-200 ease-out -ms-2",
          "group-hover/entry:ms-0 group-hover/entry:max-w-32 group-hover/entry:opacity-100 group-focus-within/entry:ms-0 group-focus-within/entry:max-w-32 group-focus-within/entry:opacity-100 has-data-popup-open:ms-0 has-data-popup-open:max-w-32 has-data-popup-open:opacity-100",
          busy && "ms-0 max-w-32 opacity-100",
        )}
        onClick={(e) => e.stopPropagation()}
      >
        {busy && (
          <span className="inline-flex items-center gap-1.5 px-1 text-xs text-muted-foreground">
            <Spinner className="size-3" />
            <span className="hidden @lg/entry:inline">{busy === "steps" ? "Schritte" : "Strukturiere"}</span>
          </span>
        )}
        {archiveView ? (
          <Act label="Zurückholen" onClick={() => unarchiveEntry(entry.id)}>
            <ArchiveRestoreIcon />
          </Act>
        ) : (
          <>
            {isTask && !entry.done && !entry.assignee && (
              <span className="hidden @md/entry:contents">
                <AssigneePicker entry={entry} empty />
              </span>
            )}
            {isTask && !entry.done && (
              <Act label="Unteraufgabe" className="hidden @md/entry:inline-flex" onClick={() => (setAddingSub(true), expand(true))}>
                <CornerDownRightIcon />
              </Act>
            )}
            {!isTask && (
              <Act
                label={entry.pinned ? "Loslösen" : "Anheften"}
                className="hidden @md/entry:inline-flex"
                active={entry.pinned ? "text-primary" : undefined}
                onClick={() => updateEntry(entry.id, { pinned: !entry.pinned }, entry.pinned ? "Losgelöst" : "Angeheftet")}
              >
                <PinIcon />
              </Act>
            )}
            <Act label="Bearbeiten" className="hidden @md/entry:inline-flex" onClick={() => setEditing(true)}>
              <PencilIcon />
            </Act>
            <Menu {...ctx.menu}>
              <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Mehr" />}>
                <MoreHorizontalIcon />
              </MenuTrigger>
              <MenuPopup align="end" className="min-w-56" {...ctx.popup}>
                <MenuItem
                  onClick={async () => {
                    await copyEntry(getState().data, entry);
                    showToast("Eintrag kopiert");
                  }}
                >
                  <CopyIcon />
                  Kopieren
                  <span className="ms-auto ps-3 text-xs text-muted-foreground">für Teams</span>
                </MenuItem>
                <MenuSeparator />
                {isTask && !entry.done && (
                  <MenuSub>
                    <MenuSubTrigger>
                      <PriorityIcon priority={entry.priority} />
                      Priorität
                      <span className="ms-auto ps-3 text-xs text-muted-foreground">{priorityLabel(entry.priority)}</span>
                    </MenuSubTrigger>
                    <MenuSubPopup>
                      <PriorityOptions value={entry.priority} onPick={(p) => setPriority(entry.id, p)} Item={MenuItem} />
                    </MenuSubPopup>
                  </MenuSub>
                )}
                {!(isTask && entry.done) && (
                  <MenuSub>
                    <MenuSubTrigger>
                      <BellIcon />
                      Erinnerung
                      {entry.remindAt != null && entry.remindAt > Date.now() && <span className="ms-auto ps-3 text-xs text-muted-foreground">{formatReminder(entry.remindAt)}</span>}
                    </MenuSubTrigger>
                    <MenuSubPopup>
                      <ReminderMenuItems entry={entry} />
                    </MenuSubPopup>
                  </MenuSub>
                )}
                <MenuSeparator />
                {isTask && !entry.done && (
                  <MenuItem onClick={() => (setAddingSub(true), expand(true))}>
                    <CornerDownRightIcon />
                    Unteraufgabe
                  </MenuItem>
                )}
                {isTask && !entry.done && aiAvailable && (
                  <MenuItem disabled={!!busy} onClick={suggestSteps}>
                    <AiIcon />
                    Unteraufgaben vorschlagen
                  </MenuItem>
                )}
                {!isTask && aiAvailable && (entry.body.length > 60 || entry.bullets.length > 0) && (
                  <MenuItem disabled={!!busy} onClick={structure}>
                    <ListTreeIcon />
                    Strukturieren
                  </MenuItem>
                )}
                <MenuItem onClick={() => setEditing(true)}>
                  <PencilIcon />
                  Bearbeiten
                </MenuItem>
                <MenuItem onClick={() => setMoveOpen(true)}>
                  <ArrowRightLeftIcon />
                  Thema ändern …
                </MenuItem>
                <MenuItem onClick={() => setLinkOpen(true)}>
                  <Link2Icon />
                  Verknüpfen …
                </MenuItem>
                <MenuSeparator />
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
            {/* Popovers opened from the menu, anchored to the end of the row (zero-size anchor, inside the slot). */}
            <Popover open={moveOpen} onOpenChange={setMoveOpen}>
              <PopoverTrigger render={<span aria-hidden className="pointer-events-none size-0" />} />
              <PopoverPopup align="end" className="w-72 p-0">
                <TopicPickerList
                  current={entry.topicId}
                  onPick={(id) => {
                    moveEntry(entry.id, id);
                    setMoveOpen(false);
                  }}
                />
              </PopoverPopup>
            </Popover>
            <Popover open={linkOpen} onOpenChange={setLinkOpen}>
              <PopoverTrigger render={<span aria-hidden className="pointer-events-none size-0" />} />
              <PopoverPopup align="end" className="w-96 p-0">
                <EntryPickerList
                  exclude={[entry.id, ...(entry.links ?? [])]}
                  onPick={(id) => {
                    linkEntries(entry.id, id);
                    setLinkOpen(false);
                  }}
                />
              </PopoverPopup>
            </Popover>
          </>
        )}
      </div>
    </div>
  );
}

function Act({ label, onClick, children, disabled, active, className }: { label: string; onClick: () => void; children: React.ReactNode; disabled?: boolean; active?: string; className?: string }) {
  return (
    <Hint label={label}>
      <Button size="icon-xs" variant="ghost-muted" aria-label={label} disabled={disabled} onClick={onClick} className={cn(active, className)}>
        {children}
      </Button>
    </Hint>
  );
}

/** Priority icon in the meta; Dringend also shows its word when the row is wide. Click = change. */
function PriorityPicker({ entry }: { entry: Entry }) {
  return (
    <Menu>
      <Hint label={`Priorität: ${priorityLabel(entry.priority)}`}>
        <MenuTrigger className="inline-flex h-5 cursor-pointer items-center gap-1 rounded-sm outline-none" onClick={(e) => e.stopPropagation()}>
          <PriorityMark entry={entry} />
        </MenuTrigger>
      </Hint>
      <MenuPopup align="end">
        <MenuGroupLabel>Priorität</MenuGroupLabel>
        <PriorityOptions value={entry.priority} onPick={(p) => setPriority(entry.id, p)} Item={MenuItem} />
      </MenuPopup>
    </Menu>
  );
}

function PriorityMark({ entry }: { entry: Entry }) {
  return (
    <span className="inline-flex items-center gap-1">
      <PriorityIcon priority={entry.priority} />
      {entry.priority === 4 && <span className="hidden text-xs font-medium text-destructive @2xl/entry:inline">Dringend</span>}
    </span>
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
        <span onDoubleClick={() => setEdit(true)} className={cn("min-w-0 flex-1 text-foreground/85 select-text", sub.done && "text-muted-foreground line-through")}>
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
  const [priority, setPriorityDraft] = useState<Priority>(entry.priority ?? 0);
  const [assignee, setAssignee] = useState(entry.assignee ?? "");
  const [topicId, setTopicId] = useState(entry.topicId);
  const [remind, setRemind] = useState(entry.remindAt != null ? toLocalInput(entry.remindAt) : "");
  const [recurrence, setRecurrence] = useState(recurrenceToString(entry.recurrence));

  /** Changing the due date moves a reminder that still is the default one along. */
  function changeDue(next: string) {
    const time = defaultReminderTime();
    const oldDefault = due ? defaultRemindAt(due, time, 0) : null;
    const current = remind ? fromLocalInput(remind) : null;
    if (time && kind === "aufgabe" && (current == null || current === oldDefault)) {
      const nd = next ? defaultRemindAt(next, time) : null;
      setRemind(nd ? toLocalInput(nd) : "");
    }
    setDue(next);
  }
  const [pickOpen, setPickOpen] = useState(false);

  const titleOk = !!parseAssigneeTag(title).text.trim();
  function save() {
    const parsed = parseAssigneeTag(title);
    if (!parsed.text.trim()) return;
    commit(`„${parsed.text || entry.title}“ bearbeitet`, (dd) => {
      const e = dd.entries.find((x) => x.id === entry.id);
      if (!e) return;
      e.kind = kind;
      e.title = parsed.text.trim() || e.title;
      e.body = body.trim();
      e.bullets = kind === "gedanke" ? bullets.split("\n").map((b) => b.replace(/^[-•*]\s*/, "").trim()).filter(Boolean) : [];
      e.due = kind === "aufgabe" && due ? due : null;
      Object.assign(e, priorityFields(kind === "aufgabe" ? priority : 0));
      const a = kind === "aufgabe" ? (parsed.assignee ?? assignee) || null : null;
      e.assignee = a;
      if (a && !dd.assignees.includes(a)) dd.assignees.push(a);
      e.topicId = topicId;
      e.remindAt = remind ? fromLocalInput(remind) : null;
      e.recurrence = kind === "aufgabe" ? parseRecurrence(recurrence) : null;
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
      <Input autoFocus value={title} aria-invalid={!titleOk || undefined} onChange={(e) => setTitle(e.target.value)} placeholder="Titel (Pflicht)" className="font-medium" />
      <Textarea value={body} onChange={(e) => setBody(e.target.value)} placeholder={kind === "gedanke" ? "Kernsatz" : "Beschreibung"} />
      {kind === "gedanke" && (
        <Textarea value={bullets} onChange={(e) => setBullets(e.target.value)} placeholder="Stichpunkte, einer pro Zeile (z. B. „Offen: Rücksprache mit MS“)" />
      )}
      {kind === "aufgabe" && (
        <div className="flex flex-wrap items-center gap-2">
          <DatePicker className="w-40" ariaLabel="Fällig" placeholder="Kein Termin" value={due} onChange={changeDue} />
          <PrioritySelect value={priority} onChange={setPriorityDraft} />
        </div>
      )}
      {kind === "aufgabe" && (
        <div className="flex min-w-0 items-center gap-2">
          <span className="shrink-0 text-xs text-muted-foreground">Bearbeiter</span>
          <AssigneeChips value={assignee} onChange={setAssignee} />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <BellIcon className="size-3.5" /> Erinnerung
        </span>
        <DatePicker withTime className="w-52" ariaLabel="Erinnerung" placeholder="Keine Erinnerung" value={remind} onChange={setRemind} />
        {kind === "aufgabe" && (
          <SimpleSelect className="w-44" ariaLabel="Wiederholung" value={recurrence} onChange={setRecurrence} options={recurrenceOptions(recurrence)} />
        )}
      </div>
      <div className="text-xs text-muted-foreground">
        Erstellt {formatDate(entry.createdAt)}, geändert {formatDate(entry.updatedAt)}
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
        <Button size="sm" disabled={!titleOk} onClick={save}>
          Speichern
        </Button>
      </div>
    </div>
  );
}

/* ---------------- reminder / recurrence helpers for editors ---------------- */

function toLocalInput(ts: number): string {
  return `${isoOf(new Date(ts))}T${timeOf(ts)}`;
}

function fromLocalInput(v: string): number | null {
  const t = new Date(v).getTime();
  return Number.isFinite(t) ? t : null;
}

/** Select options for recurrence; keeps an unusual current value (e.g. "weekly:3") selectable. */
export function recurrenceOptions(current: string) {
  const base = ["", "daily", "weekdays", "weekly", "weekly:2", "monthly", "monthly:3"];
  const all = current && !base.includes(current) ? [...base, current] : base;
  return all.map((v) => ({ value: v, label: v ? recurrenceLabel(parseRecurrence(v)) : "Nicht wiederholen" }));
}
