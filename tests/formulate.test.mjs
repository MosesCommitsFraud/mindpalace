import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

// lib/ai.ts pulls in the store, which touches browser globals on import: minimal stand-ins.
const deep = () => new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => "" : k === "then" ? undefined : deep()), apply: () => deep() });
globalThis.window = deep();
globalThis.document = deep();
globalThis.matchMedia = () => ({ matches: false, addEventListener() {} });
globalThis.localStorage = { getItem: () => null, setItem() {} };

const ai = await loadModule("src/renderer/lib/ai.ts");
const model = await loadModule("src/renderer/lib/model.ts");

const T = (id, name, parentId = null) => ({ id, name, parentId, archived: false, archivedAt: null, defaultAssignee: null, summary: null, createdAt: 0 });
const data = model.normalizeData({
  topics: [T("k", "Kunden"), T("l", "LITEF", "k"), T("p", "Produkte", "l")],
  entries: [],
  assignees: ["MH", "MS2", "JK"],
  assigneeInfo: { MH: { name: "Max Huber", aliases: ["Maxi"] }, MS2: { name: "Markus Schmitt", aliases: [] }, JK: { name: "Max Klein", aliases: [] } },
});
const entry = (x) => ({ kind: "aufgabe", title: "t", body: "", bullets: [], topicPath: "", due: "", urgent: false, subtasks: [], assignee: "", recurrence: "", ...x });

test("resolveFormulated snaps topics and people onto existing ones", () => {
  const [a, b, c, d, e] = ai.resolveFormulated(
    [entry({ topicPath: "litef", assignee: "ms 2" }), entry({ topicPath: "Kunden > Litef > produkte", assignee: "Markus Schmitt" }), entry({ assignee: "Maxi" }), entry({ assignee: "Max" }), entry({ topicPath: "Neu › Thema", assignee: "Huber" })],
    data,
  );
  assert.equal(a.topicPath, "Kunden › LITEF");
  assert.equal(a.assignee, "MS2");
  assert.equal(b.topicPath, "Kunden › LITEF › Produkte");
  assert.equal(b.assignee, "MS2");
  assert.equal(c.assignee, "MH");
  assert.equal(d.assignee, "Max", "two people are called Max: left for the user");
  assert.equal(e.topicPath, "Neu › Thema");
  assert.equal(e.assignee, "Huber", "surname alone is not a stored name");
});

test("formulate prompt names the people behind the codes", () => {
  const p = ai.buildFormulatePrompt({ note: "Max muss das Angebot schicken", data, topicId: null });
  assert.match(p, /MH = Max Huber, auch „Maxi“/);
  assert.match(p, /Kunden › LITEF › Produkte/);
});

test("assignee info survives normalize and drops junk", () => {
  const d = model.normalizeData({ topics: [], entries: [], assignees: ["A"], assigneeInfo: { A: { name: " Anna ", aliases: ["", "Anni", 3] }, B: { name: "" }, C: "x" } });
  assert.deepEqual(d.assigneeInfo, { A: { name: "Anna", aliases: ["Anni"] } });
});
