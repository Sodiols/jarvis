import assert from "node:assert/strict";
import { test } from "node:test";
import { calibrated, crossed, gapOf, Gestures, pitch, pose, Smooth, USUAL, type Gesture, type Point, type Raw } from "../src/gestures.ts";

/** A made-up hand at a place, with its fingers stretched or not, and a gap between thumb and first finger. */
function hand(x: number, y: number, how: "open" | "fist" | "point" | "corner" | "pinch" = "open", side: "left" | "right" = "right", size = 0.18): Raw {
  const p: Point[] = Array.from({ length: 21 }, () => ({ x, y }));
  const put = (i: number, dx: number, dy: number) => { p[i] = { x: x + (dx * size) / (4 / 3), y: y + dy * size }; };
  put(0, 0, 1);
  const out = [how !== "fist", how === "open", how === "open", how === "open"];
  [[5, -0.35], [9, 0], [13, 0.25], [17, 0.45]].forEach(([i, dx], f) => {
    put(i!, dx!, 0);
    if (out[f]) { put(i! + 1, dx!, -0.4); put(i! + 2, dx!, -0.7); put(i! + 3, dx!, -1); } else { put(i! + 1, dx!, -0.3); put(i! + 2, dx!, 0.1); put(i! + 3, dx!, 0.35); }
  });
  put(1, -0.4, 0.7); put(2, -0.6, 0.4); put(3, -0.8, 0.2);
  if (how === "open" || how === "corner") put(4, -1.05, 0); else if (how === "pinch") { put(8, -0.5, -0.45); put(4, -0.55, -0.4); for (const i of [12, 16, 20]) put(i, 0.2, -0.95); } else put(4, -0.2, 0.2);
  return { points: p, side };
}
const run = (g: Gestures, frames: Raw[][], from = 0, step = 33): Gesture[] => frames.flatMap((f, i) => g.see(f, from + i * step));
const still = (r: Raw[], n: number) => Array.from({ length: n }, () => r);

test("poses are told apart", () => {
  assert.deepEqual((["open", "fist", "point", "corner"] as const).map((h) => pose(hand(0.5, 0.5, h).points, 4 / 3)), ["open", "fist", "point", "corner"]);
  assert(gapOf(hand(0.5, 0.5, "pinch").points, 4 / 3) < 0.15 && gapOf(hand(0.5, 0.5).points, 4 / 3) > 0.9);
});

test("a pinch starts once, holds through a missed picture, and ends once", () => {
  const g = new Gestures();
  let seen = run(g, [...still([hand(0.4, 0.5)], 8), ...still([hand(0.4, 0.5, "pinch")], 6)]);
  assert.deepEqual(seen.map((e) => e.type), ["pinch"]);
  // Two pictures without the hand, then it is back, still holding.
  seen = run(g, [[], [], ...still([hand(0.42, 0.5, "pinch")], 3)], 14 * 33);
  assert.deepEqual(seen, []);
  assert(g.hands[0]!.pinching);
  seen = run(g, still([hand(0.42, 0.5)], 3), 19 * 33);
  assert.deepEqual(seen.map((e) => e.type), ["release"]);
  assert.deepEqual(run(g, still([], 10), 22 * 33).map((e) => e.type), ["lost"]);
});

test("a hand that only passes by does nothing", () => {
  assert.deepEqual(run(new Gestures(), [...still([hand(0.5, 0.5, "pinch")], 4), ...still([], 3)]).filter((e) => e.type === "pinch"), []);
  // One closed picture in between is a slip of the tracker.
  assert.deepEqual(run(new Gestures(), [...still([hand(0.5, 0.5)], 8), [hand(0.5, 0.5, "pinch")], ...still([hand(0.5, 0.5)], 4)]), []);
});

test("the pinch follows the owner's own setting", () => {
  const near = hand(0.5, 0.5);
  near.points[4] = { x: near.points[8]!.x - (0.36 * 0.18) / (4 / 3), y: near.points[8]!.y };
  near.points[12] = { ...near.points[12]! };
  const frames = [...still([hand(0.5, 0.5)], 8), ...still([near], 4)];
  assert.equal(run(new Gestures(), frames).length, 0);
  assert.equal(run(new Gestures({ ...USUAL, pinch: 130 }), frames).filter((e) => e.type === "pinch").length, 1);
});

test("swiping, wiping and framing are told apart", () => {
  const move = (n: number, at: (k: number) => Raw[]) => Array.from({ length: n }, (_, i) => at(i / (n - 1)));
  const rest = still([hand(0.3, 0.5)], 8);
  assert.deepEqual(run(new Gestures(), [...rest, ...move(9, (k) => [hand(0.3 + k * 0.4, 0.5)])]), [{ type: "swipe", to: "right" }]);
  assert.deepEqual(run(new Gestures(), [...rest, ...move(40, (k) => [hand(0.3 + k * 0.4, 0.5)])]), [], "slow is not a swipe");
  assert.deepEqual(run(new Gestures(), [...rest, ...move(9, (k) => [hand(0.3 + k * 0.4, 0.5, "fist")])]), [], "a fist is not a swipe");
  assert.deepEqual(run(new Gestures(), [...still([hand(0.45, 0.5, "open", "left"), hand(0.55, 0.5)], 8), ...move(10, (k) => [hand(0.45 - k * 0.3, 0.5, "open", "left"), hand(0.55 + k * 0.3, 0.5)])]).map((e) => e.type), ["wipe"]);
  const corners = [hand(0.3, 0.7, "corner", "left"), hand(0.7, 0.4, "corner")];
  const seen = run(new Gestures(), still(corners, 30));
  assert.equal(seen.length, 1);
  assert(seen[0]!.type === "frame" && seen[0]!.right > seen[0]!.left + 0.3);
});

test("two hands keep their own names when the tracker swaps them", () => {
  const g = new Gestures();
  run(g, still([hand(0.2, 0.5, "open", "left"), hand(0.8, 0.5)], 5));
  const ids = g.hands.map((h) => [h.id, Math.round(h.points[9]!.x * 10)]);
  run(g, still([hand(0.8, 0.5, "open", "left"), hand(0.2, 0.5)], 3), 5 * 33);
  assert.deepEqual(g.hands.map((h) => [h.id, Math.round(h.points[9]!.x * 10)]), ids);
});

test("shaking is smoothed, quick movement is not held back", () => {
  const s = new Smooth();
  let last = 0;
  const shake = Array.from({ length: 60 }, (_, i) => (last = s.next(0.5 + (i % 2 ? 0.004 : -0.004), i * 33)));
  assert(Math.max(...shake.slice(30)) - Math.min(...shake.slice(30)) < 0.004);
  for (let i = 0; i < 6; i++) last = s.next(0.9, 60 * 33 + i * 33);
  assert(last > 0.86, `${last}`);
});

test("the whole screen can be reached, and calibration finds how", () => {
  const g = new Gestures();
  assert.deepEqual([g.screen({ x: 0.16, y: 0.14 }), g.screen({ x: 0.9, y: 0.9 }), g.screen({ x: 0.5, y: 0.45 })].map((p) => [Math.round(p.x * 100), Math.round(p.y * 100)]), [[0, 0], [100, 100], [50, 50]]);
  const reached = Array.from({ length: 200 }, (_, i) => ({ x: 0.3 + 0.4 * ((i * 7) % 100) / 100, y: 0.2 + 0.3 * ((i * 13) % 100) / 100 })), gaps = Array.from({ length: 200 }, (_, i) => 0.1 + 0.9 * ((i * 11) % 100) / 100);
  const c = calibrated(reached, gaps)!;
  assert(Math.abs(c.area[0] - 0.31) < 0.03 && Math.abs(c.area[2] - 0.69) < 0.03 && c.pinch >= 50 && c.pinch <= 180, JSON.stringify(c));
  assert.equal(calibrated(reached.slice(0, 5), gaps), null);
  assert.equal(calibrated(reached.map(() => ({ x: 0.5, y: 0.5 })), gaps), null, "a hand that never moved teaches nothing");
});

test("a string sounds when a finger goes through it, longer ones lower", () => {
  const a = { x: 0.2, y: 0.5 }, b = { x: 0.8, y: 0.5 };
  assert(Math.abs(crossed({ x: 0.5, y: 0.4 }, { x: 0.5, y: 0.6 }, a, b)! - 0.5) < 1e-9);
  assert.equal(crossed({ x: 0.5, y: 0.4 }, { x: 0.5, y: 0.45 }, a, b), null);
  assert.equal(crossed({ x: 0.95, y: 0.4 }, { x: 0.95, y: 0.6 }, a, b), null, "past its end");
  assert(pitch(0.1) > pitch(0.4) && pitch(0.4) > pitch(0.9) && pitch(9) > 80 && pitch(0) < 1400);
});

import { board, carry, letGo, under, type Held } from "../src/stage.ts";
import { Clap } from "../src/music.ts";
import type { Hand } from "../src/gestures.ts";

const at = (id: number, x: number, y: number, speed = { x: 0, y: 0 }): Hand => ({ id, side: "right", points: [], hold: { x, y }, tip: { x, y }, pinching: true, since: 0, from: { x, y }, speed, pose: "other", size: 0.2 });

test("panes stand at both sides, can be carried, pulled apart and thrown", () => {
  const b = board("1", "Reactor", "flow", "title: How a reactor works\nUranium fuel -> Fission -> Heat -> Boiling water -> Steam turbine -> Electricity\n", "");
  assert.equal(b.panes.length, 6);
  assert(b.panes.every((p) => p.x < 0.3 || p.x > 0.7) && b.panes[0]!.y < b.panes[2]!.y && b.panes[3]!.y > b.panes[5]!.y);
  const p = under(b.panes, { x: 0.16, y: 0.2 })!;
  assert.equal(p.id, "Uranium fuel");
  const held = new Map<number, Held>([[1, { pane: p.id, dx: p.x - 0.15, dy: 0, gap: 0, scale: 1, opened: false }]]);
  assert.equal(carry(b.panes, held, [at(1, 0.4, 0.5)]), null);
  assert(Math.abs(p.x - 0.41) < 1e-9 && p.y === 0.5);
  // A second hand takes the same pane, and both pull.
  held.set(2, { pane: p.id, dx: 0, dy: 0, gap: 0, scale: 1, opened: false });
  assert.equal(carry(b.panes, held, [at(1, 0.4, 0.5), at(2, 0.5, 0.5)]), null);
  assert.equal(carry(b.panes, held, [at(1, 0.35, 0.5), at(2, 0.5, 0.5)]), null, "not far enough");
  assert.equal(carry(b.panes, held, [at(1, 0.3, 0.5), at(2, 0.5, 0.5)])?.id, "Uranium fuel");
  assert.equal(carry(b.panes, held, [at(1, 0.2, 0.5), at(2, 0.6, 0.5)]), null, "it opens once");
  assert.equal(letGo(b.panes, held, at(2, 0.6, 0.5, { x: 3, y: 0 }), 0), null, "one hand still holds it");
  held.clear();
  held.set(1, { pane: "Heat", dx: 0, dy: 0, gap: 0, scale: 1, opened: false });
  assert.equal(letGo(b.panes, held, at(1, 0.3, 0.5, { x: 0.1, y: 0 }), 0), "put");
  held.set(1, { pane: "Heat", dx: 0, dy: 0, gap: 0, scale: 1, opened: false });
  assert.equal(letGo(b.panes, held, at(1, 0.3, 0.5, { x: 2, y: -1 }), 5), "thrown");
  assert.equal(under(b.panes, b.panes.find((x) => x.id === "Heat")!), undefined, "what flies away can't be grabbed");
  // A later version of the same drawing keeps every box where it was put.
  const next = board("1", "Reactor", "flow", "Uranium fuel -> Fission -> Heat -> Boiling water -> Steam turbine -> Electricity -> Homes\n", "", b);
  assert.equal(next.panes.find((x) => x.id === "Uranium fuel")!.y, 0.5);
  assert.equal(board("2", "Hi", null, "", "Just **words**.\n\nMore").panes[0]!.text, "Just words.");
});

test("a clap is heard, talking and music are not", () => {
  const hear = (sound: [number, number][]) => { const c = new Clap(); return sound.filter(([loud, sharp], i) => c.hears(loud, sharp, i * 16)).length; };
  const quiet = Array.from({ length: 30 }, (): [number, number] => [0.01, 0.1]);
  assert.equal(hear([...quiet, [0.8, 0.5], [0.5, 0.5], [0.1, 0.3], ...quiet]), 1);
  assert.equal(hear([...quiet, ...Array.from({ length: 40 }, (_, i): [number, number] => [0.3 + 0.2 * Math.sin(i / 3), 0.15])]), 0);
  assert.equal(hear([...quiet, ...Array.from({ length: 40 }, (): [number, number] => [0.5, 0.5]), ...quiet]), 0, "a long loud sound is no clap");
});
