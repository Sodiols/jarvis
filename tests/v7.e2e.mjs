// Drives the real app through its floating panels, live views, sizes and hand window, with a throwaway data folder.
// Run: node tests/v7.e2e.mjs [folder for pictures]   JARVIS_EXE names another build, JARVIS_CAMERA a .y4m film for the camera.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const exe = resolve(process.env.JARVIS_EXE ?? "src-tauri/target/release/jarvis.exe"), shots = process.argv[2], camera = process.env.JARVIS_CAMERA;
const dir = mkdtempSync(join(tmpdir(), "jarvis-v7-")), port = 9361, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, hands_enabled: true, ai_enabled: false, key_open: "ctrl+alt+f9", key_talk: "ctrl+alt+f10", key_ask: "ctrl+alt+f11", key_stop: "ctrl+alt+f12" }));
const until = async (what, check, ms = 15000) => { let last; for (const end = Date.now() + ms; Date.now() < end; await sleep(60)) { try { const v = await check(); if (v) return v; } catch (e) { last = e; } } throw new Error(`Timed out waiting for ${what}${last ? `: ${last.message}` : ""}`); };
const typed = { answers: [], received: [] };
const pretend = createServer((q, a) => { let body = ""; q.on("data", (d) => { body += d; }).on("end", () => { typed.received.push(JSON.parse(body)); const parts = typed.answers.shift(); if (!parts) return a.writeHead(429).end("quota"); a.writeHead(200, { "Content-Type": "text/event-stream" }); for (const p of parts) a.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [p] } }] })}\r\n\r\n`); a.end(); }); });
await new Promise((ready) => pretend.listen(0, "127.0.0.1", ready));

/** Windows' own view of things. Only JARVIS's test windows and the practice window are ever touched. */
const NATIVE = `Add-Type -ReferencedAssemblies System.Drawing 'using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices; public class W {
  public delegate bool F(IntPtr h, IntPtr l); [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Ri, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i); [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  public static string All(uint pid) { SetProcessDpiAwarenessContext((IntPtr)(-4)); var o = new StringBuilder(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(200); GetWindowText(h, s, 200); R r; GetWindowRect(h, out r); if (s.Length > 0) o.AppendLine(s + "|" + r.L + "|" + r.T + "|" + (r.Ri - r.L) + "|" + (r.B - r.T) + "|" + GetWindowLong(h, -20)); } return true; }, IntPtr.Zero); return o.ToString(); }
  public static string Color(int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); using (var b = new Bitmap(1, 1)) using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(1, 1)); var c = b.GetPixel(0, 0); return c.R + "," + c.G + "," + c.B; } }
  public static void Shot(int x, int y, int w, int h, string to) { SetProcessDpiAwarenessContext((IntPtr)(-4)); using (var b = new Bitmap(w, h)) using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); b.Save(to); } }
  public static void Mouse(int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); SetCursorPos(x, y); } }'; `;
const native = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", NATIVE + command], { encoding: "utf8", timeout: 30000 }); assert.equal(r.status, 0, r.stderr); return r.stdout.trim(); };
const windows = (pid) => native(`[W]::All(${pid})`).split(/\r?\n/).filter(Boolean).map((l) => { const [title, x, y, w, h, style] = l.split("|"); return { title, x: +x, y: +y, w: +w, h: +h, style: +style }; });
const photo = (r, name) => { if (shots) native(`[W]::Shot(${r.x}, ${r.y}, ${r.w}, ${r.h}, '${join(resolve(shots), name)}')`); };

const app = spawn(exe, { stdio: "ignore", env: { ...process.env, JARVIS_DATA_DIR: dir, JARVIS_GOOGLE_ADDRESS: `http://127.0.0.1:${pretend.address().port}`, JARVIS_LIVE_ADDRESS: `ws://127.0.0.1:${pretend.address().port}/live`, WEBVIEW2_USER_DATA_FOLDER: join(dir, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --use-fake-ui-for-media-stream --use-fake-device-for-media-stream${camera ? ` --use-file-for-fake-video-capture=${camera}` : ""}` } });
let practice;
const pages = async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter((t) => t.type === "page" && t.webSocketDebuggerUrl);
async function attach(page) {
  const socket = new WebSocket(page.webSocketDebuggerUrl), waiting = new Map(), errors = []; let next = 0;
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  socket.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); } else if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text); };
  const cdp = (method, params = {}) => new Promise((ok) => { waiting.set(++next, (m) => ok(m.result ?? m)); socket.send(JSON.stringify({ id: next, method, params })); });
  await cdp("Runtime.enable");
  const js = async (expression) => { const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text); return r.result?.value; };
  return { cdp, js, errors, id: page.id };
}
const page = async (part, ms) => attach(await until(`the page ${part}`, async () => (await pages()).find((p) => p.url.includes(part)), ms));
const press = async (p, x, y, kind = "left") => { for (const type of ["mousePressed", "mouseReleased"]) await p.cdp("Input.dispatchMouseEvent", { type, x, y, button: kind, clickCount: 1 }); };

try {
  const small = await page("?companion", 40000);
  await until("the companion", () => small.js(`!!document.querySelector('[data-testid=companion]')`));
  const invoke = (name, args = {}) => small.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)})`);
  const ask = async (request) => { const t = await invoke("submit", { request }); return until(`"${request}"`, async () => (await invoke("tasks")).find((x) => x.id === t.id && x.completed_at), 25000); };
  const box = (part) => until(`the window ${part}`, () => windows(app.pid).find((w) => w.title.includes(part)));
  await invoke("set_google_key", { key: "pretend-key-000000000077" });
  await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'key', payload: true })`);

  // 1. An explanation with a drawing gets a panel of its own.
  const flow = (more = "") => [{ text: "A search halves the list each time." }, { text: `\n\n\`\`\`flow\ntitle: Binary search\n(Start) -> Is it the middle one?\nIs it the middle one? -> (Found): yes\nIs it the middle one? -> Take the half that fits: no\nTake the half that fits -> Is it the middle one?\n${more}\`\`\`` }];
  typed.answers.push(flow());
  await invoke("submit", { request: "explain binary search with a diagram please" });
  let panel = await page("?panel");
  await until("the drawing", () => panel.js(`document.querySelectorAll('.d-node').length === 4`));
  const first = await box("JARVIS panel: Binary search"), companion = await box("JARVIS companion");
  const apart = (a, b) => a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
  assert(apart(first, companion), "the panel covers the companion");
  assert(first.h > 260, `the panel did not grow with its content: ${first.h}`);
  assert(first.style & 0x08000000, "an answer must not take the keyboard");
  await sleep(1700); photo(first, "panel-drawing.png");
  console.log("1  a drawing opens in its own panel, as tall as what is in it, beside everything else");

  // 2. "Add a step" changes the same panel.
  typed.answers.push(flow("(Found) -> Show it\n"));
  assert.equal((await ask("add another step at the end please")).status, "COMPLETED");
  await until("the new step", () => panel.js(`document.querySelectorAll('.d-node').length === 5`));
  assert.equal((await pages()).filter((p) => p.url.includes("?panel")).length, 1);
  assert(JSON.stringify(typed.received.at(-1).contents).includes("Take the half that fits"), "Google didn't get the drawing it should change");
  // A box asks about itself.
  typed.answers.push([{ text: "The middle one splits the list." }]);
  const at = await panel.js(`(() => { const r = document.querySelector('.d-node rect').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`), before = typed.received.length;
  await press(panel, ...at);
  await until("the question about a box", () => typed.received.length > before && JSON.stringify(typed.received.at(-1).contents).includes('from the drawing in more detail'));
  console.log("2  a request to change it changes the same panel, and its boxes can be asked about");

  // 3. Moving it around by asking.
  await ask("put it on the right");
  const right = await until("the move", () => windows(app.pid).find((w) => w.title.includes("Binary search") && w.x > first.x + 200));
  await ask("make it bigger");
  await until("growing", () => windows(app.pid).find((w) => w.title.includes("Binary search") && w.w > right.w * 1.15));
  await ask("full screen");
  const full = await until("full screen", () => windows(app.pid).find((w) => w.title.includes("Binary search") && w.w > 1500 / 1.5 && w.x <= 0 + 5));
  await ask("make it smaller");
  await until("leaving full screen", () => windows(app.pid).find((w) => w.title.includes("Binary search") && w.w < full.w * 0.9));
  await ask("keep that visible");
  await until("the pin", () => panel.js(`!!document.querySelector('[aria-label="Unpin"]')`));
  typed.answers.push([{ text: "Rust is fast." }, { text: "\n\n```mind\ntitle: Rust\n- Safety\n  - Ownership\n- Speed\n- Tools\n  - Cargo\n```" }]);
  await ask("explain rust as a mind map");
  await until("a second panel", async () => (await pages()).filter((p) => p.url.includes("?panel")).length === 2);
  await until("both windows", () => windows(app.pid).filter((w) => w.title.includes("panel:")).length === 2);
  await ask("put them side by side");
  await sleep(500);
  const both = windows(app.pid).filter((w) => w.title.includes("panel:"));
  assert(apart(both[0], both[1]), "side by side, but one covers the other");
  await ask("close all panels");
  await until("no panels", async () => !(await pages()).some((p) => p.url.includes("?panel")));
  await ask("show that again");
  await until("the last one again", async () => (await pages()).some((p) => p.url.includes("?panel")));
  await ask("close all panels");
  await until("no panels again", async () => !(await pages()).some((p) => p.url.includes("?panel")));
  console.log("3  moves, grows, goes full screen, is pinned, tiled, closed and brought back by asking");

  // 4. A live window: what changes there changes here, and a click here lands there.
  const source = join(dir, "p.cs"), program = join(dir, "live.exe");
  writeFileSync(source, `using System; using System.Windows.Forms; using System.Drawing; public class P : Form { [STAThread] public static void Main() { Application.Run(new P()); } int n = 0;
    P() { Text = "JARVIS live practice"; ClientSize = new Size(480, 320); StartPosition = FormStartPosition.Manual; Location = new Point(60, 80); BackColor = Color.FromArgb(200, 30, 30); var b = new Button { Text = "Paint", Location = new Point(190, 240), Size = new Size(100, 40), BackColor = Color.White }; b.Click += (s, e) => { n++; BackColor = n % 2 == 1 ? Color.FromArgb(30, 160, 60) : Color.FromArgb(200, 30, 30); }; Controls.Add(b); } }`);
  assert.equal(spawnSync("C:/Windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe", ["/nologo", "/target:winexe", `/out:${program}`, source]).status, 0);
  practice = spawn(program, { stdio: "ignore" });
  await until("the practice window", () => windows(practice.pid)[0]);
  await sleep(400);
  assert.equal((await ask("float this window")).status, "COMPLETED");
  const live = await page("?panel");
  await until("the live view", () => live.js(`!!document.querySelector('[data-testid=live]')`));
  await ask("put it on the right");
  await sleep(900);
  const view = await box("JARVIS panel: "), spot = [Math.round(view.x + view.w / 2), Math.round(view.y + view.h * 0.45)];
  const near = (c, want) => c.split(",").every((v, i) => Math.abs(+v - want[i]) < 30);
  photo(view, "panel-live.png");
  const red = native(`[W]::Color(${spot[0]}, ${spot[1]})`);
  assert(near(red, [200, 30, 30]), `the live view shows ${red} instead of the window's red`);
  // The button is at the middle of the window, three quarters down.
  const hit = await live.js(`(() => { const r = document.querySelector('[data-testid=live]').getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })()`);
  const w = windows(practice.pid)[0], k = Math.min(hit[2] / w.w, hit[3] / w.h), scale = w.w / 480;
  await press(live, hit[0] + hit[2] / 2, hit[1] + (hit[3] - w.h * k) / 2 + (w.h * k * (w.h - 60 * scale - 8)) / w.h);
  await until("the painted window in the live view", () => near(native(`[W]::Color(${spot[0]}, ${spot[1]})`), [30, 160, 60]), 9000);
  assert.deepEqual(await live.js(`document.querySelector('[role=alert]')?.innerText ?? null`), null);
  practice.kill(); practice = undefined;
  await until("the live view to go with its window", async () => !(await pages()).some((p) => p.url.includes("?panel")), 9000);
  console.log("4  a floating window is live: it changes with the real one, and clicks reach the real one");

  // 5. A live web page, which gets nothing of JARVIS.
  assert.equal((await ask("open example.com in a panel")).status, "COMPLETED");
  const web = await page("example.com", 30000);
  await until("the page's text", () => web.js(`document.body.innerText.includes('Example')`));
  for (const name of ["snapshot", "tasks", "submit", "panels", "hand_mouse"]) {
    const refused = await web.js(`window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('${name}', { request: 'system status', x: 0, y: 0, act: 'down' }).then(() => 'ALLOWED', (e) => 'refused') : 'nothing there'`);
    assert.notEqual(refused, "ALLOWED", `a web page could use ${name}`);
  }
  await ask("close it");
  await until("the page to close", async () => !(await pages()).some((p) => p.url.includes("example.com")));
  console.log("5  a web page floats live, and can't reach anything of JARVIS");

  // 6. Sizes and characters.
  const change = async (c) => { const config = await invoke("change_config", { change: c }); await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'config', payload: ${JSON.stringify(config)} })`); };
  for (const look of ["core", "tide", "pip", "ember", "prism"]) {
    await change({ companion_look: look, companion_size: "small" });
    await until(look, () => small.js(`document.querySelector('.character')?.dataset.look === '${look}'`));
    await sleep(350);
    photo(await box("JARVIS companion"), `small-${look}.png`);
  }
  const mini = await box("JARVIS companion");
  assert(mini.w < 200 && mini.h < 200, `small is ${mini.w} by ${mini.h}`);
  await change({ companion_size: "cursor" });
  await until("the cursor size", () => small.js(`document.querySelector('[data-testid=companion]').dataset.mode === 'cursor'`));
  for (const [x, y] of [[500, 400], [900, 620]]) {
    native(`[W]::Mouse(${x}, ${y})`);
    const c = await until("him beside the mouse", () => windows(app.pid).find((v) => v.title.includes("companion") && Math.abs(v.x - x) < 90 && Math.abs(v.y - y) < 90), 6000);
    assert(!(x >= c.x && x < c.x + c.w && y >= c.y && y < c.y + c.h), "he is under the mouse");
  }
  assert((await box("JARVIS companion")).style & 0x20, "clicks must go through him");
  await change({ companion_size: "full" });
  await until("the bar", () => small.js(`!!document.querySelector('.pill')`));
  console.log("6  five characters, small, beside the mouse without catching clicks, and back to the bar");

  // 7. Hands: the camera, its light, panes in the air, and the camera going off.
  await invoke("hands_open", { mode: "air" });
  const stage = await page("?hands-air", 20000);
  await until("the camera light", () => stage.js(`document.querySelector('.air-light').dataset.on === 'true'`), 45000);
  assert.equal(await stage.js(`document.querySelector('.air-trouble')?.innerText ?? null`), null);
  typed.answers.push([{ text: "Splitting atoms makes heat." }, { text: "\n\n```flow\ntitle: How a reactor works\nUranium fuel -> Nuclear fission -> Heat -> Boiling water -> Steam turbine -> Electricity\n```" }]);
  await invoke("submit", { request: "how does a nuclear reactor work" });
  await until("the panes", () => stage.js(`document.querySelectorAll('.air-pane').length === 6`), 12000);
  assert(!(await pages()).some((p) => p.url.includes("?panel")), "the answer also opened a panel behind the stage");
  await sleep(500);
  if (shots) writeFileSync(join(resolve(shots), "air.png"), Buffer.from((await stage.cdp("Page.captureScreenshot", { format: "png" })).data, "base64"));
  await ask("turn off the camera");
  await until("the hand window to close", async () => !(await pages()).some((p) => p.url.includes("?hands")));
  console.log("7  the hand window shows its light, puts the answer into panes, and goes away with the camera");

  assert.deepEqual([...small.errors, ...stage.errors], []);
  const memory = await invoke("snapshot");
  console.log(`memory at the end: ${Math.round(memory.jarvis_memory / 1048576)} MB in ${memory.jarvis_processes} processes`);
  await invoke("set_google_key", { key: null });
  console.log("all of it works");
} finally {
  practice?.kill(); app.kill(); pretend.close(); await sleep(1200);
  try { rmSync(dir, { recursive: true, force: true }); } catch { /* WebView2 lets go of its files a moment later. */ }
}
