// Drives the real release app through its own WebView2, using a throwaway data folder.
// Run: npm run test:app   (after: npx tauri build --no-bundle)
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const exe = resolve(process.env.JARVIS_EXE ?? "src-tauri/target/release/jarvis.exe");
const shots = process.argv[2];
const dir = mkdtempSync(join(tmpdir(), "jarvis-e2e-"));
// Quiet until the test of reading aloud.
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, own_voice: false }));
const files = join(dir, "files");
for (let i = 0; i < 40; i++) {
  mkdirSync(join(files, `d${i}`), { recursive: true });
  for (let j = 0; j < 100; j++) writeFileSync(join(files, `d${i}`, `note-${i}-${j}.txt`), "");
}
// What the pretend microphone hears: a second of silence, then a request no fixed phrase covers.
const speech = join(dir, "speech.wav");
const spokenOk = spawnSync("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Speech
  $f = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(48000, 'Sixteen', 'Mono')
  $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile($env:OUT, $f)
  $p = New-Object System.Speech.Synthesis.PromptBuilder; $p.AppendBreak([TimeSpan]::FromMilliseconds(600))
  $p.AppendText("I have to pick up the cake from the bakery tomorrow at four."); $p.AppendBreak([TimeSpan]::FromSeconds(20)); $s.Speak($p); $s.Dispose()`],
  { env: { ...process.env, OUT: speech } });
assert.equal(spokenOk.status, 0, "could not make the test recording");
const port = 9333;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, check, ms = 15000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) {
    const value = await check().catch(() => undefined);
    if (value) return value;
  }
  throw new Error(`Timed out waiting for ${what}`);
};

/** A pretend Google on this computer: just enough WebSocket to hold one conversation. */
const google = { received: [], sound: 0, loudest: 0, asked: "", socket: null, address: "",
  send(message) { this.frame(2, Buffer.from(JSON.stringify(message))); },
  close(code, reason) { this.frame(8, Buffer.concat([Buffer.from([code >> 8, code & 255]), Buffer.from(reason)])); },
  frame(kind, body) {
    const size = body.length < 126 ? Buffer.from([body.length]) : body.length < 65536 ? Buffer.from([126, body.length >> 8, body.length & 255]) : (() => { const b = Buffer.alloc(9); b[0] = 127; b.writeBigUInt64BE(BigInt(body.length), 1); return b; })();
    this.socket.write(Buffer.concat([Buffer.from([0x80 | kind]), size, body]));
  } };
/** What typed requests to the pretend Google get back, in order, and what they sent. */
const typed = { answers: [], received: [] };
const pretend = createServer((request, response) => {
  let body = "";
  request.on("data", (d) => { body += d; }).on("end", () => {
    typed.received.push(JSON.parse(body));
    const parts = typed.answers.shift();
    if (!parts) { response.writeHead(429).end("quota"); return; }
    response.writeHead(200, { "Content-Type": "text/event-stream" });
    for (const p of parts) response.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [p] } }] })}\r\n\r\n`);
    response.end();
  });
}).on("upgrade", (request, socket) => {
  Object.assign(google, { socket, asked: request.url, received: [], sound: 0 });
  socket.on("error", () => {});
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${createHash("sha1").update(request.headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest("base64")}\r\n\r\n`);
  let left = Buffer.alloc(0);
  socket.on("data", (data) => {
    left = Buffer.concat([left, data]);
    while (left.length > 6) {
      let size = left[1] & 127, at = 2;
      if (size === 126) { size = left.readUInt16BE(2); at = 4; } else if (size === 127) { if (left.length < 10) return; size = Number(left.readBigUInt64BE(2)); at = 10; }
      if (left.length < at + 4 + size) return;
      const mask = left.subarray(at, at + 4), body = Buffer.from(left.subarray(at + 4, at + 4 + size)).map((b, i) => b ^ mask[i & 3]);
      const kind = left[0] & 15;
      left = left.subarray(at + 4 + size);
      if (kind !== 1) continue;
      const message = JSON.parse(body.toString());
      const pcm = message.realtimeInput?.audio?.data;
      if (!pcm) { google.received.push(message); continue; }
      const samples = Buffer.from(pcm, "base64");
      google.sound += samples.length / 2;
      for (let i = 0; i < samples.length; i += 2) google.loudest = Math.max(google.loudest, Math.abs(samples.readInt16LE(i)));
    }
  });
});
await new Promise((ready) => pretend.listen(0, "127.0.0.1", ready));
google.address = `ws://127.0.0.1:${pretend.address().port}/live`;

async function launch() {
  const began = performance.now();
  const app = spawn(exe, {
    env: { ...process.env, JARVIS_DATA_DIR: dir, JARVIS_TEST_MODE: "1", JARVIS_LIVE_ADDRESS: google.address, JARVIS_GOOGLE_ADDRESS: google.address.replace("ws:", "http:").replace("/live", ""), WEBVIEW2_USER_DATA_FOLDER: join(dir, "webview"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --use-fake-device-for-media-stream --use-fake-ui-for-media-stream --use-file-for-fake-audio-capture="${speech}"` },
    stdio: "ignore",
  });
  const pages = async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter((t) => t.type === "page" && t.webSocketDebuggerUrl);
  const main = await attach(app, await until("the window", async () => (await pages()).find((t) => t.url.endsWith("tauri.localhost/"))));
  // The small window over the desktop is a page of its own.
  main.small = await attach(app, await until("the companion", async () => (await pages()).find((t) => t.url.includes("companion"))));
  main.pages = pages;
  await until("the interface", () => main.js(`!!document.querySelector('.home')`));
  main.startupMs = Math.round(performance.now() - began);
  await until("the companion's interface", () => main.small.js(`!!document.querySelector('[data-testid=companion]')`));
  // A real window invites real clicks, which would derail the test. The test's own input doesn't come through Windows.
  const locked = spawnSync("powershell", ["-NoProfile", "-Command", `
    Add-Type 'using System; using System.Runtime.InteropServices; public class L {
      public delegate bool F(IntPtr h, IntPtr l);
      [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l);
      [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
      [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
      [DllImport("user32.dll")] static extern bool EnableWindow(IntPtr h, bool on);
      public static int Lock(uint pid) { int n = 0; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new System.Text.StringBuilder(99); GetWindowText(h, s, 99);
        var t = s.ToString();
        if (p == pid && (t == "JARVIS" || t == "JARVIS companion")) { EnableWindow(h, false); n++; } return true; }, IntPtr.Zero); return n; } }'
    [L]::Lock(${app.pid})`], { encoding: "utf8", timeout: 20000 });
  assert.equal(locked.stdout.trim(), "2", `could not lock the test windows: ${locked.stderr}`);
  return main;
}

/** Everything the test can do with one of JARVIS's pages. */
async function attach(app, page) {
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  let next = 0;
  const waiting = new Map();
  const logs = [];
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); }
    if (m.method === "Runtime.exceptionThrown" || (m.method === "Log.entryAdded" && m.params.entry.level === "error"))
      logs.push(JSON.stringify(m.params).slice(0, 400));
  };
  const cdp = (method, params = {}) => new Promise((ok) => { const id = ++next; waiting.set(id, ok); socket.send(JSON.stringify({ id, method, params })); });
  const js = async (expression) => {
    const { result } = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? "page error");
    return result.result.value;
  };
  await cdp("Runtime.enable");
  await cdp("Log.enable");
  // Fields save when they lose focus, which Chromium only reports in a focused window. Someone may be using another one.
  await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
  const ui = {
    app, js, logs, cdp,
    has: (text) => js(`document.body.innerText.includes(${JSON.stringify(text)})`),
    label: () => js(`document.querySelector('[data-testid=core-label]')?.textContent`),
    click: (name) => js(`(() => { const b = [...document.querySelectorAll('button')].find(b => (b.getAttribute('aria-label') ?? b.textContent).trim() === ${JSON.stringify(name)}); if (!b || b.disabled) throw Error('no button ' + ${JSON.stringify(name)}); b.click(); return true; })()`),
    // Real key events, so the field and form behave as they do for a person.
    async ask(text) {
      // History is newest first, which is what the checks below read.
      if (!["Day", "Memory"].includes(await js(`document.querySelector('nav [aria-current]')?.textContent`))) await ui.settings("History");
      await js(`document.querySelector('[aria-label="Ask JARVIS"]').focus()`);
      await cdp("Input.insertText", { text });
      for (const type of ["rawKeyDown", "char", "keyUp"]) await cdp("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "char" ? "\r" : undefined });
    },
    async settings(section) {
      if (!(await js(`[...document.querySelectorAll('nav button')].some((b) => b.textContent === ${JSON.stringify(section)})`))) { await ui.click("Settings"); await sleep(120); }
      await ui.click(section);
    },
    async main() { await ui.click("Home"); await until("the main screen", () => js(`!!document.querySelector('.home')`)); },
    /** Fills in a setting the way a person does: type, then leave the field. */
    async fill(section, label, value) {
      await ui.settings(section);
      await js(`(() => { const f = document.querySelector('[aria-label=${JSON.stringify(label)}]'); f.focus(); Object.getOwnPropertyDescriptor(Object.getPrototypeOf(f), 'value').set.call(f, ${JSON.stringify(value)}); f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
      await js(`document.activeElement.blur()`);
      await sleep(250);
      assert.equal(await js(`document.querySelector('[aria-label=${JSON.stringify(label)}]').value`), value, `${label} was not kept`);
    },
    async pick(section, label, value) {
      await ui.settings(section);
      await js(`(() => { const f = document.querySelector('[aria-label=${JSON.stringify(label)}]'); f.value = ${JSON.stringify(value)}; f.dispatchEvent(new Event('change', { bubbles: true })); })()`);
      await until(`${label} to be ${value}`, () => js(`document.querySelector('[aria-label=${JSON.stringify(label)}]').value === ${JSON.stringify(value)}`));
      await sleep(250);
    },
    async mouse(type, selector) {
      const { x, y } = await js(`(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
      await cdp("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
    },
    close: () => socket.close(),
    async shot(name) {
      if (!shots) return;
      const { result } = await cdp("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(shots, `${name}.png`), Buffer.from(result.data, "base64"));
    },
    async stop() {
      // The whole tree at once, as in a crash: WebView2's helpers would otherwise hold the data folder open.
      spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"]);
      await until("exit", async () => app.exitCode !== null || app.signalCode !== null); socket.close(); ui.small?.close(); await sleep(800);
    },
  };
  return ui;
}

const task = (ui, n, status) => until(`task ${n} to be ${status}`, () =>
  ui.js(`document.querySelectorAll('[data-testid=task]').length >= ${n} && document.querySelector('[data-testid=task]').dataset.status === ${JSON.stringify(status)}`));

let ui;
let talked = 0;
try {
  ui = await launch();
  console.log(`1  opens as a native window (interface ready in ${ui.startupMs} ms)`);
  await until("live readings", () => ui.js(`document.querySelector('[data-testid=hud-system]')?.innerText.includes('GB free')`));
  await sleep(4500);
  await ui.shot("empty");
  await ui.fill("You", "What you do", "a developer who makes videos");

  await ui.ask("system status");
  await task(ui, 1, "COMPLETED");
  assert(await ui.has("GB in use"));
  assert(await ui.js(`document.querySelector('[data-testid=task] dl').textContent.includes('Read directly from Windows')`));
  console.log("2  runs a safe command and shows how it was checked");

  await ui.ask("remember that I publish on Fridays");
  await task(ui, 2, "COMPLETED");
  await ui.ask("what do you remember about publish");
  await task(ui, 3, "COMPLETED");
  await until("the memory", () => ui.js(`document.querySelector('[data-testid=task]').innerText.includes('I publish on Fridays')`));
  console.log("3  saves and recalls a memory");

  const searchIn = (folder) => ui.fill("Connections", "Files", folder);
  await searchIn(files);
  await ui.ask("find files named note-7-42");
  await task(ui, 4, "COMPLETED");
  assert(await ui.has("note-7-42.txt"));
  console.log("4  searches approved folders");

  // The Windows folder is large enough that the search is still going when Cancel is pressed.
  await searchIn(process.env.SystemRoot);
  await ui.ask("find files named nothing-like-this");
  await until("progress", () => ui.has("items checked"));
  assert.equal(await ui.label(), "Working");
  await ui.shot("working");
  const pressed = performance.now();
  await ui.click("Cancel");
  await task(ui, 5, "CANCELLED");
  console.log(`5  cancels a running task (stopped within ${Math.round(performance.now() - pressed)} ms)`);

  await ui.settings("Day");
  await ui.ask("remind me in 6 seconds to stretch");
  await until("the task", () => ui.js(`document.querySelector('[data-testid=todo]')?.innerText.includes('stretch')`));
  await until("the reminder", () => ui.js(`document.querySelector('[data-testid=due]')?.innerText.includes('stretch')`), 20000);
  await ui.shot("reminder");
  await ui.click("Done");
  await until("it to be finished", () => ui.js(`!document.querySelector('[data-testid=due]') && document.querySelector('[data-testid=todo]').innerText.includes('finished')`));
  console.log("5b a reminder fires on time and can be finished");

  assert.equal(await ui.small.js(`speechSynthesis.getVoices().some(v => v.localService && v.lang.startsWith('en'))`), true, "no local English voice");
  await ui.pick("Voice", "How I answer", "both");
  await ui.settings("History");
  await ui.ask("brief me");
  await until("speech", async () => (await ui.label()) === "Speaking" && ui.small.js("speechSynthesis.speaking"));
  await ui.shot("briefing");
  const spoke = performance.now();
  await ui.js(`window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))`);
  await until("silence", async () => (await ui.label()) !== "Speaking" && !(await ui.small.js("speechSynthesis.speaking")));
  console.log(`5c reads a briefing aloud and stops when asked (within ${Math.round(performance.now() - spoke)} ms)`);

  const shop = join(dir, "work", "shop");
  mkdirSync(shop, { recursive: true });
  writeFileSync(join(shop, "index.html"), "");
  assert.equal(spawnSync("git", ["init", "-q", "-b", "main", shop]).status, 0);
  await ui.ask("my project");
  await task(ui, 9, "FAILED");
  await ui.shot("choose");
  await ui.click("Choose project folder");
  // Fills in Windows' own folder dialog, as a person would.
  const picked = spawnSync("powershell", ["-NoProfile", "-Command", `
    Add-Type 'using System; using System.Runtime.InteropServices; public class D {
      [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
      [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
      [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
      [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
      [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); }'
    for ($i = 0; $i -lt 150; $i++) {
      $h = [D]::FindWindow('#32770', 'Choose the folder that holds your projects')
      if ($h -ne 0 -and [D]::GetDlgItem($h, 1152) -ne 0) { break }
      Start-Sleep -Milliseconds 200
    }
    if ($h -eq 0) { 'no dialog'; exit }
    if ($i -gt 25) { [Console]::Error.WriteLine("the folder dialog took $($i * 0.2) seconds") }
    Start-Sleep -Milliseconds 500
    [void][D]::SendMessage([D]::GetDlgItem($h, 1152), 0x0C, 0, $env:PICK)
    [void][D]::PostMessage([D]::GetDlgItem($h, 1), 0xF5, 0, 0)
    'ok'`], { encoding: "utf8", timeout: 50000, env: { ...process.env, PICK: join(dir, "work") } });
  assert.equal(picked.stdout.trim(), "ok", picked.stderr);
  if (picked.stderr) console.log("   note:", picked.stderr.trim());
  await task(ui, 10, "COMPLETED");
  assert(await ui.has("shop is on main with no commits yet, with 1 uncommitted change."));
  await ui.shot("projects");
  await ui.click("Handover for shop");
  await task(ui, 11, "COMPLETED");
  assert(await ui.js(`document.querySelector('[data-testid=task] pre').textContent.includes('new: index.html')`));
  await ui.js(`document.querySelector('[data-testid=task] pre').closest('details').open = true`);
  await ui.shot("handover");
  console.log("5d one click picks the project folder and reruns the request; writes a handover");

  if (await ui.js(`!!document.querySelector('[aria-label="Hold to talk"]')`)) {
    await ui.main();
    const button = '.composer [aria-label="Hold to talk"]';
    await ui.mouse("mousePressed", button);
    await until("listening", async () => (await ui.label()) === "Listening");
    await sleep(2500);
    await ui.shot("listening");
    // Long enough for the whole sentence, even when the computer is busy.
    await sleep(5000);
    await ui.mouse("mouseReleased", button);
    const released = performance.now();
    await until("him to hear it", () => ui.js(`document.querySelector('[data-testid=hud-turn]').innerText.toLowerCase().includes('bakery')`), 60000);
    const heard = Math.round(performance.now() - released);
    await until("him to act on it", () => ui.js(`document.querySelector('[data-testid=hud-turn]').innerText.includes("I'll remind you to")`), 60000);
    const acted = Math.round(performance.now() - released);
    await until("a spoken answer", () => ui.small.js("speechSynthesis.speaking"));
    await ui.shot("talk");
    console.log(`5e hears speech (${heard} ms), sets the reminder it asked for (${acted} ms) and answers aloud:`, await ui.js(`document.querySelector('[data-testid=hud-turn]').innerText.replace(/\\s+/g, ' ')`));
    await ui.settings("History");
    await ui.ask("what can you help me with?");
    await until("a chat answer", () => ui.js(`(() => { const t = document.querySelector('[data-testid=task]'); return t.innerText.startsWith('what can you help me with') && t.dataset.status === 'COMPLETED'; })()`), 60000);
    console.log("5f chats:", await ui.js(`document.querySelector('[data-testid=task] p + p, [data-testid=task] > p').textContent`));
    await ui.ask("delete task 2");
    await until("approval", () => ui.js(`!!document.querySelector('[data-testid=approval]')`));
    await ui.click("Allow once");
    await until("it to be deleted", () => ui.has("Task 2 is deleted."));
    talked = 3;
  }

  await ui.ask("forget 1");
  await until("approval", () => ui.js(`!!document.querySelector('[data-testid=approval]')`));
  assert.equal(await ui.label(), "Needs your answer");
  await until("the memory in the question", () => ui.js(`document.querySelector('[data-testid=approval]').innerText.includes('I publish on Fridays')`));
  await ui.shot("approval");
  await ui.click("No");
  await task(ui, 12 + talked, "CANCELLED");
  console.log("6  asks before deleting, and No means no");

  await ui.settings("Usage");
  await until("readings", () => ui.js(`document.querySelector('[data-testid=system]')?.innerText.includes('JARVIS itself')`));
  await sleep(3500);
  await ui.shot("system");
  console.log("7  shows live system readings:", (await ui.js(`document.querySelector('[data-testid=system]').innerText`)).replace(/\s*\n\s*/g, " | "));
  const own = Number(await ui.js(`document.querySelector('[data-testid=system]').innerText.match(/(\\d+) processes/)[1]`));
  assert(own >= 2 && own <= 15, `JARVIS counted ${own} processes as its own`);
  for (const s of ["Start", "You", "AI", "Offline", "Screen", "Behaviour", "About"]) { await ui.settings(s); assert((await ui.js(`document.querySelector('main').innerText.length`)) > 60, `${s} is empty`); }
  await ui.settings("Permissions");
  await ui.shot("permissions");

  const KEY = "pretend-key-for-testing-00000";
  await ui.settings("AI");
  await ui.js(`document.querySelector('[aria-label="Google key"]').focus()`);
  await ui.cdp("Input.insertText", { text: KEY });
  await ui.click("Save key");
  await until("the key to be stored", () => ui.has("Stored in Windows"));
  assert(!(await ui.js("document.documentElement.outerHTML")).includes(KEY), "the key is still on the page");
  assert(!readFileSync(join(dir, "config.json"), "utf8").includes(KEY), "the key is in the settings file");
  await ui.main();
  assert(await ui.has("Thinking with Google"));
  await ui.mouse("mousePressed", '.composer [aria-label="Start talking"]');
  await ui.mouse("mouseReleased", '.composer [aria-label="End conversation"], .composer [aria-label="Start talking"]');
  const setup = await until("the call", async () => google.received.find((m) => m.setup));
  assert.equal(google.asked, `/live?key=${KEY}`);
  assert.match(setup.setup.systemInstruction.parts[0].text.split("\n")[0], /a developer who makes videos/);
  assert(!JSON.stringify(setup).includes("I publish on Fridays"), "a memory was sent without being asked for");
  assert.deepEqual(setup.setup.inputAudioTranscription.languageCodes, ["en-IN", "en-US"], "the transcript must be English");
  google.send({ setupComplete: {} });
  await until("listening", async () => (await ui.label()) === "Listening");
  assert(await ui.has("Your voice is going to Google"));
  await until("microphone sound to arrive", async () => google.sound > 32000 && google.loudest > 2000, 12000);
  google.send({ serverContent: { inputTranscription: { text: "Add buy flour to my list" } } });
  google.send({ toolCall: { functionCalls: [{ id: "1", name: "add_task", args: { task: "buy flour" } }] } });
  const did = await until("the action's result", async () => google.received.find((m) => m.toolResponse));
  assert(did.toolResponse.functionResponses[0].response.result.startsWith("Done. Added."));
  const tone = Buffer.alloc(24000 * 2 * 4);
  for (let i = 0; i < tone.length / 2; i++) tone.writeInt16LE(Math.sin(i / 12) * 6000, i * 2);
  google.send({ serverContent: { modelTurn: { parts: [{ inlineData: { mimeType: "audio/pcm;rate=24000", data: tone.toString("base64") } }] }, outputTranscription: { text: "Flour it is. Planning a cake, are we?" }, generationComplete: true } });
  await until("him to speak", async () => (await ui.label()) === "Speaking");
  await until("his words", () => ui.js(`document.querySelector('[data-testid=captions]').innerText.includes('Flour it is')`));
  await sleep(500);
  await ui.shot("live");
  const cut = performance.now();
  google.send({ serverContent: { interrupted: true } });
  await until("him to stop", async () => (await ui.label()) === "Listening");
  const quiet = Math.round(performance.now() - cut);
  google.close(1011, "You exceeded your current quota");
  await until("the offline voice", () => ui.js(`!!document.querySelector('.composer [aria-label="Hold to talk"]')`));
  assert(await ui.small.has("free allowance is used up"));
  await ui.settings("Usage");
  await until("usage", () => ui.has("1 conversation,"));
  await ui.settings("AI");
  await ui.click("Delete key");
  await until("the key to be gone", () => ui.js(`!!document.querySelector('[aria-label="Google key"]')`));
  console.log(`7b talks through a pretend Google: sound both ways, an action, interrupted in ${quiet} ms, then falls back to offline`);
  talked += 1;

  await ui.click("Stop everything");
  await until("paused", async () => (await ui.label()) === "Paused");
  assert(await ui.js(`document.querySelector('[aria-label="Ask JARVIS"]').disabled`));
  assert.deepEqual(ui.logs, [], "page errors");
  // Only this copy's own AI counts: the owner's JARVIS may be running one too.
  const ais = (whose) => spawnSync("powershell", ["-NoProfile", "-Command", `(Get-CimInstance Win32_Process -Filter "Name='llama-server.exe'${whose}").ProcessId`], { encoding: "utf8" }).stdout.trim().split(/\s+/).filter(Boolean);
  const awake = ais(` and ParentProcessId=${ui.app.pid}`);
  await ui.stop();
  const left = ais("");
  assert(!awake.some((id) => left.includes(id)), "the AI kept running after JARVIS was killed");

  ui = await launch();
  await ui.settings("History");
  assert.equal(await ui.label(), "Paused");
  assert.equal(await ui.js(`document.querySelectorAll('[data-testid=task]').length`), 12 + talked);
  await ui.click("Resume");
  await until("ready", async () => (await ui.label()) === "Ready");
  await ui.settings("Memory");
  await until("the memory", () => ui.has("I publish on Fridays"));
  await ui.shot("memory");
  console.log(`8  keeps history, memory and the paused state after being closed (reopened in ${ui.startupMs} ms)`);

  await ui.click("Forget memory 1");
  await until("approval", () => ui.js(`!!document.querySelector('[data-testid=approval]')`));
  await ui.click("Allow once");
  await until("it to be gone", () => ui.has("Nothing saved yet"));
  await ui.settings("History");
  assert(!(await ui.has("I publish on Fridays")), "a forgotten memory is still in the history");
  await ui.shot("activity");
  console.log("9  forgets completely once allowed");

  // From here on the command center is closed and only the companion is left.
  const small = ui.small;
  const native = (script, env = {}) => {
    const run = spawnSync("powershell", ["-NoProfile", "-Command", `
      Add-Type 'using System; using System.Text; using System.Runtime.InteropServices; public class W {
        public delegate bool F(IntPtr h, IntPtr l); public struct R { public int L, T, Ri, B; }
        [DllImport("user32.dll")] public static extern bool EnumWindows(F f, IntPtr l);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
        [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
        [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
        [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
        [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
        [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
        [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
        public static IntPtr Find(uint pid, string title) { IntPtr found = IntPtr.Zero; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(99); GetWindowText(h, s, 99); if (p == pid && s.ToString() == title) found = h; return true; }, IntPtr.Zero); return found; } }'
      $small = [W]::Find(${ui.app.pid}, 'JARVIS companion'); $big = [W]::Find(${ui.app.pid}, 'JARVIS')
      function Shown { [W]::IsWindowVisible($small) }
      function Wait([scriptblock]$what, [int]$tenths) { for ($i = 0; $i -lt $tenths; $i++) { if (& $what) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
      function Keys { foreach ($k in $args) { [W]::keybd_event($k, 0, 0, [UIntPtr]::Zero) }; [array]::Reverse($args); foreach ($k in $args) { [W]::keybd_event($k, 0, 2, [UIntPtr]::Zero) } }
      ${script}`], { encoding: "utf8", timeout: 40000, env: { ...process.env, ...env } });
    return run.stdout.trim() || run.stderr;
  };
  // With another JARVIS running, as when testing a copy, that one owns the keys.
  const mine = process.env.JARVIS_EXE === undefined;
  assert.equal(native(`if (Shown) { 'ok' } else { 'hidden' }`), "ok", "the companion was not on the desktop after JARVIS started");
  await small.click("Hide");
  await until("him to hide", async () => native(`if (Shown) { 'shown' } else { 'ok' }`) === "ok");
  await ui.ask("remind me in 5 seconds to look up");
  await until("the reminder to be saved", () => ui.has("I'll remind you to look up"));
  assert.equal(native(`
    [void][W]::PostMessage($big, 0x10, 0, 0)
    if (-not (Wait { [W]::Find(${ui.app.pid}, 'JARVIS') -eq 0 } 30)) { 'the command center did not close'; exit }
    $front = [W]::GetForegroundWindow()
    if (-not (Wait { Shown } 140)) { 'the reminder did not show the companion'; exit }
    Start-Sleep -Milliseconds 300
    if ([W]::GetForegroundWindow() -eq $small) { 'the reminder took the keyboard'; exit }
    'ok'`), "ok");
  await until("the reminder", () => small.js(`document.querySelector('[data-testid=due]').innerText.includes('look up')`));
  await small.click("Dismiss");
  console.log("9b closing the command center leaves JARVIS running; a reminder shows the companion without taking the keyboard");

  const say = async (text) => {
    // Opens the field without taking the real keyboard, which someone may be using.
    await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'companion', payload: true })`);
    await until("the field", () => small.js(`!!document.querySelector('[aria-label="Ask JARVIS"]')`));
    await small.js(`document.querySelector('[aria-label="Ask JARVIS"]').focus()`);
    await small.cdp("Input.insertText", { text });
    for (const type of ["rawKeyDown", "char", "keyUp"]) await small.cdp("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "char" ? "\r" : undefined });
  };
  const line = (want) => until(`"${want}"`, () => small.js(`document.querySelector('[data-testid=companion]').innerText.includes(${JSON.stringify(want)})`), 25000);
  const box = () => JSON.parse(native(`$r = New-Object W+R; [void][W]::GetWindowRect($small, [ref]$r); '{"w":' + ($r.Ri - $r.L) + ',"h":' + ($r.B - $r.T) + ',"style":' + [W]::GetWindowLong($small, -20) + '}'`));

  await small.js(`window.__TAURI_INTERNALS__.invoke('set_google_key', { key: ${JSON.stringify(KEY)} }).then((c) => Promise.all([window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'config', payload: c }), window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'key', payload: true })]))`);
  // Until the reminder's card is gone and the window has followed.
  await until("the window to shrink", async () => box().h < 100);
  const compact = box();
  typed.answers.push([{ text: "An API is a contract between two programs." }, { text: "\n\n## How it works\n\n| Part | Job |\n|---|---|\n| Client | asks |\n\n```js\nconst r = await fetch(\"/weather\") // ask\n```\n\nCost is $n^2$. <script>alert(1)</script> [docs](https://example.com)" }]);
  await say("Explain what an API is.");
  await line("How it works");
  await until("the formula", () => small.js(`!!document.querySelector('[data-testid=answer] math')`));
  assert(await small.js(`!!document.querySelector('.md td') && !!document.querySelector('.c-word') && !document.querySelector('.md script')`));
  await until("him to read the opening aloud", () => small.js("speechSynthesis.speaking"));
  await sleep(600);
  const open = box();
  assert(open.h > compact.h + 150, `the window did not grow: ${compact.h} to ${open.h}`);
  assert(open.style & 0x08000000, "the companion can take the keyboard from other programs");
  await small.shot("companion-answer");
  typed.answers.push([{ text: "It is a waiter between you and the kitchen." }]);
  await say("Explain that more simply.");
  await line("waiter");
  assert(JSON.stringify(typed.received.at(-1).contents).includes("a contract between two programs"), "the follow-up did not know what came before");
  await say("close the explanation");
  await until("the answer to close", () => small.js(`!document.querySelector('[data-testid=answer]')`));
  assert(box().h < open.h - 100, "the window stayed large");
  console.log("9c writes an answer over the desktop with a table, code and formula, reads its opening aloud, and understands a follow-up");

  await say("start recording my screen");
  await until("the recording sign", () => small.js(`!!document.querySelector('[data-testid=recording]')`));
  await sleep(2500);
  await small.shot("companion-recording");
  await say("hide jarvis");
  await sleep(600);
  assert.equal(native(`if (Shown) { 'ok' } else { 'hidden' }`), "ok", "the recording sign was hidden while recording");
  await say("stop recording");
  await line("Your recording is saved");
  const saved = await small.js(`window.__TAURI_INTERNALS__.invoke('tasks').then((l) => l.find((t) => t.tool === 'record.stop'))`);
  assert.match(saved.evidence, /plays for [2-9]/);
  rmSync(saved.data.path);
  await say("hide jarvis");
  await until("him to hide", async () => native(`if (Shown) { 'shown' } else { 'ok' }`) === "ok");
  console.log("9d records the screen with a visible sign, finishes a file that plays, and hides when told:", saved.evidence);

  if (mine) {
    assert.equal(native(`
      Keys 0x11 0x12 0x4A
      if (-not (Wait { [W]::Find(${ui.app.pid}, 'JARVIS') -ne 0 } 60)) { 'Ctrl+Alt+J did not open the command center'; exit }
      $big = [W]::Find(${ui.app.pid}, 'JARVIS'); Start-Sleep -Milliseconds 800; [void][W]::PostMessage($big, 0x10, 0, 0); Start-Sleep -Milliseconds 500
      Keys 0x11 0x12 0x48
      if (-not (Wait { Shown } 20)) { 'Ctrl+Alt+H did not show the companion'; exit }
      'ok'`), "ok");
    await until("the typing field", () => small.js(`!!document.querySelector('[aria-label="Ask JARVIS"]')`));
    console.log("9e Ctrl+Alt+J opens the command center and Ctrl+Alt+H the companion");
  }

  const second = spawnSync(exe, { env: { ...process.env, JARVIS_DATA_DIR: dir }, timeout: 10000 });
  assert.equal(second.error, undefined, "a second copy kept running");
  console.log("10 a second launch hands over to the first");

  await small.js(`Promise.resolve(window.__TAURI_INTERNALS__.invoke('plugin:shell|execute', {})).then(() => 'allowed', () => 'refused')`)
    .then((r) => assert.equal(r, "refused"));
  assert.equal(await small.js(`window.__TAURI_INTERNALS__.invoke('open_link', { url: 'file:///C:/Windows/notepad.exe' }).then(() => 'opened', () => 'refused')`), "refused");
  assert.deepEqual(small.logs.filter((l) => !l.includes("plugin")), [], "page errors");
  console.log("11 the pages cannot reach anything beyond their listed commands\nALL PASSED");
} catch (e) {
  console.error("FAILED:", e.message, ui?.logs ?? "");
  if (ui) console.error(await Promise.race([sleep(3000), ui.small.js(`window.__TAURI_INTERNALS__.invoke('tasks').then((l) => JSON.stringify(l.slice(0, 3).map((t) => [t.request, t.tool, t.args, t.status, t.result ?? t.error])))`)]).catch(() => ""));
  if (ui) await Promise.all([ui.shot("failure"), ui.small.shot("failure-companion")].map((p) => Promise.race([p.catch(() => {}), sleep(3000)])));
  process.exitCode = 1;
} finally {
  if (ui) await ui.stop().catch(() => {});
  pretend.close();
  google.socket?.destroy();
  spawnSync("cmdkey", [`/delete:JARVIS Google key (${dir})`]);
  rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
}
