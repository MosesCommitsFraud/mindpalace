import { useMemo, useState } from "react";
import { CheckIcon, FolderIcon, InboxIcon, SearchIcon } from "lucide-react";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { pathLabel } from "../lib/model";
import { useStore } from "../lib/store";

const ITEM =
  "flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-left text-sm text-foreground outline-none hover:bg-accent focus-visible:bg-accent sm:min-h-7 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-muted-foreground";

/** Searchable list of topic paths, styled like DevBench's MenuSearchInput + items. */
export function TopicPickerList({
  onPick,
  current,
  exclude,
  allowRoot,
  rootLabel = "Oberste Ebene",
}: {
  onPick: (id: string | null) => void;
  current?: string | null;
  exclude?: string;
  allowRoot?: boolean;
  rootLabel?: string;
}) {
  const data = useStore((s) => s.data);
  const d = derived(data);
  const [q, setQ] = useState("");
  const items = useMemo(() => {
    const excludedPrefix = exclude ? pathLabel(d.idx, exclude) : null;
    return data.topics
      .filter((t) => !d.archivedTopic(t.id))
      .map((t) => ({ id: t.id, label: pathLabel(d.idx, t.id) }))
      .filter((t) => !excludedPrefix || (t.id !== exclude && !t.label.startsWith(excludedPrefix + " ›")))
      .filter((t) => !q || t.label.toLowerCase().includes(q.toLowerCase()))
      .sort((a, b) => a.label.localeCompare(b.label, "de"));
  }, [data, d, q, exclude]);
  return (
    <div className="flex flex-col">
      <div className="flex h-9 items-center gap-2 border-b px-3">
        <SearchIcon className="size-4 shrink-0 text-muted-foreground/80" />
        <input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder="Thema suchen …" className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground" />
      </div>
      <div className="max-h-80 overflow-y-auto p-1">
        <button className={ITEM} onClick={() => onPick(null)}>
          <InboxIcon />
          <span className="flex-1 truncate">{allowRoot ? rootLabel : "Unsortiert"}</span>
          {!allowRoot && current === null && <CheckIcon className="text-foreground!" />}
        </button>
        {items.map((t) => (
          <button key={t.id} className={cn(ITEM, current === t.id && "font-medium")} onClick={() => onPick(t.id)} title={t.label}>
            <FolderIcon />
            <span className="flex-1 truncate">{t.label}</span>
            {current === t.id && <CheckIcon className="text-foreground!" />}
          </button>
        ))}
        {!items.length && <p className="px-2 py-4 text-center text-xs text-muted-foreground">Keine Themen gefunden</p>}
      </div>
    </div>
  );
}
