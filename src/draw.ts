/** Turns the few plain lines an AI writes into a drawing. Nothing here touches the page, and nothing in the text can
 * become code: every line is read by a fixed pattern, numbers are limited, and lines that fit no pattern are skipped. */
import { exchange } from "./text.ts";

export const KINDS = ["diagram", "flow", "mind", "timeline", "chart", "plot", "sketch", "solid"] as const;
export type Kind = (typeof KINDS)[number];
export const isDrawing = (language: string): language is Kind => (KINDS as readonly string[]).includes(language);

export type Tone = "accent" | "warm" | "violet" | "gold" | "pink" | "good" | "bad" | "dim" | "plain";
const TONES: Record<string, Tone> = {
  accent: "accent", blue: "accent", cyan: "accent", water: "accent", warm: "warm", orange: "warm", hot: "warm", violet: "violet", purple: "violet",
  gold: "gold", yellow: "gold", sun: "gold", pink: "pink", good: "good", green: "good", bad: "bad", red: "bad", dim: "dim", dark: "dim", grey: "dim", gray: "dim", plain: "plain", white: "plain",
};
/** Fixed order, checked for colour-blind readers on the panel's own background. */
export const SERIES: Tone[] = ["accent", "warm", "violet", "gold", "pink"];

export interface Node { id: string; x: number; y: number; w: number; h: number; lines: string[]; shape: "box" | "choice" | "round" | "plain"; tone: Tone; i: number }
export interface Edge { from: string; to: string; label: string; i: number }
export type Shape = { i: number; tone: Tone; name?: string; tip?: string } & (
  | { t: "circle"; x: number; y: number; r: number; fill: boolean }
  | { t: "rect"; x: number; y: number; w: number; h: number; fill: boolean; round?: number }
  | { t: "path"; d: string; fill?: boolean; arrow?: boolean; dash?: boolean; thin?: boolean }
  | { t: "text"; x: number; y: number; text: string; anchor: "start" | "middle" | "end"; size: number; quiet?: boolean });
export interface Scene {
  kind: Kind;
  title: string;
  width: number;
  height: number;
  nodes: Node[];
  edges: Edge[];
  shapes: Shape[];
  /** Frames around nodes that belong together. */
  groups: { name: string; ids: string[] }[];
  /** Whether arrows leave downwards or sideways. */
  run: "down" | "side";
  /** How many steps it is revealed in. */
  steps: number;
}

export interface Solid {
  title: string;
  items: ({ tone: Tone; name: string; i: number } & (
    | { t: "ball"; at: P3; r: number }
    | { t: "stick"; at: P3; to: P3 }
    | { t: "box"; at: P3; size: P3 }))[];
}
export type P3 = [number, number, number];

const clamp = (n: number, low: number, high: number) => Math.min(high, Math.max(low, Number.isFinite(n) ? n : low));
const NUM = "(-?\\d+(?:\\.\\d+)?)";
const tidy = (text: string, most = 80) => text.replace(/[*_`]/g, "").trim().slice(0, most);

/** Lines of the source, with a "title: ..." line taken out. */
function read(source: string): { title: string; lines: string[] } {
  let title = "";
  const lines = source.split("\n").slice(0, 200).filter((l) => {
    const m = l.match(/^\s*title\s*:\s*(.+)$/i);
    if (m) title = tidy(m[1]!);
    return !m && l.trim() !== "";
  });
  return { title, lines };
}

/** Cuts text into lines no wider than about `most` letters. */
export function wrap(text: string, most: number, limit = 4): string[] {
  const out: string[] = [];
  for (const word of text.split(/\s+/).flatMap((w) => w.match(new RegExp(`.{1,${most}}`, "g")) ?? [])) {
    if (out.length && out.at(-1)!.length + word.length + 1 <= most) out[out.length - 1] += ` ${word}`;
    else out.push(word);
  }
  if (out.length > limit) { out.length = limit; out[limit - 1] = `${out[limit - 1]!.slice(0, most - 1)}\u2026`; }
  return out.length ? out : [""];
}

const LETTER = 6.5, LINE = 15;
function box(id: string, text: string, shape: Node["shape"], tone: Tone, i: number, most = 20): Node {
  const lines = wrap(text, most);
  const wide = Math.max(...lines.map((l) => l.length)) * LETTER;
  return { id, x: 0, y: 0, w: Math.max(56, wide + (shape === "choice" ? 44 : 24)), h: lines.length * LINE + (shape === "choice" ? 26 : 16), lines, shape, tone, i };
}

const empty = (kind: Kind, title: string): Scene => ({ kind, title, width: 0, height: 0, nodes: [], edges: [], shapes: [], groups: [], run: "down", steps: 0 });

/** Reads a drawing, or returns null when nothing in it can be drawn. `growing` leaves out the last line, which may be half written. */
export function scene(kind: Kind, source: string, growing = false): Scene | null {
  const text = growing ? source.slice(0, Math.max(0, source.lastIndexOf("\n"))) : source;
  const s = kind === "flow" ? flow(text) : kind === "mind" ? mind(text) : kind === "timeline" ? timeline(text) : kind === "chart" ? chart(text)
    : kind === "plot" ? plot(text) : kind === "sketch" ? sketch(text) : kind === "diagram" ? talk(text) : null;
  if (!s || !(s.nodes.length || s.shapes.length)) return null;
  s.steps = 1 + Math.max(...s.nodes.map((n) => n.i), ...s.edges.map((e) => e.i), ...s.shapes.map((x) => x.i));
  return s;
}

// ---- Flowcharts, processes, architecture, relationships ----

function flow(source: string): Scene {
  const { title, lines } = read(source);
  const s = empty("flow", title);
  const tones = new Map<string, Tone>();
  let order = 0;
  const node = (raw: string): string => {
    const m = tidy(raw, 90).match(/^(\(?)(.*?)(\)?)$/)!;
    const round = !!m[1] && !!m[3];
    const id = (round ? m[2]! : tidy(raw, 90)).trim();
    if (!id) return "";
    if (!s.nodes.some((n) => n.id === id)) {
      if (s.nodes.length >= 40) return "";
      s.nodes.push(box(id, id, round ? "round" : id.endsWith("?") ? "choice" : "box", "accent", order++, id.endsWith("?") ? 16 : 20));
    }
    return id;
  };
  for (const line of lines) {
    const group = line.match(/^\s*in\s+(.+?)\s*:\s*(.+)$/i);
    if (group && !/->/.test(line)) { s.groups.push({ name: tidy(group[1]!, 40), ids: group[2]!.split(",").map((x) => tidy(x, 90)) }); continue; }
    const colour = line.match(/^\s*(\w+)\s*:\s*(.+)$/);
    if (colour && TONES[colour[1]!.toLowerCase()] && !/->/.test(line)) { for (const id of colour[2]!.split(",")) tones.set(tidy(id, 90), TONES[colour[1]!.toLowerCase()]!); continue; }
    if (!/-+>/.test(line)) { if (!/[{}<>;=]/.test(line)) node(line.replace(/^\s*[-*]\s+/, "")); continue; }
    // "A -> B -> C: why" gives the last arrow its words. A colon followed by a space ends the names.
    const [, names = "", label = ""] = line.match(/^(.*?)(?::\s+(.*))?$/)!;
    const chain = names.split(/\s*-+>+\s*/).map(node);
    chain.slice(1).forEach((to, n) => {
      const from = chain[n]!;
      if (!from || !to || s.edges.length >= 70 || s.edges.some((e) => e.from === from && e.to === to)) return;
      const target = s.nodes.find((x) => x.id === to)!;
      s.edges.push({ from, to, label: n === chain.length - 2 ? tidy(label, 40) : "", i: Math.max(target.i, s.nodes.find((x) => x.id === from)!.i) });
    });
  }
  for (const n of s.nodes) n.tone = tones.get(n.id) ?? n.tone;
  s.groups = s.groups.map((g) => ({ ...g, ids: g.ids.filter((id) => s.nodes.some((n) => n.id === id)) })).filter((g) => g.ids.length);
  arrange(s);
  return s;
}

/** Puts nodes in rows, so arrows mostly run downwards and rarely cross. */
function arrange(s: Scene) {
  const out = (id: string) => s.edges.filter((e) => e.from === id);
  // An arrow back to something still being walked through closes a loop, and must not push its target down.
  const back = new Set<Edge>(), state = new Map<string, 1 | 2>();
  const walk = (id: string) => {
    state.set(id, 1);
    for (const e of out(id)) { if (state.get(e.to) === 1) back.add(e); else if (!state.has(e.to)) walk(e.to); }
    state.set(id, 2);
  };
  const starts = s.nodes.filter((n) => !s.edges.some((e) => e.to === n.id && e.from !== n.id));
  for (const n of [...starts, ...s.nodes]) if (!state.has(n.id)) walk(n.id);
  const forward = s.edges.filter((e) => !back.has(e));
  const row = new Map(s.nodes.map((n) => [n.id, 0]));
  for (let again = true, limit = 0; again && limit <= s.nodes.length; limit++) {
    again = false;
    for (const e of forward) if (row.get(e.to)! < row.get(e.from)! + 1) { row.set(e.to, row.get(e.from)! + 1); again = true; }
  }
  const rows: Node[][] = [];
  for (const n of s.nodes) (rows[row.get(n.id)!] ??= []).push(n);
  const level = rows.filter(Boolean);
  const near = (n: Node, up: boolean) => forward.filter((e) => (up ? e.to : e.from) === n.id).map((e) => s.nodes.find((x) => x.id === (up ? e.from : e.to))!);
  const GAP = 26;
  const spread = (r: Node[]) => {
    // Keeps the wished places, pushed apart where boxes would touch, and centred on what was wished.
    const wished = r.reduce((a, n) => a + n.x, 0) / r.length;
    for (let i = 1; i < r.length; i++) r[i]!.x = Math.max(r[i]!.x, r[i - 1]!.x + r[i - 1]!.w / 2 + r[i]!.w / 2 + GAP);
    const shift = wished - r.reduce((a, n) => a + n.x, 0) / r.length;
    for (const n of r) n.x += shift;
  };
  for (const r of level) { r.forEach((n, i) => { n.x = i * 150; }); spread(r); }
  for (let pass = 0; pass < 6; pass++) {
    const up = pass % 2 === 0;
    for (const r of up ? level : [...level].reverse()) {
      for (const n of r) { const p = near(n, up); if (p.length) n.x = p.reduce((a, q) => a + q.x, 0) / p.length + (r.indexOf(n) - (r.length - 1) / 2) * 0.01; }
      r.sort((a, b) => a.x - b.x);
      spread(r);
    }
  }
  let y = title(s);
  const labelled = s.edges.some((e) => e.label);
  for (const r of level) {
    const tall = Math.max(...r.map((n) => n.h));
    for (const n of r) n.y = y + tall / 2;
    y += tall + (labelled ? 44 : 32);
  }
  fit(s, s.edges.some((e) => back.has(e)) || s.groups.length > 0 || level.length > 2 && forward.some((e) => row.get(e.to)! - row.get(e.from)! > 1) ? 46 : 12);
}

const title = (s: Scene) => (s.title ? 34 : 12);

/** Moves everything so that it starts at the margin, and sets the size of the paper. */
function fit(s: Scene, side = 12) {
  const left = Math.min(...s.nodes.map((n) => n.x - n.w / 2)), right = Math.max(...s.nodes.map((n) => n.x + n.w / 2));
  if (!s.nodes.length) return;
  const least = Math.max(260, s.title.length * 7.4 + 24), extra = Math.max(0, least - (right - left + side * 2)) / 2;
  for (const n of s.nodes) n.x += side + extra - left;
  s.width = right - left + side * 2 + extra * 2;
  s.height = Math.max(...s.nodes.map((n) => n.y + n.h / 2)) + 14;
}

/** The line of an arrow between two boxes, wherever they have been moved to, and where its words go. */
export function route(a: Node, b: Node, all: Node[], run: "down" | "side", index = 0): { d: string; x: number; y: number } {
  const at = (p: number[][], t: number) => [0, 1].map((k) => (1 - t) ** 3 * p[0]![k]! + 3 * (1 - t) ** 2 * t * p[1]![k]! + 3 * (1 - t) * t * t * p[2]![k]! + t ** 3 * p[3]![k]!) as [number, number];
  const curve = (p: number[][], t = 0.5) => { const [x, y] = at(p, t); return { d: `M${p[0]!.map(r1)}C${p[1]!.map(r1)} ${p[2]!.map(r1)} ${p[3]!.map(r1)}`, x, y }; };
  if (a === b) { const x = a.x + a.w / 2, y = a.y; return { d: `M${r1(x)} ${r1(y - 6)}c26 -8 26 20 2 12`, x: x + 26, y }; }
  const beside = Math.abs(b.x - a.x) - (a.w + b.w) / 2, above = Math.abs(b.y - a.y) - (a.h + b.h) / 2;
  const right = b.x > a.x ? 1 : -1, down = b.y > a.y ? 1 : -1;
  const sideways = beside > 8 && (run === "side" || above < 12);
  const ends = sideways
    ? [[a.x + right * a.w / 2, a.y], [a.x + right * (a.w / 2 + beside / 2), a.y], [b.x - right * (b.w / 2 + beside / 2), b.y], [b.x - right * b.w / 2, b.y]]
    : [[a.x, a.y + down * a.h / 2], [a.x, a.y + down * (a.h / 2 + above / 2)], [b.x, b.y - down * (b.h / 2 + above / 2)], [b.x, b.y - down * b.h / 2]];
  const hit = (p: number[][]) => all.some((n) => n !== a && n !== b && [0.15, 0.3, 0.45, 0.6, 0.75, 0.9].some((t) => { const [x, y] = at(p, t); return Math.abs(x - n.x) < n.w / 2 + 3 && Math.abs(y - n.y) < n.h / 2 + 3; }));
  if ((sideways || (above > 8 && (down === 1 || run === "side"))) && !hit(ends)) return curve(ends, sideways ? 0.5 : 0.42);
  // Around the outside, on the side that is nearer.
  const between = all.filter((n) => n.y + n.h / 2 > Math.min(a.y, b.y) - 4 && n.y - n.h / 2 < Math.max(a.y, b.y) + 4);
  const far = Math.max(...between.map((n) => n.x + n.w / 2)) + 16 + (index % 3) * 8, near = Math.min(...between.map((n) => n.x - n.w / 2)) - 16 - (index % 3) * 8;
  const goRight = far - Math.max(a.x, b.x) <= Math.min(a.x, b.x) - near, X = goRight ? far : near, k = goRight ? 1 : -1;
  // A neighbour in the same row would be run through, so then it leaves from below.
  const under = between.some((n) => n !== a && n !== b && Math.abs(n.y - a.y) < n.h / 2 + 2 && k * (n.x - a.x) > 0);
  const y1 = under ? a.y + a.h / 2 + 9 : a.y, y2 = b.y, r = Math.min(12, Math.abs(y2 - y1) / 2), v = y2 > y1 ? 1 : -1;
  const start = under ? `M${r1(a.x)} ${r1(a.y + a.h / 2)}V${r1(y1)}` : `M${r1(a.x + k * a.w / 2)} ${r1(y1)}`;
  return { d: `${start}H${r1(X - k * r)}Q${r1(X)} ${r1(y1)} ${r1(X)} ${r1(y1 + v * r)}V${r1(y2 - v * r)}Q${r1(X)} ${r1(y2)} ${r1(X - k * r)} ${r1(y2)}H${r1(b.x + k * b.w / 2)}`, x: X, y: (y1 + y2) / 2 };
}
const r1 = (n: number) => Math.round(n * 10) / 10;

/** An arrowhead at the end of a path made by `route`. */
export function head(a: Node, b: Node, d: string): string {
  const all = d.match(/-?\d+(?:\.\d+)?/g)!.map(Number);
  if (a === b) return "";
  const n = all.length;
  // A path that ends in "H" gives one number; its height is the box's middle.
  const flat = /H[^HVQC]*$/.test(d);
  const x = flat ? all[n - 1]! : all[n - 2]!, y = flat ? b.y : all[n - 1]!;
  const fromX = flat ? all[n - 3]! : all[n - 4]!, fromY = flat ? b.y : all[n - 3]!;
  const angle = Math.atan2(y - fromY, x - fromX), p = (turn: number) => `${r1(x - 8 * Math.cos(angle + turn))} ${r1(y - 8 * Math.sin(angle + turn))}`;
  return `M${p(0.45)}L${r1(x)} ${r1(y)}L${p(-0.45)}`;
}

// ---- Mind maps ----

function mind(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("mind", "");
  s.run = "side";
  type Item = { n: Node; kids: Item[]; depth: number };
  const root: Item = { n: box(name, name, "round", "accent", 0, 18), kids: [], depth: -1 };
  const path: { indent: number; item: Item }[] = [];
  for (const [i, line] of lines.slice(0, 60).entries()) {
    const m = line.replace(/\t/g, "  ").match(/^(\s*)(?:[-*+]\s+|\d+[.)]\s+)?(.+)$/);
    if (!m) continue;
    const indent = m[1]!.length, text = tidy(m[2]!, 90);
    if (!text) continue;
    while (path.length && path.at(-1)!.indent >= indent) path.pop();
    const up = path.at(-1)?.item ?? root;
    const item: Item = { n: box(`${i} ${text}`, text, "box", "accent", s.nodes.length + 1, 22), kids: [], depth: up.depth + 1 };
    s.nodes.push(item.n);
    up.kids.push(item);
    path.push({ indent, item });
  }
  let top = root;
  if (!name && root.kids.length === 1) { top = root.kids[0]!; s.nodes.shift(); }
  if (!top.kids.length && !name) return s;
  if (!name && top === root) root.n = box("", "Topic", "round", "accent", 0);
  top.n.shape = "round";
  s.nodes.unshift(top.n);
  const size = (t: Item): number => Math.max(t.n.h + 10, t.kids.reduce((a, k) => a + size(k), 0));
  // Branches go to both sides, so the map stays readable instead of growing into one tall list.
  const half = top.kids.reduce((a, k) => a + size(k), 0) / 2;
  const right: Item[] = [], left: Item[] = [];
  let used = 0;
  for (const k of top.kids) { if (used < half || !right.length) { right.push(k); used += size(k); } else left.push(k); }
  const lay = (items: Item[], side: 1 | -1, edge: number, y: number, tone?: Tone) => {
    for (const [i, t] of items.entries()) {
      const tall = size(t);
      t.n.tone = tone ?? SERIES[(top.kids.indexOf(t) < 0 ? i : top.kids.indexOf(t)) % SERIES.length]!;
      t.n.x = edge + side * (30 + t.n.w / 2);
      t.n.y = y + tall / 2;
      lay(t.kids, side, t.n.x + side * t.n.w / 2, y + (tall - t.kids.reduce((a, k) => a + size(k), 0)) / 2, t.n.tone);
      y += tall;
    }
  };
  const tall = (list: Item[]) => list.reduce((a, k) => a + size(k), 0), whole = Math.max(tall(right), tall(left), top.n.h);
  top.n.x = 0; top.n.y = 12 + whole / 2;
  lay(right, 1, top.n.w / 2, 12 + (whole - tall(right)) / 2);
  lay(left, -1, -top.n.w / 2, 12 + (whole - tall(left)) / 2);
  const link = (t: Item) => { for (const k of t.kids) { s.edges.push({ from: t.n.id, to: k.n.id, label: "", i: k.n.i }); link(k); } };
  link(top);
  // Each branch appears with everything on it, the middle first.
  s.nodes.forEach((n) => { if (n === top.n) n.i = 0; });
  fit(s);
  return s;
}

// ---- Timelines ----

function timeline(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("timeline", name);
  const items = lines.slice(0, 30).flatMap((l) => { const m = l.replace(/^\s*[-*]\s+/, "").match(/^\s*(.{1,28}?)\s*(?::\s+|\s+[|\u2013\u2014]\s+)(.+)$/); return m ? [{ when: tidy(m[1]!, 28), what: tidy(m[2]!, 160) }] : []; });
  if (!items.length) return s;
  const across = Math.max(...items.map((x) => x.when.length)) * 7 + 22, wide = 480;
  let y = title(s) + 12;
  const from = y;
  items.forEach(({ when, what }, i) => {
    const words = wrap(what, Math.floor((wide - across - 40) / 6.4), 4);
    s.shapes.push({ t: "text", x: across - 12, y: y + 4, text: when, anchor: "end", size: 13, tone: "accent", i, name: `${when}: ${what}` });
    s.shapes.push({ t: "circle", x: across + 4, y, r: 5, fill: true, tone: "accent", i });
    words.forEach((w, n) => s.shapes.push({ t: "text", x: across + 24, y: y + 4 + n * LINE, text: w, anchor: "start", size: 13, tone: "plain", i, name: `${when}: ${what}` }));
    const next = y + words.length * LINE + 18;
    if (i < items.length - 1) s.shapes.push({ t: "path", d: `M${across + 4} ${y + 9}V${next - 9}`, tone: "dim", i: i + 1 });
    y = next;
  });
  s.width = wide;
  s.height = Math.max(from + 20, y - 4);
  return s;
}

// ---- Bar, line and pie charts ----

/** Round numbers for an axis that covers low to high. */
export function ticks(low: number, high: number, about = 4): number[] {
  if (!(high > low)) high = low + 1;
  const rough = (high - low) / about, size = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * size).find((m) => m >= rough * 0.999)!;
  const out: number[] = [];
  for (let n = Math.floor(low / step + 1e-9); n * step < high + step * 0.999 && out.length < 12; n++) out.push(Number((n * step).toPrecision(12)));
  return out;
}
export const short = (n: number) => { const a = Math.abs(n); const [d, u] = a >= 1e9 ? [1e9, "B"] : a >= 1e6 ? [1e6, "M"] : a >= 1e4 ? [1e3, "K"] : [1, ""]; return `${Number((n / d).toPrecision(4)).toLocaleString("en-US")}${u}`; };

function chart(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("chart", name);
  let type = "bar", unit = "", names: string[] = [];
  const rows: { label: string; values: number[] }[] = [];
  for (const line of lines.slice(0, 60)) {
    const m = line.replace(/^\s*[-*]\s+/, "").match(/^\s*(.+?)\s*:\s*(.+)$/);
    if (!m) continue;
    const key = m[1]!.toLowerCase();
    if (key === "type") type = /pie|donut/.test(m[2]!) ? "pie" : /line|area/.test(m[2]!) ? "line" : "bar";
    else if (key === "unit") unit = tidy(m[2]!, 12);
    else if (key === "series") names = m[2]!.split(",").map((x) => tidy(x, 24)).slice(0, SERIES.length);
    else {
      const values = m[2]!.split(/,\s+|\s*\|\s*|,(?!\d{3}\b)/).map((v) => Number(v.replace(/[,\s$%\u20ac\u00a3]/g, "").replace(/(\d)[a-z]+$/i, "$1") || NaN)).slice(0, SERIES.length);
      if (values.every(Number.isFinite)) rows.push({ label: tidy(m[1]!, 26), values });
    }
  }
  if (!rows.length) return s;
  const say = (v: number) => `${unit && /^[$\u20ac\u00a3\u09f3]/.test(unit) ? unit : ""}${short(v)}${unit && !/^[$\u20ac\u00a3\u09f3]/.test(unit) ? (unit === "%" ? "%" : ` ${unit}`) : ""}`;
  if (type === "pie") {
    const all = rows.map((r) => ({ label: r.label, v: Math.max(0, r.values[0]!) })).sort((a, b) => b.v - a.v);
    // More slices than colours can be told apart are one "Other".
    const kept = all.length > SERIES.length ? [...all.slice(0, SERIES.length - 1), { label: "Other", v: all.slice(SERIES.length - 1).reduce((a, r) => a + r.v, 0) }] : all;
    const sum = kept.reduce((a, r) => a + r.v, 0);
    if (!(sum > 0)) return s;
    const cy = title(s) + 92, cx = 100, R = 84, hole = 50;
    let turn = -Math.PI / 2;
    kept.forEach((r, i) => {
      const size = (r.v / sum) * Math.PI * 2, end = turn + Math.min(size, Math.PI * 2 - 0.001), p = (a: number, q: number) => `${r1(cx + q * Math.cos(a))} ${r1(cy + q * Math.sin(a))}`, big = size > Math.PI ? 1 : 0;
      const share = `${Math.round((r.v / sum) * 100)}%`;
      s.shapes.push({ t: "path", d: `M${p(turn, R)}A${R} ${R} 0 ${big} 1 ${p(end, R)}L${p(end, hole)}A${hole} ${hole} 0 ${big} 0 ${p(turn, hole)}Z`, fill: true, tone: SERIES[i]!, i, tip: `${r.label}: ${say(r.v)} (${share})`, name: r.label });
      s.shapes.push({ t: "rect", x: 214, y: title(s) + 14 + i * 26, w: 10, h: 10, round: 2, fill: true, tone: SERIES[i]!, i });
      s.shapes.push({ t: "text", x: 232, y: title(s) + 23 + i * 26, text: `${r.label}  ${share}`, anchor: "start", size: 13, tone: "plain", i, name: r.label });
      turn += size;
    });
    s.width = 440; s.height = cy + R + 12;
    return s;
  }
  const many = Math.max(...rows.map((r) => r.values.length)), all = rows.flatMap((r) => r.values);
  const legend = many > 1 ? 22 : 0, top = title(s) + legend + 6;
  // Bars start at zero, or their lengths would lie. A line may start near its lowest point.
  const least = Math.min(...all), most = Math.max(...all), span = most - least;
  const marks = ticks(type === "bar" || least >= 0 && least < span ? Math.min(0, least) : least, type === "bar" ? Math.max(0, most) : most);
  const low = marks[0]!, high = marks.at(-1)!;
  if (many > 1) {
    let x = 12;
    for (let n = 0; n < many; n++) {
      const label = names[n] ?? `Series ${n + 1}`;
      s.shapes.push({ t: "rect", x, y: title(s) - 2, w: 10, h: 10, round: 2, fill: true, tone: SERIES[n]!, i: 0 }, { t: "text", x: x + 15, y: title(s) + 8, text: label, anchor: "start", size: 12, tone: "plain", i: 0 });
      x += 34 + label.length * 6.6;
    }
  }
  const wide = 520;
  if (type === "bar" && many === 1 && (rows.length > 7 || rows.some((r) => r.label.length > 11))) {
    // Long names read better beside the bars than under them.
    const left = Math.min(180, Math.max(...rows.map((r) => r.label.length)) * 6.6 + 18), X = (v: number) => left + ((v - low) / (high - low)) * (wide - left - 64);
    rows.forEach((r, i) => {
      const y = top + i * 26, a = Math.min(X(0), X(r.values[0]!)), w = Math.max(1, Math.abs(X(r.values[0]!) - X(0)));
      s.shapes.push({ t: "text", x: left - 8, y: y + 13, text: r.label, anchor: "end", size: 12, tone: "plain", i, name: r.label });
      s.shapes.push({ t: "path", d: bar(a, y, w, 17, r.values[0]! >= 0 ? "right" : "left"), fill: true, tone: "accent", i, tip: `${r.label}: ${say(r.values[0]!)}`, name: r.label });
      s.shapes.push({ t: "text", x: a + w + 6, y: y + 13, text: say(r.values[0]!), anchor: "start", size: 12, tone: "plain", quiet: true, i });
    });
    s.width = wide; s.height = top + rows.length * 26 + 6;
    return s;
  }
  const left = Math.max(...marks.map((m) => short(m).length)) * 6.8 + 16, tall = 190, bottom = top + tall, Y = (v: number) => bottom - ((v - low) / (high - low)) * tall;
  for (const m of marks) {
    s.shapes.push({ t: "path", d: `M${r1(left)} ${r1(Y(m))}H${wide - 12}`, tone: "dim", thin: true, i: 0 });
    s.shapes.push({ t: "text", x: left - 8, y: Y(m) + 4, text: short(m), anchor: "end", size: 11, tone: "plain", quiet: true, i: 0 });
  }
  const slot = (wide - 12 - left) / rows.length, every = Math.ceil((Math.max(...rows.map((r) => r.label.length)) * 6.4 + 8) / slot);
  const at = (i: number) => left + slot * (i + 0.5);
  rows.forEach((r, i) => { if (i % every === 0) s.shapes.push({ t: "text", x: at(i), y: bottom + 17, text: r.label, anchor: "middle", size: 11, tone: "plain", quiet: true, i: type === "bar" ? i : 0, name: r.label }); });
  if (type === "bar") {
    const thick = Math.min(24, (slot - 10) / many - 2);
    rows.forEach((r, i) => r.values.forEach((v, n) => {
      const x = at(i) - ((thick + 2) * many - 2) / 2 + n * (thick + 2), y = Math.min(Y(0), Y(v));
      s.shapes.push({ t: "path", d: bar(x, y, thick, Math.max(1, Math.abs(Y(v) - Y(0))), v >= 0 ? "up" : "down"), fill: true, tone: SERIES[n]!, i, tip: `${r.label}${many > 1 ? `, ${names[n] ?? `Series ${n + 1}`}` : ""}: ${say(v)}`, name: r.label });
      if (many === 1) s.shapes.push({ t: "text", x: x + thick / 2, y: v >= 0 ? y - 5 : Y(v) + 13, text: say(v), anchor: "middle", size: 11, tone: "plain", i });
    }));
  } else {
    for (let n = 0; n < many; n++) {
      const points = rows.flatMap((r, i) => (r.values[n] === undefined ? [] : [{ x: at(i), y: Y(r.values[n]!), r, v: r.values[n]! }]));
      s.shapes.push({ t: "path", d: points.map((p, i) => `${i ? "L" : "M"}${r1(p.x)} ${r1(p.y)}`).join(""), tone: SERIES[n]!, i: n });
      points.forEach((p, i) => {
        s.shapes.push({ t: "circle", x: p.x, y: p.y, r: rows.length > 16 ? 2.5 : 4, fill: true, tone: SERIES[n]!, i: n, tip: `${p.r.label}${many > 1 ? `, ${names[n] ?? `Series ${n + 1}`}` : ""}: ${say(p.v)}`, name: p.r.label });
        if (many === 1 && (i === points.length - 1 || p.v === most)) s.shapes.push({ t: "text", x: p.x, y: p.y - 10, text: say(p.v), anchor: i === points.length - 1 ? "end" : "middle", size: 11, tone: "plain", i: n });
      });
    }
  }
  s.width = wide; s.height = bottom + 26;
  return s;
}

/** A bar with a rounded end, square where it stands. */
function bar(x: number, y: number, w: number, h: number, to: "up" | "down" | "left" | "right"): string {
  const r = Math.min(4, w / 2, h / 2), [X, Y2] = [x + w, y + h];
  const c = (on: boolean) => (on ? r : 0), tl = c(to === "up" || to === "left"), tr = c(to === "up" || to === "right"), br = c(to === "down" || to === "right"), bl = c(to === "down" || to === "left");
  return `M${r1(x + tl)} ${r1(y)}H${r1(X - tr)}Q${r1(X)} ${r1(y)} ${r1(X)} ${r1(y + tr)}V${r1(Y2 - br)}Q${r1(X)} ${r1(Y2)} ${r1(X - br)} ${r1(Y2)}H${r1(x + bl)}Q${r1(x)} ${r1(Y2)} ${r1(x)} ${r1(Y2 - bl)}V${r1(y + tl)}Q${r1(x)} ${r1(y)} ${r1(x + tl)} ${r1(y)}Z`;
}

// ---- Graphs of functions ----

/** Works out a formula in x, such as "2x^2 - sin(x)". Written by hand, so nothing in the text is ever run as code. */
export function formula(text: string): ((x: number) => number) | null {
  const t = text.toLowerCase().replace(/\*\*/g, "^").replace(/\u03c0/g, "pi").replace(/\u221a/g, "sqrt ").replace(/[\u00d7\u00b7]/g, "*").replace(/\u2212/g, "-").match(/\d+(?:\.\d+)?|[a-z]+|[-+*/^()|,]/g) ?? [];
  if (t.join("").length !== text.toLowerCase().replace(/\*\*/g, "^").replace(/\u03c0/g, "pi").replace(/\u221a/g, "sqrt ").replace(/\s/g, "").length || t.length > 120) return null;
  type F = (x: number) => number;
  const named: Record<string, (n: number) => number> = { sin: Math.sin, cos: Math.cos, tan: Math.tan, asin: Math.asin, acos: Math.acos, atan: Math.atan, sqrt: Math.sqrt, abs: Math.abs, exp: Math.exp, ln: Math.log, log: Math.log10, floor: Math.floor, sinh: Math.sinh, cosh: Math.cosh, tanh: Math.tanh };
  let i = 0, bars = 0;
  const sum = (): F => {
    let a = product();
    while (t[i] === "+" || t[i] === "-") { const op = t[i++], b = product(), f = a; a = op === "+" ? (x) => f(x) + b(x) : (x) => f(x) - b(x); }
    return a;
  };
  const starts = (s?: string) => s !== undefined && (/^[\da-z(]/.test(s) || (s === "|" && !bars));
  const product = (): F => {
    let a = signed();
    while (t[i] === "*" || t[i] === "/" || starts(t[i])) { const op = t[i] === "*" || t[i] === "/" ? t[i++] : "*", b = signed(), f = a; a = op === "/" ? (x) => f(x) / b(x) : (x) => f(x) * b(x); }
    return a;
  };
  const signed = (): F => { if (t[i] === "-") { i++; const f = signed(); return (x) => -f(x); } if (t[i] === "+") i++; return power(); };
  const power = (): F => { const f = atom(); if (t[i] !== "^") return f; i++; const g = signed(); return (x) => f(x) ** g(x); };
  const atom = (): F => {
    const s = t[i++];
    if (s === undefined) throw s;
    if (/^\d/.test(s)) { const n = Number(s); return () => n; }
    if (s === "(") { const f = sum(); if (t[i++] !== ")") throw s; return f; }
    if (s === "|") { bars++; const f = sum(); bars--; if (t[i++] !== "|") throw s; return (x) => Math.abs(f(x)); }
    if (s === "x") return (x) => x;
    if (s === "pi") return () => Math.PI;
    if (s === "e") return () => Math.E;
    const g = Object.hasOwn(named, s) ? named[s] : undefined;
    if (!g) throw s;
    const f = t[i] === "(" ? atom() : power();
    return (x) => g(f(x));
  };
  try { const f = sum(); return i === t.length ? f : null; } catch { return null; }
}

function plot(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("plot", name);
  const curves: { text: string; f: (x: number) => number }[] = [], points: { x: number; y: number; label: string }[] = [];
  let from = -10, to = 10, range: [number, number] | null = null;
  const pair = new RegExp(`${NUM}\\s*(?:to|\\.\\.|,)\\s*${NUM}`);
  for (const line of lines.slice(0, 30)) {
    const limits = line.match(/^\s*([xy])\s*:\s*(.+)$/i), nums = limits?.[2]!.match(pair);
    if (limits && nums) { const [a, b] = [Number(nums[1]), Number(nums[2])]; if (b > a && b - a < 1e7) { if (limits[1]!.toLowerCase() === "x") [from, to] = [a, b]; else range = [a, b]; } continue; }
    const dot = line.match(new RegExp(`^\\s*\\(\\s*${NUM}\\s*,\\s*${NUM}\\s*\\)\\s*:?\\s*(.*)$`));
    if (dot) { points.push({ x: Number(dot[1]), y: Number(dot[2]), label: tidy(dot[3]!, 30) }); continue; }
    const m = line.match(/^\s*(?:y|[a-z]\(x\))\s*=\s*(.+)$/i), f = m && formula(m[1]!.trim());
    if (f && curves.length < SERIES.length) curves.push({ text: tidy(line, 40), f });
  }
  if (!curves.length && !points.length) return s;
  if (curves.length === 1 && !s.title) s.title = curves[0]!.text;
  const N = 240, xs = Array.from({ length: N + 1 }, (_, i) => from + ((to - from) * i) / N);
  const ys = curves.map((c) => xs.map(c.f));
  const seen = [...ys.flat().filter(Number.isFinite), ...points.map((p) => p.y)].sort((a, b) => a - b);
  if (!seen.length) return s;
  // A curve that shoots off to infinity must not flatten everything else.
  const q = (p: number) => seen[Math.round((seen.length - 1) * p)]!, [a, b] = [q(0.04), q(0.96)], room = (b - a) * 0.25 || 1;
  let [low, high] = range ?? [Math.max(seen[0]!, a - room), Math.min(seen.at(-1)!, b + room)];
  if (!(high > low)) { low -= 1; high += 1; }
  const xt = ticks(from, to, 6).filter((n) => n >= from && n <= to), yt = ticks(low, high, 5);
  low = Math.min(low, yt[0]!); high = Math.max(high, yt.at(-1)!);
  const wide = 480, tall = 250, left = 44, top = title(s) + (curves.length > 1 ? 24 : 6), bottom = top + tall;
  const X = (x: number) => left + ((x - from) / (to - from)) * (wide - left - 12), Y = (y: number) => bottom - ((y - low) / (high - low)) * tall;
  for (const n of xt) s.shapes.push({ t: "path", d: `M${r1(X(n))} ${top}V${bottom}`, tone: "dim", thin: n !== 0, i: 0 }, { t: "text", x: X(n), y: bottom + 15, text: short(n), anchor: "middle", size: 11, tone: "plain", quiet: true, i: 0 });
  for (const n of yt) s.shapes.push({ t: "path", d: `M${left} ${r1(Y(n))}H${wide - 12}`, tone: "dim", thin: n !== 0, i: 0 }, { t: "text", x: left - 7, y: Y(n) + 4, text: short(n), anchor: "end", size: 11, tone: "plain", quiet: true, i: 0 });
  curves.forEach((c, n) => {
    let d = "", pen = false;
    ys[n]!.forEach((y, i) => {
      const on = Number.isFinite(y) && y >= low - (high - low) * 0.02 && y <= high + (high - low) * 0.02 && !(i && Math.abs(y - ys[n]![i - 1]!) > (high - low) * 0.9);
      if (on) d += `${pen ? "L" : "M"}${r1(X(xs[i]!))} ${r1(Y(y))}`;
      pen = on;
    });
    if (d) s.shapes.push({ t: "path", d, tone: SERIES[n]!, i: n + 1, name: c.text });
    if (curves.length > 1) { const x = left + n * ((wide - left) / curves.length); s.shapes.push({ t: "rect", x, y: title(s) - 2, w: 10, h: 10, round: 2, fill: true, tone: SERIES[n]!, i: n + 1 }, { t: "text", x: x + 15, y: title(s) + 8, text: c.text, anchor: "start", size: 12, tone: "plain", i: n + 1, name: c.text }); }
  });
  points.slice(0, 40).forEach((p, n) => {
    if (p.x < from || p.x > to || p.y < low || p.y > high) return;
    const i = curves.length + 1 + n;
    s.shapes.push({ t: "circle", x: X(p.x), y: Y(p.y), r: 4.5, fill: true, tone: "warm", i, tip: `(${p.x}, ${p.y}) ${p.label}`, name: p.label });
    if (p.label) s.shapes.push({ t: "text", x: X(p.x) + (X(p.x) > wide - 110 ? -9 : 9), y: Y(p.y) - 8, text: p.label, anchor: X(p.x) > wide - 110 ? "end" : "start", size: 12, tone: "plain", i, name: p.label });
  });
  s.width = wide; s.height = bottom + 24;
  return s;
}

// ---- Sketches: shapes on a sheet 100 wide and 60 high ----

function sketch(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("sketch", name);
  const K = 5.2, up = name ? 26 : 0, X = (n: number) => clamp(n, -5, 105) * K, Y = (n: number) => clamp(n, -5, 65) * K + up;
  const labels: { x: number; y: number; text: string; i: number; tone: Tone; r: number; beside?: [number, number] }[] = [];
  let i = 0;
  for (const line of lines.slice(0, 60)) {
    const m = line.match(/^\s*(?:[-*]\s+)?([a-z]+)\s+([^:]*)(?::\s*(.*))?$/i);
    if (!m) continue;
    const word = m[1]!.toLowerCase(), n = (m[2]!.match(/-?\d+(?:\.\d+)?/g) ?? []).map(Number), label = tidy(m[3] ?? "", 60);
    const tone = m[2]!.toLowerCase().split(/[^a-z]+/).map((w) => TONES[w]).find(Boolean) ?? "accent";
    if (n.some((v) => !Number.isFinite(v))) continue;
    if ((word === "circle" || word === "ring" || word === "dot") && n.length >= 2) {
      const r = clamp(n[2] ?? 1.2, 0.3, 60) * K;
      s.shapes.push({ t: "circle", x: X(n[0]!), y: Y(n[1]!), r, fill: word !== "ring", tone, i, name: label });
      if (label) labels.push({ x: X(n[0]!), y: Y(n[1]!), text: label, i, tone, r: word === "circle" && r > label.length * 3.4 + 4 ? 0 : r });
    } else if (word === "box" && n.length >= 4) {
      const [w, h] = [clamp(n[2]!, 0.5, 110) * K, clamp(n[3]!, 0.5, 70) * K];
      s.shapes.push({ t: "rect", x: X(n[0]!), y: Y(n[1]!), w, h, round: 6, fill: true, tone, i, name: label });
      if (label) labels.push({ x: X(n[0]!) + w / 2, y: Y(n[1]!) + h / 2, text: label, i, tone, r: w > label.length * 6.6 + 6 ? 0 : h / 2 });
    } else if ((word === "line" || word === "arrow") && n.length >= 4) {
      s.shapes.push({ t: "path", d: `M${r1(X(n[0]!))} ${r1(Y(n[1]!))}L${r1(X(n[2]!))} ${r1(Y(n[3]!))}`, arrow: word === "arrow", tone, i, name: label });
      if (label) labels.push({ x: (X(n[0]!) + X(n[2]!)) / 2, y: (Y(n[1]!) + Y(n[3]!)) / 2, text: label, i, tone, r: 6, beside: clearOf(X(n[2]!) - X(n[0]!), Y(n[3]!) - Y(n[1]!), label.length * 6.5) });
    } else if ((word === "curve" || word === "shape" || word === "path") && n.length >= 6) {
      const p = Array.from({ length: Math.min(24, n.length >> 1) }, (_, k) => [X(n[k * 2]!), Y(n[k * 2 + 1]!)] as const);
      s.shapes.push({ t: "path", d: smooth(p, word === "shape"), fill: word === "shape", tone, i, name: label });
      if (label) { const c = word === "shape" ? [p.reduce((a, q) => a + q[0], 0) / p.length, p.reduce((a, q) => a + q[1], 0) / p.length] as const : p[p.length >> 1]!; labels.push({ x: c[0], y: c[1], text: label, i, tone, r: word === "shape" ? 0 : 6 }); }
    } else if (word === "text" && n.length >= 2 && label) labels.push({ x: X(n[0]!), y: Y(n[1]!), text: label, i, tone: "plain", r: 0 });
    else continue;
    i++;
  }
  if (!s.shapes.length && !labels.length) return s;
  // Words move until they no longer lie over other words, and never leave the sheet.
  const put: { l: number; r: number; t: number; b: number }[] = [], W = 100 * K, H = 60 * K + up;
  for (const l of labels) {
    const w = l.text.length * 6.5, spots = l.beside ? [l.beside, [-l.beside[0], 8 - l.beside[1]]] : l.r ? [[0, -l.r - 8], [0, l.r + 16], [l.r + 8 + w / 2, 4], [-l.r - 8 - w / 2, 4], [0, -l.r - 24], [0, l.r + 32]] : [[0, 4], [0, 20], [0, -12], [0, 36], [0, -28]];
    const place = (dx: number, dy: number) => { const x = clamp(l.x + dx, w / 2 + 4, W - w / 2 - 4), y = clamp(l.y + dy, 14 + up, H - 5); return { x, y, l: x - w / 2 - 2, r: x + w / 2 + 2, t: y - 12, b: y + 3 }; };
    const tried = spots.map(([dx, dy]) => place(dx!, dy!)), best = tried.find((p) => !put.some((o) => o.l < p.r && p.l < o.r && o.t < p.b && p.t < o.b)) ?? tried[0]!;
    put.push(best);
    s.shapes.push({ t: "text", x: best.x, y: best.y, text: l.text, anchor: "middle", size: 13, tone: "plain", i: l.i, name: l.text });
  }
  s.width = W; s.height = H;
  return s;
}

/** How far words must move from the middle of a slanted line so that it doesn't run through them. */
function clearOf(dx: number, dy: number, wide: number): [number, number] {
  const slope = Math.abs(dy) / (Math.abs(dx) || 0.001);
  // Above a flat line, beside a steep one.
  return slope < 0.35 ? [0, -(wide / 2) * slope - 8] : [(dx * dy > 0 ? 1 : -1) * (wide / 2 + 8 + 5 / slope), 2];
}

/** A soft curve through points. */
function smooth(p: readonly (readonly [number, number])[], closed: boolean): string {
  const at = (i: number) => (closed ? p[(i + p.length) % p.length]! : p[clamp(i, 0, p.length - 1)]!);
  let d = `M${r1(p[0]![0])} ${r1(p[0]![1])}`;
  for (let i = 0; i < p.length - (closed ? 0 : 1); i++) {
    const [a, b, c, e] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    d += `C${r1(b[0] + (c[0] - a[0]) / 6)} ${r1(b[1] + (c[1] - a[1]) / 6)} ${r1(c[0] - (e[0] - b[0]) / 6)} ${r1(c[1] - (e[1] - b[1]) / 6)} ${r1(c[0])} ${r1(c[1])}`;
  }
  return d + (closed ? "Z" : "");
}

// ---- Who sends what to whom ----

function talk(source: string): Scene {
  const { title: name, lines } = read(source);
  const s = empty("diagram", name), { parts, steps } = exchange(lines.join("\n"));
  if (!steps.length) return s;
  const wide = 560, gap = wide / parts.length, top = title(s) - 8, x = (p: string) => gap * (Math.max(0, parts.indexOf(p)) + 0.5), high = top + 46 + steps.length * 38;
  parts.forEach((p) => {
    s.shapes.push({ t: "path", d: `M${r1(x(p))} ${top + 28}V${high}`, tone: "dim", dash: true, i: 0 });
    s.shapes.push({ t: "rect", x: x(p) - gap / 2 + 6, y: top, w: gap - 12, h: 28, round: 4, fill: true, tone: "accent", i: 0, name: p }, { t: "text", x: x(p), y: top + 19, text: p.slice(0, Math.floor((gap - 16) / 6.4)), anchor: "middle", size: 12, tone: "plain", i: 0, name: p });
  });
  steps.forEach((step, n) => {
    const y = top + 64 + n * 38, a = x(step.from), b = x(step.to), self = a === b, words = `${n + 1}. ${step.text}`.slice(0, 60);
    s.shapes.push({ t: "path", d: self ? `M${a} ${y - 8}h22v14h-18` : `M${r1(a)} ${y}L${r1(b)} ${y}`, arrow: true, tone: "accent", i: n + 1, name: step.text });
    s.shapes.push({ t: "text", x: self ? a + 28 : (a + b) / 2, y: self ? y + 3 : y - 6, text: words, anchor: self ? "start" : "middle", size: 12, tone: "plain", i: n + 1, name: step.text });
  });
  s.width = wide; s.height = high + 6;
  return s;
}

// ---- Things in three dimensions, such as molecules ----

export function solid(source: string, growing = false): Solid | null {
  const { title: name, lines } = read(growing ? source.slice(0, Math.max(0, source.lastIndexOf("\n"))) : source);
  const items: Solid["items"] = [];
  for (const line of lines.slice(0, 120)) {
    const m = line.match(/^\s*(?:[-*]\s+)?([a-z]+)\s+([^:]*)(?::\s*(.*))?$/i);
    if (!m) continue;
    const word = m[1]!.toLowerCase(), n = (m[2]!.match(/-?\d+(?:\.\d+)?/g) ?? []).map((v) => clamp(Number(v), -1000, 1000));
    const about = { tone: m[2]!.toLowerCase().split(/[^a-z]+/).map((w) => TONES[w]).find(Boolean) ?? "accent" as Tone, name: tidy(m[3] ?? "", 30), i: items.length };
    if ((word === "ball" || word === "sphere" || word === "atom") && n.length >= 3) items.push({ ...about, t: "ball", at: [n[0]!, n[1]!, n[2]!], r: Math.abs(n[3] ?? 0.5) || 0.5 });
    else if ((word === "stick" || word === "bond" || word === "line") && n.length >= 6) items.push({ ...about, t: "stick", at: [n[0]!, n[1]!, n[2]!], to: [n[3]!, n[4]!, n[5]!] });
    else if ((word === "box" || word === "cube") && n.length >= 4) items.push({ ...about, t: "box", at: [n[0]!, n[1]!, n[2]!], size: [Math.abs(n[3]!), Math.abs(n[4] ?? n[3]!), Math.abs(n[5] ?? n[3]!)] });
  }
  return items.length ? { title: name, items } : null;
}
