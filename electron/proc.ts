// Child-process helpers: run CLIs without a shell, handle .cmd shims, kill process trees on timeout.
import { spawn, execFile, type ChildProcess, type SpawnOptions } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { cmdEscapeArg, parseCmdShimTarget } from "./helpers";

export interface RunOptions {
  input?: string;
  cwd?: string;
  env?: NodeJS.ProcessEnv;
  timeoutMs: number;
  maxOutputBytes?: number;
}

export interface RunResult {
  code: number | null;
  stdout: string;
  stderr: string;
  timedOut: boolean;
  /** Spawn error (ENOENT etc.). */
  error?: string;
}

interface SpawnPlan {
  command: string;
  args: string[];
  options: SpawnOptions;
}

/** Builds how to start `bin args` without a shell. .cmd/.bat shims are resolved to their target or run via cmd.exe with safe escaping. */
export function planSpawn(bin: string, args: string[], env: NodeJS.ProcessEnv): SpawnPlan {
  const ext = path.extname(bin).toLowerCase();
  if (process.platform === "win32" && (ext === ".cmd" || ext === ".bat")) {
    try {
      const target = parseCmdShimTarget(readFileSync(bin, "utf8"));
      if (target) {
        const full = path.resolve(path.dirname(bin), target);
        if (existsSync(full)) {
          if (/\.exe$/i.test(full)) return { command: full, args, options: { env } };
          // .js entry: run it with our own runtime (Electron as Node, or Node itself)
          return {
            command: process.execPath,
            args: [full, ...args],
            options: { env: { ...env, ELECTRON_RUN_AS_NODE: "1" } },
          };
        }
      }
    } catch {
      /* fall back to cmd.exe */
    }
    const comspec = process.env.ComSpec || "C:\\Windows\\System32\\cmd.exe";
    const line = [cmdEscapeArg(bin, false), ...args.map((a) => cmdEscapeArg(a, true))].join(" ");
    return {
      command: comspec,
      args: ["/d", "/s", "/c", `"${line}"`],
      options: { env, windowsVerbatimArguments: true },
    };
  }
  return { command: bin, args, options: { env } };
}

export function killTree(pid: number | undefined): void {
  if (!pid) return;
  if (process.platform === "win32") {
    try {
      const k = spawn("taskkill", ["/pid", String(pid), "/T", "/F"], { windowsHide: true, stdio: "ignore" });
      k.on("error", () => undefined);
    } catch {
      /* ignore */
    }
  } else {
    try {
      process.kill(-pid, "SIGKILL");
    } catch {
      try {
        process.kill(pid, "SIGKILL");
      } catch {
        /* ignore */
      }
    }
  }
}

export function runProcess(bin: string, args: string[], opts: RunOptions): Promise<RunResult> {
  const env = opts.env ?? process.env;
  const plan = planSpawn(bin, args, env);
  const max = opts.maxOutputBytes ?? 16 * 1024 * 1024;
  return new Promise((resolve) => {
    let child: ChildProcess;
    try {
      child = spawn(plan.command, plan.args, {
        ...plan.options,
        cwd: opts.cwd,
        shell: false,
        windowsHide: true,
        detached: process.platform !== "win32",
        stdio: ["pipe", "pipe", "pipe"],
      });
    } catch (e) {
      resolve({ code: null, stdout: "", stderr: "", timedOut: false, error: (e as Error).message });
      return;
    }
    const out: Buffer[] = [];
    const err: Buffer[] = [];
    let outLen = 0;
    let errLen = 0;
    let timedOut = false;
    let settled = false;
    const finish = (r: Omit<RunResult, "stdout" | "stderr">) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve({ ...r, stdout: Buffer.concat(out).toString("utf8"), stderr: Buffer.concat(err).toString("utf8") });
    };
    const timer = setTimeout(() => {
      timedOut = true;
      killTree(child.pid);
      // in case close never fires
      setTimeout(() => finish({ code: null, timedOut: true }), 3000);
    }, opts.timeoutMs);
    child.stdout?.on("data", (d: Buffer) => {
      if (outLen < max) {
        out.push(d);
        outLen += d.length;
      }
    });
    child.stderr?.on("data", (d: Buffer) => {
      if (errLen < max) {
        err.push(d);
        errLen += d.length;
      }
    });
    child.on("error", (e) => finish({ code: null, timedOut, error: e.message }));
    child.on("close", (code) => finish({ code, timedOut }));
    child.stdin?.on("error", () => undefined); // EPIPE when the CLI exits early
    if (opts.input !== undefined) child.stdin?.end(opts.input, "utf8");
    else child.stdin?.end();
  });
}

/** `where <name>` on Windows / `which` elsewhere. Returns all matches. */
export function whichAll(name: string, timeoutMs = 4000): Promise<string[]> {
  return new Promise((resolve) => {
    const cmd = process.platform === "win32" ? "where.exe" : "which";
    const args = process.platform === "win32" ? [name] : ["-a", name];
    execFile(cmd, args, { timeout: timeoutMs, windowsHide: true }, (err, stdout) => {
      if (err && !stdout) return resolve([]);
      resolve(
        String(stdout)
          .split(/\r?\n/)
          .map((l) => l.trim())
          .filter(Boolean),
      );
    });
  });
}
