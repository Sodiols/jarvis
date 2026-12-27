// Opens and closes answer panels again and again, and says what the app was doing if it stops. Run: tests/v8.sh tests/loop.e2e.mjs
import { spawn, spawnSync } from "node:child_process"; import { createServer } from "node:http"; import { mkdtempSync, writeFileSync, rmSync } from "node:fs"; import { tmpdir } from "node:os"; import { join } from "node:path";
const exe = process.argv[2] ?? process.env.JARVIS_EXE, port = +(process.argv[3] ?? 9371), rounds = +(process.argv[4] ?? 60), sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const dir = mkdtempSync(join(tmpdir(), "jarvis-loop-"));
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, ai_enabled: false, key_open: "ctrl+alt+shift+f1", key_talk: "ctrl+alt+shift+f2", key_ask: "ctrl+alt+shift+f3", key_stop: "ctrl+alt+shift+f4" }));
const flow = "A search halves the list.\n\n```flow\ntitle: Search\n(Start) -> Middle?\nMiddle? -> (Found): yes\n```";
const srv = createServer((q, a) => { q.resume().on("end", () => { a.writeHead(200, { "Content-Type": "text/event-stream" }); a.end(`data: ${JSON.stringify({ candidates: [{ content: { role: "model", parts: [{ text: flow }] } }] })}\r\n\r\n`); }); });
await new Promise((r) => srv.listen(0, "127.0.0.1", r));
const app = spawn(exe, ["--startup"], { stdio: "ignore", env: { ...process.env, JARVIS_BESIDE: "1", JARVIS_DATA_DIR: dir, JARVIS_GOOGLE_ADDRESS: `http://127.0.0.1:${srv.address().port}`, WEBVIEW2_USER_DATA_FOLDER: join(dir, "w"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` } });
const pages = async () => (await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(3000) })).json()).filter((t) => t.type === "page");
const until = async (check, ms) => { for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) try { const v = await check(); if (v) return v; } catch {} };
const page = await until(async () => (await pages()).find((p) => p.url.includes("?companion")), 40000);
const s = new WebSocket(page.webSocketDebuggerUrl), wait = new Map(); let n = 0; await new Promise((r) => { s.onopen = r; });
s.onmessage = ({ data }) => { const m = JSON.parse(data); wait.get(m.id)?.(m.result?.result?.value); wait.delete(m.id); };
const js = (e) => Promise.race([new Promise((ok) => { wait.set(++n, ok); s.send(JSON.stringify({ id: n, method: "Runtime.evaluate", params: { expression: e, awaitPromise: true, returnByValue: true } })); }), sleep(6000).then(() => "HUNG")]);
const invoke = (c, a = {}) => js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)})`);
await until(() => js(`!!document.querySelector('.companion .pill-button')`), 20000);
await invoke("set_google_key", { key: "pretend-key-000000000099" });
let bad = 0, i = 0;
for (; i < rounds && !bad; i++) {
  await invoke("submit", { request: `explain search with a diagram, round ${i}` });
  if (!(await until(async () => (await pages()).some((p) => p.url.includes("?panel")), 8000))) bad = 1;
  await sleep(300);
  if (!bad) { const r = await invoke("submit", { request: "close all panels" }); if (r === "HUNG" || !(await until(async () => !(await pages()).some((p) => p.url.includes("?panel")), 8000))) bad = 2; }
}
const alive = await js("1+1"), panels = await invoke("panels"), last = await invoke("tasks");
console.log(`${exe.slice(-22)}: ${bad ? `STOPPED in round ${i} (${bad === 1 ? "no panel came" : "it didn't close"})` : `${i} rounds fine`}; page ${alive}, panels ${JSON.stringify(panels)}, last ${Array.isArray(last) ? last.slice(0, 2).map((t) => `${t.tool}:${t.status}`) : last}`);
spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"]); await sleep(400); try { rmSync(dir, { recursive: true, force: true }); } catch {} process.exit(bad ? 1 : 0);
