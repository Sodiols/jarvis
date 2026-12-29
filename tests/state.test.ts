import assert from "node:assert/strict";
import { test } from "node:test";
import { wav } from "../src/mic.ts";
import { AFTERGLOW_MS, aloud, coreState, doing, mergeTask, notchPhase, ready, type Status, type Task } from "../src/state.ts";
import { exchange, pieces } from "../src/text.ts";

const task = (id: number, status: Status, at = 0): Task => ({
  id, status, request: "", tool: null, args: {}, risk: null, progress: null, result: null, data: null,
  evidence: null, error: null, recovery: null, created_at: 0, started_at: null, updated_at: at,
  origin: "owner", completed_at: !["AWAITING_APPROVAL", "RUNNING", "VERIFYING"].includes(status) ? at : null,
});

test("the core shows only what is really happening", () => {
  assert.equal(coreState([], false, false, 0), "READY");
  assert.equal(coreState([], false, true, 0), "UNDERSTANDING");
  assert.equal(coreState([], false, false, 0, true), "SPEAKING");
  assert.equal(coreState([task(1, "RUNNING")], false, false, 0, true), "EXECUTING");
  assert.equal(coreState([task(1, "RUNNING")], true, false, 0), "DORMANT");
  assert.equal(coreState([task(1, "RUNNING"), task(2, "AWAITING_APPROVAL")], false, false, 0), "AWAITING_AUTHORIZATION");
  assert.equal(coreState([task(1, "VERIFYING")], false, false, 0), "VERIFYING");
  const done = [task(1, "FAILED", 100), task(2, "COMPLETED", 200)];
  assert.equal(coreState(done, false, false, 300), "COMPLETED");
  assert.equal(coreState(done, false, false, 201 + AFTERGLOW_MS), "READY");
  assert.equal(coreState([task(1, "CANCELLED", 100)], false, false, 100), "INTERRUPTED");
  assert.equal(coreState([task(1, "BLOCKED", 100)], false, false, 100), "ERROR");
});

test("the core shows listening, thinking and speaking", () => {
  const chat = { ...task(1, "RUNNING"), tool: "chat" };
  assert.equal(coreState([chat], false, false, 0), "THINKING");
  assert.equal(coreState([chat], false, false, 0, true), "SPEAKING");
  assert.equal(coreState([chat], false, false, 0, true, "listening"), "LISTENING");
  assert.equal(coreState([], false, false, 0, false, "hearing"), "UNDERSTANDING");
  assert.equal(coreState([], true, false, 0, false, "listening"), "DORMANT");
  assert.equal(coreState([], false, false, 0, false, "connecting"), "CONNECTING");
  assert.equal(coreState([], false, false, 0, false, "live"), "LISTENING");
  assert.equal(coreState([], false, false, 0, true, "live"), "SPEAKING");
  assert.equal(coreState([task(1, "AWAITING_APPROVAL")], false, false, 0, false, "live"), "AWAITING_AUTHORIZATION");
});

test("sentences are read as soon as they are whole, once each", () => {
  const whole = "Hello there. You have 2.5 hours left! Anything else";
  let read = "";
  for (let i = 1; i <= whole.length; i++) read += ready(whole.slice(0, i), read.length, false);
  assert.equal(read, "Hello there. You have 2.5 hours left!");
  assert.equal(read + ready(whole, read.length, true), whole);
});

test("a recording is a valid 16 kHz WAV file", () => {
  const file = Buffer.from(wav(new Float32Array([0, 1, -2])));
  assert.equal(file.toString("latin1", 0, 4) + file.toString("latin1", 8, 12), "RIFFWAVE");
  assert.deepEqual([file.readUInt32LE(24), file.readUInt32LE(40), file.length], [16000, 6, 50]);
  assert.deepEqual([file.readInt16LE(44), file.readInt16LE(46), file.readInt16LE(48)], [0, 32767, -32767]);
});

test("late events never undo newer state", () => {
  const list = mergeTask([task(1, "RUNNING", 10)], task(2, "RUNNING", 11));
  assert.deepEqual(list.map((t) => t.id), [2, 1]);
  const done = mergeTask(list, task(1, "COMPLETED", 20));
  assert.equal(mergeTask(done, task(1, "RUNNING", 20)).at(-1)?.status, "COMPLETED");
  assert.equal(mergeTask(done, task(1, "RUNNING", 10)).at(-1)?.status, "COMPLETED");
});

test("only the opening of an answer is read aloud, without its markup", () => {
  const said = (result: string, tool = "chat") => aloud({ tool, result, error: null, progress: null });
  assert.equal(said("An **API** is a `contract`. See [docs](https://x.dev).\n\n## More\n- one"), "An API is a contract. See docs.");
  assert.equal(said("Chrome is open.\n\nI searched Google for tea.", "steps"), "Chrome is open. I searched Google for tea.");
  assert.equal(said("```js\nlet a = 1\n```"), "");
});

test("the core says what kind of work is running", () => {
  const running = (id: number, tool: string, origin: string) => ({ ...task(id, "RUNNING"), tool, origin });
  const now = Date.now();
  assert.equal(coreState([running(2, "web.research", "agent"), running(1, "chat", "owner")], false, false, now), "SEARCHING");
  assert.equal(coreState([running(2, "app.open", "agent"), running(1, "chat", "owner")], false, false, now), "EXECUTING");
  assert.equal(coreState([running(1, "screen.explain", "owner")], false, false, now), "READING_SCREEN");
  assert.equal(coreState([], false, false, now, false, "off", true), "RECORDING");
});

test("code and diagrams keep every character and step", () => {
  const code = "// add\nconst x = \"a\" + f(1); # not\n";
  assert.equal(pieces(code).map(([, t]) => t).join(""), code);
  assert.deepEqual(pieces("return 1").map(([k]) => k), ["word", "", "number"]);
  assert.deepEqual(exchange("Browser -> Server: GET /users\nServer --> Database\nnonsense"), { parts: ["Browser", "Server", "Database"], steps: [{ from: "Browser", to: "Server", text: "GET /users" }, { from: "Server", to: "Database", text: "" }] });
});

test("what nobody saw done is never shown as done", () => {
  assert.equal(coreState([task(1, "UNVERIFIED", 100)], false, false, 100), "UNSURE");
  assert.equal(coreState([task(1, "PARTIAL", 100)], false, false, 100), "UNSURE");
  assert.equal(aloud({ tool: "input.press", result: "I pressed Apply, but the value is still 30.", error: null, progress: null }), "I pressed Apply, but the value is still 30.");
});

test("the action and its target fit in one glance", () => {
  const change = { ...task(1, "RUNNING"), tool: "input.set", request: "lower it", data: { items: [{ control: "Contrast", from: "30", to: "25" }], now: "changing" } };
  assert.equal(doing(change), "Contrast: 30 \u2192 25");
  assert.equal(doing({ ...task(1, "RUNNING"), request: "open Chrome" }), "open Chrome");
  assert.equal(doing({ ...task(1, "RUNNING"), request: "x", progress: "looking on YouTube" }), "looking on YouTube");
});

test("the dynamic notch shows every state from real state only", () => {
  const base = { state: "READY" as const, paused: false, speaking: false, asking: false, waiting: 0, mic: "off", hasAnswer: false, recording: false, hasProblem: false };
  assert.equal(notchPhase(base), "idle");
  assert.equal(notchPhase({ ...base, state: "LISTENING" }), "listening");
  assert.equal(notchPhase({ ...base, state: "UNDERSTANDING" }), "understanding");
  assert.equal(notchPhase({ ...base, state: "THINKING" }), "thinking");
  assert.equal(notchPhase({ ...base, state: "SEARCHING" }), "thinking");
  assert.equal(notchPhase({ ...base, state: "SPEAKING" }), "speaking");
  assert.equal(notchPhase({ ...base, state: "EXECUTING" }), "executing");
  assert.equal(notchPhase({ ...base, state: "AWAITING_AUTHORIZATION" }), "approval");
  assert.equal(notchPhase({ ...base, asking: true }), "waiting");
  assert.equal(notchPhase({ ...base, state: "INTERRUPTED" }), "interrupted");
  assert.equal(notchPhase({ ...base, state: "COMPLETED", hasAnswer: true }), "completed");
  assert.equal(notchPhase({ ...base, state: "ERROR" }), "error");
  assert.equal(notchPhase({ ...base, state: "UNSURE" }), "error");
  assert.equal(notchPhase({ ...base, paused: true, state: "EXECUTING" }), "idle");
  assert.equal(notchPhase({ ...base, waiting: 1, state: "EXECUTING" }), "approval");
});
