// Quick-capture window ("Schnellerfassung"): a spotlight-like composer opened by the global hotkey.
// It only reads data (for the topic picker); saving + formulating happens in the main window.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ChevronDownIcon, FolderIcon, SparklesIcon } from "lucide-react";
import type { Settings } from "../../shared/api";
import { cn } from "../lib/cn";
import { cancelDictation, getDictation, startDictation, stopDictation, useDictation, useHoldToTalk, type DictCallbacks } from "../lib/dictation";
import { insertTranscript, isReleaseOf, matchesKeyDown, parseKeySpec } from "../lib/dictationText";
import { derived } from "../lib/derive";
import { pathLabel } from "../lib/model";
import { setDataReadOnly, useStore } from "../lib/store";
import { Button } from "./db/button";
import { Kbd } from "./db/kbd";
import { TooltipProvider } from "./db/tooltip";
import { DictationIndicator, MicButton } from "./DictationControl";
import { Hint } from "./Hint";
import { COMPOSER } from "./styles";
import { TopicPickerList } from "./TopicPicker";

const OWNER = "quick";
const SPACE_HOLD_MS = 300;

async function reload(): Promise<Settings> {
  const settings = await window.mindpalace.settings.get();
  let data = null;
  if (settings.dataDir) {
    try {
      data = (await window.mindpalace.storage.load()).data;
    } catch {
      data = null;
    }
  }
  setDataReadOnly(data, settings);
  return settings;
}

export function QuickCaptureApp() {
  const settings = useStore((s) => s.settings);
  const data = useStore((s) => s.data);
  const [text, setText] = useState("");
  const [topicId, setTopicId] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const taRef = useRef<HTMLTextAreaElement | null>(null);
  const textRef = useRef(text);
  textRef.current = text;
  const phase = useDictation((s) => s.phase);
  const dict = settings?.dictation;
  const dictOn = !!dict && dict.engine !== "off";

  // transparent page: only the card is visible
  useLayoutEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
  }, []);

  useEffect(() => {
    const focus = () => requestAnimationFrame(() => taRef.current?.focus());
    void reload().then(focus);
    return window.mindpalace.quick.onShow(() => {
      setError(null);
      setPicking(false);
      void reload().then(focus);
      focus();
    });
  }, []);

  // fit the window to the card
  useEffect(() => {
    const el = rootRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => window.mindpalace.quick.resize(Math.ceil(el.getBoundingClientRect().height)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // autogrow
  useLayoutEffect(() => {
    const el = taRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
    el.style.overflowY = el.scrollHeight > 220 ? "auto" : "hidden";
  }, [text]);

  const hide = () => {
    if (getDictation().phase !== "idle" && getDictation().phase !== "transcribing") cancelDictation();
    setPicking(false);
    window.mindpalace.quick.hide();
  };

  const submit = (override?: string) => {
    const note = (override ?? textRef.current).trim();
    if (!note) return;
    void window.mindpalace.quick.submit({ text: note, topicId, at: Date.now() });
    setText("");
    setTopicId(null);
    setPicking(false);
    setError(null);
  };

  const callbacks: DictCallbacks = {
    onText: (t) => {
      setError(null);
      const ta = taRef.current;
      const cur = textRef.current;
      const focused = !!ta && document.activeElement === ta;
      const next = insertTranscript(cur, focused ? ta!.selectionStart : cur.length, focused ? ta!.selectionEnd : cur.length, t);
      if (dict?.autoFormulate) return submit(next.value);
      setText(next.value);
      requestAnimationFrame(() => {
        ta?.focus();
        ta?.setSelectionRange(next.caret, next.caret);
      });
    },
    onError: (m) => setError(m),
  };
  const cbRef = useRef(callbacks);
  cbRef.current = callbacks;

  useHoldToTalk({ owner: OWNER, holdKey: dict?.holdKey ?? "", enabled: dictOn, callbacks });

  // Hold the global hotkey (it keeps repeating once this window has focus) or Space in an empty field to talk.
  useEffect(() => {
    if (!dictOn) return;
    const hot = parseKeySpec(settings?.globalHotkey ?? "");
    let mode: "" | "hotkey" | "space" = "";
    let spaceAt = 0;
    const down = (e: KeyboardEvent) => {
      if (hot && matchesKeyDown(e, hot)) {
        e.preventDefault();
        if (e.repeat && !mode && getDictation().phase === "idle") {
          mode = "hotkey";
          void startDictation(OWNER, { onText: (t) => cbRef.current.onText(t), onError: (m) => cbRef.current.onError?.(m) });
        }
        return;
      }
      if (e.code === "Space" && !e.ctrlKey && !e.altKey && !e.metaKey && !textRef.current.trim() && document.activeElement === taRef.current) {
        e.preventDefault();
        if (!e.repeat) spaceAt = Date.now();
        else if (!mode && spaceAt && Date.now() - spaceAt >= SPACE_HOLD_MS && getDictation().phase === "idle") {
          mode = "space";
          void startDictation(OWNER, { onText: (t) => cbRef.current.onText(t), onError: (m) => cbRef.current.onError?.(m) });
        }
      }
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === "Space") spaceAt = 0;
      if ((mode === "hotkey" && hot && isReleaseOf(e, hot)) || (mode === "space" && e.code === "Space")) {
        mode = "";
        void stopDictation();
      }
    };
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
    };
  }, [dictOn, settings?.globalHotkey]);

  // Esc closes (picker first, then a running recording, then the window); losing focus hides.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      if (picking) setPicking(false);
      else if (getDictation().phase === "recording" || getDictation().phase === "starting") cancelDictation();
      else hide();
    };
    const onBlur = () => {
      if (getDictation().phase === "idle") window.mindpalace.quick.hide();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("blur", onBlur);
    };
  }, [picking]);

  const d = derived(data);
  const topicLabel = topicId && d.idx.byId.get(topicId) ? pathLabel(d.idx, topicId) : null;
  const provider = settings?.activeProvider ?? "claude";
  const aiOn = !!settings?.providers[provider]?.enabled;

  return (
    <TooltipProvider>
      <div ref={rootRef} className="p-4">
        <div className={cn(COMPOSER, "shadow-lg/10 dark:bg-popover")}>
          <textarea
            ref={taRef}
            value={text}
            rows={1}
            autoFocus
            onChange={(e) => setText(e.target.value)}
            placeholder={dictOn ? "Gedanke oder Aufgabe … (Leertaste halten zum Diktieren)" : "Gedanke oder Aufgabe …"}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                if (phase === "idle") submit();
              }
            }}
            className="relative z-10 block min-h-12 w-full resize-none bg-transparent px-4 pt-3.5 pb-1 text-[15px] leading-6 text-foreground outline-none placeholder:text-muted-foreground/70"
          />
          {error && <p className="relative z-10 px-4 pb-1 text-xs text-destructive-foreground">{error}</p>}
          <div className="relative z-10 flex items-center gap-1 px-2 pt-1 pb-2">
            <Button
              size="xs"
              variant="ghost-muted"
              className="max-w-64 font-medium"
              aria-expanded={picking}
              onPointerDown={(e) => e.preventDefault()}
              onClick={() => setPicking((p) => !p)}
            >
              <FolderIcon />
              <span className="truncate">{topicLabel ?? "Thema: automatisch"}</span>
              <ChevronDownIcon className="opacity-70" />
            </Button>
            <span className="ms-2 hidden items-center gap-1 text-xs text-muted-foreground/80 sm:inline-flex">
              <Kbd>Enter</Kbd> speichern{aiOn && <SparklesIcon className="ms-0.5 size-3" />} <Kbd className="ms-1.5">Esc</Kbd> schließen
            </span>
            <div className="ms-auto flex items-center gap-1">
              {dictOn && <DictationIndicator owner={OWNER} />}
              {dictOn && <MicButton owner={OWNER} holdKey={dict!.holdKey} callbacks={callbacks} />}
              <Hint label={aiOn ? "Speichern und im Hintergrund ausformulieren (Enter)" : "Speichern (Enter)"}>
                <button
                  type="button"
                  onClick={() => submit()}
                  disabled={!text.trim() || phase !== "idle"}
                  aria-label="Speichern"
                  className="flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-full bg-message-action text-message-action-foreground hover:bg-message-action-hover disabled:cursor-default disabled:opacity-64"
                >
                  <svg width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
                    <path d="M8 3.75L8 13.25M8 3.75L4 7.75M8 3.75L12 7.75" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
                  </svg>
                </button>
              </Hint>
            </div>
          </div>
          {picking && (
            <div className="relative z-10 border-t border-border/50">
              <TopicPickerList
                current={topicId}
                onPick={(id) => {
                  setTopicId(id);
                  setPicking(false);
                  taRef.current?.focus();
                }}
                rootLabel="Thema: automatisch"
                allowRoot
              />
            </div>
          )}
        </div>
      </div>
    </TooltipProvider>
  );
}
