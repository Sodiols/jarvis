/** Turns the 21 points a tracker finds on each hand into gestures. No camera, page or clock in here, so all of it can be
 * tested with made-up hands. Places are parts of the picture from 0 to 1, already mirrored: right is the owner's right. */
export type Point = { x: number; y: number };
export interface Raw { points: Point[]; side: "left" | "right" }

export interface Settings {
  /** How close thumb and finger must come, in percent of the usual. */
  pinch: number;
  /** How far the pointer goes for a movement, in percent. */
  speed: number;
  /** The part of the picture that reaches the whole screen: left, top, right, bottom. */
  area: [number, number, number, number];
  /** Width of the picture divided by its height. */
  aspect: number;
}
export const USUAL: Settings = { pinch: 100, speed: 100, area: [0.16, 0.14, 0.84, 0.76], aspect: 4 / 3 };

export type Pose = "open" | "fist" | "point" | "corner" | "other";
export interface Hand {
  id: number;
  side: "left" | "right";
  points: Point[];
  /** Between thumb and finger: where a pinch holds things. Smoothed. */
  hold: Point;
  /** The tip of the first finger. Smoothed. */
  tip: Point;
  pinching: boolean;
  /** When this pinch began, and where. */
  since: number;
  from: Point;
  /** How fast the hold moves, in pictures per second. */
  speed: Point;
  pose: Pose;
  /** From the wrist to the knuckles, for sizes that don't depend on the distance to the camera. */
  size: number;
}
export type Gesture =
  | { type: "pinch" | "release" | "lost"; hand: Hand }
  /** An open hand moved quickly to one side. */
  | { type: "swipe"; to: "left" | "right" }
  /** Both open hands swept apart. */
  | { type: "wipe" }
  /** Both hands make the corners of a frame. */
  | { type: "frame"; left: number; top: number; right: number; bottom: number };

const far = (a: Point, b: Point, aspect: number) => Math.hypot((a.x - b.x) * aspect, a.y - b.y);

/** Smooths a shaky value without lagging behind a quick one (the "one euro" filter). */
export class Smooth {
  private value: number | undefined;
  private slope = 0;
  private at = 0;
  private calm: number;
  private quick: number;
  constructor(calm = 1.4, quick = 9) { this.calm = calm; this.quick = quick; }
  next(value: number, at: number): number {
    if (this.value === undefined) { this.value = value; this.at = at; return value; }
    const step = Math.max(0.001, (at - this.at) / 1000), share = (hz: number) => 1 / (1 + 1 / (2 * Math.PI * hz * step));
    this.slope += ((value - this.value) / step - this.slope) * share(1);
    this.value += (value - this.value) * share(this.calm + this.quick * Math.abs(this.slope));
    this.at = at;
    return this.value;
  }
}

export function pose(p: Point[], aspect: number): Pose {
  const size = far(p[0]!, p[9]!, aspect);
  // A stretched finger's tip is clearly further from the wrist than its middle joint.
  const out = [[8, 6], [12, 10], [16, 14], [20, 18]].map(([tip, joint]) => far(p[tip!]!, p[0]!, aspect) > far(p[joint!]!, p[0]!, aspect) * 1.12);
  const thumb = far(p[4]!, p[17]!, aspect) > size * 1.05;
  const count = out.filter(Boolean).length;
  if (count === 4) return "open";
  if (count === 0) return "fist";
  if (out[0] && count === 1) return thumb && far(p[4]!, p[8]!, aspect) > size * 0.8 ? "corner" : "point";
  return "other";
}

/** A hand has to be there this long before anything it does counts, so one that only passes by does nothing. */
const SETTLE = 180;
/** A hand may be missed for this long, as trackers do now and then, without letting go of what it holds. */
const GRACE = 220;

interface Track { hand: Hand; seen: number; born: number; x: Smooth; y: Smooth; tx: Smooth; ty: Smooth; close: number; trail: { x: number; y: number; at: number; open: boolean }[] }

export class Gestures {
  settings: Settings;
  private tracks: Track[] = [];
  private next = 1;
  private quiet = 0;
  private framed = 0;
  private apart: { at: number; gap: number } | null = null;
  constructor(settings: Settings = USUAL) { this.settings = settings; }
  get hands(): Hand[] { return this.tracks.map((t) => t.hand); }

  see(raw: Raw[], at: number): Gesture[] {
    const out: Gesture[] = [], { aspect } = this.settings, left = new Set(this.tracks);
    for (const r of raw.slice(0, 2)) {
      if (r.points.length !== 21 || r.points.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y))) continue;
      const palm = r.points[9]!;
      // The same hand is the nearest one. The tracker's own idea of left and right flips now and then.
      const near = [...left].map((t) => ({ t, d: far(t.hand.points[9]!, palm, aspect) })).sort((a, b) => a.d - b.d)[0];
      let t = near && near.d < 0.35 ? near.t : undefined;
      const p = r.points, size = Math.max(0.02, far(p[0]!, p[9]!, aspect)), mid = { x: (p[4]!.x + p[8]!.x) / 2, y: (p[4]!.y + p[8]!.y) / 2 };
      if (!t) {
        t = { hand: { id: this.next++, side: r.side, points: p, hold: mid, tip: p[8]!, pinching: false, since: 0, from: mid, speed: { x: 0, y: 0 }, pose: "other", size }, seen: at, born: at, x: new Smooth(), y: new Smooth(), tx: new Smooth(), ty: new Smooth(), close: 0, trail: [] };
        this.tracks.push(t);
      }
      left.delete(t);
      const h = t.hand, step = Math.max(0.001, (at - t.seen) / 1000), was = h.hold;
      h.points = p; h.size = size; h.pose = pose(p, aspect);
      h.hold = { x: t.x.next(mid.x, at), y: t.y.next(mid.y, at) };
      h.tip = { x: t.tx.next(p[8]!.x, at), y: t.ty.next(p[8]!.y, at) };
      if (at > t.seen) h.speed = { x: h.speed.x * 0.5 + ((h.hold.x - was.x) / step) * 0.5, y: h.speed.y * 0.5 + ((h.hold.y - was.y) / step) * 0.5 };
      t.seen = at;
      t.trail.push({ x: palm.x, y: palm.y, at, open: h.pose === "open" });
      while (t.trail.length && at - t.trail[0]!.at > 320) t.trail.shift();
      // Closing needs less room than opening, so a pinch near the limit doesn't flicker.
      const gap = far(p[4]!, p[8]!, aspect) / size, k = this.settings.pinch / 100;
      if (!h.pinching) {
        t.close = gap < 0.3 * k && h.pose !== "fist" ? t.close + 1 : 0;
        if (t.close >= 2 && at - t.born > SETTLE) { h.pinching = true; h.since = at; h.from = h.hold; out.push({ type: "pinch", hand: h }); }
      } else if (gap > 0.46 * k) { h.pinching = false; t.close = 0; out.push({ type: "release", hand: h }); }
    }
    for (const t of left) if (at - t.seen > GRACE) { this.tracks.splice(this.tracks.indexOf(t), 1); out.push({ type: "lost", hand: { ...t.hand } }); }
    this.wide(out, at);
    return out;
  }

  /** Movements of whole hands. After one, a short rest, so the way back isn't another. */
  private wide(out: Gesture[], at: number) {
    const ready = this.tracks.filter((t) => at - t.born > SETTLE && t.seen === at), [a, b] = ready;
    if (at < this.quiet) return;
    if (a && b && a.hand.pose === "corner" && b.hand.pose === "corner") {
      const xs = [a, b].flatMap((t) => [t.hand.points[4]!.x, t.hand.points[8]!.x]), ys = [a, b].flatMap((t) => [t.hand.points[4]!.y, t.hand.points[8]!.y]);
      const r = { left: Math.min(...xs), top: Math.min(...ys), right: Math.max(...xs), bottom: Math.max(...ys) };
      if (r.right - r.left > 0.15 && r.bottom - r.top > 0.12) {
        this.framed ||= at;
        if (at - this.framed > 420) { this.framed = 0; this.quiet = at + 1500; out.push({ type: "frame", ...r }); }
        return;
      }
    }
    this.framed = 0;
    if (a && b) {
      // Two hands never swipe: they wipe, or do nothing.
      const open = a.hand.pose === "open" && b.hand.pose === "open", gap = Math.abs(a.hand.points[9]!.x - b.hand.points[9]!.x);
      if (!open) this.apart = null;
      else if (!this.apart || gap < this.apart.gap || at - this.apart.at > 700) this.apart = { at, gap };
      else if (gap - this.apart.gap > 0.38) { this.apart = null; this.quiet = at + 900; out.push({ type: "wipe" }); }
      return;
    }
    this.apart = null;
    if (!a || a.hand.pinching || a.trail.length < 4) return;
    const first = a.trail[0]!, last = a.trail.at(-1)!, dx = last.x - first.x, dy = last.y - first.y;
    if (a.trail.every((t) => t.open) && Math.abs(dx) > 0.26 && Math.abs(dy) < Math.abs(dx) * 0.45) { this.quiet = at + 800; a.trail.length = 0; out.push({ type: "swipe", to: dx > 0 ? "right" : "left" }); }
  }

  /** Where on the whole screen a point of the picture lands, from 0 to 1. The edges can be reached without stretching. */
  screen(p: Point): Point {
    const [l, t, r, b] = this.settings.area, k = this.settings.speed / 100;
    const at = (v: number, from: number, to: number) => Math.min(1, Math.max(0, 0.5 + ((v - (from + to) / 2) / Math.max(0.05, to - from)) * k));
    return { x: at(p.x, l, r), y: at(p.y, t, b) };
  }
}

/** Works out settings from what the owner showed: the corners they reached, and their widest and closest fingers. */
export function calibrated(reached: Point[], gaps: number[]): Pick<Settings, "area" | "pinch"> | null {
  if (reached.length < 20 || gaps.length < 20) return null;
  const at = (list: number[], part: number) => [...list].sort((p, q) => p - q)[Math.round((list.length - 1) * part)]!;
  const xs = reached.map((p) => p.x), ys = reached.map((p) => p.y);
  const area: Settings["area"] = [at(xs, 0.04), at(ys, 0.04), at(xs, 0.96), at(ys, 0.96)];
  if (area[2] - area[0] < 0.15 || area[3] - area[1] < 0.12) return null;
  const closed = at(gaps, 0.05), open = at(gaps, 0.9);
  if (open - closed < 0.25) return null;
  // A third of the way from closed to open, with 0.3 as the usual place.
  return { area: area.map((v) => Math.round(v * 1000) / 1000) as Settings["area"], pinch: Math.round(Math.min(180, Math.max(50, ((closed + (open - closed) * 0.22) / 0.3) * 100))) };
}
export const gapOf = (p: Point[], aspect: number) => far(p[4]!, p[8]!, aspect) / Math.max(0.02, far(p[0]!, p[9]!, aspect));

// ---- Strings in the air ----

/** Whether a finger that went from one place to another passed through a string, and where on it, from 0 to 1. */
export function crossed(was: Point, now: Point, a: Point, b: Point): number | null {
  const side = (p: Point) => (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x), s1 = side(was), s2 = side(now);
  if (s1 === 0 || s1 * s2 > 0) return null;
  const k = s1 / (s1 - s2), x = was.x + (now.x - was.x) * k, y = was.y + (now.y - was.y) * k, long = (b.x - a.x) ** 2 + (b.y - a.y) ** 2;
  if (long < 1e-6) return null;
  const at = ((x - a.x) * (b.x - a.x) + (y - a.y) * (b.y - a.y)) / long;
  return at > 0.02 && at < 0.98 ? at : null;
}

/** Longer strings are lower. Every length lands on a note of one scale, so nothing sounds wrong. */
export function pitch(length: number): number {
  const scale = [0, 3, 5, 7, 10], steps = 20, i = Math.round((1 - Math.min(1, Math.max(0, (length - 0.08) / 0.8))) * steps);
  return 82.41 * 2 ** ((Math.floor(i / 5) * 12 + scale[i % 5]!) / 12);
}
