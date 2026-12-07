// DevBench measures the native titlebar (WCO / macOS traffic lights). Mindpalace draws its own
// caption buttons (WindowControls.tsx sets html.custom-chrome), so modals that go full-bleed on
// small windows must start below that 40px title bar instead of covering the buttons.
export function useNativeTitlebarHeight(): number {
  return typeof document !== "undefined" && document.documentElement.classList.contains("custom-chrome") ? 40 : 0;
}
