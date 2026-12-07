import { useState } from "react";
import { CheckIcon, ChevronDownIcon, CopyIcon, ListFilterIcon, MoreHorizontalIcon, PencilIcon, PlusIcon, UsersRoundIcon } from "lucide-react";
import { addAssignee, setAssigneeInfo } from "../lib/actions";
import { AssigneeAvatar, AssigneeEditor } from "./Assignee";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { cn } from "../lib/cn";
import { copyTasks, openTasksOf, peopleCodes, type PersonBlock } from "../lib/exportTasks";
import { showToast, useStore } from "../lib/store";
import { select } from "../lib/view";
import { Button } from "./db/button";
import { Menu, MenuItem, MenuPopup, MenuSeparator, MenuTrigger, useContextMenu } from "./db/menu";
import { EntryRow } from "./EntryRow";
import { Hint } from "./Hint";
import { GROUP } from "./styles";

/** Copy button with a short "Kopiert" confirmation. */
export function CopyTasksButton({ blocks, label = "Kopieren", size = "xs" }: { blocks: PersonBlock[]; label?: string; size?: "xs" | "sm" }) {
  const data = useStore((s) => s.data);
  const [copied, setCopied] = useState(false);
  const count = blocks.reduce((n, b) => n + b.tasks.length, 0);
  return (
    <Hint label="Als Liste in die Zwischenablage – zum Einfügen in Teams oder E-Mail">
      <Button
        size={size}
        variant="outline"
        disabled={!count}
        onClick={async () => {
          const n = await copyTasks(data, blocks);
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1600);
          showToast(`${n} ${n === 1 ? "Aufgabe" : "Aufgaben"} kopiert`);
        }}
      >
        {copied ? <CheckIcon /> : <CopyIcon />}
        {copied ? "Kopiert" : label}
      </Button>
    </Hint>
  );
}

export function PeopleView() {
  const data = useStore((s) => s.data);
  const codes = peopleCodes(data);
  const blocks: PersonBlock[] = codes.map((code) => ({ code, tasks: openTasksOf(data, code) }));
  const unassigned: PersonBlock = { code: null, tasks: openTasksOf(data, null) };
  const [adding, setAdding] = useState(false);
  const [value, setValue] = useState("");

  const submit = () => {
    // "MH Max Huber" = code plus full name in one go.
    const [code, ...rest] = value.trim().replace(/^@/, "").split(/\s+/);
    if (code) {
      addAssignee(code);
      if (rest.length) setAssigneeInfo(code.toUpperCase(), rest.join(" "), []);
    }
    setValue("");
    setAdding(false);
  };

  return (
    <div className="flex flex-col gap-6">
      <div className="flex min-h-9 items-center gap-2.5">
        <span className="flex size-8 shrink-0 items-center justify-center rounded-lg border border-border/60 bg-card text-muted-foreground shadow-xs/5 [&_svg]:size-4">
          <UsersRoundIcon />
        </span>
        <h1 className="min-w-0 truncate text-xl font-semibold tracking-tight text-foreground">Bearbeiter</h1>
        <div className="ms-auto flex shrink-0 items-center gap-1">
          <CopyTasksButton blocks={blocks} label="Alle kopieren" size="sm" />
          <Button size="sm" variant="ghost-muted" onClick={() => setAdding(true)}>
            <PlusIcon />
            Bearbeiter
          </Button>
        </div>
      </div>

      {adding && (
        <div className={cn(GROUP, "flex items-center gap-2 px-3 py-2")}>
          <input
            autoFocus
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submit();
              if (e.key === "Escape") (setValue(""), setAdding(false));
            }}
            onBlur={submit}
            placeholder="Kürzel und Name, z. B. MH Max Huber – Enter zum Anlegen"
            className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground"
          />
        </div>
      )}

      {!codes.length && !adding && (
        <div className={cn(GROUP, "flex flex-col items-center gap-1 px-6 py-12 text-center")}>
          <p className="text-sm font-medium text-foreground">Noch keine Bearbeiter</p>
          <p className="text-xs text-muted-foreground">Lege Kürzel mit Namen an, um Aufgaben zuzuteilen – dann reicht in Notizen auch „Max muss …“ statt @MH.</p>
        </div>
      )}

      {/* Wide windows: people side by side instead of one narrow column with empty space beside it. */}
      {(blocks.length > 0 || unassigned.tasks.length > 0) && (
        <div className="@container">
          <div className="grid items-start gap-x-6 gap-y-6 @3xl:grid-cols-2 @7xl:grid-cols-3">
            {blocks.map((b) => (
              <PersonCard key={b.code} block={b} managed={data.assignees.includes(b.code!)} />
            ))}
            {unassigned.tasks.length > 0 && <PersonCard block={unassigned} managed={false} defaultOpen={false} />}
          </div>
        </div>
      )}
    </div>
  );
}

function PersonCard({ block, managed, defaultOpen = true }: { block: PersonBlock; managed: boolean; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen);
  const [editOpen, setEditOpen] = useState(false);
  const ctx = useContextMenu();
  const { code, tasks } = block;
  const fullName = useStore((s) => (code ? s.data.assigneeInfo?.[code]?.name : undefined));
  const urgent = tasks.filter((e) => e.urgent).length;
  return (
    <section className="flex min-w-0 flex-col gap-1.5">
      <div className="flex h-8 items-center gap-2 px-1" onContextMenu={code ? ctx.onContextMenu : undefined}>
        <button className="inline-flex min-w-0 cursor-pointer items-center gap-1.5 rounded-sm text-sm font-semibold text-foreground outline-none" onClick={() => setOpen(!open)}>
          <ChevronDownIcon className={cn("size-3.5 shrink-0 text-muted-foreground transition-transform", !open && "-rotate-90")} />
          {code && <AssigneeAvatar code={code} />}
          <span className="truncate">{code ?? "Ohne Bearbeiter"}</span>
          {fullName && <span className="truncate font-normal text-muted-foreground">{fullName}</span>}
        </button>
        <span className="text-xs tabular-nums text-muted-foreground">
          {tasks.length ? `${tasks.length} offen` : "keine offenen Aufgaben"}
          {urgent > 0 && `, ${urgent} dringend`}
        </span>
        <div className="ms-auto flex items-center gap-1">
          <CopyTasksButton blocks={[block]} />
          {code && (
            <Menu {...ctx.menu}>
              <MenuTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label={`${code} – mehr`} />}>
                <MoreHorizontalIcon />
              </MenuTrigger>
              <MenuPopup align="end" className="min-w-56" {...ctx.popup}>
                <MenuItem onClick={() => select({ type: "assignee", code })}>
                  <ListFilterIcon />
                  Alle Aufgaben von {code} öffnen
                </MenuItem>
                <MenuSeparator />
                <MenuItem onClick={() => setEditOpen(true)}>
                  <PencilIcon />
                  {managed ? "Bearbeiten: Name, Farbe, löschen …" : "Kürzel bearbeiten …"}
                </MenuItem>
              </MenuPopup>
            </Menu>
          )}
          {code && (
            <Popover open={editOpen} onOpenChange={setEditOpen}>
              <Hint label={`${code} bearbeiten: Name, Farbe, löschen`}>
                <PopoverTrigger render={<Button size="icon-xs" variant="ghost-muted" aria-label={`${code} bearbeiten`} />}>
                  <PencilIcon />
                </PopoverTrigger>
              </Hint>
              <PopoverPopup align="end" padding="none" className="p-0">
                <AssigneeEditor code={code} onDone={() => setEditOpen(false)} />
              </PopoverPopup>
            </Popover>
          )}
        </div>
      </div>
      {open && tasks.length > 0 && (
        <div className={GROUP}>
          {tasks.map((e) => (
            <EntryRow key={e.id} entry={e} groupTopicId={null} />
          ))}
        </div>
      )}
    </section>
  );
}
