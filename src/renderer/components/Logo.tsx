import { useId } from "react";

/** Brand mark: stacked cards (notes that pile up and get sorted). Drawn in currentColor, so it is
 *  black in light mode and white in dark mode. Each card is cut out behind the one in front of it,
 *  so the lighter back cards never show through: only the stack is visible. */
export function AppLogo({ size = 22, className }: { size?: number; className?: string }) {
  const id = useId();
  const front = { x: 6, y: 14.5, width: 20, height: 11.5, rx: 2.8 };
  const mid = { x: 7.75, y: 9.5, width: 16.5, height: 12, rx: 2.4 };
  const back = { x: 9.5, y: 5, width: 13, height: 12, rx: 2.2 };
  // The cut-out is the next card grown by the gap, so a thin line separates the cards.
  const gap = 0.9;
  const grow = (r: typeof front) => ({ x: r.x - gap, y: r.y - gap, width: r.width + 2 * gap, height: r.height + 2 * gap, rx: r.rx + gap });
  return (
    <svg width={size} height={size} viewBox="5 4.5 22 22" aria-hidden="true" className={`shrink-0 text-foreground ${className ?? ""}`}>
      <defs>
        <mask id={`${id}m`} maskUnits="userSpaceOnUse">
          <rect x="0" y="0" width="32" height="32" fill="#fff" />
          <rect {...grow(front)} fill="#000" />
        </mask>
        <mask id={`${id}b`} maskUnits="userSpaceOnUse">
          <rect x="0" y="0" width="32" height="32" fill="#fff" />
          <rect {...grow(mid)} fill="#000" />
        </mask>
      </defs>
      <rect {...back} fill="currentColor" fillOpacity=".38" mask={`url(#${id}b)`} />
      <rect {...mid} fill="currentColor" fillOpacity=".65" mask={`url(#${id}m)`} />
      <rect {...front} fill="currentColor" />
    </svg>
  );
}
