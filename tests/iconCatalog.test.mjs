import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const c = await loadModule("src/renderer/lib/iconCatalog.ts");

test("every tagged name resolves to a Lucide component", () => {
  assert.ok(c.ICON_NAMES.length > 1500);
  for (const n of c.ICON_NAMES) assert.ok(c.iconByName(n), n);
});

test("English names rank exact matches first", () => {
  assert.equal(c.searchIcons("car")[0], "car");
  assert.ok(c.searchIcons("tree")[0].startsWith("tree-"));
});

test("German words find their icons", () => {
  for (const [q, want] of [
    ["Auto", "car"],
    ["Fahrrad", "bike"],
    ["Geld", "wallet"],
    ["pflanze", "leaf"],
    ["Hund", "dog"],
    ["Schlüssel", "key"],
    ["Müll", "trash"],
  ]) assert.ok(c.searchIcons(q).slice(0, 12).includes(want), `${q} → ${want}: ${c.searchIcons(q).slice(0, 12)}`);
});

test("quick-pick labels are searchable", () => {
  assert.equal(c.searchIcons("Finanzen", { wallet: "Finanzen" })[0], "wallet");
});

test("empty query lists everything, nonsense nothing", () => {
  assert.equal(c.searchIcons("  ").length, c.ICON_NAMES.length);
  assert.equal(c.searchIcons("qqxxzz").length, 0);
});
