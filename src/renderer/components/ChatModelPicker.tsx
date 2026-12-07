// Chat composer model + effort picker, after DevBench's ComposerModelEffort / ProviderModelPicker:
// the trigger shows provider mark, model name and effort bars; the popup lists models per provider
// on the left and the model's reasoning levels in a column on the right.
import { CheckIcon, ChevronDownIcon, SearchIcon, Settings2Icon, StarIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { AiEffort, ProviderId } from "../../shared/api";
import { setSelection, useChat, type ChatSelection } from "../lib/chat";
import { cn } from "../lib/cn";
import { PROVIDER_IDS, providerLabel, useLocalModels } from "../lib/providers";
import { useStore } from "../lib/store";
import { setView } from "../lib/view";
import { Hint } from "./Hint";
import { ComposerControl } from "./db/composer";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { PROVIDER_MODELS, getHiddenModels, localModelList } from "./providers/modelPreferences";
import { ProviderInstanceIcon } from "./providers/ProviderInstanceIcon";

/** Levels each CLI accepts; "" leaves it to the provider settings. */
export function effortLevels(provider: ProviderId): { value: AiEffort; label: string }[] {
  if (provider === "local") return [];
  const levels: { value: AiEffort; label: string }[] = [
    { value: "low", label: "Niedrig" },
    { value: "medium", label: "Mittel" },
    { value: "high", label: "Hoch" },
    { value: "xhigh", label: "Sehr hoch" },
  ];
  if (provider === "claude") levels.push({ value: "max", label: "Maximal" });
  return levels;
}

/** DevBench's EffortGlyph: rising 2px bars on whole pixels, filled up to the current level. */
export function EffortGlyph({ count, filled }: { count: number; filled: number }) {
  const height = 14;
  const maxBar = height - 2;
  const step = Math.max(1, Math.round(maxBar / 2 / Math.max(count - 1, 1)));
  const width = 4 * count - 2;
  return (
    <svg aria-hidden width={width} height={height} viewBox={`0 0 ${width} ${height}`} style={{ width, height }} className="shrink-0 text-current" data-composer-control-icon>
      {Array.from({ length: count }, (_, i) => {
        const h = maxBar - (count - 1 - i) * step;
        return <rect key={i} x={i * 4} y={maxBar - h} width={2} height={h} fill="currentColor" opacity={i < filled ? 1 : 0.4} />;
      })}
    </svg>
  );
}

interface ModelRow {
  provider: ProviderId;
  value: string;
  name: string;
}

function useModelRows(): { provider: ProviderId; label: string; configured: string; rows: ModelRow[] }[] {
  const settings = useStore((s) => s.settings);
  const local = useLocalModels();
  if (!settings) return [];
  return PROVIDER_IDS.filter((id) => settings.providers[id]?.enabled).map((id) => {
    const p = settings.providers[id];
    const hidden = getHiddenModels(id);
    const list = id === "local" ? localModelList(local.list, settings.providers.local.model) : (PROVIDER_MODELS[id] ?? []);
    return {
      provider: id,
      label: providerLabel(id, settings),
      // Chat uses the "quick" model slot unless the picker overrides it.
      configured: id === "local" ? settings.providers.local.model : p.modelQuick,
      rows: list.filter((m) => !hidden.includes(m.slug) || m.value === p.modelQuick).map((m) => ({ provider: id, value: m.value, name: m.name })),
    };
  });
}

export function modelName(provider: ProviderId, value: string | null | undefined): string {
  if (!value) return provider === "codex" ? "CLI-Standard" : provider === "local" ? "Server-Standard" : "Standard";
  return PROVIDER_MODELS[provider]?.find((m) => m.value === value || m.slug === value)?.name ?? value;
}

const COLUMN_ROW =
  "flex h-8 w-full shrink-0 cursor-pointer items-center gap-2 rounded-sm px-2 text-left text-sm text-foreground outline-none hover:bg-foreground/[0.09] focus-visible:bg-foreground/[0.09]";

/* Favorites (DevBench's starred models), a local UI preference. */
const FAV_KEY = "mindpalace:modelFavorites";
let favorites: string[] = (() => {
  try {
    const v = JSON.parse(localStorage.getItem(FAV_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
})();
const favListeners = new Set<() => void>();
function toggleFavorite(key: string) {
  favorites = favorites.includes(key) ? favorites.filter((k) => k !== key) : [...favorites, key];
  try {
    localStorage.setItem(FAV_KEY, JSON.stringify(favorites));
  } catch {
    /* ignore */
  }
  for (const l of favListeners) l();
}
function useFavorites(): string[] {
  return useSyncExternalStore(
    (l) => {
      favListeners.add(l);
      return () => favListeners.delete(l);
    },
    () => favorites,
  );
}
const modelKey = (provider: ProviderId, value: string) => `${provider}:${value}`;

type Tab = ProviderId | "favorites";

export function ChatModelPicker() {
  const sel = useChat((s) => s.selection);
  const settings = useStore((s) => s.settings);
  const groups = useModelRows();
  const favs = useFavorites();
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<Tab | null>(null);
  const [query, setQuery] = useState("");
  const [highlight, setHighlight] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const provider: ProviderId = settings && sel.provider && settings.providers[sel.provider]?.enabled ? sel.provider : (settings?.activeProvider ?? "claude");
  const group = groups.find((g) => g.provider === provider);
  const model = sel.model !== undefined && sel.provider === provider ? sel.model : (group?.configured ?? "");
  const levels = effortLevels(provider);
  const effortIndex = levels.findIndex((l) => l.value === sel.effort);
  const name = modelName(provider, model);
  const activeTab: Tab = tab ?? provider;

  const allRows = useMemo(() => groups.flatMap((g) => g.rows.map((r) => ({ ...r, providerLabel: g.label, isDefault: r.value === g.configured }))), [groups]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (q) return allRows.filter((r) => r.name.toLowerCase().includes(q) || r.providerLabel.toLowerCase().includes(q) || r.value.toLowerCase().includes(q));
    if (activeTab === "favorites") return allRows.filter((r) => favs.includes(modelKey(r.provider, r.value)));
    return allRows.filter((r) => r.provider === activeTab);
  }, [allRows, query, activeTab, favs]);

  useEffect(() => {
    if (!open) return;
    setTab(null);
    setQuery("");
  }, [open]);
  useEffect(() => {
    const i = rows.findIndex((r) => r.provider === provider && r.value === model);
    setHighlight(i >= 0 ? i : 0);
  }, [rows, provider, model]);
  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${highlight}"]`)?.scrollIntoView({ block: "nearest" });
  }, [highlight]);

  if (!settings) return null;

  const pickModel = (r: { provider: ProviderId; value: string }) =>
    setSelection({ provider: r.provider, model: r.value, effort: effortLevels(r.provider).some((l) => l.value === sel.effort) ? sel.effort : "" });
  const pickEffort = (effort: AiEffort) => setSelection({ provider, model: sel.provider === provider ? sel.model : undefined, effort } satisfies ChatSelection);

  const tabs: { id: Tab; label: string }[] = [{ id: "favorites", label: "Favoriten" }, ...groups.map((g) => ({ id: g.provider as Tab, label: g.label }))];
  const tabIndex = tabs.findIndex((t) => t.id === activeTab);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <ComposerControl
            aria-label={`Modell: ${name}${effortIndex >= 0 ? `, Denkaufwand ${levels[effortIndex].label}` : ""}`}
            className="group/model-trigger min-w-0 max-w-64"
          />
        }
      >
        <ProviderInstanceIcon driverKind={provider} displayName={providerLabel(provider, settings)} size="compact" className="size-4" iconClassName="size-4" />
        <span data-composer-control-label className="min-w-0 truncate">
          {name}
        </span>
        {levels.length > 0 && (
          <span className="flex shrink-0 items-center text-muted-foreground group-hover/model-trigger:text-foreground group-data-popup-open/model-trigger:text-foreground">
            {effortIndex >= 0 ? <EffortGlyph count={levels.length} filled={effortIndex + 1} /> : <span className="hidden text-xs @lg/composer-surface:inline">Standard</span>}
          </span>
        )}
        <ChevronDownIcon data-composer-control-chevron className="size-3.5 text-foreground/70" />
      </PopoverTrigger>
      <PopoverPopup side="top" align="start" padding="none" className="before:hidden" initialFocus={searchRef}>
        <div className="flex max-h-(--available-height) flex-col">
          {/* One fixed height, so switching providers never resizes the popup (DevBench h-86.5). */}
          <div className="flex h-86.5 min-h-0 max-sm:h-auto max-sm:flex-col">
            {/* Provider rail */}
            <div className="w-11 shrink-0 overflow-hidden bg-muted/30" role="toolbar" aria-orientation="vertical" aria-label="Provider">
              <div className="relative flex min-h-full flex-col gap-1 p-1">
                {!query && tabIndex >= 0 && (
                  <div
                    className="pointer-events-none absolute right-1 z-10 h-5 w-0.75 rounded-full bg-primary transition-[top] duration-200 ease-out"
                    style={{ top: 4 + 8 + tabIndex * 40 + (tabIndex > 0 ? 5 : 0) }}
                  />
                )}
                {tabs.map((t, i) => (
                  <div key={t.id} className="contents">
                    <Hint label={t.label} side="left">
                      <button
                        type="button"
                        aria-label={t.label}
                        aria-pressed={!query && activeTab === t.id}
                        onClick={() => {
                          setTab(t.id);
                          setQuery("");
                          searchRef.current?.focus();
                        }}
                        className={cn(
                          "relative isolate flex aspect-square w-full cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-foreground/10 focus-visible:bg-foreground/10 focus-visible:outline-none",
                          !query && activeTab === t.id && "bg-background shadow-xs/5",
                        )}
                      >
                        {t.id === "favorites" ? (
                          <StarIcon className="size-5 shrink-0 fill-current text-foreground/80" aria-hidden />
                        ) : (
                          <ProviderInstanceIcon driverKind={t.id} displayName={t.label} className="z-30 size-6" iconClassName="size-5" indicatorBackground="var(--muted)" />
                        )}
                      </button>
                    </Hint>
                    {i === 0 && <div className="border-b border-border/70" aria-hidden />}
                  </div>
                ))}
              </div>
            </div>
            {/* Search + model list */}
            <div className="flex min-h-0 w-[min(22.5rem,calc(100vw-16rem))] flex-col overflow-hidden border-l border-border/70 bg-muted/40 max-sm:w-full">
              <label className="block min-w-0 shrink-0 cursor-text px-3 pt-2.5">
                <div className="relative -translate-y-px border-b border-border/70 pb-1.5 transition-colors focus-within:border-ring">
                  <SearchIcon className="pointer-events-none absolute top-1.5 left-0 size-4 shrink-0 text-muted-foreground/55" />
                  <input
                    ref={searchRef}
                    value={query}
                    onChange={(e) => setQuery(e.target.value)}
                    placeholder="Modelle suchen …"
                    className="h-6.5 w-full bg-transparent ps-5 font-sans text-sm leading-6.5 text-foreground outline-none placeholder:text-muted-foreground/70"
                    onKeyDown={(e) => {
                      if (e.nativeEvent.isComposing) return;
                      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                        e.preventDefault();
                        const n = rows.length || 1;
                        setHighlight((h) => (h + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
                      } else if (e.key === "Enter" && rows[highlight]) {
                        e.preventDefault();
                        pickModel(rows[highlight]);
                      } else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !query && e.ctrlKey) {
                        e.preventDefault();
                        const next = tabs[(tabIndex + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length];
                        setTab(next.id);
                      }
                    }}
                  />
                </div>
              </label>
              <div ref={listRef} role="listbox" aria-label="Modelle" className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-1 scroll-py-1">
                {rows.length === 0 && (
                  <p className="px-2 py-3 text-sm text-muted-foreground">{activeTab === "favorites" && !query ? "Noch keine Favoriten. Stern an einem Modell setzen." : "Keine Modelle gefunden"}</p>
                )}
                {rows.map((r, i) => {
                  const key = modelKey(r.provider, r.value);
                  const selected = r.provider === provider && r.value === model;
                  const fav = favs.includes(key);
                  return (
                    <div
                      key={key}
                      data-index={i}
                      role="option"
                      aria-selected={selected}
                      data-highlighted={i === highlight || undefined}
                      onMouseMove={() => i !== highlight && setHighlight(i)}
                      onClick={() => pickModel(r)}
                      className="group flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-sm outline-none hover:bg-foreground/[0.09] data-highlighted:bg-foreground/[0.09] sm:min-h-7"
                    >
                      <ProviderInstanceIcon driverKind={r.provider} displayName={r.providerLabel} className="size-4" iconClassName="size-4" indicatorBackground="var(--popover)" />
                      <div className="flex min-w-0 flex-1 items-center gap-2 text-left">
                        <span className="min-w-0 truncate leading-snug">
                          {r.name}
                          <span className="sr-only">, {r.providerLabel}</span>
                        </span>
                        {selected && <CheckIcon className="size-3.5 shrink-0" aria-hidden />}
                        {r.isDefault && <span className="min-w-0 shrink truncate text-xs text-muted-foreground/70">Einstellungen</span>}
                      </div>
                      <button
                        type="button"
                        aria-label={fav ? "Aus Favoriten entfernen" : "Zu Favoriten"}
                        onClick={(e) => {
                          e.stopPropagation();
                          toggleFavorite(key);
                        }}
                        className="inline-flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-muted-foreground hover:bg-foreground/10 hover:text-foreground"
                      >
                        <StarIcon className={cn("size-3", fav ? "fill-current text-warning" : "opacity-0 group-hover:opacity-100 group-data-highlighted:opacity-100")} />
                      </button>
                    </div>
                  );
                })}
              </div>
            </div>
            {/* Effort column of the selected model */}
            <div className="flex min-h-0 w-48 flex-col border-l border-border/70 bg-muted/40 max-sm:h-64 max-sm:w-full max-sm:border-t max-sm:border-l-0 sm:shrink-0">
              <div className="shrink-0 px-3 pt-2.5">
                <div className="flex h-8.25 -translate-y-px items-center gap-2 border-b border-border/70 pb-1.5 text-sm">
                  <span className="text-muted-foreground">Denkaufwand</span>
                  <span className="ms-auto min-w-0 truncate text-xs text-muted-foreground">{name}</span>
                </div>
              </div>
              <div role="radiogroup" aria-label="Denkaufwand" className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto overscroll-contain px-2 pt-2.5 pb-1.5">
                {levels.length === 0 ? (
                  <div className="flex h-8 items-center px-2 text-sm text-muted-foreground">Keine Denkstufen</div>
                ) : (
                  [{ value: "" as AiEffort, label: "Standard" }, ...levels].map((l) => {
                    const selected = sel.effort === l.value || (!l.value && effortIndex < 0);
                    return (
                      <button key={l.value || "default"} type="button" role="radio" aria-checked={selected} className={COLUMN_ROW} onClick={() => pickEffort(l.value)}>
                        <span className="min-w-0 flex-1 truncate">{l.label}</span>
                        {selected ? <CheckIcon aria-hidden className="size-3.5" /> : !l.value ? <span className="text-xs text-muted-foreground/70">Einstellungen</span> : null}
                      </button>
                    );
                  })
                )}
              </div>
            </div>
          </div>
          {/* Footer (DevBench ComposerPickerFooter) */}
          <div className="flex flex-wrap items-center gap-2 border-t border-border/70 bg-muted/40 px-3 py-2">
            <span className="text-xs text-muted-foreground">Gilt für diesen Chat</span>
            <button
              type="button"
              onClick={() => {
                setOpen(false);
                setView({ settingsOpen: "providers" });
              }}
              className="ms-auto flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2 text-xs text-muted-foreground outline-none hover:bg-foreground/[0.09] hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
            >
              <Settings2Icon className="size-3.5" />
              Provider verwalten
            </button>
          </div>
        </div>
      </PopoverPopup>
    </Popover>
  );
}
