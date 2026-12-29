// An older version and this one take turns on the same data folder: nobody loses settings, and nobody ends up in observer
// mode. Also: a start and an end leave a line in runs.log. JARVIS_OLD names the older build. Run: tests/v8.sh tests/turns.e2e.mjs
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
const dir = mkdtempSync(join(tmpdir(), "jarvis-turns-")), sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const keys = { key_open: "ctrl+alt+shift+f5", key_talk: "ctrl+alt+shift+f6", key_ask: "ctrl+alt+shift+f7", key_stop: "ctrl+alt+shift+f8" };
writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, ai_enabled: false, autonomy_mode: "autonomous", ...keys }));
let port = 9391;
async function turn(exe, work) {
  const app = spawn(exe, ["--startup"], { stdio: "ignore", env: { ...process.env, JARVIS_BESIDE: "1", JARVIS_DATA_DIR: dir, WEBVIEW2_USER_DATA_FOLDER: join(dir, `webview${++port}`), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` } });
  try {
    let page;
    for (const end = Date.now() + 40000; !page; await sleep(200)) {
      if (Date.now() > end) throw new Error("the companion never came");
      page = await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(2000) }).then((r) => r.json()).then((all) => all.find((t) => t.type === "page" && t.url.includes("?companion")), () => undefined);
    }
    const socket = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((ok, no) => { socket.onopen = ok; socket.onerror = no; });
    let next = 0; const waiting = new Map();
    socket.onmessage = ({ data }) => { const m = JSON.parse(data); waiting.get(m.id)?.(m); };
    const invoke = async (name, args = {}) => {
      const expression = `(async () => { for (let i = 0; !window.__TAURI_INTERNALS__ && i < 100; i++) await new Promise((r) => setTimeout(r, 50)); return window.__TAURI_INTERNALS__.invoke(${JSON.stringify(name)}, ${JSON.stringify(args)}); })()`;
      const m = await new Promise((ok) => { waiting.set(++next, ok); socket.send(JSON.stringify({ id: next, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } })); });
      if (m.result.exceptionDetails) throw new Error(JSON.stringify(m.result.exceptionDetails));
      return m.result.result.value;
    };
    await work(invoke);
  } finally { app.kill(); spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" }); await sleep(600); }
}
let failed;
try {
  const now = resolve(process.env.JARVIS_EXE), old = resolve(process.env.JARVIS_OLD);
  await turn(now, async (invoke) => {
    const c = await invoke("change_config", { change: { pointer_speed: 170, screen_live: true, my_words: "Rahim", hey_jarvis: true, occupation: "a teacher" } });
    assert.equal(c.autonomy_mode, "autonomous");
    await invoke("submit", { request: "add task buy tea" });
  });
  console.log("1  this version saved its settings");
  await turn(old, async (invoke) => {
    const boot = await invoke("boot");
    assert.equal(boot.config_warning ?? null, null, "the older version refused the settings");
    assert.deepEqual([boot.config.autonomy_mode, boot.config.occupation], ["autonomous", "a teacher"]);
    assert.equal((await invoke("todos")).length, 1);
    await invoke("change_config", { change: { occupation: "a writer" } });
  });
  console.log("2  the older version read them, with its rights and data, and changed one");
  await turn(now, async (invoke) => {
    const { config, config_warning } = await invoke("boot");
    assert.equal(config_warning ?? null, null);
    assert.deepEqual([config.occupation, config.pointer_speed, config.screen_live, config.my_words, config.hey_jarvis, config.autonomy_mode], ["a writer", 170, true, "Rahim", true, "autonomous"]);
  });
  assert.ok(!existsSync(join(dir, "config.invalid.json")));
  const runs = readFileSync(join(dir, "runs.log"), "utf8").trim().split("\n");
  assert.equal(runs.length, 3, runs.join("\n"));
  assert.ok(runs[1].includes("ended without closing") && runs[2].endsWith("started"), runs.join("\n"));
  console.log("3  back again with everything, and being ended from outside was noticed");
} catch (e) { failed = e; }
try { rmSync(dir, { recursive: true, force: true, maxRetries: 8, retryDelay: 300 }); } catch { /* the browser part may still hold a file */ }
if (failed) { console.error(failed); process.exit(1); }
console.log("PASS");
process.exit(0);
