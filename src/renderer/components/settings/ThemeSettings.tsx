// Ported from DevBench apps/web/src/components/settings/ThemeSettings.tsx (ThemeLibrary,
// ThemeLibraryCard). Only the standard and built-in themes: no theme editor, import, export,
// custom collections or removal. The selection lives in Settings (theme, themeId, themeHalves)
// instead of localStorage; the selection logic (whole theme vs. light/dark halves) is DevBench's.
import type { Settings } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { showToast, updateSettings } from "../../lib/store";
import { SharedTooltipTrigger } from "../db/shared-tooltip";
import {
  DEFAULT_THEME_ID,
  getThemeDefinition,
  parseThemeHalves,
  type ThemeAppearance,
  type ThemeDefinition,
} from "../../theme/themePalette";
import { EMBER_THEME, GROVE_THEME, IRIS_THEME, OCEAN_THEME } from "../../theme/themePalettes";
import {
  getThemeCardDefinition,
  previewColorsOf,
  STANDARD_THEME_CARDS,
  ThemePreviewCircles,
  type ThemeCardDefinition,
  type ThemeMode,
} from "./ThemePreviewCircles";
import { ThemeWireframe } from "./ThemeWireframe";

const MAINTAINER_THEMES: ReadonlyArray<ThemeDefinition> = [
  GROVE_THEME,
  OCEAN_THEME,
  EMBER_THEME,
  IRIS_THEME,
];

function ThemeLibraryCard({
  theme,
  isActive,
  onUse,
  onUseMode,
  activeModes,
}: {
  theme: ThemeCardDefinition;
  isActive: boolean;
  onUse: () => void;
  onUseMode: (mode: ThemeMode) => void;
  activeModes: ReadonlyArray<ThemeMode>;
}) {
  const cardModes = theme.previews.map((preview) => preview.mode);
  return (
    <SharedTooltipTrigger
      render={
        <div
          className={cn(
            "cursor-pointer overflow-hidden rounded-xl border border-border/70 bg-card/60 transition-colors hover:bg-accent/10",
            isActive && "bg-accent/30",
          )}
          data-theme-library-card={theme.id}
          onClick={onUse}
          style={isActive ? { boxShadow: "inset 0 0 0 1px var(--ring)" } : undefined}
        >
          <div className="relative">
            <ThemePreviewCircles
              label={theme.label}
              activeModes={activeModes}
              onSelectMode={onUseMode}
              previews={theme.previews}
            />
          </div>
          <div className="flex items-center gap-2 px-3 pb-3 pt-2">
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5">
                <button
                  aria-label={
                    isActive
                      ? `Design ${theme.label} verwenden, derzeit aktiv`
                      : `Design ${theme.label} verwenden`
                  }
                  aria-pressed={isActive}
                  className="min-w-0 cursor-pointer truncate rounded-sm text-left text-sm font-medium text-foreground outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-card"
                  type="button"
                  onClick={(event) => {
                    event.stopPropagation();
                    onUse();
                  }}
                >
                  {theme.label}
                </button>
              </div>
            </div>
          </div>
        </div>
      }
      label={
        cardModes.length > 1
          ? "Für hell und dunkel verwenden"
          : cardModes[0] === "light"
            ? "Nur für den hellen Modus verwenden"
            : "Nur für den dunklen Modus verwenden"
      }
    />
  );
}

export function ThemeLibrary({ settings }: { settings: Settings }) {
  const theme = settings.themeId;
  const appearanceMode: ThemeMode = settings.theme;
  const themeHalves = parseThemeHalves(settings.themeHalves);

  const notifyThemeSaveFailure = () => {
    showToast("Design-Auswahl konnte nicht gespeichert werden. Versuche es erneut.");
  };

  const save = (patch: Partial<Settings>) => {
    updateSettings(patch).catch(notifyThemeSaveFailure);
  };

  /** A whole theme replaces the light/dark mix. */
  const persistTheme = (nextTheme: string) => save({ themeId: nextTheme, themeHalves: {} });

  const setThemeHalf = (appearance: ThemeAppearance, themeId: string | null) => {
    const next: { light?: string; dark?: string } = { ...settings.themeHalves };
    if (themeId === null) delete next[appearance];
    else next[appearance] = themeId;
    save({ themeHalves: next });
  };

  const baseCardId = getThemeDefinition(theme)?.id ?? null;
  const lightOwner = themeHalves?.light ?? baseCardId;
  const darkOwner = themeHalves?.dark ?? baseCardId;

  const assignHalf = (appearance: ThemeAppearance, cardId: string | null) => {
    const otherAppearance = appearance === "light" ? "dark" : "light";
    // To restore one default appearance, move the themed base to the opposite explicit half.
    if (cardId === null && baseCardId !== null) {
      const otherOwner = settings.themeHalves[otherAppearance] ?? baseCardId;
      save({ themeId: DEFAULT_THEME_ID, themeHalves: { [otherAppearance]: otherOwner } });
      return;
    }
    setThemeHalf(appearance, cardId);
  };

  const cardDefById = (id: string | null): ThemeCardDefinition => {
    if (id === null) return STANDARD_THEME_CARDS[0]!;
    const definition = getThemeDefinition(id);
    return definition ? getThemeCardDefinition(definition) : STANDARD_THEME_CARDS[0]!;
  };

  const pickColors = (id: string | null, appearance: ThemeAppearance) => {
    const card = cardDefById(id);
    return previewColorsOf(card, appearance) ?? card.previews[0]!.colors;
  };

  const setMode = (mode: ThemeMode) => save({ theme: mode });

  const handlePairPick = (cardId: string | null) => (mode: ThemeMode) => {
    if (mode === "system") return;
    assignHalf(mode, cardId);
  };

  const pickedModesFor = (cardId: string | null): ThemeMode[] => {
    const rings: ThemeMode[] = [];
    if (lightOwner === cardId) rings.push("light");
    if (darkOwner === cardId) rings.push("dark");
    return rings;
  };

  const wireframeColors = (appearance: ThemeAppearance) =>
    pickColors(appearance === "light" ? lightOwner : darkOwner, appearance);

  const renderWireframe = (mode: ThemeMode) => (
    <ThemeWireframe
      className="aspect-[16/10]"
      panes={
        mode === "system"
          ? [
              { clip: "left", colors: wireframeColors("light") },
              { clip: "right", colors: wireframeColors("dark") },
            ]
          : [{ colors: wireframeColors(mode === "dark" ? "dark" : "light") }]
      }
    />
  );

  const renderModeTiles = () => (
    <div aria-label="Farbschema" className="grid w-full grid-cols-[repeat(auto-fit,minmax(12.5rem,1fr))] gap-3" role="group">
      {(["system", "light", "dark"] as const).map((mode) => {
        const isActive = appearanceMode === mode;
        return (
          <button
            aria-label={
              mode === "system"
                ? "Der Systemdarstellung folgen"
                : mode === "light"
                  ? "Hellen Modus verwenden"
                  : "Dunklen Modus verwenden"
            }
            aria-pressed={isActive}
            className={cn(
              // The accent ring marks the picked tile; focus is a neutral ring set inside it with a gap.
              "flex cursor-pointer flex-col items-stretch gap-1.5 rounded-xl border p-2 outline-none transition-colors focus-visible:outline-2 focus-visible:outline-solid focus-visible:-outline-offset-7 focus-visible:outline-foreground/60",
              isActive
                ? "border-transparent bg-accent/30 ring-2 ring-inset ring-ring"
                : "border-border/70 bg-card/60 hover:bg-accent/10",
            )}
            key={mode}
            onClick={() => setMode(mode)}
            type="button"
          >
            {renderWireframe(mode)}
            <span
              className={cn(
                "flex items-center justify-center text-xs font-medium",
                isActive ? "text-foreground" : "text-muted-foreground",
              )}
            >
              {mode === "system" ? "System" : mode === "light" ? "Hell" : "Dunkel"}
            </span>
          </button>
        );
      })}
    </div>
  );

  const renderPairGrid = () => (
    <div
      className="grid w-full gap-2"
      style={{ gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 16rem), 1fr))" }}
    >
      {STANDARD_THEME_CARDS.map((standardTheme) => (
        <ThemeLibraryCard
          activeModes={pickedModesFor(null)}
          isActive={false}
          key={standardTheme.id}
          onUse={() => persistTheme(DEFAULT_THEME_ID)}
          onUseMode={handlePairPick(null)}
          theme={standardTheme}
        />
      ))}
      {MAINTAINER_THEMES.map((maintainerTheme) => {
        const card = getThemeCardDefinition(maintainerTheme);
        return (
          <ThemeLibraryCard
            activeModes={pickedModesFor(maintainerTheme.id)}
            isActive={false}
            key={maintainerTheme.id}
            onUse={() => persistTheme(maintainerTheme.id)}
            onUseMode={handlePairPick(maintainerTheme.id)}
            theme={card}
          />
        );
      })}
    </div>
  );

  return (
    <div className="space-y-3">
      <h3 className="flex min-h-7 items-center px-3 text-base font-semibold text-foreground sm:px-4">
        Farbschema
      </h3>
      {renderModeTiles()}
      <div className="flex min-h-8 flex-wrap items-center justify-between gap-3 px-3 pt-5 sm:px-4">
        <h3 className="text-base font-semibold text-foreground">Designs</h3>
      </div>
      {renderPairGrid()}
    </div>
  );
}
