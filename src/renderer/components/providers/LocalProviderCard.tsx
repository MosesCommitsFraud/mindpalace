// "Lokales Modell": list row and editor for the OpenAI-compatible server (e.g. Talos/vLLM).
// Same structure, classes and row layout as ProviderInstanceCard (DevBench's ProviderInstanceCard);
// the setup fields follow DevBench's custom text generator form (Base URL, API key, Name) and
// its ServerIcon for self-hosted endpoints.
import { ImageIcon, PlugZapIcon, Trash2Icon } from "lucide-react";
import { useEffect, useState } from "react";

import type { LocalProviderSettings, ProviderStatus } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { iconKeyLabel } from "../../../shared/modelIcons";
import { localEffortLabel, PROVIDER_LABEL, refreshLocalCaps, refreshLocalModels, refreshStatus, useLocalAutoIcon, useLocalModelCaps, useLocalModels } from "../../lib/providers";
import { showToast } from "../../lib/store";
import { Button } from "../db/button";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "../db/select";
import { SettingsRow, SettingsSection } from "../db/settings/settingsLayout";
import { Spinner } from "../db/spinner";
import { Switch } from "../db/switch";
import { DraftInput } from "./DraftInput";
import { localModelList, setHiddenModels, useHiddenModels } from "./modelPreferences";
import { ProviderInstanceIcon } from "./ProviderInstanceIcon";
import { ProviderModelsSection } from "./ProviderModelsSection";
import { PROVIDER_STATUS_STYLES, type ProviderStatusKey } from "./providerStatus";

const AUTO_MODEL = "__auto__";

function localStatusKey(provider: ProviderStatus | undefined, settings: LocalProviderSettings): ProviderStatusKey {
  if (!settings.enabled) return "disabled";
  if (!settings.baseUrl) return "neutral";
  if (!provider) return "warning";
  if (!provider.installed) return "error";
  return provider.message ? "warning" : "ready";
}

function localSummary(provider: ProviderStatus | undefined, settings: LocalProviderSettings): { headline: string; detail: string | null } {
  if (!settings.baseUrl) return { headline: "Nicht eingerichtet", detail: "Server-URL unter Einrichtung eintragen." };
  if (!provider) return { headline: "Prüfe Verbindung", detail: null };
  if (!settings.enabled) return { headline: "Deaktiviert", detail: null };
  if (!provider.installed) return { headline: "Nicht erreichbar", detail: provider.message ?? null };
  return { headline: provider.version ? `Verbunden · ${provider.version}` : "Verbunden", detail: provider.message ?? null };
}

/** A text field row in DevBench's ProviderSettingsForm "settings" layout. */
function LocalTextRow(props: {
  readonly inputId: string;
  readonly label: string;
  readonly description: string;
  readonly value: string;
  readonly placeholder: string;
  readonly type?: "text" | "password";
  readonly onCommit: (next: string) => void;
}) {
  const descriptionId = `${props.inputId}-description`;
  return (
    <SettingsRow
      title={<label htmlFor={props.inputId}>{props.label}</label>}
      description={<span id={descriptionId}>{props.description}</span>}
      control={
        <div className="flex w-full min-w-0 flex-col gap-1 @min-[32rem]/settings-row:w-56">
          <DraftInput
            id={props.inputId}
            aria-describedby={descriptionId}
            size="sm"
            className="w-full max-w-full"
            type={props.type ?? "text"}
            autoComplete="off"
            value={props.value}
            placeholder={props.placeholder}
            onCommit={(next) => props.onCommit(next.trim())}
            spellCheck={false}
          />
        </div>
      }
    />
  );
}

function LocalModelSelect(props: {
  readonly inputId: string;
  readonly value: string;
  readonly models: ReadonlyArray<string>;
  readonly onChange: (next: string) => void;
}) {
  const options = localModelList(props.models, props.value);
  // No list from the server: free text, so a model can still be set by hand.
  if (props.models.length === 0) {
    return (
      <DraftInput
        id={props.inputId}
        size="sm"
        className="w-full max-w-full @min-[32rem]/settings-row:w-56"
        value={props.value}
        placeholder="Modell-ID"
        onCommit={(next) => props.onChange(next.trim())}
        spellCheck={false}
      />
    );
  }
  return (
    <Select value={props.value || AUTO_MODEL} onValueChange={(next) => props.onChange(next === AUTO_MODEL || next == null ? "" : String(next))}>
      <SelectTrigger id={props.inputId} size="sm" className="w-full max-w-full @min-[32rem]/settings-row:w-56" aria-label="Modell">
        <SelectValue>{props.value || "Automatisch (erstes Modell)"}</SelectValue>
      </SelectTrigger>
      <SelectPopup align="start" alignItemWithTrigger={false}>
        <SelectItem value={AUTO_MODEL}>Automatisch (erstes Modell)</SelectItem>
        {options.map((model) => (
          <SelectItem key={model.slug} value={model.value}>
            {model.name}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}

const SERVER_EFFORT = "__server__";

/** Reasoning effort with the levels measured for the model (electron/localCaps.ts), like ProviderEffortRow. */
function LocalEffortRow(props: {
  readonly inputId: string;
  readonly model: string;
  readonly efforts: ReadonlyArray<string>;
  readonly effortDefault: string | null;
  readonly value: string;
  readonly onChange: (next: string) => void;
}) {
  const value = props.efforts.includes(props.value) ? props.value : "";
  const serverLabel = props.effortDefault ? `Modell-Standard (${localEffortLabel(props.effortDefault)})` : "Modell-Standard";
  return (
    <SettingsRow
      title={<label htmlFor={props.inputId}>Denkaufwand</label>}
      description={`Vom Server gemessene Stufen für ${props.model}, als reasoning_effort übergeben. Mehr Aufwand dauert länger.`}
      control={
        <Select value={value || SERVER_EFFORT} onValueChange={(next) => props.onChange(next === SERVER_EFFORT || next == null ? "" : String(next))}>
          <SelectTrigger id={props.inputId} size="sm" className="w-full max-w-full @min-[32rem]/settings-row:w-56" aria-label="Denkaufwand">
            <SelectValue>{value ? localEffortLabel(value) : serverLabel}</SelectValue>
          </SelectTrigger>
          <SelectPopup align="start" alignItemWithTrigger={false}>
            <SelectItem value={SERVER_EFFORT}>{serverLabel}</SelectItem>
            {props.efforts.map((e) => (
              <SelectItem key={e} value={e}>
                {localEffortLabel(e)}
              </SelectItem>
            ))}
          </SelectPopup>
        </Select>
      }
    />
  );
}

interface LocalProviderCardProps {
  readonly settings: LocalProviderSettings;
  readonly liveProvider: ProviderStatus | undefined;
  readonly mode: "list" | "editor";
  readonly selected?: boolean | undefined;
  readonly onSelect?: (() => void) | undefined;
  readonly onUpdate: (patch: Partial<LocalProviderSettings>) => void;
}

export function LocalProviderCard({ settings, liveProvider, mode, selected = false, onSelect, onUpdate }: LocalProviderCardProps) {
  const enabled = settings.enabled;
  const statusKey = localStatusKey(liveProvider, settings);
  const statusStyle = PROVIDER_STATUS_STYLES[statusKey];
  const summary = localSummary(liveProvider, settings);
  const displayName = settings.displayName || PROVIDER_LABEL.local;
  const needsAttention = statusKey === "warning" || statusKey === "error";
  const statusDotNode = needsAttention ? <span className={cn("size-1.5 shrink-0 rounded-full", statusStyle.dot)} aria-hidden /> : null;

  const titleIconNode = (
    <ProviderInstanceIcon driverKind="local" displayName={displayName} className="size-5" iconClassName="size-4 text-foreground/80" />
  );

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
            </span>
            <span className="mt-0.5 flex items-start gap-1.5 text-xs leading-normal text-muted-foreground/80">
              {statusDotNode ? <span className="flex h-[1.45em] shrink-0 items-center">{statusDotNode}</span> : null}
              <span aria-live="polite" className="pointer-events-auto line-clamp-2 [overflow-wrap:anywhere]">
                {enabled || !settings.baseUrl ? summary.headline : "Deaktiviert"}
                {needsAttention && summary.detail ? ` · ${summary.detail}` : null}
              </span>
            </span>
          </span>
        </div>
        <span className="pointer-events-none relative flex h-5 shrink-0 items-center gap-1 *:pointer-events-auto">
          <Switch
            checked={enabled}
            onCheckedChange={(checked) => onUpdate({ enabled: Boolean(checked) })}
            aria-label={`${displayName} aktivieren`}
          />
        </span>
      </div>
    );
  }

  return <LocalProviderEditor settings={settings} liveProvider={liveProvider} onUpdate={onUpdate} titleIconNode={titleIconNode} />;
}

function LocalProviderEditor({
  settings,
  liveProvider,
  onUpdate,
  titleIconNode,
}: {
  readonly settings: LocalProviderSettings;
  readonly liveProvider: ProviderStatus | undefined;
  readonly onUpdate: (patch: Partial<LocalProviderSettings>) => void;
  readonly titleIconNode: React.ReactNode;
}) {
  const idPrefix = "provider-instance-local";
  const displayName = settings.displayName || PROVIDER_LABEL.local;
  const statusKey = localStatusKey(liveProvider, settings);
  const summary = localSummary(liveProvider, settings);
  const models = useLocalModels();
  const hiddenModels = useHiddenModels("local");
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (settings.baseUrl) void refreshLocalModels();
  }, [settings.baseUrl, settings.apiKey]);

  const testConnection = async () => {
    setTesting(true);
    try {
      await Promise.all([refreshStatus(), refreshLocalModels(), refreshLocalCaps(true)]);
    } finally {
      setTesting(false);
    }
  };

  const pickIcon = async () => {
    const res = await window.mindpalace.providers.pickLocalIcon();
    if (!res) return;
    if (!res.ok) return showToast(res.error);
    onUpdate({ iconDataUrl: res.dataUrl });
  };

  const needsAttention = statusKey === "warning" || statusKey === "error";
  const statusContent = (
    <div className="flex min-w-0 flex-wrap items-baseline gap-x-1.5">
      {needsAttention ? <span className={cn("size-1.5 shrink-0 rounded-full", PROVIDER_STATUS_STYLES[statusKey].dot)} aria-hidden /> : null}
      <span>{summary.headline}</span>
      {summary.detail ? <span className="min-w-0 [overflow-wrap:anywhere]">· {summary.detail}</span> : null}
    </div>
  );

  const effectiveModel = settings.model || models.list[0] || "";
  const modelRows = localModelList(models.list, settings.model);
  const caps = useLocalModelCaps(effectiveModel);
  const autoIcon = useLocalAutoIcon(effectiveModel);
  const autoIconLabel = autoIcon?.kind === "brand" ? iconKeyLabel(autoIcon.key) : autoIcon?.kind === "image" && caps?.org ? caps.org : null;

  return (
    <>
      <SettingsSection
        title={displayName}
        icon={titleIconNode}
        headerAction={
          liveProvider?.installed && liveProvider.version ? (
            <code className="text-xs text-muted-foreground">{liveProvider.version}</code>
          ) : undefined
        }
      >
        <SettingsRow
          title="Status"
          status={statusContent}
          control={
            <Button size="sm" variant="outline" disabled={testing || !settings.baseUrl} onClick={() => void testConnection()}>
              {testing ? <Spinner /> : <PlugZapIcon />}
              Verbindung testen
            </Button>
          }
        />
      </SettingsSection>

      <SettingsSection title="Einrichtung">
        <LocalTextRow
          inputId={`${idPrefix}-baseUrl`}
          label="Server-URL"
          description="Adresse des OpenAI-kompatiblen Servers (vLLM, Ollama, LM Studio …). Ohne Pfad wird /v1 ergänzt."
          value={settings.baseUrl}
          placeholder="http://localhost:8000/v1"
          onCommit={(baseUrl) => onUpdate({ baseUrl })}
        />
        <LocalTextRow
          inputId={`${idPrefix}-displayName`}
          label="Anzeigename"
          description="So heißt das Modell in Mindpalace, z. B. in der Anbieterauswahl."
          value={settings.displayName}
          placeholder="Talos"
          onCommit={(next) => onUpdate({ displayName: next || "Talos" })}
        />
        <SettingsRow
          title={<label htmlFor={`${idPrefix}-model`}>Modell</label>}
          description={
            models.list.length > 0
              ? "Vom Server gemeldete Modelle. „Automatisch“ nimmt das erste."
              : "Der Server meldet keine Modelle – Modell-ID von Hand eintragen."
          }
          control={
            <div className="flex w-full min-w-0 items-center gap-2 @min-[32rem]/settings-row:w-56">
              <LocalModelSelect
                inputId={`${idPrefix}-model`}
                value={settings.model}
                models={models.list}
                onChange={(model) => onUpdate({ model })}
              />
            </div>
          }
        />
        {caps && caps.efforts.length > 0 ? (
          <LocalEffortRow
            inputId={`${idPrefix}-effort`}
            model={effectiveModel}
            efforts={caps.efforts}
            effortDefault={caps.effortDefault}
            value={settings.effortDefault}
            onChange={(effortDefault) => {
              // Short tasks (formulating, chat) stay at most at the model's own default level.
              const cap = caps.effortDefault ? caps.efforts.indexOf(caps.effortDefault) : -1;
              const i = caps.efforts.indexOf(effortDefault);
              const effortQuick = effortDefault && cap >= 0 && i > cap ? caps.efforts[cap] : effortDefault;
              onUpdate({ effortDefault, effortQuick });
            }}
          />
        ) : null}
        <LocalTextRow
          inputId={`${idPrefix}-apiKey`}
          label="API-Schlüssel"
          description="Optional. Wird als Bearer-Token mitgeschickt."
          type="password"
          value={settings.apiKey}
          placeholder="Nicht nötig"
          onCommit={(apiKey) => onUpdate({ apiKey })}
        />
        <SettingsRow
          title="Icon"
          description="Wird am Modellnamen erkannt (wie in Talos). Eigenes Icon optional: PNG, SVG, JPG oder WebP bis 256 KB."
          status={
            settings.iconDataUrl ? (
              <span className="inline-flex items-center gap-2">
                <img src={settings.iconDataUrl} alt="" className="size-5 rounded-[3px] object-contain" />
                <span className="text-xs text-muted-foreground">Eigenes Icon</span>
              </span>
            ) : autoIconLabel ? (
              <span className="inline-flex items-center gap-2">
                {titleIconNode}
                <span className="text-xs text-muted-foreground">Automatisch erkannt: {autoIconLabel}</span>
              </span>
            ) : undefined
          }
          control={
            <>
              {settings.iconDataUrl ? (
                <Button size="sm" variant="ghost" onClick={() => onUpdate({ iconDataUrl: "" })}>
                  <Trash2Icon />
                  Entfernen
                </Button>
              ) : null}
              <Button size="sm" variant="outline" onClick={() => void pickIcon()}>
                <ImageIcon />
                Icon wählen …
              </Button>
            </>
          }
        />
      </SettingsSection>

      <SettingsSection title="Modelle">
        <div className="px-3 py-3 sm:px-4">
          <p className="mb-3 text-xs text-muted-foreground">
            {modelRows.length > 0
              ? "Ausgeblendete Modelle erscheinen nicht in der Modellauswahl. Welches Modell verwendet wird, legst du oben oder unter Allgemein fest."
              : models.loading
                ? "Modelle werden abgerufen …"
                : "Keine Modelle – Server-URL eintragen und Verbindung testen."}
          </p>
          {modelRows.length > 0 ? (
            <ProviderModelsSection
              instanceId="local"
              models={modelRows}
              settings={{ ...settings, modelQuick: effectiveModel, modelDefault: effectiveModel }}
              hiddenModels={hiddenModels}
              onHiddenModelsChange={(next) => setHiddenModels("local", next)}
            />
          ) : null}
        </div>
      </SettingsSection>
    </>
  );
}
