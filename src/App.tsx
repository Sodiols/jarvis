import { emit, listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type Boot, type Config, type Memory, type Recording, type Todo, type Tool } from "./api.ts";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Core } from "./Core.tsx";
import { Home } from "./Home.tsx";
import { Icon } from "./Icon.tsx";
import { HandsPage } from "./HandsPage.tsx";
import { KnowledgePage } from "./KnowledgePage.tsx";
import { applyLook } from "./power.ts";
import { SETTINGS, Settings, YOURS, keysText, type Section } from "./Settings.tsx";
import { Approval, button, primary, type Attempt } from "./Approval.tsx";
import { Markdown, Sources, type Source } from "./Markdown.tsx";
import { AFTERGLOW_MS, coreState, isActive, isWritten, mergeTask, settledTodo, type Status, type Task } from "./state.ts";
import { SILENT, type VoiceState } from "./voice.ts";

/** The voice lives in the companion, so stopping it means asking there. */
const hush = () => void emit("hush");

export function App() {
  const [boot, setBoot] = useState<Boot>();
  const [fatal, setFatal] = useState<string>();
  const [config, setConfig] = useState<Config>();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [view, setView] = useState<Section | "Home">("Home");
  const [text, setText] = useState("");
  const [sending, setSending] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now());
  const [due, setDue] = useState<Todo[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const [voice, setVoice] = useState<VoiceState>(SILENT);
  const [recording, setRecording] = useState<Recording | null>(null);
  const { mic, level, speaking, captions } = voice;

  const refresh = useCallback(() => api.tasks().then(setTasks, (e) => setProblem(String(e))), []);

  useEffect(() => {
    const off = [
      listen<Task>("task", ({ payload }) => {
        setTasks((list) => mergeTask(list, payload));
        setDue((list) => (settledTodo(payload) === undefined ? list : list.filter((d) => d.id !== settledTodo(payload))));
        if (payload.tool === "history.clear" && payload.status === "COMPLETED") void refresh();
        if (payload.tool === "memory.forget" && payload.status === "COMPLETED") void refresh();
      }),
      listen<Todo>("due", ({ payload }) => {
        setDue((list) => [...list.filter((t) => t.id !== payload.id), payload]);
      }),
      listen<VoiceState>("voice", ({ payload }) => setVoice(payload)),
      listen<Recording | null>("recording", ({ payload }) => setRecording(payload)),
      listen("focus", () => { input.current?.focus(); input.current?.select(); }),
      listen<Config>("config", ({ payload }) => setConfig(payload)),
      listen<string>("problem", ({ payload }) => setProblem(payload)),
    ];
    // Load only after listening, so nothing that happens in between is missed.
    Promise.all(off).then(api.boot).then(
      (b) => { setBoot(b); setHasKey(b.has_google_key); setConfig(b.config); setTasks(b.tasks); setProblem(b.warning); setRecording(b.recording); void emit("voice-ask"); },
      (e) => setFatal(String(e)),
    );
    const hidden = () => { document.documentElement.dataset.hidden = String(document.hidden); };
    const keys = (e: KeyboardEvent) => {
      if (e.key === "Escape") hush();
      if (e.ctrlKey && e.key === "k") { e.preventDefault(); input.current?.focus(); input.current?.select(); }
    };
    document.addEventListener("visibilitychange", hidden);
    window.addEventListener("keydown", keys);
    return () => {
      off.forEach((p) => void p.then((stop) => stop()));
      document.removeEventListener("visibilitychange", hidden);
      window.removeEventListener("keydown", keys);
    };
  }, [refresh]);

  useEffect(() => { if (config) applyLook(config); }, [config]);
  // The first time, the first steps come before anything else.
  const fresh = config?.set_up === false && !tasks.length;
  useEffect(() => { if (fresh) setView("Start"); }, [fresh]);

  // One timer per finished task, to let the core settle back to Ready.
  const lastDone = Math.max(0, ...tasks.map((t) => t.completed_at ?? 0));
  useEffect(() => {
    setNow(Date.now());
    const id = setTimeout(() => setNow(Date.now()), AFTERGLOW_MS + 50);
    return () => clearTimeout(id);
  }, [lastDone]);

  const attempt = useCallback(async (work: () => Promise<unknown>) => {
    setProblem(null);
    try { await work(); return true; } catch (e) { setProblem(String(e)); return false; }
  }, []);

  const send = useCallback(async (request: string) => {
    setSending(true);
    const ok = await attempt(async () => {
      hush();
      const task = await api.submit(request);
      if (task) setTasks((list) => mergeTask(list, task));
    });
    setSending(false);
    return ok;
  }, [attempt]);

  const [hasKey, setHasKey] = useState(false);
  const google = hasKey && !voice.googleDown && (config?.cloud_processing_enabled ?? false);
  const talk = (down: boolean) => void emit("talk", down);

  const chooseProjects = useCallback(async () => {
    let chosen: Config | null = null;
    await attempt(async () => { chosen = await api.addProjectFolder(); if (chosen) setConfig(chosen); });
    return chosen as Config | null;
  }, [attempt]);

  if (fatal) {
    return (
      <main className="grid h-full place-items-center p-10">
        <div className="max-w-lg space-y-3">
          <h1 className="text-xl">JARVIS can't start</h1>
          <p className="selectable text-muted">{fatal}</p>
          <p className="text-muted">Nothing was changed. Close other programs that may be using the file, then open JARVIS again.</p>
        </div>
      </main>
    );
  }
  if (!boot || !config) return null;

  const paused = config.automation_paused;
  const waiting = tasks.filter((t) => t.status === "AWAITING_APPROVAL");
  const active = tasks.filter(isActive);

  const state = coreState(tasks, paused, sending || voice.sending, now, speaking, mic, !!recording);
  const pressed = mic === "listening" || mic === "live" || mic === "connecting";
  const talkLabel = google || mic === "live" ? (pressed ? "End conversation" : "Start talking") : "Hold to talk";
  const hint = !boot.can_hear && !google ? "Speech is not set up. You can type instead."
    : google ? (pressed ? "Just speak. Press to end." : `Press once and just talk. Or press ${keysText(config.key_talk)}.`)
    : `Hold, speak, let go. Or hold ${keysText(config.key_talk)}.`;
  const stop = () => void attempt(() => api.setPaused(!paused));
  const talkButton = (
    <button
      type="button"
      className="talk"
      aria-label={talkLabel}
      aria-pressed={pressed}
      title={hint}
      disabled={paused || (!boot.can_hear && !google)}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); talk(true); }}
      onPointerUp={() => talk(false)}
      onPointerCancel={() => talk(false)}
      onKeyDown={(e) => { if (e.key === " " && !e.repeat) { e.preventDefault(); talk(true); } }}
      onKeyUp={(e) => { if (e.key === " ") { e.preventDefault(); talk(false); } }}
      onBlur={() => { if (mic === "listening") talk(false); }}
    >
      <Icon name="Talk" />
    </button>
  );
  const composer = (
    <>
      <div className="notices">
        {due.map((t) => (
          <div key={t.id} role="alert" className="flex items-center justify-between gap-4 px-4 py-3" data-testid="due">
            <p className="min-w-0 break-words"><span className="text-muted">Reminder:</span> {t.text}</p>
            <div className="flex shrink-0 gap-2">
              <button className={button} onClick={() => setDue((list) => list.filter((x) => x.id !== t.id))}>Dismiss</button>
              <button className={primary} disabled={paused} onClick={() => void send(`done ${t.id}`).then((ok) => { if (ok) setDue((list) => list.filter((x) => x.id !== t.id)); })}>Done</button>
            </div>
          </div>
        ))}
        {waiting.map((t) => <Approval key={t.id} task={t} tools={boot.tools} attempt={attempt} />)}
        {active.map((t) => (
          <div key={t.id} className="flex items-center justify-between gap-4 py-2 pr-2 pl-4" data-testid="active">
            <p className="num truncate">{t.request} {t.progress && <span className="text-muted">{t.progress}</span>}</p>
            <button className={button} onClick={() => void attempt(() => api.cancel(t.id))}>Cancel</button>
          </div>
        ))}
        {problem && (
          <div role="alert" className="flex items-start justify-between gap-4 px-4 py-3 text-warn">
            <p className="selectable">{problem}</p>
            <button className="link shrink-0" onClick={() => setProblem(null)}>Dismiss</button>
          </div>
        )}
      </div>
      <div className="composer">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            const request = text;
            if (!request.trim() || sending) return;
            void send(request).then((ok) => { if (ok) { setText((typed) => (typed === request ? "" : typed)); if (!["Home", "Memory", "Day"].includes(view)) setView("History"); } });
          }}
        >
          <input
            ref={input}
            autoFocus
            aria-label="Ask JARVIS"
            value={text}
            maxLength={2000}
            disabled={paused}
            onChange={(e) => { hush(); setText(e.target.value); }}
            placeholder={paused ? "Paused. Resume to continue." : `What do you need, ${config.owner_name}?`}
          />
          {text.trim() && <button className={primary} disabled={paused || sending}>Send</button>}
        </form>
        {talkButton}
      </div>
    </>
  );

  const save = (change: Partial<Config>) => attempt(async () => { const next = await api.changeConfig(change); setConfig(next); void emit("config", next); });
  const setKey = (key: string | null) => attempt(async () => { const next = await api.setGoogleKey(key); setConfig(next); setHasKey(key !== null); void emit("config", next); void emit("key", key !== null); });
  const page = getCurrentWindow();
  const inSettings = (SETTINGS as readonly string[]).includes(view);
  const place = (v: Section | "Home", sub = false) => (
    <button key={v} className={sub ? "sub" : ""} aria-current={v === view ? "page" : undefined} onClick={() => setView(v)}>{!sub && <Icon name={v} />}{v}</button>
  );
  return (
    <div className="shell">
      <aside className="side">
        <div className="brand" data-tauri-drag-region>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M20.5 9.2A9 9 0 1 1 14.8 3.4" /><circle cx="12" cy="12" r="2.6" fill="currentColor" stroke="none" /></svg>
          <span data-tauri-drag-region>JARVIS</span>
        </div>
        <nav aria-label="Sections">
          {place("Home")}
          {YOURS.map((v) => place(v))}
          <hr />
          <button aria-expanded={inSettings} onClick={() => setView(inSettings ? "Home" : config.set_up ? "You" : "Start")}><Icon name="Settings" />Settings</button>
          {inSettings && SETTINGS.map((v) => place(v, true))}
        </nav>
        <div className="side-foot">
          <p data-on={mic === "listening" || mic === "live"}>{mic === "listening" || mic === "live" ? "Microphone on" : "Microphone off"}</p>
          <p data-on={mic === "live"} data-testid="where">{mic === "live" ? "Your voice is going to Google" : google ? "Thinking with Google" : "Thinking on this PC"}</p>
          <button className={paused ? primary : button} onClick={stop}>{paused ? "Resume" : "Stop everything"}</button>
        </div>
      </aside>
      <div className="stage">
        <header className="bar" data-tauri-drag-region>
          {([["Minimise", "M5 12h14", () => page.minimize()], ["Maximise", "M6 6h12v12H6Z", () => page.toggleMaximize()], ["Hide to tray", "M6 6l12 12M18 6L6 18", () => page.close()]] as const).map(([label, path, press]) => (
            <button key={label} aria-label={label} title={label} onClick={() => void press()}>
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true"><path d={path} /></svg>
            </button>
          ))}
        </header>
        {view === "Home" ? (
          <Home
            state={state} level={level} mic={mic} config={config} tasks={tasks} due={due} captions={captions} go={setView} ask={(request) => void send(request)}
            composer={<>{composer}<p className="under">{hint}{!hasKey && <> <button className="link" onClick={() => setView("AI")}>Add a natural voice</button></>}</p></>}
          />
        ) : (
          <div className="page">
            {/* The key makes each section start at its own top. */}
            <main key={view}>
              <div>
                <Settings
                  section={view} go={setView} boot={boot} config={config} tasks={tasks} hasKey={hasKey} setKey={setKey} save={save}
                  chooseProjects={() => void chooseProjects()} clearHistory={() => void send("clear history")} ask={(request) => void send(request)}
                  pages={{
                    Knowledge: <KnowledgePage config={config} attempt={attempt} setConfig={setConfig} />,
                    Hands: <HandsPage config={config} save={save} />,
                    Permissions: <Permissions tools={boot.tools} mode={config.autonomy_mode} />,
                    Memory: <Memories tasks={tasks} config={config} send={send} paused={paused} />,
                    Day: <Todos tasks={tasks} config={config} due={due} send={send} paused={paused} />,
                    History: <Activity tasks={tasks} config={config} tools={boot.tools} attempt={attempt} choose={chooseProjects} send={send} paused={paused} pick={(example) => { setText(example); input.current?.focus(); }} />,
                  }}
                />
              </div>
            </main>
            <footer className="flex items-center gap-4">
              <Core state={state} level={level} />
              <div className="min-w-0 flex-1">{composer}</div>
            </footer>
          </div>
        )}
      </div>
    </div>
  );
}

function Todos({ tasks, config, due, send, paused }: { tasks: Task[]; config: Config; due: Todo[]; send: (r: string) => Promise<boolean>; paused: boolean }) {
  const clock = useClock(config.owner_timezone);
  const [list, setList] = useState<Todo[]>();
  const [error, setError] = useState<string>();
  const version = tasks.find((t) => t.tool?.startsWith("todo.") && t.completed_at)?.updated_at;
  useEffect(() => {
    api.todos().then((l) => { setList(l); setError(undefined); }, (e) => setError(String(e)));
  }, [version, due]);
  if (error) return <p role="alert" className="text-bad">{error}</p>;
  if (!list) return null;
  if (!list.length) return <p className="text-muted">Nothing to do. Try "remind me at 6 pm to upload" or "add task edit the intro".</p>;
  return (
    <ul className="sheet-list">
      {list.map((t) => (
        <li key={t.id} className="flex items-start justify-between gap-4 py-3" data-testid="todo">
          <div className="min-w-0">
            <p className={`selectable break-words ${t.done_at ? "text-muted line-through" : ""}`}>{t.text}</p>
            <p className="text-xs text-muted">
              Task {t.id}{t.done_at ? `, finished ${clock(t.done_at)}` : t.due_at && <>, <span className={t.due_at <= Date.now() ? "text-warn" : ""}>{t.due_at <= Date.now() ? "was due" : "due"} {clock(t.due_at)}</span></>}
            </p>
          </div>
          <div className="flex shrink-0 gap-2">
            <button className={button} disabled={paused} aria-label={`${t.done_at ? "Reopen" : "Finish"} task ${t.id}`} onClick={() => void send(`${t.done_at ? "reopen" : "done"} ${t.id}`)}>{t.done_at ? "Reopen" : "Done"}</button>
            <button className={button} disabled={paused} aria-label={`Delete task ${t.id}`} onClick={() => void send(`delete task ${t.id}`)}>Delete</button>
          </div>
        </li>
      ))}
    </ul>
  );
}

const statusText: Record<Status, [string, string]> = {
  AWAITING_APPROVAL: ["Needs your answer", "text-warn"],
  RUNNING: ["Working", "text-accent"],
  VERIFYING: ["Checking", "text-accent"],
  COMPLETED: ["Done", "text-muted"],
  UNVERIFIED: ["Not confirmed", "text-warn"],
  PARTIAL: ["Partly done", "text-warn"],
  FAILED: ["Failed", "text-bad"],
  CANCELLED: ["Cancelled", "text-muted"],
  BLOCKED: ["Can't do", "text-warn"],
};

function useClock(zone: string) {
  return useMemo(() => {
    const make = (timeZone?: string) =>
      new Intl.DateTimeFormat("en-GB", { timeZone, day: "numeric", month: "short", hour: "2-digit", minute: "2-digit", second: "2-digit" });
    let f: Intl.DateTimeFormat;
    try { f = make(zone); } catch { f = make(); }
    return (ms: number | null) => (ms ? f.format(ms) : "not yet");
  }, [zone]);
}

/** What came of a request: the reply, plus anything to read or press. */
function Answer({ task: t, version, attempt, choose, send, paused }: { task: Task; version: number; attempt: Attempt; choose: () => Promise<Config | null>; send: (r: string) => Promise<boolean>; paused: boolean }) {
  const paths = t.tool === "files.search" ? (t.data?.["paths"] as string[] | undefined) : undefined;
  return (
    <>
      {t.result && isWritten(t) ? <div className="mt-1"><Markdown text={t.result} /></div>
        : (t.result ?? t.error ?? t.progress) && <p className="selectable mt-0.5 break-words">{t.result ?? t.error ?? t.progress}</p>}
      <Sources list={t.data?.["sources"] as Source[] | undefined} />
      {t.recovery && <p className="selectable text-muted">{t.recovery}</p>}
      {paths && paths.length > 0 && (
        <ul className="selectable mt-1 font-mono text-xs leading-5 text-muted">{paths.map((p) => <li key={p} className="break-all">{p}</li>)}</ul>
      )}
      {t.tool?.startsWith("project.") && t.status === "FAILED" && (
        <button className={`${primary} mt-2`} disabled={paused} onClick={() => void choose().then((c) => { if (c) void send(t.request); })}>Choose project folder</button>
      )}
      {t.tool?.startsWith("project.") && t.data && <ProjectData data={t.data as unknown as ProjectFacts} send={send} paused={paused} attempt={attempt} />}
      {t.tool === "memory.search" && t.status === "COMPLETED" && <Recalled query={String(t.args["query"] ?? "")} version={version} attempt={attempt} />}
    </>
  );
}

function Activity({ tasks, config, tools, attempt, choose, send, paused, pick }: { choose: () => Promise<Config | null>; tasks: Task[]; config: Config; tools: Tool[]; attempt: Attempt; send: (r: string) => Promise<boolean>; paused: boolean; pick: (example: string) => void }) {
  const clock = useClock(config.owner_timezone);
  if (!tasks.length) {
    return (
      <div className="max-w-xl">
        <p className="mb-3 text-muted">Nothing yet. Pick a request to start with:</p>
        <ul>
          {tools.filter((t) => t.risk !== "destructive").map((t) => (
            <li key={t.name}>
              <button className="w-full rounded-xl px-3 py-2 text-left hover:bg-surface" onClick={() => pick(t.example)}>
                {t.example} <span className="block text-muted">{t.description}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
    );
  }
  return (
    <ol className="sheet-list">
      {tasks.map((t) => {
        const [label, color] = statusText[t.status];
        return (
          <li key={t.id} className="py-3" data-testid="task" data-status={t.status}>
            <div className="flex items-baseline justify-between gap-4">
              <p className="selectable min-w-0 font-semibold break-words">{t.request}</p>
              <span className={`num shrink-0 text-xs ${color}`}>{label}{t.completed_at ? <span className="text-muted">, {clock(t.completed_at).replace(/:\d\d$/, "")}</span> : null}</span>
            </div>
            <Answer task={t} version={tasks[0]!.updated_at} attempt={attempt} choose={choose} send={send} paused={paused} />
            <details className="mt-1 text-xs text-muted">
              <summary className="cursor-pointer hover:text-ink">Details</summary>
              <dl className="selectable mt-2 grid grid-cols-[6rem_1fr] gap-x-3 gap-y-1">
                <dt>Checked</dt><dd>{t.evidence ?? "Not verified"}</dd>
                <dt>Action</dt><dd className="font-mono">{t.tool ?? "none"} #{t.id}</dd>
                <dt>Asked</dt><dd>{clock(t.created_at)}</dd>
                <dt>Started</dt><dd>{clock(t.started_at)}</dd>
                <dt>Finished</dt><dd>{clock(t.completed_at)}</dd>
              </dl>
            </details>
          </li>
        );
      })}
    </ol>
  );
}

interface ProjectFacts {
  projects?: { name: string; path: string; summary: string }[];
  changed?: string[];
  commits?: string[];
  document?: string;
  path?: string;
}

function ProjectData({ data, send, paused, attempt }: { data: ProjectFacts; send: (r: string) => Promise<boolean>; paused: boolean; attempt: Attempt }) {
  const [copied, setCopied] = useState(false);
  const mono = "selectable mt-1 font-mono text-xs leading-5 text-muted break-all";
  if (data.document) {
    return (
      <div className="mt-1">
        <p className="selectable break-all text-xs text-muted">{data.path}</p>
        <div className="mt-2 flex items-center gap-3">
          <button className={primary} onClick={() => void attempt(() => navigator.clipboard.writeText(data.document!)).then(setCopied)}>Copy handover</button>
          {copied && <p role="status" className="text-ok">Copied</p>}
        </div>
        <details className="mt-2 text-xs text-muted">
          <summary className="cursor-pointer hover:text-ink">Read it</summary>
          <pre className="selectable mt-2 font-mono leading-5 whitespace-pre-wrap">{data.document}</pre>
        </details>
      </div>
    );
  }
  return (
    <>
      <ul>
        {data.projects?.map((p) => (
          <li key={p.path} className="flex items-center justify-between gap-4 py-1.5" data-testid="project">
            <div className="min-w-0"><p className="selectable break-words">{p.summary}</p><p className="selectable break-all text-xs text-muted">{p.path}</p></div>
            <div className="flex shrink-0 gap-2">
              <button className={button} disabled={paused} aria-label={`Status of ${p.name}`} onClick={() => void send(`status of ${p.name}`)}>Status</button>
              <button className={button} disabled={paused} aria-label={`Handover for ${p.name}`} onClick={() => void send(`handover for ${p.name}`)}>Handover</button>
            </div>
          </li>
        ))}
      </ul>
      {!!data.changed?.length && <ul className={mono}>{data.changed.slice(0, 30).map((c) => <li key={c}>{c}</li>)}{data.changed.length > 30 && <li>and {data.changed.length - 30} more</li>}</ul>}
      {!!data.commits?.length && <ul className={mono}>{data.commits.map((c) => <li key={c}>{c}</li>)}</ul>}
    </>
  );
}

function Recalled({ query, version, attempt }: { query: string; version: number; attempt: Attempt }) {
  const [found, setFound] = useState<Memory[]>([]);
  useEffect(() => { void attempt(async () => setFound(await api.memories(query))); }, [query, version, attempt]);
  return <ul className="selectable mt-1 space-y-0.5">{found.slice(0, 10).map((m) => <li key={m.id}><span className="num text-xs text-muted">{m.id}</span> {m.content}</li>)}</ul>;
}

function Memories({ tasks, config, send, paused }: { tasks: Task[]; config: Config; send: (r: string) => Promise<boolean>; paused: boolean }) {
  const clock = useClock(config.owner_timezone);
  const [query, setQuery] = useState("");
  const [list, setList] = useState<Memory[]>();
  const [error, setError] = useState<string>();
  const version = tasks.find((t) => t.tool?.startsWith("memory.") && t.completed_at)?.updated_at;
  useEffect(() => {
    let current = true;
    api.memories(query).then(
      (m) => { if (current) { setList(m); setError(undefined); } },
      (e) => { if (current) setError(String(e)); },
    );
    return () => { current = false; };
  }, [query, version]);
  return (
    <>
      <input className="field" aria-label="Search memory" placeholder="Search memory" value={query} onChange={(e) => setQuery(e.target.value)} />
      {error && <p role="alert" className="mt-4 text-bad">{error}</p>}
      {list?.length === 0 && <p className="mt-4 text-muted">{query ? "Nothing matches." : 'Nothing saved yet. Start a request with "remember that".'}</p>}
      <ul className={list?.length ? "sheet-list mt-4" : ""}>
        {list?.map((m) => (
          <li key={m.id} className="flex items-start justify-between gap-4 py-3" data-testid="memory">
            <div className="min-w-0">
              <p className="selectable break-words">{m.content}</p>
              <p className="text-xs text-muted">Memory {m.id}, told by you, {clock(m.created_at)}</p>
            </div>
            <button className={button} disabled={paused} aria-label={`Forget memory ${m.id}`} onClick={() => void send(`forget ${m.id}`)}>Forget</button>
          </li>
        ))}
      </ul>
    </>
  );
}

function Permissions({ tools, mode }: { tools: Tool[]; mode: Config["autonomy_mode"] }) {
  const rule = (t: Tool) =>
    t.risk === "destructive" || (t.risk === "low_risk" && mode === "observer") ? "Asks you first" : "Allowed when you ask";
  return (
    <>
      <p className="mb-4 max-w-3xl text-muted">This is everything JARVIS can do. In other programs he clicks, scrolls and types what you ask for, and asks only before deleting, paying, or sending something you didn't tell him to send. It can open apps from your Start menu, but has no way to run scripts, shell commands or programs from a path.</p>
      <ul className="sheet-list">
        {tools.map((t) => (
          <li key={t.name} className="py-3">
            <div className="flex justify-between gap-4"><p>{t.description}</p><span className={`shrink-0 text-xs ${rule(t) === "Asks you first" ? "text-warn" : "text-muted"}`}>{rule(t)}</span></div>
            <details className="text-xs text-muted">
              <summary className="cursor-pointer hover:text-ink">Details</summary>
              <dl className="mt-2 grid grid-cols-[6rem_1fr] gap-x-3 gap-y-1">
                <dt>Say</dt><dd>{t.example}</dd>
                <dt>Changes</dt><dd>{t.side_effects}</dd>
                <dt>Checks</dt><dd>{t.verification}</dd>
                <dt>Cancel</dt><dd>{t.cancellation}</dd>
                <dt>Undo</dt><dd>{t.rollback}</dd>
                <dt>Time limit</dt><dd>{t.timeout_seconds} seconds</dd>
              </dl>
            </details>
          </li>
        ))}
      </ul>
    </>
  );
}
