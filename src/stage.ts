/** The panes over the camera picture, and what hands do to them. Places are parts of the stage from 0 to 1. */
import { scene, wrap, type Edge, type Kind, type Scene } from "./draw.ts";
import type { Hand, Point } from "./gestures.ts";

export interface Pane { id: string; text: string; lines: string[]; kind: "box" | "drawing" | "screen"; x: number; y: number; w: number; h: number; scale: number; gone?: { x: number; y: number; at: number } }
export interface Board { key: string; title: string; panes: Pane[]; edges: Edge[]; shown: number; drawing?: { kind: Kind; source: string } }

/** Puts the boxes down one side and up the other, so the person in the middle stays in sight. */
export function board(key: string, title: string, kind: Kind | null, source: string, text: string, old?: Board): Board {
  const s: Scene | null = kind && kind !== "solid" ? scene(kind, source) : null;
  if (s && (kind === "flow" || kind === "mind") && s.nodes.length <= 14) {
    const nodes = [...s.nodes].sort((a, b) => (kind === "flow" ? a.y - b.y || a.x - b.x : a.i - b.i)), half = Math.ceil(nodes.length / 2);
    const panes = nodes.map((n, i): Pane => {
      const words = n.lines.join(" "), right = i >= half, rows = right ? nodes.length - half : half, row = right ? nodes.length - 1 - i : i;
      const before = old?.panes.find((p) => p.id === n.id);
      const lines = wrap(words, 18, 3), wide = Math.min(0.24, 0.05 + Math.max(...lines.map((l) => l.length)) * 0.0095);
      return { id: n.id, text: words, lines, kind: "box", x: before?.x ?? (right ? 0.84 : 0.16) + (rows > 5 ? (row % 2 ? 0.05 : -0.05) * (right ? -1 : 1) : 0), y: before?.y ?? 0.2 + (rows === 1 ? 0.3 : (row / (rows - 1)) * 0.6), w: wide, h: 0.052 + lines.length * 0.036, scale: before?.scale ?? 1 };
    });
    return { key, title: s.title || title, panes, edges: s.edges, shown: Math.max(old?.shown ?? 1, 1) };
  }
  const before = old?.panes[0];
  if (s || kind === "solid") return { key, title: s?.title || title, edges: [], shown: 99, drawing: { kind: kind!, source }, panes: [{ id: "drawing", text: title, lines: [], kind: "drawing", x: before?.x ?? 0.75, y: before?.y ?? 0.5, w: 0.42, h: 0.56, scale: before?.scale ?? 1 }] };
  const words = text.replace(/```[\s\S]*?(```|$)/g, "").replace(/[*_`#|]/g, "").split(/\n\s*\n/)[0]!.trim().slice(0, 260), lines = wrap(words, 34, 8);
  return { key, title, edges: [], shown: 99, panes: words ? [{ id: "words", text: words, lines, kind: "box", x: before?.x ?? 0.78, y: before?.y ?? 0.35, w: 0.36, h: 0.06 + lines.length * 0.034, scale: before?.scale ?? 1 }] : [] };
}

export const over = (p: Pane, at: Point, room = 0.012) => Math.abs(at.x - p.x) < (p.w * p.scale) / 2 + room && Math.abs(at.y - p.y) < (p.h * p.scale) / 2 + room;
/** The pane under a point, the one on top first. */
export const under = (panes: Pane[], at: Point) => [...panes].reverse().find((p) => !p.gone && over(p, at));

/** How far two hands must pull a pane apart before it opens. */
export const APART = 1.9;
/** How fast a pane must be let go of to fly away. */
export const THROWN = 0.95;

export interface Held { pane: string; dx: number; dy: number; gap: number; scale: number; opened: boolean }

/** Moves what is held. Returns the pane that was just pulled apart, if any. Changes the panes in place. */
export function carry(panes: Pane[], held: Map<number, Held>, hands: Hand[]): Pane | null {
  let opened: Pane | null = null;
  const done = new Set<string>();
  for (const h of hands) {
    const grip = h.pinching ? held.get(h.id) : undefined, p = grip && panes.find((x) => x.id === grip.pane);
    if (!grip || !p || done.has(p.id)) continue;
    const other = hands.find((o) => o !== h && o.pinching && held.get(o.id)?.pane === p.id);
    if (!other) { p.x = h.hold.x + grip.dx; p.y = h.hold.y + grip.dy; continue; }
    done.add(p.id);
    const g2 = held.get(other.id)!, gap = Math.hypot(h.hold.x - other.hold.x, h.hold.y - other.hold.y);
    if (!grip.gap) { grip.gap = g2.gap = Math.max(0.03, gap); grip.scale = g2.scale = p.scale; }
    const ratio = gap / grip.gap;
    p.x = (h.hold.x + other.hold.x) / 2; p.y = (h.hold.y + other.hold.y) / 2;
    // A box with words opens when pulled apart. A picture or a screen only grows.
    if (p.kind === "box") {
      p.scale = Math.min(1.35, Math.max(0.7, grip.scale * (1 + (ratio - 1) * 0.35)));
      if (ratio > APART && !grip.opened) { grip.opened = g2.opened = true; opened = p; }
    } else p.scale = Math.min(3, Math.max(0.35, grip.scale * ratio));
  }
  return opened;
}

/** One hand let go: the pane stays, or flies off when it was thrown. */
export function letGo(panes: Pane[], held: Map<number, Held>, h: Hand, at: number): "thrown" | "put" | null {
  const grip = held.get(h.id);
  held.delete(h.id);
  const p = grip && panes.find((x) => x.id === grip.pane);
  if (!p) return null;
  for (const g of held.values()) if (g.pane === p.id) { g.gap = 0; const still = p; g.dx = still.x - h.hold.x; g.dy = still.y - h.hold.y; return null; }
  if (Math.hypot(h.speed.x, h.speed.y) > THROWN && !grip!.opened) { p.gone = { x: h.speed.x, y: h.speed.y, at }; return "thrown"; }
  p.scale = p.kind === "box" ? 1 : p.scale;
  return "put";
}
