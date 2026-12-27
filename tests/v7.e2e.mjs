// Drives the real app through its floating panels, live views, sizes and hand window, with a throwaway data folder.
// Run: node tests/v7.e2e.mjs [folder for pictures]   JARVIS_EXE names another build, JARVIS_CAMERA a .y4m film for the camera.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// On a desktop nobody sees there is no picture of the screen and no real mouse, so those parts are left out.
const hidden = !!process.env.JARVIS_HIDDEN;
const exe = resolve(process.env.JARVIS_EXE ?? "src-tauri/target/release/jarvis.exe"), shots = process.argv[2], camera = process.env.JARVIS_CAMERA;
const dir = mkdtempSync(join(tmpdir(), "jarvis-v7-")), port = Number(process.env.JARVIS_PORT ?? 9361), sleep = (ms) => new Promise((r) => setTimeout(r, ms));
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: process.env.JARVIS_ONLY !== "10", hands_enabled: true, ai_enabled: false, key_open: "ctrl+alt+f9", key_talk: "ctrl+alt+f10", key_ask: "ctrl+alt+f11", key_stop: "ctrl+alt+f12" }));
const until = async (what, check, ms = 15000) => { let last; for (const end = Date.now() + ms; Date.now() < end; await sleep(60)) { try { const v = await check(); if (v) return v; } catch (e) { last = e; } } throw new Error(`Timed out waiting for ${what}${last ? `: ${last.message}` : ""}`); };
const typed = { answers: [], received: [] };
const pretend = createServer((q, a) => { let body = ""; q.on("data", (d) => { body += d; }).on("end", () => { typed.received.push({ ...JSON.parse(body), at: Date.now(), url: q.url }); const parts = typed.answers.shift(); if (!parts) return a.writeHead(429).end("quota"); a.writeHead(200, { "Content-Type": "text/event-stream" }); for (const p of parts) a.write(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [p] } }] })}\r\n\r\n`); a.end(); }); });
await new Promise((ready) => pretend.listen(0, "127.0.0.1", ready));

/** Windows' own view of things. Only JARVIS's test windows and the practice window are ever touched. */
const NATIVE = `Add-Type -ReferencedAssemblies System.Drawing 'using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices; public class W {
  public delegate bool F(IntPtr h, IntPtr l); [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Ri, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int i); [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  public static string All(uint pid) { SetProcessDpiAwarenessContext((IntPtr)(-4)); var o = new StringBuilder(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(200); GetWindowText(h, s, 200); R r; GetWindowRect(h, out r); if (s.Length > 0) o.AppendLine(s + "|" + r.L + "|" + r.T + "|" + (r.Ri - r.L) + "|" + (r.B - r.T) + "|" + GetWindowLong(h, -20)); } return true; }, IntPtr.Zero); return o.ToString(); }
  public static string Color(int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); using (var b = new Bitmap(1, 1)) using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(1, 1)); var c = b.GetPixel(0, 0); return c.R + "," + c.G + "," + c.B; } }
  public static void Shot(int x, int y, int w, int h, string to) { SetProcessDpiAwarenessContext((IntPtr)(-4)); using (var b = new Bitmap(w, h)) using (var g = Graphics.FromImage(b)) { g.CopyFromScreen(x, y, 0, 0, new Size(w, h)); b.Save(to); } }
  public static void Mouse(int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); SetCursorPos(x, y); }
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
  public static bool Front(uint pid) { IntPtr it = IntPtr.Zero; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { it = h; return false; } return true; }, IntPtr.Zero); keybd_event(0x12, 0, 0, UIntPtr.Zero); SetForegroundWindow(it); keybd_event(0x12, 0, 2, UIntPtr.Zero); System.Threading.Thread.Sleep(300); return it != IntPtr.Zero && GetForegroundWindow() == it; }
  [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, uint m, uint k); [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h, int id);
  public static bool Free(uint mods, uint key) { var ok = RegisterHotKey(IntPtr.Zero, 7, mods, key); if (ok) UnregisterHotKey(IntPtr.Zero, 7); return ok; }
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int hh, uint f);
  public static void Put(uint pid, string title, int x, int y) { SetProcessDpiAwarenessContext((IntPtr)(-4)); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var s = new StringBuilder(200); GetWindowText(h, s, 200); if (p == pid && s.ToString() == title) SetWindowPos(h, IntPtr.Zero, x, y, 0, 0, 0x15); return true; }, IntPtr.Zero); } }'; `;
const native = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", NATIVE + command], { encoding: "utf8", timeout: 30000 }); assert.equal(r.status, 0, r.stderr); return r.stdout.trim(); };
const windows = (pid) => native(`[W]::All(${pid})`).split(/\r?\n/).filter(Boolean).map((l) => { const [title, x, y, w, h, style] = l.split("|"); return { title, x: +x, y: +y, w: +w, h: +h, style: +style }; });
const photo = (r, name) => { if (shots && !hidden) native(`[W]::Shot(${r.x}, ${r.y}, ${r.w}, ${r.h}, '${join(resolve(shots), name)}')`); };

// Part 9 needs Windows' real question about the microphone, which the other parts answer by themselves.
const asks = process.env.JARVIS_ONLY === "9";
const app = spawn(exe, { stdio: "ignore", env: { ...process.env, JARVIS_BESIDE: "1", JARVIS_DATA_DIR: dir, JARVIS_GOOGLE_ADDRESS: `http://127.0.0.1:${pretend.address().port}`, JARVIS_LIVE_ADDRESS: `ws://127.0.0.1:${pretend.address().port}/live`, WEBVIEW2_USER_DATA_FOLDER: join(dir, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}${asks ? "" : " --use-fake-ui-for-media-stream"} --use-fake-device-for-media-stream${camera ? ` --use-file-for-fake-video-capture=${camera}` : ""}` } });
let practice;
const pages = async () => (await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(5000) })).json()).filter((t) => t.type === "page" && t.webSocketDebuggerUrl);
async function attach(page) {
  const socket = new WebSocket(page.webSocketDebuggerUrl), waiting = new Map(), errors = []; let next = 0;
  await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
  socket.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); } else if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text); };
  // A page that closes never answers. Without this its question would wait for ever.
  socket.onclose = () => { waiting.forEach((done) => done({ error: "the page closed" })); waiting.clear(); };
  const cdp = (method, params = {}) => new Promise((ok) => { waiting.set(++next, (m) => ok(m.result ?? m)); socket.send(JSON.stringify({ id: next, method, params })); });
  await cdp("Runtime.enable");
  const js = async (expression) => { const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? JSON.stringify(r.exceptionDetails.exception?.value) ?? r.exceptionDetails.text); return r.result?.value; };
  return { cdp, js, errors, id: page.id };
}
const page = async (part, ms) => attach(await until(`the page ${part}`, async () => (await pages()).find((p) => (part ? p.url.includes(part) : p.url.endsWith("tauri.localhost/"))), ms));
const press = async (p, x, y, kind = "left") => { for (const type of ["mousePressed", "mouseReleased"]) await p.cdp("Input.dispatchMouseEvent", { type, x, y, button: kind, clickCount: 1 }); };

try {
  const small = await page("?companion", 40000);
  await until("the companion", () => small.js(`!!document.querySelector('[data-testid=companion]')`));
  const invoke = (name, args = {}) => small.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)})`);
  const ask = async (request) => { const t = await invoke("submit", { request }); const done = await until(`"${request}"`, async () => (await invoke("tasks")).find((x) => x.id === t.id && x.completed_at), 25000); assert.equal(done.status, "COMPLETED", `"${request}" (${done.tool}): ${done.error} ${done.recovery}`); return done; };
  const box = (part) => until(`the window ${part}`, () => windows(app.pid).find((w) => w.title.includes(part)));
  await invoke("set_google_key", { key: "pretend-key-000000000077" });
  await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'key', payload: true })`);

  const only = process.env.JARVIS_ONLY?.split(","), part = (n) => !only || only.includes(String(n));
  const picture = async (p, name) => { if (shots) writeFileSync(join(resolve(shots), name), Buffer.from((await p.cdp("Page.captureScreenshot", { format: "png" })).data, "base64")); };
  const flow = (more = "") => [{ text: "A search halves the list each time." }, { text: `\n\n\`\`\`flow\ntitle: Binary search\n(Start) -> Is it the middle one?\nIs it the middle one? -> (Found): yes\nIs it the middle one? -> Take the half that fits: no\nTake the half that fits -> Is it the middle one?\n${more}\`\`\`` }];
  // 1 to 3. An explanation with a drawing gets a panel of its own.
  if (part(1)) {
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
  await ask("add another step at the end please");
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
  }

  if (!part(4)) { /* not asked for */ } else if (hidden) console.log("4  left out: needs the real screen");
  else {
  // 4. A live window: what changes there changes here, and a click here lands there.
  const source = join(dir, "p.cs"), program = join(dir, "live.exe");
  writeFileSync(source, `using System; using System.Windows.Forms; using System.Drawing; public class P : Form { [STAThread] public static void Main() { Application.Run(new P()); } int n = 0;
    P() { Text = "JARVIS live practice"; ClientSize = new Size(480, 320); StartPosition = FormStartPosition.Manual; Location = new Point(60, 80); BackColor = Color.FromArgb(200, 30, 30); var b = new Button { Text = "Paint", Location = new Point(190, 240), Size = new Size(100, 40), BackColor = Color.White }; b.Click += (s, e) => { n++; BackColor = n % 2 == 1 ? Color.FromArgb(30, 160, 60) : Color.FromArgb(200, 30, 30); }; Controls.Add(b); } }`);
  assert.equal(spawnSync("C:/Windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe", ["/nologo", "/target:winexe", `/out:${program}`, source]).status, 0);
  practice = spawn(program, { stdio: "ignore" });
  await until("the practice window", () => windows(practice.pid)[0]);
  // "This window" must be the practice window. Whatever else is open belongs to the owner: never pictured, never clicked.
  assert.equal(native(`[W]::Front(${practice.pid})`), "True", "the practice window did not come to the front");
  const floated = await ask("float this window");
  assert.equal(floated.data?.title?.toLowerCase(), "live", "another window was floated");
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
  }

  // 5. A live web page, which gets nothing of JARVIS.
  if (part(5)) {
  await ask("open example.com in a panel");
  const web = await page("example.com", 30000);
  await until("the page's text", async () => { const seen = await web.js(`location.href + ' | ' + document.readyState + ' | ' + document.title + ' | ' + (document.body?.innerText ?? 'no body').slice(0, 200)`); if (seen.includes("Example Domain")) return true; throw new Error(seen); }, 25000);
  for (const name of ["snapshot", "tasks", "submit", "panels", "hand_mouse"]) {
    const refused = await web.js(`window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('${name}', { request: 'system status', x: 0, y: 0, act: 'down' }).then(() => 'ALLOWED', (e) => 'refused') : 'nothing there'`);
    assert.notEqual(refused, "ALLOWED", `a web page could use ${name}`);
  }
  await ask("close it");
  await until("the page to close", async () => !(await pages()).some((p) => p.url.includes("example.com")));
  console.log("5  a web page floats live, and can't reach anything of JARVIS");
  }

  // 6. Sizes and characters.
  if (part(6)) {
  const change = async (c) => { const config = await invoke("change_config", { change: c }); await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'config', payload: ${JSON.stringify(config)} })`); };
  for (const look of ["core", "tide", "pip", "ember", "prism"]) {
    await change({ companion_look: look, companion_size: "small" });
    await until(look, () => small.js(`document.querySelector('.character')?.dataset.look === '${look}'`));
    await sleep(350);
    if (hidden) await picture(small, `small-${look}.png`); else photo(await box("JARVIS companion"), `small-${look}.png`);
  }
  const mini = await box("JARVIS companion");
  assert(mini.w < 200 && mini.h < 200, `small is ${mini.w} by ${mini.h}`);
  await change({ companion_size: "cursor" });
  await until("the cursor size", () => small.js(`document.querySelector('[data-testid=companion]').dataset.mode === 'cursor'`));
  for (const [x, y] of hidden ? [] : [[500, 400], [900, 620]]) {
    native(`[W]::Mouse(${x}, ${y})`);
    const c = await until("him beside the mouse", () => windows(app.pid).find((v) => v.title.includes("companion") && Math.abs(v.x - x) < 90 && Math.abs(v.y - y) < 90), 6000);
    assert(!(x >= c.x && x < c.x + c.w && y >= c.y && y < c.y + c.h), "he is under the mouse");
  }
  assert((await box("JARVIS companion")).style & 0x20, "clicks must go through him");
  await change({ companion_size: "full" });
  await until("the bar", () => small.js(`!!document.querySelector('.pill')`));
  console.log("6  five characters, small, beside the mouse without catching clicks, and back to the bar");
  }

  // 7. Hands: the camera, its light, panes in the air, and the camera going off.
  if (part(7)) {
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
  assert.deepEqual(stage.errors, []);
  }

  // 9. Beside the mouse he stands still and can be clicked while something waits for a yes, his own question or Windows'.
  if (asks) {
    const change = async (c) => { const config = await invoke("change_config", { change: c }); await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'config', payload: ${JSON.stringify(config)} })`); };
    const him = () => windows(app.pid).find((w) => w.title === "JARVIS companion"), through = (w) => !!(w.style & 0x20);
    const [, , wide, high] = native("Add-Type -AssemblyName System.Windows.Forms; [void][W]::SetProcessDpiAwarenessContext([IntPtr](-4)); $a = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea; \"0|0|$($a.Width)|$($a.Height)\"").split("|").map(Number);
    const still = async (what) => {
      let before = await until(`${what}: clickable`, () => { const w = him(); return w && !through(w) && w; });
      await sleep(600); before = him();
      assert(before.x >= 0 && before.y >= 0 && before.x + before.w <= wide && before.y + before.h <= high, `${what}: part of it is off the screen: ${JSON.stringify(before)} in ${wide} by ${high}`);
      for (const [x, y] of hidden ? [[0, 0]] : [[300, 300], [900, 500]]) {
        if (!hidden) native(`[W]::Mouse(${x}, ${y})`);
        await sleep(900);
        const now = him();
        assert.deepEqual([now.x, now.y, through(now)], [before.x, before.y, false], `${what}: he moved away from the mouse that wanted to click him`);
      }
    };
    await ask("remember that I publish on Fridays");
    await change({ companion_size: "cursor" });
    await until("clicks to go through him", () => through(him()));
    if (hidden) native(`[W]::Put(${app.pid}, 'JARVIS companion', ${wide - 60}, ${high - 50})`); else { native(`[W]::Mouse(${wide - 5}, ${high - 5})`); await sleep(1200); }
    await invoke("submit", { request: "forget 1" });
    await until("his question", () => small.js(`!!document.querySelector('[data-testid=approval]')`));
    await still("his own question");
    if (shots) await picture(small, "asks-beside-mouse.png");
    const no = await small.js(`(() => { const b = [...document.querySelectorAll('[data-testid=approval] button')].find((b) => b.innerText === 'No').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
    await press(small, ...no);
    await until("the answer to count", () => small.js(`!document.querySelector('[data-testid=approval]')`));
    await until("clicks to go through him again", () => through(him()));
    // Windows' own question about the microphone.
    await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'talk', payload: true })`);
    await until("him to say what to press", () => small.js(`document.querySelector('[data-testid=companion-line]')?.innerText.includes('Press Allow')`));
    await still("the microphone question");
    console.log("windows of the question: " + native(`Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match '${dir.split("\\").pop()}' } | ForEach-Object { [W]::All($_.ProcessId) }`).replace(/\s*\r?\n/g, "; "));
    console.log("9  he stands still, whole and clickable while something waits for a yes, and follows again after it");
  }

  // 10. The first start: choosing him, a name, other keys, and the list card. Needs a JARVIS nobody has set up.
  if (only?.join() === "10") {
    const main = await page("", 20000), saved = async () => (await invoke("boot")).config;
    const button = (words) => `[...document.querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.innerText).includes(${JSON.stringify(words)}))`;
    await until("the welcome", () => main.js(`document.body.innerText.includes('A few short steps')`));
    if (shots) await picture(main, "first-start.png");
    await main.js(`document.querySelectorAll('.looks button')[2].click()`);
    await until("the third character", async () => (await saved()).companion_look === "pip");
    await main.js(`document.querySelector('[aria-label="Call you"]').focus()`);
    await main.js(`document.querySelector('[aria-label="Call you"]').select?.()`);
    await main.cdp("Input.insertText", { text: "Robin" });
    await main.js(`document.activeElement.blur()`);
    await until("the name", async () => (await saved()).owner_name === "Robin");
    // Ctrl+Alt+F7 instead of F10. Windows itself says who has which keys.
    const [ctrlAlt, f7, f10] = [3, 0x76, 0x79], free = (key) => native(`[W]::Free(${ctrlAlt}, ${key})`) === "True";
    assert(!free(f10) && free(f7), "the keys were not as expected before the change");
    const keys = async (mods, code, vk) => { await main.js(`${button("Talk to me")}.focus()`); await main.js(`${button("Talk to me")}.click()`); await main.cdp("Input.dispatchKeyEvent", { type: "rawKeyDown", modifiers: mods, key: code, code, windowsVirtualKeyCode: vk }); await main.cdp("Input.dispatchKeyEvent", { type: "keyUp", modifiers: mods, key: code, code, windowsVirtualKeyCode: vk }); };
    await keys(3, "F7", f7);
    await until("the new keys", async () => (await saved()).key_talk === "ctrl+alt+f7");
    assert(free(f10) && !free(f7), "Windows still has the old keys");
    // Keys that every program uses are refused, and the working ones stay.
    await keys(2, "KeyC", 0x43);
    await sleep(500);
    assert.equal((await saved()).key_talk, "ctrl+alt+f7");
    assert(!free(f7), "a refused change took the working keys away");
    await main.js(`${button("I'm ready")}.click()`);
    await until("the first steps to be over", async () => (await saved()).set_up === true);
    await ask("remind me to stretch in 20 minutes");
    await until("the list card", () => small.js(`document.querySelector('[data-testid=reminders]')?.innerText.toLowerCase().includes('stretch')`));
    if (shots) await picture(small, "list-card.png");
    await until("the list card to go by itself", () => small.js(`!document.querySelector('[data-testid=reminders]')`), 12000);
    assert.deepEqual(main.errors, []);
    console.log("10 the first steps, other keys, keys that are refused, and the list card");
  }

  // 8. What each state costs, only when asked for: 8 for waiting and one drawing, 8h for the hands, 8p for what panels leave behind.
  if (only?.some((p) => p.startsWith("8"))) {
    const cost = async (what, seconds = 5) => {
      const all = JSON.parse(spawnSync("powershell", ["-NoProfile", "-Command", `$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId; $ids = @(${app.pid}); do { $n = $ids.Count; $ids = @($ids + ($all | Where-Object { $ids -contains $_.ParentProcessId }).ProcessId | Select-Object -Unique) } while ($ids.Count -gt $n)
        $a = Get-Process -Id $ids -EA SilentlyContinue; $c = ($a | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum; Start-Sleep ${seconds}; $b = Get-Process -Id $ids -EA SilentlyContinue; $d = ($b | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
        @{ n = $b.Count; private = [int](($b | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB); set = [int](($b | Measure-Object WorkingSet64 -Sum).Sum / 1MB); cpu = [math]::Round(($d - $c) / ${seconds} / [Environment]::ProcessorCount * 100, 2) } | ConvertTo-Json -Compress`], { encoding: "utf8" }).stdout);
      console.log(`${what.padEnd(34)} private ${String(all.private).padStart(5)} MB, working set ${String(all.set).padStart(5)} MB, processor ${all.cpu}%, ${all.n} processes`);
      return all;
    };
    const change = async (c) => { const config = await invoke("change_config", { change: c }); await small.js(`window.__TAURI_INTERNALS__.invoke('plugin:event|emit', { event: 'config', payload: ${JSON.stringify(config)} })`); };
    const gone = (part) => until(`${part} to close`, async () => !(await pages()).some((p) => p.url.includes(part)));
    await until("the command center", async () => (await pages()).some((p) => p.url.endsWith("tauri.localhost/")));
    if (part("8")) await cost("command center open");
    await (await page("", 5000)).js("window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' })").catch(() => {});
    await sleep(9000);
    const idle = await cost("waiting as the bar");
    if (part("8")) {
    await change({ companion_look: "pip", companion_size: "small" }); await sleep(6000);
    await cost("waiting, small");
    await change({ companion_size: "full" });
    typed.answers.push(flow());
    await invoke("submit", { request: "explain binary search with a diagram please" });
    await page("?panel"); await sleep(5000);
    await cost("one drawing open");
    }
    if (part("8h")) {
    await invoke("hands_open", { mode: "air" });
    const stage = await page("?hands-air", 20000);
    const began = Date.now();
    await until("the camera light", () => stage.js(`document.querySelector('.air-light').dataset.on === 'true'`), 45000);
    console.log(`the hand window was ready after ${((Date.now() - began) / 1000).toFixed(1)} s`);
    await sleep(2000);
    await cost("hands in the air");
    await ask("turn off the camera"); await gone("?hands"); await sleep(8000);
    await cost("after closing the hands");
    await sleep(20000);
    await cost("half a minute later");
    }
    if (part("8p")) {
    const round = async (i) => { typed.answers.push(flow()); await ask(`explain binary search with a diagram, round ${i}`); await page("?panel"); await sleep(500); await ask("close all panels"); await gone("?panel"); };
    // The first one also loads what every later one shares.
    await round(0); await sleep(6000);
    const after = await cost("after one panel");
    // Five panels opened and closed: whatever that leaves behind for good would add up over a day.
    for (let i = 1; i < 6; i++) await round(i);
    await sleep(6000);
    const later = await cost("after five more panels");
    // Something that leaks goes on growing. Something that is only kept ready does not.
    for (let i = 6; i < 16; i++) await round(i);
    await sleep(6000);
    const end = await cost("after ten more");
    console.log(`the last ten panels left ${end.private - later.private} MB`);
    console.log(`left behind by five panels: ${later.private - after.private} MB; more than before anything was opened: ${after.private - idle.private} MB`);
    }
  }
  assert.deepEqual(small.errors, []);
  const memory = await invoke("snapshot");
  console.log(`memory at the end: ${Math.round(memory.jarvis_memory / 1048576)} MB in ${memory.jarvis_processes} processes`);
  await invoke("set_google_key", { key: null });
  console.log("all of it works");
} catch (e) {
  // What the pretend Google was asked, so that one question too many can be seen.
  console.log("asked: " + JSON.stringify(typed.received.map((r) => [r.url.slice(-60), r.at % 1000000, typed.answers.length].concat(r.contents?.at(-1)?.parts?.map((p) => (p.text ?? Object.keys(p)[0]).slice(-120))))));
  throw e;
} finally {
  practice?.kill(); app.kill(); pretend.close(); await sleep(1200);
  try { rmSync(dir, { recursive: true, force: true }); } catch { /* WebView2 lets go of its files a moment later. */ }
}
