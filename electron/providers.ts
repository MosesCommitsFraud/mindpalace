// CLI discovery (custom -> managed -> system), version / auth probes, latest-version lookup, login.
import { spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import type { ProviderId, ProviderStatus } from "../src/shared/api";
import { fetchWithTimeout, type CoreContext } from "./context";
import { claudePlanLabel, codexPlanLabel, compareVersions, decodeJwtPayload, parseVersion, PROVIDER_LABELS } from "./helpers";
import { localStatus } from "./localModel";
import { runProcess, whichAll } from "./proc";

export const CLAUDE_RELEASES = "https://downloads.claude.ai/claude-code-releases";
export const CODEX_CHANNEL = "https://releases.openai.com/codex/channels/latest";

export interface ResolvedBinary {
  path: string;
  source: "managed" | "system" | "custom";
}

/* ------------------------------------------------------------------ */
/* Managed tools layout                                                */
/* ------------------------------------------------------------------ */

export function managedExeRelative(id: ProviderId): string {
  return id === "claude" ? "claude.exe" : path.join("bin", "codex.exe");
}

export function readActiveVersion(ctx: CoreContext, id: ProviderId): string | null {
  try {
    const j = JSON.parse(readFileSync(path.join(ctx.toolsDir, id, "active.json"), "utf8"));
    return typeof j.version === "string" && j.version ? j.version : null;
  } catch {
    return null;
  }
}

export function managedBinary(ctx: CoreContext, id: ProviderId): string | null {
  const v = readActiveVersion(ctx, id);
  if (!v) return null;
  const p = path.join(ctx.toolsDir, id, v, managedExeRelative(id));
  return existsSync(p) ? p : null;
}

/* ------------------------------------------------------------------ */
/* Resolution                                                          */
/* ------------------------------------------------------------------ */

const systemCache = new Map<ProviderId, { at: number; path: string | null }>();

function wellKnownPaths(id: ProviderId): string[] {
  const home = os.homedir();
  const appData = process.env.APPDATA || path.join(home, "AppData", "Roaming");
  if (id === "claude") {
    return [
      path.join(home, ".local", "bin", "claude.exe"),
      path.join(appData, "npm", "claude.cmd"),
    ];
  }
  const out: string[] = [];
  try {
    const dir = path.join(home, ".devbench", "tools", "codex");
    const active = JSON.parse(readFileSync(path.join(dir, "active.json"), "utf8"));
    if (typeof active.version === "string") out.push(path.join(dir, active.version, "bin", "codex.exe"));
  } catch {
    /* no DevBench install */
  }
  out.push(path.join(appData, "npm", "codex.cmd"));
  return out;
}

function rankCandidate(p: string): number {
  const ext = path.extname(p).toLowerCase();
  if (ext === ".exe") return 0;
  if (ext === ".cmd" || ext === ".bat") return 1;
  return process.platform === "win32" ? 9 : 0; // extension-less files are not runnable on Windows
}

async function findSystemBinary(id: ProviderId): Promise<string | null> {
  const cached = systemCache.get(id);
  if (cached && Date.now() - cached.at < 60_000) return cached.path;
  const found = (await whichAll(id)).filter((p) => rankCandidate(p) < 9).sort((a, b) => rankCandidate(a) - rankCandidate(b));
  let result: string | null = found[0] ?? null;
  if (!result) result = wellKnownPaths(id).find((p) => existsSync(p)) ?? null;
  systemCache.set(id, { at: Date.now(), path: result });
  return result;
}

export function clearResolutionCache(): void {
  systemCache.clear();
}

export async function resolveBinary(ctx: CoreContext, id: ProviderId): Promise<ResolvedBinary | null> {
  const custom = ctx.getSettings().providers[id].binaryPath.trim();
  if (custom) return existsSync(custom) ? { path: custom, source: "custom" } : null;
  const managed = managedBinary(ctx, id);
  if (managed) return { path: managed, source: "managed" };
  const system = await findSystemBinary(id);
  return system ? { path: system, source: "system" } : null;
}

/** Environment for spawning a CLI: drops nested-session markers and applies CODEX_HOME. */
export function cliEnv(ctx: CoreContext, id: ProviderId): NodeJS.ProcessEnv {
  const env: NodeJS.ProcessEnv = { ...process.env };
  delete env.ELECTRON_RUN_AS_NODE;
  delete env.CLAUDECODE;
  delete env.CLAUDE_CODE_ENTRYPOINT;
  if (id === "codex") {
    const home = ctx.getSettings().providers.codex.homePath.trim();
    if (home) env.CODEX_HOME = home;
  }
  return env;
}

/* ------------------------------------------------------------------ */
/* Probes                                                              */
/* ------------------------------------------------------------------ */

export async function probeVersion(ctx: CoreContext, id: ProviderId, bin: string, timeoutMs = 8000): Promise<string | null> {
  const r = await runProcess(bin, ["--version"], { timeoutMs, env: cliEnv(ctx, id), cwd: os.tmpdir() });
  return parseVersion(r.stdout) ?? parseVersion(r.stderr);
}

function readJson(file: string): Record<string, unknown> | null {
  try {
    const v = JSON.parse(readFileSync(file, "utf8"));
    return v && typeof v === "object" ? v : null;
  } catch {
    return null;
  }
}

export function claudeConfigDir(): string {
  return process.env.CLAUDE_CONFIG_DIR || path.join(os.homedir(), ".claude");
}

export interface ClaudeCredentials {
  accessToken: string | null;
  refreshToken: string | null;
  expiresAt: number | null;
  subscriptionType: string | null;
}

export function readClaudeCredentials(): ClaudeCredentials | null {
  const j = readJson(path.join(claudeConfigDir(), ".credentials.json"));
  const o = j && typeof j.claudeAiOauth === "object" && j.claudeAiOauth ? (j.claudeAiOauth as Record<string, unknown>) : null;
  if (!o) return null;
  return {
    accessToken: typeof o.accessToken === "string" ? o.accessToken : null,
    refreshToken: typeof o.refreshToken === "string" ? o.refreshToken : null,
    expiresAt: typeof o.expiresAt === "number" ? o.expiresAt : null,
    subscriptionType: typeof o.subscriptionType === "string" ? o.subscriptionType : null,
  };
}

function claudeAuth(): ProviderStatus["auth"] {
  const creds = readClaudeCredentials();
  if (creds?.accessToken && (creds.refreshToken || (creds.expiresAt ?? 0) > Date.now())) {
    const profile = readJson(path.join(os.homedir(), ".claude.json"));
    const account =
      profile && typeof profile.oauthAccount === "object" && profile.oauthAccount
        ? (profile.oauthAccount as Record<string, unknown>).emailAddress
        : undefined;
    return {
      status: "authenticated",
      ...(typeof account === "string" ? { account } : {}),
      ...(claudePlanLabel(creds.subscriptionType) ? { plan: claudePlanLabel(creds.subscriptionType) } : {}),
    };
  }
  if (process.env.ANTHROPIC_API_KEY) return { status: "authenticated", plan: "API-Key" };
  return { status: "unauthenticated" };
}

export function codexHome(ctx: CoreContext): string {
  return ctx.getSettings().providers.codex.homePath.trim() || process.env.CODEX_HOME || path.join(os.homedir(), ".codex");
}

export interface CodexAuth {
  accessToken: string | null;
  accountId: string | null;
  apiKey: string | null;
  email: string | null;
  planType: string | null;
}

export function readCodexAuth(ctx: CoreContext): CodexAuth | null {
  const j = readJson(path.join(codexHome(ctx), "auth.json"));
  if (!j) return null;
  const tokens = j.tokens && typeof j.tokens === "object" ? (j.tokens as Record<string, unknown>) : {};
  const claims = decodeJwtPayload(typeof tokens.id_token === "string" ? tokens.id_token : null) ?? {};
  const authClaim = (claims["https://api.openai.com/auth"] ?? {}) as Record<string, unknown>;
  const accountId =
    (typeof tokens.account_id === "string" && tokens.account_id) ||
    (typeof authClaim.chatgpt_account_id === "string" && authClaim.chatgpt_account_id) ||
    null;
  return {
    accessToken: typeof tokens.access_token === "string" && tokens.access_token ? tokens.access_token : null,
    accountId,
    apiKey: typeof j.OPENAI_API_KEY === "string" && j.OPENAI_API_KEY ? j.OPENAI_API_KEY : null,
    email: typeof claims.email === "string" ? claims.email : null,
    planType: typeof authClaim.chatgpt_plan_type === "string" ? authClaim.chatgpt_plan_type : null,
  };
}

function codexAuthStatus(ctx: CoreContext): ProviderStatus["auth"] {
  const a = readCodexAuth(ctx);
  if (a && (a.accessToken || a.apiKey)) {
    const plan = a.accessToken ? codexPlanLabel(a.planType) : "API-Key";
    return { status: "authenticated", ...(a.email ? { account: a.email } : {}), ...(plan ? { plan } : {}) };
  }
  if (process.env.OPENAI_API_KEY) return { status: "authenticated", plan: "API-Key" };
  return { status: "unauthenticated" };
}

/* ------------------------------------------------------------------ */
/* Latest published versions                                           */
/* ------------------------------------------------------------------ */

const latestCache = new Map<ProviderId, { at: number; version: string | null }>();
const LATEST_TTL = 60 * 60 * 1000;

export function codexArchTriple(): string {
  return process.arch === "arm64" ? "aarch64-pc-windows-msvc" : "x86_64-pc-windows-msvc";
}

export function claudePlatformKey(): string {
  return process.arch === "arm64" ? "win32-arm64" : "win32-x64";
}

export async function fetchClaudeLatest(ctx: CoreContext): Promise<string> {
  const res = await fetchWithTimeout(ctx, `${CLAUDE_RELEASES}/stable`, {}, 8000);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const v = parseVersion((await res.text()).trim());
  if (!v) throw new Error("Unerwartete Versionsangabe");
  return v;
}

export interface CodexRelease {
  version: string;
  assets: { name: string; digest?: string; browser_download_url: string }[];
}

export async function fetchCodexRelease(ctx: CoreContext): Promise<CodexRelease> {
  const res = await fetchWithTimeout(ctx, CODEX_CHANNEL, { headers: { Accept: "application/json" } }, 8000);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const j = (await res.json()) as { tag_name?: string; assets?: CodexRelease["assets"] };
  const v = parseVersion(j.tag_name ?? "");
  if (!v || !Array.isArray(j.assets)) throw new Error("Unerwartete Release-Angaben");
  return { version: v, assets: j.assets };
}

export async function latestVersion(ctx: CoreContext, id: ProviderId, force = false): Promise<string | null> {
  const c = latestCache.get(id);
  if (!force && c && Date.now() - c.at < (c.version ? LATEST_TTL : 5 * 60 * 1000)) return c.version;
  let version: string | null = null;
  try {
    version = id === "claude" ? await fetchClaudeLatest(ctx) : (await fetchCodexRelease(ctx)).version;
  } catch {
    version = c?.version ?? null;
  }
  latestCache.set(id, { at: Date.now(), version });
  return version;
}

/* ------------------------------------------------------------------ */
/* Status                                                              */
/* ------------------------------------------------------------------ */

export async function providerStatus(ctx: CoreContext, id: ProviderId): Promise<ProviderStatus> {
  const settings = ctx.getSettings().providers[id];
  const [resolved, latest] = await Promise.all([resolveBinary(ctx, id), latestVersion(ctx, id)]);
  const version = resolved ? await probeVersion(ctx, id, resolved.path).catch(() => null) : null;
  const auth = id === "claude" ? claudeAuth() : codexAuthStatus(ctx);
  let message: string | undefined;
  if (!resolved && settings.binaryPath.trim()) message = `Der eingestellte Pfad existiert nicht: ${settings.binaryPath}`;
  else if (!resolved) message = `${PROVIDER_LABELS[id]} wurde nicht gefunden.`;
  else if (!version) message = `${PROVIDER_LABELS[id]} wurde gefunden, startet aber nicht richtig.`;
  return {
    id,
    label: PROVIDER_LABELS[id],
    enabled: settings.enabled,
    installed: !!resolved,
    binaryPath: resolved?.path ?? null,
    source: resolved?.source ?? null,
    version,
    latestVersion: latest,
    updateAvailable: !!(version && latest && compareVersions(latest, version) > 0),
    auth,
    ...(message ? { message } : {}),
    checkedAt: Date.now(),
  };
}

export async function allProviderStatus(ctx: CoreContext): Promise<ProviderStatus[]> {
  return Promise.all([...(["claude", "codex"] as const).map((id) => providerStatus(ctx, id)), localStatus(ctx)]);
}

/* ------------------------------------------------------------------ */
/* Login                                                               */
/* ------------------------------------------------------------------ */

/** Opens a new console window running the CLI so the user can sign in. */
export async function openLogin(ctx: CoreContext, id: ProviderId): Promise<void> {
  const resolved = await resolveBinary(ctx, id);
  if (!resolved) throw new Error(`${PROVIDER_LABELS[id]} wurde nicht gefunden.`);
  if (process.platform !== "win32") throw new Error("Nur unter Windows unterstützt.");
  const title = id === "claude" ? "Claude Code Login" : "Codex Login";
  const inner = id === "claude" ? `""${resolved.path}""` : `""${resolved.path}" login"`;
  const comspec = process.env.ComSpec || "C:\\Windows\\System32\\cmd.exe";
  const child = spawn(comspec, ["/d", "/c", `start "${title}" cmd /k ${inner}`], {
    env: cliEnv(ctx, id),
    cwd: os.homedir(),
    detached: true,
    stdio: "ignore",
    windowsVerbatimArguments: true,
  });
  child.on("error", () => undefined);
  child.unref();
}
