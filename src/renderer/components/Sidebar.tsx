import { useEffect, useRef, useState } from "react";
import {
  ArchiveIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronsUpDownIcon,
  CircleUserRoundIcon,
  FolderIcon,
  FolderOpenIcon,
  InboxIcon,
  LayersIcon,
  MessagesSquareIcon,
  PlusIcon,
  SearchIcon,
  Settings2Icon,
  SquarePenIcon,
  Trash2Icon,
  ChevronLeftIcon,
  CornerDownRightIcon,
  ExternalLinkIcon,
  FlameIcon,
  PencilIcon,
  Redo2Icon,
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
  notifySimilar,
  removeAssignee,
  setPriority,
  toggleDone,
  toggleSubtask,
  trashEntry,
  trashTopic,
} from "../lib/actions";
import { cn } from "../lib/cn";
import { beginEntryDrag, setDragGhost } from "../lib/dnd";
import { archiveTree, derived } from "../lib/derive";
import { assigneeName, assigneeNames, parseAssigneeTag, sortTasks } from "../lib/model";
import { DEFAULT_SIDEBAR, DEFAULT_UI_SIZE, redoLast, setUi, undoLast, useStore } from "../lib/store";
import { openNewNote, sameSel, select, setView, useView, type Selection } from "../lib/view";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { AssigneePill } from "./EntryRow";
import { AssigneeEditor } from "./Assignee";
import { PriorityIcon, PriorityOptions, priorityLabel } from "./PriorityIcon";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuSub, MenuSubPopup, MenuSubTrigger, useContextMenu } from "./db/menu";
import { TopicMenu } from "./TopicMenu";
import { AppLogo } from "./Logo";
import { openTopicSettings } from "./TopicSettingsDialog";
import { hueStyle, TOPIC_ICON_TINT, TopicIcon, useTopicHue } from "./TopicIcon";
import { SidebarFooter } from "./SidebarFooter";
import { TaskCheck } from "./TaskCheck";
import { Hint } from "./Hint";

const MT = "application/x-mp-topic";
const ME = "application/x-mp-entry";

/** DevBench sidebar row: h-8, control radius, content inset, muted 80% text. */
const ROW =
  "group/row relative flex h-8 w-full min-w-0 cursor-pointer items-center gap-2.5 rounded-(--control-radius) px-(--sidebar-row-content-inset) text-left text-sm outline-none hover:bg-sidebar-row-hover focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring";
/** z-1 + inset ring: neighbouring rows' hover background must not paint over (and visually cut) the selection. */
const ROW_SELECTED = "row-selected z-1 bg-sidebar-row-selected text-sidebar-foreground font-medium shadow-xs/5 ring-1 ring-inset ring-sidebar-border/70";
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
  // An untouched sidebar grows with the interface size; a width the user dragged stays as set.
  const width = useStore((s) =>
    s.ui.sidebarWidth === DEFAULT_SIDEBAR ? Math.round((DEFAULT_SIDEBAR * (s.ui.uiSize ?? DEFAULT_UI_SIZE)) / 16) : s.ui.sidebarWidth,
  );
  const undo = useStore((s) => s.undo);
  const search = useView((v) => v.search);
  const searchArchive = useView((v) => v.searchArchive);
  const chatOpen = useView((v) => v.chatOpen);
  const searchRef = useRef<HTMLInputElement>(null);
  const [scrolled, setScrolled] = useState(false);
  const lastUndo = undo[undo.length - 1];
  const lastRedo = useStore((s) => s.redo[s.redo.length - 1]);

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
      className="relative flex h-full max-w-[85vw] shrink-0 flex-col border-e border-sidebar-border bg-sidebar text-sidebar-foreground"
      style={{ width }}
    >
      {/* Title row: brand, like DevBench's sidebar chrome. */}
      <div className="drag-region flex h-(--workspace-topbar-height) shrink-0 items-center gap-2.5 px-4">
        {/* Logo + wordmark lead home: all entries, search cleared, chat closed. */}
        <button
          type="button"
          onClick={() => select({ type: "all" })}
          title="Zur Startseite"
          className="-mx-1 flex min-w-0 cursor-pointer items-end gap-2 rounded-md px-1 py-0.5 outline-none transition-opacity hover:opacity-80 focus-visible:ring-2 focus-visible:ring-ring"
        >
          <AppLogo size={19} />
          {/* Ascender ("d", 0.73em in Outfit) to baseline spans the logo's drawn height (19px * 21/22);
              the box is trimmed to cap height and baseline so it lines up with the logo's bottom edge,
              which sits 0.43px above the SVG's. Descenders hang below, as in a printed wordmark. */}
          <span className="mb-[0.43px] min-w-0 font-brand text-[24.85px] leading-none font-semibold tracking-[-0.03em] [text-box:trim-both_cap_alphabetic]">
            mindpalace
          </span>
        </button>
      </div>

      <div className="flex shrink-0 flex-col gap-0.5 px-2 pb-2">
        {/* DevBench SidebarThreadHeader: the field lights up while focused or while a search is active. */}
        <div
          className={cn(
            "flex h-8 min-w-0 cursor-text items-center gap-2 rounded-(--control-radius) px-(--sidebar-row-content-inset) text-sm font-medium text-sidebar-foreground/90 hover:bg-sidebar-row-hover hover:text-sidebar-foreground focus-within:bg-sidebar-row-hover focus-within:text-sidebar-foreground focus-within:ring-1 focus-within:ring-inset focus-within:ring-ring/70",
            search && "bg-sidebar-row-selected text-sidebar-foreground shadow-xs/5 ring-1 ring-inset ring-sidebar-border/70",
          )}
          onClick={() => searchRef.current?.focus()}
        >
          <SearchIcon className="size-4 shrink-0 text-(--sidebar-icon-color)" />
          <input
            ref={searchRef}
            value={search}
            onChange={(e) => setView({ search: e.target.value, chatOpen: false })}
            onKeyDown={(e) => e.key === "Escape" && setView({ search: "" })}
            placeholder="Suchen"
            aria-label="Einträge durchsuchen (Ctrl+F)"
            className="min-w-0 flex-1 bg-transparent text-sm font-normal text-sidebar-foreground outline-none placeholder:font-medium placeholder:text-sidebar-foreground/90"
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
        <button
          className={cn(ROW, "font-medium text-sidebar-foreground/90")}
          onClick={openNewNote}
        >
          <SquarePenIcon className={ICON} />
          <span className="flex-1 truncate">Neue Notiz</span>
        </button>
                <div className="flex gap-0.5">
          <Hint label={lastUndo ? `Rückgängig: ${lastUndo.label} (Ctrl+Z)` : "Nichts rückgängig zu machen"} side="right">
            <button className={cn(ROW, "flex-1 font-medium text-sidebar-foreground/90 disabled:opacity-64")} onClick={undoLast} disabled={!lastUndo}>
              <Undo2Icon className={ICON} />
              <span className="flex-1 truncate">Rückgängig</span>
            </button>
          </Hint>
          <Hint label={lastRedo ? `Wiederholen: ${lastRedo.label} (Ctrl+Y)` : "Nichts zu wiederholen"} side="right">
            <button
              aria-label="Wiederholen"
              className={cn(ROW, "w-8 shrink-0 justify-center px-0 text-sidebar-foreground/90 disabled:opacity-64")}
              onClick={redoLast}
              disabled={!lastRedo}
            >
              <Redo2Icon className={ICON} />
            </button>
          </Hint>
        </div>
      </div>

      <div
        className={cn(
          "min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-2 pb-3 transition-shadow [scrollbar-width:thin]",
          scrolled && "shadow-[inset_0_8px_8px_-8px_rgb(0_0_0/0.12)]",
          search && "sidebar-searching",
        )}
        onScroll={(e) => setScrolled((e.target as HTMLElement).scrollTop > 2)}
      >
        <SectionLabel title="Themen" action={<NewTopicButton />} />
        <TopicTree />
        <div className="mt-3 flex flex-col gap-0.5 border-t border-sidebar-border/70 pt-3">
          <AssigneeDropdown />
          <UnsortedRow />
          <ArchiveSection />
          <TrashRow />
        </div>
      </div>
      <SidebarFooter />
      <Resizer />
    </aside>
  );
}

function SectionLabel({ title, action }: { title: string; action?: React.ReactNode }) {
  return (
    <div className="group/section flex h-8 items-center gap-2 ps-(--sidebar-row-content-inset) pe-1 text-xs font-medium text-sidebar-muted-foreground">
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
  /** Return an error text to keep the input open. */
  onSubmit: (v: string) => void | string;
  onCancel: () => void;
  depth?: number;
  children?: React.ReactNode;
}) {
  const [v, setV] = useState("");
  const [error, setError] = useState<string | null>(null);
  return (
    <div className="flex flex-col gap-1.5 py-1" style={{ paddingInlineStart: depth * 14 }}>
      {children}
      <Input
        autoFocus
        nativeInput
        size="sm"
        value={v}
        placeholder={placeholder}
        aria-invalid={error ? true : undefined}
        onChange={(e) => (setV(e.target.value), setError(null))}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            if (!v.trim()) return setError("Bitte einen Titel eingeben.");
            const err = onSubmit(v.trim());
            if (typeof err === "string") return setError(err);
            setV("");
          }
          if (e.key === "Escape") onCancel();
        }}
        onBlur={() => !v.trim() && onCancel()}
      />
      {error && <p className="px-1 text-xs text-destructive-foreground">{error}</p>}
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
  const ctx = useContextMenu({ rightClick: true });
  const hue = useTopicHue(topic.id);

  return (
    <div className="relative">
      <div
        role="button"
        tabIndex={0}
        draggable
        onDragStart={(e) => {
          setDragGhost(e);
          e.dataTransfer.setData(MT, topic.id);
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={() => select({ type: "topic", id: topic.id })}
        onKeyDown={(e) => e.key === "Enter" && select({ type: "topic", id: topic.id })}
        onContextMenu={ctx.onContextMenu}
        className={cn(
          ROW,
          depth === 0 ? "font-medium text-sidebar-foreground/90" : "text-sidebar-foreground/80",
          selected && ROW_SELECTED,
          drop.over && ROW_DROP,
        )}
        style={{ paddingInlineStart: `calc(var(--sidebar-row-content-inset) + ${depth * 14}px)` }}
        {...drop.props}
      >
        <TopicIcon topic={topic} open={open && hasKids} className={cn("size-4 shrink-0", TOPIC_ICON_TINT, depth > 0 && "opacity-75")} style={hueStyle(hue)} />
        <span className="min-w-0 flex-1 truncate">{topic.name}</span>
        {agg.urgent > 0 && <PriorityIcon priority={4} className="size-3" />}
        {agg.open > 0 && <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground group-hover/row:hidden">{agg.open}</span>}
        {/* Row actions slide in on hover and push the marks aside instead of covering them. */}
        <span className="-ms-1.5 flex max-w-0 shrink-0 items-center overflow-hidden opacity-0 transition-[max-width,opacity,margin] duration-200 ease-out group-hover/row:ms-0 group-hover/row:max-w-12 group-hover/row:opacity-100 group-focus-within/row:ms-0 group-focus-within/row:max-w-12 group-focus-within/row:opacity-100">
          <Button
            size="icon-xs"
            variant="ghost-muted"
            aria-label="Einstellungen des Themas"
            onClick={(e) => {
              e.stopPropagation();
              openTopicSettings(topic.id);
            }}
          >
            <Settings2Icon />
          </Button>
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
          className={cn("grid size-4 shrink-0 place-items-center rounded-sm text-sidebar-muted-foreground hover:text-sidebar-foreground", !hasKids && "hidden")}
          onClick={(e) => {
            e.stopPropagation();
            setOpen(!open);
          }}
        >
          <ChevronDownIcon className={cn("size-3 transition-transform", !open && "-rotate-90")} />
        </button>
      </div>
      {/* Right-click menu; outside the row so its clicks don't select the topic. The anchor for "Liegt in …" sits at the row's end. */}
      <span className="absolute top-4 right-2">
        <TopicMenu topicId={topic.id} ctx={ctx} trigger={false} />
      </span>
      {adding && (
        <InlineInput
          depth={depth + 1}
          placeholder={adding === "thema" ? "Name des Unterthemas" : "Aufgabe … (@MF für Bearbeiter)"}
          onCancel={() => setAdding(null)}
          onSubmit={(v) => {
            if (adding === "thema") createTopic(v, topic.id);
            else {
              const { text, assignee } = parseAssigneeTag(v);
              if (!text.trim()) return "Die Aufgabe braucht einen Titel, nicht nur ein Kürzel.";
              notifySimilar(addEntries([{ kind: "aufgabe", title: text, topicId: topic.id, assignee }]));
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
        <div className="group/tree relative">
          {/* Indent guide under the parent's icon: hidden at rest (indent and the lighter icons carry the
              hierarchy), it fades in only while the pointer is over the subtree. */}
          <span
            aria-hidden
            className="pointer-events-none absolute inset-y-1.5 w-px rounded-full bg-sidebar-foreground/12 opacity-0 transition-opacity duration-200 group-hover/tree:opacity-100"
            style={{ left: `calc(var(--sidebar-row-content-inset) + ${depth * 14 + 7.5}px)` }}
          />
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
  const ctx = useContextMenu();
  const openEntry = () => {
    if (entry.topicId) select({ type: "topic", id: entry.topicId });
    setView((v) => ({ focusEntry: entry.id, expanded: { ...v.expanded, [entry.id]: true } }));
  };
  return (
    <div>
      <div
        role="button"
        tabIndex={0}
        draggable
        onDragStart={(e) => {
          setDragGhost(e);
          beginEntryDrag(entry.id);
          e.dataTransfer.setData(ME, entry.id);
          e.dataTransfer.effectAllowed = "move";
        }}
        onClick={openEntry}
        onContextMenu={ctx.onContextMenu}
        className={cn(ROW, "h-7 text-[13px] text-sidebar-muted-foreground")}
        style={pad(depth)}
      >
        <TaskCheck size="sm" checked={false} urgent={entry.priority === 4} onChange={() => toggleDone(entry.id)} />
        {entry.priority > 0 && <PriorityIcon priority={entry.priority} className="size-3" />}
        <span className="min-w-0 flex-1 truncate">{entry.title}</span>
        {entry.subtasks.length > 0 && (
          <span className="shrink-0 text-xs tabular-nums text-sidebar-muted-foreground/80 group-hover/row:hidden">
            {entry.subtasks.filter((s) => s.done).length}/{entry.subtasks.length}
          </span>
        )}
        <span className="-ms-1.5 flex max-w-0 shrink-0 items-center overflow-hidden opacity-0 transition-[max-width,opacity,margin] duration-200 ease-out group-hover/row:ms-0 group-hover/row:max-w-6 group-hover/row:opacity-100">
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
      <Menu {...ctx.menu}>
        <MenuPopup className="min-w-52" {...ctx.popup}>
          <MenuItem onClick={openEntry}>
            <ExternalLinkIcon />
            Öffnen
          </MenuItem>
          <MenuItem onClick={() => toggleDone(entry.id)}>
            <CheckIcon />
            Erledigt
          </MenuItem>
          <MenuItem onClick={() => (setAdding(true), setOpen(true))}>
            <CornerDownRightIcon />
            Unteraufgabe
          </MenuItem>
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
          <MenuSeparator />
          <MenuItem variant="destructive" onClick={() => trashEntry(entry.id)}>
            <Trash2Icon />
            In den Papierkorb
          </MenuItem>
        </MenuPopup>
      </Menu>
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
      className={cn(ROW, "font-medium text-sidebar-foreground/90", sameSel(sel, { type: "unsorted" }) && ROW_SELECTED, drop.over && ROW_DROP)}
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
        "font-medium text-sidebar-foreground/90",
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
        className={cn(ROW, "font-medium text-sidebar-foreground/90", sameSel(sel, { type: "archive", topicId: null }) && ROW_SELECTED, drop.over && ROW_DROP)}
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
        <TopicIcon topic={topic} className={cn(ICON, "[stroke-dasharray:3_2]", !archived && "opacity-50")} />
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

/** Bearbeiter: a sidebar row that opens a roomy dropdown to filter by, add and remove assignees. */
function AssigneeDropdown() {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const sel = useView((v) => v.sel);
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [editing, setEditing] = useState<string | null>(null);
  const current = sel.type === "assignee" ? sel.code : null;
  const openCount = (code: string) => d.active.filter((e) => e.kind === "aufgabe" && !e.done && e.assignee === code).length;
  const query = q.trim().toUpperCase();
  // Found by code or by name ("max" finds MH = Max Huber).
  const list = data.assignees.filter((a) => !query || a.includes(query) || assigneeNames(data, a).some((n) => n.toUpperCase().includes(query)));
  const canAdd = !!query && /^[A-Z0-9ÄÖÜ]{1,8}$/.test(query) && !data.assignees.includes(query) && !data.assignees.some((a) => assigneeNames(data, a).some((n) => n.toUpperCase() === query));
  const pick = (code: string) => {
    select({ type: "assignee", code });
    setOpen(false);
    setQ("");
  };
  const add = () => {
    if (!canAdd) return;
    addAssignee(query);
    setQ("");
  };

  return (
    <Popover open={open} onOpenChange={(o) => (setOpen(o), !o && (setQ(""), setEditing(null)))}>
      <PopoverTrigger
        render={
          <button
            className={cn(ROW, "font-medium text-sidebar-foreground/90", (current || open || sel.type === "people") && ROW_SELECTED)}
          />
        }
      >
        <CircleUserRoundIcon className={ICON} />
        <span className="flex-1 truncate text-left">{current ? `Bearbeiter: ${current}` : "Bearbeiter"}</span>
        {current && <span className={COUNT}>{openCount(current)}</span>}
        <ChevronsUpDownIcon className="size-3.5 shrink-0 text-sidebar-muted-foreground" />
      </PopoverTrigger>
      <PopoverPopup side="right" align="start" sideOffset={8} padding="none" className="w-80">
        {editing ? (
          <div className="flex flex-col">
            <button
              onClick={() => setEditing(null)}
              className="flex h-9 cursor-pointer items-center gap-1.5 border-b border-border/60 px-3 text-left text-xs text-muted-foreground hover:text-foreground"
            >
              <ChevronLeftIcon className="size-3.5" /> Alle Bearbeiter
            </button>
            <AssigneeEditor code={editing} onDone={() => setEditing(null)} />
          </div>
        ) : (
        <div className="flex flex-col">
          <div className="flex items-center justify-between px-3 pt-3 pb-2">
            <span className="text-sm font-semibold text-foreground">Bearbeiter</span>
            <span className="text-xs text-muted-foreground">{data.assignees.length} Kürzel</span>
          </div>
          <div className="px-3 pb-2">
            <Input
              autoFocus
              nativeInput
              size="sm"
              value={q}
              placeholder="Name oder Kürzel suchen, neues Kürzel anlegen"
              onChange={(e) => setQ(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  if (list.length === 1 && list[0] === query) pick(list[0]);
                  else add();
                }
              }}
            />
          </div>
          <div className="max-h-80 overflow-y-auto border-t border-border/60 p-1">
            {list.map((a) => {
              const n = openCount(a);
              return (
                <div
                  key={a}
                  role="button"
                  tabIndex={0}
                  onClick={() => pick(a)}
                  onKeyDown={(e) => e.key === "Enter" && pick(a)}
                  onContextMenu={(e) => (e.preventDefault(), e.stopPropagation(), setEditing(a))}
                  className="group/assignee flex min-h-9 py-1 cursor-pointer items-center gap-2.5 rounded-md px-2 text-sm text-foreground outline-none hover:bg-accent focus-visible:bg-accent"
                >
                  <AssigneePill code={a} className="min-w-9 justify-center" />
                  <span className="flex min-w-0 flex-1 flex-col leading-tight">
                    {assigneeName(data, a) && <span className="truncate text-foreground">{assigneeName(data, a)}</span>}
                    <span className={cn("truncate text-muted-foreground", assigneeName(data, a) && "text-xs")}>
                      {n ? `${n} offene ${n === 1 ? "Aufgabe" : "Aufgaben"}` : "keine offenen Aufgaben"}
                    </span>
                  </span>
                  {current === a && <CheckIcon className="size-4 shrink-0 text-foreground" />}
                  <Hint label={`${a} bearbeiten: Name, Farbe, löschen`}>
                    <Button
                      size="icon-xs"
                      variant="ghost-muted"
                      aria-label={`${a} bearbeiten`}
                      className="opacity-0 group-hover/assignee:opacity-100 focus-visible:opacity-100"
                      onClick={(e) => {
                        e.stopPropagation();
                        setEditing(a);
                      }}
                    >
                      <PencilIcon />
                    </Button>
                  </Hint>
                </div>
              );
            })}
            {!list.length && !canAdd && <p className="px-2 py-4 text-center text-xs text-muted-foreground">Kein Bearbeiter gefunden</p>}
            {canAdd && (
              <button
                onClick={add}
                className="flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-md px-2 text-left text-sm text-foreground outline-none hover:bg-accent focus-visible:bg-accent"
              >
                <PlusIcon className="size-4 shrink-0 text-muted-foreground" />
                <span className="flex-1 truncate">
                  Bearbeiter <span className="font-semibold">{query}</span> anlegen
                </span>
              </button>
            )}
          </div>
          <div className="border-t border-border/60 p-1">
            <button
              onClick={() => (select({ type: "people" }), setOpen(false), setQ(""))}
              className="flex h-8 w-full cursor-pointer items-center gap-2.5 rounded-md px-2 text-left text-sm text-foreground outline-none hover:bg-accent"
            >
              <LayersIcon className="size-4 shrink-0 text-muted-foreground" />
              <span className="flex-1 truncate">Übersicht: alle Aufgaben nach Bearbeiter</span>
            </button>
          </div>
          {current && (
            <div className="border-t border-border/60 p-1">
              <button
                onClick={() => (select({ type: "all" }), setOpen(false))}
                className="flex h-8 w-full cursor-pointer items-center gap-2.5 rounded-md px-2 text-left text-sm text-muted-foreground outline-none hover:bg-accent hover:text-foreground"
              >
                <XIcon className="size-4 shrink-0" />
                Filter aufheben
              </button>
            </div>
          )}
        </div>
        )}
      </PopoverPopup>
    </Popover>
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
      title="Ziehen ändert die Breite, Doppelklick setzt sie zurück"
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
