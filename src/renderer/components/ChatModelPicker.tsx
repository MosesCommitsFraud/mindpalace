// Chat composer model picker, built after DevBench's ProviderModelPicker + ComposerModelEffort:
// provider rail (favorites, providers), searchable model list (current models, older ones behind
// "Mehr anzeigen", star favorites), the selected model's option column (reasoning levels incl.
// Ultracode / Ultrathink, thinking switch, context window) and a footer with Fast Mode.
// The trigger shows the provider mark, model name, effort bars or level name and a bolt for Fast.
import { CheckIcon, ChevronDownIcon, ChevronRightIcon, SearchIcon, Settings2Icon, StarIcon, WorkflowIcon, ZapIcon } from "lucide-react";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { AiEffort, ProviderId } from "../../shared/api";
import { catalogModels, findCatalogModel, type CatalogModel, type CatalogOption } from "../../shared/modelCatalog";
import { getChatState, setSelection, useChat, type ChatSelection } from "../lib/chat";
import { cn } from "../lib/cn";
import { localCatalogModel, PROVIDER_IDS, providerLabel, useLocalCaps, useLocalModels } from "../lib/providers";
import { useStore } from "../lib/store";
import { setView } from "../lib/view";
import { Hint } from "./Hint";
import { ComposerControl } from "./db/composer";
import { Popover, PopoverPopup, PopoverTrigger } from "./db/popover";
import { localModelList } from "./providers/modelPreferences";
import { ProviderInstanceIcon } from "./providers/ProviderInstanceIcon";

/* ---------------- glyphs (DevBench EffortGlyph / FastBolt) ---------------- */

/** Rising 2px bars on whole pixels, filled up to the current level. */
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

function FastBolt() {
  return <ZapIcon aria-hidden data-composer-control-icon className="size-3 fill-current" />;
}

/** Levels that keep their name in the trigger instead of bars (DevBench NAMED_LEVELS + prompt-injected). */
const NAMED = new Set(["max", "ultracode", "ultrathink"]);

function effortGlyph(model: CatalogModel | undefined, current: string): { count: number; filled: number; word: string | null } | null {
  if (!model || !model.efforts.length) return null;
  const listed = model.efforts.filter((e) => !NAMED.has(e.id) && !e.promptInjected);
  const cur = current || model.efforts.find((e) => e.isDefault)?.id || "";
  if (NAMED.has(cur)) return { count: listed.length, filled: listed.length, word: model.efforts.find((e) => e.id === cur)?.label ?? cur };
  const i = listed.findIndex((e) => e.id === cur);
  if (i < 0 || listed.length < 2) return null;
  return { count: listed.length, filled: i + 1, word: null };
}

/* ---------------- model rows ---------------- */

interface Row {
  provider: ProviderId;
  slug: string;
  name: string;
  legacy: boolean;
  catalog?: CatalogModel;
}

function useProviderGroups(): { provider: ProviderId; label: string; configured: string; rows: Row[] }[] {
  const settings = useStore((s) => s.settings);
  const local = useLocalModels();
  const caps = useLocalCaps();
  if (!settings) return [];
  return PROVIDER_IDS.filter((id) => settings.providers[id]?.enabled).map((id) => {
    const label = providerLabel(id, settings);
    if (id === "local") {
      return {
        provider: id,
        label,
        configured: settings.providers.local.model,
        rows: localModelList(local.list.length ? local.list : caps.map((c) => c.id), settings.providers.local.model).map((m) => ({
          provider: id,
          slug: m.value,
          name: m.name,
          legacy: false,
          catalog: localCatalogModel(m.value, caps.find((c) => c.id === m.value)),
        })),
      };
    }
    const quick = settings.providers[id].modelQuick;
    return {
      provider: id,
      label,
      configured: findCatalogModel(id, quick)?.slug ?? quick,
      rows: catalogModels(id).map((m) => ({ provider: id, slug: m.slug, name: m.name, legacy: m.status === "legacy", catalog: m })),
    };
  });
}

export function modelName(provider: ProviderId, value: string | null | undefined): string {
  if (!value) return provider === "codex" ? "CLI-Standard" : provider === "local" ? "Server-Standard" : "Standard";
  return findCatalogModel(provider, value)?.name ?? value;
}

/* ---------------- favorites (local preference) ---------------- */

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
const keyOf = (provider: ProviderId, slug: string) => `${provider}:${slug}`;

/* ---------------- picker ---------------- */

const COLUMN_ROW =
  "flex h-8 w-full shrink-0 cursor-pointer items-center gap-2 rounded-sm px-2 text-left text-sm text-foreground outline-none hover:bg-foreground/[0.09] focus-visible:bg-foreground/[0.09] disabled:cursor-not-allowed disabled:opacity-64";
const COLUMN_LABEL = "px-2 pt-1.5 pb-1 text-xs font-medium text-muted-foreground";
const FOOTER_SEGMENT =
  "flex h-6 cursor-pointer items-center justify-center gap-1 px-2 text-xs text-muted-foreground outline-none first:rounded-l-md last:rounded-r-md hover:text-foreground data-checked:bg-input/72 data-checked:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset";

type Tab = ProviderId | "favorites";

export function ChatModelPicker() {
  const sel = useChat((s) => s.selection);
  const settings = useStore((s) => s.settings);
  const groups = useProviderGroups();
  const favs = useFavorites();
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<Tab | null>(null);
  const [query, setQuery] = useState("");
  const [showLegacy, setShowLegacy] = useState(false);
  const [highlight, setHighlight] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const provider: ProviderId = settings && sel.provider && settings.providers[sel.provider]?.enabled ? sel.provider : (settings?.activeProvider ?? "claude");
  const group = groups.find((g) => g.provider === provider);
  const rawModel = sel.model !== undefined && sel.provider === provider ? sel.model : (group?.configured ?? "");
  const localCaps = useLocalCaps();
  const localModel = rawModel || settings?.providers.local.model || localCaps[0]?.id || "";
  const catalog =
    provider === "local" ? (localModel ? localCatalogModel(localModel, localCaps.find((c) => c.id === localModel)) : undefined) : findCatalogModel(provider, rawModel);
  const model = catalog?.slug ?? rawModel;
  const name = modelName(provider, model);
  const currentEffort = sel.effort || catalog?.efforts.find((e) => e.isDefault)?.id || "";
  const glyph = effortGlyph(catalog, sel.effort);
  const fast = !!sel.fastMode && !!catalog?.fastMode;
  const activeTab: Tab = tab ?? provider;

  const allRows = useMemo(() => groups.flatMap((g) => g.rows.map((r) => ({ ...r, providerLabel: g.label, isDefault: r.slug === g.configured }))), [groups]);
  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (q) return allRows.filter((r) => r.name.toLowerCase().includes(q) || r.slug.toLowerCase().includes(q) || r.providerLabel.toLowerCase().includes(q));
    if (activeTab === "favorites") return allRows.filter((r) => favs.includes(keyOf(r.provider, r.slug)));
    return allRows.filter((r) => r.provider === activeTab && (showLegacy || !r.legacy || (r.provider === provider && r.slug === model)));
  }, [allRows, query, activeTab, favs, showLegacy, provider, model]);
  const hiddenLegacy = !query && activeTab !== "favorites" ? allRows.filter((r) => r.provider === activeTab && r.legacy).length : 0;

  useEffect(() => {
    if (!open) return;
    setTab(null);
    setQuery("");
    setShowLegacy(false);
  }, [open]);
  useEffect(() => {
    const i = rows.findIndex((r) => r.provider === provider && r.slug === model);
    setHighlight(i >= 0 ? i : 0);
  }, [rows, provider, model]);
  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${highlight}"]`)?.scrollIntoView({ block: "nearest" });
  }, [highlight]);

  if (!settings) return null;

  /** Keeps the level and traits a newly picked model also offers. */
  const pickModel = (r: Row) => {
    const next = r.catalog;
    const keepEffort = next?.efforts.some((e) => e.id === sel.effort) ? sel.effort : "";
    setSelection({
      provider: r.provider,
      model: r.slug,
      effort: keepEffort as AiEffort,
      ...(sel.fastMode && next?.fastMode ? { fastMode: true } : {}),
      ...(sel.contextWindow && next?.contextWindows?.some((c) => c.id === sel.contextWindow) ? { contextWindow: sel.contextWindow } : {}),
    });
  };
  const patch = (p: Partial<ChatSelection>) => setSelection({ ...getChatState().selection, provider, model, ...p });

  const tabs: { id: Tab; label: string }[] = [{ id: "favorites", label: "Favoriten" }, ...groups.map((g) => ({ id: g.provider as Tab, label: g.label }))];
  const tabIndex = tabs.findIndex((t) => t.id === activeTab);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <ComposerControl
            aria-label={`Modell: ${name}${catalog?.efforts.length ? `, ${catalog.efforts.find((e) => e.id === currentEffort)?.label ?? ""}` : ""}${fast ? ", Fast" : ""}`}
            className="group/model-trigger min-w-0 max-w-72"
          />
        }
      >
        <ProviderInstanceIcon driverKind={provider} displayName={providerLabel(provider, settings)} size="compact" className="size-4" iconClassName="size-4" model={provider === "local" ? model : undefined} />
        <span data-composer-control-label className="min-w-0 truncate">
          {name}
        </span>
        <span className="-ms-0.5 flex shrink-0 items-center gap-1.5 text-muted-foreground group-hover/model-trigger:text-foreground group-data-popup-open/model-trigger:text-foreground">
          {glyph?.word ? (
            <span data-composer-control-label className="max-w-24 truncate">
              {glyph.word}
            </span>
          ) : glyph ? (
            <EffortGlyph count={glyph.count} filled={glyph.filled} />
          ) : null}
          {fast && <FastBolt />}
          {sel.effort === "ultracode" && <WorkflowIcon aria-hidden data-composer-control-icon className="size-3" />}
          {catalog?.contextWindows && sel.contextWindow && (
            <span data-composer-control-label className="hidden text-xs @xl/composer-surface:inline">
              {catalog.contextWindows.find((c) => c.id === sel.contextWindow)?.label}
            </span>
          )}
        </span>
        <ChevronDownIcon data-composer-control-chevron className="size-3.5 text-foreground/70" />
      </PopoverTrigger>
      <PopoverPopup side="top" align="start" padding="none" className="before:hidden" initialFocus={searchRef}>
        <div className="flex max-h-(--available-height) flex-col">
          {/* One fixed height, so a model with more options never resizes the popup (DevBench h-86.5). */}
          <div className="flex h-86.5 min-h-0 max-sm:h-auto max-sm:flex-col">
            {/* Provider rail */}
            <div className="w-11 shrink-0 overflow-hidden bg-muted/30" role="toolbar" aria-orientation="vertical" aria-label="Provider">
              <div className="relative flex min-h-full flex-col gap-1 p-1">
                {!query && tabIndex >= 0 && (
                  <div
                    className="pointer-events-none absolute right-1 z-10 h-5 w-0.75 rounded-full bg-primary transition-[top] duration-200 ease-out"
                    style={{ top: 12 + tabIndex * 40 + (tabIndex > 0 ? 5 : 0) }}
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
                        className="relative isolate flex aspect-square w-full cursor-pointer items-center justify-center rounded-md transition-colors hover:bg-foreground/10 focus-visible:bg-foreground/10 focus-visible:outline-none"
                      >
                        {t.id === "favorites" ? (
                          <StarIcon className="size-5 shrink-0 fill-current" aria-hidden />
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
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        setOpen(false);
                      }
                    }}
                  />
                </div>
              </label>
              <div ref={listRef} role="listbox" aria-label="Modelle" className="min-h-0 flex-1 scroll-py-1 overflow-y-auto overscroll-contain p-1">
                {rows.length === 0 && (
                  <p className="px-2 py-3 text-sm text-muted-foreground">{activeTab === "favorites" && !query ? "Noch keine Favoriten" : "Keine Modelle gefunden"}</p>
                )}
                {rows.map((r, i) => {
                  const key = keyOf(r.provider, r.slug);
                  const selected = r.provider === provider && r.slug === model;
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
                      <ProviderInstanceIcon driverKind={r.provider} displayName={r.providerLabel} className="size-4" iconClassName="size-4" indicatorBackground="var(--popover)" model={r.provider === "local" ? r.slug : undefined} />
                      <div className="flex min-w-0 flex-1 items-center gap-2 text-left">
                        <span className="min-w-0 truncate leading-snug" title={r.slug}>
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
                {hiddenLegacy > 0 && (
                  <button
                    type="button"
                    onClick={() => setShowLegacy((v) => !v)}
                    className="group flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-left text-sm text-muted-foreground hover:bg-foreground/[0.09] hover:text-foreground sm:min-h-7"
                  >
                    <ChevronRightIcon className={cn("size-4 shrink-0 transition-transform", showLegacy && "rotate-90")} />
                    {showLegacy ? "Weniger anzeigen" : `Mehr anzeigen (${hiddenLegacy} ältere)`}
                  </button>
                )}
              </div>
            </div>
            {/* Option column of the selected model */}
            <div className="flex min-h-0 w-48 flex-col border-l border-border/70 bg-muted/40 max-sm:h-64 max-sm:w-full max-sm:border-t max-sm:border-l-0 sm:shrink-0">
              <div className="shrink-0 px-3 pt-2.5">
                <div className="flex h-8.25 -translate-y-px items-center gap-2 border-b border-border/70 pb-1.5 text-sm">
                  <span className="text-muted-foreground">{catalog?.thinking !== undefined ? "Thinking" : "Denkaufwand"}</span>
                  <span className="ms-auto min-w-0 truncate text-xs text-muted-foreground">{name}</span>
                </div>
              </div>
              <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto overscroll-contain px-2 pt-2.5 pb-1.5">
                {!catalog || (!catalog.efforts.length && catalog.thinking === undefined) ? (
                  <div className="flex h-8 items-center px-2 text-sm text-muted-foreground">Keine Denkstufen</div>
                ) : catalog.thinking !== undefined ? (
                  <div role="radiogroup" aria-label="Thinking" className="flex flex-col gap-0.5">
                    {([true, false] as const).map((v) => {
                      const on = (sel.thinking ?? catalog.thinking) === v;
                      return (
                        <button key={String(v)} type="button" role="radio" aria-checked={on} className={COLUMN_ROW} onClick={() => patch({ thinking: v })}>
                          <span className="min-w-0 flex-1 truncate">{v ? "An" : "Aus"}</span>
                          {on && <CheckIcon aria-hidden className="size-3.5" />}
                        </button>
                      );
                    })}
                  </div>
                ) : (
                  <div role="radiogroup" aria-label="Denkaufwand" className="flex flex-col gap-0.5">
                    {catalog.efforts.map((o) => (
                      <LevelRow key={o.id} option={o} selected={currentEffort === o.id} onPick={() => patch({ effort: o.id as AiEffort })} />
                    ))}
                  </div>
                )}
                {catalog?.contextWindows && (
                  <div role="radiogroup" aria-label="Kontextfenster" className="mt-1 flex flex-col gap-0.5 border-t border-border/70 pt-1">
                    <div className={COLUMN_LABEL}>Kontextfenster</div>
                    {catalog.contextWindows.map((o) => (
                      <LevelRow
                        key={o.id}
                        option={o}
                        selected={(sel.contextWindow || catalog.contextWindows!.find((c) => c.isDefault)?.id) === o.id}
                        onPick={() => patch({ contextWindow: o.id })}
                      />
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>
          {/* Footer (DevBench ComposerPickerFooter): speed stays one click away. */}
          <div className="flex flex-wrap items-center gap-2 border-t border-border/70 bg-muted/40 px-3 py-2">
            {catalog?.fastMode ? (
              <div role="radiogroup" aria-label={provider === "codex" ? "Service-Tarif" : "Fast Mode"} className="flex rounded-lg bg-input/40 p-0.5">
                {([false, true] as const).map((v) => (
                  <Hint key={String(v)} label={v ? (provider === "codex" ? "Schnellere Antworten (Fast-Tarif, mehr Kontingent)" : "Fast Mode: schnellere Ausgabe, höherer Verbrauch") : "Normale Geschwindigkeit"}>
                    <button type="button" role="radio" aria-checked={fast === v} data-checked={fast === v || undefined} className={FOOTER_SEGMENT} onClick={() => patch({ fastMode: v || undefined })}>
                      {v && <FastBolt />}
                      {v ? "Fast" : "Standard"}
                    </button>
                  </Hint>
                ))}
              </div>
            ) : (
              <span className="text-xs text-muted-foreground">Gilt für diesen Chat</span>
            )}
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

/** DevBench ColumnRow: label, check when selected, "Standard" marks the model's default; description on hover. */
function LevelRow({ option, selected, onPick }: { option: CatalogOption; selected: boolean; onPick: () => void }) {
  const row = (
    <button type="button" role="radio" aria-checked={selected} className={COLUMN_ROW} onClick={onPick}>
      <span className="min-w-0 flex-1 truncate">{option.label}</span>
      {selected ? <CheckIcon aria-hidden className="size-3.5" /> : option.isDefault ? <span className="text-xs text-muted-foreground/70">Standard</span> : null}
    </button>
  );
  return option.description ? (
    <Hint label={option.description} side="right">
      {row}
    </Hint>
  ) : (
    row
  );
}
