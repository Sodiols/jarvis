// What the tracker finds in the camera, and what each look costs: /tests/gallery/track.html
import { Gestures } from "../../src/gestures.ts";
import { LINES, openTracker } from "../../src/tracker.ts";
const out = document.getElementById("out")!, g = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
const began = performance.now();
openTracker(location.search === "?low").then((t) => {
  const opened = performance.now() - began, first = performance.now(), found: number[] = [], took: number[] = [], gestures = new Gestures(), seen: string[] = [];
  const step = () => {
    const at = performance.now(), raw = t.look(at);
    if (raw) {
      took.push(performance.now() - at); found.push(raw.length); seen.push(...gestures.see(raw, at).map((e) => e.type));
      g.setTransform(-1, 0, 0, 1, 640, 0); g.drawImage(t.video, 0, 0, 640, 480); g.setTransform(1, 0, 0, 1, 0, 0); g.strokeStyle = "#69ddf5"; g.lineWidth = 3;
      for (const h of raw) for (const [a, b] of LINES) { g.beginPath(); g.moveTo(h.points[a]!.x * 640, h.points[a]!.y * 480); g.lineTo(h.points[b]!.x * 640, h.points[b]!.y * 480); g.stroke(); }
      const sorted = [...took].sort((a, b) => a - b), half = sorted[sorted.length >> 1]!;
      out.textContent = JSON.stringify({ on: t.on, opened: Math.round(opened), looks: found.length, perSecond: +(found.length / ((at - first) / 1000)).toFixed(1), two: found.filter((n) => n === 2).length, one: found.filter((n) => n === 1).length, half: +half.toFixed(1), slowest: +sorted.at(-1)!.toFixed(1), poses: gestures.hands.map((h) => `${h.side} ${h.pose}`), seen });
    }
    requestAnimationFrame(step);
  };
  step();
}, (e) => { out.textContent = `failed: ${e}`; });
