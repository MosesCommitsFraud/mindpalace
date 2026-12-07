import assert from "node:assert/strict";
import { test } from "node:test";
import { loadModule } from "./_load.mjs";

const wav = await loadModule("src/shared/wav.ts");
const core = await loadModule("electron/dictationCore.ts");
const txt = await loadModule("src/renderer/lib/dictationText.ts");
const lm = await loadModule("electron/localModels.ts");
const helpers = await loadModule("electron/helpers.ts");

test("encodeWav writes a 16 kHz mono PCM16 RIFF header and clamps samples", () => {
  const bytes = wav.encodeWav(new Float32Array([0, 1, -1, 2, -2, 0.5]), 16000);
  assert.equal(bytes.length, 44 + 12);
  const v = new DataView(bytes.buffer);
  const tag = (o) => String.fromCharCode(...bytes.slice(o, o + 4));
  assert.equal(tag(0), "RIFF");
  assert.equal(v.getUint32(4, true), 36 + 12);
  assert.equal(tag(8), "WAVE");
  assert.equal(tag(12), "fmt ");
  assert.equal(v.getUint16(20, true), 1); // PCM
  assert.equal(v.getUint16(22, true), 1); // mono
  assert.equal(v.getUint32(24, true), 16000);
  assert.equal(v.getUint32(28, true), 32000);
  assert.equal(v.getUint16(32, true), 2);
  assert.equal(v.getUint16(34, true), 16);
  assert.equal(tag(36), "data");
  assert.equal(v.getUint32(40, true), 12);
  assert.deepEqual([0, 1, 2, 3, 4, 5].map((i) => v.getInt16(44 + i * 2, true)), [0, 32767, -32768, 32767, -32768, 16384]);
});

test("wavInfo reads back duration and skips extra chunks", () => {
  const one = wav.encodeWav(new Float32Array(16000));
  const info = wav.wavInfo(one);
  assert.equal(info.sampleRate, 16000);
  assert.equal(info.channels, 1);
  assert.equal(info.durationMs, 1000);
  // insert a LIST chunk between fmt and data
  const list = new Uint8Array([...new TextEncoder().encode("LIST"), 4, 0, 0, 0, 1, 2, 3, 4]);
  const withList = new Uint8Array(one.length + list.length);
  withList.set(one.slice(0, 36));
  withList.set(list, 36);
  withList.set(one.slice(36), 36 + list.length);
  assert.equal(wav.wavInfo(withList).durationMs, 1000);
  assert.throws(() => wav.wavInfo(new Uint8Array(10)));
  assert.throws(() => wav.wavInfo(new Uint8Array(64)));
});

test("downsample averages 48 kHz to 16 kHz; levelOf maps RMS to 0..1", () => {
  const src = new Float32Array(48).map((_, i) => (i % 3 === 0 ? 0.3 : 0));
  const out = wav.downsample(src, 48000, 16000);
  assert.equal(out.length, 16);
  assert.ok(Math.abs(out[0] - 0.1) < 1e-6);
  assert.equal(wav.downsample(src, 16000, 16000), src);
  assert.throws(() => wav.downsample(src, 8000, 16000));
  assert.equal(wav.levelOf(new Float32Array(100)), 0);
  assert.equal(wav.levelOf(new Float32Array(100).fill(1)), 1);
  assert.equal(wav.concatChunks([new Float32Array([1, 2]), new Float32Array([3])]).length, 3);
});

test("buildMultipart produces an OpenAI-compatible transcription body", () => {
  const file = wav.encodeWav(new Float32Array(4));
  const { body, contentType } = core.buildMultipart(core.transcriptionFields("cohere-transcribe", "de"), { name: "file", filename: "diktat.wav", contentType: "audio/wav", data: file }, "BOUNDARY");
  assert.equal(contentType, "multipart/form-data; boundary=BOUNDARY");
  const text = Buffer.from(body).toString("latin1");
  assert.ok(text.startsWith('--BOUNDARY\r\nContent-Disposition: form-data; name="model"\r\n\r\ncohere-transcribe\r\n'));
  assert.ok(text.includes('name="language"\r\n\r\nde\r\n'));
  assert.ok(text.includes('name="response_format"\r\n\r\njson\r\n'));
  assert.ok(text.includes('Content-Disposition: form-data; name="file"; filename="diktat.wav"\r\nContent-Type: audio/wav\r\n\r\nRIFF'));
  assert.ok(text.endsWith("\r\n--BOUNDARY--\r\n"));
  // the WAV bytes are embedded unchanged
  const start = text.indexOf("RIFF");
  assert.deepEqual(Buffer.from(body.slice(start, start + file.length)), Buffer.from(file));
  // auto language is left to the server
  assert.ok(!core.transcriptionFields("m", "auto").some(([k]) => k === "language"));
});

test("Node's own multipart parser accepts the body", async () => {
  const file = wav.encodeWav(new Float32Array(160));
  const { body, contentType } = core.buildMultipart(core.transcriptionFields("m", "de"), { name: "file", filename: "diktat.wav", contentType: "audio/wav", data: file });
  const form = await new Response(body, { headers: { "Content-Type": contentType } }).formData();
  assert.equal(form.get("model"), "m");
  assert.equal(form.get("language"), "de");
  const f = form.get("file");
  assert.equal(f.name, "diktat.wav");
  assert.equal(f.size, file.length);
});

test("normalizeBaseUrl tolerates missing scheme, trailing slash and pasted endpoints", () => {
  assert.equal(core.normalizeBaseUrl("talos:8000/v1/"), "http://talos:8000/v1");
  assert.equal(core.normalizeBaseUrl(" http://10.0.0.5:8000/v1/audio/transcriptions "), "http://10.0.0.5:8000/v1");
  assert.equal(core.normalizeBaseUrl("https://x.example/v1/models"), "https://x.example/v1");
  assert.throws(() => core.normalizeBaseUrl(""));
  assert.throws(() => core.normalizeBaseUrl("ftp://x"));
});

test("transcription responses and errors", () => {
  assert.equal(core.parseTranscriptionResponse('{"text":" Hallo Welt "}', "application/json"), "Hallo Welt");
  assert.equal(core.parseTranscriptionResponse('{"durationMs":1,"transcript":"Hallo"}'), "Hallo");
  assert.equal(core.parseTranscriptionResponse("nur Text\n", "text/plain"), "nur Text");
  assert.throws(() => core.parseTranscriptionResponse('{"foo":1}'));
  assert.match(core.httpErrorText(401, '{"error":{"message":"bad key"}}'), /API-Schlüssel.*bad key/);
  assert.match(core.httpErrorText(404, "Not Found"), /\/v1/);
  assert.match(core.httpErrorText(400, '{"code":"unknown-model"}'), /unknown-model/);
  assert.match(core.networkErrorText(Object.assign(new Error("fetch failed"), { cause: { code: "ECONNREFUSED" } }), "http://t:8000/v1"), /lehnt die Verbindung ab/);
  assert.deepEqual(core.parseModelList('{"data":[{"id":"cohere-transcribe"},{"id":"x"}]}'), ["cohere-transcribe", "x"]);
});

test("local model catalog mirrors Hex's pinned files", () => {
  const ids = new Set();
  for (const m of lm.LOCAL_MODELS) {
    assert.ok(!ids.has(m.id), `duplicate id ${m.id}`);
    ids.add(m.id);
    assert.match(m.sha256, /^[0-9a-f]{64}$/);
    assert.match(m.revision, /^[0-9a-f]{40}$/);
    assert.ok(m.bytes > 100e6);
  }
  const names = lm.LOCAL_MODELS.map((m) => lm.modelFileName(m));
  assert.equal(new Set(names).size, names.length, "two models would share one file");
  const v3 = lm.findLocalModel("parakeet_v3");
  assert.equal(lm.modelDownloadUrl(v3), "https://huggingface.co/handy-computer/parakeet-tdt-0.6b-v3-gguf/resolve/85ac09ea12fc4b1112fa76810059364bc6adc9de/parakeet-tdt-0.6b-v3-Q8_0.gguf");
  assert.ok(lm.findLocalModel(lm.DEFAULT_LOCAL_MODEL));
  assert.equal(lm.formatModelSize(739_508_576), "740 MB");
  assert.equal(lm.formatModelSize(2_410_655_232), "2,4 GB");
});

test("local model language support and hints follow Hex", () => {
  const m = (id) => lm.findLocalModel(id);
  assert.ok(lm.supportsLanguage(m("parakeet_v3"), "de"));
  assert.ok(lm.supportsLanguage(m("parakeet_v3"), "auto"));
  assert.ok(!lm.supportsLanguage(m("cohere_transcribe"), "auto"));
  assert.ok(lm.supportsLanguage(m("whisper_large_v3_turbo"), "is"));
  assert.equal(lm.languageHint(m("parakeet_v3"), "de"), undefined); // detects, takes no hint
  assert.equal(lm.languageHint(m("cohere_transcribe"), "de"), "de");
  assert.equal(lm.languageHint(m("cohere_transcribe"), "auto"), undefined);
  assert.equal(lm.languageHint(m("nemotron_3_5_asr"), "de"), "de-DE");
  assert.equal(lm.languageHint(m("whisper_large_v3_turbo"), "nb"), "no");
  assert.equal(lm.languageHint(m("ivrit_whisper_large_v3_turbo"), "auto"), "he");
});

test("wavToPcm decodes what the recorder encodes", () => {
  const src = new Float32Array([0, 0.5, -0.5, 0.25]);
  const pcm = wav.wavToPcm(wav.encodeWav(src, 16000));
  assert.equal(pcm.length, 4);
  for (let i = 0; i < 4; i++) assert.ok(Math.abs(pcm[i] - src[i]) < 1e-3);
  assert.equal(wav.wavToPcm(wav.encodeWav(new Float32Array(48000), 48000)).length, 16000);
});

test("settings migrate the old Hex engine to the built-in one", () => {
  const s = helpers.mergeSettings(helpers.DEFAULT_SETTINGS, { dictation: { engine: "hex", hexModel: "cohere_transcribe", hexPath: "C:/x/hex.com" } });
  assert.equal(s.dictation.engine, "local");
  assert.equal(s.dictation.localModel, "cohere_transcribe");
  assert.ok(!("hexPath" in s.dictation));
  assert.equal(helpers.DEFAULT_SETTINGS.dictation.localModel, "parakeet_v3");
});

test("hold keys and transcript insertion", () => {
  assert.deepEqual(txt.parseKeySpec("Ctrl+Space"), { ctrl: true, alt: false, shift: false, meta: false, code: "Space" });
  assert.equal(txt.parseKeySpec("Alt+Shift+N").code, "KeyN");
  assert.equal(txt.parseKeySpec(""), null);
  assert.equal(txt.parseKeySpec("Ctrl+Bogus"), null);
  const spec = txt.parseKeySpec("Ctrl+Space");
  const ev = (o) => ({ code: "Space", key: " ", ctrlKey: true, altKey: false, shiftKey: false, metaKey: false, ...o });
  assert.ok(txt.matchesKeyDown(ev({}), spec));
  assert.ok(!txt.matchesKeyDown(ev({ shiftKey: true }), spec));
  assert.ok(txt.isReleaseOf(ev({ code: "ControlLeft", key: "Control" }), spec));
  assert.equal(txt.keyLabel("Ctrl+Space"), "Strg+Leertaste");
  assert.equal(txt.acceleratorLabel("Alt+Shift+N"), "Alt+Umschalt+N");
  assert.deepEqual(txt.insertTranscript("", 0, 0, " Hallo "), { value: "Hallo", caret: 5 });
  assert.deepEqual(txt.insertTranscript("Einkaufen:", 10, 10, "Milch"), { value: "Einkaufen: Milch", caret: 16 });
  assert.deepEqual(txt.insertTranscript("A  B", 2, 2, "x"), { value: "A x B", caret: 3 });
  assert.deepEqual(txt.insertTranscript("ab.", 2, 2, "c"), { value: "ab c.", caret: 4 });
  assert.deepEqual(txt.insertTranscript("alt neu", 4, 7, "frisch"), { value: "alt frisch", caret: 10 });
});
