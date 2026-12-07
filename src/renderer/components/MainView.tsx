import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  ArchiveIcon,
  ArchiveRestoreIcon,
  CalendarClockIcon,
  CheckCircle2Icon,
  ChevronDownIcon,
  ChevronsDownUpIcon,
  ChevronsUpDownIcon,
  CircleDotIcon,
  FileTextIcon,
  FlameIcon,
  FolderIcon,
  FolderInputIcon,
  InboxIcon,
  LayersIcon,
  LightbulbIcon,
  ListTreeIcon,
  MoreHorizontalIcon,
  PencilIcon,
  RefreshCwIcon,
  SearchIcon,
  SparklesIcon,
  Trash2Icon,
  UserRoundIcon,
  XIcon,
} from "lucide-react";
import type { Entry, MindpalaceData } from "../../shared/api";
import {
  adoptAssignees,
  adoptableAssignees,
  archiveEntries,
  archiveTopic,
  dismissAssigneeAdoption,
  emptyTrash,
  folderHasOpenTasks,
  folderOnlyArchived,
  moveTopic,
  purgeTrash,
  renameTopic,
  reorderEntries,
  restoreTrash,
  setTopicDefaultAssignee,
  setTopicSummary,
  snoozeStaleHint,
  trashTopic,
  unarchiveTopic,
} from "../lib/actions";
import { buildStructurePrompt, buildSummaryPrompt, isLongThought, runAi, STRUCTURE_SCHEMA, SUMMARY_SCHEMA } from "../lib/ai";
import { cn } from "../lib/cn";
import { applyFilters, baseEntries, derived, isStale, stats, type Derived } from "../lib/derive";
import {
  DAY,
  formatDate,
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
import { Capture } from "./Capture";
import { Button } from "./db/button";
import { Menu, MenuGroupLabel, MenuItem, MenuPopup, MenuSeparator, MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger } from "./db/menu";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { Spinner } from "./db/spinner";
import { ToggleGroup, ToggleGroupItem } from "./db/toggle-group";
import { AssigneePill, Bullet, EntryRow } from "./EntryRow";
import { Hint } from "./Hint";
import { SaveState } from "./SidebarFooter";
import { SimpleSelect } from "./SimpleSelect";
import { DETAILS_CARD, DETAILS_ICON, DETAILS_ROW, GROUP, SECTION_LABEL } from "./styles";
import { TopicPickerList } from "./TopicPicker";

const TWO_COL = 1040;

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
  const showCapture = v.sel.type !== "trash" && v.sel.type !== "archive";

  return (
    <main ref={ref} className="flex min-w-0 flex-1 flex-col bg-background">
      <TopBar sel={v.sel} d={d} search={v.search} />
      <div className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
        <div className={cn("flex w-full gap-8 px-5 pt-4 pb-16 sm:px-6", twoCol ? "items-start" : "flex-col")}>
          <div className={cn("flex min-w-0 flex-1 flex-col gap-6", twoCol ? "max-w-5xl" : "max-w-4xl")}>
            <PageHeader sel={v.sel} d={d} search={v.search} />
            {!twoCol && showCapture && <Capture />}
            {!twoCol && v.sel.type !== "trash" && <DetailsCard st={st} sel={v.sel} inline />}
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
            <aside className="sticky top-4 flex w-[clamp(20rem,28%,25rem)] shrink-0 flex-col gap-4">
              {showCapture && <Capture />}
              <DetailsCard st={st} sel={v.sel} />
            </aside>
          )}
        </div>
      </div>
    </main>
  );
}

/* ---------------- top bar (DevBench ChatHeader breadcrumb) ---------------- */

function TopBar({ sel, d, search }: { sel: Selection; d: Derived; search: string }) {
  const crumbs: { label: string; onClick?: () => void }[] = [];
  if (search) crumbs.push({ label: "Suche" });
  else if (sel.type === "topic") for (const t of topicPath(d.idx, sel.id)) crumbs.push({ label: t.name, onClick: () => select({ type: "topic", id: t.id }) });
  else if (sel.type === "archive") {
    crumbs.push({ label: "Archiv", onClick: () => select({ type: "archive", topicId: null }) });
    if (sel.topicId) for (const t of topicPath(d.idx, sel.topicId)) crumbs.push({ label: t.name, onClick: () => select({ type: "archive", topicId: t.id }) });
  } else crumbs.push({ label: { all: "Alle Einträge", unsorted: "Unsortiert", trash: "Papierkorb", assignee: "Bearbeiter" }[sel.type] });
  if (sel.type === "assignee") crumbs.push({ label: sel.code });

  return (
    <header className="drag flex h-(--workspace-topbar-height) shrink-0 items-center gap-1.5 ps-5 pe-[calc(var(--workspace-native-controls-inset,0px)+148px)] text-sm">
      <span className="inline-flex shrink-0 items-center gap-1.5 text-muted-foreground">Mindpalace</span>
      {crumbs.map((c, i) => {
        const last = i === crumbs.length - 1;
        return (
          <span key={i} className="inline-flex min-w-0 items-center gap-1.5">
            <span className="text-muted-foreground/60">/</span>
            {last ? (
              <span className="truncate font-medium text-foreground">{c.label}</span>
            ) : (
              <button onClick={c.onClick} className="inline-flex min-w-0 cursor-pointer items-center rounded-sm truncate text-muted-foreground transition-colors hover:text-foreground">
                {c.label}
              </button>
            )}
          </span>
        );
      })}
      <span className="ms-auto ps-3">
        <SaveState />
      </span>
    </header>
  );
}

/* ---------------- page header ---------------- */

function PageHeader({ sel, d, search }: { sel: Selection; d: Derived; search: string }) {
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState("");
  const [summarizing, setSummarizing] = useState(false);
  const aiOn = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);
  const assignees = useStore((s) => s.data.assignees);
  const trashCount = useStore((s) => s.data.trash.length);

  const Title = ({ icon, children, extra, actions }: { icon: React.ReactNode; children: React.ReactNode; extra?: React.ReactNode; actions?: React.ReactNode }) => (
    <div className="flex min-h-9 items-center gap-2.5">
      <span className="flex size-8 shrink-0 items-center justify-center rounded-lg border border-border/60 bg-card text-muted-foreground shadow-xs/5 [&_svg]:size-4">{icon}</span>
      <h1 className="min-w-0 truncate text-xl font-semibold tracking-tight text-foreground">{children}</h1>
      {extra}
      <div className="ms-auto flex shrink-0 items-center gap-1">{actions}</div>
    </div>
  );

  if (search) return <Title icon={<SearchIcon />}>Suche: „{search}“</Title>;

  if (sel.type === "topic") {
    const t = d.idx.byId.get(sel.id);
    if (!t) return null;
    const hasOpen = folderHasOpenTasks(t.id);
    const agg = d.agg.get(t.id);
    return (
      <Title
        icon={<FolderIcon />}
        extra={
          <>
            {agg && agg.urgent > 0 && <span className="size-2 shrink-0 rounded-full bg-destructive" title={`${agg.urgent} dringend`} />}
            {t.defaultAssignee && <AssigneePill code={t.defaultAssignee} />}
          </>
        }
        actions={
          <>
            {aiOn && (
              <Button
                size="sm"
                variant="outline"
                disabled={summarizing}
                onClick={async () => {
                  setSummarizing(true);
                  await summarize(t.id);
                  setSummarizing(false);
                }}
              >
                {summarizing ? <Spinner className="size-3.5" /> : <SparklesIcon />} {summarizing ? "Fasse zusammen …" : "Zusammenfassen"}
              </Button>
            )}
            <TopicMenu topicId={t.id} hasOpen={hasOpen} current={t.defaultAssignee} assignees={assignees} onRename={() => (setName(t.name), setRenaming(true))} />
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
  if (sel.type === "assignee") return <Title icon={<UserRoundIcon />}>Aufgaben von {sel.code}</Title>;
  if (sel.type === "unsorted") return <Title icon={<InboxIcon />}>Unsortiert</Title>;
  return <Title icon={<LayersIcon />}>Alle Einträge</Title>;
}

function TopicMenu({ topicId, hasOpen, current, assignees, onRename }: { topicId: string; hasOpen: boolean; current: string | null; assignees: string[]; onRename: () => void }) {
  const [moveOpen, setMoveOpen] = useState(false);
  return (
    <>
      <Menu>
        <MenuTrigger render={<Button size="icon-sm" variant="ghost-muted" aria-label="Thema" />}>
          <MoreHorizontalIcon />
        </MenuTrigger>
        <MenuPopup align="end" className="min-w-56">
          <MenuItem onClick={onRename}>
            <PencilIcon />
            Umbenennen
          </MenuItem>
          <MenuItem onClick={() => setMoveOpen(true)}>
            <FolderInputIcon />
            Liegt in …
          </MenuItem>
          <MenuSub>
            <MenuSubTrigger>
              <UserRoundIcon />
              Standard-Bearbeiter
              <span className="ms-auto text-xs text-muted-foreground">{current ?? "–"}</span>
            </MenuSubTrigger>
            <MenuSubPopup>
              <MenuGroupLabel>Neue Aufgaben bekommen</MenuGroupLabel>
              {assignees.map((a) => (
                <MenuItem key={a} onClick={() => setTopicDefaultAssignee(topicId, a)}>
                  {a}
                </MenuItem>
              ))}
              <MenuSeparator />
              <MenuItem onClick={() => setTopicDefaultAssignee(topicId, null)}>Keinen</MenuItem>
            </MenuSubPopup>
          </MenuSub>
          <MenuSeparator />
          <MenuItem onClick={() => archiveTopic(topicId)}>
            <ArchiveIcon />
            {hasOpen ? "Gedanken & Erledigtes archivieren" : "Ordner archivieren"}
          </MenuItem>
          <MenuItem variant="destructive" onClick={() => trashTopic(topicId)}>
            <Trash2Icon />
            In den Papierkorb
          </MenuItem>
        </MenuPopup>
      </Menu>
      <Popover open={moveOpen} onOpenChange={setMoveOpen}>
        <PopoverTrigger render={<span className="pointer-events-none -ms-8 size-0" />} />
        <PopoverPopup align="end" className="w-72 p-0">
          <TopicPickerList
            allowRoot
            exclude={topicId}
            onPick={(id) => {
              moveTopic(topicId, id);
              setMoveOpen(false);
            }}
          />
        </PopoverPopup>
      </Popover>
    </>
  );
}

async function summarize(topicId: string) {
  try {
    const res = await runAi<{ summary: string; thoughts: string[]; nextSteps: string[] }>("summarize", buildSummaryPrompt(getState().data, topicId), SUMMARY_SCHEMA);
    const text = ["Kern", res.summary.trim(), "", "Wichtigste Gedanken", ...res.thoughts.map((s) => `- ${s}`), "", "Offen & nächste Schritte", ...res.nextSteps.map((s) => `- ${s}`)].join("\n");
    setTopicSummary(topicId, text);
    setUi((ui) => ({ groupOpen: { ...ui.groupOpen, [`sum:${topicId}`]: true } }));
  } catch (err) {
    showToast(`Zusammenfassung fehlgeschlagen: ${(err as Error).message}`);
  }
}

/* ---------------- details card (DevBench thread details panel) ---------------- */

function DetailsCard({ st, sel, inline }: { st: ReturnType<typeof stats>; sel: Selection; inline?: boolean }) {
  const rows = [
    { icon: CircleDotIcon, label: "Offene Aufgaben", value: st.open, filter: "offen" as EntryFilter },
    { icon: FlameIcon, label: "Dringend", value: st.urgent, tone: st.urgent ? "text-destructive" : "", filter: "offen" as EntryFilter },
    st.overdue
      ? { icon: CalendarClockIcon, label: "Überfällig", value: st.overdue, tone: "text-destructive", filter: "offen" as EntryFilter }
      : { icon: CalendarClockIcon, label: "Fällig in 7 Tagen", value: st.dueSoon, filter: "offen" as EntryFilter },
    { icon: LightbulbIcon, label: "Gedanken", value: st.thoughts, filter: "gedanken" as EntryFilter },
    { icon: CheckCircle2Icon, label: "Erledigt", value: st.done, filter: "erledigt" as EntryFilter },
  ];
  if (inline)
    return (
      <div className={cn(GROUP, "grid grid-cols-2 overflow-hidden *:not-first:border-t-0 sm:grid-cols-5")}>
        {rows.map((r) => (
          <button key={r.label} onClick={() => setView({ filter: r.filter })} className="flex flex-col gap-0.5 border-border/50 px-4 py-3 text-left hover:bg-accent/40 sm:not-first:border-s">
            <span className={cn("text-lg font-semibold tabular-nums", r.tone)}>{r.value}</span>
            <span className="text-xs text-muted-foreground">{r.label}</span>
          </button>
        ))}
        {sel.type === "topic" && (
          <div className="col-span-full border-t border-border/50">
            <SummaryBlock topicId={sel.id} />
          </div>
        )}
      </div>
    );
  return (
    <div className={DETAILS_CARD}>
      <div className="flex flex-col p-1.5">
        {rows.map((r) => (
          <button key={r.label} className={DETAILS_ROW} onClick={() => setView({ filter: r.filter })}>
            <r.icon className={DETAILS_ICON} />
            <span className="min-w-0 flex-1 truncate">{r.label}</span>
            <span className={cn("tabular-nums text-foreground", r.tone)}>{r.value}</span>
          </button>
        ))}
      </div>
      {sel.type === "topic" && (
        <div className="border-t border-border/65">
          <SummaryBlock topicId={sel.id} />
        </div>
      )}
    </div>
  );
}

function SummaryBlock({ topicId }: { topicId: string }) {
  const t = useStore((s) => s.data.topics.find((x) => x.id === topicId));
  const open = useStore((s) => !!s.ui.groupOpen[`sum:${topicId}`]);
  const aiOn = useStore((s) => !!s.settings?.providers[s.settings.activeProvider]?.enabled);
  const [busy, setBusy] = useState(false);
  if (!t?.summary) return null;
  const blocks = t.summary.text.split(/\n(?=Kern|Wichtigste Gedanken|Offen & nächste Schritte)/);
  return (
    <div className="p-1.5">
      <div className="flex items-center gap-1">
        <button className={cn(DETAILS_ROW, "flex-1")} onClick={() => setUi((ui) => ({ groupOpen: { ...ui.groupOpen, [`sum:${topicId}`]: !open } }))}>
          <FileTextIcon className={DETAILS_ICON} />
          <span className="min-w-0 flex-1 truncate">Zusammenfassung</span>
          <span className="text-xs font-normal text-muted-foreground">{formatDateTime(t.summary.at)}</span>
          <ChevronDownIcon className={cn(DETAILS_ICON, "transition-transform", !open && "-rotate-90")} />
        </button>
        <Menu>
          <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label="Zusammenfassung" />}>{busy ? <Spinner className="size-3" /> : <MoreHorizontalIcon />}</MenuTrigger>
          <MenuPopup align="end">
            {aiOn && (
              <MenuItem
                disabled={busy}
                onClick={async () => {
                  setBusy(true);
                  await summarize(topicId);
                  setBusy(false);
                }}
              >
                <RefreshCwIcon />
                Aktualisieren
              </MenuItem>
            )}
            <MenuItem variant="destructive" onClick={() => setTopicSummary(topicId, null)}>
              <XIcon />
              Entfernen
            </MenuItem>
          </MenuPopup>
        </Menu>
      </div>
      {open && (
        <div className="flex flex-col gap-3 px-2.5 pt-1 pb-2 text-[13px] leading-relaxed text-foreground/80 select-text">
          {blocks.map((b, i) => {
            const [head, ...rest] = b.trim().split("\n");
            const bullets = rest.filter((l) => l.startsWith("- ")).map((l) => l.slice(2));
            const prose = rest.filter((l) => l.trim() && !l.startsWith("- ")).join(" ");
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
  if (search || sel.type === "archive") return null;

  const key = sel.type === "topic" ? sel.id : sel.type;
  const snoozed = (data.snoozedStaleHint[key] ?? 0) > Date.now();
  const stale = base.filter((e) => isStale(e, staleDays));
  const longs = base.filter(isLongThought);
  const adopt = data.assigneeAdoptionDismissed ? [] : adoptableAssignees(data);
  const onlyArchived = sel.type === "topic" && folderOnlyArchived(sel.id);
  if (!onlyArchived && !(stale.length && !snoozed) && !staleOnly && !(longs.length && aiOn) && !adopt.length) return null;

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
              {bulk ? <Spinner className="size-3" /> : <SparklesIcon />} Strukturieren
            </Button>
          }
        >
          {bulk ? `Strukturiere ${bulk.i} von ${bulk.n} …` : `${longs.length} ${longs.length === 1 ? "langer Gedanke" : "lange Gedanken"} als Fließtext`}
        </HintBar>
      )}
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

/* ---------------- toolbar ---------------- */

function Toolbar({ base }: { base: Entry[] }) {
  const filter = useView((v) => v.filter);
  const assignee = useView((v) => v.assignee);
  const sel = useView((v) => v.sel);
  const ui = useStore((s) => s.ui);
  const assignees = useStore((s) => s.data.assignees);
  const anyOpen = Object.entries(ui.groupOpen).some(([k, v]) => v && !k.startsWith("sum:")) || Object.values(getView().expanded).some(Boolean);
  const openCount = (code: string | null) => base.filter((e) => isOpenTask(e) && (code === "__none" ? !e.assignee : e.assignee === code)).length;
  const showAssignees = sel.type !== "assignee" && base.some((e) => e.kind === "aufgabe");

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

  return (
    <div className="sticky top-0 z-20 -mx-1 flex flex-col gap-2 bg-background/90 px-1 py-1.5 backdrop-blur-sm">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5">
        <h2 className="text-base font-semibold text-foreground">Einträge</h2>
        <Button size="xs" variant="ghost-muted" onClick={toggleAll}>
          {anyOpen ? <ChevronsDownUpIcon /> : <ChevronsUpDownIcon />} {anyOpen ? "Alle zuklappen" : "Alle aufklappen"}
        </Button>
        <div className="ms-auto flex flex-wrap items-center gap-1">
          {filter !== "gedanken" && filter !== "erledigt" && (
            <SimpleSelect
              variant="ghost"
              className="h-7 px-2 text-xs"
              ariaLabel="Aufgaben sortieren"
              value={ui.taskSort}
              onChange={(v) => setUi({ taskSort: v as TaskSort })}
              options={Object.entries(TASK_SORT_LABEL).map(([k, l]) => ({ value: k, label: `Aufgaben: ${l}` }))}
            />
          )}
          {(filter === "all" || filter === "gedanken") && (
            <SimpleSelect
              variant="ghost"
              className="h-7 px-2 text-xs"
              ariaLabel="Gedanken sortieren"
              value={ui.thoughtSort}
              onChange={(v) => setUi({ thoughtSort: v as ThoughtSort })}
              options={Object.entries(THOUGHT_SORT_LABEL).map(([k, l]) => ({ value: k, label: `Gedanken: ${l}` }))}
            />
          )}
          <ToggleGroup
            value={[filter]}
            onValueChange={(v: unknown[]) => v[0] && setView({ filter: v[0] as EntryFilter })}
          >
            {(
              [
                ["all", "Alle"],
                ["gedanken", "Gedanken"],
                ["offen", "Offen"],
                ["erledigt", "Erledigt"],
              ] as const
            ).map(([v, l]) => (
              <ToggleGroupItem key={v} value={v}>
                {l}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
        </div>
      </div>
      {showAssignees && (
        <div className="flex flex-wrap items-center gap-1">
          <span className="me-1 text-xs text-muted-foreground">Bearbeiter</span>
          {[{ code: null as string | null, label: "Alle" }, ...assignees.map((a) => ({ code: a, label: a })), { code: "__none", label: "Ohne" }].map((c) => {
            const on = assignee === c.code;
            return (
              <Button key={c.label} size="xs" variant={on ? "secondary" : "ghost-muted"} className={cn(on && "ring-1 ring-border")} onClick={() => setView({ assignee: on && c.code ? null : c.code })}>
                {c.label}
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
  return (
    <div className="flex flex-col gap-4">
      <div className={GROUP}>
        <FolderLevel topicId={rootId} entries={open} d={d} filterActive={filterActive} depth={0} ui={ui} />
      </div>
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

/** Renders a folder's direct entries followed by its subfolders as collapsible rows (drilldown). */
function FolderLevel({ topicId, entries, d, filterActive, depth, ui }: { topicId: string | null; entries: Entry[]; d: Derived; filterActive: boolean; depth: number; ui: ReturnType<typeof getState>["ui"] }) {
  const direct = entries.filter((e) => e.topicId === topicId);
  const children = (d.idx.children.get(topicId) ?? []).filter((c) => !d.archivedTopic(c.id));
  return (
    <>
      {direct.length > 0 && <EntrySection entries={direct} groupTopicId={topicId} />}
      {children.map((c) => {
        const ids = new Set([c.id, ...descendants(d, c.id)]);
        const sub = entries.filter((e) => e.topicId && ids.has(e.topicId));
        if (filterActive && !sub.length) return null;
        const open = !!ui.groupOpen[c.id];
        const openTasks = sub.filter(isOpenTask).length;
        const thoughts = sub.filter((e) => e.kind === "gedanke").length;
        const urgent = sub.some((e) => isOpenTask(e) && e.urgent);
        const subfolders = (d.idx.children.get(c.id) ?? []).filter((x) => !d.archivedTopic(x.id)).length;
        return (
          <div key={c.id}>
            <div
              className={cn("group/folder flex h-11 cursor-pointer items-center gap-2.5 px-3 hover:bg-accent/40 sm:px-4", open && "bg-muted/60")}
              
              onClick={() => setUi((u) => ({ groupOpen: { ...u.groupOpen, [c.id]: !open } }))}
            >
              <ChevronDownIcon className={cn("size-3.5 shrink-0 text-muted-foreground transition-transform", !open && "-rotate-90")} />
              <FolderIcon className="size-4 shrink-0 text-muted-foreground" />
              <button
                onClick={(e) => {
                  e.stopPropagation();
                  select({ type: "topic", id: c.id });
                }}
                className="min-w-0 cursor-pointer truncate text-sm font-medium text-foreground hover:underline hover:underline-offset-4"
              >
                {c.name}
              </button>
              {urgent && <span className="size-1.5 shrink-0 rounded-full bg-destructive" />}
              {subfolders > 0 && (
                <span className="shrink-0 rounded-sm bg-muted px-1.5 text-2xs leading-5 text-muted-foreground">
                  {subfolders} {subfolders === 1 ? "Unterordner" : "Unterordner"}
                </span>
              )}
              <span className="ms-auto shrink-0 text-xs text-muted-foreground tabular-nums">
                {[openTasks ? `${openTasks} offen` : "", thoughts ? `${thoughts} ${thoughts === 1 ? "Gedanke" : "Gedanken"}` : ""].filter(Boolean).join(" · ") || "leer"}
              </span>
            </div>
            {open && (
              <div className="relative border-t border-border/50 ps-5 *:not-first:border-t *:not-first:border-border/50">
                <span aria-hidden className="absolute inset-y-0 w-px bg-border/70" style={{ left: "1.45rem" }} />
                <FolderLevel topicId={c.id} entries={entries} d={d} filterActive={filterActive} depth={depth + 1} ui={ui} />
              </div>
            )}
          </div>
        );
      })}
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
              {it.type === "topic" ? <FolderIcon className="size-4 shrink-0 text-muted-foreground" /> : <span className="mx-[5px] size-1.5 shrink-0 rounded-full bg-muted-foreground/35" />}
              <div className="min-w-0 flex-1">
                <div className="truncate text-sm font-medium">{title}</div>
                <div className="truncate text-xs text-muted-foreground">
                  {it.type === "topic" ? "Thema" : it.entry!.kind === "aufgabe" ? "Aufgabe" : "Gedanke"} aus {where} · gelöscht {formatDate(it.deletedAt)} · noch {left} T.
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
