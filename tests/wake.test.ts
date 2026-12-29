import assert from "node:assert/strict";
import { test } from "node:test";
import { joined, loudnessOf, Opening } from "../src/wake.ts";

const piece = (loud: number) => Int16Array.from({ length: 1600 }, (_, i) => (i % 2 ? 1 : -1) * loud * 32768 / 6);
/** Plays pieces of these loudnesses, and says at which ones something was to be looked at, and how long it was. */
const play = (o: Opening, levels: number[], answer: (n: number) => boolean = () => false) => levels.flatMap((l, i) => { const look = o.hear(piece(l)); if (!look) return []; if (!answer(i)) o.no(); return [[i, look.length]]; });
const quiet = (n: number) => Array(n).fill(0.01), talk = (n: number) => Array(n).fill(0.3);

test("only the first words after a silence are looked at", () => {
  const o = new Opening();
  assert.deepEqual(play(o, [...quiet(20), ...talk(60), ...quiet(5)]), [[34, 18]], "once, and not again in the middle of six seconds of talk");
  assert.equal(play(o, [...talk(7), ...quiet(6)])[0]?.[0], 9, "a short call is looked at as soon as it is over");
  assert.deepEqual(play(o, [...quiet(5), 0.4, 0.4, ...quiet(8)]), [], "a cough isn't");
  assert.deepEqual(play(o, quiet(400)), []);
});

test("a gap between words doesn't start again, and a loud room is got used to", () => {
  const o = new Opening();
  assert.equal(play(o, [...quiet(9), ...talk(5), ...quiet(2), ...talk(20), ...quiet(2), ...talk(20)]).length, 1);
  const fan = new Opening();
  play(fan, Array(80).fill(0.09));
  assert.deepEqual(play(fan, Array(100).fill(0.1)), []);
  assert.equal(play(fan, [...talk(20)]).length, 1, "somebody speaking up is still heard");
});

test("nothing that is said while it is looked at gets lost", () => {
  const o = new Opening();
  play(o, quiet(10));
  let asked = 0;
  for (let i = 0; i < 40; i++) if (o.hear(piece(0.2 + i / 1000))) asked++;
  assert.equal(asked, 1);
  const all = o.take();
  assert.equal(all.length, 43, "three pieces from before the first word, and all forty since");
  assert.equal(joined(all).byteLength, 43 * 3200);
  assert.ok(Math.abs(loudnessOf(piece(0.3)) - 0.3) < 0.01);
  assert.equal(o.hear(piece(0.3)), null, "and it starts anew");
});
