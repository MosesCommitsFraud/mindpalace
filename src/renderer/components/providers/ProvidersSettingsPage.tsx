// Ported from DevBench apps/web/src/components/settings/ProviderSettingsPanel.tsx
// (ProviderSettingsPanel + EnvironmentProviderSettings). Mindpalace has no
// environments, devices, permissions or provider instances to add, so the page
// is the master/detail card for the two built-in providers: the list on the
// left, the selected provider's editor on the right, and the refresh button
// with "last checked" in the header.
import { useEffect, useRef, useState } from "react";

import type { LocalProviderSettings, ProviderId, ProviderSettings } from "../../../shared/api";
import { cn } from "../../lib/cn";
import { PROVIDER_IDS, refreshStatus, useProviders } from "../../lib/providers";
import { getState, updateSettings, useStore } from "../../lib/store";
import { Button } from "../db/button";
import { ScrollArea } from "../db/scroll-area";
import { SettingsGroup } from "../db/settings/SettingsGroup";
import { SettingsPageContainer, SettingsSection } from "../db/settings/settingsLayout";
import { SharedTooltipTrigger } from "../db/shared-tooltip";
import { LocalProviderCard } from "./LocalProviderCard";
import { ProviderInstanceCard } from "./ProviderInstanceCard";
import { RefreshIcon } from "./RefreshIcon";

const providerCardHeightClassName =
  "@min-[48rem]/providers:h-[min(44rem,calc(100dvh-11rem))] @min-[48rem]/providers:min-h-[32rem]";

/** "5 Min." style elapsed time, re-rendered every 30 s (DevBench's useRelativeTimeState). */
function useElapsed(ts: number | null): string | null {
  const [, tick] = useState(0);
  useEffect(() => {
    if (ts === null) return;
    const timer = window.setInterval(() => tick((n) => n + 1), 30_000);
    return () => window.clearInterval(timer);
  }, [ts]);
  if (ts === null || !Number.isFinite(ts)) return null;
  const minutes = Math.round((Date.now() - ts) / 60_000);
  if (minutes < 1) return "";
  if (minutes < 60) return `${minutes} Min.`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} Std.`;
  return `${Math.round(hours / 24)} T.`;
}

// Subscribe only in the label because every status push restamps all providers' checkedAt.
function ProviderLastChecked() {
  const lastCheckedAt = useProviders((p) =>
    p.status && p.status.length > 0 ? p.status.reduce((latest, s) => (s.checkedAt > latest ? s.checkedAt : latest), p.status[0]!.checkedAt) : null,
  );
  const elapsed = useElapsed(lastCheckedAt);
  if (elapsed === null) return null;
  if (elapsed === "") return <span>Gerade geprüft</span>;
  return (
    <span>
      Geprüft vor <span className="font-mono tabular-nums">{elapsed}</span>
    </span>
  );
}

export function ProvidersSettingsPage({ initialProvider }: { readonly initialProvider?: ProviderId } = {}) {
  return (
    <SettingsPageContainer className="@container/providers gap-8">
      <ProvidersSettingsContent initialProvider={initialProvider} />
    </SettingsPageContainer>
  );
}

function ProvidersSettingsContent({ initialProvider }: { readonly initialProvider?: ProviderId | undefined }) {
  const settings = useStore((s) => s.settings);
  const serverProviders = useProviders((p) => p.status);
  const loadingStatus = useProviders((p) => p.loadingStatus);
  const [selectedInstanceId, setSelectedInstanceId] = useState<ProviderId>(
    initialProvider ?? settings?.activeProvider ?? "claude",
  );
  const [isRefreshingProviders, setIsRefreshingProviders] = useState(false);
  const refreshingRef = useRef(false);
  const refreshing = isRefreshingProviders || loadingStatus;

  const refreshProviders = () => {
    if (refreshingRef.current) return;
    refreshingRef.current = true;
    setIsRefreshingProviders(true);
    void refreshStatus()
      .catch((error: unknown) => console.warn("Failed to refresh providers", error))
      .finally(() => {
        refreshingRef.current = false;
        setIsRefreshingProviders(false);
      });
  };

  if (!settings) return null;

  const updateInstance = (id: ProviderId, patch: Partial<ProviderSettings>) => {
    // Read the latest settings: a DraftInput can commit on blur right after another edit.
    const current = getState().settings ?? settings;
    void updateSettings({ providers: { ...current.providers, [id]: { ...current.providers[id], ...patch } } });
  };

  const updateLocal = (patch: Partial<LocalProviderSettings>) => {
    const current = getState().settings ?? settings;
    const reconnect = patch.baseUrl !== undefined || patch.apiKey !== undefined || patch.enabled !== undefined || patch.model !== undefined;
    void updateSettings({ providers: { ...current.providers, local: { ...current.providers.local, ...patch } } }).then(() => {
      if (reconnect) void refreshStatus();
    });
  };

  const renderProviderInstance = (id: ProviderId, mode: "list" | "editor") =>
    id === "local" ? (
      <LocalProviderCard
        key={id}
        settings={settings.providers.local}
        liveProvider={serverProviders?.find((candidate) => candidate.id === id)}
        mode={mode}
        selected={mode === "list" && selectedInstanceId === id}
        onSelect={mode === "list" ? () => setSelectedInstanceId(id) : undefined}
        onUpdate={(patch) => updateLocal(patch)}
      />
    ) : (
      <ProviderInstanceCard
        key={id}
        instanceId={id}
        settings={settings.providers[id]}
        liveProvider={serverProviders?.find((candidate) => candidate.id === id)}
        mode={mode}
        selected={mode === "list" && selectedInstanceId === id}
        onSelect={mode === "list" ? () => setSelectedInstanceId(id) : undefined}
        onUpdate={(patch) => updateInstance(id, patch)}
      />
    );

  return (
    <SettingsSection
      id="providers"
      title="Provider"
      variant="plain"
      headerAction={
        // The ghost button's padding would inset its label, so pull the text to the card edge.
        <div className="-me-2 flex min-w-0 items-center gap-2">
          <SharedTooltipTrigger
            render={
              <Button
                size="xs"
                variant="ghost-muted"
                disabled={refreshing}
                aria-busy={refreshing}
                onClick={() => void refreshProviders()}
              >
                <RefreshIcon refreshing={refreshing} />
                <span className="sr-only">Provider-Status aktualisieren</span>
                <span className="hidden min-w-0 truncate sm:inline">
                  {refreshing ? "Provider werden geprüft" : <ProviderLastChecked />}
                </span>
              </Button>
            }
            label="Provider-Status aktualisieren"
          />
        </div>
      }
    >
      <SettingsGroup
        divided={false}
        className={cn(
          providerCardHeightClassName,
          "overflow-hidden @min-[48rem]/providers:grid @min-[48rem]/providers:grid-cols-[17rem_minmax(0,1fr)]",
        )}
      >
        <div className="border-b border-border/60 bg-muted/10 @min-[48rem]/providers:flex @min-[48rem]/providers:min-h-0 @min-[48rem]/providers:flex-col @min-[48rem]/providers:border-r @min-[48rem]/providers:border-b-0">
          <ScrollArea scrollFade chainVerticalScroll className="@min-[48rem]/providers:min-h-0 @min-[48rem]/providers:flex-1">
            <div className="divide-y divide-border/50">{PROVIDER_IDS.map((id) => renderProviderInstance(id, "list"))}</div>
          </ScrollArea>
        </div>

        {/* DevBench's index.css flattens [data-provider-detail] settings groups: sections sit flat in
            the card instead of nesting cards inside it. Headings and row dividers still separate them. */}
        <div
          data-provider-detail
          className="min-w-0 @min-[48rem]/providers:min-h-0 [&_[data-slot=settings-group]]:border-transparent [&_[data-slot=settings-group]]:bg-transparent [&_[data-slot=settings-group]]:shadow-none"
        >
          <ScrollArea scrollFade chainVerticalScroll className="@min-[48rem]/providers:h-full">
            {/* Flat sections run dividers edge to edge and inset text like the list beside them. */}
            <div className="space-y-6 py-4">{renderProviderInstance(selectedInstanceId, "editor")}</div>
          </ScrollArea>
        </div>
      </SettingsGroup>
    </SettingsSection>
  );
}
