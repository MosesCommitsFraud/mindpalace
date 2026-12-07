// PCM WAV helpers for dictation. Pure (no DOM / Node APIs), used by the renderer recorder,
// the main process (validation, test clips) and tests.

export const DICTATION_SAMPLE_RATE = 16_000;

/** Encodes mono Float32 samples (-1..1) as a 16-bit PCM WAV file. */
export function encodeWav(samples: Float32Array, sampleRate = DICTATION_SAMPLE_RATE): Uint8Array {
  const dataBytes = samples.length * 2;
  const buf = new ArrayBuffer(44 + dataBytes);
  const v = new DataView(buf);
  const ascii = (off: number, s: string) => {
    for (let i = 0; i < s.length; i++) v.setUint8(off + i, s.charCodeAt(i));
  };
  ascii(0, "RIFF");
  v.setUint32(4, 36 + dataBytes, true);
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  v.setUint32(16, 16, true); // fmt chunk size
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, sampleRate, true);
  v.setUint32(28, sampleRate * 2, true); // byte rate
  v.setUint16(32, 2, true); // block align
  v.setUint16(34, 16, true); // bits per sample
  ascii(36, "data");
  v.setUint32(40, dataBytes, true);
  let off = 44;
  for (let i = 0; i < samples.length; i++, off += 2) {
    const x = Math.max(-1, Math.min(1, samples[i] || 0));
    v.setInt16(off, x < 0 ? Math.round(x * 0x8000) : Math.round(x * 0x7fff), true);
  }
  return new Uint8Array(buf);
}

/** Box-filter downsampling (averages the source samples that fall into each target sample). */
export function downsample(input: Float32Array, fromRate: number, toRate = DICTATION_SAMPLE_RATE): Float32Array {
  if (fromRate === toRate) return input;
  if (fromRate < toRate) throw new Error(`Upsampling wird nicht unterstützt (${fromRate} → ${toRate} Hz).`);
  const ratio = fromRate / toRate;
  const out = new Float32Array(Math.floor(input.length / ratio));
  for (let i = 0; i < out.length; i++) {
    const start = Math.floor(i * ratio);
    const end = Math.min(input.length, Math.floor((i + 1) * ratio));
    let sum = 0;
    for (let j = start; j < end; j++) sum += input[j];
    out[i] = end > start ? sum / (end - start) : 0;
  }
  return out;
}

/** Concatenates recorded chunks. */
export function concatChunks(chunks: Float32Array[]): Float32Array {
  const total = chunks.reduce((n, c) => n + c.length, 0);
  const out = new Float32Array(total);
  let off = 0;
  for (const c of chunks) {
    out.set(c, off);
    off += c.length;
  }
  return out;
}

/** 0..1 loudness for a level meter (RMS on a -60..0 dB scale). */
export function levelOf(samples: Float32Array): number {
  if (!samples.length) return 0;
  let sum = 0;
  for (let i = 0; i < samples.length; i++) sum += samples[i] * samples[i];
  const rms = Math.sqrt(sum / samples.length);
  if (rms <= 0) return 0;
  const db = 20 * Math.log10(rms);
  return Math.max(0, Math.min(1, (db + 60) / 60));
}

export interface WavInfo {
  sampleRate: number;
  channels: number;
  bitsPerSample: number;
  format: number; // 1 = PCM, 3 = float
  dataBytes: number;
  durationMs: number;
}

/** Parses a RIFF/WAVE header (walks chunks, so LIST chunks before "data" are fine). Throws on anything else. */
export function wavInfo(bytes: Uint8Array): WavInfo {
  if (bytes.length < 44) throw new Error("Keine gültige WAV-Datei (zu kurz).");
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const tag = (off: number) => String.fromCharCode(bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]);
  if (tag(0) !== "RIFF" || tag(8) !== "WAVE") throw new Error("Keine gültige WAV-Datei.");
  let off = 12;
  let fmt: Omit<WavInfo, "dataBytes" | "durationMs"> | null = null;
  while (off + 8 <= bytes.length) {
    const id = tag(off);
    const size = v.getUint32(off + 4, true);
    if (id === "fmt ") {
      fmt = { format: v.getUint16(off + 8, true), channels: v.getUint16(off + 10, true), sampleRate: v.getUint32(off + 12, true), bitsPerSample: v.getUint16(off + 22, true) };
    } else if (id === "data") {
      if (!fmt) throw new Error("WAV-Datei ohne Formatangabe.");
      const dataBytes = Math.min(size, bytes.length - off - 8);
      const bytesPerSecond = fmt.sampleRate * fmt.channels * (fmt.bitsPerSample / 8);
      return { ...fmt, dataBytes, durationMs: bytesPerSecond ? Math.round((dataBytes / bytesPerSecond) * 1000) : 0 };
    }
    off += 8 + size + (size % 2);
  }
  throw new Error("WAV-Datei ohne Audiodaten.");
}

/** Decodes a PCM16 / float32 WAV to mono Float32 samples at 16 kHz (channels averaged, higher rates downsampled). */
export function wavToPcm(bytes: Uint8Array): Float32Array {
  const info = wavInfo(bytes);
  if (info.format !== 1 && info.format !== 3) throw new Error("Nicht unterstütztes WAV-Format.");
  if ((info.format === 1 && info.bitsPerSample !== 16) || (info.format === 3 && info.bitsPerSample !== 32)) throw new Error(`Nicht unterstützte WAV-Bittiefe (${info.bitsPerSample}).`);
  // find the data chunk again (wavInfo only returns its size)
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let off = 12;
  while (off + 8 <= bytes.length) {
    const id = String.fromCharCode(bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]);
    const size = v.getUint32(off + 4, true);
    if (id === "data") break;
    off += 8 + size + (size % 2);
  }
  const start = off + 8;
  const bytesPerSample = info.bitsPerSample / 8;
  const frames = Math.floor(info.dataBytes / (bytesPerSample * info.channels));
  const mono = new Float32Array(frames);
  for (let i = 0; i < frames; i++) {
    let sum = 0;
    for (let c = 0; c < info.channels; c++) {
      const p = start + (i * info.channels + c) * bytesPerSample;
      sum += info.format === 1 ? v.getInt16(p, true) / 32768 : v.getFloat32(p, true);
    }
    mono[i] = sum / info.channels;
  }
  return downsample(mono, info.sampleRate);
}
