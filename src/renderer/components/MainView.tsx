import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  ArchiveIcon,
  ArchiveRestoreIcon,
  CalendarClockIcon,
  CheckCircle2Icon,
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronsDownUpIcon,
  ChevronsUpDownIcon,
  CheckIcon,
  CircleDotIcon,
  FileTextIcon,
  FlameIcon,
  FolderIcon,
  FolderInputIcon,
  GitMergeIcon,
  InboxIcon,
  LayersIcon,
  LightbulbIcon,
  ListTreeIcon,
  MoreHorizontalIcon,
  PencilIcon,
  RefreshCwIcon,
  SearchIcon,
  Settings2Icon,
  Trash2Icon,
  UserRoundIcon,
  XIcon,
  ArrowUpDownIcon,
  CircleCheckIcon,
  CircleIcon,
} from "lucide-react";
import type { Entry, MindpalaceData, Topic } from "../../shared/api";
import {
  adoptAssignees,
  adoptableAssignees,
  applyMerge,
  archiveEntries,
  archiveTopic,
  dismissAssigneeAdoption,
  emptyTrash,
  folderHasOpenTasks,
  folderOnlyArchived,
  ignoreDuplicates,
  jumpToEntry,
  moveEntry,
  moveTopic,
  purgeTrash,
  renameTopic,
  reorderEntries,
  restoreTrash,
  setTopicDefaultAssignee,
  setTopicSummary,
  setViewSummary,
  snoozeStaleHint,
  trashTopic,
  unarchiveTopic,
} from "../lib/actions";
import { buildEntriesSummaryPrompt, buildMergePrompt, buildStructurePrompt, buildSummaryPrompt, isLongThought, MERGE_SCHEMA, runAi, STRUCTURE_SCHEMA, SUMMARY_SCHEMA } from "../lib/ai";
import { mergePatch, type MergeAiResult } from "../lib/merge";
import { findDuplicatePairs, pairKey, type DuplicatePair } from "../lib/search";
import { cn } from "../lib/cn";
import { applyFilters, baseEntries, derived, isStale, stats, type Derived } from "../lib/derive";
import {
  DAY,
  daysUntil,
  formatDate,
  formatDue,
  formatDateTime,
  isOpenTask,
  pathLabel,
  sortTasks,
  sortThoughts,
  TASK_SORT_LABEL,
  THOUGHT_SORT_LABEL,
  topicPath,
  TRASH_DAYS,
  type TaskSort,
  type ThoughtSort,
} from "../lib/model";
import { commit, getState, setUi, showToast, useStore } from "../lib/store";
import { getView, select, setView, useView, type EntryFilter, type Selection } from "../lib/view";
import { useDraggingEntry, useEntryDrop } from "../lib/dnd";
import { NavControls } from "./NavControls";
import { AiIcon, useAiName } from "./AiIcon";
import { Capture } from "./Capture";
import { Button } from "./db/button";
import { Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger, useContextMenu } from "./db/menu";
import { TopicMenu } from "./TopicMenu";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { Spinner } from "./db/spinner";
import { ToggleGroup, ToggleGroupItem } from "./db/toggle-group";
import { AssigneePill, Bullet, EntryRow } from "./EntryRow";
import { DONE_TONE, DoneCheck, ProgressCount, ProgressLine } from "./Progress";
import { Hint } from "./Hint";
import { CopyTasksButton, PeopleView } from "./PeopleView";
import { PriorityIcon } from "./PriorityIcon";
import { openTasksOf } from "../lib/exportTasks";
import { SimpleSelect } from "./SimpleSelect";
import { DETAILS_CARD, DETAILS_ICON, DETAILS_ROW, GROUP, SECTION_LABEL } from "./styles";
import { TopicPickerList } from "./TopicPicker";
import { hueStyle, TOPIC_ICON_TINT, TOPIC_TILE_TINT, topicHue, TopicIcon } from "./TopicIcon";
import { openTopicSettings } from "./TopicSettingsDialog";

const TWO_COL = 1040;
/** From here on (27" fullscreen and the like) both columns grow and the page centers in the leftover space. */
const WIDE = 1480;

export function MainView() {
  const data = useStore((s) => s.data);
  const ui = useStore((s) => s.ui);
  const v = useView((x) => x);
  const d = derived(data);
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(1200);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (v.sel.type === "topic" && (!d.idx.byId.has(v.sel.id) || d.archivedTopic(v.sel.id))) {
      const t = d.idx.byId.get(v.sel.id);
      select(t && d.archivedTopic(t.id) ? { type: "archive", topicId: t.id } : { type: "all" });
    }
  }, [d, v.sel]);

  const base = useMemo(() => baseEntries(data, d, v, ui.staleDays), [data, d, v, ui.staleDays]);
  const list = useMemo(() => applyFilters(base, v), [base, v]);
  const st = stats(applyFilters(base, { ...v, filter: "all" }));
  const twoCol = width >= TWO_COL && v.sel.type !== "trash";
  const wide = twoCol && width >= WIDE;
  const showCapture = v.sel.type !== "trash" && v.sel.type !== "archive";

  return (
    <main ref={ref} className="flex min-w-0 flex-1 flex-col bg-background">
      <TopBar sel={v.sel} d={d} search={v.search} />
      {v.sel.type === "people" && !v.search ? (
        <div className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
          <div className="w-full px-5 pt-4 pb-16 sm:px-6">
            <PeopleView />
          </div>
        </div>
      ) : (
      <div className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
        <div
          className={cn(
            "flex w-full gap-8 px-5 pt-4 pb-16 sm:px-6",
            twoCol ? "items-start" : "flex-col",
            wide && "justify-center gap-10 px-8 sm:px-10",
          )}
        >
          <div className={cn("flex min-w-0 flex-1 flex-col gap-6", wide ? "max-w-[84rem]" : twoCol ? "max-w-5xl" : "max-w-7xl")}>
            <PageHeader sel={v.sel} d={d} search={v.search} base={base} />
            {showCapture && <Capture />}
            {!twoCol && v.sel.type !== "trash" && <DetailsCard st={st} sel={v.sel} search={v.search} base={base} inline />}
            {v.sel.type === "trash" ? (
              <TrashList />
            ) : (
              <>
                <Hints data={data} d={d} base={base} />
                <section className="flex flex-col gap-2.5">
                  <Toolbar base={base} />
                  <EntryList list={list} base={base} />
                </section>
              </>
            )}
          </div>
          {twoCol && (
            <aside className={cn("sticky top-4 flex shrink-0 flex-col gap-4", wide ? "w-[clamp(24rem,26%,32rem)]" : "w-[clamp(20rem,28%,25rem)]")}>
              <DetailsCard st={st} sel={v.sel} search={v.search} base={base} />
            </aside>
          )}
        </div>
      </div>
      )}
    </main>
  );
}

/* ---------------- top bar (DevBench ChatHeader breadcrumb) ---------------- */

function TopBar({ sel, d, search }: { sel: Selection; d: Derived; search: string }) {
  const crumbs: { label: string; onClick?: () => void; dropTopic?: string }[] = [];
  if (search) crumbs.push({ label: "Suche" });
  else if (sel.type === "topic") for (const t of topicPath(d.idx, sel.id)) crumbs.push({ label: t.name, onClick: () => select({ type: "topic", id: t.id }), dropTopic: t.id });
  else if (sel.type === "archive") {
    crumbs.push({ label: "Archiv", onClick: () => select({ type: "archive", topicId: null }) });
    if (sel.topicId) for (const t of topicPath(d.idx, sel.topicId)) crumbs.push({ label: t.name, onClick: () => select({ type: "archive", topicId: t.id }) });
  } else
    crumbs.push({
      label: { all: "Alle Einträge", unsorted: "Unsortiert", trash: "Papierkorb", assignee: "Bearbeiter", people: "Bearbeiter" }[sel.type],
      onClick: sel.type === "assignee" ? () => select({ type: "people" }) : undefined,
    });
  if (sel.type === "assignee") crumbs.push({ label: sel.code });
  // "Mindpalace" goes one level up: to the parent crumb, or from a top-level view back to all entries.
  const isHome = !search && sel.type === "all";
  const up = isHome
    ? undefined
    : search
      ? () => setView({ search: "" })
      : (crumbs.length > 1 ? crumbs[crumbs.length - 2].onClick : undefined) ?? (() => select({ type: "all" }));

  return (
    <header className="drag-region flex h-(--workspace-topbar-height) min-w-0 shrink-0 items-center gap-1.5 ps-2 pe-[calc(var(--workspace-native-controls-inset,0px)+0.5rem)] text-sm">
      <NavControls />
      <span className="w-1.5 shrink-0" />
      <button
        onClick={up}
        disabled={!up}
        title={up ? "Eine Ebene nach oben" : undefined}
        className="inline-flex shrink-0 items-center gap-1.5 rounded-sm text-muted-foreground transition-colors enabled:cursor-pointer enabled:hover:text-foreground"
      >
        Mindpalace
      </button>
      {crumbs.map((c, i) => (
        <Crumb key={i} c={c} last={i === crumbs.length - 1} />
      ))}
    </header>
  );
}

/** One breadcrumb; topic crumbs take dropped entries (moves them up into that topic). */
function Crumb({ c, last }: { c: { label: string; onClick?: () => void; dropTopic?: string }; last: boolean }) {
  const drop = useEntryDrop((id) => c.dropTopic && moveEntry(id, c.dropTopic));
  const dropProps = c.dropTopic ? drop.props : {};
  const ring = drop.over && "bg-primary/8 text-foreground ring-1 ring-primary/60";
  return (
    <span className="inline-flex min-w-0 items-center gap-1.5">
      <span className="text-muted-foreground/60">/</span>
      {last ? (
        <span {...dropProps} className={cn("-mx-1 truncate rounded-sm px-1 font-medium text-foreground", ring)}>
          {c.label}
        </span>
      ) : (
        <button {...dropProps} onClick={c.onClick} className={cn("-mx-1 inline-flex min-w-0 cursor-pointer items-center truncate rounded-sm px-1 text-muted-foreground transition-colors hover:text-foreground", ring)}>
          {c.label}
        </button>
      )}
    </span>
  );
}

/* ---------------- page header ---------------- */

function PageHeader({ sel, d, search, base }: { sel: Selection; d: Derived; search: string; base: Entry[] }) {
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState("");
  const [summarizing, setSummarizing] = useState(false);
  const aiOn = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);
  const modelLabel = useAiName();
  const trashCount = useStore((s) => s.data.trash.length);
  const sumKey = summaryKey(sel, search);
  const topicCtx = useContextMenu({ rightClick: true });

  const summarizeButton = aiOn && sumKey && (
    <Hint label={sel.type === "topic" ? "Fasst das Thema mit allen Unterthemen zusammen" : "Fasst die Einträge dieser Ansicht zusammen"}>
      <Button
        size="sm"
        variant="outline"
        aria-label="Zusammenfassen"
        disabled={summarizing || !base.some((e) => !e.archived)}
        onClick={async () => {
          setSummarizing(true);
          await summarize(sumKey, base);
          setSummarizing(false);
        }}
      >
        {summarizing ? <Spinner className="size-3.5" /> : <AiIcon />}
        <span className="hidden @2xl/page:inline">{summarizing ? `${modelLabel} fasst zusammen …` : `Mit ${modelLabel} zusammenfassen`}</span>
      </Button>
    </Hint>
  );

  const Title = ({
    icon,
    children,
    extra,
    actions,
    onContextMenu,
  }: {
    icon: React.ReactNode;
    children: React.ReactNode;
    extra?: React.ReactNode;
    actions?: React.ReactNode;
    onContextMenu?: (e: React.MouseEvent) => void;
  }) => (
    <div className="@container/page flex min-h-9 min-w-0 items-center gap-2.5" onContextMenu={onContextMenu}>
      <span className="flex shrink-0 items-center text-muted-foreground [&_svg]:size-5">{icon}</span>
      <h1 className="min-w-0 max-w-full truncate text-xl font-semibold tracking-tight text-foreground">{children}</h1>
      {extra}
      <div className="ms-auto flex shrink-0 items-center justify-end gap-1">{actions}</div>
    </div>
  );

  if (search) return <Title icon={<SearchIcon />}>Suche: „{search}“</Title>;

  if (sel.type === "topic") {
    const t = d.idx.byId.get(sel.id);
    if (!t) return null;
    const agg = d.agg.get(t.id);
    return (
      <Title
        icon={<TopicIcon topic={t} className={TOPIC_ICON_TINT} style={hueStyle(topicHue(topicPath(d.idx, t.id)[0]?.id ?? t.id))} />}
        onContextMenu={renaming ? undefined : topicCtx.onContextMenu}
        extra={
          <>
            {agg && agg.urgent > 0 && (
              <Hint label={`${agg.urgent} dringend`}>
                <PriorityIcon priority={4} className="size-4" />
              </Hint>
            )}
            {t.defaultAssignee && <AssigneePill code={t.defaultAssignee} />}
          </>
        }
        actions={
          <>
            {summarizeButton}
            <Hint label="Einstellungen des Themas">
              <Button size="icon-sm" variant="ghost-muted" aria-label="Einstellungen des Themas" onClick={() => openTopicSettings(t.id)}>
                <Settings2Icon />
              </Button>
            </Hint>
            <TopicMenu topicId={t.id} ctx={topicCtx} onRename={() => (setName(t.name), setRenaming(true))} />
          </>
        }
      >
        {renaming ? (
          <input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => {
              if (name.trim() && name !== t.name) renameTopic(t.id, name);
              setRenaming(false);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") setRenaming(false);
            }}
            className="-mx-1 rounded-sm bg-transparent px-1 text-xl font-semibold tracking-tight outline-none ring-1 ring-inset ring-ring/50 focus:ring-ring"
          />
        ) : (
          <span onDoubleClick={() => (setName(t.name), setRenaming(true))}>{t.name}</span>
        )}
      </Title>
    );
  }

  if (sel.type === "archive") {
    const t = sel.topicId ? d.idx.byId.get(sel.topicId) : null;
    return (
      <Title
        icon={<ArchiveIcon />}
        actions={
          t && (
            <Button size="sm" variant="outline" onClick={() => unarchiveTopic(t.id)}>
              <ArchiveRestoreIcon /> Ordner zurückholen
            </Button>
          )
        }
      >
        {t ? t.name : "Archiv"}
      </Title>
    );
  }
  if (sel.type === "trash")
    return (
      <Title
        icon={<Trash2Icon />}
        actions={
          trashCount > 0 && (
            <Button size="sm" variant="destructive-outline" onClick={emptyTrash}>
              Papierkorb leeren
            </Button>
          )
        }
      >
        Papierkorb
      </Title>
    );
  if (sel.type === "assignee")
    return (
      <Title
        icon={<UserRoundIcon />}
        actions={
          <>
            {summarizeButton}
            <CopyTasksButton blocks={[{ code: sel.code, tasks: openTasksOf(getState().data, sel.code) }]} label="Offene kopieren" size="sm" />
          </>
        }
      >
        Aufgaben von {sel.code}
      </Title>
    );
  if (sel.type === "unsorted")
    return (
      <Title icon={<InboxIcon />} actions={summarizeButton}>
        Unsortiert
      </Title>
    );
  return (
    <Title icon={<LayersIcon />} actions={summarizeButton}>
      Alle Einträge
    </Title>
  );
}

/** Where the summary of a view is stored: a topic id, or "all" / "unsorted" / "assignee:MF" (data.viewSummaries). */
function summaryKey(sel: Selection, search: string): string | null {
  if (search) return null;
  if (sel.type === "topic") return sel.id;
  if (sel.type === "all" || sel.type === "unsorted") return sel.type;
  if (sel.type === "assignee") return `assignee:${sel.code}`;
  return null;
}
const isViewKey = (key: string) => key === "all" || key === "unsorted" || key.startsWith("assignee:");

function viewLabel(key: string): string {
  if (key === "all") return "alle Einträge";
  if (key === "unsorted") return "die unsortierten Einträge";
  return `die Aufgaben von ${key.slice("assignee:".length)}`;
}

async function summarize(key: string, base: Entry[]) {
  try {
    const data = getState().data;
    const prompt = isViewKey(key) ? buildEntriesSummaryPrompt(data, viewLabel(key), base.filter((e) => !e.archived)) : buildSummaryPrompt(data, key);
    const res = await runAi<{ items: { who: string; when: string; what: string }[]; facts: string[] }>("summarize", prompt, SUMMARY_SCHEMA);
    const clean = (x: string) => x.replace(/[|\n]+/g, " ").trim();
    const items = res.items
      .map((i) => ({ who: clean(i.who), when: /^\d{4}-\d{2}-\d{2}$/.test(i.when.trim()) ? i.when.trim() : "", what: clean(i.what) }))
      .filter((i) => i.what)
      .sort((a, b) => (a.when || "9999").localeCompare(b.when || "9999"));
    const facts = res.facts.map(clean).filter(Boolean);
    // "Wer · Wann · Was" rows as "who | YYYY-MM-DD | what"; the date is rendered relative ("morgen") at display time.
    const text = [
      "Wer · Wann · Was",
      ...items.map((i) => `- ${i.who} | ${i.when} | ${i.what}`),
      ...(facts.length ? ["", "Festgehalten", ...facts.map((f) => `- ${f}`)] : []),
    ].join("\n");
    if (isViewKey(key)) setViewSummary(key, text);
    else setTopicSummary(key, text);
    setUi((ui) => ({ groupOpen: { ...ui.groupOpen, [`sum:${key}`]: true } }));
  } catch (err) {
    showToast(`Zusammenfassung fehlgeschlagen: ${(err as Error).message}`);
  }
}

/* ---------------- details card (DevBench thread details panel) ---------------- */

/** Stat icon for "Dringend": the priority mark, grey while nothing is urgent. */
function UrgentStatIcon({ className }: { className?: string }) {
  return <PriorityIcon priority={4} className={cn(className, "[&>rect:first-child]:fill-current", !className?.includes("text-destructive") && "text-muted-foreground/60")} />;
}

/** Done share of the view's tasks: label, "3 von 8" and percent above a full-width line. */
function TopicProgress({ done, total }: { done: number; total: number }) {
  const complete = done >= total;
  const pct = Math.round((done / total) * 100);
  return (
    <button type="button" onClick={() => setView({ filter: complete ? "erledigt" : "offen" })} className="flex w-full cursor-pointer flex-col gap-2 text-left">
      <span className="flex w-full items-center gap-2 text-[13px]">
        <span className="font-medium text-foreground/80">{complete ? "Alles erledigt" : "Fortschritt"}</span>
        <span className={cn("ms-auto flex items-center gap-1.5 tabular-nums", complete ? DONE_TONE : "text-muted-foreground")}>
          {complete && <DoneCheck />}
          {done} von {total} Aufgaben
          {!complete && <span className="font-medium text-foreground/80">{pct} %</span>}
        </span>
      </span>
      {!complete && <ProgressLine done={done} total={total} className="h-1.5 w-full" />}
    </button>
  );
}

function DetailsCard({ st, sel, search, base, inline }: { st: ReturnType<typeof stats>; sel: Selection; search: string; base: Entry[]; inline?: boolean }) {
  const sumKey = summaryKey(sel, search);
  const tasks = st.open + st.done;
  const rows = [
    { icon: CircleDotIcon, label: "Offene Aufgaben", value: st.open, filter: "offen" as EntryFilter },
    { icon: UrgentStatIcon, label: "Dringend", value: st.urgent, tone: st.urgent ? "text-destructive" : "", filter: "offen" as EntryFilter },
    st.overdue
      ? { icon: CalendarClockIcon, label: "Überfällig", value: st.overdue, tone: "text-destructive", filter: "offen" as EntryFilter }
      : { icon: CalendarClockIcon, label: "Fällig in 7 Tagen", value: st.dueSoon, filter: "offen" as EntryFilter },
    { icon: LightbulbIcon, label: "Gedanken", value: st.thoughts, filter: "gedanken" as EntryFilter },
    { icon: CheckCircle2Icon, label: "Erledigt", value: st.done, filter: "erledigt" as EntryFilter },
  ];
  if (inline)
    return (
      <div className={cn(GROUP, "@container/stats grid grid-cols-5 overflow-hidden")}>
        {tasks > 0 && (
          <div className="col-span-full border-b border-border/50 px-3 py-2.5 @2xl/stats:px-4">
            <TopicProgress done={st.done} total={tasks} />
          </div>
        )}
        {rows.map((r) => (
          <button
            key={r.label}
            title={r.label}
            onClick={() => setView({ filter: r.filter })}
            className="flex min-w-0 items-center justify-center gap-1.5 border-border/50 px-2 py-2.5 text-left not-first:border-s hover:bg-accent/40 @2xl/stats:flex-col @2xl/stats:items-start @2xl/stats:gap-0.5 @2xl/stats:px-4 @2xl/stats:py-3"
          >
            {/* Narrow: icon + number; wide: number over its label. */}
            <r.icon className={cn("size-4 shrink-0 text-muted-foreground @2xl/stats:hidden", r.tone)} />
            <span className={cn("text-base font-semibold tabular-nums @2xl/stats:text-lg", r.tone)}>{r.value}</span>
            <span className="hidden max-w-full truncate text-xs text-muted-foreground @2xl/stats:block">{r.label}</span>
          </button>
        ))}
        {sumKey && (
          <div className="col-span-full border-t border-border/50 empty:hidden">
            <SummaryBlock sumKey={sumKey} base={base} />
          </div>
        )}
      </div>
    );
  return (
    <div className={DETAILS_CARD}>
      {tasks > 0 && (
        <div className="border-b border-border/65 px-4 pt-3.5 pb-3">
          <TopicProgress done={st.done} total={tasks} />
        </div>
      )}
      <div className="flex flex-col p-1.5">
        {rows.map((r) => (
          <button key={r.label} className={DETAILS_ROW} onClick={() => setView({ filter: r.filter })}>
            <r.icon className={DETAILS_ICON} />
            <span className="min-w-0 flex-1 truncate">{r.label}</span>
            <span className={cn("tabular-nums text-foreground", r.tone)}>{r.value}</span>
          </button>
        ))}
      </div>
      {sumKey && (
        <div className="border-t border-border/65 empty:hidden">
          <SummaryBlock sumKey={sumKey} base={base} />
        </div>
      )}
    </div>
  );
}

function SummaryBlock({ sumKey, base }: { sumKey: string; base: Entry[] }) {
  const summary = useStore((s) => (isViewKey(sumKey) ? s.data.viewSummaries?.[sumKey] : s.data.topics.find((x) => x.id === sumKey)?.summary) ?? null);
  const open = useStore((s) => !!s.ui.groupOpen[`sum:${sumKey}`]);
  const aiOn = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);
  const [busy, setBusy] = useState(false);
  const ctx = useContextMenu();
  if (!summary) return null;
  const blocks = summary.text.split(/\n(?=Kern|Wichtigste Gedanken|Offen & nächste Schritte|Wer · Wann · Was|Festgehalten)/);
  return (
    <div className="p-1.5">
      <div className="flex items-center gap-1" onContextMenu={ctx.onContextMenu}>
        <button className={cn(DETAILS_ROW, "flex-1")} onClick={() => setUi((ui) => ({ groupOpen: { ...ui.groupOpen, [`sum:${sumKey}`]: !open } }))}>
          <FileTextIcon className={DETAILS_ICON} />
          <span className="min-w-0 flex-1 truncate">Zusammenfassung</span>
          <span className="text-xs font-normal text-muted-foreground">{formatDateTime(summary.at)}</span>
          <ChevronDownIcon className={cn(DETAILS_ICON, "transition-transform", !open && "-rotate-90")} />
        </button>
        <Menu {...ctx.menu}>
          <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Zusammenfassung" />}>{busy ? <Spinner className="size-3" /> : <MoreHorizontalIcon />}</MenuTrigger>
          <MenuPopup align="end" {...ctx.popup}>
            {aiOn && (
              <MenuItem
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  await summarize(sumKey, base);
                  setBusy(false);
                }}
              >
                <RefreshCwIcon />
                Aktualisieren
              </MenuItem>
            )}
            <MenuItem variant="destructive" onClick={() => (isViewKey(sumKey) ? setViewSummary(sumKey, null) : setTopicSummary(sumKey, null))}>
              <XIcon />
              Entfernen
            </MenuItem>
          </MenuPopup>
        </Menu>
      </div>
      {open && (
        <div className="flex min-w-0 flex-col gap-3 px-2.5 pt-1 pb-2 text-[13px] leading-relaxed text-foreground/80 select-text [overflow-wrap:anywhere]">
          {blocks.map((b, i) => {
            const [head, ...rest] = b.trim().split("\n");
            const bullets = rest.filter((l) => l.startsWith("- ")).map((l) => l.slice(2));
            const prose = rest.filter((l) => l.trim() && !l.startsWith("- ")).join(" ");
            // Stored as "who | YYYY-MM-DD | what" rows; read as plain text lines: "MH: Spesen erstellen – bis morgen".
            if (head === "Wer · Wann · Was")
              return (
                <div key={i}>
                  <div className="text-xs font-medium text-muted-foreground">Offen</div>
                  {bullets.length === 0 ? (
                    <p className="text-muted-foreground">Nichts offen.</p>
                  ) : (
                    <ul className="list-disc space-y-0.5 ps-4">
                      {bullets.map((x, j) => {
                        const [who = "", rawWhen = "", ...what] = x.split("|").map((p) => p.trim());
                        const when = /^\d{4}-\d{2}-\d{2}$/.test(rawWhen) ? rawWhen : "";
                        const overdue = !!when && daysUntil(when) < 0;
                        return (
                          <li key={j} className="marker:text-muted-foreground/60">
                            {who && what.length > 0 && <span className="font-medium text-foreground">{who}: </span>}
                            {what.join(" | ") || [who, rawWhen].filter(Boolean).join(" ")}
                            {when && <span className={cn("whitespace-nowrap text-muted-foreground", overdue && "text-destructive")}> – {overdue ? formatDue(when) : `bis ${formatDue(when)}`}</span>}
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </div>
              );
            return (
              <div key={i}>
                <div className="text-xs font-medium text-muted-foreground">{head}</div>
                {prose && <p>{prose}</p>}
                {bullets.length > 0 && (
                  <ul className="list-disc space-y-0.5 ps-4">
                    {bullets.map((x, j) => (
                      <Bullet key={j} text={x} />
                    ))}
                  </ul>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

/* ---------------- hints (DevBench Alert look) ---------------- */

function HintBar({ icon, tone = "default", children, actions }: { icon: React.ReactNode; tone?: "default" | "info"; children: React.ReactNode; actions?: React.ReactNode }) {
  return (
    <div
      className={cn(
        "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl border px-3.5 py-2.5 text-sm [&>svg]:size-4 [&>svg]:shrink-0",
        tone === "info" ? "border-info/20 bg-info/6 text-foreground [&>svg]:text-info-foreground" : "border-border/60 bg-card/40 shadow-xs/5 [&>svg]:text-muted-foreground",
      )}
    >
      {icon}
      <span className="min-w-0 flex-1">{children}</span>
      <div className="flex flex-wrap items-center gap-1">{actions}</div>
    </div>
  );
}

function Hints({ data, d, base }: { data: MindpalaceData; d: Derived; base: Entry[] }) {
  const sel = useView((v) => v.sel);
  const staleOnly = useView((v) => v.staleOnly);
  const search = useView((v) => v.search);
  const staleDays = useStore((s) => s.ui.staleDays);
  const aiOn = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);
  const [bulk, setBulk] = useState<{ i: number; n: number } | null>(null);
  const dups = useMemo(() => (search || sel.type === "archive" ? [] : findDuplicatePairs(base, data)), [base, data, search, sel.type]);
  if (search || sel.type === "archive") return null;

  const key = sel.type === "topic" ? sel.id : sel.type;
  const snoozed = (data.snoozedStaleHint[key] ?? 0) > Date.now();
  const stale = base.filter((e) => isStale(e, staleDays));
  const longs = base.filter(isLongThought);
  const adopt = data.assigneeAdoptionDismissed ? [] : adoptableAssignees(data);
  const onlyArchived = sel.type === "topic" && folderOnlyArchived(sel.id);
  if (!onlyArchived && !(stale.length && !snoozed) && !staleOnly && !(longs.length && aiOn) && !adopt.length && !dups.length) return null;

  async function structureAll() {
    setBulk({ i: 0, n: longs.length });
    const results = new Map<string, { title: string; core: string; bullets: string[] }>();
    for (const [i, e] of longs.entries()) {
      setBulk({ i: i + 1, n: longs.length });
      try {
        results.set(e.id, await runAi("structure", buildStructurePrompt(e, pathLabel(d.idx, e.topicId)), STRUCTURE_SCHEMA));
      } catch (err) {
        showToast(`Strukturieren abgebrochen: ${(err as Error).message}`);
        break;
      }
    }
    if (results.size)
      commit(
        `${results.size} Gedanken strukturiert`,
        (dd) => {
          for (const e of dd.entries) {
            const r = results.get(e.id);
            if (r) Object.assign(e, { title: r.title || e.title, body: r.core, bullets: r.bullets, updatedAt: Date.now() });
          }
        },
        { toast: true },
      );
    setBulk(null);
  }

  return (
    <div className="flex flex-col gap-2">
      {onlyArchived && sel.type === "topic" && (
        <HintBar
          icon={<ArchiveIcon />}
          actions={
            <Button size="xs" variant="outline" onClick={() => archiveTopic(sel.id)}>
              Ordner archivieren
            </Button>
          }
        >
          „{d.idx.byId.get(sel.id)?.name}“ enthält jetzt nur noch Archiviertes.
        </HintBar>
      )}
      {stale.length > 0 && !snoozed && !staleOnly && (
        <HintBar
          icon={<ArchiveIcon />}
          actions={
            <>
              <Button size="xs" variant="outline" onClick={() => archiveEntries(stale.map((e) => e.id))}>
                Archivieren
              </Button>
              <Button size="xs" variant="ghost" onClick={() => setView({ staleOnly: true })}>
                Ansehen
              </Button>
              <Button size="xs" variant="ghost-muted" onClick={() => snoozeStaleHint(key)}>
                Nicht jetzt
              </Button>
            </>
          }
        >
          <span className="inline-flex flex-wrap items-center gap-1">
            {stale.length} {stale.length === 1 ? "Gedanke" : "Gedanken"} seit über
            <SimpleSelect
              variant="ghost"
              className="h-6 px-1.5 text-sm font-semibold text-foreground"
              value={String(staleDays)}
              onChange={(v) => setUi({ staleDays: Number(v) })}
              options={["30", "60", "90", "180"].map((n) => ({ value: n, label: n }))}
            />
            Tagen unverändert
          </span>
        </HintBar>
      )}
      {staleOnly && (
        <HintBar
          tone="info"
          icon={<ArchiveIcon />}
          actions={
            <>
              <Button size="xs" variant="outline" onClick={() => (archiveEntries(base.map((e) => e.id)), setView({ staleOnly: false }))}>
                Alle archivieren
              </Button>
              <Button size="xs" variant="ghost" onClick={() => setView({ staleOnly: false })}>
                <XIcon /> Schließen
              </Button>
            </>
          }
        >
          Nur Gedanken, die seit über {staleDays} Tagen unverändert sind.
        </HintBar>
      )}
      {longs.length > 0 && aiOn && (
        <HintBar
          tone="info"
          icon={<ListTreeIcon />}
          actions={
            <Button size="xs" variant="outline" disabled={!!bulk} onClick={() => void structureAll()}>
              {bulk ? <Spinner className="size-3" /> : <AiIcon />} Strukturieren
            </Button>
          }
        >
          {bulk ? `Strukturiere ${bulk.i} von ${bulk.n} …` : `${longs.length} ${longs.length === 1 ? "langer Gedanke" : "lange Gedanken"} als Fließtext`}
        </HintBar>
      )}
      {dups.length > 0 && <DuplicatesHint pairs={dups} aiOn={aiOn} />}
      {adopt.length > 0 && (
        <HintBar
          icon={<UserRoundIcon />}
          actions={
            <>
              <Button size="xs" variant="outline" onClick={adoptAssignees}>
                Bearbeiter übernehmen
              </Button>
              <Button size="xs" variant="ghost-muted" onClick={dismissAssigneeAdoption}>
                Nicht jetzt
              </Button>
            </>
          }
        >
          {adopt.length} {adopt.length === 1 ? "Aufgabe liegt" : "Aufgaben liegen"} in Ordnern mit Bearbeiter-Kürzel.
        </HintBar>
      )}
    </div>
  );
}

/** "Mögliche Duplikate": candidate pairs in the current view with merge / ignore (ignored pairs are remembered). */
function DuplicatesHint({ pairs, aiOn }: { pairs: DuplicatePair[]; aiOn: boolean }) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const idx = derived(getState().data).idx;

  async function merge(p: DuplicatePair) {
    // The older entry stays (keeps its id, links, history); the newer one is merged in and trashed.
    const [target, source] = p.a.createdAt <= p.b.createdAt ? [p.a, p.b] : [p.b, p.a];
    const key = pairKey(p.a.id, p.b.id);
    setBusy(key);
    let ai: MergeAiResult | null = null;
    if (aiOn) {
      try {
        ai = await runAi<MergeAiResult>("merge", buildMergePrompt(target, source, pathLabel(idx, target.topicId)), MERGE_SCHEMA);
      } catch (err) {
        showToast(`KI-Zusammenführen fehlgeschlagen, Texte wurden aneinandergehängt: ${(err as Error).message}`);
      }
    }
    setBusy(null);
    const data = getState().data;
    const t = data.entries.find((e) => e.id === target.id);
    const src = data.entries.find((e) => e.id === source.id);
    if (t && src) applyMerge(t.id, mergePatch(t, src, ai), src.id);
  }

  return (
    <div className="flex flex-col rounded-xl border border-border/60 bg-card/40 text-sm shadow-xs/5">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3.5 py-2.5 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-muted-foreground">
        <GitMergeIcon />
        <span className="min-w-0 flex-1">
          {pairs.length} {pairs.length === 1 ? "mögliches Duplikat" : "mögliche Duplikate"} in dieser Ansicht
        </span>
        <div className="flex flex-wrap items-center gap-1">
          <Button size="xs" variant="outline" onClick={() => setOpen(!open)}>
            <ChevronDownIcon className={cn("transition-transform", !open && "-rotate-90")} /> {open ? "Ausblenden" : "Duplikate ansehen"}
          </Button>
          <Button size="xs" variant="ghost-muted" onClick={() => ignoreDuplicates(pairs.map((p) => pairKey(p.a.id, p.b.id)))}>
            Alle ignorieren
          </Button>
        </div>
      </div>
      {open && (
        <div className="border-t border-border/50 *:not-first:border-t *:not-first:border-border/50">
          {pairs.map((p) => {
            const key = pairKey(p.a.id, p.b.id);
            return (
              <div key={key} className="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3.5 py-2">
                <div className="flex min-w-0 flex-1 flex-col gap-0.5 text-[13px]">
                  {[p.a, p.b].map((e) => (
                    <button key={e.id} className="flex min-w-0 cursor-pointer items-baseline gap-2 text-left hover:underline hover:underline-offset-2" onClick={() => jumpToEntry(e.id)}>
                      <span className="truncate font-medium text-foreground">{e.title}</span>
                      <span className="shrink-0 text-xs text-muted-foreground">{pathLabel(idx, e.topicId)}</span>
                    </button>
                  ))}
                </div>
                <span className="text-xs text-muted-foreground tabular-nums">{Math.round(p.score * 100)} %</span>
                <Button size="xs" variant="outline" disabled={!!busy} onClick={() => void merge(p)}>
                  {busy === key ? <Spinner className="size-3" /> : <GitMergeIcon />} Zusammenführen
                </Button>
                <Button size="xs" variant="ghost-muted" disabled={busy === key} onClick={() => ignoreDuplicates([key])}>
                  Ignorieren
                </Button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

/* ---------------- toolbar ---------------- */

function Toolbar({ base }: { base: Entry[] }) {
  const filter = useView((v) => v.filter);
  const assignee = useView((v) => v.assignee);
  const sel = useView((v) => v.sel);
  const ui = useStore((s) => s.ui);
  const assignees = useStore((s) => s.data.assignees);
  const anyOpen = Object.entries(ui.groupOpen).some(([k, v]) => v && !k.startsWith("sum:")) || Object.values(getView().expanded).some(Boolean);
  const openCount = (code: string | null) => base.filter((e) => isOpenTask(e) && (code === "__none" ? !e.assignee : e.assignee === code)).length;
  const showAssignees = sel.type !== "assignee" && assignees.length > 0 && base.some((e) => e.kind === "aufgabe");

  function toggleAll() {
    if (anyOpen) {
      setUi({ groupOpen: Object.fromEntries(Object.entries(ui.groupOpen).filter(([k]) => k.startsWith("sum:"))) });
      setView({ expanded: {} });
    } else {
      const d = derived(getState().data);
      const all: Record<string, boolean> = { ...ui.groupOpen };
      for (const t of getState().data.topics) if (!d.archivedTopic(t.id)) all[t.id] = true;
      setUi({ groupOpen: all });
    }
  }

  // Folder section headers stick right below this toolbar, whose height varies (filter rows).
  const barRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = barRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => document.documentElement.style.setProperty("--entries-toolbar-h", `${el.offsetHeight}px`));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  return (
    <div ref={barRef} className="@container/toolbar sticky top-0 z-20 -mx-1 flex flex-col gap-2 bg-background/90 px-1 py-1.5 backdrop-blur-sm">
      {/* One row at every width: labels give way to icons instead of wrapping. */}
      <div className="flex min-w-0 items-center gap-1.5">
        <h2 className="shrink-0 text-base font-semibold text-foreground">Einträge</h2>
        <Hint label={anyOpen ? "Alle zuklappen" : "Alle aufklappen"}>
          <Button size="xs" variant="ghost-muted" aria-label={anyOpen ? "Alle zuklappen" : "Alle aufklappen"} onClick={toggleAll}>
            {anyOpen ? <ChevronsDownUpIcon /> : <ChevronsUpDownIcon />}
            <span className="hidden @2xl/toolbar:inline">{anyOpen ? "Alle zuklappen" : "Alle aufklappen"}</span>
          </Button>
        </Hint>
        <div className="ms-auto flex min-w-0 items-center gap-1">
          <Menu>
            <Hint label="Sortierung">
              <MenuTrigger render={<Button size="xs" variant="ghost-muted" aria-label="Sortierung" />}>
                <ArrowUpDownIcon />
                <span className="hidden max-w-56 truncate @3xl/toolbar:inline">
                  {filter === "gedanken" ? THOUGHT_SORT_LABEL[ui.thoughtSort] : TASK_SORT_LABEL[ui.taskSort]}
                </span>
              </MenuTrigger>
            </Hint>
            <MenuPopup align="end" className="min-w-52">
              {filter !== "gedanken" && filter !== "erledigt" && (
                <MenuGroup>
                  <MenuGroupLabel>Aufgaben</MenuGroupLabel>
                  <MenuRadioGroup value={ui.taskSort} onValueChange={(v) => setUi({ taskSort: v as TaskSort })}>
                    {Object.entries(TASK_SORT_LABEL).map(([k, l]) => (
                      <MenuRadioItem key={k} value={k}>
                        {l}
                      </MenuRadioItem>
                    ))}
                  </MenuRadioGroup>
                </MenuGroup>
              )}
              {(filter === "all" || filter === "gedanken") && (
                <MenuGroup>
                  <MenuGroupLabel>Gedanken</MenuGroupLabel>
                  <MenuRadioGroup value={ui.thoughtSort} onValueChange={(v) => setUi({ thoughtSort: v as ThoughtSort })}>
                    {Object.entries(THOUGHT_SORT_LABEL).map(([k, l]) => (
                      <MenuRadioItem key={k} value={k}>
                        {l}
                      </MenuRadioItem>
                    ))}
                  </MenuRadioGroup>
                </MenuGroup>
              )}
            </MenuPopup>
          </Menu>
          <ToggleGroup value={[filter]} onValueChange={(v: unknown[]) => v[0] && setView({ filter: v[0] as EntryFilter })}>
            {(
              [
                ["all", "Alle", LayersIcon],
                ["gedanken", "Gedanken", LightbulbIcon],
                ["offen", "Offen", CircleIcon],
                ["erledigt", "Erledigt", CircleCheckIcon],
              ] as const
            ).map(([v, l, Icon]) => (
              <ToggleGroupItem key={v} value={v} aria-label={l} title={l}>
                <Icon className="@xl/toolbar:hidden" />
                <span className="hidden @xl/toolbar:inline">{l}</span>
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        </div>
      </div>
      {showAssignees && (
        <div className="-mx-1 -my-1 flex min-w-0 items-center gap-1 overflow-x-auto px-1 py-1 [scrollbar-width:none]">
          <span className="me-1 text-xs text-muted-foreground">Bearbeiter</span>
          {[{ code: null as string | null, label: "Alle" }, ...assignees.map((a) => ({ code: a, label: a })), { code: "__none", label: "Ohne" }].map((c) => {
            const on = assignee === c.code;
            return (
              <Button key={c.label} size="xs" variant={on ? "secondary" : "ghost-muted"} className={cn(on && "ring-1 ring-border")} onClick={() => setView({ assignee: on && c.code ? null : c.code })}>
                {c.code && c.code !== "__none" ? <AssigneePill code={c.code} className="-ms-1 h-4.5 px-1" /> : c.label}
                {c.code && <span className="tabular-nums opacity-60">{openCount(c.code)}</span>}
              </Button>
            );
          })}
        </div>
      )}
    </div>
  );
}

/* ---------------- list ---------------- */

function EntryList({ list, base }: { list: Entry[]; base: Entry[] }) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const v = useView((x) => x);
  const ui = useStore((s) => s.ui);
  const filterActive = v.filter !== "all" || !!v.assignee || v.staleOnly;
  const open = list.filter((e) => !(e.kind === "aufgabe" && e.done));
  const done = list.filter((e) => e.kind === "aufgabe" && e.done);

  if (!base.length) {
    return (
      <div className={cn(GROUP, "flex flex-col items-center gap-1 px-6 py-12 text-center")}>
        <p className="text-sm font-medium text-foreground">{v.search ? "Keine Treffer" : v.sel.type === "archive" ? "Archiv ist leer" : "Noch nichts erfasst"}</p>
        <p className="text-xs text-muted-foreground">{v.search ? "Versuch es mit anderen Wörtern." : "Schreib eine Notiz. Die KI formuliert sie aus und sortiert sie ein."}</p>
      </div>
    );
  }

  if (v.search || v.sel.type === "archive" || v.sel.type === "assignee" || v.sel.type === "unsorted") {
    const groups = new Map<string, Entry[]>();
    for (const e of [...open, ...(v.filter === "erledigt" || v.search || v.sel.type === "archive" ? done : [])]) {
      const k = e.topicId ?? "";
      groups.set(k, [...(groups.get(k) ?? []), e]);
    }
    const keys = [...groups.keys()].sort((a, b) => pathLabel(d.idx, a || null).localeCompare(pathLabel(d.idx, b || null), "de"));
    return (
      <div className="flex flex-col gap-4">
        {keys.map((k) => (
          <div key={k} className="flex flex-col gap-1.5">
            <div className={SECTION_LABEL}>
              <FolderIcon className="size-3.5" />
              {pathLabel(d.idx, k || null)}
            </div>
            <div className={GROUP}>
              <EntrySection entries={groups.get(k)!} groupTopicId={k || null} archiveView={v.sel.type === "archive"} />
            </div>
          </div>
        ))}
        {!v.search && v.sel.type !== "archive" && v.filter !== "erledigt" && <DoneSection done={done} />}
        {!keys.length && <p className="px-1 text-sm text-muted-foreground">Nichts passt zum Filter.</p>}
      </div>
    );
  }

  const rootId = v.sel.type === "topic" ? v.sel.id : null;
  // Without direct open entries or visible subfolders the group would be an empty, line-thin box.
  const hasRows =
    open.some((e) => e.topicId === rootId) ||
    (d.idx.children.get(rootId) ?? []).some((c) => {
      if (d.archivedTopic(c.id)) return false;
      if (!filterActive) return true;
      const ids = new Set([c.id, ...descendants(d, c.id)]);
      return open.some((e) => e.topicId && ids.has(e.topicId));
    });
  return (
    <div className="flex flex-col gap-4">
      {hasRows ? (
        <FolderSections topicId={rootId} entries={open} all={list} d={d} filterActive={filterActive} ui={ui} />
      ) : (
        <div className={cn(GROUP, "flex flex-col items-center gap-1 px-6 py-10 text-center")}>
          <p className="text-sm font-medium text-foreground">{filterActive ? "Nichts passt zum Filter" : done.length ? "Alles erledigt" : "Noch nichts erfasst"}</p>
          <p className="text-xs text-muted-foreground">
            {filterActive ? "Filter zurücksetzen, um alle Einträge zu sehen." : done.length ? "Hier ist nichts mehr offen." : "Schreib eine Notiz. Die KI formuliert sie aus und sortiert sie ein."}
          </p>
        </div>
      )}
      {v.filter !== "erledigt" ? (
        <DoneSection done={done} groupTopicId={rootId} />
      ) : (
        done.length > 0 && (
          <div className={GROUP}>
            <EntrySection entries={done} groupTopicId={rootId} />
          </div>
        )
      )}
    </div>
  );
}

function descendants(d: Derived, id: string): string[] {
  const out: string[] = [];
  const walk = (p: string) => {
    for (const c of d.idx.children.get(p) ?? []) {
      out.push(c.id);
      walk(c.id);
    }
  };
  walk(id);
  return out;
}

/** What a folder holds, for its heading: counts, urgency, progress and a preview. */
interface FolderInfo {
  topic: Topic;
  /** Open entries anywhere below this folder (filtered). */
  sub: Entry[];
  /** Open entries directly in this folder. */
  own: Entry[];
  /** Visible subfolders, already filtered. */
  children: Topic[];
  open: boolean;
  openTasks: number;
  thoughts: number;
  urgent: boolean;
  doneCount: number;
  taskCount: number;
}

function folderInfo(c: Topic, entries: Entry[], all: Entry[], d: Derived, filterActive: boolean, ui: ReturnType<typeof getState>["ui"]): FolderInfo | null {
  const ids = new Set([c.id, ...descendants(d, c.id)]);
  const sub = entries.filter((e) => e.topicId && ids.has(e.topicId));
  if (filterActive && !sub.length) return null;
  const tasksAll = all.filter((e) => e.topicId && ids.has(e.topicId) && e.kind === "aufgabe" && !e.archived);
  return {
    topic: c,
    sub,
    own: entries.filter((e) => e.topicId === c.id),
    children: (d.idx.children.get(c.id) ?? []).filter((x) => !d.archivedTopic(x.id)),
    open: !!ui.groupOpen[c.id],
    openTasks: sub.filter(isOpenTask).length,
    thoughts: sub.filter((e) => e.kind === "gedanke").length,
    urgent: sub.some((e) => isOpenTask(e) && e.urgent),
    doneCount: tasksAll.filter((e) => e.done).length,
    taskCount: tasksAll.length,
  };
}

function toggleFolder(id: string) {
  setUi((u) => ({ groupOpen: { ...u.groupOpen, [id]: !u.groupOpen[id] } }));
}

/**
 * A topic page's entries: the topic's own entries in one card, then each direct subfolder as a
 * section (sticky heading above its own card). Deeper folders are chips below the heading that filter
 * the card (one chip row per level); entries from deeper folders carry their folder as a tag.
 */
function FolderSections({ topicId, entries, all, d, filterActive, ui }: { topicId: string | null; entries: Entry[]; all: Entry[]; d: Derived; filterActive: boolean; ui: ReturnType<typeof getState>["ui"] }) {
  const direct = entries.filter((e) => e.topicId === topicId);
  const folders = (d.idx.children.get(topicId) ?? []).filter((c) => !d.archivedTopic(c.id));
  const info = (c: Topic) => folderInfo(c, entries, all, d, filterActive, ui);
  return (
    <>
      {topicId ? (
        <DirectDrop topicId={topicId} direct={direct} />
      ) : (
        direct.length > 0 && (
          <div className={GROUP}>
            <EntrySection entries={direct} groupTopicId={topicId} />
          </div>
        )
      )}
      {folders.map((c) => {
        const f = info(c);
        return f && <FolderSection key={c.id} f={f} info={info} d={d} />;
      })}
    </>
  );
}

/**
 * The page topic's own entries (the card above the folder sections) as a drop area into that topic.
 * Without own entries the area only shows while an entry from elsewhere is dragged. Not on "Alle
 * Einträge": a drop there would take entries out of their topic.
 */
function DirectDrop({ topicId, direct }: { topicId: string; direct: Entry[] }) {
  const dragging = useDraggingEntry();
  const listed = new Set(direct.map((e) => e.id));
  const topicOf = (id: string) => getState().data.entries.find((e) => e.id === id)?.topicId;
  const drop = useEntryDrop((id) => moveEntry(id, topicId), { accepts: (id) => !listed.has(id) && topicOf(id) !== topicId, claim: true });
  const name = useStore((s) => s.data.topics.find((t) => t.id === topicId)?.name ?? "");
  const offer = dragging !== null && !listed.has(dragging) && topicOf(dragging) !== topicId;
  if (!direct.length && !offer) return null;
  return (
    <div
      {...drop.props}
      className={cn(
        "-mx-2 -my-2 rounded-2xl px-2 py-2 outline-2 outline-offset-0 outline-transparent transition-[background-color,outline-color] duration-100",
        drop.over && "bg-primary/4 outline-dashed outline-primary/55",
      )}
    >
      {direct.length > 0 ? (
        <div className={GROUP}>
          <EntrySection entries={direct} groupTopicId={topicId} />
        </div>
      ) : (
        <div className="flex h-11 items-center justify-center rounded-xl border border-dashed border-border/70 text-xs text-muted-foreground">
          Direkt in „{name}“ ablegen
        </div>
      )}
    </div>
  );
}

/** Folder name: click opens the topic, right-click opens the topic menu (icon, rename, move …). */
function FolderName({ topic, className }: { topic: Topic; className?: string }) {
  const ctx = useContextMenu({ rightClick: true });
  return (
    <>
      <button
        onClick={(e) => {
          e.stopPropagation();
          select({ type: "topic", id: topic.id });
        }}
        onContextMenu={ctx.onContextMenu}
        className={cn("min-w-0 cursor-pointer truncate text-left hover:underline hover:underline-offset-4", className)}
      >
        {topic.name}
      </button>
      <span onClick={(e) => e.stopPropagation()} className="contents">
        <TopicMenu topicId={topic.id} ctx={ctx} trigger={false} />
      </span>
    </>
  );
}

function FolderSection({ f, info, d }: { f: FolderInfo; info: (c: Topic) => FolderInfo | null; d: Derived }) {
  const { topic, open } = f;
  const topicOf = (id: string) => getState().data.entries.find((e) => e.id === id)?.topicId;
  // The heading takes entries into this folder itself.
  const headDrop = useEntryDrop((id) => moveEntry(id, topic.id), { accepts: (id) => topicOf(id) !== topic.id, claim: true });
  // Remembered per section across page changes and restarts (UI prefs in localStorage).
  const picked = useStore((s) => s.ui.folderPick?.[topic.id] ?? null);
  const setPicked = (id: string | null) =>
    setUi((u) => {
      const next = { ...u.folderPick };
      if (id) next[topic.id] = id;
      else delete next[topic.id];
      return { folderPick: next };
    });
  // The chip path from this section down to the picked folder; drops a pick that moved away or vanished.
  const pathIds = picked ? topicPath(d.idx, picked).map((t) => t.id) : [];
  const at = pathIds.indexOf(topic.id);
  const chain = at >= 0 ? pathIds.slice(at + 1) : [];
  const focusId = chain.at(-1) ?? topic.id;
  const focus = focusId === topic.id ? f : (info(d.idx.byId.get(focusId)!) ?? f);
  const shown = focus.sub;
  const rows: { parent: string; active: string | null; items: FolderInfo[] }[] = [];
  for (const [i, parent] of [topic.id, ...chain].entries()) {
    const pf = parent === topic.id ? f : info(d.idx.byId.get(parent)!);
    const items = (pf?.children ?? []).map(info).filter((x): x is FolderInfo => !!x);
    if (items.length) rows.push({ parent, active: chain[i] ?? null, items });
  }
  // Everything else of the section (chips row gaps, the card, the space around it) takes entries into the
  // folder the card shows (the picked chip), but not entries that are already listed there.
  const target = open ? focusId : topic.id;
  const listed = new Set((open ? shown : []).map((e) => e.id));
  const drop = useEntryDrop((id) => moveEntry(id, target), { accepts: (id) => !listed.has(id) && topicOf(id) !== target, claim: true });
  const dropping = drop.over || headDrop.over;
  const preview = [...f.sub].sort((a, b) => Number(b.urgent) - Number(a.urgent) || b.priority - a.priority).slice(0, 3);

  return (
    <section
      {...drop.props}
      className={cn(
        // Padding reaches into the gap between sections so the whole stretch is one drop area.
        "relative -mx-2 -my-2 flex flex-col gap-1.5 rounded-2xl px-2 py-2 outline-2 outline-offset-0 outline-transparent transition-[background-color,outline-color] duration-100",
        dropping && "bg-primary/4 outline-dashed outline-primary/55",
      )}
    >
      <div
        {...headDrop.props}
        role="button"
        tabIndex={0}
        aria-expanded={open}
        onClick={() => toggleFolder(topic.id)}
        onKeyDown={(e) => e.target === e.currentTarget && (e.key === "Enter" || e.key === " ") && (e.preventDefault(), toggleFolder(topic.id))}
        className={cn(
          "group/folder sticky top-(--entries-toolbar-h,0px) z-10 -mx-1 flex h-9 cursor-pointer items-center gap-2 rounded-lg bg-background/90 px-1 backdrop-blur-sm",
        )}
      >
        <span className={cn("flex size-6 shrink-0 items-center justify-center rounded-md border shadow-xs/5", TOPIC_TILE_TINT)} style={hueStyle(topicHue(topicPath(d.idx, topic.id)[0]?.id ?? topic.id))}>
          <TopicIcon topic={topic} open={open} className="size-3.5" />
        </span>
        <FolderName topic={topic} className="shrink-0 text-sm font-semibold text-foreground" />
        {f.urgent && <PriorityIcon priority={4} />}
        <ChevronDownIcon className={cn("size-3.5 shrink-0 text-muted-foreground/70 transition-transform group-hover/folder:text-foreground", !open && "-rotate-90")} />
        <span className="ms-auto flex shrink-0 items-center gap-2.5 text-xs text-muted-foreground tabular-nums">
          {f.taskCount > 0 && (
            <Hint label={`${f.doneCount} von ${f.taskCount} Aufgaben erledigt`}>
              <span className="inline-flex">
                <ProgressCount done={f.doneCount} total={f.taskCount} lineClassName="w-8 sm:w-14" />
              </span>
            </Hint>
          )}
          {f.thoughts > 0 && <span>{f.thoughts} {f.thoughts === 1 ? "Gedanke" : "Gedanken"}</span>}
          {!f.taskCount && !f.thoughts && "leer"}
        </span>
      </div>

      {open ? (
        <>
          {rows.map((r) => (
            <div key={r.parent} className="-mx-1 flex min-w-0 items-center gap-1 overflow-x-auto px-1 py-0.5 [scrollbar-width:none]">
              <FolderChip label="Alle" active={r.active === null} onClick={() => setPicked(r.parent === topic.id ? null : r.parent)} />
              {r.items.map((c) => (
                <FolderChip key={c.topic.id} f={c} active={r.active === c.topic.id} onClick={() => setPicked(r.active === c.topic.id ? (r.parent === topic.id ? null : r.parent) : c.topic.id)} />
              ))}
            </div>
          ))}
          {shown.length > 0 ? (
            <div className={GROUP}>
              <EntrySection entries={shown} groupTopicId={focusId} />
            </div>
          ) : (
            <div className="flex h-11 items-center justify-center rounded-xl border border-dashed border-border/70 text-xs text-muted-foreground">
              Leer. Einträge hierher ziehen.
            </div>
          )}
        </>
      ) : (
        f.sub.length > 0 && (
          <button
            onClick={() => toggleFolder(topic.id)}
            className="flex min-w-0 cursor-pointer items-center gap-1.5 overflow-hidden rounded-xl border border-border/60 bg-card/40 px-3 py-2 text-left shadow-xs/5 hover:bg-accent/40 sm:px-4"
          >
            {preview.map((e) => (
              <span key={e.id} className="flex min-w-0 shrink items-center gap-1.5 rounded-md bg-muted/60 px-2 py-0.5 text-xs text-foreground/80">
                {e.kind === "gedanke" ? (
                  <LightbulbIcon className="size-3 shrink-0 text-muted-foreground" />
                ) : e.urgent || e.priority > 0 ? (
                  <PriorityIcon priority={e.urgent ? 4 : e.priority} className="size-3 shrink-0" />
                ) : (
                  <CircleIcon className="size-3 shrink-0 text-muted-foreground" />
                )}
                <span className="truncate">{e.title}</span>
              </span>
            ))}
            {f.sub.length > preview.length && <span className="shrink-0 ps-0.5 text-xs text-muted-foreground tabular-nums">+{f.sub.length - preview.length}</span>}
            {f.children.length > 0 && (
              <span className="ms-auto flex shrink-0 items-center gap-1 ps-2 text-xs text-muted-foreground">
                <FolderIcon className="size-3" />
                {f.children.length}
              </span>
            )}
          </button>
        )
      )}
    </section>
  );
}

/** A subfolder's icon in its theme color. */
function TopicChipIcon({ topic, open }: { topic: Topic; open: boolean }) {
  const d = derived(useStore((s) => s.data));
  return <TopicIcon topic={topic} open={open} className={TOPIC_ICON_TINT} style={hueStyle(topicHue(topicPath(d.idx, topic.id)[0]?.id ?? topic.id))} />;
}

/** Subfolder filter chip: click filters the section, right-click opens the topic menu, entries can be dropped on it. */
function FolderChip({ f, label, active, onClick }: { f?: FolderInfo; label?: string; active: boolean; onClick: () => void }) {
  const ctx = useContextMenu({ rightClick: true });
  const drop = useEntryDrop((id) => f && moveEntry(id, f.topic.id));
  const count = f ? f.sub.length : null;
  return (
    <>
      <Button
        size="xs"
        variant={active ? "secondary" : "ghost-muted"}
        className={cn("shrink-0", active && "ring-1 ring-border", drop.over && "bg-primary/8 ring-1 ring-primary")}
        onClick={onClick}
        onContextMenu={f ? ctx.onContextMenu : undefined}
        {...(f ? drop.props : {})}
      >
        {f && <TopicChipIcon topic={f.topic} open={active} />}
        {f ? f.topic.name : label}
        {f?.urgent && <PriorityIcon priority={4} className="size-3" />}
        {count !== null && <span className="tabular-nums opacity-60">{count}</span>}
        {f && f.children.length > 0 && <ChevronRightIcon className={cn("opacity-50 transition-transform", active && "rotate-90")} />}
      </Button>
      {f && <TopicMenu topicId={f.topic.id} ctx={ctx} trigger={false} />}
    </>
  );
}

function EntrySection({ entries, groupTopicId, archiveView }: { entries: Entry[]; groupTopicId: string | null; archiveView?: boolean }) {
  const taskSort = useStore((s) => s.ui.taskSort);
  const thoughtSort = useStore((s) => s.ui.thoughtSort);
  const tasks = sortTasks(entries.filter((e) => e.kind === "aufgabe" && !e.done), taskSort);
  const doneTasks = entries.filter((e) => e.kind === "aufgabe" && e.done);
  const thoughts = sortThoughts(entries.filter((e) => e.kind === "gedanke"), thoughtSort);
  if (!entries.length) return null;
  return (
    <div className="*:not-first:border-t *:not-first:border-border/50">
      <SortableList items={tasks.filter((e) => e.urgent)} enabled={taskSort === "custom" && !archiveView} groupTopicId={groupTopicId} archiveView={archiveView} />
      <SortableList items={tasks.filter((e) => !e.urgent)} enabled={taskSort === "custom" && !archiveView} groupTopicId={groupTopicId} archiveView={archiveView} />
      <SortableList items={thoughts} enabled={thoughtSort === "custom" && !archiveView} groupTopicId={groupTopicId} archiveView={archiveView} />
      {doneTasks.map((e) => (
        <EntryRow key={e.id} entry={e} groupTopicId={groupTopicId} archiveView={archiveView} />
      ))}
    </div>
  );
}

const MR = "application/x-mp-reorder";

function SortableList({ items, enabled, groupTopicId, archiveView }: { items: Entry[]; enabled: boolean; groupTopicId: string | null; archiveView?: boolean }) {
  const [drag, setDrag] = useState<string | null>(null);
  const [over, setOver] = useState<{ id: string; pos: "before" | "after" } | null>(null);
  const ids = items.map((e) => e.id);
  const reset = () => (setDrag(null), setOver(null));
  if (!items.length) return null;
  return (
    <div className="*:not-first:border-t *:not-first:border-border/50">
      {items.map((e) => (
        <EntryRow
          key={e.id}
          entry={e}
          groupTopicId={groupTopicId}
          archiveView={archiveView}
          sortable={enabled}
          dropIndicator={over?.id === e.id && drag && drag !== e.id ? over.pos : null}
          onDragStartRow={(ev) => {
            ev.dataTransfer.setData(MR, e.id);
            ev.dataTransfer.setData("application/x-mp-entry", e.id);
            ev.dataTransfer.effectAllowed = "move";
            setDrag(e.id);
          }}
          onDragOverRow={
            enabled
              ? (ev) => {
                  if (!drag || !ids.includes(drag)) return;
                  ev.preventDefault();
                  const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
                  setOver({ id: e.id, pos: ev.clientY < r.top + r.height / 2 ? "before" : "after" });
                }
              : undefined
          }
          onDropRow={
            enabled
              ? (ev) => {
                  const id = ev.dataTransfer.getData(MR);
                  if (!id || !ids.includes(id) || !over) return reset();
                  ev.preventDefault();
                  const next = ids.filter((x) => x !== id);
                  next.splice(next.indexOf(over.id) + (over.pos === "after" ? 1 : 0), 0, id);
                  reorderEntries(next);
                  reset();
                }
              : undefined
          }
        />
      ))}
    </div>
  );
}

function DoneSection({ done, groupTopicId = null }: { done: Entry[]; groupTopicId?: string | null }) {
  const open = useStore((s) => s.ui.doneOpen);
  if (!done.length) return null;
  const sorted = [...done].sort((a, b) => (b.doneAt ?? 0) - (a.doneAt ?? 0));
  return (
    <div className="flex flex-col gap-1.5">
      <div className={SECTION_LABEL}>
        <button className="inline-flex cursor-pointer items-center gap-1.5 hover:text-foreground" onClick={() => setUi({ doneOpen: !open })}>
          <ChevronDownIcon className={cn("size-3.5 transition-transform", !open && "-rotate-90")} />
          Erledigt
          <span className="tabular-nums">{done.length}</span>
        </button>
        <Hint label="Alle erledigten Aufgaben der Ansicht archivieren">
          <Button size="micro" variant="ghost-muted" className="ms-auto" onClick={() => archiveEntries(done.map((e) => e.id), `${done.length} erledigte Aufgaben archiviert`)}>
            <ArchiveIcon /> Archivieren
          </Button>
        </Hint>
      </div>
      {open && (
        <div className={GROUP}>
          {sorted.map((e) => (
            <EntryRow key={e.id} entry={e} groupTopicId={groupTopicId} />
          ))}
        </div>
      )}
    </div>
  );
}

/* ---------------- trash ---------------- */

function TrashList() {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const items = [...data.trash].sort((a, b) => b.deletedAt - a.deletedAt);
  if (!items.length)
    return (
      <div className={cn(GROUP, "flex flex-col items-center gap-1 px-6 py-12 text-center")}>
        <p className="text-sm font-medium">Der Papierkorb ist leer</p>
        <p className="text-xs text-muted-foreground">Gelöschtes bleibt hier {TRASH_DAYS} Tage.</p>
      </div>
    );
  return (
    <section className="flex flex-col gap-2.5">
      <p className="px-1 text-xs text-muted-foreground">Elemente werden nach {TRASH_DAYS} Tagen automatisch endgültig gelöscht.</p>
      <div className={GROUP}>
        {items.map((it) => {
          const left = Math.max(0, TRASH_DAYS - Math.floor((Date.now() - it.deletedAt) / DAY));
          const title = it.type === "topic" ? it.topic!.name : it.entry!.title;
          const where = it.type === "topic" ? (it.topic!.parentId ? pathLabel(d.idx, it.topic!.parentId) : "oberste Ebene") : pathLabel(d.idx, it.entry!.topicId);
          return (
            <div key={it.id} className="flex items-center gap-3 px-3 py-2.5 sm:px-4">
              {it.type === "topic" ? <FolderIcon className="size-4 shrink-0 text-muted-foreground" /> : <LightbulbIcon className="size-4 shrink-0 text-muted-foreground" />}
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-medium">{title}</div>
                <div className="truncate text-xs text-muted-foreground">
                  {it.type === "topic" ? "Thema" : it.entry!.kind === "aufgabe" ? "Aufgabe" : "Gedanke"} aus {where}, gelöscht {formatDate(it.deletedAt)}, noch {left} T.
                </div>
              </div>
              <Button size="xs" variant="outline" onClick={() => restoreTrash(it.id)}>
                <ArchiveRestoreIcon /> Wiederherstellen
              </Button>
              <Button size="xs" variant="ghost-destructive" onClick={() => purgeTrash(it.id)}>
                <Trash2Icon /> Endgültig löschen
              </Button>
            </div>
          );
        })}
      </div>
    </section>
  );
}
