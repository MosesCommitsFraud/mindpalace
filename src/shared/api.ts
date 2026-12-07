// Contract between the Electron main process (electron/*) and the renderer (src/renderer/*).
// The preload script exposes `window.mindpalace: MindpalaceApi`.

import type { UsageSummary, UsageSummaryInput } from "./usage/contracts";
export type { UsageSummary, UsageSummaryInput } from "./usage/contracts";

/* ------------------------------------------------------------------ */
/* Data model (persisted as mindpalace.json in the user's data folder) */
/* ------------------------------------------------------------------ */

export type EntryKind = "gedanke" | "aufgabe";

export interface Subtask {
  id: string;
  text: string;
  done: boolean;
}

/** Repeating tasks: checking one off creates the next occurrence. interval defaults to 1. */
export interface Recurrence {
  kind: "daily" | "weekly" | "monthly" | "weekdays";
  interval?: number;
}

/** Where an imported entry came from (badge in the list; details in entry.original). */
export type ImportSource = "outlook" | "teams" | "mail" | "text" | "web";

export interface Entry {
  id: string;
  kind: EntryKind;
  title: string;
  /** Thoughts: the core sentence. Tasks: 1–2 neutral sentences. */
  body: string;
  /** Thoughts only: structured bullet points, "Stichwort: Inhalt" gets a bold keyword. */
  bullets: string[];
  topicId: string | null; // null = "Unsortiert"
  due: string | null; // ISO date YYYY-MM-DD
  /** Tasks: 0 keine, 1 niedrig, 2 mittel, 3 hoch, 4 dringend. */
  priority: Priority;
  /** Same as priority === 4 (kept for older files, exports and the AI). */
  urgent: boolean;
  done: boolean;
  doneAt: number | null;
  subtasks: Subtask[];
  /** Tasks only: one assignee short code, e.g. "MF". */
  assignee: string | null;
  pinned: boolean;
  archived: boolean;
  archivedAt: number | null;
  /** The original quick note the entry was formulated from. */
  original: string;
  createdAt: number;
  updatedAt: number;
  /** Custom sort order within its folder (lower first). */
  order: number;
  /** Reminder time (ms epoch), null = none. Tasks with a due date get the default reminder on creation. */
  remindAt: number | null;
  /** Tasks only: repeat rule, null = once. */
  recurrence: Recurrence | null;
  /** Set when the entry was created from an Outlook/Teams/clipboard import. */
  source: ImportSource | null;
  /** Ids of related entries ("Verknüpfen"), kept symmetric on both sides. */
  links: string[];
}

export interface TopicSummary {
  text: string;
  at: number;
}

export interface Topic {
  id: string;
  name: string;
  parentId: string | null;
  /** Archived folders disappear from the normal tree and show up in the archive tree. */
  archived: boolean;
  archivedAt: number | null;
  defaultAssignee: string | null;
  summary: TopicSummary | null;
  /** Icon name from TOPIC_ICONS (renderer), null = folder. */
  icon?: string | null;
  createdAt: number;
}

export interface TrashItem {
  id: string;
  deletedAt: number;
  type: "entry" | "topic";
  entry?: Entry;
  topic?: Topic;
  /** For topics: the ids of child topics / entries that moved up one level on delete. */
  movedTopicIds?: string[];
  movedEntryIds?: string[];
}

export interface AssigneeInfo {
  /** Full name, e.g. "Lena Krüger". */
  name: string;
  /** Further names or nicknames the person is called by. */
  aliases: string[];
}

export interface MindpalaceData {
  version: 1;
  topics: Topic[];
  entries: Entry[];
  trash: TrashItem[];
  assignees: string[];
  /** Chosen color per assignee code: a palette hue (0-359) or a free "#rrggbb"; others get one derived from the code. */
  assigneeColors?: Record<string, number | string>;
  /** Who is behind a code: full name and other names the person goes by ("Lena", "Leni"), so notes can say
   *  "Lena muss …" instead of "LK muss …". Keyed by code like assigneeColors. */
  assigneeInfo?: Record<string, AssigneeInfo>;
  /** Hints dismissed per topic ("Nicht jetzt"): topicId|"all" -> until timestamp. */
  snoozedStaleHint: Record<string, number>;
  assigneeAdoptionDismissed: boolean;
  /** AI summaries of views that are not a single topic ("all", "unsorted", "assignee:MF"). */
  viewSummaries?: Record<string, TopicSummary>;
  /** Duplicate candidates the user dismissed ("Ignorieren"): pair keys "idA|idB" (sorted). */
  ignoredDuplicates: string[];
}

/* ------------------------------------------------------------------ */
/* Chats ("Fragen"), persisted as chats.json next to mindpalace.json   */
/* ------------------------------------------------------------------ */

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  /** User: the question. Assistant: Markdown answer; entries are cited inline as [[entryId]]. */
  text: string;
  /** Assistant: ids of the entries the answer is based on. */
  citations?: string[];
  /** Assistant: the request failed; text holds the error message. */
  error?: boolean;
  /** User: the archive was included in the retrieval. */
  includeArchive?: boolean;
  /** User: entries dragged into the chat as context for this question. */
  attachments?: string[];
  /** Assistant: who answered and how long it took. */
  provider?: ProviderId;
  model?: string | null;
  durationMs?: number;
  at: number;
}

export interface ChatThread {
  id: string;
  title: string;
  /** Model picked in the chat composer (DevBench keeps one per thread). */
  provider?: ProviderId;
  model?: string;
  effort?: AiEffort;
  fastMode?: boolean;
  contextWindow?: string;
  thinking?: boolean;
  createdAt: number;
  updatedAt: number;
  messages: ChatMessage[];
}

export interface ChatsFile {
  version: 1;
  chats: ChatThread[];
}

/* ------------------------------------------------------------------ */
/* Settings (stored in Electron userData/settings.json)               */
/* ------------------------------------------------------------------ */

export type ProviderId = "claude" | "codex" | "local";
/** Providers backed by a CLI (install, login, usage limits). */
export type CliProviderId = Exclude<ProviderId, "local">;
export type ThemeMode = "light" | "dark" | "system";
export type AiTask = "formulate" | "steps" | "summarize" | "structure" | "chat" | "merge";

export interface ProviderSettings {
  enabled: boolean;
  /** Empty = auto-detect (PATH, DevBench tools folder, well-known install paths). */
  binaryPath: string;
  /** Empty = CLI default. e.g. "haiku", "sonnet", "opus" or "gpt-5.5-codex". */
  modelQuick: string;
  modelDefault: string;
  /** Claude: --effort; Codex: model_reasoning_effort. Empty = CLI default. */
  effortQuick: string;
  effortDefault: string;
  /** Codex only: CODEX_HOME override. Empty = ~/.codex */
  homePath: string;
}

/**
 * "Lokales Modell": an OpenAI-compatible server (e.g. the team's vLLM "Talos" at http://<ip>:8000/v1).
 * The CLI fields of ProviderSettings stay as harmless defaults.
 */
export interface LocalProviderSettings extends ProviderSettings {
  /** e.g. "http://10.0.0.5:8000/v1". A URL without a path gets "/v1" appended. */
  baseUrl: string;
  /** Shown everywhere instead of "Lokales Modell". Default "Talos". */
  displayName: string;
  /** Model id as listed by GET {baseUrl}/models. Empty = first listed model. */
  model: string;
  /** Optional bearer token. */
  apiKey: string;
  /** Optional custom icon as data URL (png/svg/jpg/webp, ≤ 256 KB). "" = default server icon. */
  iconDataUrl: string;
}

/** What the local server tells about one model (electron/localCaps.ts, port of Talos' model probes). */
export interface LocalModelCaps {
  id: string;
  /** vLLM's served path, e.g. "/models/Qwen4-35B-A3B-NVFP4". */
  root: string | null;
  /** Hugging Face organisation, looked up only when the name alone gives no icon. */
  org: string | null;
  /** Brand icon key (renderer: ./model-icons/<key>.svg) from name, root, org or host; null = none. */
  iconKey: string | null;
  /** The organisation's profile picture when the icon set has no mark for it. */
  avatarDataUrl: string | null;
  /** Measured `reasoning_effort` levels, faster → more thorough; [] = none / not measurable. */
  efforts: string[];
  /** The level the model uses without a value. */
  effortDefault: string | null;
}

export interface Settings {
  /** Folder that holds mindpalace.json and the Markdown mirror. Null until chosen in onboarding. */
  dataDir: string | null;
  /** Appearance mode: light, dark or follow the system. */
  theme: ThemeMode;
  /** DevBench theme: "default" (standard palette) or a built-in id ("grove", "ocean", "ember", "iris"). */
  themeId: string;
  /** Per-appearance overrides of themeId, as DevBench's theme halves: a theme id for light and/or dark. */
  themeHalves: { light?: string; dark?: string };
  activeProvider: ProviderId;
  /** Used when the standard provider (activeProvider) is unreachable or fails; null = no fallback. */
  fallbackProvider: ProviderId | null;
  /** Model the fallback provider uses; "" = that provider's configured model. Reset when fallbackProvider changes. */
  fallbackModel: string;
  providers: Record<CliProviderId, ProviderSettings> & { local: LocalProviderSettings };
  /** Write Markdown files per topic next to mindpalace.json on every save. */
  markdownMirror: boolean;
  globalHotkey: string; // Electron accelerator, "" = off. Default "Alt+Shift+N"
  autoCheckUpdates: boolean;
  updateChannel: "latest" | "beta";
  notifications: NotificationSettings;
  /** Voice dictation (mic in the composer and in the quick-capture window). */
  dictation: DictationSettings;
}

/* ------------------------------------------------------------------ */
/* Dictation (like Hex: hold a key, speak, release → text)            */
/* ------------------------------------------------------------------ */

/** "server" = OpenAI-compatible /audio/transcriptions (e.g. vLLM on a DGX); "local" = built-in engine (transcribe.cpp, Hex's models). */
export type DictationEngine = "off" | "server" | "local";

export interface DictationSettings {
  engine: DictationEngine;
  /** ISO 639-1 code ("de", "en") or "auto". */
  language: string;
  /** e.g. "http://talos:8000/v1" – Mindpalace posts to {serverUrl}/audio/transcriptions. */
  serverUrl: string;
  serverModel: string; // default "cohere-transcribe"
  serverApiKey: string; // optional, sent as Bearer token
  /** Local model id from the built-in catalog (Hex's ids), e.g. "parakeet_v3", "cohere_transcribe". */
  localModel: string;
  /** In-app hold-to-talk key (KeyboardEvent.code with modifiers), e.g. "Ctrl+Space"; "" = off. Tap = toggle. */
  holdKey: string;
  /** After dictating in the composer, run "Ausformulieren" right away. */
  autoFormulate: boolean;
}

export interface LocalModelProgress {
  id: string;
  state: "downloading" | "verifying" | "done" | "error" | "cancelled" | "removed";
  receivedBytes: number;
  totalBytes: number;
  error?: string;
}

export interface LocalModelInfo {
  id: string;
  name: string;
  note: string | null;
  /** ISO codes; "*" = any language. */
  languages: string[];
  detectsLanguage: boolean;
  bytes: number;
  /** Word error rate in percent (Hex's figures), null if unpublished. */
  wer: number | null;
  realtime: string;
  /** Hugging Face repository the file comes from. */
  repository: string;
  installed: boolean;
  /** Currently in memory. */
  loaded: boolean;
  /** Running download, if any. */
  progress: LocalModelProgress | null;
}

export interface DictationStatus {
  engine: DictationEngine;
  /** Configured well enough to try (server URL set / local model downloaded). Not a reachability check. */
  ready: boolean;
  /** German one-liner for the UI. */
  message: string;
  local: { modelsDir: string; model: string; installed: boolean; loaded: boolean };
  /** Local engine on Windows: the Visual C++ runtime the engine's DLLs need is not installed. */
  runtimeMissing?: boolean;
}

/** durationMs = length of the audio, elapsedMs = time the engine took. */
export type DictationResult = { ok: true; text: string; durationMs: number; elapsedMs: number } | { ok: false; error: string };

export type DictationTestResult = { ok: true; message: string } | { ok: false; error: string };

/** Sent from the quick-capture window to the main window, which creates the entry and formulates it. */
export interface QuickCapturePayload {
  text: string;
  /** null = AI picks the topic ("automatisch"). */
  topicId: string | null;
  at: number;
}


export interface NotificationSettings {
  /** Native reminder notifications on/off. */
  enabled: boolean;
  /** "HH:MM" on the due day for new tasks with a due date; "" = no default reminder. */
  defaultReminderTime: string;
}

/* ------------------------------------------------------------------ */
/* AI                                                                  */
/* ------------------------------------------------------------------ */

/** Composer "Denkstufe": "" = the provider's configured default; "max" maps to Codex's "xhigh". */
export type Priority = 0 | 1 | 2 | 3 | 4;

export type AiEffort = "" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max" | "ultracode" | "ultrathink";

export interface AiRequest {
  task: AiTask;
  /** Optional thinking level for this request (chat composer choice). */
  effort?: AiEffort;
  /** Optional model for this request (chat composer); undefined = the provider's configured model. */
  model?: string;
  /** Chat composer traits (DevBench model picker): Claude fast mode / Codex fast tier. */
  fastMode?: boolean;
  /** Claude: context window option id ("1m" appends "[1m]" to the model). */
  contextWindow?: string;
  /** Claude models with an on/off thinking switch. */
  thinking?: boolean;
  /** Full prompt text (system rules + context + user note), already built by the renderer. */
  prompt: string;
  /** JSON Schema the answer must follow. */
  schema: Record<string, unknown>;
  /** Optional provider override; default = settings.activeProvider. */
  provider?: ProviderId;
}

export type AiResult =
  | {
      ok: true;
      data: unknown;
      provider: ProviderId;
      model: string | null;
      durationMs: number;
      costUsd?: number;
      /** Token counts when the provider reports them (local OpenAI-compatible server). */
      usage?: { inputTokens: number; outputTokens: number };
      /** Set when the standard provider failed and the fallback answered. */
      fallbackFrom?: ProviderId;
      /** Why the standard provider failed (its error message). */
      fallbackReason?: string;
    }
  | { ok: false; error: string; provider: ProviderId };

/* ------------------------------------------------------------------ */
/* Providers & usage (same shape as DevBench's usage limits)           */
/* ------------------------------------------------------------------ */

export interface CliInstallProgress {
  id: ProviderId;
  phase: "resolving" | "downloading" | "verifying" | "extracting" | "done" | "error";
  percent: number; // 0..100 (downloading), else 0 or 100
  version?: string;
  message?: string;
}

export interface ProviderStatus {
  id: ProviderId;
  label: string; // "Claude Code" | "Codex"
  enabled: boolean;
  installed: boolean;
  binaryPath: string | null;
  /** "managed" = installed by Mindpalace into its tools folder; "system" = found on PATH/elsewhere; "custom" = settings.binaryPath. */
  source: "managed" | "system" | "custom" | null;
  version: string | null;
  /** Latest known published version (cached), for the "Update" button. */
  latestVersion: string | null;
  updateAvailable: boolean;
  auth: { status: "authenticated" | "unauthenticated" | "unknown"; account?: string; plan?: string };
  message?: string;
  checkedAt: number;
}

export interface UsageWindow {
  /** "Session (5 Std.)", "Woche", "Woche · Opus" ... */
  label: string;
  usedPercent: number; // 0..100
  resetsAt: string | null; // ISO
  windowMinutes?: number;
}

export interface ProviderUsage {
  /** Only CLI providers have subscription limits; the local model is never listed. */
  id: CliProviderId;
  available: boolean;
  plan?: string;
  windows: UsageWindow[];
  reason?: "unauthenticated" | "unsupported" | "failed";
  message?: string;
  checkedAt: number;
}

/* ------------------------------------------------------------------ */
/* Updates (mirrors DevBench's desktop update states)                  */
/* ------------------------------------------------------------------ */

export type UpdateState =
  | { status: "disabled"; reason: string } // dev build / portable
  | { status: "idle"; checkedAt: number | null }
  | { status: "checking" }
  | { status: "available"; version: string; releaseNotes: string | null; releaseDate: string | null }
  | { status: "downloading"; version: string; percent: number; bytesPerSecond: number }
  | { status: "ready"; version: string; releaseNotes: string | null }
  | { status: "upToDate"; checkedAt: number }
  | { status: "error"; message: string };

/* ------------------------------------------------------------------ */
/* Reminders & import                                                  */
/* ------------------------------------------------------------------ */

/** One scheduled reminder, pushed by the renderer whenever data changes. */
export interface ReminderItem {
  entryId: string;
  topicId: string | null;
  /** ms epoch */
  at: number;
  title: string;
  /** Topic path + due, e.g. "Vertrieb · fällig Mo., 8. Dez." */
  body: string;
}

/** Sent from main when the user interacts with a reminder notification. */
export type ReminderAction =
  | { type: "open"; entryId: string; topicId: string | null }
  | { type: "done"; entryId: string; topicId: string | null }
  | { type: "snooze"; entryId: string; topicId: string | null; until: number };

/** A mail / chat message / text extracted from a drop or the clipboard. */
export interface ImportedMessage {
  source: ImportSource;
  subject: string;
  from: string;
  /** ISO timestamp, null = unknown */
  date: string | null;
  /** Plain text body (already trimmed to a sensible length). */
  body: string;
  fileName?: string;
}

export type ImportResult = { ok: true; message: ImportedMessage } | { ok: false; error: string; fallback: ImportedMessage };

/* ------------------------------------------------------------------ */
/* Bridge                                                              */
/* ------------------------------------------------------------------ */

export interface LoadResult {
  /** null when the folder has no mindpalace.json yet. */
  data: MindpalaceData | null;
  path: string;
}

export interface MindpalaceApi {
  platform: NodeJS.Platform;
  appVersion(): Promise<string>;

  settings: {
    get(): Promise<Settings>;
    update(patch: Partial<Settings>): Promise<Settings>;
  };

  storage: {
    /** Opens a folder picker; returns the chosen folder or null. Does not change settings. */
    pickFolder(): Promise<string | null>;
    /** Loads mindpalace.json from settings.dataDir. */
    load(): Promise<LoadResult>;
    /** Atomically writes mindpalace.json (+ Markdown mirror if enabled). */
    save(data: MindpalaceData, markdown: Record<string, string>): Promise<{ ok: true; savedAt: number } | { ok: false; error: string }>;
    openFolder(): Promise<void>;
    /** Save dialog for a backup ZIP; bytes produced by the renderer (JSZip). */
    exportZip(fileName: string, bytes: Uint8Array): Promise<string | null>;
    /** Save dialog for a single .json file. */
    saveAs(fileName: string, json: string): Promise<string | null>;
    /** Open dialog for a .json backup; returns its text or null. */
    importJson(): Promise<string | null>;
    /** chats.json in the data folder (null when missing). Kept apart from mindpalace.json: not undoable, no Markdown mirror. */
    loadChats(): Promise<ChatsFile | null>;
    saveChats(chats: ChatsFile): Promise<{ ok: true } | { ok: false; error: string }>;
  };

  ai: {
    run(req: AiRequest): Promise<AiResult>;
  };

  providers: {
    status(): Promise<ProviderStatus[]>;
    usage(): Promise<ProviderUsage[]>;
    /** Opens a terminal window running `claude` (then /login) or `codex login` so the user can sign in. */
    login(id: ProviderId): Promise<void>;
    /** Latest published CLI version (Claude: downloads.claude.ai stable channel, Codex: releases.openai.com latest channel). */
    latestVersion(id: ProviderId): Promise<string | null>;
    /** Downloads + verifies (SHA256) + activates the latest CLI into the app's managed tools folder. Also used for updates. */
    install(id: ProviderId): Promise<{ ok: true; version: string } | { ok: false; error: string }>;
    onInstallProgress(cb: (p: CliInstallProgress) => void): () => void;
    /**
     * Token/cost history from local Claude Code + Codex transcripts, as DevBench's usage.summary:
     * the single local environment's UsageSummary (merge with src/shared/usage/usageMerge.mergeUsage,
     * environmentId LOCAL_ENVIRONMENT_ID). Build the input with usageFormat.makeWindow(days, now, resolution).
     * Rejects with "Usage read failed (invalidWindow|scanFailed): ..." on a bad window.
     */
    usageSummary(input: UsageSummaryInput): Promise<UsageSummary>;
    /** Model ids from GET {providers.local.baseUrl}/models (empty when unreachable). */
    localModels(): Promise<string[]>;
    /** Icon hints and measured reasoning-effort levels per served model (refresh = measure again). */
    localCaps(refresh?: boolean): Promise<LocalModelCaps[]>;
    /** File dialog for the local provider's icon (png/svg/jpg/webp ≤ 256 KB). null = cancelled. */
    pickLocalIcon(): Promise<{ ok: true; dataUrl: string } | { ok: false; error: string } | null>;
  };

  updates: {
    state(): Promise<UpdateState>;
    check(): Promise<UpdateState>;
    download(): Promise<void>;
    install(): Promise<void>;
    onState(cb: (s: UpdateState) => void): () => void;
  };

  dictation: {
    status(): Promise<DictationStatus>;
    /** Checks the configured engine end to end (server: /models + a short silent clip; local: model load + clip). */
    test(): Promise<DictationTestResult>;
    /** Local engine: loads the model while the user is still speaking. No-op for other engines. */
    prepare(): Promise<void>;
    /** 16 kHz mono PCM16 WAV bytes (src/shared/wav.ts encodeWav). */
    transcribe(wav: Uint8Array): Promise<DictationResult>;
    /** Built-in model catalog with download state. */
    models(): Promise<LocalModelInfo[]>;
    /** Downloads a model from Hugging Face (resumes, verifies SHA-256). Resolves when done; progress via onModelProgress. */
    downloadModel(id: string): Promise<{ ok: true } | { ok: false; error: string }>;
    cancelDownload(id: string): Promise<void>;
    deleteModel(id: string): Promise<void>;
    openModelsFolder(): Promise<void>;
    /** Downloads and runs Microsoft's Visual C++ runtime installer (UAC prompt). */
    installRuntime(): Promise<{ ok: true } | { ok: false; error: string }>;
    onModelProgress(cb: (p: LocalModelProgress) => void): () => void;
  };

  quick: {
    /** Quick-capture window: hand a note to the main window and hide. */
    submit(payload: QuickCapturePayload): Promise<void>;
    hide(): void;
    /** Quick-capture window: fit the window to its content height (px). */
    resize(height: number): void;
    /** Quick-capture window: fired each time the window is shown. */
    onShow(cb: () => void): () => void;
    /** Main window: captures that arrived before it was ready; also marks it ready for pushes. */
    takePending(): Promise<QuickCapturePayload[]>;
    /** Main window: a capture from the quick window. */
    onCapture(cb: (p: QuickCapturePayload) => void): () => void;
  };

  window: {
    /** Taskbar overlay with the number of open tasks (0 = none). */
    setBadge(count: number, dataUrl: string | null): void;
    /** Fired when the main window should focus its composer (legacy; the global hotkey now opens the quick-capture window). */
    onQuickCapture(cb: () => void): () => void;
    openExternal(url: string): void;
    /** process.platform of the app ("win32", "darwin", "linux"). */
    platform: string;
    /** Caption buttons of the frameless window (Windows/Linux). */
    control(action: "minimize" | "toggle-maximize" | "close"): Promise<void>;
    getState(): Promise<WindowState>;
    onState(cb: (s: WindowState) => void): () => void;
  };

  reminders: {
    /** Replaces the main process' reminder list (call on every data change). */
    setSchedule(items: ReminderItem[]): void;
    /** Shows a test notification; false when the system does not support notifications. */
    test(): Promise<boolean>;
    onAction(cb: (a: ReminderAction) => void): () => void;
  };

  importer: {
    /** Parses a dropped .eml / .msg (bytes read in the renderer, so Outlook's virtual files work too). */
    parseFile(name: string, bytes: Uint8Array): Promise<ImportResult>;
    /** Dropped / pasted text (+ optional HTML) -> message (detects Teams / Outlook headers / URLs). */
    parseText(text: string, html?: string): Promise<ImportedMessage | null>;
    /** Reads the system clipboard (text + HTML); null when empty. */
    fromClipboard(): Promise<ImportedMessage | null>;
  };
}

export interface WindowState {
  maximized: boolean;
  fullscreen: boolean;
}

declare global {
  interface Window {
    mindpalace: MindpalaceApi;
  }
}
