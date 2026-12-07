// Minimal stand-in for the parts of gt-i18n that DevBench's usageFormatCopy.ts uses.
// msg() formats an ICU-style message ({name} and {n, plural, one {...} other {...}}) right away;
// a resolver (MFunctionType) receives that formatted string and may translate it. mFallback = identity.

export type MFunctionType = (message: string) => string;

export const mFallback: MFunctionType = (message) => message;

function findClose(text: string, open: number): number {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === "{") depth++;
    else if (text[i] === "}" && --depth === 0) return i;
  }
  return -1;
}

function formatPlural(body: string, count: number, vars: Record<string, unknown>): string {
  // body: "one {...} other {...}" (also =0 {...})
  const forms = new Map<string, string>();
  let i = 0;
  while (i < body.length) {
    const open = body.indexOf("{", i);
    if (open === -1) break;
    const key = body.slice(i, open).trim();
    const close = findClose(body, open);
    if (close === -1) break;
    forms.set(key, body.slice(open + 1, close));
    i = close + 1;
  }
  const rule = new Intl.PluralRules("en-US").select(count);
  const chosen = forms.get(`=${count}`) ?? forms.get(rule) ?? forms.get("other") ?? "";
  return msg(chosen.replace(/#/g, String(count)), vars);
}

export function msg(template: string, vars: Record<string, unknown> = {}): string {
  let out = "";
  let i = 0;
  while (i < template.length) {
    const open = template.indexOf("{", i);
    if (open === -1) {
      out += template.slice(i);
      break;
    }
    out += template.slice(i, open);
    const close = findClose(template, open);
    if (close === -1) {
      out += template.slice(open);
      break;
    }
    const inner = template.slice(open + 1, close);
    const plural = /^\s*(\w+)\s*,\s*plural\s*,([\s\S]*)$/.exec(inner);
    if (plural) out += formatPlural(plural[2]!, Number(vars[plural[1]!] ?? 0), vars);
    else out += String(vars[inner.trim()] ?? `{${inner}}`);
    i = close + 1;
  }
  return out;
}
