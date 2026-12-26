import assert from "node:assert/strict";
import { test } from "node:test";
import { formula, head, route, scene, solid, ticks, wrap, type Kind, type Scene } from "../src/draw.ts";

const inside = (s: Scene) => {
  assert(s.width > 0 && s.width < 6000 && s.height > 0 && s.height < 9000, `size ${s.width} x ${s.height}`);
  for (const n of s.nodes) assert(n.x - n.w / 2 >= -1 && n.x + n.w / 2 <= s.width + 1 && n.y - n.h / 2 >= -1 && n.y + n.h / 2 <= s.height + 1, `${n.id} is off the paper`);
  for (const x of s.shapes) for (const v of Object.values(x)) assert(typeof v !== "number" || Number.isFinite(v), JSON.stringify(x));
};
const apart = (s: Scene) => s.nodes.forEach((a, i) => s.nodes.slice(i + 1).forEach((b) =>
  assert(Math.abs(a.x - b.x) >= (a.w + b.w) / 2 - 1 || Math.abs(a.y - b.y) >= (a.h + b.h) / 2 - 1, `${a.id} covers ${b.id}`)));

const SEARCH = `title: Binary search
(Start) -> low <= high?
low <= high? -> Look at the middle: yes
low <= high? -> (Not found): no
Look at the middle -> Is it the target?
Is it the target? -> (Found): yes
Is it the target? -> Keep the left half: too big
Is it the target? -> Keep the right half: too small
Keep the left half -> low <= high?
Keep the right half -> low <= high?`;

test("a flowchart with loops has every box in its place", () => {
  const s = scene("flow", SEARCH)!;
  assert.equal(s.nodes.length, 8);
  assert.equal(s.edges.length, 9);
  assert.equal(s.nodes.find((n) => n.id === "low <= high?")!.shape, "choice");
  assert.equal(s.nodes.find((n) => n.id === "Found")!.shape, "round");
  assert.equal(s.edges[1]!.label, "yes");
  const y = (id: string) => s.nodes.find((n) => n.id === id)!.y;
  assert(y("Start") < y("low <= high?") && y("low <= high?") < y("Look at the middle") && y("Look at the middle") < y("Keep the left half"));
  inside(s); apart(s);
  for (const [i, e] of s.edges.entries()) {
    const [a, b] = [e.from, e.to].map((id) => s.nodes.find((n) => n.id === id)!) as [any, any];
    const line = route(a, b, s.nodes, s.run, i);
    assert(!line.d.includes("NaN") && !head(a, b, line.d).includes("NaN"), line.d);
    // The way round a loop must not run through a neighbour.
    const across = line.d.match(/^M([-\d.]+) ([-\d.]+)H([-\d.]+)Q/);
    if (across) for (const n of s.nodes) if (n !== a && n !== b) assert(Math.abs(n.y - Number(across[2])) > n.h / 2 || (n.x - Number(across[1])) * (n.x - Number(across[3])) > 0, `${e.from} runs through ${n.id}`);
    assert(line.x > -1 && line.x < s.width + 1, `the arrow ${e.from} to ${e.to} leaves the paper at ${line.x} of ${s.width}`);
  }
});

test("chains, groups and colours are read", () => {
  const s = scene("flow", "Browser -> API -> Database: reads\nin Cloud: API, Database\nwarm: API")!;
  assert.deepEqual(s.edges.map((e) => [e.from, e.to, e.label]), [["Browser", "API", ""], ["API", "Database", "reads"]]);
  assert.deepEqual(s.groups, [{ name: "Cloud", ids: ["API", "Database"] }]);
  assert.equal(s.nodes[1]!.tone, "warm");
});

test("a mind map, a timeline and a sketch fit on their paper", () => {
  const m = scene("mind", "title: Rust\n- Safety\n  - Ownership\n  - Borrowing\n- Speed\n  - No garbage collector\n- Tools\n  - Cargo\n  - Clippy")!;
  assert.equal(m.nodes.length, 9);
  inside(m); apart(m);
  const x = (part: string) => m.nodes.find((n) => n.id.endsWith(part))!.x;
  assert(x("Safety") > x("Rust") && x("Tools") < x("Rust"), "branches go to both sides");
  const t = scene("timeline", "title: Space\n1957: Sputnik\nJuly 1969: People walk on the Moon\n- 1998 \u2014 The first part of the space station")!;
  assert.equal(t.steps, 3);
  inside(t);
  const s = scene("sketch", "title: A black hole\ncircle 50 30 8 dark: Singularity\nring 50 30 18 warm: Event horizon\narrow 95 8 -> 62 24: Light bends in\nshape 10 10 20 12 15 25 gold\ntext 50 58: Nothing gets out\nnonsense <script>alert(1)</script>")!;
  assert.equal(s.shapes.filter((x) => x.t !== "text").length, 4);
  inside(s);
  const words = s.shapes.filter((x) => x.t === "text");
  assert.equal(words.length, 4);
});

test("charts start bars at zero and never invent a value", () => {
  const s = scene("chart", "type: bar\ntitle: Sales\nunit: $\nJan: $1,200\nFeb: 1,800\nMar: 900")!;
  assert.deepEqual(s.shapes.filter((x) => x.tip).map((x) => x.tip), ["Jan: $1,200", "Feb: $1,800", "Mar: $900"]);
  inside(s);
  const two = scene("chart", "type: line\nseries: Apples, Pears\n2024: 10, 4\n2025: 12, 9")!;
  assert.equal(two.shapes.filter((x) => x.t === "circle").length, 4);
  assert.equal(scene("chart", "type: pie\nChrome: 60\nEdge: 25\nOther: 15")!.shapes.filter((x) => x.t === "path").length, 3);
  assert.equal(scene("chart", "type: bar\nJan: many"), null);
  assert.deepEqual(ticks(0, 95), [0, 25, 50, 75, 100]);
  assert(ticks(-3, 3).includes(0));
});

test("formulas are worked out by hand and nothing else is", () => {
  const at = (f: string, x: number) => formula(f)?.(x);
  assert.equal(at("2x^2 - 3x + 1", 2), 3);
  assert.equal(at("-x^2", 3), -9);
  assert.equal(at("2(x+1)(x-1)", 3), 16);
  assert.equal(at("|x - 4|", 1), 3);
  assert.equal(at("x^-1", 4), 0.25);
  assert(Math.abs(at("sin(pi x / 2)", 1)! - 1) < 1e-9 && Math.abs(at("\u221ax", 9)! - 3) < 1e-9 && Math.abs(at("e^x", 1)! - Math.E) < 1e-9);
  for (const bad of ["alert(1)", "x.constructor", "constructor(x)", "2 +", "(x", "x; y", "", "window", "toString x"]) assert.equal(formula(bad), null, bad);
  inside(scene("plot", "y = tan(x)\nx: -5 to 5\n(0, 0): start")!);
  inside(scene("plot", "y = 1/x\ny = x^2")!);
});

test("solid things and half-written drawings", () => {
  assert.equal(solid("title: Water\nball 0 0 0 0.6 red: O\nball 0.8 0.6 0 0.4 white: H\nstick 0 0 0 0.8 0.6 0")!.items.length, 3);
  assert.equal(scene("flow", "A -> B\nB -> Cal", true)!.nodes.length, 2);
  // However it is cut off, a drawing never breaks and never loses what it already showed.
  for (const [kind, text] of [["flow", SEARCH], ["mind", "- a\n  - b\n  - c\n- d"], ["timeline", "1: a\n2: b"], ["sketch", "circle 1 1 1: a\nbox 1 1 1 1: b"], ["chart", "a: 1\nb: 2"], ["plot", "y = x\nx: 0 to 4"], ["diagram", "A -> B: hi\nB -> A: yo"]] as [Kind, string][]) {
    let most = 0;
    for (let i = 0; i <= text.length; i++) {
      const s = scene(kind, text.slice(0, i), true), n = s ? s.nodes.length : 0;
      if (s) inside(s);
      assert(n >= most || kind === "mind", `${kind} lost a box at ${i}`);
      most = Math.max(most, n);
    }
  }
});

test("too much text is cut, not spilled", () => {
  assert.deepEqual(wrap("one two three", 7), ["one two", "three"]);
  assert(wrap("x".repeat(400), 20).length <= 4);
  const many = scene("flow", Array.from({ length: 300 }, (_, i) => `n${i} -> n${i + 1}`).join("\n"))!;
  assert(many.nodes.length <= 40);
  inside(many);
});
