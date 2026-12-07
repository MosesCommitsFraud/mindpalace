import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const s = await loadModule("src/renderer/lib/search.ts");
const mg = await loadModule("src/renderer/lib/merge.ts");
const model = await loadModule("src/renderer/lib/model.ts");

const D = 86_400_000;
const NOW = new Date("2026-12-07T10:00:00");
let n = 0;
const T = (name, parentId = null, extra = {}) => ({ id: `t${++n}`, name, parentId, archived: false, archivedAt: null, defaultAssignee: null, summary: null, createdAt: 0, ...extra });
const E = (kind, title, topicId, x = {}) =>
  model.normalizeEntry({ id: `e${++n}`, kind, title, topicId, createdAt: NOW.getTime() - 20 * D, updatedAt: NOW.getTime() - 20 * D, ...x });

function sample() {
  const kp = T("Kundenprojekte");
  const litef = T("LITEF", kp.id, { summary: { text: "Kern\nLITEF stellt das Datenmodell um.", at: NOW.getTime() - D } });
  const vt = T("Vertrieb");
  const ki = T("KI Chatbot");
  const ms2 = T("MS2", ki.id);
  const entries = [
    E("aufgabe", "Angebot an Müller schicken", vt.id, { due: "2026-12-11", body: "Das Angebot muss bis Freitag raus.", subtasks: [{ id: "s1", text: "Preise mit Jana klären", done: true }] }),
    E("aufgabe", "Workshop-Termin mit LITEF abstimmen", litef.id, { assignee: "RS" }),
    E("gedanke", "Datenmodell auf Ereignisse umstellen", litef.id, { body: "Ein ereignisbasiertes Modell vereinfacht Auswertungen." }),
    E("aufgabe", "Testfälle für Tool-Aufrufe schreiben", ms2.id, { assignee: "MS2", due: "2026-12-09" }),
    E("gedanke", "Regressionstests vor jedem Release", ms2.id, { bullets: ["Stand: 40 Testfälle"] }),
    E("aufgabe", "Lizenzliste aktualisieren", kp.id, { urgent: true }),
    E("aufgabe", "Rechnung Rothaus prüfen", kp.id, { done: true }),
  ];
  return { ...model.emptyData(), topics: [kp, litef, vt, ki, ms2], entries };
}

test("fold + tokenize: umlauts, stop words, stemming", () => {
  assert.equal(s.fold("Müller Straße Öl"), "mueller strasse oel");
  assert.deepEqual(s.tokenize("Was ist bei den Angeboten offen?"), ["angebot", s.stem("offen")]);
  assert.equal(s.stem("Testfälle".toLowerCase()), s.stem("testfälle"));
  assert.equal(s.stem("angebote"), s.stem("angebot"));
  assert.equal(s.stem("ms2"), "ms2");
});

test("BM25 ranks title matches above body matches and finds compound words", () => {
  const bm = new s.Bm25([
    { id: "a", tokens: s.tokenize("Angebot Angebot Angebot Müller") },
    { id: "b", tokens: s.tokenize("Rechnung prüfen, Angebot erwähnt") },
    { id: "c", tokens: s.tokenize("Regressionstests vor jedem Release") },
    { id: "d", tokens: s.tokenize("Lizenzliste") },
  ]);
  const r = bm.search(s.tokenize("Angebot"));
  assert.deepEqual(r.map((x) => x.id), ["a", "b"]);
  assert.ok(r[0].score > r[1].score);
  assert.equal(bm.search(s.tokenize("Tests"))[0].id, "c");
  assert.deepEqual(bm.search(s.tokenize("nichts passt")), []);
});

test("findSimilar flags near-duplicates, not merely related entries", () => {
  const data = sample();
  const vt = data.topics.find((t) => t.name === "Vertrieb").id;
  const hit = s.findSimilar({ title: "Angebot an Müller senden", body: "Angebot bis Freitag", topicId: vt }, data);
  assert.equal(hit[0]?.entry.title, "Angebot an Müller schicken");
  assert.equal(hit[0].sameTree, true);
  assert.deepEqual(s.findSimilar({ title: "Angebot an Schulz GmbH schicken", topicId: vt }, data).map((h) => h.entry.title), []);
  assert.deepEqual(s.findSimilar({ title: "Urlaub planen", topicId: null }, data), []);
  // finished tasks are not suggested
  assert.deepEqual(s.findSimilar({ title: "Rechnung Rothaus prüfen" }, data), []);
});

test("findDuplicatePairs finds pairs and respects ignored / linked pairs", () => {
  const data = sample();
  const vt = data.topics.find((t) => t.name === "Vertrieb").id;
  const dup = E("aufgabe", "Angebot Müller schicken", vt, { body: "Angebot an Müller bis Freitag" });
  data.entries.push(dup);
  const pairs = s.findDuplicatePairs(data.entries, data);
  assert.equal(pairs.length, 1);
  assert.deepEqual(new Set([pairs[0].a.title, pairs[0].b.title]), new Set(["Angebot an Müller schicken", "Angebot Müller schicken"]));
  const key = s.pairKey(pairs[0].a.id, pairs[0].b.id);
  assert.equal(key, s.pairKey(pairs[0].b.id, pairs[0].a.id));
  assert.deepEqual(s.findDuplicatePairs(data.entries, { ...data, ignoredDuplicates: [key] }), []);
  pairs[0].a.links = [pairs[0].b.id];
  assert.deepEqual(s.findDuplicatePairs(data.entries, data), []);
});

test("buildChatContext: topic, assignee and date questions pull the right entries", () => {
  const data = sample();
  const litef = s.buildChatContext("Was ist bei LITEF offen?", data, { now: NOW });
  assert.match(litef.text, /Workshop-Termin mit LITEF abstimmen/);
  assert.match(litef.text, /LITEF stellt das Datenmodell um/); // topic summary
  const ms2 = s.buildChatContext("Wer hat was bis Freitag?", data, { now: NOW });
  assert.match(ms2.text, /## Fakten/);
  assert.match(ms2.text, /Testfälle für Tool-Aufrufe schreiben.*fällig 2026-12-09/);
  assert.match(ms2.text, /Angebot an Müller schicken.*fällig 2026-12-11, Freitag/);
  const who = s.buildChatContext("Was hat MS2 zu tun?", data, { now: NOW });
  assert.match(who.text, /Weitere offene|Testfälle/);
  for (const id of ms2.entryIds) assert.ok(data.entries.some((e) => e.id === id));
});

test("buildChatContext excludes the archive unless asked", () => {
  const data = sample();
  data.entries.push(E("gedanke", "Altes Angebot Konzept", null, { archived: true }));
  assert.doesNotMatch(s.buildChatContext("Angebot Konzept", data, { now: NOW }).text, /Altes Angebot/);
  assert.match(s.buildChatContext("Angebot Konzept", data, { now: NOW, includeArchive: true }).text, /Altes Angebot/);
});

test("buildChatContext respects the token cap on large data", () => {
  const data = sample();
  for (let i = 0; i < 3000; i++)
    data.entries.push(E(i % 3 ? "gedanke" : "aufgabe", `Angebot Nummer ${i} für Kunde ${i % 50}`, data.topics[i % 5].id, { body: "Ein längerer Text über Angebote, Preise und Termine. ".repeat(4), due: i % 3 ? null : "2026-12-20" }));
  for (const max of [2000, 12000]) {
    const c = s.buildChatContext("Welche Angebote sind bis Freitag fällig?", data, { now: NOW, maxTokens: max });
    assert.ok(c.tokens <= max, `${c.tokens} > ${max}`);
    assert.ok(c.tokens > max * 0.8, `context should use the budget (${c.tokens})`);
  }
});

test("mergePatch unites text, keeps done subtasks, newer due/urgent wins", () => {
  const target = E("aufgabe", "Angebot an Müller schicken", null, {
    body: "Das Angebot muss raus.",
    due: "2026-12-20",
    urgent: false,
    createdAt: 1000,
    subtasks: [{ id: "s1", text: "Preise mit Jana klären", done: true }],
    links: ["x1"],
  });
  const source = { kind: "aufgabe", title: "Angebot Müller senden", body: "Bis Freitag.", bullets: [], subtasks: [{ text: "Preise mit Jana klären" }, { text: "PDF erstellen" }], due: "2026-12-11", urgent: true, assignee: "MH", createdAt: 2000, links: ["x2"] };
  const p = mg.mergePatch(target, source);
  assert.equal(p.title, "Angebot an Müller schicken");
  assert.equal(p.body, "Das Angebot muss raus.\n\nBis Freitag.");
  assert.deepEqual(p.subtasks.map((x) => [x.text, x.done]), [["Preise mit Jana klären", true], ["PDF erstellen", false]]);
  assert.equal(p.subtasks[0].id, "s1");
  assert.equal(p.due, "2026-12-11");
  assert.equal(p.urgent, true);
  assert.equal(p.assignee, "MH");
  assert.deepEqual(p.links, ["x1", "x2"]);
  // newer without due keeps the older due
  assert.equal(mg.mergePatch(target, { ...source, due: null }).due, "2026-12-20");
  // AI result: rephrased subtasks keep done state; a dropped done subtask is re-added
  const ai = { title: "Angebot an Müller senden", body: "Das Angebot muss bis Freitag raus.", bullets: [], subtasks: ["Preise mit Jana abklären", "PDF erstellen"] };
  const q = mg.mergePatch(target, source, ai);
  assert.equal(q.title, "Angebot an Müller senden");
  assert.deepEqual(q.subtasks.map((x) => [x.text, x.done]), [["Preise mit Jana abklären", true], ["PDF erstellen", false]]);
  const q2 = mg.mergePatch(target, source, { ...ai, subtasks: ["PDF erstellen"] });
  assert.ok(q2.subtasks.some((x) => x.text === "Preise mit Jana klären" && x.done));
});

test("normalizeData migrates links and ignoredDuplicates", () => {
  const d = model.normalizeData({ entries: [{ id: "a", title: "x", links: ["b", "b", "a"] }, { id: "b", title: "y" }], trash: [{ id: "t", type: "entry", deletedAt: 1, entry: { id: "c", title: "z" } }] });
  assert.deepEqual(d.entries[0].links, ["b"]);
  assert.deepEqual(d.entries[1].links, []);
  assert.deepEqual(d.trash[0].entry.links, []);
  assert.deepEqual(d.ignoredDuplicates, []);
});
