import type { AiTask, ProviderId } from "../../shared/api";
import { PROVIDER_LABEL } from "../lib/providers";
import { useStore } from "../lib/store";
import { ProviderIcon } from "./ProviderIcon";
import { PROVIDER_MODELS } from "./providers/modelPreferences";

/** Mark of the AI provider that is currently selected (Claude, ChatGPT/Codex or the local model). */
export function AiIcon({ size = 16, className }: { size?: number; className?: string }) {
  const id = useStore((s) => s.settings?.activeProvider ?? "claude");
  return <ProviderIcon id={id} size={size} className={className} />;
}

/** Short name of the active AI ("Claude", "Codex") for button labels such as "Mit Claude zusammenfassen". */
export function useAiName(): string {
  return useStore((s) => {
    const id: ProviderId = s.settings?.activeProvider ?? "claude";
    return id === "claude" ? "Claude" : (PROVIDER_LABEL[id] ?? id);
  });
}

/** Readable name of the model the active provider uses for `task`, e.g. "Claude Sonnet". */
export function useAiModelLabel(task: AiTask): string {
  return useStore((s) => {
    const id: ProviderId = s.settings?.activeProvider ?? "claude";
    const ps = s.settings?.providers[id];
    if (!ps) return PROVIDER_LABEL[id] ?? id;
    const quick = task === "formulate" || task === "steps";
    const value = quick ? ps.modelQuick : ps.modelDefault;
    const known = (PROVIDER_MODELS as Partial<Record<ProviderId, ReadonlyArray<{ value: string; name: string }>>>)[id]?.find((m) => m.value === value);
    if (known && known.value) return known.name;
    if (value) return value;
    return PROVIDER_LABEL[id] ?? id;
  });
}
