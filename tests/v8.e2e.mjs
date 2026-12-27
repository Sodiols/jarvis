// The companion of the real app with the test editor beside it: typing, talking, correcting, muting, stopping. Everything
// happens on a desktop nobody sees, with a pretend Google and a throwaway data folder. Run: tests/v8.sh
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const exe = resolve(process.env.JARVIS_EXE), editor = process.env.JARVIS_EDITOR, shots = process.env.JARVIS_SHOTS;
const dir = mkdtempSync(join(tmpdir(), "jarvis-v8-")), port = 9377, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, ai_enabled: false, key_open: "ctrl+alt+f5", key_talk: "ctrl+alt+f6", key_ask: "ctrl+alt+f7", key_stop: "ctrl+alt+f8" }));
const until = async (what, check, ms = 15000) => { let last; for (const end = Date.now() + ms; Date.now() < end; await sleep(20)) { try { const v = await check(); if (v) return v; } catch (e) { last = e; } } throw new Error(`Timed out waiting for ${what}${last ? `: ${last.message}` : ""}`); };

/** Just enough WebSocket to be Google for one conversation. */
const google = { got: [], sound: 0, socket: null,
  send(message) { const body = Buffer.from(JSON.stringify(message)), size = body.length < 126 ? Buffer.from([body.length]) : Buffer.from([126, body.length >> 8, body.length & 255]); this.socket.write(Buffer.concat([Buffer.from([0x82]), size, body])); },
  heard(text) { this.send({ serverContent: { inputTranscription: { text } } }); },
  call(id, name, args) { this.send({ toolCall: { functionCalls: [{ id, name, args }] } }); } };
const pretend = createServer((q, a) => { q.resume(); a.writeHead(429).end("quota"); }).on("upgrade", (request, socket) => {
  google.socket = socket; socket.on("error", () => {});
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${createHash("sha1").update(request.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64")}\r\n\r\n`);
  let left = Buffer.alloc(0);
  socket.on("data", (data) => {
    left = Buffer.concat([left, data]);
    while (left.length > 6) {
      let size = left[1] & 127, at = 2;
      if (size === 126) { size = left.readUInt16BE(2); at = 4; } else if (size === 127) { if (left.length < 10) return; size = Number(left.readBigUInt64BE(2)); at = 10; }
      if (left.length < at + 4 + size) return;
      const mask = left.subarray(at, at + 4), body = Buffer.from(left.subarray(at + 4, at + 4 + size)).map((b, i) => b ^ mask[i & 3]), kind = left[0] & 15;
      left = left.subarray(at + 4 + size);
      if (kind !== 1) continue;
      const message = JSON.parse(body.toString());
      if (message.realtimeInput?.audio) google.sound++; else google.got.push(message);
    }
  });
});
await new Promise((ready) => pretend.listen(0, "127.0.0.1", ready));

const log = join(dir, "editor.log");
writeFileSync(log, "");
const target = spawn(editor, ["kind=number", "contrast=30", "delay=250", "title=JARVIS app test", `log=${log}`], { stdio: ["pipe", "ignore", "ignore"] });
const done = () => readFileSync(log, "utf8").split(/\r?\n/).filter((l) => /^[ab]\d=/.test(l));
const app = spawn(exe, ["--startup"], { stdio: "ignore", env: { ...process.env, JARVIS_BESIDE: "1", JARVIS_DATA_DIR: dir, JARVIS_GOOGLE_ADDRESS: `http://127.0.0.1:${pretend.address().port}`, JARVIS_LIVE_ADDRESS: `ws://127.0.0.1:${pretend.address().port}/live`, WEBVIEW2_USER_DATA_FOLDER: join(dir, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --use-fake-ui-for-media-stream --use-fake-device-for-media-stream` } });
let failed;
try {
  const page = await until("the companion", async () => (await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(3000) })).json()).find((t) => t.type === "page" && t.url.includes("?companion")), 40000);
  const socket = new WebSocket(page.webSocketDebuggerUrl), waiting = new Map(), errors = []; let next = 0;
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  socket.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); } else if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text); };
  const cdp = (method, params = {}) => new Promise((ok) => { waiting.set(++next, (m) => ok(m.result ?? m)); socket.send(JSON.stringify({ id: next, method, params })); });
  await cdp("Runtime.enable");
  const js = async (expression) => { const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? JSON.stringify(r.exceptionDetails.exception?.value)); return r.result?.value; };
  const invoke = (name, args = {}) => js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)})`);
  const emit = (event, payload) => js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: ${JSON.stringify(event)}, payload: ${JSON.stringify(payload)} })`);
  const text = () => js(`document.querySelector('[data-testid=companion]')?.innerText ?? ''`);
  const shows = async (part, ms = 12000) => { try { await until(`"${part}" in the companion`, async () => (await text()).includes(part), ms); } catch (e) { const t = (await invoke("tasks"))[0]; throw new Error(`${e.message}\nIt shows: ${await text()}\nLast: ${JSON.stringify(t)}\nEditor: ${readFileSync(log, "utf8")}`); } };
  const picture = async (name) => { if (shots) writeFileSync(join(resolve(shots), name), Buffer.from((await cdp("Page.captureScreenshot", { format: "png" })).data, "base64")); };
  const press = (label) => js(`(() => { const b = document.querySelector('[aria-label="${label}"]'); if (!b) throw new Error('no button ${label}: ' + [...document.querySelectorAll('button')].map((x) => x.ariaLabel)); b.click(); })()`);
  const field = `document.querySelector('[aria-label="Ask JARVIS"]')`;
  const write = (words) => js(`(() => { const i = ${field}; Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, ${JSON.stringify(words)}); i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  /** Sends what is written, and says after how many milliseconds something on the companion changed. */
  const enter = () => js(`new Promise((ok) => { const box = document.querySelector('[data-testid=companion]'), from = performance.now(); const look = new MutationObserver(() => { look.disconnect(); requestAnimationFrame(() => ok(performance.now() - from)); }); look.observe(box, { subtree: true, childList: true, characterData: true, attributes: true }); ${field}.form.requestSubmit(); })`);
  const type = async (words) => { if (!(await js(`!!${field}`))) { await emit("companion", true); await until("the text field", () => js(`!!${field}`)); } await write(words); return enter(); };
  const last = async () => (await invoke("tasks"))[0];
  await until("the editor", () => readFileSync(log, "utf8").includes("ready"), 20000);
  await until("the start", () => js(`!!document.querySelector('.pill .pill-button')`));

  // 1. The owner's example, typed into the companion.
  const feedback = [];
  feedback.push(await type("Lower the contrast by ten."));
  await shows("Contrast is now 20.");
  feedback.push(await type("Actually, only five down from the original. Leave exposure alone."));
  await shows("Contrast is now 25.");
  await picture("typed.png");
  assert.deepEqual(done(), ["a0=20", "a0=25"]);
  console.log(`1  typed and corrected: ${done().join(", ")}`);

  // 2. What he can't do yet is said, not faked, and a question isn't an edit.
  feedback.push(await type("raise the sharpness by five"));
  await shows(`can't find "sharpness"`);
  feedback.push(await type("Where do I adjust the contrast on this clip?"));
  await until("the answer", async () => { const t = await last(); return t.tool === "screen.point" && t.completed_at; });
  assert.equal(done().length, 2);
  console.log("2  an honest refusal, and showing changes nothing");

  // 3. Typing survives a change of mind about how to ask.
  await emit("companion", true);
  await until("the text field", () => js(`!!${field}`));
  await write("half a thought");
  await emit("companion", false);
  await until("no text field", async () => !(await js(`!!${field}`)));
  await emit("companion", true);
  await until("the draft", () => js(`${field}?.value === 'half a thought'`));
  await write("");
  console.log("3  a draft is still there after switching");

  // 4. Talking: what is open is shown, muting closes only the microphone, and spoken and typed words change the same thing.
  await emit("config", await invoke("set_google_key", { key: "pretend-key-000000000088" }));
  await emit("key", true);
  await emit("companion", false);
  await until("Google to be ready", () => js(`document.querySelector('.talk')?.getAttribute('aria-label') === 'Start talking'`));
  await emit("talk", true); await emit("talk", false);
  await until("the connection", () => google.got.some((m) => m.setup));
  google.send({ setupComplete: {} });
  await shows("Mic on"); await shows("Voice goes to Google");
  await until("sound", () => google.sound > 5);
  await picture("talking.png");
  await press("Mute the microphone");
  await shows("Mic muted");
  await sleep(300); const quiet = google.sound; await sleep(700);
  assert.equal(google.sound, quiet, "sound went out although the microphone is muted");
  // Typing works with a closed microphone, in the same conversation.
  await type("what do you make of these colours");
  await until("the typed words", () => google.got.some((m) => m.realtimeInput?.text === "what do you make of these colours"));
  google.send({ serverContent: { outputTranscription: { text: "Rather warm." }, turnComplete: true } });
  await press("Unmute the microphone");
  await until("sound again", () => google.sound > quiet + 3);
  console.log("4  talking: signs, muting, and typing into the conversation");

  // 5. Spoken, then corrected by typing. Then a claim without anything behind it.
  google.heard("Raise the exposure by eight.");
  google.call("a", "change_value", { changes: [{ control: "Exposure", by: 8 }] });
  await until("the spoken change", () => done().includes("b0=20"));
  await until("its result", () => google.got.some((m) => JSON.stringify(m.toolResponse ?? "").includes("Done. Exposure is now 20.")));
  google.send({ serverContent: { outputTranscription: { text: "Exposure is now 20." }, turnComplete: true } });
  await type("no, only two up");
  await until("the typed correction", () => done().includes("b0=14"));
  await until("the conversation to hear of it", () => google.got.some((m) => m.clientContent?.turnComplete === false && JSON.stringify(m).includes("Exposure is now 14")));
  google.heard("Now lower the contrast by three.");
  google.send({ serverContent: { outputTranscription: { text: "Done, it's lower now." }, turnComplete: true } });
  await shows("I haven't done that");
  assert.ok(!(await text()).includes("lower now"));
  assert.deepEqual(done(), ["a0=20", "a0=25", "b0=20", "b0=14"]);
  console.log("5  one session for both, and no claim without evidence");

  // 6. The shared view shows its sign only while it is on.
  await emit("config", await invoke("change_config", { change: { screen_live: true } }));
  await shows("Google sees this window");
  await emit("config", await invoke("change_config", { change: { screen_live: false } }));
  await until("the sign to go", async () => !(await text()).includes("Google sees this window"));
  console.log("6  a shared view always has its sign");

  // 7. Stop ends the work and not the conversation.
  await type("set the contrast to 60 and the exposure to 70");
  await until("the first change on its way", () => readFileSync(log, "utf8").includes("asked 60"));
  const began = performance.now();
  await press("Stop this");
  await until("the stop", async () => (await invoke("tasks")).find((t) => t.tool === "input.set").status === "CANCELLED");
  const stopped = performance.now() - began;
  await sleep(900);
  assert.ok(!readFileSync(log, "utf8").includes("asked 70"), "something was sent after the stop");
  assert.ok((await text()).includes("Mic on"), "the conversation ended too");
  console.log("7  Stop ends only the work");
  assert.deepEqual(errors, []);
  feedback.sort((a, b) => a - b);
  console.log(`ms visible after sending: ${feedback.map(Math.round).join(", ")}; stop, from the click to the record: ${Math.round(stopped)}`);
} catch (e) { failed = e; }
app.kill(); target.kill();
spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
await sleep(500);
try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { /* the browser part may still hold a file */ }
pretend.closeAllConnections(); pretend.close();
if (existsSync(dir)) spawnSync("cmd", ["/c", "rmdir", "/s", "/q", dir], { stdio: "ignore" });
if (failed) { console.error(failed); process.exit(1); }
console.log("PASS");
process.exit(0);
