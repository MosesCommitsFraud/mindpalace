// Theme resolution and application, ported from DevBench apps/web/src/themePalette.ts and
// hooks/useTheme.ts (applyTheme). Only the built-in themes are supported: no custom themes,
// theme CSS, environment themes, wallpapers or context-chip contrast solving.
import {
  BUILT_IN_THEMES,
  type ThemeAppearance,
  type ThemeColorRole,
  type ThemeColors,
  type ThemeDefinition,
} from "./themePalettes";

export type { ThemeAppearance, ThemeColorRole, ThemeColors, ThemeDefinition };
export type ThemePreferenceMode = ThemeAppearance | "system";
export type ThemeHalves = Readonly<{ light?: string; dark?: string }>;

/** Settings.themeId for DevBench's standard palette (the tokens in devbench.css). */
export const DEFAULT_THEME_ID = "default";

const LEGACY_THEME_ID_ALIASES: Readonly<Record<string, string>> = {
  "devbench-grove": "grove",
  "devbench-ocean": "ocean",
  "devbench-ember": "ember",
  "devbench-iris": "iris",
};

export function canonicalThemePreference(theme: string): string {
  return Object.hasOwn(LEGACY_THEME_ID_ALIASES, theme)
    ? (LEGACY_THEME_ID_ALIASES[theme] ?? theme)
    : theme;
}

export function getThemeDefinition(theme: string): ThemeDefinition | null {
  const themeId = canonicalThemePreference(theme);
  return BUILT_IN_THEMES.find((definition) => definition.id === themeId) ?? null;
}

/** Every selection path must check single-appearance themes to keep mix and appearance tiles in sync. */
export function singleAppearanceOf(theme: ThemeDefinition): ThemeAppearance | null {
  const modes = getThemeModes(theme);
  return modes.length === 1 ? modes[0]! : null;
}

export function getThemeColorsForMode(
  theme: ThemeDefinition,
  mode: ThemeAppearance,
): ThemeColors | null {
  if (mode === theme.appearance) return theme.colors;
  return theme.variants?.[mode] ?? null;
}

export function getThemeModes(theme: ThemeDefinition): ReadonlyArray<ThemeAppearance> {
  return (["light", "dark"] as const).filter((mode) => getThemeColorsForMode(theme, mode) !== null);
}

const APP_THEME_VARIABLES: Readonly<Record<ThemeColorRole, string>> = {
  canvas: "--app-theme-canvas",
  chrome: "--app-theme-chrome",
  toolbar: "--app-theme-toolbar",
  toolbarForeground: "--app-theme-toolbar-foreground",
  toolbarBorder: "--app-theme-toolbar-border",
  toolbarControl: "--app-theme-toolbar-control",
  toolbarControlForeground: "--app-theme-toolbar-control-foreground",
  toolbarControlHover: "--app-theme-toolbar-control-hover",
  surface: "--app-theme-surface",
  surfaceRaised: "--app-theme-surface-raised",
  surfaceOverlay: "--app-theme-surface-overlay",
  text: "--app-theme-text",
  textMuted: "--app-theme-text-muted",
  border: "--app-theme-border",
  input: "--app-theme-input",
  focus: "--app-theme-focus",
  accent: "--app-theme-accent",
  accentForeground: "--app-theme-accent-foreground",
  secondary: "--app-theme-secondary",
  secondaryForeground: "--app-theme-secondary-foreground",
  muted: "--app-theme-muted",
  mutedForeground: "--app-theme-muted-foreground",
  placeholder: "--app-theme-placeholder",
  secondaryLabel: "--app-theme-secondary-label",
  iconMuted: "--app-theme-icon-muted",
  error: "--app-theme-error",
  errorForeground: "--app-theme-error-foreground",
  errorSurface: "--app-theme-error-surface",
  warning: "--app-theme-warning",
  warningForeground: "--app-theme-warning-foreground",
  warningSurface: "--app-theme-warning-surface",
  update: "--app-theme-update",
  updateForeground: "--app-theme-update-foreground",
  updateSurface: "--app-theme-update-surface",
  accentSurface: "--app-theme-accent-surface",
  accentSurfaceForeground: "--app-theme-accent-surface-foreground",
  messageSurface: "--app-theme-message-surface",
  messageForeground: "--app-theme-message-foreground",
  messageAction: "--app-theme-message-action",
  messageActionForeground: "--app-theme-message-action-foreground",
  messageActionHover: "--app-theme-message-action-hover",
  codeBackground: "--app-theme-code-background",
  codeForeground: "--app-theme-code-foreground",
  searchMatchBackground: "--app-theme-search-match-background",
  searchMatchForeground: "--app-theme-search-match-foreground",
  searchMatchActiveBackground: "--app-theme-search-match-active-background",
  searchMatchActiveForeground: "--app-theme-search-match-active-foreground",
  sidebar: "--app-theme-sidebar",
  sidebarForeground: "--app-theme-sidebar-foreground",
  sidebarMutedForeground: "--app-theme-sidebar-muted-foreground",
  sidebarControlSurface: "--app-theme-sidebar-control-surface",
  sidebarRowHover: "--app-theme-sidebar-row-hover",
  sidebarRowActive: "--app-theme-sidebar-row-active",
  sidebarRowSelected: "--app-theme-sidebar-row-selected",
  sidebarBorder: "--app-theme-sidebar-border",
  terminalBackground: "--app-theme-terminal-background",
  terminalForeground: "--app-theme-terminal-foreground",
  terminalCursor: "--app-theme-terminal-cursor",
  terminalSelection: "--app-theme-terminal-selection-background",
  terminalScrollbar: "--app-theme-terminal-scrollbar",
  terminalScrollbarHover: "--app-theme-terminal-scrollbar-hover",
};

export function applyThemePalette(theme: string, appearance?: ThemeAppearance): void {
  if (typeof document === "undefined") return;

  const root = document.documentElement;
  if (!root?.style) return;

  const palette = getThemeDefinition(theme);

  if (palette) {
    root.dataset.themeId = palette.id;
    const mode = appearance ?? palette.appearance;
    const colors = getThemeColorsForMode(palette, mode) ?? palette.colors;
    for (const [role, value] of Object.entries(colors) as Array<[ThemeColorRole, string]>) {
      root.style.setProperty(APP_THEME_VARIABLES[role], value);
    }
    return;
  }

  delete root.dataset.themeId;
  for (const variable of Object.values(APP_THEME_VARIABLES)) {
    root.style.removeProperty(variable);
  }
}

export function resolveThemeAppearance(
  theme: string,
  systemDark: boolean,
  appearanceMode: ThemePreferenceMode,
  halves?: ThemeHalves | null,
): ThemeAppearance {
  const systemAppearance = systemDark ? "dark" : "light";
  if (appearanceMode === "system") {
    if (halves?.[systemAppearance]) return systemAppearance;
    const definition = getThemeDefinition(theme);
    return definition && getThemeColorsForMode(definition, systemAppearance) === null
      ? definition.appearance
      : systemAppearance;
  }
  if (halves?.[appearanceMode]) return appearanceMode;
  const definition = getThemeDefinition(theme);
  return definition && getThemeColorsForMode(definition, appearanceMode) === null
    ? definition.appearance
    : appearanceMode;
}

/** Drops halves that name unknown themes or themes without that appearance. */
export function parseThemeHalves(value: unknown): ThemeHalves | null {
  if (typeof value !== "object" || value === null) return null;
  const record = value as Record<string, unknown>;
  const halves: { light?: string; dark?: string } = {};
  for (const appearance of ["light", "dark"] as const) {
    const themeId = record[appearance];
    if (typeof themeId !== "string") continue;
    const definition = getThemeDefinition(themeId);
    if (definition && getThemeColorsForMode(definition, appearance) !== null) {
      halves[appearance] = definition.id;
    }
  }
  return halves.light !== undefined || halves.dark !== undefined ? halves : null;
}

export function resolveThemeHalf(
  theme: string,
  halves: ThemeHalves | null,
  appearance: ThemeAppearance,
): string {
  return halves?.[appearance] ?? theme;
}

export function getSystemDark(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches;
}

/**
 * Resolves the appearance (light/dark) and the palette for it, then applies both to <html>.
 * Mirrors DevBench's useTheme applyTheme with transitions suppressed for the switch.
 */
export function applyAppTheme(
  themeId: string,
  appearanceMode: ThemePreferenceMode,
  rawHalves: unknown,
): ThemeAppearance {
  const root = document.documentElement;
  const halves = parseThemeHalves(rawHalves);
  const systemDark = appearanceMode === "system" ? getSystemDark() : false;
  root.classList.add("no-transitions");
  const resolvedAppearance = resolveThemeAppearance(themeId, systemDark, appearanceMode, halves);
  applyThemePalette(resolveThemeHalf(themeId, halves, resolvedAppearance), resolvedAppearance);
  root.classList.toggle("dark", resolvedAppearance === "dark");
  // Force a reflow so the no-transitions class takes effect before removal
  void root.offsetHeight;
  requestAnimationFrame(() => root.classList.remove("no-transitions"));
  return resolvedAppearance;
}
