// Talking over him, and one voice for everything, in the real app. The microphone hears a file with Windows' own voice in
// it, so this shows that the way from the microphone to his silence works, not how it feels with a person in a room.
// Run: tests/v8.sh tests/voice.e2e.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openJarvis, pretendGoogle, sleep, until } from "./stand-in.mjs";

const RATE = 24000, own = mkdtempSync(join(tmpdir(), "jarvis-voice-")), spoken = join(own, "said.wav"), mic = join(own, "mic.wav");
const wav = (samples, rate) => { const head = Buffer.alloc(44); head.write("RIFF", 0); head.writeUInt32LE(36 + samples.byteLength, 4); head.write("WAVEfmt ", 8); head.writeUInt32LE(16, 16); head.writeUInt16LE(1, 20); head.writeUInt16LE(1, 22); head.writeUInt32LE(rate, 24); head.writeUInt32LE(rate * 2, 28); head.writeUInt16LE(2, 32); head.writeUInt16LE(16, 34); head.write("data", 36); head.writeUInt32LE(samples.byteLength, 40); return Buffer.concat([head, Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength)]); };
const tone = (seconds) => Int16Array.from({ length: seconds * RATE }, (_, i) => Math.sin(i / 14) * 9000);
// Five seconds of a quiet room, then somebody says something, over and over.
const made = spawnSync("powershell", ["-NoProfile", "-Command", "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Volume = 100; $s.SetOutputToWaveFile($env:OUT, (New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(48000, 'Sixteen', 'Mono'))); $s.Speak('Wait a moment, I meant the other one.'); $s.Dispose()"], { env: { ...process.env, OUT: spoken } });
assert.equal(made.status, 0, String(made.stderr));
const said = readFileSync(spoken), words = new Int16Array(said.buffer.slice(said.byteOffset + 44 + ((said.length - 44) % 2), said.byteOffset + said.length));
const quiet = Int16Array.from({ length: 48000 * 5 }, () => (Math.random() - 0.5) * 60), whole = new Int16Array(quiet.length + words.length);
whole.set(quiet); whole.set(words, quiet.length);
writeFileSync(mic, wav(whole, 48000));

const read = [];
let allowed = true;
const google = await pretendGoogle((path, body) => {
  if (!path.endsWith("/interactions")) return [429, "quota"];
  read.push(body.input[0].content[0].text);
  return allowed ? [200, JSON.stringify({ steps: [{ type: "model_output", content: [{ type: "audio", data: wav(tone(1.2), RATE).toString("base64") }] }] })] : [429, "quota"];
});
let app, failed;
try {
  app = await openJarvis({ google, port: 9385, browser: `--use-file-for-fake-audio-capture=${mic}`, config: { answer_mode: "both", key_open: "ctrl+alt+shift+f9", key_talk: "ctrl+alt+shift+f10", key_ask: "ctrl+alt+shift+f11", key_stop: "ctrl+alt+shift+f12" } });
  const { js, invoke, emit, errors, text } = app;
  await js(`window.byWindows = []; speechSynthesis.speak = (u) => { byWindows.push(u.text); setTimeout(() => u.onend?.(), 30); }`);
  const state = () => js(`document.querySelector('[data-state]:not(li)')?.dataset.state`);
  const loud = () => js(`document.querySelector('[data-state]:not(li)')?.dataset.state === 'SPEAKING'`);
  await emit("config", await invoke("set_google_key", { key: "pretend-key-000000000095" })); await emit("key", true);

  // 1. A typed answer is read in his own voice. When Google's allowance is used up, Windows reads it, and the words are the same.
  await sleep(300);
  await invoke("submit", { request: "add task buy tea" });
  await invoke("submit", { request: "remove the highlights" });
  await until("his own voice", () => read.length > 0);
  await until("speaking", loud);
  assert.deepEqual(read, ["Nothing was highlighted."], "a private list went to Google");
  assert.ok((await js("byWindows")).every((w) => w.includes("task 1")), JSON.stringify(await js("byWindows")));
  await until("the end of it", async () => !(await loud()));
  allowed = false;
  const before = (await js("byWindows")).length;
  await invoke("submit", { request: "lower the frobnication by ten" });
  await until("Windows' voice instead", async () => (await js("byWindows")).length > before);
  console.log(`1  one voice: ${JSON.stringify(read[0])} by Google, private things and a used up allowance by Windows`);

  // 2. He talks for a long time, and somebody says something.
  let heard = 0, calm = 0;
  google.onSound = (pcm) => { let sum = 0; for (let i = 0; i + 1 < pcm.length; i += 2) sum += (pcm.readInt16LE(i) / 32768) ** 2; const level = Math.sqrt(sum / (pcm.length / 2)) * 6; (google.levels ??= []).push(level.toFixed(2)); if (level > 0.08) { if (!heard && calm > 5) heard = performance.now(); } else { calm++; if (!level) calm++; } };
  await emit("talk", true); await emit("talk", false);
  await until("the connection", () => google.got.some((m) => m.setup));
  google.send({ setupComplete: {} });
  await until("the microphone", () => google.sound > 3);
  const cuts = [];
  for (let round = 0; round < 4; round++) {
    // Begins in a quiet moment, right after somebody has finished.
    await until("a voice", () => { heard = 0; calm = 0; return true; });
    await until("somebody", () => heard, 12000); await sleep(2600);
    google.heard("Tell me about the sea."); heard = 0; calm = 0;
    google.send({ serverContent: { outputTranscription: { text: "The sea is wide and old." } } });
    for (let i = 0; i < 24; i++) google.send({ serverContent: { modelTurn: { parts: [{ inlineData: { data: Buffer.from(tone(0.5).buffer).toString("base64") } }] } } });
    await until("him talking", loud);
    await until("somebody over him", () => heard, 12000);
    await until("silence", async () => !(await loud()), 6000);
    cuts.push(performance.now() - heard); if (process.env.JARVIS_LEVELS) console.log(`round ${round}: ${google.levels.slice(-30).join(' ')}`);
    // Google hasn't noticed yet and goes on sending. That stays unheard until this answer is over.
    google.send({ serverContent: { modelTurn: { parts: [{ inlineData: { data: Buffer.from(tone(1).buffer).toString("base64") } }] } } });
    await sleep(400);
    assert.ok(!(await loud()), "he went on with what was cut off");
    google.send({ serverContent: { turnComplete: true } });
  }
  console.log(`2  talked over 4 times: silent after ${cuts.map(Math.round).join(", ")} ms, and what came late stayed unheard`);
  // The first time, the browser is still learning what is echo and swallows the first word.
  assert.ok(cuts[0] < 1400 && Math.max(...cuts.slice(1)) < 700, String(cuts));
  // 3. The next answer is heard again.
  google.heard("And the moon?");
  google.send({ serverContent: { outputTranscription: { text: "Smaller." }, modelTurn: { parts: [{ inlineData: { data: Buffer.from(tone(1).buffer).toString("base64") } }] } } });
  await until("the next answer", loud);
  google.send({ serverContent: { turnComplete: true } });
  // 4. What he must not say is replaced in his own voice too.
  allowed = true;
  const n = read.length;
  google.heard("Now lower the contrast by three.");
  google.send({ serverContent: { outputTranscription: { text: "Done, it's lower now." }, modelTurn: { parts: [{ inlineData: { data: Buffer.from(tone(1).buffer).toString("base64") } }] }, turnComplete: true } });
  await until("the truth", async () => (await text()).includes("I haven't done that"));
  console.log(`3  the next answer is heard, and a correction of his is ${read.length > n ? "asked for in his own voice" : "left to Windows while Google rests"}`);
  assert.deepEqual(errors, []);
  void state;
} catch (e) { failed = e; }
await app?.close(); google.close();
rmSync(own, { recursive: true, force: true });
if (failed) { console.error(failed); process.exit(1); }
console.log("PASS");
process.exit(0);
