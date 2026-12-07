export function relativeTime(ts: number): string {
  const m = Math.round((Date.now() - ts) / 60000);
  if (m < 1) return "gerade eben";
  if (m < 60) return `vor ${m} Min.`;
  const h = Math.round(m / 60);
  if (h < 24) return `vor ${h} Std.`;
  return `vor ${Math.round(h / 24)} T.`;
}

export function resetIn(iso: string | null): string {
  if (!iso) return "";
  const diff = new Date(iso).getTime() - Date.now();
  if (diff <= 0) return "jetzt";
  const m = Math.round(diff / 60000);
  if (m < 60) return `in ${m} Min.`;
  const h = Math.floor(m / 60);
  if (h < 24) return `in ${h} Std. ${m % 60} Min.`;
  return `in ${Math.floor(h / 24)} T. ${h % 24} Std.`;
}
