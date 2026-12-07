// Token/cost usage summary from local transcripts (Claude Code + Codex), ported from DevBench's
// apps/server/src/usage (usageTranscriptReader, usageScanCache, UsageService.scanSummary). Returns
// DevBench's per-environment UsageSummary; the renderer merges it with src/shared/usage/usageMerge.
// Electron-free so node --test can load it.
//
// Pipeline: walk each source dir (readdir order) -> keep files modified since window start - 36h ->
// parse new/changed files line by line (incremental resume for appended files) -> per-file dedupe ->
// UsageAggregator (cross-file dedupe, pricing, buckets) -> sources + pricing metadata.
import { createReadStream } from "node:fs";
import { open, readdir, readFile, rename, stat, writeFile, type FileHandle } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import * as zlib from "node:zlib";
import {
  USAGE_CONTRACT_VERSION,
  type UsageProviderKind,
  type UsageSource,
  type UsageSummary,
  type UsageSummaryInput,
} from "../src/shared/usage/contracts";
import { formatMalformedUsageWarning } from "../src/shared/usage/usageFormat";
import { canonicalModelFilter, mergeUsageCopies, UsageAggregator, usageTimestampFilter } from "./usageAggregation";
import { claudeUsageFormat, codexUsageFormat, type TranscriptFormat, type UsageProvider, type UsageRecord, type UsageSpeed } from "./usageFormats";
import type { RateTable, RatesPricingInfo } from "./usagePricing";

const FORMATS: Record<UsageProvider, TranscriptFormat<unknown>> = {
  claude: claudeUsageFormat as TranscriptFormat<unknown>,
  codex: codexUsageFormat as TranscriptFormat<unknown>,
};
const SHARED_SESSION_PROVIDERS: ReadonlySet<string> = new Set(
  (Object.keys(FORMATS) as UsageProvider[]).filter((p) => FORMATS[p].sharedSessionsAcrossFiles),
);

// mtime slack includes writes just before local midnight on the window's first day.
const MTIME_SLACK_MS = 36 * 60 * 60 * 1000;
const HOUR_MS = 60 * 60 * 1000;
const MAX_HOURLY_WINDOW_MS = 24 * HOUR_MS;
const READ_CHUNK_BYTES = 256 * 1024;
const READ_CONCURRENCY = 4;
const WALK_CONCURRENCY = 16;
const STAT_CONCURRENCY = 32;
const GUARD_LENGTH = 64;
const NEWLINE = 0x0a;
const CARRIAGE_RETURN = 0x0d;
const DISK_CACHE_VERSION = 1;
/** Disk cache drops files not modified for this long. */
const DISK_CACHE_MAX_AGE_MS = 400 * 24 * HOUR_MS;
const SUMMARY_CACHE_CAPACITY = 16;

/* ------------------------------------------------------------------ */
/* File listing                                                        */
/* ------------------------------------------------------------------ */

interface TranscriptFile {
  path: string;
  size: number;
  mtimeMs: number;
}

const zstdSupported = typeof (zlib as { createZstdDecompress?: unknown }).createZstdDecompress === "function";

function isTranscriptName(name: string): boolean {
  return name.endsWith(".jsonl") || (zstdSupported && name.endsWith(".jsonl.zst"));
}

/** Preserves readdir order (first-seen deduplication depends on it). `missing` = the root itself is unreadable. */
export async function listTranscriptFiles(
  root: string,
  sinceMs: number,
): Promise<{ files: TranscriptFile[]; walked: string[]; missing: boolean }> {
  let reading = 0;
  let missing = false;
  const waiting: Array<() => void> = [];
  const walk = async (dir: string): Promise<string[]> => {
    if (reading < WALK_CONCURRENCY) reading += 1;
    else await new Promise<void>((resume) => waiting.push(resume));
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      if (dir === root) missing = true;
      return [];
    } finally {
      const next = waiting.shift();
      if (next === undefined) reading -= 1;
      else next();
    }
    const found = await Promise.all(
      entries.map((entry) => {
        const child = path.join(dir, entry.name);
        if (entry.isDirectory()) return walk(child);
        return isTranscriptName(entry.name) ? [child] : [];
      }),
    );
    return found.flat();
  };
  const candidates = await walk(root);
  const found: Array<TranscriptFile | undefined> = new Array(candidates.length);
  const queue = candidates.entries();
  const statQueued = async (): Promise<void> => {
    for (const [index, p] of queue) {
      try {
        const s = await stat(p);
        // Opening a FIFO or device for reading can block forever.
        if (s.isFile() && s.mtimeMs >= sinceMs) found[index] = { path: p, size: s.size, mtimeMs: s.mtimeMs };
      } catch {
        /* vanished or unreadable */
      }
    }
  };
  await Promise.all(Array.from({ length: Math.min(STAT_CONCURRENCY, candidates.length) }, statQueued));
  return { files: found.filter((f): f is TranscriptFile => f !== undefined), walked: candidates, missing };
}

async function readDirectoryVolumeId(dir: string): Promise<string> {
  try {
    const s = await stat(dir, { bigint: true });
    return `${s.dev}:${s.ino}`;
  } catch {
    return "";
  }
}

/* ------------------------------------------------------------------ */
/* Streaming transcript reader with incremental resume                 */
/* ------------------------------------------------------------------ */

/** Resume only if the bytes before resumeOffset still match the guard hash (rewritten files would corrupt totals). */
export interface ParsePosition {
  /** Device and inode, so a file renamed over the path never resumes on a matching guard. */
  fileId: string;
  resumeOffset: number;
  guardLength: number;
  guardHash: number;
  /** JSON-serializable format state after the last complete line. */
  state: unknown;
}

export interface ParseResult {
  records: UsageRecord[];
  /** Records from an unterminated last line; reread on the next scan. */
  tailRecords: UsageRecord[];
  /** Timestamps of malformed/inconsistent records (whole file, incl. the tentative tail). */
  malformedRecords: number[];
  position: ParsePosition;
  resumed: boolean;
}

function fnv1a(buffer: Buffer): number {
  let hash = 0x811c9dc5;
  for (let i = 0; i < buffer.length; i += 1) {
    hash ^= buffer[i]!;
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}

const cloneState = <T>(state: T): T => (state === undefined ? state : (JSON.parse(JSON.stringify(state)) as T));

async function guardMatches(handle: FileHandle, position: ParsePosition): Promise<boolean> {
  if (position.guardLength <= 0 || position.guardLength > GUARD_LENGTH) return false;
  try {
    const window = Buffer.alloc(position.guardLength);
    const { bytesRead } = await handle.read(window, 0, position.guardLength, position.resumeOffset - position.guardLength);
    return bytesRead === position.guardLength && fnv1a(window) === position.guardHash;
  } catch {
    return false;
  }
}

async function* readChunks(handle: FileHandle, filePath: string, start: number, compressed: boolean): AsyncGenerator<Buffer> {
  if (compressed) {
    const decompress = (zlib as unknown as { createZstdDecompress(): NodeJS.ReadWriteStream }).createZstdDecompress();
    yield* createReadStream(filePath, { highWaterMark: READ_CHUNK_BYTES }).pipe(decompress) as AsyncIterable<Buffer>;
    return;
  }
  const buffer = Buffer.allocUnsafe(READ_CHUNK_BYTES);
  for (let position = start; ; ) {
    const { bytesRead } = await handle.read(buffer, 0, buffer.length, position);
    if (bytesRead === 0) return;
    position += bytesRead;
    yield buffer.subarray(0, bytesRead);
  }
}

/** Returns null on read failure (caching it as empty would hide usage until size/mtime changes). */
export async function readTranscriptRecords(
  filePath: string,
  format: TranscriptFormat<unknown>,
  resumeFrom?: ParsePosition,
): Promise<ParseResult | null> {
  const compressed = filePath.endsWith(".jsonl.zst");
  let handle: FileHandle;
  try {
    handle = await open(filePath, "r");
  } catch {
    return null;
  }
  try {
    const needles = format.usageMarkers.map((m) => Buffer.from(m));
    const mightCarryUsage = (line: Buffer) => needles.some((n) => line.includes(n));
    const s = await handle.stat({ bigint: true });
    const fileId = `${s.dev}:${s.ino}`;
    let state: unknown = format.initialState?.();
    let start = 0;
    let resumed = false;
    if (
      !compressed &&
      resumeFrom !== undefined &&
      resumeFrom.fileId === fileId &&
      resumeFrom.resumeOffset > 0 &&
      (format.initialState === undefined || (typeof resumeFrom.state === "object" && resumeFrom.state !== null)) &&
      (await guardMatches(handle, resumeFrom))
    ) {
      if (format.initialState !== undefined) state = cloneState(resumeFrom.state);
      start = resumeFrom.resumeOffset;
      resumed = true;
    }

    const parseLine = (line: Buffer, lineState: unknown, out: UsageRecord[]) => {
      if (line.length === 0 || !mightCarryUsage(line)) return;
      const content = line[line.length - 1] === CARRIAGE_RETURN ? line.subarray(0, -1) : line;
      try {
        for (const record of format.parseLine(content.toString("utf8"), lineState)) out.push(record);
      } catch {
        /* never let one odd line break the scan */
      }
    };

    const records: UsageRecord[] = [];
    let resumeOffset = start;
    let scanOffset = start;
    let pending: Buffer[] = [];
    let pendingBytes = 0;
    for await (const chunk of readChunks(handle, filePath, start, compressed)) {
      let lineStart = 0;
      while (lineStart < chunk.length) {
        const nl = chunk.indexOf(NEWLINE, lineStart);
        if (nl === -1) {
          // Copy: the next read overwrites the chunk this segment points into.
          pending.push(Buffer.from(chunk.subarray(lineStart)));
          pendingBytes += chunk.length - lineStart;
          break;
        }
        if (pendingBytes === 0) {
          parseLine(chunk.subarray(lineStart, nl), state, records);
        } else {
          pending.push(chunk.subarray(lineStart, nl));
          parseLine(Buffer.concat(pending), state, records);
          pending = [];
          pendingBytes = 0;
        }
        lineStart = nl + 1;
        resumeOffset = scanOffset + lineStart;
      }
      scanOffset += chunk.length;
    }

    // Parse the unfinished tail against copied state so the next scan can replay from resumeOffset.
    const committedState = cloneState(state);
    const tailRecords: UsageRecord[] = [];
    const tailState = cloneState(state);
    if (pendingBytes > 0) parseLine(Buffer.concat(pending), tailState, tailRecords);

    const guardLength = compressed ? 0 : Math.min(GUARD_LENGTH, resumeOffset);
    let guardHash = 0;
    if (guardLength > 0) {
      const window = Buffer.alloc(guardLength);
      await handle.read(window, 0, guardLength, resumeOffset - guardLength);
      guardHash = fnv1a(window);
    }
    return {
      records,
      tailRecords,
      malformedRecords: [...(format.readMalformedRecords?.(tailState) ?? [])],
      position: { fileId, resumeOffset: compressed ? 0 : resumeOffset, guardLength, guardHash, state: committedState ?? null },
      resumed,
    };
  } catch {
    return null;
  } finally {
    await handle.close().catch(() => undefined);
  }
}


/* ------------------------------------------------------------------ */
/* Per-file dedupe (usageScanCache.dedupeWithinFile)                   */
/* ------------------------------------------------------------------ */

export function dedupeWithinFile(records: readonly UsageRecord[]): UsageRecord[] {
  const kept: UsageRecord[] = [];
  const firstIndex = new Map<string, number>();
  for (const record of records) {
    if (record.dedupeKey !== null) {
      const index = firstIndex.get(record.dedupeKey);
      if (index !== undefined) {
        kept[index] = mergeUsageCopies(kept[index]!, record);
        continue;
      }
      firstIndex.set(record.dedupeKey, kept.length);
    }
    kept.push(record);
  }
  return kept;
}

/* ------------------------------------------------------------------ */
/* Per-file cache (memory + optional disk)                             */
/* ------------------------------------------------------------------ */

interface CachedFile {
  provider: UsageProvider;
  size: number;
  mtimeMs: number;
  records: UsageRecord[];
  tailRecords: UsageRecord[];
  malformedRecords: number[];
  position: ParsePosition;
}

const SPEEDS: UsageSpeed[] = ["standard", "fast", "ultrafast"];
// [ts, modelIdx, sessionIdx, uncached, cached, cacheWrite, output, reasoning, cache1h, reportedCost, speed, dedupeKey, modelCalls]
type PackedRecord = [number, number, number, number, number, number, number, number, number, number | null, number, string | null, number];
interface PackedFile {
  provider: UsageProvider;
  size: number;
  mtimeMs: number;
  position: ParsePosition;
  malformed: number[];
  strings: string[];
  records: PackedRecord[];
  tail: PackedRecord[];
}

function packFile(entry: CachedFile): PackedFile {
  const strings: string[] = [];
  const index = new Map<string, number>();
  const intern = (s: string) => {
    let i = index.get(s);
    if (i === undefined) {
      i = strings.length;
      strings.push(s);
      index.set(s, i);
    }
    return i;
  };
  const pack = (r: UsageRecord): PackedRecord => [
    r.timestampMs,
    intern(r.model),
    intern(r.sessionId),
    r.totals.uncachedInputTokens,
    r.totals.cachedInputTokens,
    r.totals.cacheCreationTokens,
    r.totals.outputTokens,
    r.totals.reasoningTokens,
    r.cacheCreation1hTokens ?? 0,
    r.reportedCostUsd,
    SPEEDS.indexOf(r.speed),
    r.dedupeKey,
    r.modelCalls ?? 0,
  ];
  return {
    provider: entry.provider,
    size: entry.size,
    mtimeMs: entry.mtimeMs,
    position: entry.position,
    malformed: entry.malformedRecords,
    strings,
    records: entry.records.map(pack),
    tail: entry.tailRecords.map(pack),
  };
}

function unpackFile(p: PackedFile): CachedFile | null {
  if (
    typeof p !== "object" ||
    p === null ||
    (p.provider !== "claude" && p.provider !== "codex") ||
    !Array.isArray(p.records) ||
    !Array.isArray(p.strings) ||
    typeof p.size !== "number" ||
    typeof p.mtimeMs !== "number" ||
    typeof p.position !== "object"
  ) {
    return null;
  }
  const unpack = (r: PackedRecord): UsageRecord => {
    const record: UsageRecord = {
      provider: p.provider,
      timestampMs: r[0],
      model: p.strings[r[1]] ?? "",
      sessionId: p.strings[r[2]] ?? "",
      totals: { uncachedInputTokens: r[3], cachedInputTokens: r[4], cacheCreationTokens: r[5], outputTokens: r[6], reasoningTokens: r[7] },
      reportedCostUsd: r[9],
      speed: SPEEDS[r[10]] ?? "standard",
      dedupeKey: r[11],
    };
    if (r[8] > 0) record.cacheCreation1hTokens = r[8];
    if (r[12] > 1) record.modelCalls = r[12];
    return record;
  };
  return {
    provider: p.provider,
    size: p.size,
    mtimeMs: p.mtimeMs,
    position: p.position,
    malformedRecords: Array.isArray(p.malformed) ? p.malformed : [],
    records: p.records.map(unpack),
    tailRecords: (p.tail ?? []).map(unpack),
  };
}

/* ------------------------------------------------------------------ */
/* Service                                                             */
/* ------------------------------------------------------------------ */

export interface UsageSourceDir {
  provider: UsageProvider;
  /** ~/.claude/projects or $CODEX_HOME/sessions */
  dir: string;
}

export interface UsageRatesSource {
  get(): Promise<RateTable>;
  pricing(): RatesPricingInfo;
  noteModels?(models: Iterable<string>): void;
}

export interface UsageSummaryServiceOptions {
  /** Evaluated per call, so settings changes (Codex home, enabled providers) apply immediately. */
  sources: () => UsageSourceDir[];
  rates: UsageRatesSource;
  /** userData/usage-cache.json; omit for memory only. */
  cacheFile?: string;
  /** Source fingerprint hostId; default os.hostname(). */
  hostId?: string;
  now?: () => number;
}

/** DevBench's UsageReadError, thrown (IPC rejects the promise with this message). */
export class UsageReadError extends Error {
  constructor(
    readonly reason: "scanFailed" | "invalidWindow",
    readonly detail: string,
  ) {
    super(`Usage read failed (${reason}): ${detail}`);
    this.name = "UsageReadError";
  }
}

const USAGE_DAY = /^\d{4}-\d{2}-\d{2}$/;

function validTimeZone(timeZone: unknown): timeZone is string {
  if (typeof timeZone !== "string" || timeZone.trim().length === 0) return false;
  try {
    new Intl.DateTimeFormat("en-CA", { timeZone });
    return true;
  } catch {
    return false;
  }
}

export class UsageSummaryService {
  private readonly files = new Map<string, CachedFile>();
  private diskLoaded: Promise<void> | null = null;
  private dirty = false;
  private queue: Promise<unknown> = Promise.resolve();
  private readonly inflight = new Map<string, Promise<UsageSummary>>();
  private readonly summaries = new Map<string, { summary: UsageSummary; scannedAtMs: number }>();
  private writing: Promise<void> = Promise.resolve();

  constructor(private readonly opts: UsageSummaryServiceOptions) {}

  /**
   * DevBench's usage.summary. Concurrent equal requests share one scan; scans run one at a time
   * (they share the file cache). `provisional`/`awaitRefresh` are accepted but every answer is a
   * complete scan, so sources are never marked `refreshing`.
   */
  summary(input: UsageSummaryInput): Promise<UsageSummary> {
    const key = this.inputKey(input);
    const running = this.inflight.get(key);
    if (running) return running;
    const next = this.queue.then(() => this.scanSummary(input, key));
    const tracked = next.finally(() => this.inflight.delete(key));
    this.inflight.set(key, tracked);
    this.queue = next.catch(() => undefined);
    return tracked;
  }

  /** Resolves once queued scans and the pending disk write finished. */
  flush(): Promise<void> {
    return this.queue.then(() => this.writing);
  }

  private inputKey(input: UsageSummaryInput): string {
    return JSON.stringify([
      input.sinceDay,
      input.untilDay,
      input.timeZone,
      input.resolution ?? "day",
      input.resolution === "hour" ? (input.sinceTime ?? null) : null,
      input.resolution === "hour" ? (input.untilTime ?? null) : null,
      canonicalModelFilter(input.modelFilter) ?? null,
      this.opts.sources(),
    ]);
  }

  private async loadDisk(): Promise<void> {
    if (!this.opts.cacheFile) return;
    try {
      const raw = JSON.parse(await readFile(this.opts.cacheFile, "utf8")) as { version?: number; files?: Record<string, PackedFile> };
      if (raw.version !== DISK_CACHE_VERSION || typeof raw.files !== "object" || raw.files === null) return;
      for (const [p, packed] of Object.entries(raw.files)) {
        const entry = unpackFile(packed);
        if (entry && !this.files.has(p)) this.files.set(p, entry);
      }
    } catch {
      /* missing or corrupt cache: rescan */
    }
  }

  private persist(nowMs: number): void {
    if (!this.opts.cacheFile || !this.dirty) return;
    this.dirty = false;
    const file = this.opts.cacheFile;
    const packed: Record<string, PackedFile> = {};
    for (const [p, entry] of this.files) {
      if (nowMs - entry.mtimeMs <= DISK_CACHE_MAX_AGE_MS) packed[p] = packFile(entry);
    }
    const body = JSON.stringify({ version: DISK_CACHE_VERSION, files: packed });
    this.writing = this.writing.then(async () => {
      const tmp = `${file}.tmp`;
      try {
        await writeFile(tmp, body, "utf8");
        await rename(tmp, file);
      } catch {
        /* cache is optional */
      }
    });
  }

  private async parseFile(provider: UsageProvider, file: TranscriptFile): Promise<CachedFile | null> {
    const cached = this.files.get(file.path);
    const sameProvider = cached !== undefined && cached.provider === provider;
    if (sameProvider && cached.size === file.size && cached.mtimeMs === file.mtimeMs) return cached;
    // Appended file: resume after the last complete line if the bytes before it are unchanged.
    const resume = sameProvider && file.size >= cached.size ? cached.position : undefined;
    const parsed = await readTranscriptRecords(file.path, FORMATS[provider], resume);
    if (parsed === null) return sameProvider ? cached : null;
    const base = parsed.resumed && sameProvider ? cached.records : [];
    const entry: CachedFile = {
      provider,
      size: file.size,
      mtimeMs: file.mtimeMs,
      records: dedupeWithinFile(base.length === 0 ? parsed.records : [...base, ...parsed.records]),
      tailRecords: parsed.tailRecords,
      malformedRecords: parsed.malformedRecords,
      position: parsed.position,
    };
    this.files.set(file.path, entry);
    this.dirty = true;
    return entry;
  }

  private async scanSummary(input: UsageSummaryInput, key: string): Promise<UsageSummary> {
    if (!USAGE_DAY.test(input.sinceDay ?? "") || Number.isNaN(Date.parse(`${input.sinceDay}T00:00:00Z`))) {
      throw new UsageReadError("invalidWindow", `sinceDay '${input.sinceDay}' is not a valid date`);
    }
    if (!USAGE_DAY.test(input.untilDay ?? "") || Number.isNaN(Date.parse(`${input.untilDay}T00:00:00Z`))) {
      throw new UsageReadError("invalidWindow", `untilDay '${input.untilDay}' is not a valid date`);
    }
    if (input.sinceDay > input.untilDay) {
      throw new UsageReadError("invalidWindow", `sinceDay '${input.sinceDay}' is after untilDay '${input.untilDay}'`);
    }
    let hourlyWindow: { sinceTimeMs: number; untilTimeMs: number } | null = null;
    if (input.resolution === "hour") {
      const sinceTimeMs = input.sinceTime === undefined ? NaN : Date.parse(input.sinceTime);
      const untilTimeMs = input.untilTime === undefined ? NaN : Date.parse(input.untilTime);
      if (Number.isNaN(sinceTimeMs) || Number.isNaN(untilTimeMs)) {
        throw new UsageReadError("invalidWindow", "Hourly usage requires valid sinceTime and untilTime instants");
      }
      const durationMs = untilTimeMs - sinceTimeMs;
      if (durationMs <= 0 || durationMs > MAX_HOURLY_WINDOW_MS) {
        throw new UsageReadError("invalidWindow", "Hourly usage window must be greater than zero and at most 24 hours");
      }
      hourlyWindow = { sinceTimeMs, untilTimeMs };
    }
    // DevBench's day formatter falls back to UTC for an unknown zone; the summary echoes the zone used.
    const timeZone = validTimeZone(input.timeZone) ? input.timeZone : "UTC";
    const modelFilter = canonicalModelFilter(input.modelFilter);

    const startedAtMs = this.opts.now?.() ?? Date.now();
    const maxStaleMs = input.provisional ? undefined : input.maxStaleMs;
    if (maxStaleMs !== undefined && maxStaleMs > 0) {
      const cached = this.summaries.get(key);
      if (cached && startedAtMs - cached.scannedAtMs <= maxStaleMs) return { ...cached.summary, scanDurationMs: 0 };
    }

    this.diskLoaded ??= this.loadDisk();
    await this.diskLoaded;
    const rates = await this.opts.rates.get();
    const pricing = this.opts.rates.pricing();
    const sources = this.opts.sources();
    const hostId = this.opts.hostId ?? os.hostname();

    const windowStartMs = (hourlyWindow?.sinceTimeMs ?? Date.parse(`${input.sinceDay}T00:00:00Z`)) - MTIME_SLACK_MS;
    const inWindow = usageTimestampFilter({ timeZone, sinceDay: input.sinceDay, untilDay: input.untilDay, ...hourlyWindow });

    const listed = await Promise.all(sources.map((source) => listTranscriptFiles(source.dir, windowStartMs)));
    const volumeIds = await Promise.all(sources.map((source) => readDirectoryVolumeId(source.dir)));
    // Forget files that disappeared from a walked directory.
    const walked = new Set(listed.flatMap((l) => l.walked));
    for (const [p, entry] of this.files) {
      if (sources.some((s) => s.provider === entry.provider && isInside(p, s.dir)) && !walked.has(p)) {
        this.files.delete(p);
        this.dirty = true;
      }
    }

    const jobs = listed.flatMap((l, sourceIndex) => l.files.map((file) => ({ sourceIndex, file })));
    const parsed: Array<CachedFile | null> = new Array(jobs.length).fill(null);
    let next = 0;
    const worker = async () => {
      while (next < jobs.length) {
        const index = next++;
        const job = jobs[index]!;
        parsed[index] = await this.parseFile(sources[job.sourceIndex]!.provider, job.file);
      }
    };
    await Promise.all(Array.from({ length: Math.min(READ_CONCURRENCY, jobs.length) }, worker));

    const filesBySource: Array<Array<{ records: readonly UsageRecord[]; malformedRecords: readonly number[] }>> = sources.map(() => []);
    jobs.forEach((job, index) => {
      const entry = parsed[index];
      if (!entry) return;
      const records = entry.tailRecords.length === 0 ? entry.records : dedupeWithinFile([...entry.records, ...entry.tailRecords]);
      filesBySource[job.sourceIndex]!.push({ records, malformedRecords: entry.malformedRecords });
    });

    // Sessions whose records appear in more than one file (moved Codex rollouts) are deduped by content.
    const firstFile = new Map<string, number>();
    const crossFileSessions = new Set<string>();
    let fileIndex = 0;
    for (const files of filesBySource) {
      for (const file of files) {
        let previous = "";
        for (const { provider, sessionId } of file.records) {
          if (!SHARED_SESSION_PROVIDERS.has(provider) || sessionId === previous || sessionId.length === 0) continue;
          previous = sessionId;
          const first = firstFile.get(sessionId);
          if (first === undefined) firstFile.set(sessionId, fileIndex);
          else if (first !== fileIndex) crossFileSessions.add(sessionId);
        }
        fileIndex += 1;
      }
    }

    const modelsInWindow = new Set<string>();
    for (const files of filesBySource) for (const file of files) for (const r of file.records) if (inWindow(r.timestampMs)) modelsInWindow.add(r.model);
    this.opts.rates.noteModels?.(modelsInWindow);

    const aggregator = new UsageAggregator({
      timeZone,
      sinceDay: input.sinceDay,
      untilDay: input.untilDay,
      resolution: input.resolution ?? "day",
      ...hourlyWindow,
      rates,
      ...(modelFilter === undefined ? {} : { modelFilter }),
    });

    const usageSources: UsageSource[] = [];
    sources.forEach((source, index) => {
      let scannedFiles = 0;
      let skippedFiles = 0;
      let malformedRecords = 0;
      const sessionIds = new Set<string>();
      for (const file of filesBySource[index]!) {
        const records = file.records.filter((record) => record.dedupeKey !== null || inWindow(record.timestampMs));
        const fileMalformed = file.malformedRecords.length === 0 ? 0 : file.malformedRecords.filter(inWindow).length;
        if (records.length === 0 && fileMalformed === 0) continue;
        malformedRecords += fileMalformed;
        if (records.length === 0) {
          skippedFiles += 1;
          continue;
        }
        scannedFiles += 1;
        const eventOccurrences = new Map<string, number>();
        for (const record of records) {
          let usageRecord = record;
          if (SHARED_SESSION_PROVIDERS.has(record.provider) && crossFileSessions.has(record.sessionId)) {
            // Dedupe moved copies but retain repeated equal events within a file.
            const k = JSON.stringify([record.provider, record.sessionId, record.timestampMs, record.model, record.totals]);
            const occurrence = (eventOccurrences.get(k) ?? 0) + 1;
            eventOccurrences.set(k, occurrence);
            usageRecord = { ...record, dedupeKey: `${k}:${occurrence}` };
          }
          if (aggregator.add(usageRecord, source.dir) && record.sessionId.length > 0) sessionIds.add(record.sessionId);
        }
      }
      const missing = listed[index]!.missing;
      const sourceMessage = missing ? "No transcript directory on this environment." : null;
      usageSources.push({
        fingerprint: {
          hostId,
          provider: source.provider as UsageProviderKind,
          resolvedHomePath: source.dir,
          volumeId: volumeIds[index]!,
        },
        status: missing && scannedFiles === 0 ? "missing" : malformedRecords > 0 ? "partial" : "ok",
        scannedFiles,
        skippedFiles,
        malformedRecords,
        distinctSessions: sessionIds.size,
        message:
          malformedRecords > 0 ? [sourceMessage, formatMalformedUsageWarning(malformedRecords)].filter(Boolean).join(" ") : sourceMessage,
      });
    });

    const aggregated = aggregator.finish();
    const finishedAtMs = this.opts.now?.() ?? Date.now();
    const summary: UsageSummary = {
      contractVersion: USAGE_CONTRACT_VERSION,
      readAt: new Date(finishedAtMs).toISOString(),
      timeZone,
      sinceDay: input.sinceDay,
      untilDay: input.untilDay,
      buckets: aggregated.buckets,
      sources: usageSources,
      pricing,
      scanDurationMs: Math.max(0, finishedAtMs - startedAtMs),
      ...(modelFilter === undefined ? {} : { modelFilter }),
      accessRequests: [],
    };
    if (!usageSources.some((s) => s.status === "partial" || s.status === "failed")) {
      this.summaries.delete(key);
      this.summaries.set(key, { summary, scannedAtMs: finishedAtMs });
      if (this.summaries.size > SUMMARY_CACHE_CAPACITY) this.summaries.delete(this.summaries.keys().next().value!);
    }
    this.persist(finishedAtMs);
    return summary;
  }
}

function isInside(p: string, dir: string): boolean {
  const rel = path.relative(dir, p);
  return rel.length > 0 && !rel.startsWith("..") && !path.isAbsolute(rel);
}
