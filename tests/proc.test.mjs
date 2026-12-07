import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const p = await loadModule("electron/proc.ts");
const win = process.platform === "win32";
const dir = mkdtempSync(path.join(os.tmpdir(), "mindpalace-proc-"));
const printer = path.join(dir, "print.js");
writeFileSync(printer, "let i='';process.stdin.on('data',d=>i+=d).on('end',()=>console.log(JSON.stringify({argv:process.argv.slice(2),stdin:i})));");

const tricky = ['{"type":"object","properties":{"a":{"type":"string"}}}', "", "a & b | c ^ %PATH% !x! (y) <z>", 'quote " and \\ backslash\\'];

test("runProcess passes args and stdin verbatim (exe)", async () => {
  const r = await p.runProcess(process.execPath, [printer, ...tricky], { input: "Hallo äöü\nZeile 2", timeoutMs: 20_000 });
  assert.equal(r.code, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout), { argv: tricky, stdin: "Hallo äöü\nZeile 2" });
});

test("runProcess runs .cmd shims through cmd.exe with safe escaping", { skip: !win }, async () => {
  const shim = path.join(dir, "tool.cmd");
  writeFileSync(shim, `@"${process.execPath}" "${printer}" %*\r\n`);
  const r = await p.runProcess(shim, tricky, { input: "x", timeoutMs: 20_000 });
  assert.equal(r.code, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout), { argv: tricky, stdin: "x" });
});

test("runProcess resolves npm-style shims to their .js target", { skip: !win }, async () => {
  const shim = path.join(dir, "npmtool.cmd");
  writeFileSync(shim, `@ECHO off\r\n"%_prog%"  "%dp0%\\print.js" %*\r\n`);
  const r = await p.runProcess(shim, tricky, { input: "y", timeoutMs: 20_000 });
  assert.equal(r.code, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout), { argv: tricky, stdin: "y" });
});

test("runProcess kills on timeout", async () => {
  const started = Date.now();
  const r = await p.runProcess(process.execPath, ["-e", "setTimeout(()=>{}, 60000)"], { timeoutMs: 500 });
  assert.equal(r.timedOut, true);
  assert.ok(Date.now() - started < 10_000);
});

test("runProcess reports spawn errors", async () => {
  const r = await p.runProcess(path.join(dir, "missing.exe"), [], { timeoutMs: 2000 });
  assert.ok(r.error);
});
