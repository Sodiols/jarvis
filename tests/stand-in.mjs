// What the app tests share: a pretend Google for talking and for reading aloud, and a JARVIS with a folder of its own.
import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const until = async (what, check, ms = 15000) => { let last; for (const end = Date.now() + ms; Date.now() < end; await sleep(20)) { try { const v = await check(); if (v) return v; } catch (e) { last = e; } } throw new Error(`Timed out waiting for ${what}${last ? `: ${last.message}` : ""}`); };

/** Just enough WebSocket to be Google for one conversation. `web` answers ordinary requests: (path, body) => [code, text]. */
export async function pretendGoogle(web = () => [429, "quota"]) {
  const google = { got: [], sound: 0, socket: null, onSound: () => {},
    send(message) { const body = Buffer.from(JSON.stringify(message)), n = body.length; const size = n < 126 ? Buffer.from([n]) : n < 65536 ? Buffer.from([126, n >> 8, n & 255]) : (() => { const b = Buffer.alloc(9); b[0] = 127; b.writeBigUInt64BE(BigInt(n), 1); return b; })(); this.socket.write(Buffer.concat([Buffer.from([0x82]), size, body])); },
    heard(text) { this.send({ serverContent: { inputTranscription: { text } } }); },
    call(id, name, args) { this.send({ toolCall: { functionCalls: [{ id, name, args }] } }); } };
  const server = createServer((q, a) => { let body = ""; q.on("data", (d) => { body += d; }).on("end", () => { const [code, text] = web(q.url, body && JSON.parse(body)); a.writeHead(code).end(text); }); }).on("upgrade", (request, socket) => {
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
        if (message.realtimeInput?.audio) { google.sound++; google.onSound(Buffer.from(message.realtimeInput.audio.data, "base64")); } else google.got.push(message);
      }
    });
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  return Object.assign(google, { port: server.address().port, close() { server.closeAllConnections(); server.close(); } });
}

/** Starts JARVIS and returns ways to work its companion. `browser` is added to its browser part's arguments. */
export async function openJarvis({ config, google, port, browser = "" }) {
  const dir = mkdtempSync(join(tmpdir(), "jarvis-app-"));
  writeFileSync(join(dir, "config.json"), JSON.stringify({ answer_mode: "write", set_up: true, ai_enabled: false, ...config }));
  const app = spawn(resolve(process.env.JARVIS_EXE), ["--startup"], { stdio: "ignore", env: { ...process.env, JARVIS_BESIDE: "1", JARVIS_DATA_DIR: dir, JARVIS_GOOGLE_ADDRESS: `http://127.0.0.1:${google.port}`, JARVIS_LIVE_ADDRESS: `ws://127.0.0.1:${google.port}/live`, WEBVIEW2_USER_DATA_FOLDER: join(dir, "webview"),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --use-fake-ui-for-media-stream --use-fake-device-for-media-stream ${browser}` } });
  const close = async () => {
    app.kill(); spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
    await sleep(500);
    try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { /* the browser part may still hold a file */ }
    if (existsSync(dir)) spawnSync("cmd", ["/c", "rmdir", "/s", "/q", dir], { stdio: "ignore" });
  };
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
    await until("the start", () => js(`!!document.querySelector('.pill .pill-button')`));
    return { dir, pid: app.pid, errors, cdp, js, invoke, emit, text, close };
  } catch (e) { await close(); throw e; }
}
