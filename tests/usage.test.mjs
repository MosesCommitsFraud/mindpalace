// Usage history backend: transcript parsing (Claude + Codex), resume, dedupe, pricing, summary + merge.
// Fixtures modeled on DevBench's usageTranscriptReader.test.ts / claudeUsage.test.ts / codexUsage.test.ts.
import assert from "node:assert/strict";
import { appendFile, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { loadModule } from "./_load.mjs";

const u = await loadModule("electron/usageHistory.ts");
const f = await loadModule("electron/usageFormats.ts");
const p = await loadModule("electron/usagePricing.ts");
const merge = await loadModule("src/shared/usage/usageMerge.ts");
const fmt = await loadModule("src/shared/usage/usageFormat.ts");
const copy = await loadModule("src/shared/usage/usageFormatCopy.ts");

let dir;
before(async () => {
  dir = await mkdtemp(path.join(os.tmpdir(), "mindpalace-usage-"));
});
after(async () => {
  await rm(dir, { recursive: true, force: true });
});

const near = (actual, expected, msg) => assert.ok(Math.abs(actual - expected) < 1e-9, `${msg ?? ""} ${actual} != ${expected}`);

function claudeLine(id, outputTokens, extra = {}) {
  return `${JSON.stringify({
    type: "assistant",
    timestamp: "2026-08-01T10:00:00Z",
    requestId: `req_${id}`,
    sessionId: "session-1",
    message: { id: `msg_${id}`, model: "claude-fable-5", usage: { input_tokens: 10, output_tokens: outputTokens } },
    ...extra,
  })}\n`;
}
const codexMetaLine = (id = "codex-session-1", extra = {}) =>
  `${JSON.stringify({ type: "session_meta", timestamp: "2026-08-01T10:00:00Z", payload: { type: "session_meta", id, ...extra } })}\n`;
const codexModelLine = (model) => `${JSON.stringify({ type: "turn_context", timestamp: "2026-08-01T10:00:01Z", payload: { type: "turn_context", model } })}\n`;
const codexTierLine = (tier) =>
  `${JSON.stringify({ type: "event_msg", timestamp: "2026-08-01T10:00:01Z", payload: { type: "thread_settings_applied", thread_settings: { service_tier: tier } } })}\n`;
const codexUsageLine = (outputTokens, secondsOffset, extraUsage = {}) =>
  `${JSON.stringify({
    type: "event_msg",
    timestamp: `2026-08-01T10:00:${String(secondsOffset).padStart(2, "0")}Z`,
    payload: { type: "token_count", info: { last_token_usage: { input_tokens: 100, output_tokens: outputTokens, ...extraUsage } } },
  })}\n`;

/* ------------------------------ parsers ------------------------------ */

test("claude: totals, dedupe key, 1h cache split, cost and speed", () => {
  const [r] = f.parseClaudeLine(
    JSON.stringify({
      type: "assistant",
      timestamp: "2026-08-01T10:00:00Z",
      requestId: "req_1",
      sessionId: "s",
      costUSD: 0.5,
      message: {
        id: "msg_1",
        model: "claude-opus-4-6",
        usage: { input_tokens: 3, cache_read_input_tokens: 100, cache_creation_input_tokens: 50, output_tokens: 7, speed: "fast", cache_creation: { ephemeral_1h_input_tokens: 20 } },
      },
    }),
  );
  assert.deepEqual(r.totals, { uncachedInputTokens: 3, cachedInputTokens: 100, cacheCreationTokens: 50, outputTokens: 7, reasoningTokens: 0 });
  assert.equal(r.dedupeKey, "msg_1:req_1");
  assert.equal(r.cacheCreation1hTokens, 20);
  assert.equal(r.reportedCostUsd, 0.5);
  assert.equal(r.speed, "fast");
});

test("claude: skips synthetic, non-assistant and malformed lines; advisor iterations become own records", () => {
  assert.deepEqual(f.parseClaudeLine('{"type":"assistant","timestamp":"2026-08-01T10:00:00Z","message":{"model":"<synthetic>","usage":{}}}'), []);
  assert.deepEqual(f.parseClaudeLine('{"type":"user","message":{"usage":{}}}'), []);
  assert.deepEqual(f.parseClaudeLine("{not json"), []);
  assert.deepEqual(f.parseClaudeLine('{"type":"assistant","timestamp":"bad","message":{"model":"m","usage":{}}}'), []);
  const records = f.parseClaudeLine(
    claudeLine(1, 5).replace(
      '"usage":{"input_tokens":10,"output_tokens":5}',
      '"usage":{"input_tokens":10,"output_tokens":5,"iterations":[{"type":"advisor_message","model":"claude-opus-4-6","input_tokens":4,"output_tokens":2},{"type":"advisor_message"},null]}',
    ),
  );
  assert.equal(records.length, 2);
  assert.equal(records[1].model, "claude-opus-4-6");
  assert.equal(records[1].dedupeKey, "msg_1:req_1:advisor:0");
  assert.equal(records[1].totals.outputTokens, 2);
});

test("codex: model from turn_context, cached input split out, repeated token_count skipped", () => {
  const state = f.initialCodexScanState();
  f.parseCodexLine(codexMetaLine("sess"), state);
  f.parseCodexLine(codexModelLine("gpt-5.5"), state);
  const line = JSON.stringify({
    type: "event_msg",
    timestamp: "2026-08-01T05:17:49.919Z",
    payload: { type: "token_count", info: { last_token_usage: { input_tokens: 19239, cached_input_tokens: 11008, output_tokens: 299, reasoning_output_tokens: 116 } } },
  });
  const [r] = f.parseCodexLine(line, state);
  assert.equal(r.provider, "codex");
  assert.equal(r.model, "gpt-5.5");
  assert.equal(r.sessionId, "sess");
  assert.equal(r.totals.uncachedInputTokens, 19239 - 11008);
  assert.equal(r.totals.cachedInputTokens, 11008);
  assert.equal(r.totals.reasoningTokens, 116);
  assert.deepEqual(f.parseCodexLine(line, state), []);
});

test("codex: no usage before a model; inconsistent counters counted as malformed", () => {
  const state = f.initialCodexScanState();
  assert.deepEqual(f.parseCodexLine(codexUsageLine(5, 2), state), []);
  f.parseCodexLine(codexModelLine("gpt-5.5"), state);
  assert.deepEqual(f.parseCodexLine(codexUsageLine(5, 3, { total_tokens: 7 }), state), []);
  assert.equal(f.codexUsageFormat.readMalformedRecords(state).length, 1);
});

test("codex: forked rollouts drop the copied burst and keep the first real event", () => {
  const state = f.initialCodexScanState();
  f.parseCodexLine(codexMetaLine("child", { forked_from_id: "parent" }), state);
  f.parseCodexLine(codexModelLine("gpt-5.5"), state);
  const at = (ms, out) =>
    JSON.stringify({ type: "event_msg", timestamp: new Date(Date.parse("2026-08-01T10:00:00Z") + ms).toISOString(), payload: { type: "token_count", info: { last_token_usage: { input_tokens: 10, output_tokens: out } } } });
  assert.deepEqual(f.parseCodexLine(at(20, 1), state), []);
  assert.deepEqual(f.parseCodexLine(at(40, 2), state), []);
  assert.equal(f.parseCodexLine(at(8000, 3), state)[0].totals.outputTokens, 3);
});

test("codex: request ledger records carry a response-id dedupe key", () => {
  const state = f.initialCodexScanState();
  f.parseCodexLine(codexMetaLine("s1"), state);
  f.parseCodexLine(codexModelLine("gpt-5.5"), state);
  const [r] = f.parseCodexLine(
    JSON.stringify({ type: "token_usage_record", timestamp: "2026-08-01T10:00:05Z", payload: { response_id: "resp_1", usage: { input_tokens: 50, output_tokens: 5 } } }),
    state,
  );
  assert.equal(r.dedupeKey, JSON.stringify(["codex", "s1", "resp_1"]));
});

/* ------------------------------ reader ------------------------------ */

test("reader: resumes a grown file and parses only appended lines", async () => {
  const file = path.join(dir, "grow.jsonl");
  await writeFile(file, claudeLine(1, 5) + claudeLine(2, 7));
  const first = await u.readTranscriptRecords(file, f.claudeUsageFormat);
  assert.equal(first.records.length, 2);
  assert.equal(first.resumed, false);
  await appendFile(file, claudeLine(3, 11));
  const second = await u.readTranscriptRecords(file, f.claudeUsageFormat, JSON.parse(JSON.stringify(first.position)));
  assert.equal(second.resumed, true);
  assert.deepEqual(second.records.map((r) => r.totals.outputTokens), [11]);
  const full = await u.readTranscriptRecords(file, f.claudeUsageFormat);
  assert.deepEqual([...first.records, ...second.records], full.records);
});

test("reader: carries Codex state across the resume boundary and suppresses a straddling duplicate", async () => {
  const file = path.join(dir, "rollout.jsonl");
  await writeFile(file, codexMetaLine() + codexModelLine("gpt-5.2-codex") + codexTierLine("ultrafast") + codexUsageLine(9, 5));
  const first = await u.readTranscriptRecords(file, f.codexUsageFormat);
  assert.equal(first.records.length, 1);
  await appendFile(file, codexUsageLine(9, 5) + codexUsageLine(21, 8));
  const second = await u.readTranscriptRecords(file, f.codexUsageFormat, first.position);
  assert.equal(second.resumed, true);
  assert.deepEqual(second.records.map((r) => r.totals.outputTokens), [21]);
  assert.equal(second.records[0].model, "gpt-5.2-codex");
  assert.equal(second.records[0].speed, "ultrafast");
  assert.equal(second.records[0].sessionId, "codex-session-1");
});

test("reader: defers an unterminated tail, rereads rewritten files, survives junk and CRLF", async () => {
  const file = path.join(dir, "tail.jsonl");
  await writeFile(file, claudeLine(1, 5) + claudeLine(2, 7).trimEnd());
  const first = await u.readTranscriptRecords(file, f.claudeUsageFormat);
  assert.equal(first.records.length, 1);
  assert.equal(first.tailRecords[0].totals.outputTokens, 7);
  await appendFile(file, `\n${claudeLine(3, 11)}`);
  const second = await u.readTranscriptRecords(file, f.claudeUsageFormat, first.position);
  assert.deepEqual(second.records.map((r) => r.totals.outputTokens), [7, 11]);

  // Rewritten prefix: guard mismatch -> full reparse.
  await writeFile(file, claudeLine(9, 1) + claudeLine(8, 2) + claudeLine(7, 3) + claudeLine(6, 4));
  const third = await u.readTranscriptRecords(file, f.claudeUsageFormat, second.position);
  assert.equal(third.resumed, false);
  assert.equal(third.records.length, 4);

  const junk = path.join(dir, "junk.jsonl");
  const big = JSON.stringify({ type: "assistant", padding: "x".repeat(600 * 1024), usage: 1 });
  await writeFile(junk, `{"usage": broken\n\n${big}\n${claudeLine(1, 5).replace("\n", "\r\n")}\u0000ÿ"usage"\n`);
  const parsed = await u.readTranscriptRecords(junk, f.claudeUsageFormat);
  assert.deepEqual(parsed.records.map((r) => r.totals.outputTokens), [5]);

  assert.equal(await u.readTranscriptRecords(path.join(dir, "missing.jsonl"), f.claudeUsageFormat), null);
});

test("dedupeWithinFile keeps the first copy and each channel's maximum", () => {
  const recs = [...f.parseClaudeLine(claudeLine(1, 1)), ...f.parseClaudeLine(claudeLine(1, 40)), ...f.parseClaudeLine(claudeLine(2, 3))];
  const kept = u.dedupeWithinFile(recs);
  assert.deepEqual(kept.map((r) => r.totals.outputTokens), [40, 3]);
});

/* ------------------------------ pricing ------------------------------ */

const record = (model, totals, extra = {}) => ({
  model,
  totals: { uncachedInputTokens: 0, cachedInputTokens: 0, cacheCreationTokens: 0, outputTokens: 0, reasoningTokens: 0, ...totals },
  reportedCostUsd: null,
  speed: "standard",
  ...extra,
});

test("pricing: LiteLLM snapshot rates, 1h cache writes, cache savings, category split", () => {
  const rates = p.snapshotRates();
  // claude-opus-4-6: in 5e-6, out 25e-6, cache read 5e-7, write 6.25e-6, write 1h 1e-5
  const priced = p.priceUsageWithCacheSavings(
    rates,
    record("claude-opus-4-6", { uncachedInputTokens: 1000, cachedInputTokens: 10000, cacheCreationTokens: 2000, outputTokens: 500 }, { cacheCreation1hTokens: 500 }),
  );
  const expected = 1000 * 5e-6 + 10000 * 5e-7 + 1500 * 6.25e-6 + 500 * 1e-5 + 500 * 25e-6;
  near(priced.costUsd, expected, "cost");
  assert.equal(priced.costSource, "modelPriced");
  near(priced.cacheSavingsUsd, 10000 * (5e-6 - 5e-7), "savings");
  near(priced.categoryCostUsd.cacheWrite, 1500 * 6.25e-6 + 500 * 1e-5, "cacheWrite");
  // Bracketed context variant and dated id price like the base model; bare family names stay unpriced.
  near(p.priceUsageWithCacheSavings(rates, record("claude-opus-4-6[1m]", { outputTokens: 1000 })).costUsd, 1000 * 25e-6);
  assert.equal(p.priceUsageWithCacheSavings(rates, record("opus", { outputTokens: 1000 })).costSource, "unpriced");
  assert.equal(p.priceUsageWithCacheSavings(rates, record("totally-unknown", { outputTokens: 1000 })).costUsd, 0);
});

test("pricing: provider-reported cost wins and scales categories; fast and context tiers", () => {
  const rates = p.snapshotRates();
  const reported = p.priceUsageWithCacheSavings(rates, record("claude-opus-4-6", { outputTokens: 1000 }, { reportedCostUsd: 0.05 }));
  assert.equal(reported.costSource, "providerReported");
  near(reported.costUsd, 0.05);
  near(reported.categoryCostUsd.output, 0.05);
  // claude-opus-5-5 has provider_specific_entry.fast = 2.
  const std = p.priceUsageWithCacheSavings(rates, record("claude-opus-5-5", { outputTokens: 1000 }));
  const fast = p.priceUsageWithCacheSavings(rates, record("claude-opus-5-5", { outputTokens: 1000 }, { speed: "fast" }));
  near(fast.costUsd, std.costUsd * 2);
  near(fast.speedPremiumUsd, std.costUsd);
  // gpt-5.5: above 272k prompt tokens bills every token at the higher tier (input 1e-5 vs 5e-6).
  const small = p.priceUsageWithCacheSavings(rates, record("gpt-5.5", { uncachedInputTokens: 100_000 }));
  const large = p.priceUsageWithCacheSavings(rates, record("gpt-5.5", { uncachedInputTokens: 300_000 }));
  near(small.costUsd, 100_000 * 5e-6);
  near(large.costUsd, 300_000 * 1e-5);
});

test("pricing: parseRateTable aliases first-party prefixed names and drops incomplete entries", () => {
  const table = p.parseRateTable({
    "openai/new-model": { input_cost_per_token: 1e-6, output_cost_per_token: 2e-6 },
    "reseller/new-model": { input_cost_per_token: 9e-6, output_cost_per_token: 9e-6 },
    "no-output": { input_cost_per_token: 1e-6 },
  });
  assert.equal(p.lookupRate(table, "new-model").inputCostPerToken, 1e-6);
  assert.equal(p.lookupRate(table, "no-output"), null);
});

/* ------------------------------ summary ------------------------------ */

function claudeMsg({ id, ts, model = "claude-opus-4-6", session = "c-1", input = 100, cached = 1000, write = 0, output = 50 }) {
  return `${JSON.stringify({
    type: "assistant",
    timestamp: ts,
    requestId: `req_${id}`,
    sessionId: session,
    message: { id: `msg_${id}`, model, usage: { input_tokens: input, cache_read_input_tokens: cached, cache_creation_input_tokens: write, output_tokens: output } },
  })}\n`;
}

async function fixture(name) {
  const root = path.join(dir, name);
  const claude = path.join(root, "claude", "projects");
  const codex = path.join(root, "codex", "sessions");
  await mkdir(path.join(claude, "proj-a"), { recursive: true });
  await mkdir(path.join(claude, "proj-b", "sub", "subagents"), { recursive: true });
  await mkdir(path.join(codex, "2026", "08", "01"), { recursive: true });
  // Session c-1: message 1 streamed in two blocks (partial then final) + message 2 on Aug 2.
  await writeFile(
    path.join(claude, "proj-a", "c-1.jsonl"),
    claudeMsg({ id: 1, ts: "2026-08-01T10:00:00Z", output: 5 }) +
      claudeMsg({ id: 1, ts: "2026-08-01T10:00:01Z", output: 50 }) +
      "garbage line\n" +
      claudeMsg({ id: 2, ts: "2026-08-02T09:30:00Z", model: "claude-sonnet-4-5", output: 20, write: 400 }) +
      claudeMsg({ id: 9, ts: "2026-07-20T09:30:00Z", output: 999 }),
  );
  // Resumed transcript copies message 1 (same key) and adds message 3; subagent file in a nested dir.
  await writeFile(path.join(claude, "proj-b", "c-2.jsonl"), claudeMsg({ id: 1, ts: "2026-08-01T10:00:00Z", session: "c-2", output: 50 }) + claudeMsg({ id: 3, ts: "2026-08-01T11:15:00Z", session: "c-2", output: 10, cached: 0 }));
  await writeFile(path.join(claude, "proj-b", "sub", "subagents", "agent.jsonl"), claudeMsg({ id: 4, ts: "2026-08-01T11:20:00Z", session: "c-2", model: "<synthetic>" }) + claudeMsg({ id: 5, ts: "2026-08-01T11:25:00Z", session: "c-2", model: "claude-haiku-4-5", output: 7, cached: 0 }));
  // Codex rollout (gpt-5.5, cached input inside input_tokens) and the same rollout moved to a second file.
  const rollout = codexMetaLine("x-1") + codexModelLine("gpt-5.5") + codexUsageLine(9, 5, { cached_input_tokens: 40 }) + codexUsageLine(21, 8);
  await writeFile(path.join(codex, "2026", "08", "01", "rollout-a.jsonl"), rollout);
  await writeFile(path.join(codex, "rollout-a-moved.jsonl"), rollout);
  return { claude, codex };
}

const fakeRates = (table = p.snapshotRates()) => ({
  get: async () => table,
  pricing: () => ({ status: "cached", source: "test", fetchedAt: null, knownModels: table.size }),
  noteModels: () => {},
});

const dailyInput = { sinceDay: "2026-08-01", untilDay: "2026-08-02", timeZone: "UTC", resolution: "day" };

test("summary: DevBench UsageSummary shape, cross-file dedupe, sources and merge", async () => {
  const { claude, codex } = await fixture("e2e");
  const cacheFile = path.join(dir, "e2e-cache.json");
  const service = new u.UsageSummaryService({
    sources: () => [
      { provider: "claude", dir: claude },
      { provider: "codex", dir: codex },
    ],
    rates: fakeRates(),
    cacheFile,
    hostId: "host",
  });
  const summary = await service.summary(dailyInput);
  assert.equal(summary.contractVersion, 6);
  assert.equal(summary.timeZone, "UTC");
  assert.deepEqual(summary.accessRequests, []);

  const byKey = Object.fromEntries(summary.buckets.map((b) => [`${b.day}|${b.provider}|${b.model}`, b]));
  assert.deepEqual(Object.keys(byKey).sort(), [
    "2026-08-01|claude|claude-haiku-4-5",
    "2026-08-01|claude|claude-opus-4-6",
    "2026-08-01|codex|gpt-5.5",
    "2026-08-02|claude|claude-sonnet-4-5",
  ]);
  const opus = byKey["2026-08-01|claude|claude-opus-4-6"];
  // msg_1 once (max of 5 / 50, counted in the first file's session) + msg_3.
  assert.equal(opus.records, 2);
  assert.equal(opus.totals.outputTokens, 60);
  assert.equal(opus.totals.cachedInputTokens, 1000);
  assert.equal(opus.sourcePath, claude);
  assert.equal(opus.costSource, "modelPriced");
  near(opus.costUsd, 200 * 5e-6 + 1000 * 5e-7 + 60 * 25e-6, "opus cost");
  near(opus.cacheSavingsUsd, 1000 * (5e-6 - 5e-7));
  const codexBucket = byKey["2026-08-01|codex|gpt-5.5"];
  assert.equal(codexBucket.records, 2, "moved rollout copy deduped");
  assert.equal(codexBucket.totals.uncachedInputTokens, 160);
  assert.equal(codexBucket.totals.cachedInputTokens, 40);
  assert.equal(codexBucket.totals.outputTokens, 30);

  const claudeSource = summary.sources.find((s) => s.fingerprint.provider === "claude");
  assert.equal(claudeSource.fingerprint.hostId, "host");
  assert.equal(claudeSource.fingerprint.resolvedHomePath, claude);
  assert.equal(claudeSource.status, "ok");
  assert.equal(claudeSource.scannedFiles, 3);
  assert.equal(claudeSource.distinctSessions, 2);
  const codexSource = summary.sources.find((s) => s.fingerprint.provider === "codex");
  assert.equal(codexSource.distinctSessions, 1);

  const merged = merge.mergeUsage([{ environmentId: "local", label: "Local", summary }], 6);
  assert.equal(merged.sessions, 3);
  assert.equal(merged.records, 6);
  assert.equal(merged.totalTokens, merged.uncachedInputTokens + merged.cachedInputTokens + merged.cacheCreationTokens + merged.outputTokens);
  assert.deepEqual(merged.daily.map((d) => d.day), ["2026-08-01", "2026-08-02"]);
  assert.equal(merged.providers.length, 2);
  near(merged.providers.reduce((s, x) => s + x.tokenShare, 0), 1);
  assert.equal(merged.costQuality.unpricedShare, 0);
  near(merged.costUsd, summary.buckets.reduce((s, b) => s + b.costUsd, 0));

  // Warm call reuses the cache; a new service instance reads the disk cache and agrees.
  const again = await service.summary(dailyInput);
  assert.deepEqual(again.buckets, summary.buckets);
  await service.flush();
  const disk = JSON.parse(await readFile(cacheFile, "utf8"));
  assert.equal(disk.version, 1);
  const fresh = new u.UsageSummaryService({
    sources: () => [
      { provider: "claude", dir: claude },
      { provider: "codex", dir: codex },
    ],
    rates: fakeRates(),
    cacheFile,
    hostId: "host",
  });
  assert.deepEqual((await fresh.summary(dailyInput)).buckets, summary.buckets);
});

test("summary: hourly windows, model filter, missing source, invalid windows", async () => {
  const { claude } = await fixture("hourly");
  const service = new u.UsageSummaryService({
    sources: () => [
      { provider: "claude", dir: claude },
      { provider: "codex", dir: path.join(dir, "nope", "sessions") },
    ],
    rates: fakeRates(),
  });
  const hourly = await service.summary({
    sinceDay: "2026-08-01",
    untilDay: "2026-08-01",
    timeZone: "UTC",
    resolution: "hour",
    sinceTime: "2026-08-01T00:00:00.000Z",
    untilTime: "2026-08-02T00:00:00.000Z",
  });
  const hours = [...new Set(hourly.buckets.map((b) => b.hourStart))].sort();
  assert.deepEqual(hours, ["2026-08-01T10:00:00.000Z", "2026-08-01T11:00:00.000Z"]);
  assert.ok(hourly.buckets.every((b) => b.day === "2026-08-01"));
  const merged = merge.mergeUsage([{ environmentId: "local", label: "Local", summary: hourly }], 6);
  assert.equal(merged.hourly.length, 2);
  const missing = hourly.sources.find((s) => s.fingerprint.provider === "codex");
  assert.equal(missing.status, "missing");
  assert.equal(missing.message, "No transcript directory on this environment.");

  const filtered = await service.summary({ ...dailyInput, modelFilter: { include: [{ provider: "claude", model: "claude-haiku-4-5" }] } });
  assert.deepEqual([...new Set(filtered.buckets.map((b) => b.model))], ["claude-haiku-4-5"]);
  assert.deepEqual(filtered.modelFilter, { include: [{ provider: "claude", model: "claude-haiku-4-5" }] });

  // Europe/Berlin moves 2026-08-01T23:30Z onto Aug 2.
  await appendFile(path.join(claude, "proj-a", "c-1.jsonl"), claudeMsg({ id: 77, ts: "2026-08-01T23:30:00Z", output: 1 }));
  const berlin = await service.summary({ ...dailyInput, timeZone: "Europe/Berlin" });
  assert.ok(berlin.buckets.some((b) => b.day === "2026-08-02" && b.model === "claude-opus-4-6"));

  await assert.rejects(service.summary({ ...dailyInput, sinceDay: "2026-08-03" }), /invalidWindow/);
  await assert.rejects(service.summary({ ...dailyInput, resolution: "hour" }), /invalidWindow/);
  await assert.rejects(service.summary({ ...dailyInput, sinceDay: "yesterday" }), /invalidWindow/);
});

test("summary: unpriced models and malformed Codex records surface like DevBench", async () => {
  const root = path.join(dir, "quality");
  await mkdir(path.join(root, "claude"), { recursive: true });
  await mkdir(path.join(root, "codex"), { recursive: true });
  await writeFile(path.join(root, "claude", "a.jsonl"), claudeMsg({ id: 1, ts: "2026-08-01T10:00:00Z", model: "opus" }) + claudeMsg({ id: 2, ts: "2026-08-01T10:00:00Z" }));
  await writeFile(path.join(root, "codex", "r.jsonl"), codexMetaLine("q") + codexModelLine("gpt-5.5") + codexUsageLine(5, 3, { total_tokens: 7 }) + codexUsageLine(6, 4));
  const service = new u.UsageSummaryService({
    sources: () => [
      { provider: "claude", dir: path.join(root, "claude") },
      { provider: "codex", dir: path.join(root, "codex") },
    ],
    rates: fakeRates(),
  });
  const summary = await service.summary(dailyInput);
  const unpriced = summary.buckets.find((b) => b.model === "opus");
  assert.equal(unpriced.costSource, "unpriced");
  assert.equal(unpriced.unpricedRecords, 1);
  const codexSource = summary.sources.find((s) => s.fingerprint.provider === "codex");
  assert.equal(codexSource.status, "partial");
  assert.equal(codexSource.malformedRecords, 1);
  const merged = merge.mergeUsage([{ environmentId: "local", label: "Local", summary }], 6);
  near(merged.costQuality.unpricedShare, 1 / 3);
  assert.deepEqual(copy.usageSourceMessages(summary.sources), ["1 malformed or inconsistent usage record was skipped; usage may be incomplete."]);
});

test("shared usageFormat: makeWindow and formatters behave like DevBench", () => {
  const w = fmt.makeWindow(7, new Date("2026-08-10T12:00:00Z"));
  assert.equal(w.resolution, "day");
  assert.equal(fmt.enumerateDays(w.sinceDay, w.untilDay).length, 7);
  const h = fmt.makeWindow(1, new Date("2026-08-10T12:34:56Z"), "hour");
  assert.equal(Date.parse(h.untilTime) - Date.parse(h.sinceTime), 24 * 3600 * 1000);
  assert.equal(fmt.formatTokens(1_234_567), "1.23M");
  assert.equal(fmt.formatUsd(12.345), "$12.35");
  assert.equal(fmt.formatPercent(0.0001), "<0.1%");
});
