import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const h = await loadModule("electron/helpers.ts");

test("compareVersions orders semver incl. prereleases", () => {
  assert.equal(h.compareVersions("2.1.332", "2.1.331"), 1);
  assert.equal(h.compareVersions("0.173.0", "0.174.0"), -1);
  assert.equal(h.compareVersions("1.0.0", "1.0.0"), 0);
  assert.equal(h.compareVersions("1.10.0", "1.9.9"), 1);
  assert.equal(h.compareVersions("1.0.0-beta.1", "1.0.0"), -1);
  assert.equal(h.compareVersions("1.0.0-beta.2", "1.0.0-beta.10"), -1);
  assert.equal(h.compareVersions("rust-v0.174.0", "0.173.0"), 1);
});

test("parseVersion finds x.y.z in CLI output", () => {
  assert.equal(h.parseVersion("2.1.334 (Claude Code)"), "2.1.334");
  assert.equal(h.parseVersion("codex-cli 0.173.0"), "0.173.0");
  assert.equal(h.parseVersion("rust-v0.174.0"), "0.174.0");
  assert.equal(h.parseVersion("nope"), null);
});

test("extractJson handles plain, fenced and embedded JSON", () => {
  assert.deepEqual(h.extractJson('{"a":1}'), { a: 1 });
  assert.deepEqual(h.extractJson('Hier:\n```json\n{"title":"x"}\n```\nfertig'), { title: "x" });
  assert.deepEqual(h.extractJson('Antwort: {"t":"a } b","n":[1,{"x":2}]} danke'), { t: "a } b", n: [1, { x: 2 }] });
  assert.deepEqual(h.extractJson('erst {kaputt} dann {"ok":true}'), { ok: true });
  assert.throws(() => h.extractJson("kein json"));
  assert.throws(() => h.extractJson("   "));
});

test("parseClaudeOutput prefers structured_output and reports model + cost", () => {
  const stdout = JSON.stringify({
    type: "result",
    is_error: false,
    result: '{"greeting":"text"}',
    structured_output: { greeting: "Hallo!" },
    total_cost_usd: 0.0009,
    modelUsage: { "claude-haiku-5-5": { outputTokens: 76 }, "claude-x": { outputTokens: 2 } },
  });
  assert.deepEqual(h.parseClaudeOutput(stdout), { ok: true, data: { greeting: "Hallo!" }, model: "claude-haiku-5-5", costUsd: 0.0009 });
});

test("parseClaudeOutput falls back to result text and surfaces errors", () => {
  const r = h.parseClaudeOutput(JSON.stringify({ type: "result", result: 'Klar:\n```json\n{"a":2}\n```' }));
  assert.equal(r.ok, true);
  assert.deepEqual(r.data, { a: 2 });
  const e = h.parseClaudeOutput(JSON.stringify({ type: "result", is_error: true, result: "Not logged in" }));
  assert.equal(e.ok, false);
  assert.match(e.error, /Not logged in/);
  assert.equal(h.parseClaudeOutput("garbage").ok, false);
});

test("codexModelFromOutput reads the exec header", () => {
  assert.equal(h.codexModelFromOutput("workdir: C:\\x\nmodel: gpt-5.5-codex\nprovider: openai"), "gpt-5.5-codex");
  assert.equal(h.codexModelFromOutput("nothing"), null);
});

test("pickModel: formulate/steps quick, summarize/structure default", () => {
  const p = h.DEFAULT_SETTINGS.providers.claude;
  assert.deepEqual(h.pickModel("formulate", p), { model: "haiku", effort: "" });
  assert.deepEqual(h.pickModel("steps", p), { model: "haiku", effort: "" });
  assert.deepEqual(h.pickModel("chat", p), { model: "haiku", effort: "" });
  assert.deepEqual(h.pickModel("merge", p), { model: "haiku", effort: "" });
  assert.deepEqual(h.pickModel("summarize", p), { model: "sonnet", effort: "" });
  assert.deepEqual(h.pickModel("structure", h.DEFAULT_SETTINGS.providers.codex), { model: "", effort: "medium" });
});

test("mergeSettings deep-merges providers and ignores junk", () => {
  const s = h.mergeSettings(h.DEFAULT_SETTINGS, {
    theme: "dark",
    providers: { codex: { modelDefault: " gpt-5.5 ", enabled: false } },
    bogus: 1,
    globalHotkey: 5,
    updateChannel: "nightly",
  });
  assert.equal(s.theme, "dark");
  assert.equal(s.providers.codex.modelDefault, "gpt-5.5");
  assert.equal(s.providers.codex.enabled, false);
  assert.equal(s.providers.codex.effortDefault, "medium");
  assert.deepEqual(s.providers.claude, h.DEFAULT_SETTINGS.providers.claude);
  assert.equal(s.globalHotkey, "Alt+Shift+N");
  assert.equal(s.updateChannel, "latest");
  assert.equal("bogus" in s, false);
  assert.equal(h.DEFAULT_SETTINGS.theme, "light", "defaults are not mutated");
  assert.equal(h.mergeSettings(h.DEFAULT_SETTINGS, { dataDir: "" }).dataDir, null);
});

test("isSafeRelativePath rejects escapes and absolute paths", () => {
  for (const ok of ["Archiv.md", "Themen/Vertrieb.md", "Themen\\Kunden\\A & B.md", "Themen/Ä Ö Ü ß.md"]) assert.equal(h.isSafeRelativePath(ok), true, ok);
  for (const bad of ["", "../x.md", "Themen/../../x.md", "/etc/x", "\\\\server\\x", "C:\\x.md", "C:x.md", "a/./b.md", "Themen/x?.md", "Themen/CON.md", "Themen/ende. /x.md", "a//b.md"])
    assert.equal(h.isSafeRelativePath(bad), false, bad);
});

test("backupsToDelete keeps the newest 14 daily backups", () => {
  const names = Array.from({ length: 20 }, (_, i) => `mindpalace-2026-01-${String(i + 1).padStart(2, "0")}.json`);
  names.push("other.txt");
  const del = h.backupsToDelete(names, 14);
  assert.equal(del.length, 6);
  assert.equal(del[0], "mindpalace-2026-01-01.json");
  assert.equal(del.at(-1), "mindpalace-2026-01-06.json");
  assert.deepEqual(h.backupsToDelete(names.slice(0, 3), 14), []);
});

test("localDateStamp formats local dates", () => {
  assert.equal(h.localDateStamp(new Date(2026, 0, 5, 23, 59)), "2026-01-05");
});

test("mapClaudeUsage maps session, week and model-scoped windows", () => {
  const w = h.mapClaudeUsage({
    five_hour: { utilization: 37.5, resets_at: "2026-12-07T15:00:00+00:00" },
    seven_day: { utilization: 12, resets_at: "2026-12-10T00:00:00Z" },
    seven_day_opus: null,
    limits: [
      { kind: "weekly_scoped", percent: 140, resets_at: "2026-12-10T00:00:00Z", scope: { model: { display_name: "Opus" } } },
      { kind: "other", percent: 5 },
    ],
  });
  assert.deepEqual(
    w.map((x) => [x.label, x.usedPercent, x.resetsAt]),
    [
      ["Session (5 Std.)", 37.5, "2026-12-07T15:00:00.000Z"],
      ["Woche", 12, "2026-12-10T00:00:00.000Z"],
      ["Woche · Opus", 100, "2026-12-10T00:00:00.000Z"],
    ],
  );
  assert.deepEqual(h.mapClaudeUsage({ five_hour: { utilization: null, resets_at: null } }), []);
});

test("mapCodexUsage maps windows by length and reads plan", () => {
  const r = h.mapCodexUsage({
    plan_type: "plus",
    rate_limit: {
      primary_window: { used_percent: 4, reset_at: 1765123200, limit_window_seconds: 18000 },
      secondary_window: { used_percent: 51.25, reset_at: 1765555200, limit_window_seconds: 604800 },
    },
  });
  assert.equal(r.planType, "plus");
  assert.deepEqual(r.windows[0], { label: "Session (5 Std.)", usedPercent: 4, resetsAt: new Date(1765123200 * 1000).toISOString(), windowMinutes: 300 });
  assert.equal(r.windows[1].label, "Woche");
  assert.equal(r.windows[1].usedPercent, 51.3);
  assert.equal(h.codexWindowLabel(36000), "10 Std.");
  assert.deepEqual(h.mapCodexUsage({ rate_limit: null }).windows, []);
});

test("plan labels", () => {
  assert.equal(h.claudePlanLabel("max"), "Claude Max");
  assert.equal(h.codexPlanLabel("pro"), "ChatGPT Pro");
  assert.equal(h.codexPlanLabel(undefined), undefined);
});

test("decodeJwtPayload reads claims without verifying", () => {
  const payload = { email: "a@b.de", "https://api.openai.com/auth": { chatgpt_plan_type: "pro" } };
  const tok = `x.${Buffer.from(JSON.stringify(payload)).toString("base64url")}.sig`;
  assert.deepEqual(h.decodeJwtPayload(tok), payload);
  assert.equal(h.decodeJwtPayload("bad"), null);
  assert.equal(h.decodeJwtPayload(null), null);
});

test("cmdEscapeArg escapes cmd metacharacters", () => {
  assert.equal(h.cmdEscapeArg("a b", false), '^"a^ b^"');
  assert.equal(h.cmdEscapeArg('{"x":1}', false), '^"{\\^"x\\^":1}^"');
  assert.equal(h.cmdEscapeArg("", false), '^"^"');
  assert.match(h.cmdEscapeArg("a&b", true), /\^\^\^&/);
});

test("parseCmdShimTarget finds npm shim targets", () => {
  const shim = '@ECHO off\r\nGOTO start\r\n:find_dp0\r\nSET dp0=%~dp0\r\nEXIT /b\r\n:start\r\nSETLOCAL\r\nCALL :find_dp0\r\n"%_prog%"  "%dp0%\\node_modules\\@anthropic-ai\\claude-code\\cli.js" %*\r\n';
  assert.equal(h.parseCmdShimTarget(shim), "node_modules\\@anthropic-ai\\claude-code\\cli.js");
  assert.equal(h.parseCmdShimTarget('"%dp0%\\node_modules\\x\\bin\\x.exe"   %*'), "node_modules\\x\\bin\\x.exe");
  assert.equal(h.parseCmdShimTarget("echo hi"), null);
});

test("releaseNotesToText flattens HTML and note arrays", () => {
  assert.equal(h.releaseNotesToText("<h2>Neu</h2><ul><li>A &amp; B</li><li>C</li></ul>"), "Neu\n• A & B\n• C");
  assert.equal(h.releaseNotesToText([{ version: "0.2.0", note: "<p>Fix</p>" }, { version: "0.1.9", note: null }]), "0.2.0\nFix");
  assert.equal(h.releaseNotesToText(null), null);
});

test("effortFor maps the composer thinking level per CLI", () => {
  assert.equal(h.effortFor("claude", "max"), "max");
  assert.equal(h.effortFor("codex", "max"), "xhigh");
  assert.equal(h.effortFor("codex", "low"), "low");
  assert.equal(h.effortFor("claude", ""), "");
  assert.equal(h.effortFor("claude", "rm -rf"), "");
});

test("claudeInvocation follows DevBench's model selection compile", () => {
  const ultra = h.claudeInvocation({ effort: "ultracode", fastMode: true }, "claude-opus-5-5", "");
  assert.equal(ultra.model, "claude-opus-5-5");
  assert.equal(ultra.effort, "xhigh");
  assert.deepEqual(JSON.parse(ultra.settings), { ultracode: true, fastMode: true });
  const think = h.claudeInvocation({ effort: "ultrathink" }, "claude-sonnet-5-5", "medium");
  assert.equal(think.effort, "");
  assert.equal(think.promptPrefix, "ultrathink\n\n");
  const ctx = h.claudeInvocation({ contextWindow: "1m" }, "claude-opus-4-6", "high");
  assert.equal(ctx.model, "claude-opus-4-6[1m]");
  assert.equal(ctx.effort, "high");
  const fallback = h.claudeInvocation({}, "haiku", "low");
  assert.equal(fallback.effort, "low");
  assert.equal(fallback.settings, "");
});

test("fallbackProvider: merge, selection and request cleanup", () => {
  assert.equal(h.DEFAULT_SETTINGS.fallbackProvider, null);
  const s = h.mergeSettings(h.DEFAULT_SETTINGS, { activeProvider: "local", fallbackProvider: "claude" });
  assert.equal(s.fallbackProvider, "claude");
  assert.equal(h.mergeSettings(s, { fallbackProvider: "bogus" }).fallbackProvider, "claude");
  assert.equal(h.mergeSettings(s, { fallbackProvider: null }).fallbackProvider, null);
  // Only the standard provider falls back, never onto itself, never onto a disabled one.
  assert.equal(h.fallbackFor(s, "local"), "claude");
  assert.equal(h.fallbackFor(s, "codex"), null);
  assert.equal(h.fallbackFor({ ...s, fallbackProvider: "local" }, "local"), null);
  assert.equal(h.fallbackFor(h.mergeSettings(s, { providers: { claude: { enabled: false } } }), "local"), null);
  const req = h.fallbackRequest({ task: "chat", prompt: "p", schema: {}, provider: "local", model: "x", effort: "high", fastMode: true, thinking: true }, "claude");
  assert.deepEqual(req, { task: "chat", prompt: "p", schema: {}, provider: "claude" });
  assert.equal(h.fallbackRequest({ task: "chat", prompt: "p", schema: {}, model: "x" }, "claude", "claude-opus-5-5").model, "claude-opus-5-5");
  assert.equal(h.DEFAULT_SETTINGS.fallbackModel, "");
  const withModel = h.mergeSettings(s, { fallbackModel: " haiku " });
  assert.equal(withModel.fallbackModel, "haiku");
  assert.equal(h.mergeSettings(withModel, { fallbackProvider: "claude" }).fallbackModel, "haiku");
  assert.equal(h.mergeSettings(withModel, { fallbackProvider: "codex" }).fallbackModel, "");
  assert.equal(h.mergeSettings(withModel, { fallbackProvider: "codex", fallbackModel: "gpt-5.5" }).fallbackModel, "gpt-5.5");
});
