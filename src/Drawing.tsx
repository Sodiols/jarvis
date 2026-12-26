import { createContext, useContext, useEffect, useMemo, useRef, useState, type PointerEvent as Press } from "react";
import { head, route, scene, solid, type Kind, type P3, type Solid as Model, type Tone } from "./draw.ts";

/** What a drawing can reach: asking about one of its parts, and the words being spoken right now. */
export const Around = createContext<{ ask?: (about: string) => void; spoken: string }>({ spoken: "" });

const still = () => document.documentElement.dataset.motion === "off" || matchMedia("(prefers-reduced-motion: reduce)").matches;
/** How long each step has to itself. Slow enough to follow while he talks. */
const PACE = 420;

/** Whether the last words spoken mention this part. */
export function mentions(spoken: string, name: string): boolean {
  if (!spoken || name.length < 3) return false;
  const words = (t: string) => t.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((w) => w.length > 2 && !["the", "and", "for", "with", "this", "that", "from", "into"].includes(w));
  const heard = words(spoken.slice(-90)), wanted = words(name).slice(0, 6);
  const hit = wanted.filter((w) => heard.some((h) => h === w || (w.length > 4 && h.length > 4 && (h.startsWith(w.slice(0, -1)) || w.startsWith(h.slice(0, -1)))))).length;
  return wanted.length > 0 && hit >= Math.max(1, Math.ceil(wanted.length * 0.6));
}

/** One drawing. It appears step by step, can be stepped through, its boxes can be moved, and its parts asked about. */
export function Drawing({ kind, source, growing }: { kind: Kind; source: string; growing?: boolean }) {
  if (kind === "solid") return <Turning source={source} growing={growing} />;
  return <Flat kind={kind} source={source} growing={growing} />;
}

function Flat({ kind, source, growing }: { kind: Kind; source: string; growing?: boolean }) {
  const s = useMemo(() => scene(kind, source, growing), [kind, source, growing]);
  const { ask, spoken } = useContext(Around);
  const steps = s?.steps ?? 0;
  const [shown, setShown] = useState(() => (still() ? 999 : 1));
  const [playing, setPlaying] = useState(true);
  const [moved, setMoved] = useState<Record<string, { x: number; y: number }>>({});
  const [tip, setTip] = useState<{ x: number; y: number; text: string } | null>(null);
  const [numbers, setNumbers] = useState(false);
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<{ id: string; x: number; y: number; far: boolean } | null>(null);
  // Big charts would take too long at one step each.
  const pace = Math.max(90, Math.min(PACE, 6000 / Math.max(1, steps)));
  useEffect(() => {
    if (!playing || shown >= steps) return;
    const timer = setTimeout(() => setShown((n) => n + 1), pace);
    return () => clearTimeout(timer);
  }, [playing, shown, steps, pace]);

  if (!s) return <div className="drawing drawing-wait" role="img" aria-label="A drawing is on its way" />;
  const nodes = s.nodes.map((n) => ({ ...n, ...moved[n.id] }));
  const find = (id: string) => nodes.find((n) => n.id === id)!;
  const on = (i: number) => i < shown;
  const point = (e: Press) => { const m = svg.current!.getScreenCTM()!; return { x: (e.clientX - m.e) / m.a, y: (e.clientY - m.f) / m.d }; };
  const names = [...new Set([...nodes.map((n) => n.lines.join(" ")), ...s.shapes.map((x) => x.name ?? "")])].filter(Boolean);
  const press = (id: string) => (e: Press) => { e.currentTarget.setPointerCapture(e.pointerId); const p = point(e), n = find(id); drag.current = { id, x: p.x - n.x, y: p.y - n.y, far: false }; };
  const move = (e: Press) => {
    const d = drag.current;
    if (!d) return;
    const p = point(e), n = find(d.id), x = Math.min(s.width - n.w / 2, Math.max(n.w / 2, p.x - d.x)), y = Math.min(s.height - n.h / 2, Math.max(n.h / 2, p.y - d.y));
    if (!d.far && Math.hypot(x - n.x, y - n.y) < 4) return;
    d.far = true;
    setMoved((m) => ({ ...m, [d.id]: { x, y } }));
  };
  const drop = (name: string) => () => { const d = drag.current; drag.current = null; if (d && !d.far) ask?.(name); };
  const hint = (text?: string) => (text ? { onPointerMove: (e: Press) => { const r = svg.current!.getBoundingClientRect(); setTip({ x: e.clientX - r.left, y: e.clientY - r.top, text }); }, onPointerLeave: () => setTip(null) } : {});
  const step = (to: number) => { setPlaying(false); setShown(Math.min(steps, Math.max(1, to))); };
  const rows = kind === "chart" ? source.split("\n").flatMap((l) => { const m = l.match(/^\s*(.+?)\s*:\s*(.+)$/); return m && !/^(type|title|unit)$/i.test(m[1]!) ? [[m[1]!, ...m[2]!.split(/,\s+|\s*\|\s*/)]] : []; }) : [];

  return (
    <figure className="drawing" data-kind={kind} data-done={shown >= steps}>
      {numbers ? (
        <div className="md-table"><table><tbody>{rows.map((r, i) => <tr key={i}>{r.map((c, n) => (n ? <td key={n}>{c}</td> : <th key={n} scope="row">{c}</th>))}</tr>)}</tbody></table></div>
      ) : (
        <svg ref={svg} viewBox={`0 0 ${s.width} ${s.height}`} style={{ maxWidth: `${s.width * 1.35}px` }} role="img" aria-label={`${s.title || "A drawing"}: ${names.join(", ")}`.slice(0, 600)} onPointerMove={move}>
          {s.title && <text className="d-title" x={s.width / 2} y="20" textAnchor="middle">{s.title}</text>}
          {s.groups.map((g) => {
            const inside = g.ids.map(find), l = Math.min(...inside.map((n) => n.x - n.w / 2)) - 9, t = Math.min(...inside.map((n) => n.y - n.h / 2)) - 19, r = Math.max(...inside.map((n) => n.x + n.w / 2)) + 9, b = Math.max(...inside.map((n) => n.y + n.h / 2)) + 9;
            const crowded = nodes.some((n) => !g.ids.includes(n.id) && n.x + n.w / 2 > l && n.x - n.w / 2 < r && n.y + n.h / 2 > t && n.y - n.h / 2 < b);
            return !crowded && inside.every((n) => on(n.i)) && <g key={g.name} className="d-group"><rect x={l} y={t} width={r - l} height={b - t} rx="8" /><text x={l + 8} y={t + 13}>{g.name}</text></g>;
          })}
          {s.edges.map((e, i) => {
            const a = find(e.from), b = find(e.to), line = route(a, b, nodes, s.run, i);
            return on(e.i) && (
              <g key={`${e.from}>${e.to}`} className="d-edge d-in" data-tone={s.run === "side" ? b.tone : undefined}>
                <path pathLength="1" className="d-draw" d={line.d} />
                {s.run === "down" && <path className="d-head" d={head(a, b, line.d)} />}
                {e.label && <text x={line.x} y={line.y + 4} textAnchor="middle">{e.label}</text>}
              </g>
            );
          })}
          {s.shapes.map((x, i) => {
            if (!on(x.i)) return null;
            const about = { "data-tone": x.tone, "data-said": mentions(spoken, x.name ?? "") || undefined, ...hint(x.tip), ...(ask && x.name && !x.tip ? { onClick: () => ask(x.name!), "data-ask": true } : {}) };
            const key = `${x.t}${i}`;
            if (x.t === "circle") return <circle key={key} className="d-in" data-fill={x.fill} cx={x.x} cy={x.y} r={x.r} {...about} />;
            if (x.t === "rect") return <rect key={key} className="d-in" data-fill={x.fill} x={x.x} y={x.y} width={x.w} height={x.h} rx={x.round ?? 0} {...about} />;
            if (x.t === "text") return <text key={key} className="d-in" x={x.x} y={x.y} fontSize={x.size} textAnchor={x.anchor} data-quiet={x.quiet} {...about}>{x.text}</text>;
            const end = x.arrow ? x.d.match(/-?\d+(?:\.\d+)?/g)!.map(Number) : [];
            return (
              <g key={key} className="d-in" {...about}>
                <path pathLength={x.fill || x.dash ? undefined : 1} className={x.fill ? "d-fill" : x.dash ? "d-dash" : "d-draw"} data-thin={x.thin} d={x.d} />
                {x.arrow && <path className="d-head" d={tipOf(x.d, end)} />}
              </g>
            );
          })}
          {nodes.map((n) => {
            const name = n.lines.join(" ");
            return on(n.i) && (
              <g key={n.id} className="d-node d-in" data-tone={n.tone} data-shape={n.shape} data-said={mentions(spoken, name) || undefined} role={ask ? "button" : undefined} tabIndex={ask ? 0 : undefined} aria-label={ask ? `Ask about ${name}` : undefined}
                onPointerDown={press(n.id)} onPointerUp={drop(name)} onKeyDown={(e) => { if (e.key === "Enter") ask?.(name); }}>
                {n.shape === "choice" ? <path d={`M${n.x - n.w / 2} ${n.y}L${n.x - n.w / 2 + 16} ${n.y - n.h / 2}H${n.x + n.w / 2 - 16}L${n.x + n.w / 2} ${n.y}L${n.x + n.w / 2 - 16} ${n.y + n.h / 2}H${n.x - n.w / 2 + 16}Z`} />
                  : <rect x={n.x - n.w / 2} y={n.y - n.h / 2} width={n.w} height={n.h} rx={n.shape === "round" ? n.h / 2 : 5} />}
                {n.lines.map((l, i) => <text key={i} x={n.x} y={n.y + 4.5 + (i - (n.lines.length - 1) / 2) * 15} textAnchor="middle">{l}</text>)}
              </g>
            );
          })}
        </svg>
      )}
      {tip && <div className="d-tip" style={{ left: tip.x, top: tip.y }}>{tip.text}</div>}
      <figcaption>
        {steps > 2 && !numbers && <>
          <button type="button" aria-label="Previous step" title="Previous step" disabled={shown <= 1} onClick={() => step(Math.min(shown, steps) - 1)}>&#8249;</button>
          <button type="button" aria-label="Show step by step" title="Show step by step" onClick={() => { setShown(1); setPlaying(true); }}>{Math.min(shown, steps)} / {steps}</button>
          <button type="button" aria-label="Next step" title="Next step" disabled={shown >= steps} onClick={() => step(shown + 1)}>&#8250;</button>
        </>}
        {rows.length > 0 && <button type="button" onClick={() => setNumbers((n) => !n)}>{numbers ? "Chart" : "Numbers"}</button>}
      </figcaption>
    </figure>
  );
}

function tipOf(d: string, n: number[]): string {
  if (/h-18$/.test(d)) { const x = n[0]! + 4, y = n[1]! + 14; return `M${x + 7} ${y - 4}L${x} ${y}L${x + 7} ${y + 4}`; }
  const [x1, y1, x, y] = n.slice(-4) as [number, number, number, number], a = Math.atan2(y - y1, x - x1), p = (t: number) => `${x - 9 * Math.cos(a + t)} ${y - 9 * Math.sin(a + t)}`;
  return `M${p(0.45)}L${x} ${y}L${p(-0.45)}`;
}

/** Stops turning by itself after this long, so a forgotten model doesn't keep the graphics chip awake. */
const TURNS_FOR = 45_000;

/** A model that turns slowly, and by hand. */
function Turning({ source, growing }: { source: string; growing?: boolean }) {
  const m = useMemo(() => solid(source, growing), [source, growing]);
  const canvas = useRef<HTMLCanvasElement>(null);
  const turn = useRef({ a: 0.5, b: 0.35, held: false, until: 0 });
  const { spoken } = useContext(Around);
  const said = useRef("");
  said.current = spoken;
  useEffect(() => {
    const c = canvas.current;
    if (!c || !m) return;
    let frame = 0, last = 0, began = 0;
    const t = turn.current;
    t.until = performance.now() + TURNS_FOR;
    const draw = (now: number) => {
      began ||= now;
      // 30 pictures a second are plenty for something this slow.
      if (now - last > 31) {
        const alone = !t.held && document.documentElement.dataset.motion === "full" && !still();
        if (alone) t.a += Math.min(0.05, (now - last) / 1000) * 0.5;
        last = now;
        paint(c, m, t.a, t.b, still() ? 1e9 : now - began, said.current);
        if (!alone && !t.held && now - began > m.items.length * 160 + 600) { frame = 0; return; }
      }
      if (now < t.until || t.held) frame = requestAnimationFrame(draw); else frame = 0;
    };
    const wake = () => { t.until = performance.now() + TURNS_FOR; if (!frame) { last = 0; frame = requestAnimationFrame(draw); } };
    wake();
    c.addEventListener("pointermove", wake);
    return () => { cancelAnimationFrame(frame); c.removeEventListener("pointermove", wake); };
  }, [m]);
  if (!m) return <div className="drawing drawing-wait" role="img" aria-label="A drawing is on its way" />;
  return (
    <figure className="drawing" data-kind="solid" data-done="true">
      {m.title && <p className="d-title">{m.title}</p>}
      <canvas ref={canvas} width="760" height="480" role="img" aria-label={`${m.title || "A model"}: ${[...new Set(m.items.map((i) => i.name).filter(Boolean))].join(", ")}. Drag to turn it.`}
        onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); turn.current.held = true; }} onPointerUp={() => { turn.current.held = false; }}
        onPointerMove={(e) => { if (turn.current.held) { turn.current.a += e.movementX * 0.01; turn.current.b = Math.max(-1.5, Math.min(1.5, turn.current.b + e.movementY * 0.01)); } }} />
    </figure>
  );
}

const INK: Record<Tone, string> = { accent: "#69ddf5", warm: "#d9842b", violet: "#8f7bea", gold: "#c9b43a", pink: "#d95fb0", good: "#46c99a", bad: "#f16d75", dim: "#5b7186", plain: "#dfe9f1" };

function paint(c: HTMLCanvasElement, m: Model, a: number, b: number, age: number, spoken: string) {
  const g = c.getContext("2d")!, W = c.width, H = c.height;
  g.clearRect(0, 0, W, H);
  const ends = m.items.flatMap((i): P3[] => (i.t === "ball" ? [i.at] : i.t === "stick" ? [i.at, i.to] : [[i.at[0] - i.size[0] / 2, i.at[1] - i.size[1] / 2, i.at[2] - i.size[2] / 2], [i.at[0] + i.size[0] / 2, i.at[1] + i.size[1] / 2, i.at[2] + i.size[2] / 2]]));
  const mid = [0, 1, 2].map((k) => (Math.min(...ends.map((p) => p[k]!)) + Math.max(...ends.map((p) => p[k]!))) / 2);
  const reach = Math.max(0.5, ...ends.map((p) => Math.hypot(p[0] - mid[0]!, p[1] - mid[1]!, p[2] - mid[2]!)), ...m.items.map((i) => (i.t === "ball" ? Math.hypot(i.at[0] - mid[0]!, i.at[1] - mid[1]!, i.at[2] - mid[2]!) + i.r : 0)));
  const K = (Math.min(W, H) * 0.42) / reach;
  const see = (p: P3): { x: number; y: number; z: number; k: number } => {
    const [x, y, z] = [p[0] - mid[0]!, p[1] - mid[1]!, p[2] - mid[2]!];
    const x1 = x * Math.cos(a) + z * Math.sin(a), z1 = z * Math.cos(a) - x * Math.sin(a), y1 = y * Math.cos(b) - z1 * Math.sin(b), z2 = z1 * Math.cos(b) + y * Math.sin(b), k = 1 / (1 - z2 / (reach * 5));
    return { x: W / 2 + x1 * K * k, y: H / 2 - y1 * K * k, z: z2, k };
  };
  const jobs: { z: number; go: () => void }[] = [];
  for (const i of m.items) {
    const grown = Math.min(1, Math.max(0, (age - i.i * 160) / 400));
    if (!grown) continue;
    const ink = INK[i.tone], hot = mentions(spoken, i.name);
    const label = (x: number, y: number) => { if (!i.name) return; g.globalAlpha = grown; g.font = "600 22px Bahnschrift, 'Segoe UI', sans-serif"; g.textAlign = "center"; g.lineWidth = 5; g.strokeStyle = "#050d19"; g.strokeText(i.name, x, y); g.fillStyle = hot ? "#69ddf5" : "#eaf2f8"; g.fillText(i.name, x, y); g.globalAlpha = 1; };
    if (i.t === "ball") {
      const p = see(i.at), r = i.r * K * p.k * grown;
      jobs.push({ z: p.z, go: () => {
        const shade = g.createRadialGradient(p.x - r * 0.35, p.y - r * 0.4, r * 0.1, p.x, p.y, r);
        shade.addColorStop(0, "#ffffff"); shade.addColorStop(0.25, ink); shade.addColorStop(1, "#071425");
        g.beginPath(); g.arc(p.x, p.y, Math.max(0.5, r), 0, 7); g.fillStyle = shade; g.fill();
        if (hot) { g.lineWidth = 3; g.strokeStyle = "#69ddf5"; g.stroke(); }
        label(p.x, p.y + r + 24);
      } });
    } else if (i.t === "stick") {
      // In short pieces, so each can be in front of or behind an atom. What lies inside an atom isn't drawn.
      const along = (t: number) => [0, 1, 2].map((k) => i.at[k]! + (i.to[k]! - i.at[k]!) * t) as P3, PIECES = 10;
      for (let n = 0; n < PIECES * grown; n++) {
        const middle = along((n + 0.5) / PIECES);
        if (m.items.some((o) => o.t === "ball" && Math.hypot(o.at[0] - middle[0], o.at[1] - middle[1], o.at[2] - middle[2]) < o.r * 0.97)) continue;
        const p = see(along(n / PIECES)), q = see(along((n + 1) / PIECES));
        jobs.push({ z: (p.z + q.z) / 2, go: () => { g.lineCap = "round"; g.lineWidth = Math.max(3, reach * K * 0.05 * p.k); g.strokeStyle = ink; g.beginPath(); g.moveTo(p.x, p.y); g.lineTo(q.x, q.y); g.stroke(); } });
      }
      const mid2 = see(along(0.5));
      if (i.name) jobs.push({ z: 1e6, go: () => label(mid2.x, mid2.y - 10) });
    } else {
      const [w, h, d] = i.size.map((s) => (s / 2) * grown) as P3, at = (x: number, y: number, z: number): P3 => [i.at[0] + x * w, i.at[1] + y * h, i.at[2] + z * d];
      for (const f of [[[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]], [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]], [[1, -1, 1], [1, -1, -1], [1, 1, -1], [1, 1, 1]], [[-1, -1, -1], [-1, -1, 1], [-1, 1, 1], [-1, 1, -1]], [[-1, 1, 1], [1, 1, 1], [1, 1, -1], [-1, 1, -1]], [[-1, -1, -1], [1, -1, -1], [1, -1, 1], [-1, -1, 1]]] as P3[][]) {
        const p = f.map((v) => see(at(...v)));
        // Sides that face away are behind the others.
        if ((p[1]!.x - p[0]!.x) * (p[2]!.y - p[0]!.y) - (p[1]!.y - p[0]!.y) * (p[2]!.x - p[0]!.x) >= 0) continue;
        const light = f[0]![1] === 1 && f[2]![1] === 1 ? 0.55 : f[0]![0] === f[2]![0] ? 0.22 : 0.36;
        jobs.push({ z: p.reduce((s, v) => s + v.z, 0) / 4, go: () => { g.beginPath(); p.forEach((v, n) => (n ? g.lineTo(v.x, v.y) : g.moveTo(v.x, v.y))); g.closePath(); g.fillStyle = "#071425"; g.fill(); g.globalAlpha = light; g.fillStyle = ink; g.fill(); g.globalAlpha = 1; g.lineWidth = 1.5; g.lineJoin = "round"; g.strokeStyle = ink; g.stroke(); } });
      }
      const top = see(at(0, 1, 0));
      jobs.push({ z: 1e6, go: () => label(top.x, top.y - 10) });
    }
  }
  jobs.sort((p, q) => p.z - q.z).forEach((j) => j.go());
}
