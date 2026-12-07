// Dictation in the renderer: records the microphone (getUserMedia + AudioContext → 16 kHz mono PCM16 WAV),
// hands the WAV to the main process (window.mindpalace.dictation.transcribe) and delivers the text.
// One recording at a time per window; `owner` says which composer started it.
import { useEffect, useRef, useSyncExternalStore } from "react";
import { concatChunks, DICTATION_SAMPLE_RATE, downsample, encodeWav, levelOf } from "../../shared/wav";
import { isReleaseOf, matchesKeyDown, parseKeySpec } from "./dictationText";

export type DictPhase = "idle" | "starting" | "recording" | "transcribing";

export interface DictState {
  phase: DictPhase;
  owner: string | null;
  /** 0..1, smoothed */
  level: number;
  startedAt: number;
}

export interface DictCallbacks {
  onText: (text: string) => void;
  onError?: (message: string) => void;
}

const MIN_MS = 350;
const MAX_MS = 5 * 60_000;

let st: DictState = { phase: "idle", owner: null, level: 0, startedAt: 0 };
const ls = new Set<() => void>();
function set(p: Partial<DictState>) {
  st = { ...st, ...p };
  for (const l of ls) l();
}
export function getDictation() {
  return st;
}
export function useDictation<T>(sel: (s: DictState) => T): T {
  return useSyncExternalStore(
    (l) => {
      ls.add(l);
      return () => ls.delete(l);
    },
    () => sel(st),
  );
}

interface Rec {
  stream: MediaStream;
  ctx: AudioContext;
  source: MediaStreamAudioSourceNode;
  proc: ScriptProcessorNode;
  sink: GainNode;
  /** Live level for the waveform (no ScriptProcessor buffering delay). */
  analyser: AnalyserNode;
  chunks: Float32Array[];
  rate: number;
  cb: DictCallbacks;
  maxTimer: ReturnType<typeof setTimeout>;
}
let rec: Rec | null = null;
let liveBuf: Float32Array<ArrayBuffer> | null = null;

/** Mic level right now (same 0..1 dB scale as levelOf), read straight from an AnalyserNode. */
export function liveLevel(): number {
  const a = rec?.analyser;
  if (!a) return st.level;
  if (!liveBuf || liveBuf.length !== a.fftSize) liveBuf = new Float32Array(a.fftSize);
  a.getFloatTimeDomainData(liveBuf);
  return levelOf(liveBuf);
}
let startToken = 0;

function micError(e: unknown): string {
  const name = (e as DOMException)?.name;
  if (name === "NotAllowedError" || name === "SecurityError")
    return "Kein Zugriff aufs Mikrofon. Windows-Einstellungen › Datenschutz › Mikrofon: Desktop-Apps den Zugriff erlauben.";
  if (name === "NotFoundError" || name === "OverconstrainedError") return "Kein Mikrofon gefunden.";
  if (name === "NotReadableError") return "Das Mikrofon wird gerade von einer anderen App blockiert.";
  return `Aufnahme fehlgeschlagen: ${(e as Error)?.message ?? String(e)}`;
}

function teardown(r: Rec) {
  clearTimeout(r.maxTimer);
  try {
    r.proc.onaudioprocess = null;
    r.source.disconnect();
    r.proc.disconnect();
    r.sink.disconnect();
  } catch {
    /* already disconnected */
  }
  for (const t of r.stream.getTracks()) t.stop();
  void r.ctx.close().catch(() => undefined);
}

/** Starts recording; no-op when something is already recording or transcribing. */
export async function startDictation(owner: string, cb: DictCallbacks): Promise<void> {
  if (st.phase !== "idle") return;
  const token = ++startToken;
  set({ phase: "starting", owner, level: 0, startedAt: Date.now() });
  // Local engine: load the model while the user speaks.
  void window.mindpalace.dictation.prepare().catch(() => undefined);
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
  } catch (e) {
    if (token === startToken) set({ phase: "idle", owner: null });
    cb.onError?.(micError(e));
    return;
  }
  if (token !== startToken) {
    // cancelled while the permission prompt / device was opening
    for (const t of stream.getTracks()) t.stop();
    return;
  }
  let ctx: AudioContext;
  try {
    ctx = new AudioContext({ sampleRate: DICTATION_SAMPLE_RATE });
  } catch {
    ctx = new AudioContext();
  }
  let source: MediaStreamAudioSourceNode;
  try {
    source = ctx.createMediaStreamSource(stream);
  } catch {
    // Some setups refuse a 16 kHz context for a 48 kHz device: record native, downsample later.
    void ctx.close();
    ctx = new AudioContext();
    source = ctx.createMediaStreamSource(stream);
  }
  const proc = ctx.createScriptProcessor(1024, 1, 1);
  const sink = ctx.createGain();
  sink.gain.value = 0; // keeps the processor running without echoing the mic
  const chunks: Float32Array[] = [];
  proc.onaudioprocess = (ev) => {
    const data = new Float32Array(ev.inputBuffer.getChannelData(0));
    chunks.push(data);
    const lvl = levelOf(data);
    set({ level: st.level * 0.5 + lvl * 0.5 });
  };
  const analyser = ctx.createAnalyser();
  analyser.fftSize = 512;
  analyser.smoothingTimeConstant = 0;
  source.connect(analyser);
  source.connect(proc);
  proc.connect(sink);
  sink.connect(ctx.destination);
  if (ctx.state === "suspended") await Promise.race([ctx.resume().catch(() => undefined), new Promise((r) => setTimeout(r, 500))]);
  rec = { stream, ctx, source, proc, sink, analyser, chunks, rate: ctx.sampleRate, cb, maxTimer: setTimeout(() => void stopDictation(), MAX_MS) };
  set({ phase: "recording", startedAt: Date.now() });
}

/** Ends the recording and transcribes it; the text goes to the starter's onText. */
export async function stopDictation(): Promise<void> {
  if (st.phase === "starting") return cancelDictation();
  const r = rec;
  if (!r || st.phase !== "recording") return;
  rec = null;
  const ms = Date.now() - st.startedAt;
  teardown(r);
  if (ms < MIN_MS) {
    set({ phase: "idle", owner: null, level: 0 });
    return;
  }
  set({ phase: "transcribing", level: 0 });
  try {
    const samples = downsample(concatChunks(r.chunks), r.rate, DICTATION_SAMPLE_RATE);
    const wav = encodeWav(samples, DICTATION_SAMPLE_RATE);
    const res = await window.mindpalace.dictation.transcribe(wav);
    set({ phase: "idle", owner: null });
    if (!res.ok) r.cb.onError?.(res.error);
    else if (!res.text) r.cb.onError?.("Nichts verstanden – etwas lauter oder näher ans Mikrofon?");
    else r.cb.onText(res.text);
  } catch (e) {
    set({ phase: "idle", owner: null });
    r.cb.onError?.(`Transkription fehlgeschlagen: ${(e as Error).message}`);
  }
}

/** Throws the recording away. */
export function cancelDictation(): void {
  startToken++;
  if (rec) {
    teardown(rec);
    rec = null;
  }
  if (st.phase !== "transcribing") set({ phase: "idle", owner: null, level: 0 });
}

/** Mic-button behaviour: click starts, click again stops. */
export function toggleDictation(owner: string, cb: DictCallbacks): void {
  if (st.phase === "idle") void startDictation(owner, cb);
  else if (st.owner === owner && (st.phase === "recording" || st.phase === "starting")) void stopDictation();
}

/**
 * Hold-to-talk (like Hex) on a key inside the window: hold → record, release → transcribe.
 * A short tap (< 350 ms) toggles instead: tap to start, tap again to finish. Esc cancels.
 */
export function useHoldToTalk(opts: {
  owner: string;
  holdKey: string;
  enabled: boolean;
  callbacks: DictCallbacks;
  /** Return false to ignore the key right now (e.g. a dialog is open). */
  canStart?: () => boolean;
}) {
  const ref = useRef(opts);
  ref.current = opts;
  useEffect(() => {
    const spec = opts.enabled ? parseKeySpec(opts.holdKey) : null;
    if (!spec) return;
    let holding = false;
    let pressedAt = 0;
    const down = (e: KeyboardEvent) => {
      const o = ref.current;
      if (e.key === "Escape" && st.owner === o.owner && (st.phase === "recording" || st.phase === "starting")) {
        e.preventDefault();
        e.stopPropagation();
        cancelDictation();
        holding = false;
        return;
      }
      if (!matchesKeyDown(e, spec)) return;
      e.preventDefault();
      if (e.repeat) return;
      if (st.phase === "idle") {
        if (o.canStart && !o.canStart()) return;
        holding = true;
        pressedAt = Date.now();
        void startDictation(o.owner, o.callbacks);
      } else if (st.owner === o.owner && (st.phase === "recording" || st.phase === "starting")) {
        holding = false;
        void stopDictation();
      }
    };
    const up = (e: KeyboardEvent) => {
      if (!holding || !isReleaseOf(e, spec)) return;
      holding = false;
      if (Date.now() - pressedAt >= MIN_MS) void stopDictation();
      // short tap: keep recording until the next press (toggle mode)
    };
    const blur = () => {
      if (holding) {
        holding = false;
        void stopDictation();
      }
    };
    window.addEventListener("keydown", down, true);
    window.addEventListener("keyup", up, true);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down, true);
      window.removeEventListener("keyup", up, true);
      window.removeEventListener("blur", blur);
    };
  }, [opts.enabled, opts.holdKey]);
}
