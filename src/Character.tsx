import { useEffect, useRef } from "react";
import type { Look } from "./api.ts";
import { look as looks } from "./Core.tsx";
import type { CoreState } from "./state.ts";

/** The five he can be. All drawn here, so they cost no downloads and stay sharp at any size. */
export const CHARACTERS: { id: Look; name: string; about: string; voice: string }[] = [
  { id: "core", name: "Core", about: "A ring of sound around a light", voice: "Charon" },
  { id: "tide", name: "Tide", about: "A drop that moves with the voice", voice: "Aoede" },
  { id: "pip", name: "Pip", about: "A small robot with curious eyes", voice: "Puck" },
  { id: "ember", name: "Ember", about: "A warm little flame", voice: "Fenrir" },
  { id: "prism", name: "Prism", about: "A crystal that turns as it thinks", voice: "Kore" },
];

interface Mood {
  /** Seconds, only counting while it moves. */
  t: number;
  /** How loud he or the owner is, smoothed, from 0 to 1. */
  level: number;
  color: string;
  /** How large he is drawn, which decides how fine. */
  size: number;
  state: CoreState;
  /** 0 at rest, 1 when something is going on, eased between. */
  awake: number;
  /** Closed eyes: 0 open, 1 shut. */
  blink: number;
}
type Paint = (g: CanvasRenderingContext2D, m: Mood) => void;

/** The page's colours have names; a canvas needs their values. */
const known = new Map<string, string>();
const hex = (color: string) => { let v = known.get(color); if (!v) { v = color.startsWith("var(") ? getComputedStyle(document.documentElement).getPropertyValue(color.slice(4, -1)).trim() || "#8adcf7" : color; known.set(color, v); } return v; };

const TAU = Math.PI * 2;
const asleep = (s: CoreState) => s === "DORMANT";
const busy = (s: CoreState) => !["READY", "DORMANT", "COMPLETED", "UNSURE", "ERROR", "INTERRUPTED"].includes(s);
const shade = (g: CanvasRenderingContext2D, x: number, y: number, r: number, ...stops: string[]) => { const f = g.createRadialGradient(x, y, 0, x, y, r); stops.forEach((s, i) => f.addColorStop(i / (stops.length - 1), s)); return f; };

/** All paint on a sheet from -50 to 50. */
const PAINT: Record<Look, Paint> = {
  /** A ring made of sound around a light. Small on the desktop it is a few strokes, large it is many fine ones. */
  core(g, m) {
    const many = m.size > 200 ? 132 : m.size > 90 ? 84 : 36, fine = m.size > 90, t = m.t;
    g.lineCap = "round";
    g.fillStyle = shade(g, 0, 0, 50, `${m.color}30`, `${m.color}12`, `${m.color}00`);
    g.beginPath(); g.arc(0, 0, 50, 0, TAU); g.fill();
    // How long each stroke is: three slow waves around the ring at rest, and the loudness of the voice on top.
    const reach = (a: number) => {
      const wave = Math.sin(a * 3 + t * 0.9) * 0.5 + Math.sin(a * 5 - t * 1.3) * 0.3 + Math.sin(a * 2 - t * 0.6) * 0.2;
      const voice = Math.abs(Math.sin(a * 7 + t * 9) * Math.sin(a * 3 - t * 6)) + Math.abs(Math.sin(a * 11 - t * 13)) * 0.35;
      return 2.2 + wave * (0.9 + m.awake * 1.5) + voice * m.level * 13;
    };
    g.strokeStyle = m.color; g.lineWidth = fine ? 0.62 : 1.9;
    for (let i = 0; i < many; i++) {
      const a = (i / many) * TAU, l = Math.max(fine ? 0.5 : 0.8, reach(a)), x = Math.cos(a), y = Math.sin(a);
      g.globalAlpha = Math.min(1, 0.34 + l * 0.09 + m.awake * 0.12);
      g.beginPath(); g.moveTo(x * (33 - l * 0.35), y * (33 - l * 0.35)); g.lineTo(x * (33 + l), y * (33 + l)); g.stroke();
    }
    // One open arc that turns, faster while he works.
    const turn = t * (0.18 + m.awake * 1.7);
    g.globalAlpha = 0.9; g.lineWidth = fine ? 0.8 : 2.2;
    g.beginPath(); g.arc(0, 0, 25, turn, turn + 1.9); g.stroke();
    g.globalAlpha = 0.35; g.beginPath(); g.arc(0, 0, 25, turn + 2.4, turn + TAU - 0.5); g.stroke();
    if (fine) { g.globalAlpha = 0.5; g.lineWidth = 0.5; g.beginPath(); g.arc(0, 0, 20.5, -turn * 0.6, -turn * 0.6 + 3.6); g.stroke(); }
    g.globalAlpha = 1;
    const r = 8.5 + m.level * 6 + Math.sin(t * 1.6) * 0.5 + m.awake;
    g.fillStyle = shade(g, 0, 0, r * 2.1, "#ffffff", "#ffffff", m.color, `${m.color}40`, `${m.color}00`);
    g.beginPath(); g.arc(0, 0, r * 2.1, 0, TAU); g.fill();
  },
  tide(g, m) {
    const N = 9, wild = 2 + m.level * 11 + m.awake * 1.6;
    const p = Array.from({ length: N }, (_, i) => { const a = (i / N) * TAU, r = 31 + m.level * 4 + wild * (Math.sin(a * 2 + m.t * 1.7) * 0.5 + Math.sin(a * 3 - m.t * 2.3) * 0.5); return [Math.cos(a) * r, Math.sin(a) * r] as const; });
    const mid = (a: readonly [number, number], b: readonly [number, number]) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2] as const;
    g.beginPath(); g.moveTo(...mid(p[N - 1]!, p[0]!));
    p.forEach((q, i) => g.quadraticCurveTo(q[0], q[1], ...mid(q, p[(i + 1) % N]!)));
    g.fillStyle = shade(g, -10, -14, 52, "#e9fbff", m.color, "#0a2a52", "#06142b"); g.fill();
    g.save(); g.clip();
    g.globalAlpha = 0.5; g.lineWidth = 2; g.strokeStyle = "#eafcff";
    for (let k = 0; k < 3; k++) { g.beginPath(); for (let x = -45; x <= 45; x += 5) g[x === -45 ? "moveTo" : "lineTo"](x, 6 + k * 9 + Math.sin(x * 0.11 + m.t * (1.6 + k * 0.5)) * (2.5 + m.level * 6)); g.stroke(); }
    g.restore();
    g.globalAlpha = 0.75; g.fillStyle = "#fff"; g.beginPath(); g.ellipse(-13, -17, 6, 3.4, -0.7, 0, TAU); g.fill(); g.globalAlpha = 1;
  },
  pip(g, m) {
    const bob = Math.sin(m.t * 2.2) * (0.8 + m.awake), sad = m.state === "ERROR", asks = m.state === "AWAITING_AUTHORIZATION";
    g.translate(0, bob + 4);
    g.strokeStyle = "#7f93a6"; g.lineWidth = 2.5; g.beginPath(); g.moveTo(0, -29); g.lineTo(asks ? 3 : 0, -38); g.stroke();
    g.fillStyle = m.color; g.beginPath(); g.arc(asks ? 3 : 0, -40, 3.6 + m.level * 3 + (busy(m.state) ? Math.sin(m.t * 7) * 0.9 : 0), 0, TAU); g.fill();
    g.fillStyle = "#5d7083"; g.beginPath(); g.roundRect(-41, -10, 8, 18, 4); g.roundRect(33, -10, 8, 18, 4); g.fill();
    const body = g.createLinearGradient(0, -30, 0, 32); body.addColorStop(0, "#f4f8fb"); body.addColorStop(1, "#a9bac9");
    g.fillStyle = body; g.beginPath(); g.roundRect(-35, -29, 70, 58, 20); g.fill();
    g.fillStyle = "#071425"; g.beginPath(); g.roundRect(-28, -21, 56, 42, 14); g.fill();
    const look = Math.sin(m.t * 0.7) * 3 * (m.state === "THINKING" ? 2 : 1), high = m.state === "THINKING" ? -4 : 0, open = Math.max(0.08, (1 - m.blink) * (asleep(m.state) ? 0.08 : 1));
    g.fillStyle = m.color;
    for (const side of [-1, 1]) {
      g.beginPath(); g.ellipse(side * 11 + look, -4 + high, 5.4, (asks ? 8.4 : 7) * open, 0, 0, TAU); g.fill();
      if (sad) { g.strokeStyle = m.color; g.lineWidth = 2.4; g.beginPath(); g.moveTo(side * 5, -13); g.lineTo(side * 16, -16 + 5); g.stroke(); }
    }
    g.strokeStyle = m.color; g.lineWidth = 2.6; g.lineCap = "round"; g.beginPath();
    if (m.level > 0.05) for (let i = -3; i <= 3; i++) { const h = 1 + m.level * 7 * Math.abs(Math.sin(m.t * 11 + i * 1.3)); g.moveTo(i * 4, 11 - h / 2); g.lineTo(i * 4, 11 + h / 2); }
    else if (sad) g.arc(0, 16, 6, Math.PI * 1.2, Math.PI * 1.8); else g.arc(0, 6, 7, Math.PI * 0.2, Math.PI * 0.8);
    g.stroke();
  },
  ember(g, m) {
    const calm = asleep(m.state) ? 0.4 : 1, tall = (1 + m.level * 0.28 + Math.sin(m.t * 3.1) * 0.03 * (1 + m.awake)) * (0.7 + 0.3 * calm);
    const flame = (w: number, h: number, sway: number, fill: string | CanvasGradient) => {
      const s = Math.sin(m.t * 2.6 + sway) * (3 + m.awake * 3);
      g.beginPath(); g.moveTo(s, 34 - h);
      g.bezierCurveTo(w * 0.35 + s, 34 - h * 0.66, w, 34 - h * 0.45, w * 0.86, 34 - h * 0.18);
      g.bezierCurveTo(w * 0.7, 40, -w * 0.7, 40, -w * 0.86, 34 - h * 0.18);
      g.bezierCurveTo(-w, 34 - h * 0.45, -w * 0.3 + s * 0.4, 34 - h * 0.6, s, 34 - h);
      g.fillStyle = fill; g.fill();
    };
    const cold = m.state === "ERROR" || asleep(m.state), hot = busy(m.state) ? m.color : "#ffb35a";
    g.globalAlpha = 0.4; flame(37, 82 * tall, 0, cold ? "#5b6b7c" : "#e2572b"); g.globalAlpha = 1;
    flame(30, 68 * tall, 0.8, cold ? "#74869a" : "#f08a34");
    flame(21, 46 * tall, 1.6, cold ? "#a9b8c6" : "#ffd27a");
    g.fillStyle = shade(g, 0, 20, 16, "#ffffff", hot, "transparent"); g.beginPath(); g.arc(0, 20, 16, 0, TAU); g.fill();
    const open = Math.max(0.1, (1 - m.blink) * (asleep(m.state) ? 0.1 : 1));
    g.fillStyle = "#3b1606";
    for (const side of [-1, 1]) { g.beginPath(); g.ellipse(side * 8 + Math.sin(m.t * 0.8) * 1.5, 12 - (m.state === "THINKING" ? 3 : 0), 3, 4.8 * open, 0, 0, TAU); g.fill(); }
    g.beginPath(); g.ellipse(0, 22, 3 + m.level * 2, 0.8 + m.level * 5, 0, 0, TAU); g.fill();
    if (m.awake > 0.3) for (let i = 0; i < 4; i++) { const k = (m.t * 0.7 + i / 4) % 1; g.globalAlpha = (1 - k) * m.awake; g.fillStyle = "#ffcf7a"; g.beginPath(); g.arc(Math.sin(i * 2.4 + m.t) * 20, 10 - k * 55, 1.8, 0, TAU); g.fill(); }
    g.globalAlpha = 1;
  },
  prism(g, m) {
    const a = m.t * (0.35 + m.awake * 1.3), tilt = 0.45, big = 36 + m.level * 7;
    const at = (x: number, y: number, z: number) => { const x1 = x * Math.cos(a) + z * Math.sin(a), z1 = z * Math.cos(a) - x * Math.sin(a), y1 = y * Math.cos(tilt) - z1 * Math.sin(tilt); return [x1 * big, y1 * big, z1 * Math.cos(tilt) + y * Math.sin(tilt)] as const; };
    const top = at(0, -1.12, 0), bottom = at(0, 1.12, 0), belt = Array.from({ length: 6 }, (_, i) => at(Math.cos((i / 6) * TAU) * 0.82, 0, Math.sin((i / 6) * TAU) * 0.82));
    const sides = belt.flatMap((p, i) => { const q = belt[(i + 1) % 6]!; return [[top, p, q], [bottom, q, p]]; }).map((f, i) => ({ f, i, z: f.reduce((s, v) => s + v[2], 0) / 3 })).sort((p, q) => p.z - q.z);
    for (const { f, i, z } of sides) {
      g.beginPath(); f.forEach((v, n) => g[n ? "lineTo" : "moveTo"](v[0], v[1])); g.closePath();
      g.globalAlpha = z > 0 ? 0.3 + (((i * 7) % 5) / 5) * 0.45 : 0.16; g.fillStyle = i % 3 ? m.color : "#dff6ff"; g.fill();
      g.globalAlpha = z > 0 ? 0.95 : 0.3; g.lineWidth = 1.3; g.lineJoin = "round"; g.strokeStyle = "#e4f8ff"; g.stroke();
    }
    g.globalAlpha = 1;
    const r = 7 + m.level * 12 + m.awake * 2;
    g.fillStyle = shade(g, 0, 0, r * 2, "#ffffffcc", m.color, "transparent"); g.beginPath(); g.arc(0, 0, r * 2, 0, TAU); g.fill();
  },
};

/** The same signs around every character, so his state is clear whichever he is. */
function sign(g: CanvasRenderingContext2D, m: Mood) {
  g.lineWidth = 2.4; g.lineCap = "round"; g.strokeStyle = m.color;
  const arc = (from: number, to: number, alpha = 1) => { g.globalAlpha = alpha; g.beginPath(); g.arc(0, 0, 47, from, to); g.stroke(); };
  const s = m.state;
  if (s === "LISTENING" || s === "SPEAKING") arc(0, TAU, 0.25 + m.level * 0.75);
  else if (s === "AWAITING_AUTHORIZATION") arc(0, TAU, 0.45 + Math.sin(m.t * 4) * 0.4);
  else if (s === "ERROR") arc(0, TAU, 0.9);
  else if (s === "RECORDING") arc(0, TAU, 0.8);
  else if (busy(s)) { const a = m.t * 3.4; arc(a, a + 1.3); if (s === "EXECUTING" || s === "VERIFYING") arc(a + Math.PI, a + Math.PI + 1.3); }
  g.globalAlpha = 1;
}

/** He moves while something happens, breathes for a moment after, and then rests without using the processor. */
const SETTLE = 9000;

export function Character({ look, size, state, level, still }: { look: Look; size: number; state: CoreState; level: number; still?: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const now = useRef({ state, level, look });
  now.current = { state, level, look };
  const wake = useRef(() => {});
  useEffect(() => {
    const c = canvas.current!, g = c.getContext("2d")!;
    let frame = 0, timer: ReturnType<typeof setTimeout> | undefined, last = 0, t = Math.random() * 20, awake = 0, loud = 0, until = 0, blinkAt = performance.now() + 2500, shown = "";
    const draw = (time: number) => {
      const { state, level, look } = now.current, html = document.documentElement.dataset;
      const calm = still || html.motion !== "full" || matchMedia("(prefers-reduced-motion: reduce)").matches, low = html.power === "low";
      const on = busy(state) || level > 0.03;
      if (on || `${state}${look}` !== shown) until = time + (on ? 400 : SETTLE);
      shown = `${state}${look}`;
      // 30 pictures a second while he acts, 14 while he only breathes.
      const every = low ? 80 : on ? 31 : 70;
      if (time - last < every && last) { frame = requestAnimationFrame(draw); return; }
      const step = Math.min(0.12, last ? (time - last) / 1000 : 0);
      last = time;
      if (!calm) t += step;
      awake += ((on ? 1 : 0) - awake) * Math.min(1, step * 5);
      loud += (Math.min(1, level) - loud) * Math.min(1, step * 14);
      const closing = time - blinkAt, blink = closing > 0 && closing < 170 ? Math.sin((closing / 170) * Math.PI) : 0;
      if (closing >= 170) blinkAt = time + 2200 + Math.random() * 3800;
      const ratio = devicePixelRatio, px = Math.round(size * ratio);
      if (c.width !== px) { c.width = px; c.height = px; }
      g.setTransform(px / 100, 0, 0, px / 100, px / 2, px / 2);
      g.clearRect(-50, -50, 100, 100);
      const mood: Mood = { t: calm ? 1.2 : t, level: loud, color: hex(looks[state].color), size, state, awake: calm ? 0 : awake, blink: calm ? 0 : blink };
      g.save();
      if (asleep(state)) g.globalAlpha = 0.5;
      const shake = state === "ERROR" && !calm && until - time > SETTLE - 450 ? Math.sin(time / 22) * 3 : 0;
      g.translate(shake, look === "ember" ? 3 : 0); { const k = look === "ember" ? 0.78 : 0.86; g.scale(k, k); }
      PAINT[look](g, mood);
      g.restore();
      sign(g, mood);
      if (calm ? on && level > 0.03 : time < until) frame = requestAnimationFrame(draw);
      else { frame = 0; last = 0; if (!calm && !low) timer = setTimeout(() => { until = performance.now() + 900; blinkAt = performance.now() + 250; if (!frame) frame = requestAnimationFrame(draw); }, 7000); }
    };
    wake.current = () => { clearTimeout(timer); if (!frame) frame = requestAnimationFrame(draw); };
    wake.current();
    return () => { cancelAnimationFrame(frame); clearTimeout(timer); };
  }, [size, still]);
  // Awake only when what he shows has really changed.
  useEffect(() => wake.current(), [state, look, level > 0.03]);
  return <canvas ref={canvas} className="character" data-look={look} data-state={state} style={{ width: size, height: size }} role="img" aria-label={`${CHARACTERS.find((x) => x.id === look)?.name}, ${looks[state].label}`} />;
}
