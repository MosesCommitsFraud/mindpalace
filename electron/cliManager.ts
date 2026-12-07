// Managed CLI installs: <toolsDir>/<cli>/<version>/... + <toolsDir>/<cli>/active.json {version}.
import { createHash } from "node:crypto";
import { createWriteStream, existsSync, promises as fsp } from "node:fs";
import os from "node:os";
import path from "node:path";
import { Readable } from "node:stream";
import type { CliInstallProgress, ProviderId } from "../src/shared/api";
import { fetchWithTimeout, type CoreContext } from "./context";
import { compareVersions, PROVIDER_LABELS, tailText } from "./helpers";
import { runProcess } from "./proc";
import {
  CLAUDE_RELEASES,
  claudePlatformKey,
  clearResolutionCache,
  codexArchTriple,
  fetchClaudeLatest,
  fetchCodexRelease,
  latestVersion,
  managedExeRelative,
  readActiveVersion,
} from "./providers";

export type ProgressFn = (p: CliInstallProgress) => void;
export type InstallResult = { ok: true; version: string } | { ok: false; error: string };

interface Artifact {
  version: string;
  url: string;
  sha256: string;
  size?: number;
  kind: "exe" | "tar.gz";
}

export async function resolveClaudeArtifact(ctx: CoreContext): Promise<Artifact> {
  const version = await fetchClaudeLatest(ctx);
  const res = await fetchWithTimeout(ctx, `${CLAUDE_RELEASES}/${version}/manifest.json`, {}, 15_000);
  if (!res.ok) throw new Error(`Manifest nicht abrufbar (HTTP ${res.status})`);
  const manifest = (await res.json()) as { platforms?: Record<string, { binary?: string; checksum?: string; size?: number }> };
  const key = claudePlatformKey();
  const entry = manifest.platforms?.[key];
  if (!entry?.checksum || !/^[0-9a-f]{64}$/i.test(entry.checksum)) throw new Error(`Keine Prüfsumme für ${key} im Manifest`);
  const binary = entry.binary || "claude.exe";
  return {
    version,
    url: `${CLAUDE_RELEASES}/${version}/${key}/${binary}`,
    sha256: entry.checksum.toLowerCase(),
    size: typeof entry.size === "number" ? entry.size : undefined,
    kind: "exe",
  };
}

export async function resolveCodexArtifact(ctx: CoreContext): Promise<Artifact> {
  const rel = await fetchCodexRelease(ctx);
  const name = `codex-package-${codexArchTriple()}.tar.gz`;
  const asset = rel.assets.find((a) => a.name === name);
  if (!asset) throw new Error(`Paket ${name} nicht im Release ${rel.version}`);
  const m = /^sha256:([0-9a-f]{64})$/i.exec(asset.digest ?? "");
  if (!m) throw new Error(`Keine Prüfsumme für ${name}`);
  return { version: rel.version, url: asset.browser_download_url, sha256: m[1].toLowerCase(), kind: "tar.gz" };
}

async function download(ctx: CoreContext, a: Artifact, dest: string, id: ProviderId, onProgress: ProgressFn): Promise<string> {
  const res = await ctx.fetch(a.url, { redirect: "follow", signal: AbortSignal.timeout(30 * 60 * 1000) });
  if (!res.ok || !res.body) throw new Error(`Download fehlgeschlagen (HTTP ${res.status})`);
  const total = a.size ?? (Number(res.headers.get("content-length")) || 0);
  const hash = createHash("sha256");
  const file = createWriteStream(dest);
  let received = 0;
  let lastEmit = 0;
  let lastPercent = -1;
  const body = Readable.fromWeb(res.body as import("node:stream/web").ReadableStream<Uint8Array>);
  try {
    for await (const chunk of body) {
      const buf = chunk as Buffer;
      hash.update(buf);
      received += buf.length;
      if (!file.write(buf)) await new Promise<void>((r) => file.once("drain", () => r()));
      const percent = total ? Math.min(99, Math.floor((received / total) * 100)) : 0;
      const now = Date.now();
      if (percent !== lastPercent && now - lastEmit > 200) {
        lastEmit = now;
        lastPercent = percent;
        onProgress({ id, phase: "downloading", percent, version: a.version });
      }
    }
  } finally {
    await new Promise<void>((resolve, reject) => file.end((err?: Error | null) => (err ? reject(err) : resolve())));
  }
  if (a.size && received !== a.size) throw new Error(`Unvollständiger Download (${received} von ${a.size} Bytes)`);
  return hash.digest("hex");
}

function tarExe(): string {
  const sys = process.env.SystemRoot || "C:\\Windows";
  const p = path.join(sys, "System32", "tar.exe");
  return existsSync(p) ? p : "tar";
}

async function rmrf(p: string): Promise<void> {
  await fsp.rm(p, { recursive: true, force: true, maxRetries: 3, retryDelay: 200 }).catch(() => undefined);
}

/** Removes version folders except `keep`, plus leftover downloads / temp folders. */
async function cleanup(dir: string, keep: string[]): Promise<void> {
  let names: string[] = [];
  try {
    names = await fsp.readdir(dir);
  } catch {
    return;
  }
  for (const n of names) {
    if (n === "active.json" || keep.includes(n)) continue;
    await rmrf(path.join(dir, n));
  }
}

async function installOnce(ctx: CoreContext, id: ProviderId, onProgress: ProgressFn): Promise<InstallResult> {
  const label = PROVIDER_LABELS[id];
  const dir = path.join(ctx.toolsDir, id);
  let version: string | undefined;
  try {
    onProgress({ id, phase: "resolving", percent: 0 });
    const artifact = id === "claude" ? await resolveClaudeArtifact(ctx) : await resolveCodexArtifact(ctx);
    version = artifact.version;
    const previous = readActiveVersion(ctx, id);
    const target = path.join(dir, version);
    const exe = path.join(target, managedExeRelative(id));
    await fsp.mkdir(dir, { recursive: true });

    if (previous === version && existsSync(exe)) {
      onProgress({ id, phase: "done", percent: 100, version, message: `${label} ${version} ist bereits aktuell.` });
      return { ok: true, version };
    }

    const part = path.join(dir, `.download-${version}-${process.pid}.part`);
    onProgress({ id, phase: "downloading", percent: 0, version });
    let digest: string;
    try {
      digest = await download(ctx, artifact, part, id, onProgress);
    } catch (e) {
      await rmrf(part);
      throw e;
    }

    onProgress({ id, phase: "verifying", percent: 0, version });
    if (digest !== artifact.sha256) {
      await rmrf(part);
      throw new Error("Prüfsumme stimmt nicht – Download verworfen.");
    }

    // Unpack straight into the version folder (not active yet: active.json is the switch).
    // Renaming a folder right after running an exe from it fails on Windows (scanner locks).
    if (existsSync(target)) await rmrf(target);
    await fsp.mkdir(target, { recursive: true });
    try {
      if (artifact.kind === "exe") {
        await fsp.rename(part, exe);
      } else {
        onProgress({ id, phase: "extracting", percent: 0, version });
        const r = await runProcess(tarExe(), ["-xzf", part, "-C", target], { timeoutMs: 10 * 60 * 1000, cwd: dir });
        await rmrf(part);
        if (r.code !== 0) throw new Error(`Entpacken fehlgeschlagen: ${tailText(r.stderr || r.error || "")}`);
      }
      if (!existsSync(exe)) throw new Error(`${managedExeRelative(id)} fehlt im Paket`);

      // verify the new binary starts before switching
      onProgress({ id, phase: "verifying", percent: 50, version });
      const check = await runProcess(exe, ["--version"], { timeoutMs: 60_000, cwd: os.tmpdir() });
      if (check.code !== 0 && !check.stdout.trim()) {
        throw new Error(`Neue Version startet nicht: ${tailText(check.stderr || check.error || "")}`);
      }
    } catch (e) {
      await rmrf(target);
      await rmrf(part);
      throw e;
    }

    const activeTmp = path.join(dir, "active.json.tmp");
    await fsp.writeFile(activeTmp, JSON.stringify({ version }), "utf8");
    await fsp.rename(activeTmp, path.join(dir, "active.json"));
    clearResolutionCache();

    // keep the new and one previous version
    await cleanup(dir, [version, ...(previous && previous !== version ? [previous] : [])]);

    onProgress({ id, phase: "done", percent: 100, version, message: `${label} ${version} installiert.` });
    return { ok: true, version };
  } catch (e) {
    const error = (e as Error)?.message || String(e);
    onProgress({ id, phase: "error", percent: 0, ...(version ? { version } : {}), message: error });
    return { ok: false, error };
  }
}

const running = new Map<ProviderId, Promise<InstallResult>>();

/** Downloads, verifies and activates the latest CLI. Concurrent calls for the same CLI share one run. */
export function installCli(ctx: CoreContext, id: ProviderId, onProgress: ProgressFn): Promise<InstallResult> {
  const existing = running.get(id);
  if (existing) return existing;
  const p = installOnce(ctx, id, onProgress).finally(() => running.delete(id));
  running.set(id, p);
  return p;
}

export function isInstalling(id: ProviderId): boolean {
  return running.has(id);
}

/** Silent background update of managed CLIs (only those Mindpalace installed itself). */
export async function autoUpdateManaged(ctx: CoreContext, onProgress: ProgressFn): Promise<void> {
  for (const id of ["claude", "codex"] as const) {
    if (ctx.getSettings().providers[id].binaryPath.trim()) continue; // user pinned a custom binary
    const active = readActiveVersion(ctx, id);
    if (!active) continue;
    const latest = await latestVersion(ctx, id, true);
    if (latest && compareVersions(latest, active) > 0) await installCli(ctx, id, onProgress);
  }
}
