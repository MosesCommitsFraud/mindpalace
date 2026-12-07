// Mic control for composers (DevBench composer footer control: ghost icon-sm button with tooltip)
// plus the live recording indicator (rolling waveform from the mic level, timer).
import { useEffect, useRef, useState } from "react";
import { MicIcon, SquareIcon, XIcon } from "lucide-react";
import { cn } from "../lib/cn";
import { cancelDictation, liveLevel, toggleDictation, useDictation, type DictCallbacks } from "../lib/dictation";
import { keyLabel } from "../lib/dictationText";
import { Button } from "./db/button";
import { Hint } from "./Hint";

export function MicButton({ owner, holdKey, callbacks, className }: { owner: string; holdKey: string; callbacks: DictCallbacks; className?: string }) {
  const phase = useDictation((s) => s.phase);
  const mine = useDictation((s) => s.owner === owner);
  const active = mine && (phase === "recording" || phase === "starting");
  const busy = phase !== "idle" && !active;
  const key = keyLabel(holdKey);
  const label = active ? "Diktat beenden" : key ? `Diktieren (${key} halten oder klicken)` : "Diktieren";
  return (
    <Hint label={label}>
      <Button
        type="button"
        size="icon-sm"
        variant="ghost"
        aria-label={label}
        aria-pressed={active}
        disabled={busy}
        onPointerDown={(e) => e.preventDefault()}
        onClick={() => toggleDictation(owner, callbacks)}
        className={cn("relative", active && "bg-destructive/10 text-destructive hover:bg-destructive/15 [--control-icon-color:currentColor]", className)}
      >
        {active && <MicHalo />}
        {active ? <SquareIcon className="relative size-3.5 fill-current" /> : <MicIcon />}
      </Button>
    </Hint>
  );
}

function useElapsed(since: number, running: boolean) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!running) return;
    const t = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(t);
  }, [running]);
  const s = Math.max(0, Math.floor((now - since) / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** Ring around the stop button that grows with the voice level. */
function MicHalo() {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    let raf = 0;
    const tick = () => {
      raf = requestAnimationFrame(tick);
      if (ref.current) ref.current.style.transform = `scale(${1 + voiceLevel(liveLevel()) * 0.18})`;
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);
  return <span ref={ref} aria-hidden className="pointer-events-none absolute inset-0 rounded-[inherit] bg-destructive/15 transition-transform duration-75 ease-out motion-reduce:hidden" />;
}

const BAR_COUNT = 24;

/** The mic level is dB mapped to 0..1 (-60..0 dB). Room noise sits around -45 dB, speech around -30..-12 dB. */
function voiceLevel(level: number): number {
  return Math.min(1, Math.max(0, (level - 0.4) / 0.4));
}

/** Rolling waveform: the newest level enters on the right, older ones scroll left and fade. */
function Waveform({ live, className }: { live: boolean; className?: string }) {
  const [bars, setBars] = useState<number[]>(() => Array(BAR_COUNT).fill(0));
  useEffect(() => {
    let raf = 0;
    let last = 0;
    let phase = 0;
    let prev = 0;
    // Animation frames + the analyser's current window: the bar follows the voice within ~40 ms.
    const tick = (t: number) => {
      raf = requestAnimationFrame(tick);
      if (t - last < 40) return;
      last = t;
      phase += 1;
      const raw = live ? voiceLevel(liveLevel()) : 0.14 + 0.08 * Math.sin(phase / 3);
      // Fast attack, slower release: quick to react, calm when the voice stops.
      prev = raw > prev ? raw : prev * 0.6 + raw * 0.4;
      const v = prev;
      setBars((b) => [...b.slice(1), v]);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [live]);
  return (
    <span className={cn("flex h-5 items-center gap-[2px]", className)} aria-hidden="true">
      {bars.map((v, i) => (
        <span key={i} className="w-[2px] rounded-full bg-current" style={{ height: `${Math.max(2, Math.round(20 * v))}px`, opacity: 0.25 + 0.75 * ((i + 1) / BAR_COUNT) }} />
      ))}
    </span>
  );
}

/** Shown in the composer footer while this owner records or transcribes; null otherwise. */
export function DictationIndicator({ owner, className }: { owner: string; className?: string }) {
  const phase = useDictation((s) => s.phase);
  const mine = useDictation((s) => s.owner === owner);
  const startedAt = useDictation((s) => s.startedAt);
  const recording = mine && (phase === "recording" || phase === "starting");
  const elapsed = useElapsed(startedAt, recording);
  if (!mine || phase === "idle") return null;
  // "starting" already looks like recording (red): the mic opens within ~50 ms once warmed up.
  if (phase === "transcribing") {
    const label = "Wird verschriftlicht";
    return (
      <span className={cn("inline-flex h-7 items-center gap-2 rounded-full px-2.5 text-xs text-muted-foreground animate-in fade-in", className)} role="status" aria-label={label}>
        <Waveform live={false} className="text-muted-foreground" />
        <span className="relative overflow-hidden">
          {label}
          <span aria-hidden className="live-activity-focus absolute inset-y-0 bg-background/70" />
        </span>
      </span>
    );
  }
  return (
    <span className={cn("inline-flex h-7 items-center gap-2 rounded-full bg-destructive/8 ps-2.5 pe-0.5 text-xs text-destructive animate-in fade-in", className)} role="status" aria-label="Aufnahme läuft">
      <Waveform live />
      <span className="font-medium tabular-nums text-foreground">{elapsed}</span>
      <Hint label="Verwerfen (Esc)">
        <Button size="icon-micro" variant="ghost-muted" aria-label="Aufnahme verwerfen" onPointerDown={(e) => e.preventDefault()} onClick={cancelDictation}>
          <XIcon />
        </Button>
      </Hint>
    </span>
  );
}
