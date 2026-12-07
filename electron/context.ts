// Shared dependencies for the Electron-free core modules (providers, cliManager, ai, usage).
import type { Settings } from "../src/shared/api";

export interface CoreContext {
  /** <userData>/tools */
  toolsDir: string;
  getSettings(): Settings;
  /** Electron's net.fetch in the app (system proxy), global fetch in tests. */
  fetch: typeof fetch;
}

export async function fetchWithTimeout(ctx: CoreContext, url: string, init: RequestInit = {}, timeoutMs = 10_000): Promise<Response> {
  return ctx.fetch(url, { redirect: "follow", ...init, signal: AbortSignal.timeout(timeoutMs) });
}
