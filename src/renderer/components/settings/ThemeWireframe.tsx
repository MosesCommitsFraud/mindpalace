// Theme preview in the shape of Mindpalace itself (DevBench's ThemeWireframe showed a chat layout):
// sidebar with navigation and topics, then breadcrumb, title, composer, stats row and an entry list.
import type { CSSProperties } from "react";
import { cn } from "../../lib/cn";
import type { ThemeCardPreviewColors } from "./ThemePreviewCircles";

const LINE = "rgb(127 127 127 / 0.28)";
const LINE_SOFT = "rgb(127 127 127 / 0.18)";
const BORDER = "rgb(127 127 127 / 0.22)";

/** Absolutely positioned block; numbers are percentages of the pane. */
function Box({ l, t, w, h, r, style, className, children }: { l?: number; t: number; w: number; h: number; r?: number; style?: CSSProperties; className?: string; children?: React.ReactNode }) {
  return (
    <span
      className={cn("absolute block", className)}
      style={{ left: l !== undefined ? `${l}%` : undefined, right: r !== undefined ? `${r}%` : undefined, top: `${t}%`, width: `${w}%`, height: `${h}%`, ...style }}
    >
      {children}
    </span>
  );
}

function Card({ l, t, w, h, colors, children }: { l: number; t: number; w: number; h: number; colors: ThemeCardPreviewColors; children?: React.ReactNode }) {
  return (
    <Box l={l} t={t} w={w} h={h} className="rounded-[4px]" style={{ backgroundColor: colors.surface, boxShadow: `inset 0 0 0 1px ${BORDER}` }}>
      {children}
    </Box>
  );
}

function ThemeWireframePane({ colors, clip }: { colors: ThemeCardPreviewColors; clip?: "left" | "right" | undefined }) {
  const SB = 26; // sidebar width in %
  const M = SB + 5; // main column start
  const MW = 100 - M - 5; // main column width
  return (
    <span
      className="absolute inset-0"
      style={
        clip === undefined
          ? undefined
          : {
              clipPath:
                clip === "left"
                  ? "polygon(0 0, calc(50% - 1px) 0, calc(50% - 1px) 100%, 0 100%)"
                  : "polygon(calc(50% + 1px) 0, 100% 0, 100% 100%, calc(50% + 1px) 100%)",
            }
      }
    >
      <span className="absolute inset-0" style={{ backgroundColor: colors.canvas }} />

      {/* Sidebar: logo, Suchen / Neue Notiz / Fragen, "Themen", selected row, topics, footer */}
      <span className="absolute inset-y-0 left-0" style={{ width: `${SB}%`, backgroundColor: colors.sidebar, boxShadow: `inset -1px 0 0 ${BORDER}` }} />
      <Box l={4} t={5} w={3.2} h={7} className="rounded-[2px]" style={{ backgroundColor: colors.messageAction }} />
      <Box l={9} t={7} w={11} h={3} className="rounded-full" style={{ backgroundColor: LINE }} />
      {[16, 23, 30].map((t) => (
        <span key={t}>
          <Box l={4} t={t} w={2.6} h={4} className="rounded-[1px]" style={{ boxShadow: `inset 0 0 0 1px ${LINE}` }} />
          <Box l={8.5} t={t + 0.6} w={t === 23 ? 11 : 9} h={2.8} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
        </span>
      ))}
      <Box l={4} t={40} w={7} h={2.4} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
      <Box l={2.5} t={45} w={21} h={8} className="rounded-[3px]" style={{ backgroundColor: colors.surface, boxShadow: `inset 0 0 0 1px ${BORDER}` }} />
      <Box l={4.5} t={47.6} w={11} h={2.8} className="rounded-full" style={{ backgroundColor: LINE }} />
      {[56, 63].map((t, i) => (
        <span key={t}>
          <Box l={4} t={t} w={2.6} h={4} className="rounded-[1px]" style={{ boxShadow: `inset 0 0 0 1px ${LINE}` }} />
          <Box l={8.5} t={t + 0.6} w={i ? 7 : 10} h={2.8} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
        </span>
      ))}
      <Box l={4} t={91} w={2.6} h={4} className="rounded-[1px]" style={{ boxShadow: `inset 0 0 0 1px ${LINE}` }} />
      <Box l={8.5} t={91.6} w={9} h={2.8} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />

      {/* Breadcrumb and page title */}
      <Box l={M} t={5} w={22} h={3} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
      <Box l={M} t={14} w={3.4} h={6} className="rounded-[1px]" style={{ boxShadow: `inset 0 0 0 1px ${LINE}` }} />
      <Box l={M + 5} t={14.5} w={20} h={5} className="rounded-full" style={{ backgroundColor: LINE }} />
      <Box r={5} t={13.5} w={14} h={7} className="rounded-[3px]" style={{ backgroundColor: colors.surface, boxShadow: `inset 0 0 0 1px ${BORDER}` }} />

      {/* Composer */}
      <Card l={M} t={26} w={MW} h={20} colors={colors}>
        <Box l={4} t={18} w={34} h={14} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
        <Box r={20} t={62} w={16} h={22} className="rounded-full" style={{ backgroundColor: colors.accentSurface, boxShadow: `inset 0 0 0 1px ${BORDER}` }} />
        <Box r={9} t={64} w={8} h={20} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
        <Box r={2.5} t={55} w={5} h={36} className="rounded-full" style={{ backgroundColor: colors.messageAction }} />
      </Card>

      {/* Stats row */}
      <Card l={M} t={51} w={MW} h={13} colors={colors}>
        {[0, 1, 2, 3].map((i) => (
          <span key={i}>
            {i > 0 && <Box l={i * 25} t={0} w={0.6} h={100} style={{ backgroundColor: BORDER }} />}
            <Box l={i * 25 + 4} t={20} w={4} h={24} className="rounded-[1px]" style={{ backgroundColor: LINE }} />
            <Box l={i * 25 + 4} t={58} w={13} h={18} className="rounded-full" style={{ backgroundColor: LINE_SOFT }} />
          </span>
        ))}
      </Card>

      {/* Entry list: tasks with a check circle, the last one done */}
      <Card l={M} t={69} w={MW} h={26} colors={colors}>
        {[0, 1, 2].map((i) => (
          <span key={i}>
            {i > 0 && <Box l={0} t={i * 33.3} w={100} h={1.2} style={{ backgroundColor: BORDER }} />}
            <Box
              l={3.5}
              t={i * 33.3 + 9}
              w={3.4}
              h={15}
              className="rounded-full"
              style={i === 2 ? { backgroundColor: colors.messageAction } : { boxShadow: `inset 0 0 0 1px ${LINE}` }}
            />
            <Box l={10} t={i * 33.3 + 12} w={[46, 32, 38][i]} h={10} className="rounded-full" style={{ backgroundColor: i === 2 ? LINE_SOFT : LINE }} />
            {i === 0 && <Box r={4} t={10} w={9} h={13} className="rounded-full" style={{ backgroundColor: colors.accentSurface }} />}
          </span>
        ))}
      </Card>
    </span>
  );
}

export function ThemeWireframe({
  className,
  panes,
}: {
  className?: string;
  panes: ReadonlyArray<{ colors: ThemeCardPreviewColors; clip?: "left" | "right" }>;
}) {
  return (
    <span aria-hidden className={cn("relative block w-full overflow-hidden rounded-lg border border-border/60", className)}>
      {panes.map((pane) => (
        <ThemeWireframePane clip={pane.clip} colors={pane.colors} key={pane.clip ?? "pane"} />
      ))}
    </span>
  );
}
