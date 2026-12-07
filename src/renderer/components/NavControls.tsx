// Start of every top bar: fold the sidebar, then back / forward through the visited views.
import { ArrowLeftIcon, ArrowRightIcon, PanelLeftIcon } from "lucide-react";
import { goBack, goForward, toggleSidebar, useNarrow, useView } from "../lib/view";
import { Button } from "./db/button";
import { Hint } from "./Hint";

export function NavControls() {
  const narrow = useNarrow();
  const collapsed = useView((v) => v.sidebarCollapsed);
  const canBack = useView((v) => v.histBack > 0);
  const canForward = useView((v) => v.histForward > 0);
  const hidden = narrow || collapsed;
  return (
    <div className="flex shrink-0 items-center gap-0.5">
      <Hint label={`${hidden ? "Seitenleiste einblenden" : "Seitenleiste ausblenden"} (Strg+B)`}>
        <Button size="icon-sm" variant="ghost-muted" aria-label={hidden ? "Seitenleiste einblenden" : "Seitenleiste ausblenden"} onClick={toggleSidebar}>
          <PanelLeftIcon />
        </Button>
      </Hint>
      <Hint label="Zurück (Alt+←)">
        <Button size="icon-sm" variant="ghost-muted" aria-label="Zurück" disabled={!canBack} onClick={goBack}>
          <ArrowLeftIcon />
        </Button>
      </Hint>
      <Hint label="Vorwärts (Alt+→)">
        <Button size="icon-sm" variant="ghost-muted" aria-label="Vorwärts" disabled={!canForward} onClick={goForward}>
          <ArrowRightIcon />
        </Button>
      </Hint>
    </div>
  );
}
