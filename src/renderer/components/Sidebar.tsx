import { useEffect, useRef, useState } from "react";
import {
  ArchiveIcon,
  ChevronDownIcon,
  CircleUserRoundIcon,
  FolderIcon,
  FolderOpenIcon,
  InboxIcon,
  LayersIcon,
  PlusIcon,
  SearchIcon,
  SquarePenIcon,
  Trash2Icon,
  Undo2Icon,
  XIcon,
} from "lucide-react";
import type { Entry, Topic } from "../../shared/api";
import {
  addAssignee,
  addEntries,
  addSubtask,
  archiveEntries,
  archiveTopic,
  createTopic,
  moveEntry,
  moveTopic,
  removeAssignee,
  toggleDone,
  toggleSubtask,
  trashEntry,
  trashTopic,
} from "../lib/actions";
import { cn } from "../lib/cn";
import { archiveTree, derived } from "../lib/derive";
import { parseAssigneeTag, sortTasks } from "../lib/model";
import { DEFAULT_SIDEBAR, setUi, undoLast, useStore } from "../lib/store";
import { focusCapture, sameSel, select, setView, useView, type Selection } from "../lib/view";
import { Button } from "./db/button";
import { AppLogo } from "./Logo";
import { SidebarFooter } from "./SidebarFooter";
import { TaskCheck } from "./TaskCheck";
import { Hint } from "./Hint";

const MT = "application/x-mp-topic";
const ME = "application/x-mp-entry";

/** DevBench sidebar row: h-8, control radius, content inset, muted 80% text. */
const ROW =
  "group/row relative flex h-8 w-full min-w-0 cursor-pointer items-center gap-2.5 rounded-(--control-radius) px-(--sidebar-row-content-inset) text-left text-sm outline-none hover:bg-sidebar-row-hover focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring";
const ROW_SELECTED = "bg-sidebar-row-selected text-sidebar-foreground font-medium shadow-xs/5 ring-1 ring-sidebar-border/70";
const ROW_DROP = "bg-primary/8 ring-1 ring-inset ring-primary/60";
const ICON = "size-4 shrink-0 text-(--sidebar-icon-color)";
const COUNT = "ms-auto shrink-0 text-xs tabular-nums text-sidebar-muted-foreground";

function useDrop(onDrop: (kind: "topic" | "entry", id: string) => void, accept: ("topic" | "entry")[] = ["topic", "entry"]) {
  const [over, setOver] = useState(false);
  return {
    over,
    props: {
      onDragOver: (e: React.DragEvent) => {
        const types = e.dataTransfer.types;
        if ((accept.includes("topic") && types.includes(MT)) || (accept.includes("entry") && types.includes(ME))) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
          setOver(true);
        }
      },
      onDragLeave: () => setOver(false),
      onDrop: (e: React.DragEvent) => {
        setOver(false);
        const t = e.dataTransfer.getData(MT);
        const en = e.dataTransfer.getData(ME);
        if (t && accept.includes("topic")) {
          e.preventDefault();
          onDrop("topic", t);
        } else if (en && accept.includes("entry")) {
          e.preventDefault();
          onDrop("entry", en);
        }
      },
    },
  };
}

export function Sidebar() {
  const width = useStore((s) => s.ui.sidebarWidth);
  const undo = useStore((s) => s.undo);
  const search = useView((v) => v.search);
  const searchArchive = useView((v) => v.searchArchive);
  const searchRef = useRef<HTMLInputElement>(null);
  const [scrolled, setScrolled] = useState(false);
  const lastUndo = undo[undo.length - 1];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <aside
      className="relative flex h-full shrink-0 flex-col border-e border-sidebar-border bg-sidebar text-sidebar-foreground"
      style={{ width }}
    >
      {/* Title row: brand, like DevBench's sidebar chrome. */}
      <div className="drag flex h-(--workspace-topbar-height) shrink-0 items-center gap-2 px-4">
        <AppLogo size={18} />
        <span className="inline-flex min-w-0 items-center gap-1 text-sm font-medium tracking-tight">Mindpalace</span>
      </div>

      <div className="flex shrink-0 flex-col gap-0.5 px-2 pb-2">
        <div className={cn(ROW, "cursor-text text-sidebar-muted-foreground")} onClick={() => searchRef.current?.focus()}>
          <SearchIcon className="size-4 shrink-0 text-sidebar-muted-foreground/80" />
          <input
            ref={searchRef}
            value={search}
            onChange={(e) => setView({ search: e.target.value })}
            onKeyDown={(e) => e.key === "Escape" && setView({ search: "" })}
            placeholder="Suchen"
            className="min-w-0 flex-1 bg-transparent text-sm text-sidebar-foreground outline-none placeholder:text-sidebar-muted-foreground"
          />
          {search ? (
            <Button size="icon-micro" variant="ghost-muted" aria-label="Suche leeren" onClick={() => setView({ search: "" })}>
              <XIcon className="size-3" />
            </Button>
          ) : null}
        </div>
        {search && (
          <label className="flex items-center gap-2 px-(--sidebar-row-content-inset) py-1 text-xs text-sidebar-muted-foreground">
            <input type="checkbox" className="accent-primary" checked={searchArchive} onChange={(e) => setView({ searchArchive: e.target.checked })} />
            Archiv einbeziehen
          </label>
        )}
        <button className={cn(ROW, "font-medium text-sidebar-foreground/90")} onClick={() => focusCapture()}>
          <SquarePenIcon className={ICON} />
          <span className="flex-1 truncate">Neue Notiz</span>
        </button>
        <Hint label={lastUndo ? `Rückgängig: ${lastUndo.label}` : "Nichts rückgängig zu machen"} side="right">
          <button className={cn(ROW, "font-medium text-sidebar-muted-foreground/80 disabled:opacity-64")} onClick={undoLast} disabled={!lastUndo}>
            <Undo2Icon className={ICON} />
            <span className="flex-1 truncate">Rückgängig</span>
          </button>
        </Hint>
      </div>

      <div
        className={cn(
          "min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-2 pb-3 transition-shadow [scrollbar-width:thin]",
          scrolled && "shadow-[inset_0_8px_8px_-8px_rgb(0_0_0/0.12)]",
        )}
        onScroll={(e) => setScrolled((e.target as HTMLElement).scrollTop > 2)}
      >
        <SectionLabel title="Themen" action={<NewTopicButton />} />
        <TopicTree />
        <div className="mt-3 flex flex-col gap-0.5 border-t border-sidebar-border/70 pt-3">
          <UnsortedRow />
          <ArchiveSection />
          <TrashRow />
        </div>
        <AssigneeSection />
      </div>
      <SidebarFooter />
      <Resizer />
    </aside>
  );
}

function SectionLabel({ title, action }: { title: string; action?: React.ReactNode }) {
  return (
    <div className="group/section flex h-8 items-center gap-2 px-(--sidebar-row-content-inset) text-xs font-medium text-sidebar-muted-foreground">
      <span className="flex-1 truncate">{title}</span>
      {action}
    </div>
  );
}

let newTopicOpen: ((v: boolean) => void) | null = null;
function NewTopicButton() {
  return (
    <Hint label="Neues Hauptthema">
      <Button size="icon-xs" variant="ghost-muted" aria-label="Neues Hauptthema" onClick={() => newTopicOpen?.(true)}>
        <PlusIcon />
      </Button>
    </Hint>
  );
}

function InlineInput({
  placeholder,
  onSubmit,
  onCancel,
  depth = 0,
  children,
}: {
  placeholder: string;
  onSubmit: (v: string) => void;
  onCancel: () => void;
  depth?: number;
  children?: React.ReactNode;
}) {
  const [v, setV] = useState("");
  return (
    <div className="flex flex-col gap-1.5 py-1" style={{ paddingInlineStart: depth * 14 }}>
      {children}
      <input
        autoFocus
        value={v}
        placeholder={placeholder}
        onChange={(e) => setV(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && v.trim()) {
            onSubmit(v.trim());
            setV("");
          }
          if (e.key === "Escape") onCancel();
        }}
        onBlur={() => !v && onCancel()}
        className="h-8 w-full rounded-(--control-radius) border border-input bg-background px-2.5 text-sm text-foreground shadow-xs/5 outline-none focus:border-ring dark:bg-input/32"
      />
    </div>
  );
}

function TopicTree() {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const [adding, setAdding] = useState(false);
  newTopicOpen = setAdding;
  const drop = useDrop((kind, id) => (kind === "topic" ? moveTopic(id, null) : moveEntry(id, null)));
  const roots = (d.idx.children.get(null) ?? []).filter((t) => !t.archived);
  const total = d.active.filter((e) => e.kind === "aufgabe" && !e.done).length;
  return (
    <ul className="flex flex-col">
      <li>
        <button
          className={cn(ROW, "font-medium text-sidebar-foreground/90", sameSel(sel, { type: "all" }) && ROW_SELECTED, drop.over && ROW_DROP)}
          onClick={() => select({ type: "all" })}
          {...drop.props}
        >
          <LayersIcon className={ICON} />
          <span className="flex-1 truncate">Alle Einträge</span>
          {total > 0 && <span className={COUNT}>{total}</span>}
        </button>
      </li>
      {adding && (
        <li>
          <InlineInput
            placeholder="Name des Themas"
            onCancel={() => setAdding(false)}
            onSubmit={(v) => {
              const id = createTopic(v, null);
              setAdding(false);
              select({ type: "topic", id });
            }}
          />
        </li>
      )}
      {roots.map((t) => (
        <li key={t.id} className="mt-1 first:mt-0">
          <TopicNode topic={t} depth={0} />
        </li>
      ))}
      {!roots.length && !adding && (
        <li className="px-(--sidebar-row-content-inset) py-2 text-xs text-sidebar-muted-foreground">Noch keine Themen. Lege eins mit + an oder lass beim Ausformulieren eins vorschlagen.</li>
      )}
    </ul>
  );
}

function TopicNode({ topic, depth }: { topic: Topic; depth: number }) {
  const data = useStore((s) => s.data);
  const taskSort = useStore((s) => s.ui.taskSort);
  const open = useStore((s) => !!s.ui.treeOpen[topic.id]);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const [adding, setAdding] = useState<null | "aufgabe" | "thema">(null);
  const agg = d.agg.get(topic.id)!;
  const children = (d.idx.children.get(topic.id) ?? []).filter((c) => !c.archived);
  const tasks = sortTasks(d.active.filter((e) => e.topicId === topic.id && e.kind === "aufgabe" && !e.done), taskSort);
  const hasKids = children.length > 0 || tasks.length > 0;
  const selected = sameSel(sel, { type: "topic", id: topic.id });
  const drop = useDrop((kind, id) => (kind === "topic" ? moveTopic(id, topic.id) : moveEntry(id, topic.id)));
  const setOpen = (v: boolean) => setUi((ui) => ({ treeOpen: { ...ui.treeOpen, [topic.id]: v } }));
  const Icon = open && hasKids ? FolderOpenIcon : FolderIcon;

  return (
    <div className="relative">
      <div
        role="button"
        tabIndex={0}
        draggable
        onDragStart={(e) => {
          e.dataTransfer.setData(MT, topic.id);
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={() => select({ type: "topic", id: topic.id })}
        onKeyDown={(e) => e.key === "Enter" && select({ type: "topic", id: topic.id })}
        className={cn(
          ROW,
          depth === 0 ? "font-medium text-sidebar-foreground/90" : "text-sidebar-foreground/80",
          selected && ROW_SELECTED,
          drop.over && ROW_DROP,
        )}
        style={{ paddingInlineStart: `calc(var(--sidebar-row-content-inset) + ${depth * 14}px)` }}
        {...drop.props}
      >
        <Icon className={cn(ICON, depth === 0 && "text-sidebar-foreground/70")} />
        <span className="min-w-0 flex-1 truncate">{topic.name}</span>
        {agg.urgent > 0 && <span className="size-1.5 shrink-0 rounded-full bg-destructive" title={`${agg.urgent} dringend`} />}
        {agg.open > 0 && <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground group-hover/row:invisible">{agg.open}</span>}
        <span className="absolute inset-y-0 right-6 flex items-center opacity-0 group-hover/row:opacity-100">
          <Button
            size="icon-xs"
            variant="ghost-muted"
            aria-label="Aufgabe oder Unterthema anlegen"
            onClick={(e) => {
              e.stopPropagation();
              setAdding(adding ? null : "aufgabe");
            }}
          >
            <PlusIcon />
          </Button>
        </span>
        <button
          aria-label={open ? "Zuklappen" : "Aufklappen"}
          className={cn("grid size-4 shrink-0 place-items-center rounded-sm text-sidebar-muted-foreground hover:text-sidebar-foreground", !hasKids && "invisible")}
          onClick={(e) => {
            e.stopPropagation();
            setOpen(!open);
          }}
        >
          <ChevronDownIcon className={cn("size-3 transition-transform", !open && "-rotate-90")} />
        </button>
      </div>
      {adding && (
        <InlineInput
          depth={depth + 1}
          placeholder={adding === "thema" ? "Name des Unterthemas" : "Aufgabe … (@MF für Bearbeiter)"}
          onCancel={() => setAdding(null)}
          onSubmit={(v) => {
            if (adding === "thema") createTopic(v, topic.id);
            else {
              const { text, assignee } = parseAssigneeTag(v);
              addEntries([{ kind: "aufgabe", title: text, topicId: topic.id, assignee }]);
            }
            setOpen(true);
          }}
        >
          <div className="flex gap-1">
            {(["aufgabe", "thema"] as const).map((k) => (
              <Button key={k} size="xs" variant={adding === k ? "outline" : "ghost-muted"} onMouseDown={(e) => e.preventDefault()} onClick={() => setAdding(k)}>
                {k === "aufgabe" ? "Aufgabe" : "Unterthema"}
              </Button>
            ))}
          </div>
        </InlineInput>
      )}
      {open && hasKids && (
        <div className="relative">
          <span aria-hidden className="absolute inset-y-1 w-px bg-sidebar-border" style={{ left: `calc(var(--sidebar-row-content-inset) + ${depth * 14 + 7.5}px)` }} />
          {children.map((c) => (
            <TopicNode key={c.id} topic={c} depth={depth + 1} />
          ))}
          {tasks.map((e) => (
            <TaskNode key={e.id} entry={e} depth={depth + 1} />
          ))}
        </div>
      )}
    </div>
  );
}

function TaskNode({ entry, depth }: { entry: Entry; depth: number }) {
  const open = useStore((s) => !!s.ui.treeOpen[`e:${entry.id}`]);
  const [adding, setAdding] = useState(false);
  const setOpen = (v: boolean) => setUi((ui) => ({ treeOpen: { ...ui.treeOpen, [`e:${entry.id}`]: v } }));
  const pad = (n: number) => ({ paddingInlineStart: `calc(var(--sidebar-row-content-inset) + ${n * 14}px)` });
  return (
    <div>
      <div
        role="button"
        tabIndex={0}
        draggable
        onDragStart={(e) => {
          e.dataTransfer.setData(ME, entry.id);
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={() => {
          if (entry.topicId) select({ type: "topic", id: entry.topicId });
          setView((v) => ({ focusEntry: entry.id, expanded: { ...v.expanded, [entry.id]: true } }));
        }}
        className={cn(ROW, "h-7 text-[13px] text-sidebar-muted-foreground")}
        style={pad(depth)}
      >
        <TaskCheck size="sm" checked={false} urgent={entry.urgent} onChange={() => toggleDone(entry.id)} />
        <span className="min-w-0 flex-1 truncate">{entry.title}</span>
        {entry.urgent && <span className="size-1.5 shrink-0 rounded-full bg-destructive" />}
        {entry.subtasks.length > 0 && (
          <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground/80 group-hover/row:invisible">
            {entry.subtasks.filter((s) => s.done).length}/{entry.subtasks.length}
          </span>
        )}
        <span className="absolute inset-y-0 right-6 flex items-center opacity-0 group-hover/row:opacity-100">
          <Button
            size="icon-micro"
            variant="ghost-muted"
            aria-label="Unteraufgabe"
            onClick={(e) => {
              e.stopPropagation();
              setAdding(true);
              setOpen(true);
            }}
          >
            <PlusIcon />
          </Button>
        </span>
        <button
          className={cn("grid size-4 shrink-0 place-items-center rounded-sm text-sidebar-muted-foreground hover:text-sidebar-foreground", !entry.subtasks.length && "invisible")}
          onClick={(e) => {
            e.stopPropagation();
            setOpen(!open);
          }}
        >
          <ChevronDownIcon className={cn("size-3 transition-transform", !open && "-rotate-90")} />
        </button>
      </div>
      {open &&
        entry.subtasks.map((s) => (
          <div key={s.id} className={cn(ROW, "h-6 cursor-default text-xs text-sidebar-muted-foreground/80")} style={pad(depth + 1)}>
            <TaskCheck size="xs" checked={s.done} onChange={() => toggleSubtask(entry.id, s.id)} />
            <span className={cn("min-w-0 flex-1 truncate", s.done && "line-through")}>{s.text}</span>
          </div>
        ))}
      {adding && <InlineInput depth={depth + 1} placeholder="Unteraufgabe" onCancel={() => setAdding(false)} onSubmit={(v) => addSubtask(entry.id, v)} />}
    </div>
  );
}

function UnsortedRow() {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const n = d.active.filter((e) => !e.topicId && e.kind === "aufgabe" && !e.done).length;
  const drop = useDrop((kind, id) => kind === "entry" && moveEntry(id, null), ["entry"]);
  return (
    <button
      className={cn(ROW, "font-medium text-sidebar-muted-foreground/80", sameSel(sel, { type: "unsorted" }) && ROW_SELECTED, drop.over && ROW_DROP)}
      onClick={() => select({ type: "unsorted" })}
      {...drop.props}
    >
      <InboxIcon className={ICON} />
      <span className="flex-1 truncate">Unsortiert</span>
      {n > 0 && <span className={COUNT}>{n}</span>}
    </button>
  );
}

function TrashRow() {
  const n = useStore((s) => s.data.trash.length);
  const sel = useView((v) => v.sel);
  const drop = useDrop((kind, id) => (kind === "topic" ? trashTopic(id) : trashEntry(id)));
  return (
    <button
      className={cn(
        ROW,
        "font-medium text-sidebar-muted-foreground/80",
        sameSel(sel, { type: "trash" }) && ROW_SELECTED,
        drop.over && "bg-destructive/8 ring-1 ring-inset ring-destructive/60",
      )}
      onClick={() => select({ type: "trash" })}
      {...drop.props}
    >
      <Trash2Icon className={ICON} />
      <span className="flex-1 truncate">Papierkorb</span>
      {n > 0 && <span className={COUNT}>{n}</span>}
    </button>
  );
}

function ArchiveSection() {
  const data = useStore((s) => s.data);
  const open = useStore((s) => s.ui.archiveOpen);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const show = archiveTree(data, d);
  const n = data.entries.filter((e) => e.archived || d.archivedTopic(e.topicId)).length;
  const drop = useDrop((kind, id) => (kind === "topic" ? archiveTopic(id) : archiveEntries([id])));
  const roots = (d.idx.children.get(null) ?? []).filter((t) => show.has(t.id));
  return (
    <>
      <div
        role="button"
        tabIndex={0}
        className={cn(ROW, "font-medium text-sidebar-muted-foreground/80", sameSel(sel, { type: "archive", topicId: null }) && ROW_SELECTED, drop.over && ROW_DROP)}
        onClick={() => select({ type: "archive", topicId: null })}
        {...drop.props}
      >
        <ArchiveIcon className={ICON} />
        <span className="flex-1 truncate">Archiv</span>
        {n > 0 && <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground">{n}</span>}
        {roots.length > 0 && (
          <button
            className="grid size-4 shrink-0 place-items-center rounded-sm text-sidebar-muted-foreground hover:text-sidebar-foreground"
            onClick={(e) => {
              e.stopPropagation();
              setUi({ archiveOpen: !open });
            }}
          >
            <ChevronDownIcon className={cn("size-3 transition-transform", !open && "-rotate-90")} />
          </button>
        )}
      </div>
      {open && roots.map((t) => <ArchiveNode key={t.id} topic={t} depth={1} show={show} sel={sel} />)}
    </>
  );
}

function ArchiveNode({ topic, depth, show, sel }: { topic: Topic; depth: number; show: Set<string>; sel: Selection }) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const open = useStore((s) => !!s.ui.treeOpen[`a:${topic.id}`]);
  const kids = (d.idx.children.get(topic.id) ?? []).filter((c) => show.has(c.id));
  const archived = d.archivedTopic(topic.id);
  return (
    <div>
      <div
        role="button"
        tabIndex={0}
        className={cn(ROW, "text-sidebar-muted-foreground", sameSel(sel, { type: "archive", topicId: topic.id }) && ROW_SELECTED)}
        style={{ paddingInlineStart: `calc(var(--sidebar-row-content-inset) + ${depth * 14}px)` }}
        onClick={() => select({ type: "archive", topicId: topic.id })}
      >
        <FolderIcon className={cn(ICON, "[stroke-dasharray:3_2]", !archived && "opacity-50")} />
        <span className="min-w-0 flex-1 truncate">{topic.name}</span>
        <button
          className={cn("grid size-4 shrink-0 place-items-center rounded-sm hover:text-sidebar-foreground", !kids.length && "invisible")}
          onClick={(e) => {
            e.stopPropagation();
            setUi((ui) => ({ treeOpen: { ...ui.treeOpen, [`a:${topic.id}`]: !open } }));
          }}
        >
          <ChevronDownIcon className={cn("size-3 transition-transform", !open && "-rotate-90")} />
        </button>
      </div>
      {open && kids.map((c) => <ArchiveNode key={c.id} topic={c} depth={depth + 1} show={show} sel={sel} />)}
    </div>
  );
}

function AssigneeSection() {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const [adding, setAdding] = useState(false);
  return (
    <div className="mt-3 border-t border-sidebar-border/70 pt-1">
      <SectionLabel
        title="Bearbeiter"
        action={
          <Hint label="Kürzel anlegen">
            <Button size="icon-xs" variant="ghost-muted" aria-label="Kürzel anlegen" onClick={() => setAdding(true)}>
              <PlusIcon />
            </Button>
          </Hint>
        }
      />
      {data.assignees.map((a) => {
        const n = d.active.filter((e) => e.kind === "aufgabe" && !e.done && e.assignee === a).length;
        return (
          <div
            key={a}
            role="button"
            tabIndex={0}
            className={cn(ROW, "font-medium text-sidebar-muted-foreground/80", sameSel(sel, { type: "assignee", code: a }) && ROW_SELECTED)}
            onClick={() => select({ type: "assignee", code: a })}
          >
            <CircleUserRoundIcon className={ICON} />
            <span className="flex-1 truncate">{a}</span>
            {n > 0 && <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground group-hover/row:invisible">{n}</span>}
            <span className="absolute inset-y-0 right-1.5 flex items-center opacity-0 group-hover/row:opacity-100">
              <Hint label={`${a} aus der Liste entfernen (Aufgaben behalten das Kürzel)`}>
                <Button
                  size="icon-micro"
                  variant="ghost-muted"
                  aria-label={`${a} entfernen`}
                  onClick={(e) => {
                    e.stopPropagation();
                    removeAssignee(a);
                  }}
                >
                  <XIcon />
                </Button>
              </Hint>
            </span>
          </div>
        );
      })}
      {adding && (
        <InlineInput
          placeholder="Kürzel, z. B. MF"
          onCancel={() => setAdding(false)}
          onSubmit={(v) => {
            addAssignee(v);
            setAdding(false);
          }}
        />
      )}
    </div>
  );
}

function Resizer() {
  const [drag, setDrag] = useState(false);
  useEffect(() => {
    if (!drag) return;
    const move = (e: MouseEvent) => setUi({ sidebarWidth: Math.max(220, Math.min(Math.round(window.innerWidth * 0.6), e.clientX)) });
    const up = () => setDrag(false);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    return () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
    };
  }, [drag]);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      tabIndex={0}
      title="Ziehen, um die Breite zu ändern · Doppelklick: Standard"
      onMouseDown={(e) => {
        e.preventDefault();
        setDrag(true);
      }}
      onDoubleClick={() => setUi({ sidebarWidth: DEFAULT_SIDEBAR })}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") setUi((ui) => ({ sidebarWidth: Math.max(220, ui.sidebarWidth - 16) }));
        if (e.key === "ArrowRight") setUi((ui) => ({ sidebarWidth: Math.min(window.innerWidth * 0.6, ui.sidebarWidth + 16) }));
      }}
      className={cn(
        "absolute inset-y-0 -end-1 z-20 w-2 cursor-col-resize after:absolute after:inset-y-0 after:start-1/2 after:w-px after:transition-colors hover:after:bg-primary/60 focus-visible:after:bg-primary",
        drag && "after:bg-primary",
      )}
    />
  );
}
