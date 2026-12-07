// Ported from DevBench apps/web/src/components/settings/ProviderInstanceCard.tsx.
// Same list row and editor structure, classes and icons. Mindpalace has exactly
// one instance per built-in provider, so display names, accent colors, project
// overrides, managed policies, environment variables, secrets, ACP sessions,
// custom models and favorites are not part of the card.
import { ArrowUpCircleIcon, CopyIcon, DownloadIcon } from "lucide-react";
import type { ReactElement, ReactNode } from "react";

import type { ProviderId, ProviderSettings, ProviderStatus } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { PROVIDER_LABEL, useProviders } from "../../lib/providers";
import { showToast } from "../../lib/store";
import { Button } from "../db/button";
import { useCopyToClipboard } from "../db/hooks/useCopyToClipboard";
import { Popover, PopoverPopup, PopoverTrigger } from "../db/popover";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "../db/select";
import { SettingsRow, SettingsSection } from "../db/settings/settingsLayout";
import { SharedTooltipTrigger } from "../db/shared-tooltip";
import { Spinner } from "../db/spinner";
import { Switch } from "../db/switch";
import { CodexSetupSection } from "./CodexSetupSection";
import { DraftInput } from "./DraftInput";
import { FoldedSettingsSection } from "./FoldedSettingsSection";
import { PROVIDER_MODELS, setHiddenModels, useHiddenModels } from "./modelPreferences";
import { ProviderAuthenticationSection } from "./ProviderAuthenticationSection";
import { ProviderInstallationRow, runProviderInstall } from "./ProviderInstallationRow";
import { ProviderInstanceIcon } from "./ProviderInstanceIcon";
import { ProviderModelsSection } from "./ProviderModelsSection";
import {
  getProviderStatusKey,
  getProviderSummary,
  getProviderVersionAdvisoryPresentation,
  getProviderVersionLabel,
  installProgressLabel,
  isInstallActive,
  PROVIDER_STATUS_STYLES,
  providerAuthLabel,
  type ProviderVersionAdvisory,
} from "./providerStatus";
import { ProviderAuthEmail } from "./RedactedSensitiveText";

export function ProviderStatusDiagnostic({
  detail,
  children,
}: {
  detail: string | null;
  children: ReactElement;
}) {
  if (!detail) return children;
  return <SharedTooltipTrigger render={children} label={detail} />;
}

// The popover and the Status row both offer the same update action, so the
// label, busy state and progress line live in one place.
export function ProviderVersionUpdateAction(props: {
  readonly advisory: ProviderVersionAdvisory;
  readonly isUpdating: boolean;
  readonly progress: string | null;
  readonly problem: string | null;
  readonly stretch: boolean;
  readonly onRun: () => void;
}) {
  const { advisory, isUpdating, progress, problem, stretch, onRun } = props;
  return (
    <>
      <Button
        type="button"
        size="xs"
        variant="outline"
        className={cn(stretch ? "w-full" : "w-fit")}
        disabled={isUpdating}
        onClick={onRun}
      >
        {isUpdating ? <Spinner /> : <DownloadIcon />}
        {isUpdating
          ? "Wird aktualisiert"
          : advisory.targetVersion
            ? `${getProviderVersionLabel(advisory.targetVersion)} installieren`
            : "Jetzt aktualisieren"}
      </Button>
      {progress || problem ? (
        <p
          aria-live="polite"
          className={cn(
            "text-xs leading-snug [overflow-wrap:anywhere]",
            problem ? "text-warning" : "text-muted-foreground",
          )}
        >
          {progress ?? problem}
        </p>
      ) : null}
    </>
  );
}

const EFFORT_OPTIONS = [
  { value: "", label: "CLI-Standard" },
  { value: "low", label: "Niedrig" },
  { value: "medium", label: "Mittel" },
  { value: "high", label: "Hoch" },
] as const;

/** Effort select in DevBench's ProviderSettingsForm "settings" layout. */
function EffortSelect({
  inputId,
  value,
  onChange,
}: {
  readonly inputId: string;
  readonly value: string;
  readonly onChange: (next: string) => void;
}) {
  const current = EFFORT_OPTIONS.find((option) => option.value === value);
  return (
    <Select value={value} onValueChange={(next) => onChange(String(next ?? ""))}>
      <SelectTrigger id={inputId} size="sm" className="w-full max-w-full @min-[32rem]/settings-row:w-56" aria-label="Denkaufwand">
        <SelectValue>{current?.label ?? value}</SelectValue>
      </SelectTrigger>
      <SelectPopup align="start" alignItemWithTrigger={false}>
        {EFFORT_OPTIONS.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}

/** A text field row in DevBench's ProviderSettingsForm "settings" layout. */
function ProviderSettingsTextRow({
  inputId,
  label,
  description,
  value,
  placeholder,
  onCommit,
}: {
  readonly inputId: string;
  readonly label: string;
  readonly description: string;
  readonly value: string;
  readonly placeholder: string;
  readonly onCommit: (next: string) => void;
}) {
  const descriptionId = `${inputId}-description`;
  return (
    <SettingsRow
      title={<label htmlFor={inputId}>{label}</label>}
      description={<span id={descriptionId}>{description}</span>}
      control={
        <div className="flex w-full min-w-0 flex-col gap-1 @min-[32rem]/settings-row:w-56">
          <DraftInput
            id={inputId}
            aria-describedby={descriptionId}
            size="sm"
            className="w-full max-w-full"
            value={value}
            placeholder={placeholder}
            onCommit={(next) => onCommit(next.trim())}
            spellCheck={false}
          />
        </div>
      }
    />
  );
}

function ProviderRuntimeFields({
  instanceId,
  settings,
  onUpdate,
}: {
  readonly instanceId: ProviderId;
  readonly settings: ProviderSettings;
  readonly onUpdate: (patch: Partial<ProviderSettings>) => void;
}) {
  const idPrefix = `provider-instance-${instanceId}`;
  return (
    <>
      <ProviderSettingsTextRow
        inputId={`${idPrefix}-binaryPath`}
        label="Programmpfad"
        description={`Pfad zur ${instanceId === "claude" ? "Claude" : "Codex"}-Programmdatei. Leer lassen für automatische Erkennung.`}
        value={settings.binaryPath}
        placeholder={instanceId}
        onCommit={(binaryPath) => onUpdate({ binaryPath })}
      />
      {instanceId === "codex" ? (
        <ProviderSettingsTextRow
          inputId={`${idPrefix}-homePath`}
          label="CODEX_HOME-Pfad"
          description="Eigenes Codex-Verzeichnis für Konfiguration und Anmeldung."
          value={settings.homePath}
          placeholder="~/.codex"
          onCommit={(homePath) => onUpdate({ homePath })}
        />
      ) : null}
      <SettingsRow
        title={<label htmlFor={`${idPrefix}-effort`}>Denkaufwand</label>}
        description={
          <span id={`${idPrefix}-effort-description`}>
            {instanceId === "claude" ? "Wird als --effort übergeben." : "Wird als model_reasoning_effort übergeben."} Mehr
            Aufwand dauert länger und verbraucht mehr Kontingent.
          </span>
        }
        control={
          <EffortSelect
            inputId={`${idPrefix}-effort`}
            value={settings.effortDefault}
            // Short tasks stay one step lighter than the default effort.
            onChange={(next) => onUpdate({ effortDefault: next, effortQuick: next === "high" ? "medium" : next })}
          />
        }
      />
    </>
  );
}

interface ProviderInstanceCardProps {
  readonly instanceId: ProviderId;
  readonly settings: ProviderSettings;
  readonly liveProvider: ProviderStatus | undefined;
  readonly mode: "list" | "editor";
  readonly selected?: boolean | undefined;
  readonly onSelect?: (() => void) | undefined;
  readonly readOnly?: boolean | undefined;
  readonly onUpdate: (patch: Partial<ProviderSettings>) => void;
  readonly headerAction?: ReactNode | undefined;
}

export function ProviderInstanceCard({
  instanceId,
  settings,
  liveProvider,
  mode,
  selected = false,
  onSelect,
  readOnly = false,
  onUpdate,
  headerAction,
}: ProviderInstanceCardProps) {
  const enabled = settings.enabled;
  const statusKey = getProviderStatusKey(liveProvider, enabled);
  const statusStyle = PROVIDER_STATUS_STYLES[statusKey];
  const summary = getProviderSummary(liveProvider, enabled);
  const authEmail = liveProvider?.auth.account?.trim();
  const isAuthenticated = enabled && liveProvider?.auth.status === "authenticated";
  const authLabel =
    enabled && liveProvider?.auth.status === "authenticated" ? (providerAuthLabel(liveProvider.auth) ?? null) : null;
  const versionLabel = getProviderVersionLabel(liveProvider?.version);
  const versionAdvisory = getProviderVersionAdvisoryPresentation(liveProvider, enabled);
  const updateCommand = versionAdvisory?.updateCommand ?? null;
  const install = useProviders((p) => p.install[instanceId]);
  const isUpdating = isInstallActive(install);
  const updateProgress = isUpdating ? installProgressLabel(install!) : null;
  const updateProblem = !isUpdating && install?.phase === "error" ? (install.message ?? null) : null;
  const VersionAdvisoryIcon = ArrowUpCircleIcon;
  const onRunVersionAction = readOnly ? undefined : () => void runProviderInstall(instanceId);
  const displayName = PROVIDER_LABEL[instanceId];
  const hiddenModels = useHiddenModels(instanceId);
  const { copyToClipboard } = useCopyToClipboard();

  const titleIconNode = (
    <ProviderInstanceIcon
      driverKind={instanceId}
      displayName={displayName}
      className="size-5"
      iconClassName="size-4 text-foreground/80"
    />
  );

  const titleTailNode = headerAction ? (
    <span className="inline-flex h-5 w-5 shrink-0 items-center justify-center">{headerAction}</span>
  ) : null;

  const versionCodeNode = versionLabel ? <code className="text-xs text-muted-foreground">{versionLabel}</code> : null;

  const statusDotNode =
    statusKey === "warning" || statusKey === "error" ? (
      <span className={cn("size-1.5 shrink-0 rounded-full", statusStyle.dot)} aria-hidden />
    ) : null;
  const needsAttention = statusKey === "warning" || statusKey === "error";
  // Mindpalace has no compatibility advisories, so the status detail is always inline.
  const statusDiagnostic: string | null = null;
  const inlineStatusDetail = summary.detail;
  const editorStatusNode =
    isAuthenticated && authEmail ? (
      <>
        {needsAttention ? statusDotNode : null}
        <span className="min-w-0 max-w-full">
          Angemeldet als <ProviderAuthEmail email={authEmail} />
        </span>
        {authLabel ? <span>· {authLabel}</span> : null}
        {inlineStatusDetail ? <span className="min-w-0 [overflow-wrap:anywhere]">· {inlineStatusDetail}</span> : null}
      </>
    ) : (
      <>
        {statusDotNode}
        <span>{summary.headline}</span>
        {inlineStatusDetail ? <span className="min-w-0 [overflow-wrap:anywhere]">· {inlineStatusDetail}</span> : null}
      </>
    );
  const versionAdvisoryNode = versionAdvisory ? (
    <Popover>
      <SharedTooltipTrigger
        render={
          <PopoverTrigger
            render={
              <Button
                type="button"
                size={mode === "list" ? "icon-micro" : "icon-xs"}
                variant="ghost-muted"
                className={mode === "list" ? "pointer-events-auto relative shrink-0" : undefined}
                aria-label={`${updateProgress ? "Wird aktualisiert" : versionAdvisory.title}, Details anzeigen`}
              >
                {updateProgress ? (
                  <Spinner tone="muted" {...(mode === "list" ? { size: "sm" as const } : {})} />
                ) : (
                  <VersionAdvisoryIcon className={cn(mode === "list" && "size-3.5")} />
                )}
              </Button>
            }
          />
        }
        label={updateProgress ? "Wird aktualisiert" : versionAdvisory.title}
      />
      <PopoverPopup side="bottom" align="end" width="md" aria-label={versionAdvisory.title}>
        <div className="grid min-w-0 gap-3">
          <div className="grid gap-0.5">
            <p className="text-sm font-semibold leading-tight text-foreground">{versionAdvisory.title}</p>
            <p
              className={cn(
                "text-xs leading-snug [overflow-wrap:anywhere]",
                versionAdvisory.emphasis === "strong" ? "text-warning" : "text-muted-foreground",
              )}
            >
              {versionAdvisory.detail}
            </p>
          </div>
          {onRunVersionAction ? (
            <ProviderVersionUpdateAction
              advisory={versionAdvisory}
              isUpdating={isUpdating}
              progress={updateProgress}
              problem={updateProblem}
              stretch
              onRun={onRunVersionAction}
            />
          ) : null}
          {onRunVersionAction && updateCommand ? (
            <div className="flex items-center gap-2 text-3xs font-medium uppercase tracking-wider text-muted-foreground">
              <span aria-hidden className="h-px flex-1 bg-border" />
              oder manuell aktualisieren mit
              <span aria-hidden className="h-px flex-1 bg-border" />
            </div>
          ) : null}
          {updateCommand ? (
            <div className="flex min-w-0 items-center gap-1 rounded-md border border-border/70 bg-muted/40 py-0.5 pr-0.5 pl-2">
              <code className="min-w-0 flex-1 truncate font-mono text-2xs text-foreground">{updateCommand}</code>
              <SharedTooltipTrigger
                render={
                  <Button
                    type="button"
                    size="icon-xs"
                    variant="ghost-muted"
                    className="shrink-0"
                    onClick={() => {
                      copyToClipboard(updateCommand);
                      showToast(`Update-Befehl für ${displayName} kopiert.`);
                    }}
                    aria-label="Update-Befehl kopieren"
                  >
                    <CopyIcon className="size-3" />
                  </Button>
                }
                label="Befehl kopieren"
              />
            </div>
          ) : null}
        </div>
      </PopoverPopup>
    </Popover>
  ) : null;

  if (mode === "list") {
    return (
      <div
        data-slot="settings-row"
        className={cn(
          "group relative flex min-h-18 items-center gap-3 px-3 py-3 transition-colors sm:px-4",
          selected ? "bg-foreground/[0.06]" : "hover:bg-muted/25",
        )}
      >
        <div
          className={cn(
            "pointer-events-none flex min-w-0 flex-1 items-start gap-3 rounded-md text-left transition-opacity",
            !enabled && !selected && "opacity-60 group-hover:opacity-100",
          )}
        >
          <button
            type="button"
            className="pointer-events-auto absolute inset-0 cursor-pointer rounded-md outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
            onClick={onSelect}
            aria-label={`${displayName} auswählen`}
            aria-pressed={selected}
          />
          {titleIconNode}
          <span className="min-w-0 flex-1">
            <span className="flex min-w-0 items-center gap-2">
              <span className="truncate text-sm font-medium text-foreground">{displayName}</span>
              {versionLabel ? (
                <code className="max-w-24 shrink-0 truncate text-xs text-muted-foreground">{versionLabel}</code>
              ) : null}
              {versionAdvisoryNode}
            </span>
            <span className="mt-0.5 flex items-start gap-1.5 text-xs leading-normal text-muted-foreground/80">
              {statusDotNode && !updateProgress ? (
                <span className="flex h-[1.45em] shrink-0 items-center">{statusDotNode}</span>
              ) : null}
              <ProviderStatusDiagnostic detail={statusDiagnostic}>
                <span
                  tabIndex={statusDiagnostic ? 0 : undefined}
                  aria-live="polite"
                  className="pointer-events-auto line-clamp-2 [overflow-wrap:anywhere]"
                >
                  {updateProgress ? (
                    `Wird aktualisiert · ${updateProgress}`
                  ) : (
                    <>
                      {summary.headline}
                      {needsAttention && inlineStatusDetail ? ` · ${inlineStatusDetail}` : null}
                    </>
                  )}
                </span>
              </ProviderStatusDiagnostic>
            </span>
          </span>
        </div>
        <span className="pointer-events-none relative flex h-5 shrink-0 items-center gap-1 *:pointer-events-auto">
          <Switch
            checked={enabled}
            disabled={readOnly}
            onCheckedChange={(checked) => onUpdate({ enabled: Boolean(checked) })}
            aria-label={`${displayName} aktivieren`}
          />
        </span>
      </div>
    );
  }

  const editorHeaderAction = (
    <div className="flex shrink-0 items-center gap-1.5">
      {versionCodeNode}
      {versionAdvisoryNode}
      <span
        inert={readOnly}
        aria-disabled={readOnly || undefined}
        // Empty, it would still add a flex gap and pull the version off the column edge.
        className={cn("inline-flex items-center gap-1 empty:hidden", readOnly && "opacity-50")}
      >
        {titleTailNode}
      </span>
    </div>
  );

  // Provider status gets its own row instead of hanging under the name field.
  const statusContent = (
    <>
      <ProviderStatusDiagnostic detail={statusDiagnostic}>
        <div tabIndex={statusDiagnostic ? 0 : undefined} className="flex min-w-0 flex-wrap items-baseline gap-x-1.5">
          {editorStatusNode}
        </div>
      </ProviderStatusDiagnostic>
      {versionAdvisory && onRunVersionAction ? (
        <div className="flex flex-wrap items-center gap-2 pt-1">
          <ProviderVersionUpdateAction
            advisory={versionAdvisory}
            isUpdating={isUpdating}
            progress={updateProgress}
            problem={updateProblem}
            stretch={false}
            onRun={onRunVersionAction}
          />
        </div>
      ) : null}
    </>
  );

  const runtimeFields = <ProviderRuntimeFields instanceId={instanceId} settings={settings} onUpdate={onUpdate} />;
  // DevBench folds the runtime of a Codex it manages itself; Mindpalace does the same for its managed copy.
  const foldRuntime = instanceId === "codex" && liveProvider?.source === "managed";

  return (
    <>
      <SettingsSection title={displayName} icon={titleIconNode} headerAction={editorHeaderAction}>
        <SettingsRow title="Status" status={statusContent} />
      </SettingsSection>

      <SettingsSection title="Einrichtung">
        {instanceId === "codex" ? (
          <CodexSetupSection provider={liveProvider} enabled={enabled} readOnly={readOnly} />
        ) : (
          <>
            {liveProvider ? (
              <ProviderAuthenticationSection provider={liveProvider} enabled={enabled} readOnly={readOnly} />
            ) : null}
            <ProviderInstallationRow id={instanceId} provider={liveProvider} readOnly={readOnly} />
          </>
        )}
      </SettingsSection>

      {foldRuntime ? (
        <div
          inert={readOnly}
          aria-disabled={readOnly || undefined}
          className={readOnly ? "opacity-50 select-none" : undefined}
        >
          <FoldedSettingsSection
            key={instanceId}
            id={`provider-instance-${instanceId}-runtime`}
            title="Laufzeit"
            headerPlacement="outside"
          >
            {runtimeFields}
          </FoldedSettingsSection>
        </div>
      ) : (
        <SettingsSection
          title="Laufzeit"
          inert={readOnly}
          aria-disabled={readOnly || undefined}
          className={readOnly ? "opacity-50 select-none" : undefined}
        >
          {runtimeFields}
        </SettingsSection>
      )}

      <SettingsSection title="Modelle">
        <div className="px-3 py-3 sm:px-4">
          <p className="mb-3 text-xs text-muted-foreground">
            Ausgeblendete Modelle erscheinen nicht in der Modellauswahl. Welches Modell verwendet wird, legst du unter
            Allgemein fest.
          </p>
          <ProviderModelsSection
            instanceId={instanceId}
            models={PROVIDER_MODELS[instanceId]}
            settings={settings}
            hiddenModels={hiddenModels}
            onHiddenModelsChange={(next) => setHiddenModels(instanceId, next)}
          />
        </div>
      </SettingsSection>
    </>
  );
}
