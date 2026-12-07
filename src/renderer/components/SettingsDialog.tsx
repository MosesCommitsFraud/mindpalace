import { Component, useEffect, useState, type ComponentType, type ReactNode } from "react";
import { BarChart3Icon, BotIcon, ChevronRightIcon, DownloadIcon, InfoIcon, BellIcon, LogInIcon, MicIcon, PaletteIcon, SearchIcon, Settings2Icon, XIcon } from "lucide-react";
import type { ProviderId, ProviderSettings, ProviderStatus } from "../../shared/api";
import { cn } from "../lib/cn";
import { installCli, PROVIDER_IDS, providerLabel, refreshLocalModels, refreshStatus, refreshUsage, useLocalModels, useProviders } from "../lib/providers";
import { localModelList } from "./providers/modelPreferences";
import { catalogModels, findCatalogModel } from "../../shared/modelCatalog";
import { DEFAULT_UI_SIZE, flushSave, loadFromDisk, setUi, showToast, UI_SIZES, updateSettings, useStore } from "../lib/store";
import { setView, useView, type ViewState } from "../lib/view";
import { AppModal } from "./db/AppModal";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { SettingsGroup } from "./db/settings/SettingsGroup";
import { SettingsPageContainer, SettingsRow, SettingsSection } from "./db/settings/settingsLayout";
import { Spinner } from "./db/spinner";
import { Switch } from "./db/switch";
import { relativeTime } from "./format";
import { Hint } from "./Hint";
import { ProviderIcon } from "./ProviderIcon";
import { SimpleSelect } from "./SimpleSelect";
import { updateLabel } from "./SidebarFooter";
import { UsageSettingsPage } from "./usage";
import { ProvidersSettingsPage } from "./providers";
import { ThemeLibrary } from "./settings/ThemeSettings";
import { DictationSettingsPage } from "./DictationSettings";
import { NotificationSettingsPage } from "./NotificationSettings";

type Tab = Exclude<ViewState["settingsOpen"], false>;

const NAV: { id: Tab; label: string; icon: ComponentType<{ className?: string }> }[] = [
  { id: "general", label: "Allgemein", icon: Settings2Icon },
  { id: "appearance", label: "Darstellung", icon: PaletteIcon },
  { id: "providers", label: "Provider", icon: BotIcon },
  { id: "usage", label: "Nutzung", icon: BarChart3Icon },
  { id: "dictation", label: "Diktieren", icon: MicIcon },
  { id: "notifications", label: "Benachrichtigungen", icon: BellIcon },
  { id: "updates", label: "Über & Updates", icon: InfoIcon },
];

/** Keeps a broken page from blanking the whole modal. */
export class ErrorBoundary extends Component<{ children: ReactNode; resetKey?: string }, { error: Error | null; key?: string }> {
  state: { error: Error | null; key?: string } = { error: null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  componentDidUpdate() {
    if (this.state.error && this.state.key !== this.props.resetKey) this.setState({ error: null, key: this.props.resetKey });
  }
  componentDidCatch(error: Error) {
    console.error(error);
    this.setState({ key: this.props.resetKey });
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="flex flex-1 flex-col items-start gap-2 p-6">
        <p className="text-sm font-medium text-foreground">Diese Ansicht konnte nicht angezeigt werden.</p>
        <code className="max-w-full text-xs [overflow-wrap:anywhere] text-muted-foreground">{this.state.error.message}</code>
        <Button size="sm" variant="outline" onClick={() => location.reload()}>
          Neu laden
        </Button>
      </div>
    );
  }
}

export function SettingsDialog() {
  const open = useView((v) => v.settingsOpen);
  const tab: Tab = open || "general";
  const [query, setQuery] = useState("");
  useEffect(() => {
    if (open === "providers") void refreshStatus();
    if (open === "usage") void refreshUsage();
  }, [open]);
  const close = () => setView({ settingsOpen: false });
  const visible = NAV.filter((n) => !query || n.label.toLowerCase().includes(query.toLowerCase()));
  const current = NAV.find((n) => n.id === tab)!;

  return (
    <AppModal open={!!open} onClose={close} label="Einstellungen">
      <div className="relative flex min-h-0 flex-1">
        <nav className="flex w-60 shrink-0 flex-col border-e bg-sidebar text-sidebar-foreground max-[759px]:w-12">
          <div className="flex flex-col gap-2 p-2">
            <div className="flex h-8 items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-sidebar-muted-foreground hover:bg-sidebar-row-hover hover:text-sidebar-foreground max-[759px]:hidden">
              <SearchIcon className="size-4 shrink-0 text-sidebar-muted-foreground/80" />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Suchen"
                className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-sidebar-muted-foreground"
              />
              {query && (
                <Button size="icon-micro" variant="ghost-muted" aria-label="Suche leeren" onClick={() => setQuery("")}>
                  <XIcon className="size-3" />
                </Button>
              )}
            </div>
            <ul className="flex w-full min-w-0 flex-col gap-1">
              {visible.map((n) => (
                <li key={n.id}>
                  <button
                    data-active={tab === n.id}
                    onClick={() => setView({ settingsOpen: n.id })}
                    title={n.label}
                    className="flex h-8 w-full cursor-pointer items-center gap-(--sidebar-control-gap) overflow-hidden rounded-(--control-radius) px-(--sidebar-row-content-inset) py-1.5 text-left text-sm font-medium text-sidebar-muted-foreground/80 outline-hidden hover:bg-sidebar-row-hover hover:text-sidebar-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring data-[active=true]:bg-sidebar-row-selected data-[active=true]:text-sidebar-foreground max-[759px]:justify-center max-[759px]:px-0"
                  >
                    <n.icon className="size-4 h-5 shrink-0 text-(--sidebar-icon-color)" />
                    <span className="truncate max-[759px]:sr-only">{n.label}</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </nav>
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <header className="flex h-12 shrink-0 items-center gap-3 border-b ps-5 pe-2">
            <nav aria-label="Breadcrumb" className="flex min-w-0 items-center gap-1.5 text-sm">
              <span className="text-muted-foreground">Einstellungen</span>
              <ChevronRightIcon className="size-3.5 text-muted-foreground/70" />
              <span className="truncate font-medium text-foreground">{current.label}</span>
            </nav>
            <div className="ms-auto flex shrink-0 items-center gap-1">
              <Button size="icon-sm" variant="ghost-muted" aria-label="Schließen" onClick={close}>
                <XIcon />
              </Button>
            </div>
          </header>
          <div className="flex min-h-0 flex-1 flex-col">
            <ErrorBoundary resetKey={tab}>
              {tab === "general" && <GeneralSettings />}
              {tab === "appearance" && <AppearanceSettings />}
              {tab === "providers" && <ProvidersSettingsPage />}
              {tab === "usage" && <UsageSettingsPage />}
              {tab === "dictation" && <DictationSettingsPage />}
              {tab === "updates" && <UpdateSettings />}
              {tab === "notifications" && <NotificationSettingsPage />}
            </ErrorBoundary>
          </div>
        </div>
      </div>
    </AppModal>
  );
}

/* ---------------- Allgemein ---------------- */

const MODEL_OPTIONS: Record<ProviderId, { value: string; label: string; quick: string; full: string }[]> = {
  claude: [
    { value: "auto", label: "Automatisch (empfohlen)", quick: "haiku", full: "sonnet" },
    { value: "haiku", label: "Haiku (schnell)", quick: "haiku", full: "haiku" },
    { value: "sonnet", label: "Sonnet (ausgewogen)", quick: "sonnet", full: "sonnet" },
    { value: "opus", label: "Opus (gründlich)", quick: "opus", full: "opus" },
  ],
  codex: [
    { value: "auto", label: "Automatisch (empfohlen)", quick: "", full: "" },
    { value: "gpt-5.4-mini", label: "GPT-5.4 mini (schnell)", quick: "gpt-5.4-mini", full: "gpt-5.4-mini" },
    { value: "gpt-5.5", label: "GPT-5.5 (gründlich)", quick: "gpt-5.5", full: "gpt-5.5" },
  ],
  // The local model's options come from the server (GET /models), see GeneralSettings.
  local: [],
};

function currentModelChoice(id: ProviderId, ps: ProviderSettings): string {
  const hit = MODEL_OPTIONS[id].find((o) => o.quick === ps.modelQuick && o.full === ps.modelDefault);
  return hit?.value ?? "custom";
}

/** Options for the fallback model: "" keeps the provider's own setting, then its current models. */
function fallbackModelOptions(
  id: ProviderId,
  current: string,
  providers: Record<ProviderId, ProviderSettings & { model?: string }>,
  localList: string[],
): { value: string; label: string }[] {
  const own =
    id === "local"
      ? providers.local.model || localList[0] || ""
      : findCatalogModel(id, providers[id].modelDefault)?.name || providers[id].modelDefault || "CLI-Standard";
  const out = [{ value: "", label: own ? `Eingestelltes Modell (${own})` : "Eingestelltes Modell" }];
  const models =
    id === "local"
      ? localModelList(localList, current).map((m) => ({ value: m.value, label: m.name }))
      : catalogModels(id)
          .filter((m) => m.status === "current" || m.slug === current)
          .map((m) => ({ value: m.slug, label: m.name }));
  if (current && !models.some((m) => m.value === current)) models.unshift({ value: current, label: current });
  return [...out, ...models];
}

function GeneralSettings() {
  const s = useStore((st) => st.settings)!;
  const active = s.activeProvider;
  const ps = s.providers[active];
  const localModels = useLocalModels();
  const fallback = s.fallbackProvider && s.fallbackProvider !== active ? s.fallbackProvider : null;
  useEffect(() => {
    if (active === "local" || fallback === "local") void refreshLocalModels();
  }, [active, fallback]);
  const isLocal = active === "local";
  const choice = isLocal ? s.providers.local.model : currentModelChoice(active, ps);
  const options = isLocal
    ? [
        { value: "", label: "Automatisch (erstes Modell)" },
        ...localModelList(localModels.list, s.providers.local.model).map((m) => ({ value: m.value, label: m.name })),
      ]
    : MODEL_OPTIONS[active].map((o) => ({ value: o.value, label: o.label }));
  if (!isLocal && choice === "custom") options.push({ value: "custom", label: `Eigenes Modell (${ps.modelDefault || ps.modelQuick})` });

  async function changeFolder() {
    const dir = await window.mindpalace.storage.pickFolder();
    if (!dir) return;
    await flushSave();
    await updateSettings({ dataDir: dir });
    await loadFromDisk();
    showToast(`Datenordner: ${dir}`);
  }

  return (
    <SettingsPageContainer>
      <SettingsSection title="KI">
        <SettingsRow
          title="Anbieter"
          description="Formuliert Notizen aus, schlägt Schritte vor und fasst Themen zusammen."
          control={
            <SimpleSelect
              className="w-full sm:w-48"
              value={active}
              onChange={(v) => void updateSettings({ activeProvider: v })}
              options={PROVIDER_IDS.map((id) => ({
                value: id,
                label: (
                  <span className="inline-flex min-w-0 items-center gap-2">
                    <ProviderIcon id={id} size={14} className={id === "claude" ? undefined : "text-foreground/80"} />
                    <span className="truncate">{providerLabel(id, s)}</span>
                  </span>
                ),
              }))}
            />
          }
        />
        <SettingsRow
          title="Modell"
          description={
            isLocal
              ? `Die Modelle meldet der Server unter ${s.providers.local.baseUrl || "der Server-URL"}.`
              : "„Automatisch“ nimmt ein schnelles Modell fürs Ausformulieren und ein stärkeres fürs Zusammenfassen."
          }
          control={
            <SimpleSelect
              className="w-full sm:w-48"
              value={choice}
              onChange={(v) => {
                if (isLocal) {
                  void updateSettings({ providers: { ...s.providers, local: { ...s.providers.local, model: v } } });
                  return;
                }
                const o = MODEL_OPTIONS[active].find((x) => x.value === v);
                if (o) void updateSettings({ providers: { ...s.providers, [active]: { ...ps, modelQuick: o.quick, modelDefault: o.full } } });
              }}
              options={options}
            />
          }
        />
        <SettingsRow
          title="Ausweichen auf"
          description={`Ist ${providerLabel(active, s)} nicht erreichbar oder schlägt fehl, antwortet dieser Anbieter.`}
          control={
            <SimpleSelect
              className="w-full sm:w-48"
              value={s.fallbackProvider && s.fallbackProvider !== active ? s.fallbackProvider : "none"}
              onChange={(v) => void updateSettings({ fallbackProvider: v === "none" ? null : (v as ProviderId) })}
              options={[
                { value: "none", label: "Nicht ausweichen" },
                ...PROVIDER_IDS.filter((id) => id !== active).map((id) => ({
                  value: id,
                  label: (
                    <span className="inline-flex min-w-0 items-center gap-2">
                      <ProviderIcon id={id} size={14} className={id === "claude" ? undefined : "text-foreground/80"} />
                      <span className="truncate">
                        {providerLabel(id, s)}
                        {s.providers[id].enabled ? "" : " (deaktiviert)"}
                      </span>
                    </span>
                  ),
                })),
              ]}
            />
          }
        />
        {fallback && (
          <SettingsRow
            title="Ausweichmodell"
            description={`Welches Modell von ${providerLabel(fallback, s)} beim Ausweichen antwortet.`}
            control={
              <SimpleSelect
                className="w-full sm:w-64"
                value={s.fallbackModel}
                onChange={(v) => void updateSettings({ fallbackModel: v })}
                options={fallbackModelOptions(fallback, s.fallbackModel, s.providers, localModels.list)}
              />
            }
          />
        )}
      </SettingsSection>
      <SettingsSection title="Speicherort">
        <SettingsRow
          title="Datenordner"
          description="Hier liegen deine Einträge, eine lesbare Markdown-Datei pro Thema und tägliche Sicherungen."
          status={<code className="text-xs [overflow-wrap:anywhere]">{s.dataDir}</code>}
          control={
            <>
              <Button size="sm" variant="ghost" onClick={() => void window.mindpalace.storage.openFolder()}>
                Öffnen
              </Button>
              <Button size="sm" variant="outline" onClick={() => void changeFolder()}>
                Ändern …
              </Button>
            </>
          }
        />
        <SettingsRow
          title="Markdown-Kopie"
          description="Schreibt bei jeder Änderung eine .md-Datei pro Hauptthema in den Datenordner."
          control={<Switch checked={s.markdownMirror} onCheckedChange={(v) => void updateSettings({ markdownMirror: !!v })} aria-label="Markdown-Kopie" />}
        />
      </SettingsSection>
    </SettingsPageContainer>
  );
}

/* ---------------- Darstellung ---------------- */

function AppearanceSettings() {
  const s = useStore((st) => st.settings)!;
  const uiSize = useStore((st) => st.ui.uiSize) ?? DEFAULT_UI_SIZE;
  return (
    <SettingsPageContainer>
      <SettingsSection title="Größe">
        <SettingsRow
          title="Schrift und Abstände"
          description="Skaliert Text, Zeilen und Abstände in der ganzen App: kompakt für mehr Übersicht, größer für bessere Lesbarkeit."
          control={
            <SimpleSelect
              className="w-full sm:w-48"
              value={String(uiSize)}
              onChange={(v) => setUi({ uiSize: Number(v) })}
              options={UI_SIZES.map((o) => ({ value: String(o.value), label: o.label }))}
            />
          }
        />
      </SettingsSection>
      <SettingsSection id="appearance" title="Darstellung" variant="plain" hideTitle>
        <ThemeLibrary settings={s} />
      </SettingsSection>
    </SettingsPageContainer>
  );
}

/* ---------------- Über & Updates ---------------- */

function UpdateSettings() {
  const s = useStore((st) => st.settings)!;
  const st = useProviders((p) => p.update);
  const version = useProviders((p) => p.version);
  const action = st.status === "available" ? "download" : st.status === "ready" ? "install" : "check";
  return (
    <SettingsPageContainer>
      <SettingsSection title="Über">
        <SettingsRow
          title={
            <span className="inline-flex items-center gap-2">
              Mindpalace <code className="text-xs font-normal text-muted-foreground">{version}</code>
            </span>
          }
          description={st.status === "available" || st.status === "ready" ? "Update verfügbar." : updateLabel(st)}
          control={
            <Button
              size="sm"
              variant={action === "check" ? "outline" : "default"}
              disabled={st.status === "checking" || st.status === "disabled" || st.status === "downloading"}
              onClick={() =>
                void (action === "download" ? window.mindpalace.updates.download() : action === "install" ? window.mindpalace.updates.install() : window.mindpalace.updates.check())
              }
            >
              {st.status === "checking"
                ? "Suche …"
                : st.status === "downloading"
                  ? `Lädt ${Math.round(st.percent)} %`
                  : action === "download"
                    ? "Herunterladen"
                    : action === "install"
                      ? "Neu starten"
                      : "Nach Updates suchen"}
            </Button>
          }
        />
        <SettingsRow
          title="Update-Kanal"
          description="Beta enthält Vorabversionen."
          control={
            <SimpleSelect
              className="w-full sm:w-40"
              value={s.updateChannel}
              onChange={(v) => void updateSettings({ updateChannel: v })}
              options={[
                { value: "latest", label: "Stabil" },
                { value: "beta", label: "Beta" },
              ]}
            />
          }
        />
        <SettingsRow
          title="Automatisch prüfen"
          description="Beim Start und alle 4 Stunden."
          control={<Switch checked={s.autoCheckUpdates} onCheckedChange={(v) => void updateSettings({ autoCheckUpdates: !!v })} aria-label="Automatisch prüfen" />}
        />
      </SettingsSection>
    </SettingsPageContainer>
  );
}

void refreshUsage;
