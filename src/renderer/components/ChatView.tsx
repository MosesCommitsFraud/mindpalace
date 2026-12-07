// "Fragen": chat over the Gedankenpalast as a small DevBench: chat list (title, model, time) on the
// left, the thread on the right (user bubbles right, assistant answers as chat-markdown, "Arbeitet …"
// row with shimmer) and DevBench's composer with its model + effort picker at the bottom.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ArchiveIcon, CheckIcon, CopyIcon, ExternalLinkIcon, LightbulbIcon, MessagesSquareIcon, PencilIcon, SearchIcon, SquarePenIcon, Trash2Icon, TriangleAlertIcon, XIcon } from "lucide-react";
import type { ChatMessage, ChatThread } from "../../shared/api";
import { addEntries } from "../lib/actions";
import { ask, currentChat, deleteChat, detachEntry, loadChats, newChat, openChat, questionFor, renameChat, useChat } from "../lib/chat";
import { cn } from "../lib/cn";
import { formatDateTime } from "../lib/model";
import { providerLabel } from "../lib/providers";
import { getState, showToast, useStore } from "../lib/store";
import { ChatMarkdown, markdownToPlain } from "./ChatMarkdown";
import { ChatModelPicker, modelName } from "./ChatModelPicker";
import { Button } from "./db/button";
import { observeVisibleAnimation } from "./db/hooks/visibleAnimation";
import { EntryCitationChip } from "./EntryChip";
import { relativeTime } from "./format";
import { Hint } from "./Hint";
import { Menu, MenuItem, MenuPopup, MenuSeparator, useContextMenu } from "./db/menu";
import { NavControls } from "./NavControls";
import { ComposerSendButton, ComposerSurface, COMPOSER_EDITOR } from "./db/composer";
import { DictationIndicator, MicButton } from "./DictationControl";
import { useMentions } from "./MentionMenu";
import { ProviderInstanceIcon } from "./providers/ProviderInstanceIcon";
import { useHoldToTalk, type DictCallbacks } from "../lib/dictation";
import { insertTranscript } from "../lib/dictationText";

const SUGGESTIONS = ["Was ist diese Woche offen?", "Fasse die letzten Gedanken zusammen", "Wer hat was bis Freitag?", "Was ist dringend oder überfällig?"];

/** Below this width the chat list folds away behind a button in the header. */
const LIST_BREAKPOINT = 820;

export function ChatView() {
  const loaded = useChat((s) => s.loaded);
  const chat = useChat((s) => currentChat(s));
  const pending = useChat((s) => s.pending);
  const scrollRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(1200);
  const [listOpen, setListOpen] = useState(false);
  const working = !!pending && (!chat || pending.chatId === chat.id);
  const docked = width >= LIST_BREAKPOINT;

  useEffect(() => {
    void loadChats();
  }, []);
  useLayoutEffect(() => {
    const el = mainRef.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => {
    if (docked) setListOpen(false);
  }, [docked]);

  // Follow the end of the thread like DevBench's timeline.
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [chat?.messages.length, working, chat?.id]);

  return (
    <main ref={mainRef} className="relative flex min-w-0 flex-1 bg-background">
      {docked && <ChatList />}
      {!docked && listOpen && (
        <div className="absolute inset-0 z-40 flex">
          <div className="h-full shadow-2xl animate-in slide-in-from-left-4 fade-in duration-150">
            <ChatList onPicked={() => setListOpen(false)} />
          </div>
          <button type="button" aria-label="Chatliste schließen" className="min-w-0 flex-1 cursor-default bg-black/25 animate-in fade-in" onClick={() => setListOpen(false)} />
        </div>
      )}
      <div className="flex min-w-0 flex-1 flex-col">
        <ChatHeader chat={chat} showListButton={!docked} onList={() => setListOpen(true)} />
        <div ref={scrollRef} className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
          {!loaded ? null : !chat ? (
            <EmptyChat />
          ) : (
            <div className="mx-auto flex w-full max-w-(--chat-content-max-width) flex-col gap-4 px-5 pt-6 pb-10">
              {chat.messages.map((m) => (m.role === "user" ? <UserMessage key={m.id} m={m} /> : <AssistantMessage key={m.id} m={m} chat={chat} />))}
              {working && <WorkingRow startedAt={pending!.startedAt} />}
            </div>
          )}
        </div>
        <div className="shrink-0 px-5 pb-4">
          <ChatComposer working={!!pending} />
        </div>
      </div>
    </main>
  );
}

/* ---------------- chat list (DevBench thread sidebar in miniature) ---------------- */

function dayGroup(at: number): string {
  const d = new Date(at);
  const today = new Date();
  today.setHours(0, 0, 0, 0);
  const diff = Math.floor((today.getTime() - new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()) / 86_400_000);
  if (diff <= 0) return "Heute";
  if (diff === 1) return "Gestern";
  if (diff < 7) return "Letzte 7 Tage";
  if (diff < 30) return "Letzte 30 Tage";
  return "Älter";
}

function ChatList({ onPicked }: { onPicked?: () => void }) {
  const chats = useChat((s) => s.chats);
  const currentId = useChat((s) => s.currentId);
  const [query, setQuery] = useState("");
  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = q ? chats.filter((c) => c.title.toLowerCase().includes(q) || c.messages.some((m) => m.text.toLowerCase().includes(q))) : chats;
    const out: { label: string; items: ChatThread[] }[] = [];
    for (const c of list) {
      const label = dayGroup(c.updatedAt);
      const g = out.find((x) => x.label === label);
      if (g) g.items.push(c);
      else out.push({ label, items: [c] });
    }
    return out;
  }, [chats, query]);
  return (
    <aside data-app-sidebar className="flex h-full w-72 shrink-0 flex-col border-e border-sidebar-border/70 bg-sidebar text-sidebar-foreground">
      <div className="drag-region flex h-(--workspace-topbar-height) shrink-0 items-center gap-2 ps-4 pe-2">
        <span className="min-w-0 flex-1 truncate text-sm font-semibold">Fragen</span>
        <Hint label="Neuer Chat">
          <Button
            size="icon-sm"
            variant="ghost-muted"
            aria-label="Neuer Chat"
            onClick={() => {
              newChat();
              onPicked?.();
            }}
          >
            <SquarePenIcon />
          </Button>
        </Hint>
      </div>
      <div className="px-2 pb-2">
        <label className="flex h-8 items-center gap-2 rounded-(--control-radius) bg-sidebar-control-surface px-2 text-sm text-sidebar-muted-foreground focus-within:ring-2 focus-within:ring-ring">
          <SearchIcon className="size-3.5 shrink-0" />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Chats durchsuchen" className="min-w-0 flex-1 bg-transparent text-sidebar-foreground outline-none placeholder:text-sidebar-muted-foreground" />
          {query && (
            <button type="button" aria-label="Suche leeren" className="cursor-pointer" onClick={() => setQuery("")}>
              <XIcon className="size-3.5" />
            </button>
          )}
        </label>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
        {chats.length === 0 && <p className="px-2 py-3 text-xs text-sidebar-muted-foreground">Noch keine Chats. Stell rechts deine erste Frage.</p>}
        {chats.length > 0 && groups.length === 0 && <p className="px-2 py-3 text-xs text-sidebar-muted-foreground">Kein Chat passt zur Suche.</p>}
        {groups.map((g) => (
          <div key={g.label} className="flex flex-col gap-0.5 pb-2">
            <div className="px-2 pt-2 pb-1 text-xs font-medium text-sidebar-muted-foreground">{g.label}</div>
            {g.items.map((c) => (
              <ChatListRow
                key={c.id}
                chat={c}
                active={c.id === currentId}
                onOpen={() => {
                  openChat(c.id);
                  onPicked?.();
                }}
              />
            ))}
          </div>
        ))}
      </div>
    </aside>
  );
}

function ChatListRow({ chat, active, onOpen }: { chat: ChatThread; active: boolean; onOpen: () => void }) {
  const settings = useStore((s) => s.settings);
  const pending = useChat((s) => s.pending?.chatId === chat.id);
  const ctx = useContextMenu();
  const last = [...chat.messages].reverse().find((m) => m.role === "assistant" && !m.error);
  const provider = last?.provider ?? chat.provider ?? settings?.activeProvider ?? "claude";
  const model = modelName(provider, last?.model ?? chat.model);
  return (
    <div
      role="button"
      tabIndex={0}
      // React bubbles events from the portaled menu up here too: only react to the row's own DOM.
      onClick={(e) => e.currentTarget.contains(e.target as Node) && onOpen()}
      onKeyDown={(e) => e.target === e.currentTarget && (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onOpen())}
      onContextMenu={ctx.onContextMenu}
      className={cn(
        "group/chat relative flex cursor-pointer flex-col gap-0.5 rounded-(--control-radius) px-2 py-1.5 outline-none hover:bg-sidebar-row-hover focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
        active && "bg-sidebar-row-selected shadow-xs/5 ring-1 ring-inset ring-sidebar-border/70",
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <span className={cn("min-w-0 flex-1 truncate text-sm", active ? "font-medium text-sidebar-foreground" : "text-sidebar-foreground/90")}>{chat.title}</span>
        <span className="shrink-0 text-2xs text-sidebar-muted-foreground tabular-nums group-hover/chat:hidden">{relativeTime(chat.updatedAt)}</span>
        <Hint label="Chat löschen">
          <button
            type="button"
            aria-label="Chat löschen"
            className="hidden size-5 shrink-0 cursor-pointer place-items-center rounded-sm text-sidebar-muted-foreground hover:bg-destructive/10 hover:text-destructive group-hover/chat:grid"
            onClick={(e) => {
              e.stopPropagation();
              deleteChat(chat.id);
            }}
          >
            <Trash2Icon className="size-3.5" />
          </button>
        </Hint>
      </div>
      <div className="flex min-w-0 items-center gap-1.5 text-xs text-sidebar-muted-foreground">
        <ProviderInstanceIcon driverKind={provider} displayName={providerLabel(provider, settings)} size="compact" className="size-3" iconClassName="size-3" />
        <span className="min-w-0 truncate">{model}</span>
        <span className="ms-auto shrink-0 tabular-nums">{pending ? "arbeitet …" : `${chat.messages.filter((m) => m.role === "user").length} ${chat.messages.filter((m) => m.role === "user").length === 1 ? "Frage" : "Fragen"}`}</span>
      </div>
      <Menu {...ctx.menu}>
        <MenuPopup className="min-w-44" {...ctx.popup}>
          <MenuItem onClick={onOpen}>
            <ExternalLinkIcon />
            Öffnen
          </MenuItem>
          <MenuSeparator />
          <MenuItem variant="destructive" onClick={() => deleteChat(chat.id)}>
            <Trash2Icon />
            Chat löschen
          </MenuItem>
        </MenuPopup>
      </Menu>
    </div>
  );
}

/* ---------------- header (DevBench ChatHeader breadcrumb) ---------------- */

function ChatHeader({ chat, showListButton, onList }: { chat: ChatThread | null; showListButton: boolean; onList: () => void }) {
  const [editing, setEditing] = useState(false);
  const [title, setTitle] = useState("");
  return (
    <header className="drag-region flex h-(--workspace-topbar-height) min-w-0 shrink-0 items-center gap-1.5 ps-2 pe-[calc(var(--workspace-native-controls-inset,0px)+0.5rem)] text-sm">
      <NavControls />
      {showListButton && (
        <Hint label="Chats">
          <Button size="icon-sm" variant="ghost-muted" aria-label="Chats anzeigen" onClick={onList}>
            <MessagesSquareIcon />
          </Button>
        </Hint>
      )}
      <span className="ps-2 text-muted-foreground">Fragen</span>
      <span className="text-muted-foreground/60">/</span>
      {chat && editing ? (
        <input
          autoFocus
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onBlur={() => (renameChat(chat.id, title), setEditing(false))}
          onKeyDown={(e) => {
            if (e.key === "Enter") (e.target as HTMLInputElement).blur();
            if (e.key === "Escape") setEditing(false);
          }}
          className="h-7 min-w-0 flex-1 rounded-md bg-muted/60 px-2 font-medium text-foreground outline-none ring-ring focus-visible:ring-2"
        />
      ) : (
        <span className="min-w-0 truncate font-medium text-foreground">{chat ? chat.title : "Neuer Chat"}</span>
      )}
      {chat && !editing && (
        <div className="flex shrink-0 items-center gap-0.5">
          <Hint label="Umbenennen">
            <Button size="icon-xs" variant="ghost-muted" aria-label="Chat umbenennen" onClick={() => (setTitle(chat.title), setEditing(true))}>
              <PencilIcon />
            </Button>
          </Hint>
          <Hint label="Chat löschen">
            <Button size="icon-xs" variant="ghost-muted" aria-label="Chat löschen" onClick={() => deleteChat(chat.id)}>
              <Trash2Icon />
            </Button>
          </Hint>
        </div>
      )}
    </header>
  );
}

/* ---------------- empty state (DevBench draft hero) ---------------- */

function EmptyChat() {
  const count = useStore((s) => s.data.entries.filter((e) => !e.archived).length);
  return (
    <div className="mx-auto flex min-h-full w-full max-w-(--chat-content-max-width) flex-col items-center justify-center px-5 pb-10">
      <h1 className="w-full text-center text-2xl font-normal tracking-tight text-foreground sm:text-3xl">Was möchtest du wissen?</h1>
      <p className="mt-2 text-center text-sm text-muted-foreground">Fragen über alle {count} Einträge – offene Aufgaben, Termine, Bearbeiter, Zusammenfassungen.</p>
      <div className="mt-6 flex flex-wrap justify-center gap-2">
        {SUGGESTIONS.map((s) => (
          <Button key={s} size="sm" variant="outline" className="rounded-full font-normal" onClick={() => void ask(s)}>
            {s}
          </Button>
        ))}
      </div>
    </div>
  );
}

/* ---------------- messages ---------------- */

function UserMessage({ m }: { m: ChatMessage }) {
  return (
    <div className="flex flex-col items-end gap-1">
      <div className="relative max-w-[80%] min-w-0 rounded-2xl bg-message p-3 text-message-foreground">
        <h3 className="sr-only select-none">Du</h3>
        <ChatMarkdown text={m.text} className="user-message-markdown text-message-foreground" />
      </div>
      {!!m.attachments?.length && (
        <div className="me-1 flex max-w-[80%] flex-wrap justify-end gap-x-3 gap-y-1 text-xs">
          {m.attachments.map((id) => (
            <EntryCitationChip key={id} id={id} />
          ))}
        </div>
      )}
      {m.includeArchive && (
        <span className="me-1 inline-flex items-center gap-1 text-xs text-muted-foreground">
          <ArchiveIcon className="size-3" /> mit Archiv
        </span>
      )}
    </div>
  );
}

function AssistantMessage({ m, chat }: { m: ChatMessage; chat: ChatThread }) {
  const [copied, setCopied] = useState(false);
  const [saved, setSaved] = useState(false);
  if (m.error)
    return (
      <div className="flex items-start gap-2 rounded-xl border border-destructive/25 bg-destructive/6 px-3.5 py-2.5 text-sm text-foreground">
        <TriangleAlertIcon className="mt-0.5 size-4 shrink-0 text-destructive" />
        <span className="min-w-0 flex-1 whitespace-pre-wrap">{m.text}</span>
      </div>
    );
  const cited = m.citations ?? [];
  const inline = new Set([...m.text.matchAll(/\[\[([^\]\s]+)\]\]/g)].map((x) => x[1]));
  const extra = cited.filter((id) => !inline.has(id));

  function saveAsThought() {
    const data = getState().data;
    const title = (id: string) => data.entries.find((e) => e.id === id)?.title ?? "";
    const plain = markdownToPlain(m.text, title);
    const lines = plain.split("\n").map((l) => l.trim()).filter(Boolean);
    const bullets = lines.filter((l) => /^([-*•]|\d+[.)])\s+/.test(l)).map((l) => l.replace(/^([-*•]|\d+[.)])\s+/, ""));
    const body = lines.filter((l) => !/^([-*•]|\d+[.)])\s+/.test(l)).join("\n");
    const topics = new Set(cited.map((id) => data.entries.find((e) => e.id === id)?.topicId ?? null));
    const q = questionFor(chat, m.id);
    addEntries([
      {
        kind: "gedanke",
        title: q.length > 80 ? q.slice(0, 77) + " …" : q,
        body,
        bullets,
        topicId: topics.size === 1 ? [...topics][0] : null,
        original: `Frage: ${q}\n\n${m.text}`,
        links: cited,
      },
    ]);
    setSaved(true);
  }

  return (
    <div className="group/msg relative min-w-0 px-1 py-0.5">
      <h3 className="sr-only select-none">Mindpalace</h3>
      <ChatMarkdown text={m.text} className="text-sm leading-relaxed text-foreground select-text" renderCitation={(id) => <EntryCitationChip id={id} />} />
      {extra.length > 0 && (
        <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
          <span className="text-muted-foreground">Quellen</span>
          {extra.map((id) => (
            <EntryCitationChip key={id} id={id} />
          ))}
        </div>
      )}
      <div className="mt-1.5 flex items-center gap-0.5 text-muted-foreground">
        <Hint label={copied ? "Kopiert" : "Kopieren"}>
          <Button
            size="icon-xs"
            variant="ghost-muted"
            aria-label="Kopieren"
            onClick={() => {
              const data = getState().data;
              void navigator.clipboard.writeText(markdownToPlain(m.text, (id) => data.entries.find((e) => e.id === id)?.title ?? ""));
              setCopied(true);
              setTimeout(() => setCopied(false), 2000);
            }}
          >
            {copied ? <CheckIcon className="text-primary" /> : <CopyIcon />}
          </Button>
        </Hint>
        <Button size="xs" variant="ghost-muted" disabled={saved} onClick={saveAsThought}>
          {saved ? <CheckIcon /> : <LightbulbIcon />} {saved ? "Gespeichert" : "Als Gedanke speichern"}
        </Button>
        <span className="ms-auto inline-flex items-center gap-1.5 text-xs opacity-0 transition-opacity group-hover/msg:opacity-100">
          {m.provider && <span>{modelName(m.provider, m.model)}</span>}
          {m.durationMs ? <span className="tabular-nums">{Math.max(1, Math.round(m.durationMs / 1000))} s</span> : null}
          <span>{formatDateTime(m.at)}</span>
        </span>
      </div>
    </div>
  );
}

/** DevBench's WorkingTimelineRow: "Arbeitet seit 4 s" with the live-activity shimmer. */
function WorkingRow({ startedAt }: { startedAt: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  const s = Math.max(0, Math.floor((now - startedAt) / 1000));
  const label = <>Arbeitet seit {s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`}</>;
  return (
    <div className="border-b border-border/60 pt-1 pb-2" role="status">
      <div className="flex h-6 min-w-0 items-baseline gap-2 px-1 text-sm leading-relaxed text-muted-foreground tabular-nums">
        <span ref={observeVisibleAnimation} className="relative shrink-0 overflow-hidden whitespace-nowrap">
          {label}
          <span aria-hidden className="live-activity-focus pointer-events-none absolute inset-y-0 select-none">
            <span className="live-activity-focus-counter block">
              <span className="live-activity-focus-aligned block text-foreground">{label}</span>
            </span>
          </span>
        </span>
      </div>
    </div>
  );
}

/* ---------------- composer (DevBench ChatComposer) ---------------- */

function ChatComposer({ working }: { working: boolean }) {
  const [text, setText] = useState("");
  const settings = useStore((s) => s.settings);
  const attached = useChat((s) => s.attached);
  const aiOn = !!settings && Object.values(settings.providers).some((p) => p?.enabled);
  const ref = useRef<HTMLTextAreaElement>(null);
  const textRef = useRef(text);
  textRef.current = text;
  useEffect(() => ref.current?.focus(), []);
  const send = () => {
    if (!text.trim() || working || !aiOn) return;
    void ask(text);
    setText("");
  };
  // @ inserts a person's code or a topic's name into the question.
  const mentions = useMentions({ taRef: ref, text, setText, onTopic: (_id, label) => `„${label}“` });
  // Dictation: transcript lands at the caret.
  const dict = settings?.dictation;
  const dictOn = !!dict && dict.engine !== "off";
  const dictCallbacks: DictCallbacks = {
    onText: (t) => {
      const ta = ref.current;
      const cur = textRef.current;
      const focused = !!ta && document.activeElement === ta;
      const next = insertTranscript(cur, focused ? ta!.selectionStart : cur.length, focused ? ta!.selectionEnd : cur.length, t);
      setText(next.value);
      requestAnimationFrame(() => {
        ta?.focus();
        ta?.setSelectionRange(next.caret, next.caret);
      });
    },
    onError: (m) => showToast(m, { ms: 8000 }),
  };
  useHoldToTalk({ owner: "chat", holdKey: dict?.holdKey ?? "", enabled: dictOn, callbacks: dictCallbacks, canStart: () => !document.querySelector('[role="dialog"]') });
  return (
    <div className="mx-auto w-full min-w-0 max-w-(--chat-content-max-width)">
      <div className={cn("relative isolate", mentions.open && "z-30")}>
        {mentions.menu}
        <ComposerSurface.Shell>
          <ComposerSurface.Host>
            <ComposerSurface.Main>
              <ComposerSurface.Body>
                {attached.length > 0 && (
                  // Entries dragged onto "Fragen": context for the next question.
                  <div className="flex flex-wrap gap-1.5 pt-2.5 text-xs">
                    {attached.map((id) => (
                      <span key={id} className="inline-flex max-w-full min-w-0 items-center gap-1 rounded-md border border-border bg-muted/50 py-0.5 ps-2 pe-0.5">
                        <EntryCitationChip id={id} className="min-w-0" />
                        <button type="button" aria-label="Entfernen" onClick={() => detachEntry(id)} className="inline-flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-sm text-muted-foreground hover:bg-accent hover:text-foreground">
                          <XIcon className="size-3" />
                        </button>
                      </span>
                    ))}
                  </div>
                )}
                <textarea
                  ref={ref}
                  value={text}
                  rows={1}
                  onChange={(e) => {
                    setText(e.target.value);
                    mentions.sync();
                  }}
                  onSelect={mentions.sync}
                  onBlur={mentions.sync}
                  placeholder={aiOn ? (attached.length ? "Was möchtest du dazu wissen oder ändern?" : "Frag deinen Gedankenpalast … @ für Bearbeiter oder Thema") : "Keine KI aktiv – in den Einstellungen einen Anbieter aktivieren"}
                  onKeyDown={(e) => {
                    if (mentions.onKeyDown(e)) return;
                    // Enter sends, Shift+Enter is a new line.
                    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                      e.preventDefault();
                      send();
                    }
                  }}
                  className={COMPOSER_EDITOR}
                />
              </ComposerSurface.Body>
              <ComposerSurface.Footer
                primary={
                  <>
                    {dictOn && <DictationIndicator owner="chat" />}
                    {dictOn && <MicButton owner="chat" holdKey={dict!.holdKey} callbacks={dictCallbacks} />}
                    <Hint label="Senden (Enter)">
                      <ComposerSendButton aria-label="Senden" busy={working} disabled={working || !text.trim() || !aiOn} onClick={send} />
                    </Hint>
                  </>
                }
              >
                <div className="me-auto flex min-w-0 items-center gap-0.5">
                  <ChatModelPicker />
                </div>
              </ComposerSurface.Footer>
            </ComposerSurface.Main>
          </ComposerSurface.Host>
        </ComposerSurface.Shell>
      </div>
      <p className="mt-1.5 text-center text-2xs text-muted-foreground/80">Antworten basieren nur auf deinen Einträgen. Quellen anklicken, um zum Eintrag zu springen.</p>
    </div>
  );
}
