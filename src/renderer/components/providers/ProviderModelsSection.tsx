// Ported from DevBench apps/web/src/components/settings/ProviderModelsSection.tsx.
// Mindpalace has a fixed model list per provider and one model chooser (Allgemein),
// so custom models, favorites and manual ordering are gone. The row grid, group
// labels, bulk toggle and "shown in picker" switch are unchanged; the first column
// marks the models Mindpalace currently uses instead of favorites.
import { CheckIcon } from "lucide-react";
import { memo, useState } from "react";

import type { ProviderId, ProviderSettings } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { Button } from "../db/button";
import { SharedTooltipTrigger } from "../db/shared-tooltip";
import { Switch } from "../db/switch";
import { modelRoles, type ProviderModel } from "./modelPreferences";

function groupModelsForDisplay(
  models: ReadonlyArray<ProviderModel>,
  options: { readonly usedModels: ReadonlySet<string>; readonly hiddenModels: ReadonlySet<string> },
): ProviderModel[] {
  return [
    ...models.filter((model) => options.usedModels.has(model.slug)),
    ...models.filter((model) => !options.usedModels.has(model.slug) && !options.hiddenModels.has(model.slug)),
    ...models.filter((model) => !options.usedModels.has(model.slug) && options.hiddenModels.has(model.slug)),
  ];
}

function nextHiddenModelsForBulkToggle(
  models: ReadonlyArray<ProviderModel>,
  hiddenModels: ReadonlyArray<string>,
  usedModels: ReadonlySet<string>,
): string[] {
  const slugs = models.filter((model) => !usedModels.has(model.slug)).map((model) => model.slug);
  const slugSet = new Set(slugs);
  const allHidden = slugs.every((slug) => hiddenModels.includes(slug));
  if (allHidden) return hiddenModels.filter((slug) => !slugSet.has(slug));
  return [...new Set([...hiddenModels, ...slugs])];
}

interface ProviderModelsSectionProps {
  readonly instanceId: ProviderId;
  readonly models: ReadonlyArray<ProviderModel>;
  readonly settings: ProviderSettings;
  readonly hiddenModels: ReadonlyArray<string>;
  readonly onHiddenModelsChange: (next: ReadonlyArray<string>) => void;
}

export function ProviderModelsSection({
  instanceId,
  models,
  settings,
  hiddenModels,
  onHiddenModelsChange,
}: ProviderModelsSectionProps) {
  // A row toggled on its own keeps its placement until a bulk toggle or remount regroups the list.
  const [heldPlacements, setHeldPlacements] = useState<ReadonlyMap<string, boolean>>(() => new Map());
  const hiddenModelSet = new Set(hiddenModels);
  const usedModelSet = new Set(models.filter((model) => modelRoles(model, settings).length > 0).map((model) => model.slug));
  const placedHiddenSet = new Set(
    models.filter((model) => heldPlacements.get(model.slug) ?? hiddenModelSet.has(model.slug)).map((model) => model.slug),
  );
  const displayModels = groupModelsForDisplay(models, { usedModels: usedModelSet, hiddenModels: placedHiddenSet });
  const usedCount = displayModels.filter((model) => usedModelSet.has(model.slug)).length;
  const hiddenCount = displayModels.filter((model) => !usedModelSet.has(model.slug) && hiddenModelSet.has(model.slug)).length;
  const togglable = models.filter((model) => !usedModelSet.has(model.slug));
  const allTogglableHidden = togglable.length > 0 && togglable.every((model) => hiddenModels.includes(model.slug));

  const setHidden = (slug: string, hidden: boolean) => {
    if (hidden === hiddenModelSet.has(slug)) return;
    setHeldPlacements((current) => (current.has(slug) ? current : new Map(current).set(slug, hiddenModelSet.has(slug))));
    onHiddenModelsChange(hidden ? [...hiddenModels, slug] : hiddenModels.filter((model) => model !== slug));
  };

  const groupOf = (model: ProviderModel) =>
    usedModelSet.has(model.slug) ? "used" : placedHiddenSet.has(model.slug) ? "hidden" : "visible";

  const groupLabel = (label: string, isFirst: boolean) => (
    <div className={cn("px-2 pb-1.5 text-2xs text-muted-foreground", isFirst ? "pt-1" : "pt-5")}>{label}</div>
  );

  return (
    <div className="lg:flex lg:h-full lg:min-h-0 lg:flex-col">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          {togglable.length > 0 ? (
            <Button
              type="button"
              size="xs"
              variant="ghost-muted"
              onClick={() => {
                setHeldPlacements(new Map());
                onHiddenModelsChange(nextHiddenModelsForBulkToggle(models, hiddenModels, usedModelSet));
              }}
            >
              {allTogglableHidden ? "Alle einblenden" : "Alle ausblenden"}
            </Button>
          ) : null}
          <span className="text-xs text-muted-foreground">
            {models.length === 1 ? "1 Modell" : `${models.length} Modelle`}
            {usedCount > 0 ? ` · ${usedCount} verwendet` : ""}
            {hiddenCount > 0 ? ` · ${hiddenCount} ausgeblendet` : ""}
          </span>
        </div>
      </div>
      <div className="mt-2 -mx-2 max-h-64 overflow-y-auto lg:max-h-none lg:min-h-0 lg:flex-1">
        {displayModels.length === 0 ? (
          <p className="px-2 py-2 text-xs text-muted-foreground">Für diesen Provider sind keine Modelle bekannt.</p>
        ) : null}
        {displayModels.map((model, index) => {
          const group = groupOf(model);
          const previous = displayModels[index - 1];
          const startsGroup = previous === undefined || groupOf(previous) !== group;
          return (
            <div key={`${instanceId}:${model.slug}:group`}>
              {startsGroup && usedCount > 0 && group === "used" ? groupLabel("Verwendet", index === 0) : null}
              {startsGroup && usedCount > 0 && group === "visible" ? groupLabel("Alle", index === 0) : null}
              {startsGroup && group === "hidden" ? groupLabel("In der Auswahl ausgeblendet", index === 0) : null}
              <ProviderModelRow
                model={model}
                roles={modelRoles(model, settings)}
                isHidden={!usedModelSet.has(model.slug) && hiddenModelSet.has(model.slug)}
                onSetHidden={setHidden}
              />
            </div>
          );
        })}
      </div>
    </div>
  );
}

const ProviderModelRow = memo(function ProviderModelRow({
  model,
  roles,
  isHidden,
  onSetHidden,
}: {
  readonly model: ProviderModel;
  readonly roles: ReadonlyArray<string>;
  readonly isHidden: boolean;
  readonly onSetHidden: (slug: string, hidden: boolean) => void;
}) {
  const isUsed = roles.length > 0;
  const nameClassName = cn("text-xs", isHidden ? "text-muted-foreground" : "text-foreground/90");
  const pickerTooltip = isUsed
    ? "Verwendete Modelle bleiben in der Auswahl"
    : isHidden
      ? "In der Auswahl ausgeblendet"
      : "In der Auswahl sichtbar";

  return (
    <div
      data-model-slug={model.slug}
      className={cn(
        "grid h-7 grid-cols-[1.5rem_minmax(0,1fr)_auto_minmax(5.5rem,auto)_auto] items-center gap-2 rounded-md px-2 transition-colors hover:bg-muted/30",
        isHidden && "opacity-50",
      )}
    >
      <span className="flex size-6 items-center justify-center">
        {isUsed ? (
          <SharedTooltipTrigger
            render={<span tabIndex={0} className="flex items-center rounded-sm outline-none" />}
            label={`Wird verwendet: ${roles.join(" · ")}`}
          >
            <CheckIcon className="size-3 text-primary" aria-label="Wird verwendet" />
          </SharedTooltipTrigger>
        ) : null}
      </span>
      <span className="flex min-w-0 items-baseline gap-2">
        <SharedTooltipTrigger
          render={<span tabIndex={0} className="flex min-w-0 items-baseline gap-2 overflow-hidden" />}
          label={
            <>
              <div>{model.name}</div>
              {model.name !== model.slug ? <code className="font-mono text-2xs text-muted-foreground">{model.slug}</code> : null}
            </>
          }
          align="start"
        >
          <span className={cn(nameClassName, "max-w-full shrink-0 truncate")}>{model.name}</span>
          {model.name !== model.slug ? (
            <code className="truncate font-mono text-2xs text-muted-foreground/70">{model.slug}</code>
          ) : null}
        </SharedTooltipTrigger>
      </span>
      <span className="text-2xs text-muted-foreground/70">
        {roles.length > 0 ? <span className="hidden sm:inline">{roles.join(" · ")}</span> : null}
      </span>
      <span className="flex shrink-0 items-center justify-end gap-0.5" />
      {/* Disabled switches receive no pointer events; wrap the tooltip trigger. */}
      <SharedTooltipTrigger render={<span className="flex shrink-0 items-center" />} label={pickerTooltip}>
        <Switch
          size="sm"
          checked={!isHidden}
          disabled={isUsed}
          onCheckedChange={(checked) => onSetHidden(model.slug, !checked)}
          aria-label={`${model.name} in der Modellauswahl anzeigen`}
        />
      </SharedTooltipTrigger>
    </div>
  );
});
