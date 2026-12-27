import assert from "node:assert/strict";
import { test } from "node:test";
import { Barge, type Move } from "../src/barge.ts";

/** A room: some seconds without him, so that it is known how loud it is there. */
const room = (level: number) => { const b = new Barge(); for (let i = 0; i < 60; i++) b.hear(level, false, 0); return b; };
const moves = (b: Barge, levels: number[], his = 0.4): Move[] => levels.map((l) => b.hear(l, true, his));

test("a voice stops him within a third of a second, and is heard at once", () => {
  assert.deepEqual(moves(room(0.02), [0.3, 0.32, 0.28]), ["duck", null, "cut"]);
  // Two short words with a gap between them.
  assert.equal(moves(room(0.02), [0.3, 0.03, 0.3, 0.03, 0.3]).at(-1), "cut");
  // Over a loud answer: the first word gets him to lower his voice, and then an ordinary voice is enough.
  assert.deepEqual(moves(room(0.02), [0.3, 0.14, 0.13, 0.14], 1), ["duck", null, null, "cut"]);
  // A quiet speaker in a quiet room, where a fixed limit would not have heard them.
  assert.equal(moves(room(0.01), [0.17, 0.18, 0.16]).at(-1), "cut");
});

test("a cough, his own echo and a loud room don't", () => {
  assert.deepEqual(moves(room(0.02), [0.5, 0.1, 0.02, 0.02, 0.02]), ["duck", null, null, "restore", null]);
  assert.ok(moves(room(0.02), Array(30).fill(0.1), 0.5).every((m) => m === null), "a quarter of his own voice comes back");
  assert.ok(moves(room(0.11), Array(30).fill(0.24), 0.3).every((m) => m === null), "a fan");
  assert.equal(moves(room(0.11), [0.45, 0.5, 0.45], 0.3).at(-1), "cut", "but speaking up does");
});

test("a room that gets quiet again is noticed soon, and talking isn't taken for the room", () => {
  const b = room(0.15);
  for (let i = 0; i < 20; i++) b.hear(0.02, false, 0);
  assert.ok(b.need(0) < 0.1);
  for (let i = 0; i < 12; i++) b.hear(i % 4 ? 0.4 : 0.03, false, 0);
  assert.ok(b.need(0) < 0.16, String(b.need(0)));
});

test("he is never left quiet after his answer has ended", () => {
  const b = room(0.02);
  assert.equal(b.hear(0.5, true, 0.4), "duck");
  assert.equal(b.hear(0.5, false, 0), "restore");
});
