import type { ReactNode } from "react";

// Minimal stand-in for gt-react: strings are passed through untranslated,
// `{name}` placeholders are interpolated from the options object.
type GtOptions = Record<string, unknown> & { $context?: string };

export function translate(text: string, options?: GtOptions): string {
  if (!options) return text;
  return text.replace(/\{(\w+)\}/g, (match, key: string) =>
    key in options ? String(options[key]) : match,
  );
}

export function useGT() {
  return translate;
}

export function msg(text: string, options?: GtOptions): string {
  return translate(text, options);
}

export function T({ children }: { children?: ReactNode; context?: string; id?: string }) {
  return <>{children}</>;
}
