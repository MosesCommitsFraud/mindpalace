// Subscription usage limits (same endpoints as DevBench). Tokens are only sent to the provider, never logged.
import type { ProviderUsage } from "../src/shared/api";
import { fetchWithTimeout, type CoreContext } from "./context";
import { claudePlanLabel, codexPlanLabel, mapClaudeUsage, mapCodexUsage } from "./helpers";
import { probeVersion, readClaudeCredentials, readCodexAuth, resolveBinary } from "./providers";

const FALLBACK_CLAUDE_VERSION = "2.1.332";
let claudeUaVersion: string | null = null;

async function claudeUserAgentVersion(ctx: CoreContext): Promise<string> {
  if (claudeUaVersion) return claudeUaVersion;
  try {
    const bin = await resolveBinary(ctx, "claude");
    const v = bin ? await probeVersion(ctx, "claude", bin.path, 5000) : null;
    if (v) claudeUaVersion = v;
  } catch {
    /* fallback */
  }
  return claudeUaVersion ?? FALLBACK_CLAUDE_VERSION;
}

function failed(id: ProviderUsage["id"], message: string, plan?: string): ProviderUsage {
  return { id, available: false, reason: "failed", message, windows: [], checkedAt: Date.now(), ...(plan ? { plan } : {}) };
}

function httpError(status: number): string {
  if (status === 401 || status === 403) return `Anmeldung abgelehnt (HTTP ${status}).`;
  if (status === 429) return "Zu viele Anfragen – später erneut versuchen.";
  return `Abruf fehlgeschlagen (HTTP ${status}).`;
}

function errorText(e: unknown): string {
  const err = e as Error;
  if (err?.name === "TimeoutError" || err?.name === "AbortError") return "Zeitüberschreitung beim Abruf.";
  return "Abruf fehlgeschlagen.";
}

export async function claudeUsage(ctx: CoreContext): Promise<ProviderUsage> {
  const id = "claude" as const;
  const creds = readClaudeCredentials();
  const plan = claudePlanLabel(creds?.subscriptionType);
  if (!creds?.accessToken) {
    const message = process.env.ANTHROPIC_API_KEY ? "Mit API-Key gibt es keine Abo-Limits." : "Nicht bei Claude angemeldet.";
    return { id, available: false, reason: process.env.ANTHROPIC_API_KEY ? "unsupported" : "unauthenticated", message, windows: [], checkedAt: Date.now() };
  }
  if (creds.expiresAt && creds.expiresAt < Date.now()) {
    return { id, available: false, reason: "unauthenticated", message: "Token abgelaufen – Claude Code einmal starten", windows: [], checkedAt: Date.now(), ...(plan ? { plan } : {}) };
  }
  try {
    const res = await fetchWithTimeout(
      ctx,
      "https://api.anthropic.com/api/oauth/usage",
      {
        headers: {
          Authorization: `Bearer ${creds.accessToken}`,
          "anthropic-beta": "oauth-2025-04-20",
          "User-Agent": `claude-code/${await claudeUserAgentVersion(ctx)}`,
          Accept: "application/json",
        },
      },
      10_000,
    );
    if (res.status === 401) {
      return { id, available: false, reason: "unauthenticated", message: "Token abgelaufen – Claude Code einmal starten", windows: [], checkedAt: Date.now(), ...(plan ? { plan } : {}) };
    }
    if (!res.ok) return failed(id, httpError(res.status), plan);
    const windows = mapClaudeUsage(await res.json());
    return { id, available: true, windows, checkedAt: Date.now(), ...(plan ? { plan } : {}) };
  } catch (e) {
    return failed(id, errorText(e), plan);
  }
}

export async function codexUsage(ctx: CoreContext): Promise<ProviderUsage> {
  const id = "codex" as const;
  const auth = readCodexAuth(ctx);
  if (!auth?.accessToken) {
    if (auth?.apiKey || process.env.OPENAI_API_KEY) {
      return { id, available: false, reason: "unsupported", message: "Nutzungslimits gibt es nur bei Anmeldung mit ChatGPT.", windows: [], checkedAt: Date.now() };
    }
    return { id, available: false, reason: "unauthenticated", message: "Nicht bei Codex angemeldet.", windows: [], checkedAt: Date.now() };
  }
  const tokenPlan = codexPlanLabel(auth.planType);
  try {
    const headers: Record<string, string> = {
      Authorization: `Bearer ${auth.accessToken}`,
      "OpenAI-Beta": "codex-1",
      Originator: "Codex Desktop",
      Accept: "application/json",
    };
    if (auth.accountId) headers["Chatgpt-Account-Id"] = auth.accountId;
    const res = await fetchWithTimeout(ctx, "https://chatgpt.com/backend-api/wham/usage", { headers }, 10_000);
    if (res.status === 401) {
      return { id, available: false, reason: "unauthenticated", message: "Anmeldung abgelaufen – bitte Codex neu anmelden.", windows: [], checkedAt: Date.now(), ...(tokenPlan ? { plan: tokenPlan } : {}) };
    }
    if (!res.ok) return failed(id, httpError(res.status), tokenPlan);
    const { windows, planType } = mapCodexUsage(await res.json());
    const plan = codexPlanLabel(planType) ?? tokenPlan;
    return { id, available: true, windows, checkedAt: Date.now(), ...(plan ? { plan } : {}) };
  } catch (e) {
    return failed(id, errorText(e), tokenPlan);
  }
}

export async function allUsage(ctx: CoreContext): Promise<ProviderUsage[]> {
  return Promise.all([claudeUsage(ctx), codexUsage(ctx)]);
}
