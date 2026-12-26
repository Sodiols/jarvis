import { look } from "./Core.tsx";
import type { Snapshot, Todo } from "./api.ts";
import type { CoreState } from "./state.ts";

const at = (r: number, turn: number) => {
  const a = (turn - 0.25) * 2 * Math.PI;
  return [r * Math.cos(a), r * Math.sin(a)] as const;
};
const line = (r1: number, r2: number, turn: number) => {
  const [x1, y1] = at(r1, turn), [x2, y2] = at(r2, turn);
  return `M${x1.toFixed(2)} ${y1.toFixed(2)}L${x2.toFixed(2)} ${y2.toFixed(2)}`;
};

/** An arc from the top, as long as `share` of a full turn. */
function Arc({ r, share, color, width }: { r: number; share: number; color: string; width: number }) {
  return <circle r={r} fill="none" stroke={color} strokeWidth={width} pathLength="100" strokeDasharray={`${Math.min(100, share * 100)} 100`} transform="rotate(-90)" />;
}

const BLADES = 9;
/** The edges of a camera aperture: each blade runs along one side of the opening and on to the rim. */
function blades(opening: number): string {
  const rim = 96;
  return Array.from({ length: BLADES }, (_, i) => {
    const [x1, y1] = at(opening, i / BLADES), [x2, y2] = at(opening, (i + 1) / BLADES);
    const [dx, dy] = [x2 - x1, y2 - y1];
    const [a, b, c] = [dx * dx + dy * dy, 2 * (x1 * dx + y1 * dy), x1 * x1 + y1 * y1 - rim * rim];
    const t = (-b + Math.sqrt(b * b - 4 * a * c)) / (2 * a);
    return `M${x1.toFixed(2)} ${y1.toFixed(2)}L${(x1 + dx * t).toFixed(2)} ${(y1 + dy * t).toFixed(2)}`;
  }).join("");
}

const REST: Partial<Record<CoreState, number>> = { DORMANT: 6, READY: 34, CONNECTING: 20, THINKING: 26, ERROR: 14 };

/**
 * The centre of the main screen. Every part shows something real: the outer ring is today, midnight at the top, with a
 * hand at the current time and a dot for each reminder; the two arcs are processor and memory load; the lens opens
 * with the sound of whoever is speaking.
 */
export function Lens({ state, level, minutes, todos, system }: { state: CoreState; level: number; minutes: number; todos: { todo: Todo; minutes: number }[]; system: Snapshot | undefined }) {
  const { color } = look[state];
  const talking = state === "LISTENING" || state === "SPEAKING";
  const opening = talking ? 30 + level * 44 : (REST[state] ?? 34);
  const now = minutes / 1440;
  const ticks = Array.from({ length: 96 }, (_, i) => i / 96);
  const [hx, hy] = at(216, now);
  return (
    <svg className="lens" data-state={state} viewBox="-250 -250 500 500" role="img" aria-label="JARVIS core. The outer ring is today, the inner arcs are processor and memory load.">
      <defs>
        <radialGradient id="glow"><stop offset="0" stopColor={color} stopOpacity="0.95" /><stop offset="0.35" stopColor={color} stopOpacity="0.32" /><stop offset="1" stopColor={color} stopOpacity="0" /></radialGradient>
        <radialGradient id="glass"><stop offset="0.55" stopColor="#07162b" /><stop offset="1" stopColor="#02060d" /></radialGradient>
      </defs>
      <path d={ticks.filter((t) => t <= now).map((t) => line(t % 0.25 ? (t * 24) % 1 ? 206 : 202 : 196, 214, t)).join("")} stroke="var(--color-accent)" strokeWidth="1.6" opacity="0.85" />
      <path d={ticks.filter((t) => t > now).map((t) => line(t % 0.25 ? (t * 24) % 1 ? 206 : 202 : 196, 214, t)).join("")} stroke="var(--color-accent)" strokeWidth="1.2" opacity="0.28" />
      {[0, 6, 12, 18].map((h) => { const [x, y] = at(232, h / 24); return <text key={h} x={x} y={y} className="dial" textAnchor="middle" dominantBaseline="central">{String(h).padStart(2, "0")}</text>; })}
      {todos.map(({ todo, minutes: m }) => { const [x, y] = at(223, m / 1440); return <circle key={todo.id} cx={x} cy={y} r="4" fill={todo.due_at! <= Date.now() ? "var(--color-warn)" : "var(--color-ink)"}><title>{todo.text}</title></circle>; })}
      <path d={line(178, 224, now)} stroke="var(--color-ink)" strokeWidth="2.5" />
      <circle cx={hx} cy={hy} r="3.5" fill="var(--color-ink)" />

      <circle r="184" fill="none" stroke="var(--color-edge)" />
      <g className="slow"><circle r="174" fill="none" stroke={color} strokeWidth="2.5" pathLength="100" strokeDasharray="14 9 3 24 20 30" opacity="0.75" /></g>
      <circle r="158" fill="none" stroke="var(--color-edge)" strokeWidth="5" />
      <circle r="146" fill="none" stroke="var(--color-edge)" strokeWidth="5" />
      <Arc r={158} share={(system?.cpu_percent ?? 0) / 100} color="var(--color-accent)" width={5} />
      <Arc r={146} share={system ? system.memory_used / system.memory_total : 0} color={system && system.memory_used / system.memory_total > 0.9 ? "var(--color-warn)" : "#5b8cff"} width={5} />
      <g className="fast"><circle r="128" fill="none" stroke={color} strokeWidth="4" pathLength="100" strokeDasharray="22 11.3" opacity="0.9" /></g>
      <circle r="114" fill="none" stroke={color} strokeWidth="7" pathLength="720" strokeDasharray="1.5 4.5" opacity="0.4" />

      <circle r="100" fill="url(#glass)" stroke={color} strokeWidth="1.5" />
      <circle r={opening * 1.9} fill="url(#glow)" className="soft" />
      <path d={blades(opening)} stroke={color} strokeWidth="1.4" opacity="0.8" fill="none" className="soft" />
      <circle r={Math.max(3, opening * 0.16)} fill="var(--color-ink)" />
    </svg>
  );
}
