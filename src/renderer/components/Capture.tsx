import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { CheckIcon, ChevronDownIcon, FolderIcon, GitMergeIcon, LightbulbIcon, Link2Icon, MailIcon, SaveIcon, ShapesIcon, SquareCheckIcon, XIcon } from "lucide-react";
import type { ImportedMessage, Priority } from "../../shared/api";
import { parseRecurrence, recurrenceToString } from "../../shared/reminders";
import { addEntries, applyMerge, jumpToEntry, notifySimilar } from "../lib/actions";
import { buildFormulatePrompt, buildImportPrompt, buildMergePrompt, FORMULATE_SCHEMA, MERGE_SCHEMA, runAi, type FormulatedEntry } from "../lib/ai";
import { onImport, sourceLine } from "../lib/importer";
import { recurrenceOptions } from "./EntryRow";
import { mergePatch, type MergeAiResult } from "../lib/merge";
import { findSimilar } from "../lib/search";
import { Spinner } from "./db/spinner";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { findTopicByPath, inheritedAssignee, parseAssigneeTag, pathLabel, URGENT_RE } from "../lib/model";
import { getState, showToast, useStore } from "../lib/store";
import { onFocusCapture, useView } from "../lib/view";
import { useHoldToTalk, type DictCallbacks } from "../lib/dictation";
import { insertTranscript } from "../lib/dictationText";
import { DictationIndicator, MicButton } from "./DictationControl";
import { PrioritySelect } from "./PriorityIcon";
import { useMentions } from "./MentionMenu";
import { Badge } from "./db/badge";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { Textarea } from "./db/textarea";
import { AiIcon } from "./AiIcon";
import { Hint } from "./Hint";
import { SimpleSelect } from "./SimpleSelect";
import { ComposerControl, ComposerSelectControl, ComposerSendButton, ComposerStopButton, ComposerSurface, COMPOSER_EDITOR } from "./db/composer";
import { Select, SelectItem, SelectPopup, SelectValue } from "./db/select";

interface Draft extends FormulatedEntry {
  key: string;
  subtasksText: string;
  /** Likely duplicate of an existing entry (found locally when the proposal appears). */
  similar: { id: string; title: string; path: string } | null;
  /** "Verknüpfen" chosen: the saved entry links to these. */
  linkTo: string[];
  /** "Trotzdem anlegen" chosen: hint hidden. */
  dupDismissed: boolean;
  /** Tasks: chosen priority (else derived from urgent). */
  priority?: Priority;
}

const DRAFT_KEY = "mindpalace:draft";

function useAutoGrow(ref: React.RefObject<HTMLTextAreaElement | null>, value: string, max = 320) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, max)}px`;
    el.style.overflowY = el.scrollHeight > max ? "auto" : "hidden";
  }, [ref, value, max]);
}

export function Capture() {
  const data = useStore((s) => s.data);
  const settings = useStore((s) => s.settings);
  const sel = useView((v) => v.sel);
  const d = derived(data);
  const [text, setText] = useState(() => {
    try {
      return localStorage.getItem(DRAFT_KEY) ?? "";
    } catch {
      return "";
    }
  });
  const [topicChoice, setTopicChoice] = useState<string>("auto");
  const [kindChoice, setKindChoice] = useState<"auto" | "aufgabe" | "gedanke">("auto");
  const [busy, setBusy] = useState(false);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [rawNote, setRawNote] = useState("");
  const [showErrors, setShowErrors] = useState(false);
  const [imported, setImported] = useState<{ msg: ImportedMessage; line: string } | null>(null);
  const taRef = useRef<HTMLTextAreaElement | null>(null);
  const cancelRef = useRef(false);
  const provider = settings?.activeProvider ?? "claude";
  const aiEnabled = !!settings?.providers[provider]?.enabled;
  useAutoGrow(taRef, text, 208);

  // Dictation: transcript lands at the caret (not saved); optional auto-"Ausformulieren".
  const dict = settings?.dictation;
  const dictOn = !!dict && dict.engine !== "off";
  const textRef = useRef(text);
  textRef.current = text;
  const formulateRef = useRef<(note?: string) => void>(() => {});
  const dictCallbacks: DictCallbacks = {
    onText: (t) => {
      const ta = taRef.current;
      const cur = textRef.current;
      const focused = !!ta && document.activeElement === ta;
      const start = focused ? ta!.selectionStart : cur.length;
      const end = focused ? ta!.selectionEnd : cur.length;
      const next = insertTranscript(cur, start, end, t);
      setText(next.value);
      requestAnimationFrame(() => {
        ta?.focus();
        ta?.setSelectionRange(next.caret, next.caret);
      });
      if (getState().settings?.dictation.autoFormulate) formulateRef.current(next.value);
    },
    onError: (m) => showToast(m, { ms: 8000 }),
  };
  useHoldToTalk({
    owner: "capture",
    holdKey: dict?.holdKey ?? "",
    enabled: dictOn,
    callbacks: dictCallbacks,
    canStart: () => !document.querySelector('[role="dialog"]'),
  });

  const mentions = useMentions({
    placement: "below",
    taRef,
    text,
    setText,
    // A topic picked with @ becomes the composer's topic; the "@…" text goes away.
    onTopic: (id) => {
      setTopicChoice(id);
      return "";
    },
  });

  useEffect(() => onFocusCapture(() => taRef.current?.focus()), []);
  useEffect(() => {
    try {
      localStorage.setItem(DRAFT_KEY, text);
    } catch {
      /* ignore */
    }
  }, [text]);

  const contextTopic = topicChoice !== "auto" ? topicChoice : sel.type === "topic" ? sel.id : null;
  const topicOptions = data.topics
    .filter((t) => !d.archivedTopic(t.id))
    .map((t) => ({ id: t.id, label: pathLabel(d.idx, t.id) }))
    .sort((a, b) => a.label.localeCompare(b.label, "de"));

  function toDrafts(entries: FormulatedEntry[], note: string): Draft[] {
    const fromTag = parseAssigneeTag(note).assignee;
    const list: Draft[] = entries.slice(0, 8).map((x, i) => {
        const kind = kindChoice !== "auto" ? kindChoice : x.kind === "aufgabe" ? "aufgabe" : "gedanke";
        const topicPath = topicChoice !== "auto" ? pathLabel(d.idx, topicChoice) : x.topicPath || (contextTopic ? pathLabel(d.idx, contextTopic) : "");
        const t = findTopicByPath(d.idx, topicPath);
        let assignee = kind === "aufgabe" ? x.assignee || fromTag || inheritedAssignee(d.idx, t?.id ?? null, data.assignees) || "" : "";
        if (assignee) assignee = assignee.replace(/^@/, "").toUpperCase();
        return {
          ...x,
          kind,
          key: `${Date.now()}-${i}`,
          topicPath,
          due: /^\d{4}-\d{2}-\d{2}$/.test(x.due) ? x.due : "",
          urgent: kind === "aufgabe" && (x.urgent || (i === 0 && URGENT_RE.test(note))),
          assignee,
          subtasks: kind === "aufgabe" ? x.subtasks : [],
          subtasksText: kind === "aufgabe" ? x.subtasks.join("\n") : "",
          bullets: kind === "gedanke" ? x.bullets : [],
          recurrence: kind === "aufgabe" ? recurrenceToString(parseRecurrence(x.recurrence ?? "")) : "",
          similar: null,
          linkTo: [],
          dupDismissed: false,
        } satisfies Draft;
      });
    const data2 = getState().data;
    for (const x of list) {
      const t = x.topicPath ? findTopicByPath(d.idx, x.topicPath) : null;
      const hit = findSimilar({ title: x.title, body: x.body, bullets: x.bullets, subtasks: x.subtasks, topicId: t?.id ?? contextTopic }, data2, { limit: 1 })[0];
      x.similar = hit ? { id: hit.entry.id, title: hit.entry.title, path: pathLabel(d.idx, hit.entry.topicId) } : null;
    }
    return list;
  }

  async function formulate(override?: string) {
    const note = (override ?? text).trim();
    if (!note) return taRef.current?.focus();
    if (!aiEnabled) return directSave();
    setBusy(true);
    cancelRef.current = false;
    try {
      const prompt = buildFormulatePrompt({ note, data: getState().data, topicId: contextTopic });
      const res = await runAi<{ entries: FormulatedEntry[] }>("formulate", prompt, FORMULATE_SCHEMA);
      if (cancelRef.current) return;
      const list = toDrafts(res.entries ?? [], note);
      if (!list.length) showToast("Daraus ließ sich nichts ableiten – etwas mehr schreiben?");
      setRawNote(note);
      setImported(null);
      setDrafts(list);
    } catch (err) {
      if (!cancelRef.current) showToast(`Ausformulieren fehlgeschlagen: ${(err as Error).message}`, { action: { label: "Direkt speichern", run: directSave }, ms: 10000 });
    } finally {
      setBusy(false);
    }
  }

  formulateRef.current = (note) => void formulate(note);

  /** Mail / Teams message / text -> proposal for review (AI when available, else one plain draft). */
  async function importMessage(msg: ImportedMessage) {
    const line = sourceLine(msg);
    const plain = (): Draft[] => {
      const firstLine = msg.body.split("\n").find((l) => l.trim()) ?? "";
      const title = (msg.subject || firstLine || msg.fileName || "Importierte Nachricht").slice(0, 90);
      return [
        {
          key: `${Date.now()}-0`,
          kind: "aufgabe",
          title,
          body: msg.body.slice(0, 600),
          bullets: [],
          topicPath: contextTopic ? pathLabel(d.idx, contextTopic) : "",
          due: "",
          urgent: false,
          subtasks: [],
          subtasksText: "",
          assignee: "",
          recurrence: "",
          similar: null,
          linkTo: [],
          dupDismissed: false,
        },
      ];
    };
    setImported({ msg, line });
    setRawNote(line);
    if (!aiEnabled || (!msg.body.trim() && !msg.subject)) {
      setDrafts(plain());
      return;
    }
    setBusy(true);
    setDrafts([]);
    cancelRef.current = false;
    try {
      const prompt = buildImportPrompt({ msg, data: getState().data, topicId: contextTopic });
      const res = await runAi<{ entries: FormulatedEntry[] }>("formulate", prompt, FORMULATE_SCHEMA);
      if (cancelRef.current) return;
      const list = toDrafts(res.entries ?? [], msg.body);
      setDrafts(list.length ? list : plain());
    } catch (err) {
      if (!cancelRef.current) {
        showToast(`Import ausformulieren fehlgeschlagen: ${(err as Error).message}`, { ms: 10000 });
        setDrafts(plain());
      }
    } finally {
      setBusy(false);
    }
  }
  const importRef = useRef(importMessage);
  importRef.current = importMessage;
  useEffect(() => onImport((m) => void importRef.current(m)), []);

  function directSave() {
    const note = text.trim();
    if (!note) return;
    const { text: clean, assignee } = parseAssigneeTag(note);
    const lines = clean.split("\n");
    const first = lines[0].trim();
    const long = first.length > 90;
    const kind = kindChoice !== "auto" ? kindChoice : assignee ? "aufgabe" : "gedanke";
    const added = addEntries([
      {
        kind,
        title: long ? first.slice(0, 87) + " …" : first,
        body: lines.length > 1 || long ? clean : "",
        topicId: contextTopic,
        urgent: kind === "aufgabe" && URGENT_RE.test(note),
        assignee: kind === "aufgabe" ? assignee : null,
        original: note,
      },
    ]);
    if (!added.length) return;
    notifySimilar(added);
    setText("");
  }

  function saveDrafts() {
    if (drafts.some((x) => !x.title.trim())) {
      setShowErrors(true);
      showToast("Jeder Eintrag braucht einen Titel – ergänzen oder den Eintrag entfernen.");
      return;
    }
    setShowErrors(false);
    const items = drafts
      .map((x) => {
        const path = x.topicPath.trim();
        const existing = path ? findTopicByPath(d.idx, path) : null;
        return {
          kind: x.kind,
          title: x.title,
          body: x.body,
          bullets: x.kind === "gedanke" ? x.bullets.filter((b) => b.trim()) : [],
          topicId: existing?.id ?? null,
          topicPath: existing ? null : path || null,
          due: x.kind === "aufgabe" && x.due ? x.due : null,
          urgent: x.kind === "aufgabe" && x.urgent,
          priority: x.kind === "aufgabe" ? (x.priority ?? (x.urgent ? 4 : 0)) : 0,
          subtasks: x.kind === "aufgabe" ? x.subtasksText.split("\n") : [],
          assignee: x.kind === "aufgabe" ? x.assignee || null : null,
          original: rawNote,
          recurrence: x.kind === "aufgabe" ? parseRecurrence(x.recurrence) : null,
          source: imported?.msg.source ?? null,
          links: x.linkTo,
        };
      });
    if (!items.length) return;
    addEntries(items);
    setDrafts([]);
    if (imported) setImported(null);
    else setText("");
    taRef.current?.focus();
  }

  const patch = (key: string, p: Partial<Draft>) => setDrafts((ds) => ds.map((x) => (x.key === key ? { ...x, ...p } : x)));
  const [merging, setMerging] = useState<string | null>(null);

  /** "Zusammenführen": the AI merges the proposal into the existing entry (undoable); deterministic fallback without AI. */
  async function mergeDraft(x: Draft) {
    const target = getState().data.entries.find((e) => e.id === x.similar?.id);
    if (!target) return patch(x.key, { similar: null });
    const source = {
      kind: x.kind,
      title: x.title,
      body: x.body,
      bullets: x.kind === "gedanke" ? x.bullets.filter((b) => b.trim()) : [],
      subtasks: x.kind === "aufgabe" ? x.subtasksText.split("\n").filter((t) => t.trim()).map((text) => ({ text })) : [],
      due: x.kind === "aufgabe" && x.due ? x.due : null,
      urgent: x.kind === "aufgabe" && x.urgent,
      assignee: x.kind === "aufgabe" ? x.assignee || null : null,
      original: rawNote,
      createdAt: Date.now(),
      links: x.linkTo,
    };
    setMerging(x.key);
    let ai: MergeAiResult | null = null;
    if (aiEnabled) {
      try {
        ai = await runAi<MergeAiResult>("merge", buildMergePrompt(target, source, pathLabel(d.idx, target.topicId)), MERGE_SCHEMA);
      } catch (err) {
        showToast(`KI-Zusammenführen fehlgeschlagen, Texte wurden aneinandergehängt: ${(err as Error).message}`);
      }
    }
    setMerging(null);
    const fresh = getState().data.entries.find((e) => e.id === target.id);
    if (!fresh) return;
    applyMerge(fresh.id, mergePatch(fresh, source, ai));
    setDrafts((ds) => {
      const rest = ds.filter((y) => y.key !== x.key);
      if (!rest.length) setText("");
      return rest;
    });
  }

  return (
    <div className="flex flex-col gap-3">
      <div className={cn("relative isolate", mentions.open && "z-30")}>
      {mentions.menu}
      <ComposerSurface.Shell>
        <ComposerSurface.Host>
          <ComposerSurface.Main>
            <ComposerSurface.Body>
              <textarea
                ref={taRef}
                value={text}
                rows={2}
                onChange={(e) => {
                  setText(e.target.value);
                  mentions.sync();
                }}
                onSelect={mentions.sync}
                onBlur={mentions.sync}
                placeholder="Gedanke oder Aufgabe notieren … @ für Mitarbeiter oder Thema"
                onKeyDown={(e) => {
                  if (mentions.onKeyDown(e)) return;
                  // Enter sends, Shift+Enter is a new line; Strg+Umschalt+Enter saves without AI.
                  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
                  if ((e.ctrlKey || e.metaKey) && e.shiftKey) {
                    e.preventDefault();
                    directSave();
                  } else if (!e.shiftKey) {
                    e.preventDefault();
                    if (!busy) void formulate();
                  }
                }}
                className={COMPOSER_EDITOR}
              />
            </ComposerSurface.Body>
            <ComposerSurface.Footer
              primary={
                <>
                {dictOn && <DictationIndicator owner="capture" />}
                {dictOn && <MicButton owner="capture" holdKey={dict!.holdKey} callbacks={dictCallbacks} />}
                {busy ? (
                  <Hint label="Abbrechen">
                    <ComposerStopButton aria-label="Ausformulieren abbrechen" onClick={() => ((cancelRef.current = true), setBusy(false))} />
                  </Hint>
                ) : (
                  <Hint label={aiEnabled ? "Ausformulieren (Enter)" : "Speichern (Enter)"}>
                    <ComposerSendButton aria-label={aiEnabled ? "Ausformulieren" : "Speichern"} disabled={!text.trim()} onClick={() => void formulate()} />
                  </Hint>
                )}
                </>
              }
            >
              {/* Narrow composer: labels give way to icons (container query on the composer surface). */}
              <ComposerSelect
                ariaLabel="Thema"
                className="max-w-52"
                icon={<FolderIcon />}
                value={topicChoice}
                onChange={setTopicChoice}
                options={[{ value: "auto", label: "Thema automatisch" }, ...topicOptions.map((t) => ({ value: t.id, label: t.label }))]}
              />
              <ComposerSelect
                ariaLabel="Art"
                icon={kindChoice === "aufgabe" ? <SquareCheckIcon /> : kindChoice === "gedanke" ? <LightbulbIcon /> : <ShapesIcon />}
                value={kindChoice}
                onChange={setKindChoice}
                options={[
                  { value: "auto", label: "Art automatisch" },
                  { value: "aufgabe", label: "Aufgabe" },
                  { value: "gedanke", label: "Gedanke" },
                ]}
              />
              {aiEnabled && !busy && (
                <Hint label="Ohne KI unverändert speichern (Strg+Umschalt+Enter)">
                  <ComposerControl disabled={!text.trim()} onClick={directSave} aria-label="Direkt speichern">
                    <SaveIcon className="@xl/composer-surface:hidden" />
                    <span className="hidden @xl/composer-surface:inline">Direkt speichern</span>
                  </ComposerControl>
                </Hint>
              )}
            </ComposerSurface.Footer>
          </ComposerSurface.Main>
        </ComposerSurface.Host>
      </ComposerSurface.Shell>
      </div>

      {busy && imported && drafts.length === 0 && (
        <div className="flex min-w-0 items-center gap-2 rounded-xl border border-border/60 bg-card px-4 py-3 text-sm text-muted-foreground shadow-xs/5">
          <Spinner className="size-3.5 shrink-0" />
          <span className="truncate">Werte aus: {imported.line}</span>
        </div>
      )}
      {drafts.length > 0 && (
        <div className="@container rounded-xl border border-border/60 bg-card shadow-xs/5">
          <div className="flex h-10 items-center gap-2 border-b border-border/50 ps-4 pe-2">
            <span className="text-sm font-medium">Vorschlag</span>
            <span className="text-xs text-muted-foreground">
              {drafts.length} {drafts.length === 1 ? "Eintrag" : "Einträge"}
            </span>
            <Button size="icon-xs" variant="ghost-muted" className="ms-auto" aria-label="Verwerfen" onClick={() => (setDrafts([]), setImported(null))}>
              <XIcon />
            </Button>
          </div>
          {imported && (
            <div className="flex min-w-0 items-center gap-2 border-b border-border/50 px-4 py-2 text-xs text-muted-foreground">
              <MailIcon className="size-3.5 shrink-0" />
              <span className="truncate" title={imported.line}>
                {imported.line}
              </span>
            </div>
          )}
          <div className="divide-y divide-border/50">
            {drafts.map((x) => {
              const exists = !x.topicPath || !!findTopicByPath(d.idx, x.topicPath);
              return (
                <div key={x.key} className="flex flex-col gap-2.5 px-3 py-3 @lg:px-4 @lg:py-4">
                  <div className="flex flex-wrap items-center gap-2">
                    <SimpleSelect
                      className="w-28"
                      value={x.kind}
                      onChange={(k) => patch(x.key, { kind: k })}
                      options={[
                        { value: "aufgabe", label: "Aufgabe" },
                        { value: "gedanke", label: "Gedanke" },
                      ]}
                    />
                    <Input size="sm" className="min-w-40 flex-1" list="mp-topic-paths" value={x.topicPath} placeholder="Unsortiert" onChange={(e) => patch(x.key, { topicPath: e.target.value })} />
                    {!exists && <Badge variant="info">neu</Badge>}
                    <Button size="icon-xs" variant="ghost-muted" aria-label="Entfernen" onClick={() => setDrafts((ds) => ds.filter((y) => y.key !== x.key))}>
                      <XIcon />
                    </Button>
                  </div>
                  <Input
                    value={x.title}
                    placeholder="Titel (Pflicht)"
                    aria-invalid={showErrors && !x.title.trim() ? true : undefined}
                    onChange={(e) => patch(x.key, { title: e.target.value })}
                    className="font-medium"
                  />
                  {x.similar && !x.dupDismissed && (
                    <DuplicateHint
                      similar={x.similar}
                      linked={x.linkTo.includes(x.similar.id)}
                      busy={merging === x.key}
                      onMerge={() => void mergeDraft(x)}
                      onLink={() => patch(x.key, { linkTo: x.linkTo.includes(x.similar!.id) ? x.linkTo.filter((l) => l !== x.similar!.id) : [...x.linkTo, x.similar!.id] })}
                      onDismiss={() => patch(x.key, { dupDismissed: true, linkTo: x.linkTo.filter((l) => l !== x.similar!.id) })}
                    />
                  )}
                  {/* Wide enough: description and sub-items side by side instead of one long stack. */}
                  <div className={cn("grid gap-2", (x.kind === "aufgabe" || x.bullets.length > 0) && "@2xl:grid-cols-2")}>
                    <Textarea className="min-h-24" value={x.body} placeholder="Beschreibung" onChange={(e) => patch(x.key, { body: e.target.value })} />
                    {x.kind === "gedanke" && x.bullets.length > 0 && (
                      <Textarea className="min-h-24" value={x.bullets.join("\n")} placeholder="Stichpunkte, einer pro Zeile" onChange={(e) => patch(x.key, { bullets: e.target.value.split("\n") })} />
                    )}
                    {x.kind === "aufgabe" && (
                      <Textarea className="min-h-24" value={x.subtasksText} placeholder="Unteraufgaben, eine pro Zeile" onChange={(e) => patch(x.key, { subtasksText: e.target.value })} />
                    )}
                  </div>
                  {x.kind === "aufgabe" && (
                    <>
                      <div className="flex flex-wrap items-center gap-2">
                        <Input type="date" size="sm" className="w-40" value={x.due} onChange={(e) => patch(x.key, { due: e.target.value })} />
                        <SimpleSelect
                          className="w-36"
                          value={x.assignee}
                          onChange={(v) => patch(x.key, { assignee: v })}
                          options={[{ value: "", label: "Kein Bearbeiter" }, ...[...new Set([...data.assignees, ...(x.assignee ? [x.assignee] : [])])].map((a) => ({ value: a, label: a }))]}
                        />
                        <SimpleSelect className="w-44" ariaLabel="Wiederholung" value={x.recurrence} onChange={(v) => patch(x.key, { recurrence: v })} options={recurrenceOptions(x.recurrence)} />
                        <PrioritySelect value={x.priority ?? (x.urgent ? 4 : 0)} onChange={(p) => patch(x.key, { priority: p, urgent: p === 4 })} />
                      </div>
                    </>
                  )}
                </div>
              );
            })}
          </div>
          <div className="flex flex-wrap justify-end gap-2 border-t border-border/50 px-3 py-2.5">
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void (imported ? importMessage(imported.msg) : formulate())}>
              <AiIcon /> Neu formulieren
            </Button>
            <Button size="sm" onClick={saveDrafts}>
              <CheckIcon /> Speichern
            </Button>
          </div>
        </div>
      )}
      <datalist id="mp-topic-paths">
        {topicOptions.map((t) => (
          <option key={t.id} value={t.label} />
        ))}
      </datalist>
    </div>
  );
}


/** DevBench composer footer select: ComposerSelectControl trigger + Select popup. */
function ComposerSelect<T extends string>({
  value,
  onChange,
  options,
  ariaLabel,
  className,
  icon,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
  ariaLabel: string;
  className?: string;
  icon?: React.ReactNode;
}) {
  const current = options.find((o) => o.value === value);
  return (
    <Select value={value} onValueChange={(v) => v !== null && onChange(v as T)}>
      <ComposerSelectControl aria-label={`${ariaLabel}: ${current?.label ?? ""}`} title={current?.label} className={cn("min-w-0 border-border/60 bg-muted/40 hover:border-border [&_svg:not([data-composer-control-chevron])]:size-3.5", className)}>
        {icon}
        <SelectValue data-composer-control-label className="hidden min-w-0 truncate @lg/composer-surface:inline">
          {current?.label}
        </SelectValue>
        <ChevronDownIcon data-composer-control-chevron className="size-3.5 text-foreground/70" />
      </ComposerSelectControl>
      <SelectPopup side="top" align="end" alignItemWithTrigger={false} matchTriggerWidth={false}>
        {options.map((o) => (
          <SelectItem hideIndicator key={o.value} value={o.value}>
            {o.label}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}

/** DevBench-style inline hint (info alert, compact) shown inside a proposal. */
function DuplicateHint({
  similar,
  linked,
  busy,
  onMerge,
  onLink,
  onDismiss,
}: {
  similar: { id: string; title: string; path: string };
  linked: boolean;
  busy: boolean;
  onMerge: () => void;
  onLink: () => void;
  onDismiss: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5 rounded-lg border border-info/20 bg-info/6 px-2.5 py-1.5 text-xs text-foreground [&>svg]:size-3.5 [&>svg]:shrink-0 [&>svg]:text-info-foreground">
      <GitMergeIcon />
      <span className="min-w-0 flex-1">
        {linked ? "Wird verknüpft mit " : "Ähnlich: "}
        <button type="button" className="cursor-pointer font-medium hover:underline hover:underline-offset-2" onClick={() => jumpToEntry(similar.id)}>
          ‚{similar.title}‘
        </button>{" "}
        <span className="text-muted-foreground">({similar.path})</span>
      </span>
      <div className="flex flex-wrap items-center gap-1">
        {!linked && (
          <Button size="xs" variant="outline" disabled={busy} onClick={onMerge}>
            {busy ? <Spinner className="size-3" /> : <GitMergeIcon />} Zusammenführen
          </Button>
        )}
        <Button size="xs" variant={linked ? "secondary" : "ghost"} disabled={busy} onClick={onLink}>
          {linked ? <CheckIcon /> : <Link2Icon />} {linked ? "Verknüpft" : "Verknüpfen"}
        </Button>
        {!linked && (
          <Button size="xs" variant="ghost-muted" disabled={busy} onClick={onDismiss}>
            Trotzdem anlegen
          </Button>
        )}
      </div>
    </div>
  );
}
