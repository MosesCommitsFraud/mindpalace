// DevBench measures the native titlebar (WCO / macOS traffic lights). Mindpalace
// uses a standard Electron frame, so there is no overlay to account for.
export function useNativeTitlebarHeight(): number {
  return 0;
}
