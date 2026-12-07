// Brand icon key for a local model, found without a mapping table (port of Talos src/model_icons.py).
// Order: the model name (and an "org/" prefix) → the served path vLLM reports as `root` → the Hugging Face
// organisation behind it → the endpoint's host for hosted APIs. A key counts when the one-colour LobeHub
// icon set has it (src/renderer/public/model-icons/index.json, written by scripts/copy-model-icons.mjs).
// Pure, no imports, so main, renderer and tests share it.

/** Alphabetic word stems of a model name or path: "/models/Qwen4-35B-A3B-NVFP4" → qwen, nvfp. */
export function nameKeys(text: string): string[] {
  const base = (text ?? "").trim().replace(/\/+$/, "").split("/").pop()!.toLowerCase();
  const out: string[] = [];
  for (const token of base.split(/[^a-z0-9]+/)) {
    const stem = /^[a-z]+/.exec(token)?.[0];
    if (stem && stem.length >= 2 && !out.includes(stem)) out.push(stem);
  }
  return out;
}

/** "deepseek-ai" → deepseek-ai, deepseekai, deepseek; "meta-llama" → meta-llama, metallama, meta. */
export function orgKeys(org: string): string[] {
  const o = (org ?? "").trim().toLowerCase();
  if (!o) return [];
  const out = [o, o.replace(/[-_]/g, "")];
  for (const suffix of ["-ai", "ai", "-org", "-labs", "labs", "-inc", "-research"]) {
    if (o.endsWith(suffix) && o.length > suffix.length + 1) out.push(o.slice(0, -suffix.length).replace(/[-_]+$/, ""));
  }
  out.push(o.split(/[-_.]/)[0]);
  return [...new Set(out.filter(Boolean))];
}

/** "https://api.anthropic.com/v1" → anthropic. Self-hosted endpoints (IPs, single labels) have no brand in their host. */
export function hostKeys(baseUrl: string): string[] {
  let host = "";
  try {
    host = new URL(baseUrl).hostname.toLowerCase();
  } catch {
    return [];
  }
  const parts = host.split(".").filter(Boolean);
  if (parts.length < 2 || /^\d+$/.test(parts[parts.length - 1])) return [];
  return [parts[parts.length - 2]];
}

/** An "org/model" id (OpenRouter style) carries its publisher. */
export function modelOrgPrefix(model: string): string {
  return model.includes("/") && !model.startsWith("/") ? model.split("/")[0] : "";
}

/** The keys to try without the network: model name, its org prefix, vLLM's root path. */
export function localIconKey(available: ReadonlySet<string>, info: { model: string; root?: string | null }): string | null {
  for (const k of [...nameKeys(info.model), ...orgKeys(modelOrgPrefix(info.model)), ...(info.root ? nameKeys(info.root) : [])]) {
    if (available.has(k)) return k;
  }
  return null;
}

export function pickIconKey(
  available: ReadonlySet<string>,
  info: { model: string; root?: string | null; org?: string | null; baseUrl?: string },
): string | null {
  const local = localIconKey(available, info);
  if (local) return local;
  for (const k of [...(info.org ? orgKeys(info.org) : []), ...(info.baseUrl ? hostKeys(info.baseUrl) : [])]) {
    if (available.has(k)) return k;
  }
  return null;
}

/** "qwen" → "Qwen", "deepseek" → "DeepSeek" for the settings hint; plain capitalisation otherwise. */
export function iconKeyLabel(key: string): string {
  const known: Record<string, string> = { deepseek: "DeepSeek", openai: "OpenAI", lmstudio: "LM Studio", huggingface: "Hugging Face", meta: "Meta", zhipu: "Zhipu", chatglm: "ChatGLM", ollama: "Ollama", nvidia: "NVIDIA", ibm: "IBM", xai: "xAI" };
  return known[key] ?? key.charAt(0).toUpperCase() + key.slice(1);
}
