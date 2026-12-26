import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Config, type Snapshot, type Todo } from "./api.ts";
import { look } from "./Core.tsx";
import { Lens } from "./Lens.tsx";
import type { Section } from "./Settings.tsx";
import type { CoreState, Mic, Task } from "./state.ts";

const PANELS = ["System", "Cores", "Voice", "Today", "Storage", "Chat"] as const;
type PanelName = (typeof PANELS)[number];
const SAMPLES = 7;

const icons: Record<string, string> = {
  Talk: "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM6 11a6 6 0 0 0 12 0M12 17v4",
  Type: "M3 6h18v12H3ZM7 10h.01M11 10h.01M15 10h.01M8 14h8",
  System: "M3 12h4l3-7 4 14 3-7h4",
  Cores: "M7 7h10v10H7ZM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4",
  Voice: "M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4",
  Today: "M4 6h16v14H4ZM4 10h16M8 3v4M16 3v4",
  Storage: "M4 6c0-4 16-4 16 0v12c0 4-16 4-16 0ZM4 6c0 4 16 4 16 0M4 12c0 4 16 4 16 0",
  Chat: "M4 5h16v11H10l-5 4v-4H4Z",
  Stop: "M6 6h12v12H6Z",
  Dashboard: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
  Hide: "M5 12l7 7 7-7",
};

export function Icon({ name }: { name: string }) {
  return <svg viewBox="0 0 24 24" className="size-5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={icons[name]} /></svg>;
}

function Panel({ title, note, side, children, onClose }: { title: string; note?: ReactNode; side: "left" | "right"; children: ReactNode; onClose: () => void }) {
  return (
    <section className={`panel panel-${side}`} aria-label={title} data-panel={title}>
      <div className="panel-body">
        <header className="mb-2 flex items-baseline gap-3">
          <h2 className="panel-title">{title}</h2>
          <span className="ml-auto text-xs text-muted">{note}</span>
          <button className="text-muted hover:text-ink" aria-label={`Close ${title}`} onClick={onClose}>×</button>
        </header>
        {children}
      </div>
    </section>
  );
}

function Bar({ label, value, share, warn }: { label: string; value: string; share: number; warn?: boolean }) {
  return (
    <div className="mb-2.5">
      <div className="flex justify-between text-sm"><dt>{label}</dt><dd className={warn ? "text-warn" : ""}>{value}</dd></div>
      <div className="segments mt-1" style={{ ["--share" as string]: `${Math.min(100, share * 100)}%`, color: warn ? "var(--color-warn)" : "var(--color-accent)" }} aria-hidden="true" />
    </div>
  );
}

const gb = (bytes: number) => Math.round(bytes / 1024 ** 3);

/** One row of blocks per moment, one block per processor thread, newest in front. */
function Cores({ history }: { history: number[][] }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current;
    const g = c?.getContext("2d");
    if (!c || !g) return;
    const scale = devicePixelRatio;
    const [w, h] = [c.clientWidth, c.clientHeight];
    c.width = w * scale; c.height = h * scale;
    g.scale(scale, scale);
    const threads = history.at(-1)?.length ?? 0;
    if (!threads) return;
    // Seen from the front left: threads run along the bottom, older moments step back and to the right.
    const step = w / (threads + SAMPLES * 0.55 + 0.5), tall = h - SAMPLES * 9 - 14;
    const spot = (x: number, y: number, z: number) => [4 + (x + y * 0.55) * step, h - 8 - y * 9 - z] as const;
    const face = (points: (readonly [number, number])[], light: number) => {
      g.beginPath(); points.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y))); g.closePath();
      // Solid colours, so nearer blocks hide the ones behind.
      g.fillStyle = `rgb(${8 + 97 * light},${26 + 195 * light},${50 + 195 * light})`; g.fill();
    };
    history.forEach((row, i) => {
      const y = history.length - 1 - i, near = 1 - y / (SAMPLES + 2);
      row.forEach((_, n) => {
        const x = threads - 1 - n, z = 2 + ((row[x] ?? 0) / 100) * tall, [a, b, d] = [x, x + 0.66, y + 0.55];
        face([spot(b, y, 0), spot(b, d, 0), spot(b, d, z), spot(b, y, z)], 0.22 * near);
        face([spot(a, y, z), spot(b, y, z), spot(b, d, z), spot(a, d, z)], 0.95 * near);
        face([spot(a, y, 0), spot(b, y, 0), spot(b, y, z), spot(a, y, z)], 0.55 * near);
      });
    });
  }, [history]);
  return <canvas ref={canvas} className="h-36 w-full" role="img" aria-label="Load of each processor thread over the last seconds" />;
}

function Drives({ drives }: { drives: Snapshot["drives"] }) {
  return (
    <ul className="flex justify-around gap-2 pt-1">
      {drives.slice(0, 6).map((d) => {
        const used = 1 - d.free / d.total, h = 66, fill = used * h, warn = used > 0.9;
        const color = warn ? "var(--color-warn)" : "var(--color-accent)";
        const box = (z: number) => `M6 ${74 - z}l14 7 14-7-14-7Z`;
        return (
          <li key={d.name} className="text-center">
            <svg viewBox="0 0 40 84" className="mx-auto h-24" aria-hidden="true">
              <path d={`M6 ${74 - fill}v${fill}l14 7v-${fill}Z`} fill={color} opacity="0.45" />
              <path d={`M34 ${74 - fill}v${fill}l-14 7v-${fill}Z`} fill={color} opacity="0.25" />
              <path d={box(fill)} fill={color} opacity="0.85" />
              <path d={`${box(0)}${box(h)}M6 ${74 - h}v${h}M34 ${74 - h}v${h}M20 ${81 - h}v${h}`} fill="none" stroke="var(--color-ink)" strokeWidth="0.7" opacity="0.55" />
            </svg>
            <p className="text-base">{d.name.replace(/[:\\]/g, "")}</p>
            <p className={`text-xs ${warn ? "text-warn" : "text-muted"}`}>{gb(d.free)} GB free</p>
          </li>
        );
      })}
    </ul>
  );
}

function useClock(zone: string) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => { setNow(Date.now()); timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20); };
    timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20);
    return () => clearTimeout(timer);
  }, []);
  const show = (ms: number, options: Intl.DateTimeFormatOptions, locale = "en-US") => {
    try { return new Intl.DateTimeFormat(locale, { timeZone: zone, ...options }).format(ms); }
    catch { return new Intl.DateTimeFormat(locale, options).format(ms); }
  };
  const day = (ms: number) => show(ms, { dateStyle: "short" });
  const minutes = (ms: number) => { const [h, m] = show(ms, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, "en-GB").split(":").map(Number); return h! * 60 + m!; };
  return { now, show, day, minutes };
}

export interface HudProps {
  state: CoreState;
  level: number;
  mic: Mic;
  config: Config;
  tasks: Task[];
  due: Todo[];
  captions: { owner: string; jarvis: string };
  /** What the talk button does, in words. */
  hint: string;
  google: boolean;
  talk: (small: boolean) => ReactNode;
  notices: ReactNode;
  form: ReactNode;
  onStop: () => void;
  onHide: () => void;
  onDashboard: (section?: Section) => void;
  /** No Google key yet, so say where to add one. */
  googleHint: boolean;
}

export function Hud({ state, level, mic, config, tasks, due, captions, hint, google, talk, notices, form, onStop, onHide, onDashboard, googleHint }: HudProps) {
  const [open, setOpen] = useState<PanelName[]>(() => {
    try { const saved = JSON.parse(localStorage.getItem("panels") ?? ""); return PANELS.filter((p) => saved.includes(p)); } catch { return [...PANELS]; }
  });
  const [typing, setTyping] = useState(false);
  const [system, setSystem] = useState<Snapshot>();
  const [history, setHistory] = useState<number[][]>([]);
  const [todos, setTodos] = useState<Todo[]>([]);
  const clock = useClock(config.owner_timezone);
  const toggle = (p: PanelName) => setOpen((list) => {
    const next = list.includes(p) ? list.filter((x) => x !== p) : [...list, p];
    localStorage.setItem("panels", JSON.stringify(next));
    return next;
  });

  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const read = async () => {
      if (!document.hidden) {
        const next = await api.snapshot().catch(() => undefined);
        if (live && next) { setSystem(next); if (next.cores.length) setHistory((h) => [...h, next.cores].slice(-SAMPLES)); }
      }
      if (live) timer = setTimeout(read, 2000);
    };
    void read();
    return () => { live = false; clearTimeout(timer); };
  }, []);

  const version = tasks.find((t) => t.tool?.startsWith("todo.") && t.completed_at)?.updated_at;
  useEffect(() => { api.todos().then((l) => setTodos(l.filter((t) => !t.done_at)), () => {}); }, [version, due]);

  const today = todos.filter((t) => t.due_at && clock.day(t.due_at) === clock.day(clock.now)).map((todo) => ({ todo, minutes: clock.minutes(todo.due_at!) }));
  const late = todos.filter((t) => t.due_at && t.due_at <= clock.now);
  const coming = today.filter(({ todo }) => todo.due_at! > clock.now);
  const tight = system?.drives.filter((d) => gb(d.free) < 10) ?? [];
  const turns = tasks.filter((t) => t.result ?? t.error ?? t.progress).slice(0, 1);
  const memory = system ? system.memory_used / system.memory_total : 0;
  const time = (ms: number) => clock.show(ms, { hour: "numeric", minute: "2-digit" });

  const panels: Record<PanelName, ReactNode> = {
    System: (
      <Panel title="System" side="left" onClose={() => toggle("System")}>
        {system ? (
          <dl data-testid="hud-system">
            <Bar label="Processor" value={system.cpu_percent === null ? "measuring" : `${Math.round(system.cpu_percent)}%`} share={(system.cpu_percent ?? 0) / 100} />
            <Bar label="Memory" value={`${Math.round(memory * 100)}%`} share={memory} warn={memory > 0.9} />
            {system.battery && <Bar label={system.battery.plugged_in ? "Battery, charging" : "Battery"} value={`${system.battery.percent}%`} share={system.battery.percent / 100} warn={system.battery.percent < 25 && !system.battery.plugged_in} />}
            <Bar label="JARVIS memory" value={`${Math.round(system.jarvis_memory / 1024 ** 2)} MB`} share={system.jarvis_memory / system.memory_total} />
          </dl>
        ) : <p className="text-muted">Reading...</p>}
      </Panel>
    ),
    Cores: (
      <Panel title="Processor cores" side="left" note={history.length ? `${history.at(-1)!.length} threads` : ""} onClose={() => toggle("Cores")}>
        <Cores history={history} />
        <p className="text-xs text-muted">Height is load. The front row is now.</p>
      </Panel>
    ),
    Voice: (
      <Panel title="Voice" side="left" note={google ? "Google" : "Offline"} onClose={() => toggle("Voice")}>
        <div className="flex items-center gap-4">{talk(false)}<p className="text-sm text-muted">{hint}</p></div>
        {googleHint && <button className="mt-2 text-sm text-accent hover:underline" onClick={() => onDashboard("Start")}>Add a natural voice</button>}
      </Panel>
    ),
    Today: (
      <Panel title="Today" side="right" note={clock.show(clock.now, { weekday: "short", day: "numeric", month: "short" }, "en-GB")} onClose={() => toggle("Today")}>
        <ul className="space-y-1.5">
          {late.slice(0, 3).map((t) => <li key={t.id}><span className="text-warn">Late</span> {t.text}</li>)}
          {coming.slice(0, 4).map(({ todo }) => <li key={todo.id}><span className="text-accent">{time(todo.due_at!)}</span> {todo.text}</li>)}
          {tight.map((d) => <li key={d.name} className="text-warn">Only {gb(d.free)} GB free on drive {d.name.replace(/[:\\]/g, "")}</li>)}
          {!late.length && !coming.length && !tight.length && <li className="text-lg">Nothing due today.</li>}
        </ul>
        {todos.length > 0 && <button className="mt-2 text-sm text-accent hover:underline" onClick={() => onDashboard("Day")}>{todos.length} open {todos.length === 1 ? "task" : "tasks"}</button>}
      </Panel>
    ),
    Storage: (
      <Panel title="Storage" side="right" note={system ? `${gb(system.drives.reduce((s, d) => s + d.free, 0))} GB free` : ""} onClose={() => toggle("Storage")}>
        {system && <Drives drives={system.drives} />}
      </Panel>
    ),
    Chat: (
      <Panel title="Conversation" side="right" onClose={() => toggle("Chat")}>
        {turns.length ? turns.map((t) => (
          <div key={t.id} className="mb-2" data-testid="hud-turn">
            <p className="line-clamp-2 text-sm text-muted">{t.request}</p>
            <p className="line-clamp-3 selectable">{t.result || t.error || t.progress}</p>
          </div>
        )) : <p className="text-muted">Say hello, or ask what he can do.</p>}
        <button className="text-sm text-accent hover:underline" onClick={() => onDashboard("History")}>Whole conversation</button>
      </Panel>
    ),
  };
  const side = (names: PanelName[]) => <div className="flex min-h-0 flex-col justify-center gap-4">{names.filter((n) => open.includes(n)).map((n) => <div key={n}>{panels[n]}</div>)}</div>;
  const dock = (name: string, press: () => void, on?: boolean, label = name) => (
    <button key={name} className="dock-item" aria-pressed={on} aria-label={label} onClick={press}><span className="dock-icon"><Icon name={name} /></span><span>{name}</span></button>
  );
  const open_mic = mic === "listening" || mic === "live";

  return (
    <main className="hud" data-state={state}>
      <div className="hud-frame" aria-hidden="true" />
      <header className="grid grid-cols-[1fr_auto_1fr] items-start px-6 pt-3" data-tauri-drag-region>
        <p className={`chip ${open_mic ? "chip-on" : ""}`} data-tauri-drag-region>{open_mic ? "Microphone on" : "Microphone off"}</p>
        <div className="clock" data-tauri-drag-region>
          <p className="clock-name" data-tauri-drag-region>JARVIS</p>
          <time className="block text-4xl leading-tight" data-tauri-drag-region>{time(clock.now)}</time>
          <p className="text-sm text-muted" data-tauri-drag-region>{clock.show(clock.now, { weekday: "long", day: "numeric", month: "long" }, "en-GB")}</p>
        </div>
        <p className={`chip justify-self-end ${mic === "live" ? "chip-on" : ""}`} data-testid="where">{mic === "live" ? "Your voice is going to Google" : google ? "Thinking with Google" : "Thinking on this PC"}</p>
      </header>

      <div className="grid min-h-0 grid-cols-[19rem_1fr_19rem] gap-4 px-6">
        {side(["System", "Cores", "Voice"])}
        <div className="flex min-h-0 flex-col items-center justify-center">
          <div className="lens-box"><Lens state={state} level={level} minutes={clock.minutes(clock.now)} todos={today} system={system} /></div>
          <p role="status" className="mt-1 text-2xl" data-testid="core-label">{look[state].label}</p>
          {(captions.owner || captions.jarvis) && mic === "live" && (
            <div className="mt-1 max-w-xl text-center" data-testid="captions">
              <p className="line-clamp-2 text-muted">{captions.owner}</p>
              <p className="line-clamp-3 text-lg">{captions.jarvis}</p>
            </div>
          )}
        </div>
        {side(["Today", "Storage", "Chat"])}
      </div>

      <footer className="flex flex-col items-center gap-3 px-6 pb-5">
        <div className="hud-notices space-y-2">{notices}{typing && form}</div>
        <nav aria-label="Main controls" className="dock">
          <div className="dock-item">{talk(true)}<span>Talk</span></div>
          {dock("Type", () => setTyping((t) => !t), typing)}
          {PANELS.map((p) => dock(p, () => toggle(p), open.includes(p), `${open.includes(p) ? "Hide" : "Show"} ${p}`))}
          <span className="dock-gap" />
          {dock("Stop", onStop, undefined, config.automation_paused ? "Resume" : "Stop everything")}
          {dock("Dashboard", () => onDashboard(), undefined)}
          {dock("Hide", onHide, undefined, "Hide to tray")}
        </nav>
      </footer>
    </main>
  );
}
