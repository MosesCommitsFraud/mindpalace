import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const icons = await loadModule("src/shared/modelIcons.ts");
// Each loadModule bundle has its own copy of localCaps: runLocal (lm) keeps its own effort cache.
const lm = await loadModule("electron/localModel.ts");
const caps = await loadModule("electron/localCaps.ts");

const KEYS = new Set(["qwen", "deepseek", "meta", "mistral", "anthropic", "claude"]);

test("nameKeys / orgKeys / hostKeys follow Talos", () => {
  assert.deepEqual(icons.nameKeys("/models/Qwen4-35B-A3B-NVFP4"), ["qwen", "nvfp"]);
  assert.deepEqual(icons.orgKeys("deepseek-ai"), ["deepseek-ai", "deepseekai", "deepseek"]);
  assert.ok(icons.orgKeys("meta-llama").includes("meta"));
  assert.deepEqual(icons.hostKeys("https://api.anthropic.com/v1"), ["anthropic"]);
  assert.deepEqual(icons.hostKeys("http://192.168.10.91:8000/v1"), []);
  assert.deepEqual(icons.hostKeys("http://talos:8000/v1"), []);
});

test("pickIconKey: name, org prefix, vLLM root, HF org, host", () => {
  assert.equal(icons.pickIconKey(KEYS, { model: "qwen4-35b-a3b" }), "qwen");
  assert.equal(icons.pickIconKey(KEYS, { model: "mistralai/some-model" }), "mistral");
  assert.equal(icons.pickIconKey(KEYS, { model: "team-model", root: "/models/DeepSeek-V4" }), "deepseek");
  assert.equal(icons.pickIconKey(KEYS, { model: "team-model", org: "meta-llama" }), "meta");
  assert.equal(icons.pickIconKey(KEYS, { model: "team-model", baseUrl: "https://api.anthropic.com/v1" }), "anthropic");
  assert.equal(icons.pickIconKey(KEYS, { model: "team-model", baseUrl: "http://10.0.0.5:8000/v1" }), null);
});

/** A fake vLLM: tokenize renders per reasoning_effort like the Talos server (xhigh/high/low/off, default high). */
function fakeServer({ tokenize = true, levels = { low: [1, 2], high: [1, 3], xhigh: [1, 4, 5] }, defaultLevel = "high" } = {}) {
  const calls = [];
  const fetch = async (url, init = {}) => {
    const body = init.body ? JSON.parse(init.body) : null;
    calls.push({ url: String(url), body });
    const json = (status, payload) => new Response(JSON.stringify(payload), { status, headers: { "Content-Type": "application/json" } });
    if (String(url).endsWith("/v1/models")) {
      return json(200, { data: [{ id: "qwen4-35b-a3b", owned_by: "vllm", root: "/models/Qwen4-35B-A3B-NVFP4" }] });
    }
    const effort = body?.chat_template_kwargs?.reasoning_effort ?? defaultLevel;
    const rendered = levels[effort];
    if (String(url).endsWith("/tokenize")) {
      if (!tokenize) return json(404, { detail: "Not Found" });
      if (!rendered) return json(400, { error: { message: `unsupported reasoning_effort value: '${effort}'` } });
      return json(200, { count: rendered.length, tokens: rendered });
    }
    if (String(url).endsWith("/chat/completions")) {
      if (!rendered) return json(400, { error: { message: "bad effort" } });
      if (body.max_tokens === 1) return json(200, { usage: { prompt_tokens: rendered.length * 10 + rendered[rendered.length - 1] } });
      return json(200, { model: body.model, choices: [{ message: { content: '{"title":"ok"}' } }] });
    }
    return json(404, {});
  };
  return { fetch, calls };
}

const settingsFor = (local = {}) => ({
  providers: {
    local: { enabled: true, baseUrl: "http://192.168.10.91:8000/v1", model: "qwen4-35b-a3b", apiKey: "", displayName: "Talos", iconDataUrl: "", modelQuick: "", modelDefault: "", effortQuick: "", effortDefault: "", binaryPath: "", homePath: "", ...local },
  },
});

test("probeEfforts: rejecting template → accepted levels, default renders like no value", async () => {
  const s = fakeServer();
  const ctx = { toolsDir: "", getSettings: () => settingsFor(), fetch: s.fetch };
  const r = await caps.probeEfforts(ctx, ctx.getSettings().providers.local, "qwen4-35b-a3b");
  assert.deepEqual(r, { efforts: ["low", "high", "xhigh"], default: "high", conclusive: true });
  assert.ok(s.calls.some((c) => c.url === "http://192.168.10.91:8000/tokenize"));
});

test("probeEfforts: identical token ids are one level (later name kept)", async () => {
  const s = fakeServer({ levels: { low: [1, 2], high: [1, 4], xhigh: [1, 4] }, defaultLevel: "xhigh" });
  const ctx = { toolsDir: "", getSettings: () => settingsFor(), fetch: s.fetch };
  const r = await caps.probeEfforts(ctx, ctx.getSettings().providers.local, "m");
  assert.deepEqual(r.efforts, ["low", "xhigh"]);
  assert.equal(r.default, "xhigh");
});

test("probeEfforts: falls back to chat/completions without /tokenize; one level = none", async () => {
  const s = fakeServer({ tokenize: false });
  const ctx = { toolsDir: "", getSettings: () => settingsFor(), fetch: s.fetch };
  const r = await caps.probeEfforts(ctx, ctx.getSettings().providers.local, "m");
  assert.deepEqual(r.efforts, ["low", "high", "xhigh"]);
  const single = fakeServer({ levels: { high: [1] } });
  const r2 = await caps.probeEfforts({ ...ctx, fetch: single.fetch }, ctx.getSettings().providers.local, "m");
  assert.deepEqual(r2, { efforts: [], default: null, conclusive: true });
});

test("localModelCaps + runLocal: measured level goes out as chat_template_kwargs, unknown ones do not", async () => {
  caps.configureLocalCaps({ cacheDir: mkdtempSync(path.join(os.tmpdir(), "mp-caps-")), availableKeys: KEYS });
  const s = fakeServer();
  const ctx = { toolsDir: "", getSettings: () => settingsFor({ effortQuick: "xhigh" }), fetch: s.fetch };
  const list = await caps.localModelCaps(ctx);
  assert.deepEqual(list, [
    { id: "qwen4-35b-a3b", root: "/models/Qwen4-35B-A3B-NVFP4", org: null, iconKey: "qwen", avatarDataUrl: null, efforts: ["low", "high", "xhigh"], effortDefault: "high" },
  ]);
  // The name gives the icon, so Hugging Face was never asked.
  assert.ok(!s.calls.some((c) => c.url.includes("huggingface.co")));

  // runLocal never waits for a probe: the first request goes out plain and measures in the background.
  const first = await lm.runLocal(ctx, { task: "formulate", prompt: "x", schema: { type: "object" } });
  assert.equal(first.ok, true);
  await new Promise((r) => setTimeout(r, 100));
  s.calls.length = 0;
  const res = await lm.runLocal(ctx, { task: "formulate", prompt: "x", schema: { type: "object" } });
  assert.equal(res.ok, true);
  const sent = s.calls.find((c) => c.url.endsWith("/chat/completions") && c.body.max_tokens !== 1);
  assert.deepEqual(sent.body.chat_template_kwargs, { reasoning_effort: "xhigh" });

  s.calls.length = 0;
  await lm.runLocal(ctx, { task: "chat", effort: "medium", prompt: "x", schema: { type: "object" } });
  assert.equal(s.calls.find((c) => c.url.endsWith("/chat/completions") && c.body.max_tokens !== 1).body.chat_template_kwargs, undefined);
});
