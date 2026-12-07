// Regenerates electron/usageRatesSnapshot.json: the Anthropic + OpenAI price entries of LiteLLM's
// model_prices_and_context_window.json (the table DevBench prices usage with), pricing fields only.
//   node scripts/make-usage-rates.mjs                 -> fetch from GitHub
//   node scripts/make-usage-rates.mjs <file.json>     -> LiteLLM document or DevBench usage-model-rates.json
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const URL = "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";

let document;
let fetchedAtMs = Date.now();
if (process.argv[2]) {
  const raw = JSON.parse(readFileSync(process.argv[2], "utf8"));
  if (raw && typeof raw.document === "object") {
    document = raw.document;
    fetchedAtMs = raw.fetchedAtMs ?? fetchedAtMs;
  } else document = raw;
} else {
  const res = await fetch(URL);
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  document = await res.json();
}

const out = {};
for (const [key, value] of Object.entries(document)) {
  if (typeof value !== "object" || value === null) continue;
  const provider = value.litellm_provider;
  if (!(provider === "anthropic" || provider === "openai" || key.startsWith("anthropic/") || key.startsWith("openai/"))) continue;
  const entry = {};
  for (const [field, v] of Object.entries(value)) {
    if (/cost_per_token|token_cost/.test(field) && typeof v === "number") entry[field] = v;
    else if (field === "provider_specific_entry" && typeof v === "object" && v !== null) entry[field] = v;
  }
  if (Object.keys(entry).length > 0) out[key] = entry;
}
const target = path.join(root, "electron/usageRatesSnapshot.json");
writeFileSync(target, JSON.stringify({ source: URL, fetchedAt: new Date(fetchedAtMs).toISOString(), document: out }) + "\n");
console.log(`[make-usage-rates] ${Object.keys(out).length} models -> ${path.relative(root, target)}`);
