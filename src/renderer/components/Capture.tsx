import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { CheckIcon, FlameIcon, SquareIcon, XIcon } from "lucide-react";
import { addEntries } from "../lib/actions";
import { buildFormulatePrompt, FORMULATE_SCHEMA, runAi, type FormulatedEntry } from "../lib/ai";
import { cn } from "../lib/cn";
import { derived } from "../lib/derive";
import { findTopicByPath, inheritedAssignee, parseAssigneeTag, pathLabel, URGENT_RE } from "../lib/model";
import { getState, showToast, useStore } from "../lib/store";
import { onFocusCapture, useView } from "../lib/view";
import { Badge } from "./db/badge";
import { Button } from "./db/button";
import { Input } from "./db/input";
import { Spinner } from "./db/spinner";
import { Textarea } from "./db/textarea";
import { Hint } from "./Hint";
import { SimpleSelect } from "./SimpleSelect";
import { COMPOSER } from "./styles";

interface Draft extends FormulatedEntry {
  key: string;
  subtasksText: string;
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
  const taRef = useRef<HTMLTextAreaElement | null>(null);
  const cancelRef = useRef(false);
  const provider = settings?.activeProvider ?? "claude";
  const aiEnabled = !!settings?.providers[provider]?.enabled;
  useAutoGrow(taRef, text);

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

  async function formulate() {
    const note = text.trim();
    if (!note) return taRef.current?.focus();
    if (!aiEnabled) return directSave();
    setBusy(true);
    cancelRef.current = false;
    try {
      const prompt = buildFormulatePrompt({ note, data: getState().data, topicId: contextTopic });
      const res = await runAi<{ entries: FormulatedEntry[] }>("formulate", prompt, FORMULATE_SCHEMA);
      if (cancelRef.current) return;
      const fromTag = parseAssigneeTag(note).assignee;
      const list = (res.entries ?? []).slice(0, 8).map((x, i) => {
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
        } satisfies Draft;
      });
      if (!list.length) showToast("Daraus ließ sich nichts ableiten – etwas mehr schreiben?");
      setRawNote(note);
      setDrafts(list);
    } catch (err) {
      if (!cancelRef.current) showToast(`Ausformulieren fehlgeschlagen: ${(err as Error).message}`, { action: { label: "Direkt speichern", run: directSave }, ms: 10000 });
    } finally {
      setBusy(false);
    }
  }

  function directSave() {
    const note = text.trim();
    if (!note) return;
    const { text: clean, assignee } = parseAssigneeTag(note);
    const lines = clean.split("\n");
    const first = lines[0].trim();
    const long = first.length > 90;
    const kind = kindChoice !== "auto" ? kindChoice : assignee ? "aufgabe" : "gedanke";
    addEntries([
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
    setText("");
  }

  function saveDrafts() {
    const items = drafts
      .filter((x) => x.title.trim())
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
          subtasks: x.kind === "aufgabe" ? x.subtasksText.split("\n") : [],
          assignee: x.kind === "aufgabe" ? x.assignee || null : null,
          original: rawNote,
        };
      });
    if (!items.length) return;
    addEntries(items);
    setDrafts([]);
    setText("");
    taRef.current?.focus();
  }

  const patch = (key: string, p: Partial<Draft>) => setDrafts((ds) => ds.map((x) => (x.key === key ? { ...x, ...p } : x)));
  const selTopicName = sel.type === "topic" ? d.idx.byId.get(sel.id)?.name : null;

  return (
    <div className="flex flex-col gap-3">
      <div className={COMPOSER}>
        <textarea
          ref={taRef}
          value={text}
          rows={2}
          onChange={(e) => setText(e.target.value)}
          placeholder="Gedanke oder Aufgabe notieren …"
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              if (e.shiftKey) directSave();
              else void formulate();
            }
          }}
          className="relative z-10 block min-h-16 w-full resize-none bg-transparent px-4 pt-3.5 pb-1 text-[15px] leading-6 text-foreground outline-none placeholder:text-muted-foreground/70"
        />
        <div className="relative z-10 flex flex-wrap items-center gap-1 px-2 pt-1 pb-2">
          <SimpleSelect
            variant="ghost"
            className="h-7 max-w-52 px-2 text-xs"
            value={topicChoice}
            onChange={setTopicChoice}
            ariaLabel="Thema"
            options={[{ value: "auto", label: selTopicName ? selTopicName : "Thema: automatisch" }, ...topicOptions.map((t) => ({ value: t.id, label: t.label }))]}
          />
          <SimpleSelect
            variant="ghost"
            className="h-7 px-2 text-xs"
            value={kindChoice}
            onChange={setKindChoice}
            ariaLabel="Art"
            options={[
              { value: "auto", label: "Art: automatisch" },
              { value: "aufgabe", label: "Aufgabe" },
              { value: "gedanke", label: "Gedanke" },
            ]}
          />
          <div className="ms-auto flex items-center gap-1">
            {busy ? (
              <Button size="xs" variant="ghost-muted" onClick={() => ((cancelRef.current = true), setBusy(false))}>
                <SquareIcon className="size-3" /> Stopp
              </Button>
            ) : (
              <Hint label="Ohne KI unverändert speichern">
                <Button size="xs" variant="ghost-muted" disabled={!text.trim()} onClick={directSave}>
                  Direkt speichern
                </Button>
              </Hint>
            )}
            <Hint label={aiEnabled ? "Ausformulieren (Strg+Enter)" : "Speichern (Strg+Enter)"}>
              <button
                type="button"
                onClick={() => void formulate()}
                disabled={busy || !text.trim()}
                aria-label="Ausformulieren"
                className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full bg-message-action text-message-action-foreground hover:bg-message-action-hover disabled:cursor-default disabled:opacity-64"
              >
                {busy ? (
                  <Spinner className="size-4" />
                ) : (
                  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M8 3L8 13M8 3L4 7M8 3L12 7" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
                  </svg>
                )}
              </button>
            </Hint>
          </div>
        </div>
      </div>

      {drafts.length > 0 && (
        <div className="rounded-xl border border-border/60 bg-card shadow-xs/5">
          <div className="flex h-10 items-center gap-2 border-b border-border/50 ps-4 pe-2">
            <span className="text-sm font-medium">Vorschlag</span>
            <span className="text-xs text-muted-foreground">
              {drafts.length} {drafts.length === 1 ? "Eintrag" : "Einträge"}
            </span>
            <Button size="icon-xs" variant="ghost-muted" className="ms-auto" aria-label="Verwerfen" onClick={() => setDrafts([])}>
              <XIcon />
            </Button>
          </div>
          <div className="divide-y divide-border/50">
            {drafts.map((x) => {
              const exists = !x.topicPath || !!findTopicByPath(d.idx, x.topicPath);
              return (
                <div key={x.key} className="flex flex-col gap-2 px-4 py-3">
                  <div className="flex items-center gap-2">
                    <SimpleSelect
                      className="w-28"
                      value={x.kind}
                      onChange={(k) => patch(x.key, { kind: k })}
                      options={[
                        { value: "aufgabe", label: "Aufgabe" },
                        { value: "gedanke", label: "Gedanke" },
                      ]}
                    />
                    <Input size="sm" className="min-w-0 flex-1" list="mp-topic-paths" value={x.topicPath} placeholder="Unsortiert" onChange={(e) => patch(x.key, { topicPath: e.target.value })} />
                    {!exists && <Badge variant="info">neu</Badge>}
                    <Button size="icon-xs" variant="ghost-muted" aria-label="Entfernen" onClick={() => setDrafts((ds) => ds.filter((y) => y.key !== x.key))}>
                      <XIcon />
                    </Button>
                  </div>
                  <Input value={x.title} onChange={(e) => patch(x.key, { title: e.target.value })} className="font-medium" />
                  <Textarea value={x.body} onChange={(e) => patch(x.key, { body: e.target.value })} />
                  {x.kind === "gedanke" && x.bullets.length > 0 && <Textarea value={x.bullets.join("\n")} onChange={(e) => patch(x.key, { bullets: e.target.value.split("\n") })} />}
                  {x.kind === "aufgabe" && (
                    <>
                      <Textarea value={x.subtasksText} placeholder="Unteraufgaben, eine pro Zeile" onChange={(e) => patch(x.key, { subtasksText: e.target.value })} />
                      <div className="flex flex-wrap items-center gap-2">
                        <Input type="date" size="sm" className="w-40" value={x.due} onChange={(e) => patch(x.key, { due: e.target.value })} />
                        <SimpleSelect
                          className="w-36"
                          value={x.assignee}
                          onChange={(v) => patch(x.key, { assignee: v })}
                          options={[{ value: "", label: "Kein Bearbeiter" }, ...[...new Set([...data.assignees, ...(x.assignee ? [x.assignee] : [])])].map((a) => ({ value: a, label: a }))]}
                        />
                        <Button size="sm" variant={x.urgent ? "destructive-outline" : "outline"} onClick={() => patch(x.key, { urgent: !x.urgent })}>
                          <FlameIcon /> Dringend
                        </Button>
                      </div>
                    </>
                  )}
                </div>
              );
            })}
          </div>
          <div className="flex justify-end gap-2 border-t border-border/50 px-3 py-2.5">
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void formulate()}>
              Neu formulieren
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

void cn;
