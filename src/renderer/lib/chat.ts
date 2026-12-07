// "Fragen": chat history (chats.json in the data folder) and asking the configured provider.
import { useSyncExternalStore } from "react";
import type { AiEffort, ChatMessage, ChatThread, ChatsFile, ProviderId } from "../../shared/api";
import { buildChatPrompt, CHAT_SCHEMA, runAiFull } from "./ai";
import { uid } from "./model";
import { buildChatContext } from "./search";
import { getState } from "./store";

const MAX_CHATS = 50;

export interface ChatState {
  loaded: boolean;
  chats: ChatThread[];
  /** null = new, empty chat. */
  currentId: string | null;
  /** Chat id with a request in flight, and when it started. */
  pending: { chatId: string; startedAt: number } | null;
  includeArchive: boolean;
  /** Entries dragged into the composer; sent as context with the next question. */
  attached: string[];
  /** Model for the next question (DevBench composer model picker). provider null = the active provider. */
  selection: ChatSelection;
}

export interface ChatSelection {
  provider: ProviderId | null;
  /** undefined = the provider's configured model. */
  model?: string;
  effort: AiEffort;
  /** Claude Fast Mode / Codex Fast service tier. */
  fastMode?: boolean;
  contextWindow?: string;
  thinking?: boolean;
}

/** The traits of a selection that are stored on a chat and sent with each question. */
function traits(sel: ChatSelection) {
  return {
    ...(sel.fastMode ? { fastMode: true } : {}),
    ...(sel.contextWindow ? { contextWindow: sel.contextWindow } : {}),
    ...(typeof sel.thinking === "boolean" ? { thinking: sel.thinking } : {}),
  };
}

const SELECTION_KEY = "mindpalace:chatSelection";
function readSelection(): ChatSelection {
  try {
    const v = JSON.parse(localStorage.getItem(SELECTION_KEY) ?? "null");
    if (v && typeof v === "object") return { provider: v.provider ?? null, ...(typeof v.model === "string" ? { model: v.model } : {}), effort: v.effort ?? "", ...traits(v) };
  } catch {
    /* ignore */
  }
  return { provider: null, effort: "" };
}

let st: ChatState = { loaded: false, chats: [], currentId: null, pending: null, includeArchive: false, attached: [], selection: readSelection() };
const ls = new Set<() => void>();
function set(patch: Partial<ChatState>) {
  st = { ...st, ...patch };
  for (const l of ls) l();
}
export function getChatState() {
  return st;
}
export function useChat<T>(sel: (s: ChatState) => T): T {
  return useSyncExternalStore(
    (l) => {
      ls.add(l);
      return () => ls.delete(l);
    },
    () => sel(st),
  );
}

export async function loadChats() {
  if (st.loaded) return;
  const file = await window.mindpalace.storage.loadChats().catch(() => null);
  const chats = (file?.chats ?? []).filter((c) => c && c.id && Array.isArray(c.messages));
  set({ loaded: true, chats: chats.sort((a, b) => b.updatedAt - a.updatedAt) });
}

let saveTimer: ReturnType<typeof setTimeout> | null = null;
function persist() {
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    const file: ChatsFile = { version: 1, chats: st.chats.slice(0, MAX_CHATS) };
    void window.mindpalace.storage.saveChats(file);
  }, 300);
}

function upsert(chat: ChatThread) {
  const chats = [chat, ...st.chats.filter((c) => c.id !== chat.id)].slice(0, MAX_CHATS);
  set({ chats });
  persist();
}

export function newChat() {
  set({ currentId: null });
}
export function openChat(id: string) {
  const c = st.chats.find((x) => x.id === id);
  // A chat continues with the model it was started with.
  const selection = c?.provider ? { provider: c.provider, ...(c.model !== undefined ? { model: c.model } : {}), effort: c.effort ?? "", ...traits(c as ChatSelection) } : st.selection;
  set({ currentId: id, selection });
}

export function setSelection(sel: ChatSelection) {
  set({ selection: sel });
  try {
    localStorage.setItem(SELECTION_KEY, JSON.stringify(sel));
  } catch {
    /* ignore */
  }
  const c = currentChat();
  if (c) upsertQuiet({ ...c, provider: sel.provider ?? undefined, model: sel.model, effort: sel.effort, fastMode: undefined, contextWindow: undefined, thinking: undefined, ...traits(sel) });
}

export function renameChat(id: string, title: string) {
  const c = st.chats.find((x) => x.id === id);
  const t = title.trim();
  if (c && t) upsertQuiet({ ...c, title: t.slice(0, 120) });
}

/** Saves a chat without moving it to the top of the list. */
function upsertQuiet(chat: ChatThread) {
  set({ chats: st.chats.map((c) => (c.id === chat.id ? chat : c)) });
  persist();
}
/** An entry dropped on "Fragen": starts a new chat unless entries are already waiting in the composer. */
export function attachEntry(id: string) {
  if (st.attached.includes(id)) return;
  set(st.attached.length ? { attached: [...st.attached, id] } : { attached: [id], currentId: null });
}
export function detachEntry(id: string) {
  set({ attached: st.attached.filter((x) => x !== id) });
}

export function setIncludeArchive(v: boolean) {
  set({ includeArchive: v });
}
export function deleteChat(id: string) {
  set({ chats: st.chats.filter((c) => c.id !== id), currentId: st.currentId === id ? null : st.currentId });
  persist();
}

export function currentChat(s: ChatState = st): ChatThread | null {
  return s.currentId ? s.chats.find((c) => c.id === s.currentId) ?? null : null;
}

function titleFrom(q: string) {
  const t = q.replace(/\s+/g, " ").trim();
  return t.length > 60 ? t.slice(0, 57) + " …" : t;
}

/** Asks a question in the current chat (creating one if needed). Multi-turn: earlier Q/A go into the prompt. */
export async function ask(question: string) {
  const q = question.trim();
  if (!q || st.pending) return;
  const now = Date.now();
  let chat = currentChat();
  const includeArchive = st.includeArchive || /\barchiv/i.test(q);
  const known = new Set(getState().data.entries.map((e) => e.id));
  const attached = st.attached.filter((id) => known.has(id));
  const userMsg: ChatMessage = {
    id: uid(),
    role: "user",
    text: q,
    at: now,
    ...(includeArchive ? { includeArchive: true } : {}),
    ...(attached.length ? { attachments: attached } : {}),
  };
  const history = chat ? chat.messages.filter((m) => !m.error).map((m) => ({ role: m.role, text: m.text })) : [];
  const sel = st.selection;
  const pick = { provider: sel.provider ?? undefined, model: sel.model, effort: sel.effort, ...traits(sel) };
  chat = chat
    ? { ...chat, ...pick, updatedAt: now, messages: [...chat.messages, userMsg] }
    : { id: uid(), title: titleFrom(q), ...pick, createdAt: now, updatedAt: now, messages: [userMsg] };
  set({ currentId: chat.id, pending: { chatId: chat.id, startedAt: now }, attached: [] });
  upsert(chat);
  const chatId = chat.id;

  let reply: ChatMessage;
  try {
    const data = getState().data;
    const prevQuestions = history.filter((h) => h.role === "user").slice(-2).map((h) => h.text).join("\n");
    // Entries attached earlier in this chat stay in focus for follow-up questions.
    const pinned = [...new Set([...(chat.messages.flatMap((m) => m.attachments ?? [])), ...attached])].filter((id) => known.has(id));
    const ctx = buildChatContext(q, data, { includeArchive, history: prevQuestions, pinned });
    const prompt = buildChatPrompt({ question: q, context: ctx.text, history, attached: pinned.length > 0 });
    const run = await runAiFull<{ answer: string; citations: string[] }>("chat", prompt, CHAT_SCHEMA, {
      ...(sel.provider ? { provider: sel.provider } : {}),
      ...(sel.model !== undefined ? { model: sel.model } : {}),
      effort: sel.effort,
      ...traits(sel),
    });
    const res = run.data;
    const inline = [...(res.answer ?? "").matchAll(/\[\[([^\]\s]+)\]\]/g)].map((m) => m[1]);
    const citations = [...new Set([...(res.citations ?? []), ...inline])].filter((id) => known.has(id));
    reply = {
      id: uid(),
      role: "assistant",
      text: (res.answer ?? "").trim() || "(keine Antwort)",
      citations,
      provider: run.provider,
      model: run.model,
      durationMs: run.durationMs,
      at: Date.now(),
    };
  } catch (err) {
    reply = { id: uid(), role: "assistant", text: (err as Error).message || String(err), error: true, at: Date.now() };
  }
  const latest = st.chats.find((c) => c.id === chatId);
  if (latest) upsert({ ...latest, updatedAt: Date.now(), messages: [...latest.messages, reply] });
  set({ pending: null });
}

/** Last question before an assistant message (for "Als Gedanke speichern"). */
export function questionFor(chat: ChatThread, messageId: string): string {
  const i = chat.messages.findIndex((m) => m.id === messageId);
  for (let j = i - 1; j >= 0; j--) if (chat.messages[j].role === "user") return chat.messages[j].text;
  return chat.title;
}
