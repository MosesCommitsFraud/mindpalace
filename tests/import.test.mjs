import assert from "node:assert/strict";
import { test } from "node:test";
import { deflateRawSync } from "node:zlib";
import { loadModule } from "./_load.mjs";

const zip = await loadModule("electron/zip.ts");
const model = await loadModule("src/renderer/lib/model.ts");

/** Builds a ZIP like the Gedankenbuch artifact's makeZip (method 0) or a deflated one (method 8). */
function makeZip(files, method = 0) {
  const parts = [];
  const cent = [];
  let off = 0;
  for (const [name, content] of Object.entries(files)) {
    const nb = Buffer.from(name, "utf8");
    const raw = Buffer.from(content, "utf8");
    const data = method === 8 ? deflateRawSync(raw) : raw;
    const lh = Buffer.alloc(30);
    lh.writeUInt32LE(0x04034b50, 0);
    lh.writeUInt16LE(method, 8);
    lh.writeUInt32LE(data.length, 18);
    lh.writeUInt32LE(raw.length, 22);
    lh.writeUInt16LE(nb.length, 26);
    parts.push(lh, nb, data);
    const ch = Buffer.alloc(46);
    ch.writeUInt32LE(0x02014b50, 0);
    ch.writeUInt16LE(method, 10);
    ch.writeUInt32LE(data.length, 20);
    ch.writeUInt32LE(raw.length, 24);
    ch.writeUInt16LE(nb.length, 28);
    ch.writeUInt32LE(off, 42);
    cent.push(ch, nb);
    off += 30 + nb.length + data.length;
  }
  const csize = cent.reduce((s, b) => s + b.length, 0);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(Object.keys(files).length, 8);
  end.writeUInt16LE(Object.keys(files).length, 10);
  end.writeUInt32LE(csize, 12);
  end.writeUInt32LE(off, 16);
  return Buffer.concat([...parts, ...cent, end]);
}

const GB = {
  app: "Gedankenbuch",
  version: 3,
  topics: [
    { id: "t_a", kind: "topic", name: "Projekt", parent: "", created: 1 },
    { id: "t_b", kind: "topic", name: "Unterpunkt", parent: "t_a", created: 2 },
  ],
  entries: [
    { id: "e_1", kind: "entry", type: "gedanke", title: "Idee", text: "Kern der Sache\n- Stichwort: eins\n• zwei", topic: "t_b", created: 3 },
    { id: "e_2", kind: "entry", type: "todo", title: "Anrufen", text: "", topic: "t_gone", assignee: "MF", prio: true, subs: [{ id: "s1", t: "Nummer suchen", d: true }], created: 4 },
  ],
  archive: [{ id: "e_3", kind: "entry", type: "todo", title: "Alt", done: true, topic: "t_a", created: 5 }],
};

test("reads gedankenbuch.json from a stored and a deflated ZIP", () => {
  const files = { "Projekt.md": "# Projekt\n", "gedankenbuch.json": JSON.stringify(GB) };
  for (const method of [0, 8]) {
    const json = zip.backupJsonFromZip(makeZip(files, method));
    assert.deepEqual(JSON.parse(json), GB);
  }
});

test("prefers mindpalace.json in a Mindpalace backup ZIP", () => {
  const json = zip.backupJsonFromZip(makeZip({ "a.json": "{}", "mindpalace.json": '{"version":1}' }));
  assert.equal(json, '{"version":1}');
});

test("converts a Gedankenbuch export", () => {
  assert.equal(model.isGedankenbuchBackup(GB), true);
  const d = model.fromGedankenbuch(GB, []);
  assert.equal(d.topics.length, 2);
  assert.equal(d.topics.find((t) => t.id === "t_b").parentId, "t_a");
  const idea = d.entries.find((e) => e.id === "e_1");
  assert.equal(idea.kind, "gedanke");
  assert.equal(idea.body, "Kern der Sache");
  assert.deepEqual(idea.bullets, ["Stichwort: eins", "zwei"]);
  const call = d.entries.find((e) => e.id === "e_2");
  assert.equal(call.kind, "aufgabe");
  assert.equal(call.urgent, true);
  assert.equal(call.topicId, null, "unknown topic -> Unsortiert");
  assert.deepEqual(call.subtasks.map((s) => [s.text, s.done]), [["Nummer suchen", true]]);
  assert.equal(d.entries.find((e) => e.id === "e_3").archived, true);
  assert.deepEqual(d.assignees, ["MF"]);
});

test("converts the artifact's localStorage state (objects keyed by id)", () => {
  const state = {
    topics: { t_a: { kind: "topic", name: "Projekt", parent: "" } },
    entries: { e_1: { kind: "entry", type: "todo", title: "X", topic: "t_a" } },
    trash: { e_9: { kind: "entry", title: "weg", deleted: true } },
    arch: { e_2: { kind: "entry", type: "gedanke", title: "Y", archived: true } },
    cfg: { cfg_people: { kind: "config", people: ["MF", "RS"] } },
  };
  assert.equal(model.isGedankenbuchBackup(state), true);
  const d = model.fromGedankenbuch(state, []);
  assert.deepEqual(d.topics.map((t) => t.id), ["t_a"]);
  assert.deepEqual(d.entries.map((e) => [e.id, e.archived]), [["e_1", false], ["e_2", true]]);
  assert.deepEqual(d.assignees.sort(), ["MF", "RS"]);
});

test("a Mindpalace backup is not mistaken for a Gedankenbuch one", () => {
  const mp = { version: 1, topics: [{ id: "a", name: "A", parentId: null }], entries: [{ id: "x", kind: "aufgabe", title: "T", topicId: "a", subtasks: [] }] };
  assert.equal(model.isGedankenbuchBackup(mp), false);
});

test("the old pre-filled people (MF, MH, MS2, RS) are dropped unless used", () => {
  assert.deepEqual(model.emptyData().assignees, []);
  const unused = model.normalizeData({ assignees: ["MF", "MH", "MS2", "RS"], entries: [], topics: [] });
  assert.deepEqual(unused.assignees, []);
  const used = model.normalizeData({ assignees: ["MF", "MH", "MS2", "RS"], entries: [{ id: "a", kind: "aufgabe", title: "x", assignee: "MH" }], topics: [] });
  assert.deepEqual(used.assignees, ["MH"]);
  const own = model.normalizeData({ assignees: ["MF", "AB"] });
  assert.deepEqual(own.assignees, ["MF", "AB"]);
});

test("priority: old urgent flags become Dringend, levels stay in sync with urgent", () => {
  const e = model.normalizeEntry({ id: "a", kind: "aufgabe", title: "x", urgent: true });
  assert.equal(e.priority, 4);
  assert.equal(e.urgent, true);
  const h = model.normalizeEntry({ id: "b", kind: "aufgabe", title: "x", priority: 3 });
  assert.equal(h.priority, 3);
  assert.equal(h.urgent, false);
  const g = model.normalizeEntry({ id: "c", kind: "gedanke", title: "x", priority: 4, urgent: true });
  assert.equal(g.priority, 0, "thoughts have no priority");
  const sorted = model.sortTasks([h, e, model.normalizeEntry({ id: "d", kind: "aufgabe", title: "x" })], "due").map((x) => x.id);
  assert.deepEqual(sorted, ["a", "b", "d"]);
});

test("a single entry copies as a short Teams message", async () => {
  const ex = await loadModule("src/renderer/lib/exportTasks.ts");
  const data = model.normalizeData({
    topics: [{ id: "t", name: "LITEF" }],
    entries: [{ id: "e", kind: "aufgabe", title: "Angebot schicken", body: "Mit Preisen", topicId: "t", priority: 4, due: "2026-12-09", assignee: "MH", subtasks: [{ id: "s", text: "PDF bauen", done: false }, { id: "s2", text: "Preise klären", done: true }] }],
  });
  const text = ex.entryToText(data, data.entries[0]);
  assert.equal(text, "Angebot schicken (dringend, bis 09.12.2026)\nMit Preisen\n• PDF bauen");
  assert.equal(ex.entryToHtml(data, data.entries[0]), "<p><b>Angebot schicken</b> (dringend, bis 09.12.2026)<br>Mit Preisen</p><ul><li>PDF bauen</li></ul>");
});
