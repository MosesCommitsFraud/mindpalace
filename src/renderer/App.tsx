import { WindowControls } from "./components/WindowControls";
import { ImportDialog } from "./components/ImportDialog";
import { useEffect, useState } from "react";
import { DownloadIcon, FolderOpenIcon, LogInIcon, Redo2Icon, Undo2Icon, XIcon } from "lucide-react";
import type { ProviderId } from "../shared/api";
import { Button } from "./components/db/button";
import { Spinner } from "./components/db/spinner";
import { AppLogo } from "./components/Logo";
import { ChatView } from "./components/ChatView";
import { MainView } from "./components/MainView";
import { ProviderIcon } from "./components/ProviderIcon";
import { ErrorBoundary, SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { TopicSettingsDialog } from "./components/TopicSettingsDialog";
import { GROUP } from "./components/styles";
import { installCli, PROVIDER_LABEL, providerLabel, refreshStatus, startProviderWatch, useProviders } from "./lib/providers";
import { boot, getState, hideToast, loadFromDisk, redoLast, undoLast, updateSettings, useStore } from "./lib/store";
import { DraftInput } from "./components/providers/DraftInput";
import { goBack, goForward, openNewNote, setView, toggleSidebar, useNarrow, useView } from "./lib/view";
import { startQuickCaptureListener } from "./lib/quickCapture";
import { importFromClipboard, importFromDrop, isImportDrag } from "./lib/importer";
import { CustomReminderDialogHost, useReminderSync } from "./components/Reminders";
import { MailIcon } from "lucide-react";
import { TooltipProvider } from "./components/db/tooltip";

export function App() {
  const ready = useStore((s) => s.ready);
  const settings = useStore((s) => s.settings);
  const chatOpen = useView((v) => v.chatOpen);

  useEffect(() => {
    void boot();
    startProviderWatch();
    return window.mindpalace.window.onQuickCapture(() => openCapture());
  }, []);

  useGlobalKeys();
  useTaskbarBadge();
  useReminderSync();

  // Captures from the quick-capture window, once data is loaded (earlier ones wait in the main process).
  const hasData = ready && !!settings?.dataDir;
  useEffect(() => {
    if (hasData) return startQuickCaptureListener();
  }, [hasData]);

  if (!ready || !settings)
    return (
      <div className="drag-region h-dvh bg-background">
        <WindowControls />
      </div>
    );
  return (
    <TooltipProvider>
      {!settings.dataDir ? (
        <Onboarding />
      ) : (
        <div className="flex h-dvh overflow-hidden bg-background text-foreground">
          <ErrorBoundary>
            <ResponsiveSidebar />
          </ErrorBoundary>
          <ErrorBoundary>{chatOpen ? <ChatView /> : <MainView />}</ErrorBoundary>
          <SettingsDialog />
          <TopicSettingsDialog />
          <ImportDialog />
          <CustomReminderDialogHost />
          <ImportDropZone />
          <Toast />
        </div>
      )}
      {/* Last in the DOM on purpose: Electron applies app-region drag/no-drag in document order,
          so the full-width drag titlebars must come first or they swallow the caption buttons. */}
      <WindowControls />
    </TooltipProvider>
  );
}

/** Wide windows: sidebar beside the content. Narrow windows: hidden, slides in over the content. */
function ResponsiveSidebar() {
  const narrow = useNarrow();
  const open = useView((v) => v.sidebarOpen);
  const collapsed = useView((v) => v.sidebarCollapsed);
  useEffect(() => {
    if (!narrow && open) setView({ sidebarOpen: false });
  }, [narrow, open]);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setView({ sidebarOpen: false });
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);
  if (!narrow) return collapsed ? null : <Sidebar />;
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-40 flex">
      <div className="h-full max-w-[85vw] shadow-2xl animate-in slide-in-from-left-4 fade-in duration-150">
        <Sidebar />
      </div>
      <button
        type="button"
        aria-label="Seitenleiste schließen"
        className="min-w-0 flex-1 cursor-default bg-black/30 animate-in fade-in"
        onClick={() => setView({ sidebarOpen: false })}
      />
    </div>
  );
}

/** Leaves "Fragen" if needed, then focuses the note composer once the list is mounted. */
function openCapture() {
  openNewNote();
}

function isTyping(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
}

function useGlobalKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isTyping(e) || document.querySelector('[role="dialog"]')) return;
      const mod = (e.ctrlKey || e.metaKey) && !e.altKey;
      const k = e.key.toLowerCase();
      if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        e.preventDefault();
        if (e.key === "ArrowLeft") goBack();
        else goForward();
      } else if (mod && !e.shiftKey && k === "b") {
        e.preventDefault();
        toggleSidebar();
      } else if (mod && e.shiftKey && k === "v") {
        e.preventDefault();
        void importFromClipboard();
      } else if (mod && !e.shiftKey && k === "z") {
        e.preventDefault();
        undoLast();
      } else if (mod && ((e.shiftKey && k === "z") || (!e.shiftKey && k === "y"))) {
        e.preventDefault();
        redoLast();
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        openCapture();
      }
    };
    // Mouse side buttons step back / forward like in a browser.
    const onMouse = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      if (e.button === 3) goBack();
      else goForward();
    };
    // No browser context menu in the app (text fields keep theirs for copy and paste).
    const onContext = (e: MouseEvent) => {
      const t = e.target as HTMLElement | null;
      if (!t?.closest("input, textarea, [contenteditable=true]")) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mouseup", onMouse);
    window.addEventListener("contextmenu", onContext);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mouseup", onMouse);
      window.removeEventListener("contextmenu", onContext);
    };
  }, []);
}

/** No taskbar notification badge for now: clear any overlay a previous version set. */
function useTaskbarBadge() {
  useEffect(() => {
    window.mindpalace.window.setBadge(0, null);
  }, []);
}

/** Window-wide drop target for Outlook mails (.msg/.eml), Teams text, plain text and links. */
function ImportDropZone() {
  const [active, setActive] = useState(false);
  useEffect(() => {
    let depth = 0;
    const onEnter = (e: DragEvent) => {
      if (!isImportDrag(e.dataTransfer)) return;
      depth++;
      setActive(true);
    };
    const onOver = (e: DragEvent) => {
      if (!isImportDrag(e.dataTransfer)) return;
      // Text dropped into an input / the composer stays a normal text drop.
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "TEXTAREA" || t.tagName === "INPUT") && ![...(e.dataTransfer?.types ?? [])].includes("Files")) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
    };
    const onLeave = (e: DragEvent) => {
      if (!isImportDrag(e.dataTransfer)) return;
      depth = Math.max(0, depth - 1);
      if (!depth) setActive(false);
    };
    const onDrop = (e: DragEvent) => {
      depth = 0;
      setActive(false);
      if (!e.dataTransfer || !isImportDrag(e.dataTransfer) || e.defaultPrevented) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === "TEXTAREA" || t.tagName === "INPUT") && !e.dataTransfer.files.length) return;
      e.preventDefault();
      void importFromDrop(e.dataTransfer);
    };
    window.addEventListener("dragenter", onEnter);
    window.addEventListener("dragover", onOver);
    window.addEventListener("dragleave", onLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragenter", onEnter);
      window.removeEventListener("dragover", onOver);
      window.removeEventListener("dragleave", onLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, []);
  if (!active) return null;
  return (
    <div className="pointer-events-none fixed inset-2 z-50 flex items-center justify-center rounded-2xl border-2 border-dashed border-primary/50 bg-background/70 backdrop-blur-[2px]">
      <div className="dialog-glass flex items-center gap-3 rounded-xl border px-4 py-3 text-sm shadow-lg/5">
        <MailIcon className="size-4 text-muted-foreground" />
        <div>
          <div className="font-medium text-foreground">Zum Importieren loslassen</div>
          <div className="text-xs text-muted-foreground">Outlook-Mail (.msg, .eml), Teams-Nachricht, Text oder Link</div>
        </div>
      </div>
    </div>
  );
}

/** Toast in DevBench's look: glass card bottom-right. */
function Toast() {
  const toast = useStore((s) => s.toast);
  if (!toast) return null;
  return (
    <div
      key={toast.id}
      role="status"
      className="dialog-glass fixed right-4 bottom-4 z-50 flex max-w-[min(30rem,calc(100vw-2rem))] items-center gap-2 rounded-xl border py-2 ps-3.5 pe-2 text-sm shadow-lg/5 animate-in fade-in slide-in-from-bottom-2"
    >
      <span className="min-w-0 flex-1 truncate text-foreground">{toast.text}</span>
      {toast.action && (
        <Button size="xs" variant="outline" onClick={() => (toast.action!.run(), hideToast())}>
          {toast.action.label}
        </Button>
      )}
      {toast.undo && (
        <Button size="xs" variant="outline" onClick={() => (undoLast(), hideToast())}>
          <Undo2Icon /> Rückgängig
        </Button>
      )}
      {toast.redo && (
        <Button size="xs" variant="outline" onClick={() => (redoLast(), hideToast())}>
          <Redo2Icon /> Wiederholen
        </Button>
      )}
      <Button size="icon-xs" variant="ghost-muted" aria-label="Schließen" onClick={hideToast}>
        <XIcon />
      </Button>
    </div>
  );
}

/* ---------------- onboarding (DevBench standalone page look) ---------------- */

function Onboarding() {
  const [dir, setDir] = useState<string | null>(null);
  const status = useProviders((p) => p.status);
  const install = useProviders((p) => p.install);

  useEffect(() => {
    void refreshStatus();
  }, []);

  return (
    <div className="flex h-dvh flex-col overflow-y-auto bg-background text-foreground">
      <div className="drag-region h-(--workspace-topbar-height) shrink-0" />
      <div className="mx-auto flex w-full max-w-xl flex-1 flex-col justify-center gap-6 px-6 pb-16">
        <div className="flex flex-col items-start gap-3">
          <AppLogo size={32} />
          <h1 className="text-2xl font-semibold tracking-tight">Willkommen bei Mindpalace</h1>
          <p className="text-sm text-muted-foreground">Gedanken und Aufgaben schnell erfassen. Die KI formuliert sie aus und sortiert sie in deine Themen. Alles bleibt lokal auf deinem Rechner.</p>
        </div>

        <section className="flex flex-col gap-2.5">
          <h2 className="px-1 text-base font-semibold">1. Speicherort</h2>
          <div className={GROUP}>
            <div className="flex flex-col gap-3 px-4 py-3">
              <p className="text-xs text-muted-foreground">
                Hier liegen deine Daten als <code>mindpalace.json</code>, dazu eine Markdown-Datei pro Thema und tägliche Sicherungen. Ein OneDrive-Ordner eignet sich gut.
              </p>
              <div className="flex items-center gap-2">
                <Button size="sm" variant="outline" onClick={async () => setDir((await window.mindpalace.storage.pickFolder()) ?? dir)}>
                  <FolderOpenIcon /> Ordner wählen …
                </Button>
                {dir && <code className="min-w-0 truncate text-xs text-muted-foreground">{dir}</code>}
              </div>
            </div>
          </div>
        </section>

        <section className="flex flex-col gap-2.5">
          <h2 className="px-1 text-base font-semibold">2. KI verbinden</h2>
          <div className={GROUP}>
            <p className="px-4 py-3 text-xs text-muted-foreground">Mindpalace nutzt Claude Code oder Codex mit deinem Claude- bzw. ChatGPT-Abo. Fehlt ein Programm, wird es hier installiert und später automatisch aktualisiert.</p>
            {(["claude", "codex"] as ProviderId[]).map((id) => {
              const st = status?.find((s) => s.id === id);
              const inst = install[id];
              const busy = inst && inst.phase !== "error" && inst.phase !== "done";
              return (
                <div key={id} className="flex min-h-12 items-center gap-3 px-4 py-2">
                  <ProviderIcon id={id} size={16} className={id === "codex" ? "text-foreground/80" : undefined} />
                  <div className="min-w-0 flex-1">
                    <div className="text-sm font-medium">{PROVIDER_LABEL[id]}</div>
                    <div className="text-xs text-muted-foreground">
                      {!st ? "Prüfe …" : !st.installed ? "Nicht installiert" : st.auth.status === "authenticated" ? `Bereit · ${st.version}` : "Installiert · nicht angemeldet"}
                      {inst?.phase === "error" && <span className="text-destructive"> · {inst.message}</span>}
                    </div>
                  </div>
                  {busy && (
                    <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
                      <Spinner className="size-3" /> {inst!.phase === "downloading" ? `${Math.round(inst!.percent)} %` : "…"}
                    </span>
                  )}
                  {st && !st.installed && !busy && (
                    <Button size="xs" variant="outline" onClick={() => void installCli(id)}>
                      <DownloadIcon /> Installieren
                    </Button>
                  )}
                  {st?.installed && st.auth.status !== "authenticated" && (
                    <Button size="xs" variant="outline" onClick={() => void window.mindpalace.providers.login(id)}>
                      <LogInIcon /> Anmelden
                    </Button>
                  )}
                </div>
              );
            })}
            <OnboardingLocalRow />
          </div>
          <Button size="xs" variant="ghost-muted" className="self-start" onClick={() => void refreshStatus()}>
            Erneut prüfen
          </Button>
        </section>

        <Button
          className="self-end"
          disabled={!dir}
          onClick={async () => {
            if (!dir) return;
            await updateSettings({ dataDir: dir });
            await loadFromDisk();
          }}
        >
          Los geht's
        </Button>
      </div>
    </div>
  );
}

/** Optional third provider in onboarding: an OpenAI-compatible server (e.g. Talos) by URL. */
function OnboardingLocalRow() {
  const settings = useStore((s) => s.settings);
  const statusList = useProviders((p) => p.status);
  const st = statusList?.find((s) => s.id === "local");
  if (!settings) return null;
  const local = settings.providers.local;
  const configured = !!local.baseUrl;
  return (
    <div className="flex min-h-12 items-center gap-3 px-4 py-2">
      <ProviderIcon id="local" size={16} className="text-foreground/80" />
      <div className="min-w-0 flex-1">
        <div className="text-sm font-medium">{providerLabel("local", settings)}</div>
        <div className="truncate text-xs text-muted-foreground">
          {!configured
            ? "Optional · eigener OpenAI-kompatibler Server"
            : !st
              ? "Prüfe …"
              : st.installed
                ? `Verbunden · ${st.version}`
                : `Nicht erreichbar${st.message ? ` · ${st.message}` : ""}`}
        </div>
      </div>
      <DraftInput
        size="sm"
        className="w-56"
        value={local.baseUrl}
        placeholder="http://server:8000/v1"
        aria-label="Server-URL"
        spellCheck={false}
        onCommit={(next) => {
          const baseUrl = next.trim();
          const current = getState().settings ?? settings;
          const activeStatus = statusList?.find((s) => s.id === current.activeProvider);
          const cliReady = current.activeProvider !== "local" && !!activeStatus?.installed && activeStatus.auth.status === "authenticated";
          void updateSettings({
            providers: { ...current.providers, local: { ...current.providers.local, baseUrl, enabled: !!baseUrl || current.providers.local.enabled } },
            // Without a ready CLI the local server becomes the active provider.
            ...(baseUrl && !cliReady ? { activeProvider: "local" as const } : {}),
          }).then(() => refreshStatus());
        }}
      />
    </div>
  );
}
