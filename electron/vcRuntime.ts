// The built-in dictation engine (transcribe.cpp / ggml DLLs) links against the Microsoft Visual C++
// 2015-2022 runtime (MSVCP140, VCRUNTIME140, VCRUNTIME140_1). Electron does not ship it, so a fresh
// Windows without it cannot load transcribe.dll. The NSIS installer (build/installer.nsh) installs it;
// this module is the in-app check and repair for older installs and dev setups.
// No Electron imports: main.ts passes in what it needs.
import { spawn } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";

export const VC_REDIST_URL = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
const DLLS = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/** True on Windows when one of the runtime DLLs is neither in System32 nor next to transcribe.dll. */
export function vcRuntimeMissing(libraryDir?: string | null): boolean {
  if (process.platform !== "win32") return false;
  const sys = path.join(process.env.SystemRoot || "C:\\Windows", "System32");
  return DLLS.some((dll) => !existsSync(path.join(sys, dll)) && !(libraryDir && existsSync(path.join(libraryDir, dll))));
}

/** vc_redist exit codes that mean "installed": ok, reboot required, newer version already present. */
const OK_CODES = new Set([0, 1638, 3010]);

/** Downloads vc_redist.x64.exe and runs it (Windows shows the UAC prompt and a small progress window). */
export async function installVcRuntime(opts: { tempDir: string; fetch: typeof fetch }): Promise<{ ok: true } | { ok: false; error: string }> {
  if (process.platform !== "win32") return { ok: true };
  const file = path.join(opts.tempDir, "mindpalace-vc_redist.x64.exe");
  try {
    const res = await opts.fetch(VC_REDIST_URL, { redirect: "follow" });
    if (!res.ok) return { ok: false, error: `Download fehlgeschlagen (HTTP ${res.status}).` };
    writeFileSync(file, Buffer.from(await res.arrayBuffer()));
  } catch (e) {
    return { ok: false, error: `Microsoft-Server nicht erreichbar: ${(e as Error).message}` };
  }
  const code = await new Promise<number>((resolve) => {
    const p = spawn(file, ["/install", "/passive", "/norestart"], { windowsHide: false });
    p.on("error", () => resolve(-1));
    p.on("exit", (c) => resolve(c ?? -1));
  });
  if (OK_CODES.has(code)) return { ok: true };
  if (code === 1602) return { ok: false, error: "Installation abgebrochen." };
  return { ok: false, error: `Installation fehlgeschlagen (Code ${code}).` };
}
