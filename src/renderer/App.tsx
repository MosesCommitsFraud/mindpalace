import { useEffect, useState } from "react";
import { DownloadIcon, FolderOpenIcon, LogInIcon, Undo2Icon, XIcon } from "lucide-react";
import type { ProviderId } from "../shared/api";
import { Button } from "./components/db/button";
import { Spinner } from "./components/db/spinner";
import { AppLogo } from "./components/Logo";
import { MainView } from "./components/MainView";
import { ProviderIcon } from "./components/ProviderIcon";
import { ErrorBoundary, SettingsDialog } from "./components/SettingsDialog";
import { Sidebar } from "./components/Sidebar";
import { GROUP } from "./components/styles";
import { derived } from "./lib/derive";
import { installCli, PROVIDER_LABEL, refreshStatus, startProviderWatch, useProviders } from "./lib/providers";
import { boot, hideToast, loadFromDisk, undoLast, updateSettings, useStore } from "./lib/store";
import { focusCapture } from "./lib/view";
import { TooltipProvider } from "./components/db/tooltip";

export function App() {
  const ready = useStore((s) => s.ready);
  const settings = useStore((s) => s.settings);

  useEffect(() => {
    void boot();
    startProviderWatch();
    return window.mindpalace.window.onQuickCapture(() => focusCapture());
  }, []);

  useGlobalKeys();
  useTaskbarBadge();

  if (!ready || !settings) return <div className="h-dvh bg-background" />;
  return (
    <TooltipProvider>
      {!settings.dataDir ? (
        <Onboarding />
      ) : (
        <div className="flex h-dvh overflow-hidden bg-background text-foreground">
          <ErrorBoundary>
            <Sidebar />
          </ErrorBoundary>
          <ErrorBoundary>
            <MainView />
          </ErrorBoundary>
          <SettingsDialog />
          <Toast />
        </div>
      )}
    </TooltipProvider>
  );
}

function isTyping(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  return !!t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
}

function useGlobalKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isTyping(e) || document.querySelector('[role="dialog"]')) return;
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === "z") {
        e.preventDefault();
        undoLast();
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && e.key.toLowerCase() === "n") {
        e.preventDefault();
        focusCapture();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

function useTaskbarBadge() {
  const data = useStore((s) => s.data);
  const open = derived(data).active.filter((e) => e.kind === "aufgabe" && !e.done).length;
  useEffect(() => {
    if (!open) return window.mindpalace.window.setBadge(0, null);
    const c = document.createElement("canvas");
    c.width = c.height = 32;
    const g = c.getContext("2d")!;
    g.fillStyle = "#e5484d";
    g.beginPath();
    g.arc(16, 16, 16, 0, Math.PI * 2);
    g.fill();
    g.fillStyle = "#fff";
    g.font = `600 ${open > 99 ? 13 : open > 9 ? 16 : 19}px "Segoe UI", sans-serif`;
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(open > 99 ? "99+" : String(open), 16, 17);
    window.mindpalace.window.setBadge(open, c.toDataURL());
  }, [open]);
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
      <div className="drag h-(--workspace-topbar-height) shrink-0" />
      <div className="mx-auto flex w-full max-w-xl flex-1 flex-col justify-center gap-6 px-6 pb-16">
        <div className="flex flex-col items-start gap-3">
          <AppLogo size={40} />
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
