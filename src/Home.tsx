import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, type Config, type Snapshot, type Todo } from "./api.ts";
import { Character } from "./Character.tsx";
import { look } from "./Core.tsx";
import { Markdown } from "./Markdown.tsx";
import { TRY, type Section } from "./Settings.tsx";
import { isWritten, type CoreState, type Mic, type Task } from "./state.ts";

/** Two minutes, one reading every two seconds. */
const READINGS = 60;
const gb = (bytes: number) => Math.round(bytes / 1024 ** 3);
const letter = (drive: string) => drive.replace(/[:\\]/g, "");

function useClock(zone: string) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => { setNow(Date.now()); timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20); };
    timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 20);
    return () => clearTimeout(timer);
  }, []);
  const show = (ms: number, options: Intl.DateTimeFormatOptions) => {
    try { return new Intl.DateTimeFormat("en-GB", { timeZone: zone, ...options }).format(ms); }
    catch { return new Intl.DateTimeFormat("en-GB", options).format(ms); }
  };
  const day = (ms: number) => show(ms, { dateStyle: "short" });
  const time = (ms: number) => show(ms, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  const minutes = (ms: number) => { const [h, m] = time(ms).split(":").map(Number); return h! * 60 + m!; };
  return { now, show, day, time, minutes };
}

/** Midnight to midnight: what is behind you, now, and a dot for each reminder. */
function DayLine({ minutes, todos }: { minutes: number; todos: { todo: Todo; minutes: number }[] }) {
  const W = 280, x = (m: number) => 4 + (m / 1440) * (W - 8);
  return (
    <svg viewBox={`0 0 ${W} 34`} className="plot mt-4 w-full" role="img" aria-label={`Today, with ${todos.length} ${todos.length === 1 ? "reminder" : "reminders"} on it`}>
      <path d={`M4 10H${W - 4}`} stroke="var(--color-edge)" strokeWidth="3" strokeLinecap="round" />
      <path d={`M4 10H${x(minutes)}`} stroke="var(--color-control)" strokeWidth="3" strokeLinecap="round" />
      {todos.map(({ todo, minutes: m }) => <circle key={todo.id} cx={x(m)} cy="10" r="4.5" fill="var(--color-ink)" stroke="var(--color-surface)" strokeWidth="2"><title>{todo.text}</title></circle>)}
      <path d={`M${x(minutes)} 2v16`} stroke="var(--color-accent)" strokeWidth="2" strokeLinecap="round" />
      {[6, 12, 18].map((h) => <text key={h} x={x(h * 60)} y="31" textAnchor="middle">{String(h).padStart(2, "0")}:00</text>)}
    </svg>
  );
}

function Load({ readings }: { readings: number[] }) {
  const W = 280, H = 62, x = (i: number) => (i / (READINGS - 1)) * W, y = (v: number) => H - 1 - (Math.min(100, v) / 100) * (H - 4);
  const from = READINGS - readings.length;
  return (
    <svg viewBox={`0 -12 ${W} ${H + 27}`} className="plot mt-1 mb-3 w-full" role="img" aria-label="Processor load over the last two minutes">
      <path d={`M0 ${y(100)}H${W}M0 ${y(50)}H${W}`} stroke="var(--color-line)" />
      <text x={W} y={y(100) - 4} textAnchor="end">100%</text>
      <path d={`M0 ${H - 0.5}H${W}`} stroke="var(--color-control)" />
      {readings.length > 1 && <path d={readings.map((v, i) => `${i ? "L" : "M"}${x(from + i).toFixed(1)} ${y(v).toFixed(1)}`).join("")} fill="none" stroke="var(--color-accent)" strokeWidth="2" strokeLinejoin="round" />}
      <text x="0" y={H + 12}>2 minutes ago</text><text x={W} y={H + 12} textAnchor="end">now</text>
    </svg>
  );
}

export interface HomeProps {
  state: CoreState;
  level: number;
  mic: Mic;
  config: Config;
  tasks: Task[];
  due: Todo[];
  captions: { owner: string; jarvis: string };
  /** What needs the owner, and the field to talk to him in. */
  composer: ReactNode;
  ask: (request: string) => void;
  go: (section: Section) => void;
}

/** What the owner sees first: him, what was last said, their day, and this PC. */
export function Home({ state, level, mic, config, tasks, due, captions, composer, ask, go }: HomeProps) {
  const [system, setSystem] = useState<Snapshot>();
  const [readings, setReadings] = useState<number[]>([]);
  const [todos, setTodos] = useState<Todo[]>([]);
  const clock = useClock(config.owner_timezone);
  const thread = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    const read = async () => {
      if (!document.hidden) {
        const next = await api.snapshot().catch(() => undefined);
        if (live && next) { setSystem(next); if (next.cpu_percent !== null) setReadings((r) => [...r, next.cpu_percent!].slice(-READINGS)); }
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
  const coming = today.filter(({ todo }) => todo.due_at! > clock.now).sort((a, b) => a.minutes - b.minutes);
  const tight = system?.drives.filter((d) => gb(d.free) < 10) ?? [];
  // The one thing worth knowing now, most pressing first.
  const news = late.length === 1 ? `“${late[0]!.text}” is late.` : late.length ? `${late.length} things are late.`
    : coming.length ? `${coming[0]!.todo.text} at ${clock.time(coming[0]!.todo.due_at!)}.`
    : tight.length ? `Only ${gb(tight[0]!.free)} GB left on drive ${letter(tight[0]!.name)}.` : "Nothing due today.";

  const talking = mic === "live" && !!(captions.owner || captions.jarvis);
  const turns = talking ? [] : tasks.filter((t) => t.origin === "owner" || t.origin === "live").filter((t) => t.result ?? t.error ?? t.progress).slice(0, 4).reverse();
  const newest = turns.at(-1);
  useLayoutEffect(() => { const el = thread.current, last = el?.lastElementChild as HTMLElement | null | undefined; if (el && last) el.scrollTop = Math.min(el.scrollHeight, last.offsetTop - el.offsetTop - 16); }, [newest?.id, newest?.updated_at, captions.jarvis]);
  const quiet = !turns.length && !talking;

  return (
    <main className="home">
      <div className="talkside" data-quiet={quiet}>
        <div className="him">
          <Character look={config.companion_look} size={quiet ? 260 : 148} state={state} level={level} />
          <h1>{news}</h1>
          <p role="status" data-testid="core-label">{look[state].label}</p>
        </div>
        {quiet ? <div className="ideas">{TRY.slice(0, 3).map((t) => <button key={t} className="btn" onClick={() => ask(t)}>{t}</button>)}</div> : (
          <div className="turns selectable" ref={thread}>
            {talking && <div data-testid="captions">{captions.owner && <p className="turn-you ml-auto w-fit">{captions.owner}</p>}<p className="turn-him">{captions.jarvis}</p></div>}
            {turns.map((t) => (
              <div key={t.id} className="flex flex-col" data-testid={t === newest ? "hud-turn" : undefined}>
                <p className="turn-you">{t.request}</p>
                <div className={`turn-him ${t.error ? "text-warn" : ""}`}>{t.result && isWritten(t) ? <Markdown text={t.result} /> : <p>{t.result || t.error || t.progress}</p>}</div>
              </div>
            ))}
          </div>
        )}
        <div>{composer}</div>
      </div>

      <aside className="rail" aria-label="Today and this PC">
        <section className="card" aria-label="Today">
          <time className="time block">{clock.time(clock.now)}</time>
          <h2 className="mt-2">{clock.show(clock.now, { weekday: "long", day: "numeric", month: "long" })}</h2>
          <DayLine minutes={clock.minutes(clock.now)} todos={today} />
          {(late.length > 0 || coming.length > 0) && (
            <ul className="list-day mt-3">
              {late.slice(0, 3).map((t) => <li key={t.id} data-late="true"><b>Late</b><span>{t.text}</span></li>)}
              {coming.slice(0, 5 - Math.min(3, late.length)).map(({ todo }) => <li key={todo.id}><time>{clock.time(todo.due_at!)}</time><span>{todo.text}</span></li>)}
            </ul>
          )}
          <button className="link mt-3 text-muted" onClick={() => go("Day")}>{todos.length ? `${todos.length} open ${todos.length === 1 ? "task" : "tasks"}` : "Your list is empty"}</button>
        </section>
        <section className="card" aria-label="This PC" data-testid="hud-system">
          <div className="flex justify-between"><h2>Processor</h2><p className="num">{system?.cpu_percent == null ? "–" : `${Math.round(system.cpu_percent)}%`}</p></div>
          <Load readings={readings} />
          {system && (
            <dl className="facts">
              <div><dt>Memory</dt><dd className={system.memory_used / system.memory_total > 0.9 ? "text-warn" : ""}>{(system.memory_used / 1024 ** 3).toFixed(1)} of {(system.memory_total / 1024 ** 3).toFixed(1)} GB</dd></div>
              {system.battery && <div><dt>Battery</dt><dd className={system.battery.percent < 25 && !system.battery.plugged_in ? "text-warn" : ""}>{system.battery.percent}%{system.battery.plugged_in && ", charging"}</dd></div>}
              {system.drives.slice(0, 4).map((d) => <div key={d.name}><dt>Drive {letter(d.name)}</dt><dd className={gb(d.free) < 10 ? "text-warn" : ""}>{gb(d.free)} GB free</dd></div>)}
              <div><dt>JARVIS himself</dt><dd>{Math.round(system.jarvis_memory / 1024 ** 2)} MB</dd></div>
            </dl>
          )}
        </section>
      </aside>
    </main>
  );
}
