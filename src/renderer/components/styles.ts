// Class recipes lifted from DevBench (settings groups, thread details card, composer surface).

/** SettingsGroup "grouped": card with hairline-divided rows. */
export const GROUP =
  "relative overflow-visible rounded-xl border border-border/60 bg-card/40 text-foreground shadow-xs/5 *:not-first:border-t *:not-first:border-border/50";

/** Thread details card (dropdown-glass, rounded-2xl). */
export const DETAILS_CARD = "dropdown-glass isolate overflow-hidden rounded-2xl";

/** Thread details row: h-8, 13px medium, soft hover. */
export const DETAILS_ROW =
  "flex h-8 w-full min-w-0 items-center gap-2.5 rounded-lg border border-transparent px-2.5 text-left text-[13px] font-medium text-foreground/80 hover:bg-black/[0.035] dark:hover:bg-white/[0.08]";
export const DETAILS_ICON = "size-4 shrink-0 text-muted-foreground";

/** Section label, like "Lineage · 1 running" / sidebar "Working". */
export const SECTION_LABEL = "flex h-7 items-center gap-2 px-1 text-xs font-medium text-muted-foreground";

/** Composer surface (ComposerSurface Host + outline). */
export const COMPOSER =
  "relative z-10 w-full rounded-2xl bg-card shadow-composer after:pointer-events-none after:absolute after:inset-0 after:rounded-[inherit] after:border after:border-black/8 dark:shadow-none dark:after:border-white/5";
