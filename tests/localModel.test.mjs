import assert from "node:assert/strict";
import http from "node:http";
import { after, before, test } from "node:test";
import { loadModule } from "./_load.mjs";

const lm = await loadModule("electron/localModel.ts");
const h = await loadModule("electron/helpers.ts");

/* A tiny OpenAI-compatible server whose behaviour each test sets via `mode`. */
let mode = "json_schema";
let requests = [];
const server = http.createServer((req, res) => {
  let raw = "";
  req.on("data", (c) => (raw += c));
  req.on("end", () => {
    const body = raw ? JSON.parse(raw) : null;
    requests.push({ method: req.method, url: req.url, auth: req.headers.authorization ?? null, body });
    const send = (status, payload) => {
      res.writeHead(status, { "Content-Type": "application/json" });
      res.end(typeof payload === "string" ? payload : JSON.stringify(payload));
    };
    if (req.url === "/v1/models") return send(200, { object: "list", data: [{ id: "talos-7b" }, { id: "talos-70b" }] });
    if (req.url !== "/v1/chat/completions") return send(404, { error: { message: "not found" } });
    const rf = body.response_format?.type ?? "none";
    const answer = (content) =>
      send(200, { model: body.model, choices: [{ message: { role: "assistant", content } }], usage: { prompt_tokens: 12, completion_tokens: 7 } });
    if (mode === "json_schema") return answer('{"title":"Hallo","body":"Welt"}');
    if (mode === "no_json_schema") {
      if (rf === "json_schema") return send(400, { error: { message: "json_schema not supported" } });
      return answer('{"title":"Fallback"}');
    }
    if (mode === "plain_only") {
      if (rf !== "none") return send(422, { detail: "response_format not supported" });
      return answer('<think>überlegen …</think>Gern! Hier ist das Ergebnis:\n```json\n{"title":"Text"}\n```');
    }
    if (mode === "always_400") return send(400, { error: { message: "bad request" } });
    if (mode === "unauthorized") return send(401, { error: { message: "no key" } });
    if (mode === "garbage") return answer("Leider kann ich das nicht.");
    if (mode === "slow") return setTimeout(() => answer('{"title":"spät"}'), 500);
    return send(500, "boom");
  });
});

let base = "";
before(async () => {
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  base = `http://127.0.0.1:${server.address().port}`;
});
after(() => server.close());

function ctxWith(local) {
  const settings = h.mergeSettings(h.DEFAULT_SETTINGS, { providers: { local: { enabled: true, baseUrl: `${base}/v1`, ...local } } });
  return { toolsDir: "", getSettings: () => settings, fetch: globalThis.fetch };
}

const REQ = { task: "formulate", prompt: "Notiz: hallo welt", schema: { type: "object", properties: { title: { type: "string" } }, required: ["title"], additionalProperties: false } };

test("normalizeBaseUrl adds scheme and /v1, strips trailing slashes", () => {
  assert.equal(lm.normalizeBaseUrl("10.0.0.5:8000"), "http://10.0.0.5:8000/v1");
  assert.equal(lm.normalizeBaseUrl("http://talos:8000/"), "http://talos:8000/v1");
  assert.equal(lm.normalizeBaseUrl("https://x.example/api/v1///"), "https://x.example/api/v1");
  assert.equal(lm.normalizeBaseUrl(""), "");
  assert.equal(lm.normalizeBaseUrl("ftp://x"), "");
});

test("buildChatBody: strict json_schema first, schema in the prompt for the fallbacks", () => {
  const a = lm.buildChatBody("m", REQ, "json_schema");
  assert.equal(a.model, "m");
  assert.equal(a.response_format.type, "json_schema");
  assert.equal(a.response_format.json_schema.strict, true);
  assert.deepEqual(a.response_format.json_schema.schema, REQ.schema);
  assert.equal(a.messages[0].role, "system");
  assert.equal(a.messages[1].content, REQ.prompt);
  assert.ok(a.temperature <= 0.3);
  const b = lm.buildChatBody("m", REQ, "json_object");
  assert.deepEqual(b.response_format, { type: "json_object" });
  assert.match(b.messages[0].content, /"additionalProperties":false/);
  const c = lm.buildChatBody("m", REQ, "none");
  assert.equal(c.response_format, undefined);
  assert.match(c.messages[0].content, /JSON-Schema/);
});

test("parseLocalAnswer strips <think> blocks and finds the first JSON object", () => {
  assert.deepEqual(lm.parseLocalAnswer('<think>{"nein":1}</think>{"ja":2}'), { ja: 2 });
  assert.deepEqual(lm.parseLocalAnswer('Antwort: {"a":"b } c"} Ende'), { a: "b } c" });
  assert.deepEqual(lm.parseLocalAnswer("```json\n{\"x\":1}\n```"), { x: 1 });
  assert.throws(() => lm.parseLocalAnswer("kein json"));
  assert.equal(lm.completionText({ choices: [{ message: { content: [{ type: "text", text: "{}" }] } }] }), "{}");
});

test("runLocal: structured output on the first try, with model, tokens and API key", async () => {
  mode = "json_schema";
  requests = [];
  const r = await lm.runLocal(ctxWith({ model: "talos-70b", apiKey: "geheim" }), REQ);
  assert.equal(r.ok, true, r.error);
  assert.deepEqual(r.data, { title: "Hallo", body: "Welt" });
  assert.equal(r.provider, "local");
  assert.equal(r.model, "talos-70b");
  assert.deepEqual(r.usage, { inputTokens: 12, outputTokens: 7 });
  assert.ok(r.durationMs >= 0);
  assert.equal(requests.length, 1);
  assert.equal(requests[0].auth, "Bearer geheim");
  assert.equal(requests[0].body.response_format.type, "json_schema");
});

test("runLocal: no model set → first model from /models", async () => {
  mode = "json_schema";
  requests = [];
  const r = await lm.runLocal(ctxWith({ model: "" }), REQ);
  assert.equal(r.ok, true);
  assert.equal(requests[0].url, "/v1/models");
  assert.equal(requests[1].body.model, "talos-7b");
});

test("runLocal: 400 on json_schema → retries with json_object", async () => {
  mode = "no_json_schema";
  requests = [];
  const r = await lm.runLocal(ctxWith({ model: "talos-7b" }), REQ);
  assert.equal(r.ok, true, r.error);
  assert.deepEqual(r.data, { title: "Fallback" });
  assert.deepEqual(requests.map((q) => q.body.response_format?.type ?? "none"), ["json_schema", "json_object"]);
});

test("runLocal: 422 for every response_format → plain text, JSON extracted", async () => {
  mode = "plain_only";
  requests = [];
  const r = await lm.runLocal(ctxWith({ model: "talos-7b" }), REQ);
  assert.equal(r.ok, true, r.error);
  assert.deepEqual(r.data, { title: "Text" });
  assert.deepEqual(requests.map((q) => q.body.response_format?.type ?? "none"), ["json_schema", "json_object", "none"]);
});

test("runLocal: errors are German and name the display name", async () => {
  mode = "always_400";
  let r = await lm.runLocal(ctxWith({ model: "m", displayName: "Talos" }), REQ);
  assert.equal(r.ok, false);
  assert.match(r.error, /^Talos hat die Anfrage abgelehnt/);
  mode = "unauthorized";
  r = await lm.runLocal(ctxWith({ model: "m" }), REQ);
  assert.match(r.error, /API-Schlüssel abgelehnt/);
  mode = "garbage";
  r = await lm.runLocal(ctxWith({ model: "m" }), REQ);
  assert.match(r.error, /kein gültiges JSON/);
  mode = "slow";
  r = await lm.runLocal(ctxWith({ model: "m" }), REQ, { timeoutMs: 100 });
  assert.match(r.error, /nicht innerhalb von/);
  r = await lm.runLocal(ctxWith({ model: "m", baseUrl: "" }), REQ);
  assert.match(r.error, /Keine gültige Server-URL/);
});

test("runLocal: abort signal cancels the request", async () => {
  mode = "slow";
  const ac = new AbortController();
  setTimeout(() => ac.abort(), 50);
  const r = await lm.runLocal(ctxWith({ model: "m" }), REQ, { signal: ac.signal });
  assert.equal(r.ok, false);
  assert.match(r.error, /Abgebrochen/);
});

test("runLocal: unreachable server", async () => {
  const r = await lm.runLocal(ctxWith({ model: "m", baseUrl: "http://127.0.0.1:1/v1" }), REQ);
  assert.equal(r.ok, false);
  assert.match(r.error, /nicht erreichbar/);
});

test("localStatus: Verbunden with model count / Nicht erreichbar", async () => {
  let s = await lm.localStatus(ctxWith({ model: "talos-7b" }));
  assert.equal(s.id, "local");
  assert.equal(s.label, "Talos");
  assert.equal(s.installed, true);
  assert.equal(s.version, "2 Modelle");
  assert.equal(s.message, undefined);
  s = await lm.localStatus(ctxWith({ model: "fehlt" }));
  assert.match(s.message, /nicht verfügbar/);
  s = await lm.localStatus(ctxWith({ baseUrl: "http://127.0.0.1:1/v1" }));
  assert.equal(s.installed, false);
  assert.match(s.message, /nicht erreichbar/);
  assert.deepEqual(await lm.fetchLocalModels(ctxWith({}), ctxWith({}).getSettings().providers.local), ["talos-7b", "talos-70b"]);
});

test("mergeSettings: old settings without local get defaults; local patch is sanitized", () => {
  const old = { activeProvider: "codex", providers: { claude: { enabled: true }, codex: { enabled: false } } };
  const s = h.mergeSettings(h.DEFAULT_SETTINGS, old);
  assert.equal(s.providers.local.displayName, "Talos");
  assert.equal(s.providers.local.enabled, false);
  assert.equal(s.providers.local.baseUrl, "");
  // a base without "local" (as cached from an older version) still yields defaults
  const legacyBase = { ...h.DEFAULT_SETTINGS, providers: { claude: h.DEFAULT_SETTINGS.providers.claude, codex: h.DEFAULT_SETTINGS.providers.codex } };
  assert.equal(h.mergeSettings(legacyBase, {}).providers.local.displayName, "Talos");
  const t = h.mergeSettings(s, {
    activeProvider: "local",
    providers: { local: { baseUrl: " http://talos:8000/v1 ", displayName: "  ", iconDataUrl: "javascript:alert(1)", model: "talos-7b" } },
  });
  assert.equal(t.activeProvider, "local");
  assert.equal(t.providers.local.baseUrl, "http://talos:8000/v1");
  assert.equal(t.providers.local.displayName, "Talos");
  assert.equal(t.providers.local.iconDataUrl, "");
  assert.equal(t.providers.local.model, "talos-7b");
  const u = h.mergeSettings(t, { providers: { local: { iconDataUrl: "data:image/png;base64,AAAA" } } });
  assert.equal(u.providers.local.iconDataUrl, "data:image/png;base64,AAAA");
  assert.equal(h.mergeSettings(u, { providers: { local: { iconDataUrl: "" } } }).providers.local.iconDataUrl, "");
  assert.equal(h.providerLabel(u, "local"), "Talos");
});
