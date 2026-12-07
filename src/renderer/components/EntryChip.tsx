import { useMemo, useState } from "react";
import { CircleCheckIcon, CircleIcon, LightbulbIcon, SearchIcon, XIcon } from "lucide-react";
import type { Entry } from "../../shared/api";
import { jumpToEntry } from "../lib/actions";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { pathLabel } from "../lib/model";
import { Bm25, entryTokens, tokenize } from "../lib/search";
import { useStore } from "../lib/store";
import { Hint } from "./Hint";

function KindIcon({ e }: { e: Entry }) {
  if (e.kind === "gedanke") return <LightbulbIcon />;
  return e.done ? <CircleCheckIcon /> : <CircleIcon />;
}

/**
 * Inline entry reference in DevBench's ContextChip look (citation kind): icon + label in the
 * accent ink, underline on hover. Click jumps to the entry in the list.
 */
export function EntryCitationChip({ id, onJump, className }: { id: string; onJump?: () => void; className?: string }) {
  const e = useStore((s) => s.data.entries.find((x) => x.id === id));
  const topics = useStore((s) => s.data);
  if (!e)
    return (
      <span data-slot="context-chip" className={cn("inline-flex items-center gap-[0.2em] rounded-sm font-medium text-muted-foreground line-through", className)}>
        gelöschter Eintrag
      </span>
    );
  const path = pathLabel(derived(topics).idx, e.topicId);
  return (
    <Hint label={`${e.kind === "aufgabe" ? "Aufgabe" : "Gedanke"} in ${path}`}>
      <button
        type="button"
        data-slot="context-chip"
        onClick={() => jumpToEntry(id) && onJump?.()}
        className={cn(
          "group/chip inline-flex max-w-[min(22rem,100%)] cursor-pointer items-center gap-[0.2em] rounded-sm align-baseline font-medium leading-[normal] text-info-foreground outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-current [&_svg]:block [&_svg]:size-[1em] [&_svg]:shrink-0 [&_svg]:self-center",
          className,
        )}
      >
        <KindIcon e={e} />
        <span className="block min-w-0 self-baseline overflow-x-clip text-ellipsis whitespace-nowrap underline decoration-transparent decoration-1 underline-offset-[0.2em] transition-colors group-hover/chip:decoration-current">
          {e.title}
        </span>
      </button>
    </Hint>
  );
}

/** Linked-entry chip under an entry row: small outline pill, click jumps, x unlinks. */
export function LinkChip({ entry, onUnlink }: { entry: Entry; onUnlink?: () => void }) {
  return (
    <span className="group/link inline-flex h-5 max-w-64 items-center gap-1 rounded-sm border border-border/70 bg-background ps-1.5 pe-0.5 text-2xs text-muted-foreground dark:bg-input/32 [&_svg]:size-3 [&_svg]:shrink-0">
      <button type="button" className="inline-flex min-w-0 cursor-pointer items-center gap-1 hover:text-foreground" onClick={() => jumpToEntry(entry.id)}>
        <KindIcon e={entry} />
        <span className="truncate">{entry.title}</span>
      </button>
      {onUnlink && (
        <button type="button" aria-label="Verknüpfung entfernen" className="grid size-4 cursor-pointer place-items-center rounded-sm opacity-0 group-hover/link:opacity-100 hover:bg-accent" onClick={onUnlink}>
          <XIcon />
        </button>
      )}
    </span>
  );
}

const ITEM =
  "flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-left text-sm text-foreground outline-none hover:bg-accent focus-visible:bg-accent sm:min-h-7 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-muted-foreground";

/** Searchable entry list (TopicPickerList look) for "Verknüpfen …". */
export function EntryPickerList({ onPick, exclude }: { onPick: (id: string) => void; exclude: string[] }) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const [q, setQ] = useState("");
  const pool = useMemo(() => d.active.filter((e) => !exclude.includes(e.id)), [d, exclude]);
  const bm = useMemo(() => new Bm25(pool.map((e) => ({ id: e.id, tokens: entryTokens(e, d.idx) }))), [pool, d]);
  const items = useMemo(() => {
    if (!q.trim()) return [...pool].sort((a, b) => b.updatedAt - a.updatedAt).slice(0, 40);
    const byId = new Map(pool.map((e) => [e.id, e]));
    const ranked = bm.search(tokenize(q), 40).map((r) => byId.get(r.id)!);
    const plain = pool.filter((e) => e.title.toLowerCase().includes(q.toLowerCase()) && !ranked.includes(e));
    return [...ranked, ...plain].slice(0, 40);
  }, [q, pool, bm]);
  return (
    <div className="flex flex-col">
      <div className="flex h-9 items-center gap-2 border-b px-3">
        <SearchIcon className="size-4 shrink-0 text-muted-foreground/80" />
        <input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder="Eintrag suchen …" className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground" />
      </div>
      <div className="max-h-80 overflow-y-auto p-1">
        {items.map((e) => (
          <button key={e.id} className={ITEM} onClick={() => onPick(e.id)}>
            <KindIcon e={e} />
            <span className="min-w-0 flex-1 truncate">{e.title}</span>
            <span className="max-w-32 shrink-0 truncate text-xs text-muted-foreground">{pathLabel(d.idx, e.topicId)}</span>
          </button>
        ))}
        {!items.length && <p className="px-2 py-4 text-center text-xs text-muted-foreground">Keine Einträge gefunden</p>}
      </div>
    </div>
  );
}
