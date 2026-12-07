// Settings › Diktieren (DevBench SettingsSection / SettingsRow look).
import { useEffect, useState } from "react";
import { AlertTriangleIcon, CheckCircle2Icon, DownloadIcon, FolderOpenIcon, Trash2Icon, XCircleIcon, XIcon } from "lucide-react";
import type { DictationSettings as DS, DictationStatus, DictationTestResult, LocalModelInfo, LocalModelProgress } from "../../shared/api";
import { updateSettings, useStore } from "../lib/store";
import { acceleratorLabel, keyLabel } from "../lib/dictationText";
import { Badge } from "./db/badge";
import { Button } from "./db/button";
import { Kbd } from "./db/kbd";
import { SettingsPageContainer, SettingsRow, SettingsSection } from "./db/settings/settingsLayout";
import { Spinner } from "./db/spinner";
import { Switch } from "./db/switch";
import { DraftInput } from "./providers/DraftInput";
import { SimpleSelect } from "./SimpleSelect";

const HOLD_KEYS = ["Ctrl+Space", "Ctrl+Shift+Space", "F8", "F9", ""];

function formatSize(bytes: number): string {
  return bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1).replace(".", ",")} GB` : `${Math.round(bytes / 1e6)} MB`;
}

const languageNames = (() => {
  try {
    return new Intl.DisplayNames(["de"], { type: "language" });
  } catch {
    return null;
  }
})();

function languageSummary(langs: string[]): string {
  if (langs.includes("*")) return "Fast alle Sprachen";
  const name = (c: string) => languageNames?.of(c) ?? c;
  const first = ["de", "en"].filter((c) => langs.includes(c)).concat(langs.filter((c) => c !== "de" && c !== "en"));
  return first.length <= 3 ? first.map(name).join(", ") : `${first.slice(0, 2).map(name).join(", ")} +${first.length - 2}`;
}

function supports(m: LocalModelInfo, language: string): boolean {
  if (!language || language === "auto") return m.detectsLanguage;
  return m.languages.includes("*") || m.languages.includes(language);
}

function ModelRow({ m, active, activeInstalled, language, onUse, onChanged }: { m: LocalModelInfo; active: boolean; activeInstalled: boolean; language: string; onUse: () => void; onChanged: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const p = m.progress;
  const busy = p && (p.state === "downloading" || p.state === "verifying");
  const pct = p && p.totalBytes ? Math.min(100, Math.floor((p.receivedBytes / p.totalBytes) * 100)) : 0;

  async function download() {
    setError(null);
    const r = await window.mindpalace.dictation.downloadModel(m.id);
    if (!r.ok && !/abgebrochen/.test(r.error)) setError(r.error);
    // the chosen model is missing: use the one that just arrived
    if (r.ok && !active && !activeInstalled) onUse();
    onChanged();
  }
  async function remove() {
    if (!window.confirm(`„${m.name}“ löschen? Das gibt ${formatSize(m.bytes)} frei; du kannst es jederzeit neu laden.`)) return;
    await window.mindpalace.dictation.deleteModel(m.id);
    onChanged();
  }

  const facts = [languageSummary(m.languages), formatSize(m.bytes), m.wer !== null ? `${String(m.wer).replace(".", ",")} % Fehlerrate` : null, `${m.realtime} Echtzeit`].filter(Boolean).join(", ");
  const mismatch = !supports(m, language);
  return (
    <SettingsRow
      title={
        <span className="inline-flex flex-wrap items-center gap-1.5">
          {m.name}
          {active && <Badge variant="success">Aktiv</Badge>}
          {m.loaded && <Badge variant="info">Geladen</Badge>}
        </span>
      }
      description={
        <>
          {m.note ? `${m.note} ` : ""}
          <span className="text-muted-foreground/80">{facts}</span>
          {active && mismatch ? <span className="block text-warning-foreground">{language === "auto" ? "Erkennt die Sprache nicht selbst – bitte oben eine Sprache wählen." : "Unterstützt die gewählte Sprache nicht."}</span> : null}
        </>
      }
      status={
        busy ? (
          <div className="flex max-w-md items-center gap-2">
            <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted">
              <div className="h-full rounded-full bg-primary transition-[width]" style={{ width: `${p.state === "verifying" ? 100 : pct}%` }} />
            </div>
            <span className="shrink-0 tabular-nums">{p.state === "verifying" ? "Prüfe …" : `${pct} %, ${formatSize(p.receivedBytes)} von ${formatSize(p.totalBytes)}${p.error ? ` (${p.error})` : ""}`}</span>
          </div>
        ) : error || p?.state === "error" ? (
          <span className="inline-flex items-start gap-1.5 text-destructive-foreground">
            <XCircleIcon className="mt-px size-3.5 shrink-0" /> {error ?? p?.error}
          </span>
        ) : undefined
      }
      control={
        busy ? (
          <Button size="sm" variant="outline" onClick={() => void window.mindpalace.dictation.cancelDownload(m.id)}>
            <XIcon /> Abbrechen
          </Button>
        ) : m.installed ? (
          <>
            {!active && (
              <Button size="sm" variant="outline" onClick={onUse}>
                Verwenden
              </Button>
            )}
            <Button size="icon-sm" variant="ghost-destructive" aria-label={`${m.name} löschen`} title="Löschen" onClick={() => void remove()}>
              <Trash2Icon />
            </Button>
          </>
        ) : (
          <Button size="sm" variant={active ? "default" : "outline"} onClick={() => void download()}>
            <DownloadIcon /> Laden
          </Button>
        )
      }
    />
  );
}

function TestResult({ r }: { r: DictationTestResult | null }) {
  if (!r) return null;
  return r.ok ? (
    <span className="inline-flex items-start gap-1.5 text-xs text-success-foreground">
      <CheckCircle2Icon className="mt-px size-3.5 shrink-0" /> {r.message}
    </span>
  ) : (
    <span className="inline-flex items-start gap-1.5 text-xs text-destructive-foreground">
      <XCircleIcon className="mt-px size-3.5 shrink-0" /> {r.error}
    </span>
  );
}

/** Shown when the Visual C++ runtime the local engine needs is missing (normally the installer adds it). */
function RuntimeSection({ onDone }: { onDone: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <SettingsSection title="Laufzeitumgebung">
      <SettingsRow
        title="Microsoft Visual C++ Runtime"
        description="Die eingebaute Spracherkennung braucht diese kostenlose Komponente von Microsoft. Sie wird einmalig heruntergeladen und installiert (Windows fragt nach Administratorrechten)."
        status={
          error ? (
            <span className="inline-flex items-center gap-1.5 text-destructive-foreground">
              <XCircleIcon className="size-3.5" /> {error}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1.5 text-warning-foreground">
              <AlertTriangleIcon className="size-3.5" /> Nicht installiert
            </span>
          )
        }
        control={
          <Button
            size="sm"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              setError(null);
              const r = await window.mindpalace.dictation.installRuntime();
              setBusy(false);
              if (!r.ok) setError(r.error);
              onDone();
            }}
          >
            {busy ? <Spinner className="size-3.5" /> : <DownloadIcon />} {busy ? "Wird installiert …" : "Herunterladen und installieren"}
          </Button>
        }
      />
    </SettingsSection>
  );
}

export function DictationSettingsPage() {
  const s = useStore((st) => st.settings)!;
  const d = s.dictation;
  const [status, setStatus] = useState<DictationStatus | null>(null);
  const [models, setModels] = useState<LocalModelInfo[] | null>(null);
  const [showAll, setShowAll] = useState(false);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<DictationTestResult | null>(null);

  const patch = (p: Partial<DS>) => {
    setResult(null);
    return updateSettings({ dictation: { ...d, ...p } });
  };

  const refresh = async () => {
    const st = await window.mindpalace.dictation.status();
    setStatus(st);
    if (d.engine === "local") setModels(await window.mindpalace.dictation.models());
  };
  useEffect(() => {
    void refresh();
  }, [d.engine, d.localModel, d.serverUrl, d.serverModel]);
  // live download progress
  useEffect(
    () =>
      window.mindpalace.dictation.onModelProgress((p: LocalModelProgress) => {
        setModels((list) => list?.map((m) => (m.id === p.id ? { ...m, progress: p.state === "downloading" || p.state === "verifying" ? p : p.state === "error" ? p : null, installed: p.state === "done" ? true : p.state === "removed" ? false : m.installed } : m)) ?? list);
        if (p.state === "done" || p.state === "removed") void refresh();
      }),
    [d.engine],
  );

  async function runTest() {
    setTesting(true);
    setResult(null);
    try {
      setResult(await window.mindpalace.dictation.test());
    } finally {
      setTesting(false);
      void refresh();
    }
  }

  const activeModel = status?.local.model ?? d.localModel;
  const activeInfo = models?.find((m) => m.id === activeModel);
  const matching = (models ?? []).filter((m) => m.id === activeModel || m.installed || m.progress || supports(m, d.language));
  const visibleModels = showAll ? (models ?? []) : matching;
  const hiddenCount = (models?.length ?? 0) - matching.length;

  return (
    <SettingsPageContainer>
      <SettingsSection title="Diktieren" description="Taste halten, sprechen, loslassen – der Text erscheint an der Cursorposition im Eingabefeld.">
        <SettingsRow
          title="Spracherkennung"
          description={
            d.engine === "server"
              ? "Ein Server mit OpenAI-kompatibler Schnittstelle, z. B. vLLM mit Cohere Transcribe auf der DGX Spark."
              : d.engine === "local"
                ? "Eingebaut: transkribiert wie Hex komplett lokal auf diesem PC, ohne Server und ohne zusätzliche App."
                : "Aus: Das Mikrofon wird im Eingabefeld nicht angezeigt."
          }
          control={
            <SimpleSelect
              className="w-full sm:w-56"
              value={d.engine}
              onChange={(v) => void patch({ engine: v })}
              options={[
                { value: "off", label: "Aus" },
                { value: "server", label: "Server (OpenAI-kompatibel)" },
                { value: "local", label: "Lokal (eingebaut)" },
              ]}
            />
          }
        />
        {d.engine !== "off" && (
          <SettingsRow
            title="Sprache"
            control={
              <SimpleSelect
                className="w-full sm:w-56"
                value={d.language}
                onChange={(v) => void patch({ language: v })}
                options={[
                  { value: "de", label: "Deutsch" },
                  { value: "en", label: "Englisch" },
                  { value: "auto", label: "Automatisch erkennen" },
                ]}
              />
            }
          />
        )}
      </SettingsSection>

      {d.engine === "server" && (
        <SettingsSection title="Server">
          <SettingsRow
            title="Adresse"
            description="Basis-URL der API, meist mit /v1 am Ende. Mindpalace sendet an …/audio/transcriptions."
            control={<DraftInput size="sm" className="w-full sm:w-64" value={d.serverUrl} placeholder="http://talos:8000/v1" onCommit={(v) => void patch({ serverUrl: v })} aria-label="Server-Adresse" />}
          />
          <SettingsRow
            title="Modell"
            description="Name, unter dem der Server das Modell anbietet."
            control={<DraftInput size="sm" className="w-full sm:w-64" value={d.serverModel} placeholder="cohere-transcribe" onCommit={(v) => void patch({ serverModel: v })} aria-label="Modell" />}
          />
          <SettingsRow
            title="API-Schlüssel"
            description="Nur nötig, wenn der Server einen verlangt."
            control={<DraftInput size="sm" type="password" className="w-full sm:w-64" value={d.serverApiKey} placeholder="optional" onCommit={(v) => void patch({ serverApiKey: v })} aria-label="API-Schlüssel" />}
          />
          <SettingsRow
            title="Verbindung testen"
            description="Fragt die Modell-Liste ab und schickt eine kurze, stille Testaufnahme."
            status={<TestResult r={result} />}
            control={
              <Button size="sm" variant="outline" disabled={testing || !d.serverUrl} onClick={() => void runTest()}>
                {testing ? <Spinner className="size-3.5" /> : null} Verbindung testen
              </Button>
            }
          />
        </SettingsSection>
      )}

      {d.engine === "local" && status?.runtimeMissing && <RuntimeSection onDone={() => void refresh()} />}

      {d.engine === "local" && (
        <SettingsSection
          title="Modelle"
          description="Dieselben Modelle wie in Hex. Sie werden einmal von Hugging Face geladen, geprüft und laufen danach komplett offline auf diesem PC (Grafikkarte über Vulkan, sonst Prozessor)."
          headerAction={
            <Button size="icon-sm" variant="ghost-muted" aria-label="Modell-Ordner öffnen" title="Modell-Ordner öffnen" onClick={() => void window.mindpalace.dictation.openModelsFolder()}>
              <FolderOpenIcon />
            </Button>
          }
        >
          {models === null ? (
            <SettingsRow title="Lade Modelle …" control={<Spinner className="size-3.5" />} />
          ) : (
            <>
              {visibleModels.map((m) => (
                <ModelRow key={m.id} m={m} active={m.id === activeModel} activeInstalled={!!activeInfo?.installed} language={d.language} onUse={() => void patch({ localModel: m.id })} onChanged={() => void refresh()} />
              ))}
              {hiddenCount > 0 && (
                <SettingsRow
                  title={showAll ? "Nur passende Modelle zeigen" : `${hiddenCount} weitere Modelle für andere Sprachen`}
                  control={
                    <Button size="sm" variant="ghost-muted" onClick={() => setShowAll((v) => !v)}>
                      {showAll ? "Weniger" : "Alle anzeigen"}
                    </Button>
                  }
                />
              )}
              <SettingsRow
                title="Testen"
                description="Lädt das gewählte Modell in den Speicher und transkribiert eine kurze, stille Testaufnahme."
                status={<TestResult r={result} />}
                control={
                  <Button size="sm" variant="outline" disabled={testing || !activeInfo?.installed} onClick={() => void runTest()}>
                    {testing ? <Spinner className="size-3.5" /> : null} Testen
                  </Button>
                }
              />
            </>
          )}
        </SettingsSection>
      )}

      {d.engine !== "off" && (
        <SettingsSection title="Bedienung">
          <SettingsRow
            title="Taste zum Sprechen"
            description="Halten zum Sprechen, loslassen zum Einfügen. Kurz tippen startet, nochmal tippen beendet. Esc verwirft."
            control={
              <SimpleSelect
                className="w-full sm:w-48"
                value={d.holdKey}
                onChange={(v) => void patch({ holdKey: v })}
                options={HOLD_KEYS.map((k) => ({ value: k, label: k ? keyLabel(k) : "Keine (nur Mikrofon-Knopf)" }))}
              />
            }
          />
          <SettingsRow
            title="Nach dem Diktieren automatisch ausformulieren"
            description="Startet „Ausformulieren“ direkt, sobald der Text da ist. In der Schnellerfassung wird dann sofort gespeichert."
            control={<Switch checked={d.autoFormulate} onCheckedChange={(v) => void patch({ autoFormulate: !!v })} aria-label="Automatisch ausformulieren" />}
          />
          {s.globalHotkey && (
            <SettingsRow
              title="Schnellerfassung"
              description="Öffnet überall ein kleines Eingabefenster. Taste gedrückt halten, um direkt zu diktieren."
              control={<Kbd variant="outline">{acceleratorLabel(s.globalHotkey)}</Kbd>}
            />
          )}
        </SettingsSection>
      )}
    </SettingsPageContainer>
  );
}
