// Runs Claude Code / Codex headless with a JSON schema; prompt via stdin, no shell, empty temp cwd.
import { randomUUID } from "node:crypto";
import { promises as fsp } from "node:fs";
import os from "node:os";
import path from "node:path";
import type { AiRequest, AiResult, ProviderId } from "../src/shared/api";
import type { CoreContext } from "./context";
import { claudeInvocation, codexModelFromOutput, effortFor, extractJson, fallbackFor, fallbackRequest, parseClaudeOutput, pickModel, providerLabel, tailText } from "./helpers";
import { runLocal } from "./localModel";
import { runProcess } from "./proc";
import { cliEnv, resolveBinary } from "./providers";

export const AI_TIMEOUT_MS = 120_000;

export function claudeArgs(schemaJson: string, model: string, effort: string, settingsJson = ""): string[] {
  const args = [
    "-p",
    "--output-format",
    "json",
    "--json-schema",
    schemaJson,
    "--no-session-persistence",
    "--strict-mcp-config",
    "--setting-sources",
    "",
    "--tools",
    "",
  ];
  if (model) args.push("--model", model);
  if (effort) args.push("--effort", effort);
  // Fast mode / Ultracode / thinking switch, as DevBench passes them (claude --settings JSON).
  if (settingsJson) args.push("--settings", settingsJson);
  return args;
}

export function codexArgs(schemaFile: string, lastMessageFile: string, cwd: string, model: string, effort: string, fast = false): string[] {
  const args = [
    "exec",
    "--skip-git-repo-check",
    "--ephemeral",
    "--sandbox",
    "read-only",
    "--color",
    "never",
    "--cd",
    cwd,
    "--output-schema",
    schemaFile,
    "-o",
    lastMessageFile,
  ];
  if (effort) args.push("-c", `model_reasoning_effort="${effort.replace(/[^a-z_-]/gi, "")}"`);
  if (fast) args.push("-c", 'service_tier="fast"');
  if (model) args.push("-m", model);
  args.push("-");
  return args;
}

async function aiWorkDir(): Promise<string> {
  const dir = path.join(os.tmpdir(), "mindpalace-ai");
  await fsp.mkdir(dir, { recursive: true });
  return dir;
}

function failureMessage(label: string, r: { timedOut: boolean; error?: string; stderr: string; stdout: string; code: number | null }): string {
  if (r.timedOut) return `${label} hat nicht innerhalb von ${AI_TIMEOUT_MS / 1000} Sekunden geantwortet.`;
  if (r.error) return `${label} konnte nicht gestartet werden: ${r.error}`;
  const detail = tailText(r.stderr) || tailText(r.stdout);
  if (/not logged in|login|unauthori[sz]ed|401|invalid api key|authentication/i.test(detail)) {
    return `${label} ist nicht angemeldet. Bitte in den Einstellungen anmelden.\n${detail}`;
  }
  return `${label} ist fehlgeschlagen (Exit-Code ${r.code ?? "?"})${detail ? `: ${detail}` : "."}`;
}

/** Chat composer model choice; only plain model ids reach the CLI arguments. */
export function modelOverride(req: AiRequest): string | undefined {
  if (typeof req.model !== "string") return undefined;
  return req.model.replace(/[^\w.:/@-]/g, "").slice(0, 120);
}

async function runClaude(ctx: CoreContext, bin: string, req: AiRequest): Promise<AiResult> {
  const picked = pickModel(req.task, ctx.getSettings().providers.claude);
  const inv = claudeInvocation(req, modelOverride(req) ?? picked.model, picked.effort);
  const model = inv.model;
  const started = Date.now();
  const r = await runProcess(bin, claudeArgs(JSON.stringify(req.schema), model, inv.effort, inv.settings), {
    input: inv.promptPrefix + req.prompt,
    cwd: await aiWorkDir(),
    env: cliEnv(ctx, "claude"),
    timeoutMs: AI_TIMEOUT_MS,
  });
  const durationMs = Date.now() - started;
  if (r.timedOut || r.error) return { ok: false, provider: "claude", error: failureMessage("Claude Code", r) };
  const parsed = parseClaudeOutput(r.stdout);
  if (parsed.ok) {
    return {
      ok: true,
      provider: "claude",
      data: parsed.data,
      model: parsed.model ?? (model || null),
      durationMs,
      ...(parsed.costUsd !== undefined ? { costUsd: parsed.costUsd } : {}),
    };
  }
  // A JSON envelope with is_error carries the more useful message; otherwise report stderr.
  if (r.stdout.trim() && !parsed.error.startsWith("Claude Code lieferte keine")) return { ok: false, provider: "claude", error: parsed.error };
  return { ok: false, provider: "claude", error: failureMessage("Claude Code", r) };
}

async function runCodex(ctx: CoreContext, bin: string, req: AiRequest): Promise<AiResult> {
  const picked = pickModel(req.task, ctx.getSettings().providers.codex);
  const model = modelOverride(req) ?? picked.model;
  const effort = effortFor("codex", req.effort) || picked.effort;
  const io = path.join(os.tmpdir(), "mindpalace-ai-io", randomUUID());
  await fsp.mkdir(io, { recursive: true });
  const schemaFile = path.join(io, "schema.json");
  const outFile = path.join(io, "last-message.txt");
  try {
    await fsp.writeFile(schemaFile, JSON.stringify(req.schema), "utf8");
    const cwd = await aiWorkDir();
    const started = Date.now();
    const r = await runProcess(bin, codexArgs(schemaFile, outFile, cwd, model, effort, !!req.fastMode), {
      input: req.prompt,
      cwd,
      env: cliEnv(ctx, "codex"),
      timeoutMs: AI_TIMEOUT_MS,
    });
    const durationMs = Date.now() - started;
    if (r.timedOut || r.error) return { ok: false, provider: "codex", error: failureMessage("Codex", r) };
    let last = "";
    try {
      last = await fsp.readFile(outFile, "utf8");
    } catch {
      /* missing on failure */
    }
    if (r.code !== 0 || !last.trim()) return { ok: false, provider: "codex", error: failureMessage("Codex", r) };
    try {
      const data = extractJson(last);
      const usedModel = codexModelFromOutput(`${r.stderr}\n${r.stdout}`) ?? (model || null);
      return { ok: true, provider: "codex", data, model: usedModel, durationMs };
    } catch {
      return { ok: false, provider: "codex", error: "Codex lieferte kein gültiges JSON." };
    }
  } finally {
    await fsp.rm(io, { recursive: true, force: true }).catch(() => undefined);
  }
}

async function runOn(ctx: CoreContext, provider: ProviderId, req: AiRequest): Promise<AiResult> {
  const settings = ctx.getSettings();
  const label = providerLabel(settings, provider);
  try {
    if (!settings.providers[provider].enabled) return { ok: false, provider, error: `${label} ist in den Einstellungen deaktiviert.` };
    if (provider === "local") return await runLocal(ctx, req);
    const resolved = await resolveBinary(ctx, provider);
    if (!resolved) return { ok: false, provider, error: `${label} wurde nicht gefunden. Bitte in den Einstellungen installieren.` };
    return provider === "claude" ? await runClaude(ctx, resolved.path, req) : await runCodex(ctx, resolved.path, req);
  } catch (e) {
    return { ok: false, provider, error: `${label}: ${(e as Error)?.message ?? String(e)}` };
  }
}

export async function runAi(ctx: CoreContext, req: AiRequest): Promise<AiResult> {
  const settings = ctx.getSettings();
  const provider: ProviderId =
    req?.provider === "codex" || req?.provider === "claude" || req?.provider === "local" ? req.provider : settings.activeProvider;
  if (!req || typeof req.prompt !== "string" || !req.prompt.trim()) return { ok: false, provider, error: "Leerer Prompt." };
  if (!req.schema || typeof req.schema !== "object") return { ok: false, provider, error: "Kein JSON-Schema angegeben." };
  const first = await runOn(ctx, provider, req);
  if (first.ok) return first;
  const fb = fallbackFor(ctx.getSettings(), provider);
  if (!fb) return first;
  console.warn(`[ai] ${provider} failed, falling back to ${fb}: ${first.error}`);
  const second = await runOn(ctx, fb, fallbackRequest(req, fb, ctx.getSettings().fallbackModel));
  if (second.ok) return { ...second, fallbackFrom: provider, fallbackReason: first.error };
  return { ok: false, provider, error: `${first.error}

Ausweichen auf ${providerLabel(settings, fb)} ist ebenfalls fehlgeschlagen: ${second.error}` };
}
