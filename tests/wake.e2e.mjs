// "Hey JARVIS" in the real app, with a computer voice in a pretend microphone: an unrelated sentence, then his name and a
// request. Without Google the request is done; with it the conversation begins with what was said. Run: tests/v8.sh tests/wake.e2e.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openJarvis, pretendGoogle, sleep, until } from "./stand-in.mjs";

const own = mkdtempSync(join(tmpdir(), "jarvis-wake-")), RATE = 48000;
const say = (text, name) => {
  const out = join(own, name);
  const r = spawnSync("powershell", ["-NoProfile", "-Command", "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile($env:OUT, (New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(48000, 'Sixteen', 'Mono'))); $s.Speak($env:SAY); $s.Dispose()"], { env: { ...process.env, OUT: out, SAY: text } });
  assert.equal(r.status, 0, String(r.stderr));
  const b = readFileSync(out); return new Int16Array(b.buffer.slice(b.byteOffset + 46, b.byteOffset + b.length - (b.length % 2)));
};
const still = (s) => Int16Array.from({ length: RATE * s }, () => (Math.random() - 0.5) * 60);
const file = (name, parts) => {
  const n = parts.reduce((a, p) => a + p.length, 0), b = Buffer.alloc(44 + n * 2);
  b.write("RIFF", 0); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(RATE, 24); b.writeUInt32LE(RATE * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40);
  let at = 44; for (const p of parts) { Buffer.from(p.buffer, p.byteOffset, p.byteLength).copy(b, at); at += p.byteLength; }
  const path = join(own, name); writeFileSync(path, b); return path;
};
const keys = { key_open: "ctrl+alt+shift+f9", key_talk: "ctrl+alt+shift+f10", key_ask: "ctrl+alt+shift+f11", key_stop: "ctrl+alt+shift+f12" };
const talk = say("The harvest is late this year, and nobody knows why.", "a.wav");
let app, failed;
try {
  // 1. Without Google.
  const google = await pretendGoogle();
  app = await openJarvis({ google, port: 9387, browser: `--use-file-for-fake-audio-capture=${file("one.wav", [still(4), talk, still(3), say("Hey Jarvis, remind me to water the plants tomorrow.", "b.wav"), still(30)])}`, config: { hey_jarvis: false, ...keys } });
  await sleep(1500);
  assert.ok(!(await app.text()).includes("Say"), "nothing listens before it is switched on");
  const ears = () => Number(spawnSync("powershell", ["-NoProfile", "-Command", "@(Get-CimInstance Win32_Process -Filter \"Name='whisper-server.exe'\").Count"], { encoding: "utf8" }).stdout);
  const others = ears();
  await app.emit("config", await app.invoke("change_config", { change: { hey_jarvis: true } }));
  await until("the sign", async () => /Hey JARVIS/.test(await app.text()), 20000);
  await app.invoke("companion_show", { on: false, typing: false });
  const began = performance.now();
  const task = await until("the request after his name", async () => (await app.invoke("tasks")).find((t) => t.completed_at), 40000);
  assert.deepEqual([task.tool, task.status], ["todo.add", "COMPLETED"], JSON.stringify(task));
  assert.match(task.args.text ?? "", /water the plants/i);
  assert.ok(!/jarvis/i.test(task.request), task.request);
  assert.ok(!JSON.stringify(await app.invoke("tasks")).includes("harvest"), "ordinary talk was written down");
  assert.equal(google.sound, 0, "sound went to Google");
  console.log(`1  without Google: "${task.request}" done ${((performance.now() - began) / 1000).toFixed(1)} s into the recording, ordinary talk before it left no trace`);
  await until("him to wait again", async () => /Hey JARVIS/.test(await app.text()), 20000);
  // 2. Off means off: no microphone sign, and its program is gone.
  await app.emit("config", await app.invoke("change_config", { change: { hey_jarvis: false } }));
  await until("the sign to go", async () => !/Hey JARVIS/.test(await app.text()));
  await until("its program to end", async () => ears() === others, 8000);
  console.log("2  switched off, the microphone and its program are gone");
  assert.deepEqual(app.errors, []);
  await app.close(); google.close(); app = undefined;

  // 3. With Google: the conversation gets what was said from the first word on, and ends by itself.
  const live = await pretendGoogle();
  const sizes = [], arrived = [];
  live.onSound = (pcm) => { sizes.push(pcm.length); arrived.push(pcm); };
  app = await openJarvis({ google: live, port: 9388, browser: `--use-file-for-fake-audio-capture=${file("two.wav", [still(9), talk, still(3), say("Hey Jarvis, what is the capital of Japan?", "c.wav"), still(60)])}`, config: { ...keys, hey_jarvis: true } });
  await app.emit("config", await app.invoke("set_google_key", { key: "pretend-key-000000000099" })); await app.emit("key", true);
  await until("the conversation", () => live.got.some((m) => m.setup), 45000);
  assert.equal(live.sound, 0);
  live.send({ setupComplete: {} });
  await until("the sound", () => live.sound > 25, 15000);
  assert.ok(sizes[0] > 3200 * 8, `what was said before the connection came first: ${sizes.slice(0, 4)}`);
  // What Google was given, written down by this PC's own recogniser: from his name to the end, once and without a gap.
  const all = Buffer.concat(arrived), head = Buffer.alloc(44), heard = join(own, "arrived.wav"), ai = process.env.JARVIS_AI ?? "D:\\sayem\\jarvis-ai";
  head.write("RIFF", 0); head.writeUInt32LE(36 + all.length, 4); head.write("WAVEfmt ", 8); head.writeUInt32LE(16, 16); head.writeUInt16LE(1, 20); head.writeUInt16LE(1, 22); head.writeUInt32LE(16000, 24); head.writeUInt32LE(32000, 28); head.writeUInt16LE(2, 32); head.writeUInt16LE(16, 34); head.write("data", 36); head.writeUInt32LE(all.length, 40);
  writeFileSync(heard, Buffer.concat([head, all]));
  const words = spawnSync(join(ai, "whisper\\Release\\whisper-cli.exe"), ["-m", join(ai, "models\\ggml-base-q5_1.bin"), "-f", heard, "-l", "en", "-nt", "-np"], { encoding: "utf8" }).stdout.trim();
  assert.match(words, /^\W*(hey|hi|page|paige)[\s\S]*what is the capital of Japan\W*$/i, words);
  assert.ok(!/harvest/i.test(words), words);
  assert.ok((await app.text()).includes("Voice goes to Google"));
  live.heard("Hey Jarvis, what is the capital of Japan?");
  live.send({ serverContent: { outputTranscription: { text: "Tokyo." }, generationComplete: true, turnComplete: true } });
  const answered = performance.now();
  await until("the end of the conversation", async () => !(await app.text()).includes("Voice goes to Google"), 45000);
  console.log(`3  with Google: ${(sizes[0] / 32000).toFixed(1)} s said before the connection came first ("${words}"), and the conversation ended ${((performance.now() - answered) / 1000).toFixed(0)} s after the last word`);
  await until("him to wait again", async () => /Hey JARVIS/.test(await app.text()), 20000);
  assert.ok(!/quiet for a while/.test(await app.text()));
  assert.deepEqual(app.errors, []);
  live.close();
} catch (e) { failed = e; if (app) console.error(await app.text().catch(() => ""), JSON.stringify((await app.invoke("tasks").catch(() => [])).slice(0, 3))); }
await app?.close();
rmSync(own, { recursive: true, force: true });
if (failed) { console.error(failed); process.exit(1); }
console.log("PASS");
process.exit(0);
