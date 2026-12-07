// Icon picker for topics: search over all Lucide icons (German or English words), quick picks when the search is empty.
import { SearchIcon } from "lucide-react";
import { useDeferredValue, useMemo, useState } from "react";
import { cn } from "../lib/cn";
import { Spinner } from "./db/spinner";
import { normalizeIconKey, resolveIcon, TOPIC_ICON_LABELS, TOPIC_ICONS, useIconCatalog } from "./TopicIcon";

/** Rendering all ~1700 icons at once is fine, but a capped list keeps typing snappy. */
const MAX_RESULTS = 400;

export function IconPicker({
  value,
  onPick,
  autoFocus,
  className,
  listClassName,
}: {
  /** Stored icon key (null = folder). */
  value: string | null | undefined;
  /** Picked Lucide name; null for the default folder. */
  onPick: (key: string | null) => void;
  autoFocus?: boolean;
  className?: string;
  /** Size of the scroll area, e.g. "max-h-80". */
  listClassName?: string;
}) {
  const catalog = useIconCatalog();
  const [q, setQ] = useState("");
  const query = useDeferredValue(q.trim());
  const current = normalizeIconKey(value);
  const results = useMemo(() => (catalog && query ? catalog.searchIcons(query, TOPIC_ICON_LABELS) : null), [catalog, query]);
  const pick = (key: string) => onPick(key === "folder" ? null : key);

  const cell = (key: string) => {
    const I = resolveIcon(key, catalog);
    if (!I) return null;
    const label = TOPIC_ICON_LABELS[key] ?? key;
    return (
      <button
        key={key}
        type="button"
        title={label}
        aria-label={label}
        aria-pressed={current === key}
        onClick={() => pick(key)}
        className={cn(
          "grid aspect-square cursor-pointer place-items-center rounded-lg border border-transparent text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring",
          current === key && "border-border bg-accent text-foreground shadow-xs/5",
        )}
      >
        <I className="size-4" />
      </button>
    );
  };
  const grid = "grid grid-cols-[repeat(auto-fill,minmax(2rem,1fr))] gap-0.5";
  const heading = "px-1 pt-2 pb-1 text-xs font-medium text-muted-foreground";

  return (
    <div className={cn("flex flex-col", className)}>
      <div className="flex h-9 items-center gap-2 border-b px-3">
        <SearchIcon className="size-4 shrink-0 text-muted-foreground/80" />
        <input
          autoFocus={autoFocus}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              if (results?.[0]) pick(results[0]);
            }
          }}
          placeholder="Icon suchen, z. B. Auto, Geld …"
          className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground"
        />
        {catalog && query && <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{results?.length ?? 0}</span>}
      </div>
      <div className={cn("overflow-y-auto p-1.5", listClassName ?? "max-h-80")}>
        {query ? (
          !catalog ? (
            <div className="grid place-items-center py-6">
              <Spinner className="size-4" />
            </div>
          ) : results && results.length ? (
            <>
              <div className={grid}>{results.slice(0, MAX_RESULTS).map(cell)}</div>
              {results.length > MAX_RESULTS && <p className="px-1 pt-2 text-xs text-muted-foreground">Weitere Treffer – Suche verfeinern.</p>}
            </>
          ) : (
            <p className="px-2 py-6 text-center text-sm text-muted-foreground">Kein Icon für „{query}“.</p>
          )
        ) : (
          <>
            <div className={heading}>Häufig</div>
            <div className={grid}>{Object.keys(TOPIC_ICONS).map(cell)}</div>
            {current !== "folder" && !TOPIC_ICONS[current] && (
              <>
                <div className={heading}>Aktuell</div>
                <div className={grid}>{cell(current)}</div>
              </>
            )}
            <div className={heading}>Alle Icons</div>
            {catalog ? (
              <div className={grid}>{catalog.ICON_NAMES.map(cell)}</div>
            ) : (
              <div className="grid place-items-center py-6">
                <Spinner className="size-4" />
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
