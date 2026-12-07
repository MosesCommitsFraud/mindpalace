import { useEffect, useState } from "react";
import type { WindowState } from "../../shared/api";
import { cn } from "../lib/cn";

/*
 * Caption buttons of the frameless window on Windows/Linux, 1:1 with DevBench's windowChrome.ts:
 * a 40px strip at the top right with three 46px buttons in Segoe Fluent Icons, hover tint and a red
 * close button. macOS keeps its native traffic lights.
 */

const GLYPHS = {
  minimize: "",
  maximize: "",
  restore: "",
  close: "",
} as const;

export const hasCustomChrome = window.mindpalace.window.platform !== "darwin";

/** Sets html.custom-chrome / html.maximized so the layout leaves room for the buttons. */
export function useWindowChrome(): WindowState {
  const [state, setState] = useState<WindowState>({ maximized: false, fullscreen: false });
  useEffect(() => {
    if (!hasCustomChrome) return;
    void window.mindpalace.window.getState().then(setState);
    return window.mindpalace.window.onState(setState);
  }, []);
  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("custom-chrome", hasCustomChrome && !state.fullscreen);
    root.classList.toggle("maximized", state.maximized);
  }, [state]);
  return state;
}

const BTN =
  "flex h-full w-[46px] cursor-default items-center justify-center text-foreground/85 outline-none hover:bg-[rgb(128_128_128/18%)] active:bg-[rgb(128_128_128/28%)]";

export function WindowControls() {
  const state = useWindowChrome();
  if (!hasCustomChrome || state.fullscreen) return null;
  const control = (a: "minimize" | "toggle-maximize" | "close") => void window.mindpalace.window.control(a);
  return (
    <div
      role="toolbar"
      aria-label="Fenster"
      className="fixed top-0 right-0 z-[2147483647] flex h-10 select-none [-webkit-app-region:no-drag]"
      style={{ fontFamily: '"Segoe Fluent Icons", "Segoe MDL2 Assets", sans-serif', fontSize: 10 }}
    >
      <button type="button" tabIndex={-1} title="Minimieren" aria-label="Minimieren" className={BTN} onClick={() => control("minimize")}>
        {GLYPHS.minimize}
      </button>
      <button
        type="button"
        tabIndex={-1}
        title={state.maximized ? "Wiederherstellen" : "Maximieren"}
        aria-label={state.maximized ? "Wiederherstellen" : "Maximieren"}
        className={BTN}
        onClick={() => control("toggle-maximize")}
      >
        {state.maximized ? GLYPHS.restore : GLYPHS.maximize}
      </button>
      <button
        type="button"
        tabIndex={-1}
        title="Schließen"
        aria-label="Schließen"
        className={cn(BTN, "hover:bg-[#c42b1c] hover:text-white active:bg-[#b3261a] active:text-white")}
        onClick={() => control("close")}
      >
        {GLYPHS.close}
      </button>
    </div>
  );
}
