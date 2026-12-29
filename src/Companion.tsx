import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Boot, type Config, type Recording, type Todo } from "./api.ts";
import { Approval, button } from "./Approval.tsx";
import { Character } from "./Character.tsx";
import { look } from "./Core.tsx";
import { Icon } from "./Icon.tsx";
import { JobCard } from "./JobCard.tsx";
import { drawingIn, Markdown, Sources, type Source } from "./Markdown.tsx";
import { Notch } from "./Notch.tsx";
import { copyable } from "./Panel.tsx";
import { applyLook } from "./power.ts";
import { hush } from "./speech.ts";
import { coreState, doing, isActive, isWritten, mergeTask, settledTodo, type Task } from "./state.ts";
import { useVoice } from "./voice.ts";

/** How long the companion stays after a short answer. */
const LINGER_MS = 7000;

/** JARVIS over other programs: a small core with his answers above it. The window is exactly as large as this. */
export function Companion() {
  const [boot, setBoot] = useState<Boot>();
  const [config, setConfig] = useState<Config>();
  const [hasKey, setHasKey] = useState(false);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [due, setDue] = useState<Todo[]>([]);
  const [recording, setRecording] = useState<Recording | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [typing, setTyping] = useState(false);
  const [text, setText] = useState("");
  const [size, setSize] = useState<"smaller" | "normal" | "bigger">("normal");
  const [kept, setKept] = useState(false);
  const [closed, setClosed] = useState(0);
  const [over, setOver] = useState(false);
  /** The hand window is open and shows the answers, so no panel is needed. */
  const [stage, setStage] = useState(false);
  /** The program he is working in right now, for a moment. */
  const [place, setPlace] = useState("");
  /** Google sees the window in use right now. */
  const [sight, setSight] = useState(false);
  const [now, setNow] = useState(Date.now);
  const [born] = useState(Date.now);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  /** Told to hide since the last typed request, so finishing that request must not bring him back. */
  const hidden = useRef(false);

  const accepted = useCallback((task: Task) => setTasks((list) => mergeTask(list, task)), []);
  const voice = useVoice({ config, tasks, canHear: boot?.can_hear ?? false, canWake: boot?.can_wake ?? false, hasKey, problem: setProblem, accepted });
  const { talk, say, send, tell, quiet, attempt, retryGoogle } = voice;
  const mode = config?.companion_size ?? "full";

  // The newest thing worth reading that was asked for since this window opened.
  const answer = tasks.find((t) => t.created_at >= born && t.id > closed && (t.origin === "owner" || (t.origin === "live" && t.tool !== "chat")) && isWritten(t) && (t.result || t.progress || (t.status === "FAILED" && t.error)));
  const readable = answer && config?.answer_mode !== "speak" ? answer : undefined;
  // Drawings get a panel of their own, and so does everything to read when he is too small to hold it.
  const floats = !!readable && ((mode !== "full" && mode !== "notch") || !!drawingIn(readable.result ?? readable.progress ?? ""));
  const opened = useRef(0);
  useEffect(() => {
    if (!readable || !floats || stage || opened.current === readable.id) return;
    opened.current = readable.id;
    const text = readable.result ?? readable.progress ?? "", title = text.match(/^\s*title:\s*(.+)$/m)?.[1] ?? text.match(/^#{1,3}\s+(.+)$/m)?.[1];
    void api.openPanel(readable.id, title ?? (readable.origin === "live" ? "Explained" : readable.request));
  }, [readable, floats, stage]);
  const show = floats ? undefined : readable;
  const words = show ? show.result ?? show.progress ?? `${show.error} ${show.recovery ?? ""}` : "";

  const ask = useRef(tell);
  ask.current = tell;
  useEffect(() => { if (!place) return; const timer = setTimeout(() => setPlace(""), 2600); return () => clearTimeout(timer); }, [place]);
  const panel = useRef((_: string) => {});
  panel.current = (what) => {
    if (what === "hide") { hush(); setTyping(false); setKept(false); setClosed(tasks[0]?.id ?? 0); hidden.current = !recording; if (!recording) void api.companionShow(false); }
    if (what === "close") { hush(); setKept(false); setClosed(tasks[0]?.id ?? 0); }
    if (what === "keep") setKept(true);
    if (what === "bigger") setSize((s) => (s === "smaller" ? "normal" : "bigger"));
    if (what === "smaller") setSize((s) => (s === "bigger" ? "normal" : "smaller"));
    if (what === "copy") {
      void navigator.clipboard.writeText(copyable(words)).catch(() => setProblem("Windows would not let me copy. Press Copy instead."));
    }
    if (what === "quiet") quiet();
    if (what === "hush") voice.silence();
  };

  useEffect(() => {
    const off = [
      listen<Task>("task", ({ payload }) => {
        setTasks((list) => mergeTask(list, payload).slice(0, 60));
        setDue((list) => (settledTodo(payload) === undefined ? list : list.filter((d) => d.id !== settledTodo(payload))));
      }),
      listen<Todo>("due", ({ payload }) => { setDue((list) => [...list.filter((t) => t.id !== payload.id), payload]); say(`Reminder. ${payload.text}`); }),
      listen<boolean>("talk", ({ payload }) => talk.current(payload)),
      listen<Config>("config", ({ payload }) => { setConfig(payload); retryGoogle(); }),
      listen<boolean>("key", ({ payload }) => { setHasKey(payload); retryGoogle(); }),
      listen<string>("panel", ({ payload }) => panel.current(payload)),
      listen<Recording | null>("recording", ({ payload }) => setRecording(payload)),
      listen<boolean>("companion", ({ payload }) => { setTyping(payload); if (payload) setTimeout(() => { input.current?.focus(); input.current?.select(); }, 60); }),
      listen<string>("problem", ({ payload }) => setProblem(payload)),
      listen("hush", () => hush()),
      listen<boolean>("stage", ({ payload }) => setStage(payload)),
      listen<boolean>("sight", ({ payload }) => setSight(payload)),
      listen<string>("ask", ({ payload }) => void ask.current(payload)),
      listen<string>("at", ({ payload }) => { if (payload) setPlace(payload); }),
    ];
    Promise.all(off).then(api.boot).then(
      (b) => { setBoot(b); setHasKey(b.has_google_key); setConfig(b.config); setRecording(b.recording); },
      (e) => setProblem(String(e)),
    );
    const keys = (e: KeyboardEvent) => { if (e.key === "Escape") { if (speechSynthesis.speaking) hush(); else panel.current("hide"); } };
    window.addEventListener("keydown", keys);
    return () => { off.forEach((p) => void p.then((stop) => stop())); window.removeEventListener("keydown", keys); };
  }, [quiet, retryGoogle, say, talk]);

  useEffect(() => { if (config) applyLook(config); }, [config]);

  // At the start, and when the owner switches it on.
  useEffect(() => { if (config?.companion_stays) void api.companionShow(true); }, [config?.companion_stays]);

  // The window follows the size of what is in it.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    // One at a time, and always ending with the newest size: two at once could finish in the wrong order.
    let going = false, again = false;
    const fit = async () => {
      if (going) { again = true; return; }
      going = true;
      do { again = false; await api.companionSize(Math.ceil(el.offsetWidth), Math.ceil(el.offsetHeight)).catch(() => {}); } while (again);
      going = false;
    };
    const watch = new ResizeObserver(() => void fit());
    watch.observe(el);
    return () => watch.disconnect();
  }, [boot]);

  // The recording's clock, only while there is one.
  useEffect(() => {
    if (!recording || recording.paused) return;
    const from = Date.now() - recording.seconds * 1000;
    const timer = setInterval(() => setRecording((r) => r && { ...r, seconds: (Date.now() - from) / 1000 }), 1000);
    return () => clearInterval(timer);
    // Restarts only when a recording starts, pauses or resumes, not on each tick.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording?.path, recording?.paused]);

  const paused = config?.automation_paused ?? false;
  const waiting = tasks.filter((t) => t.status === "AWAITING_APPROVAL");
  const active = tasks.filter(isActive);
  const job = active.find((t) => t.tool === "job.run");
  const state = coreState(tasks, paused, voice.sending, now, voice.speaking, voice.mic, !!recording);
  const lastDone = Math.max(0, ...tasks.map((t) => t.completed_at ?? 0));
  const busy = active.length > 0 || voice.mic !== "off" || voice.speaking || voice.sending;

  // Unless he is to stay, he goes away by himself when there is nothing left to see and the owner isn't pointing at him.
  const rest = config?.companion_stays === false && !busy && !typing && !show && !waiting.length && !due.length && !recording && !over && !kept && !problem;
  useEffect(() => {
    setNow(Date.now());
    // The light settles first, and what was just done or added goes later. Without a look at the clock then, it would stay.
    const settle = [4100, LINGER_MS + 1100].map((ms) => setTimeout(() => setNow(Date.now()), ms));
    const leave = rest ? setTimeout(() => void api.companionShow(false), LINGER_MS) : undefined;
    return () => { settle.forEach(clearTimeout); clearTimeout(leave); };
  }, [rest, lastDone]);

  // He stands still, and next to the mouse can be clicked, only while something waits for a click.
  const stays = typing || waiting.length > 0 || due.length > 0 || !!problem || voice.asking || mode === "notch";
  useEffect(() => { if (boot) void api.companionHold(stays); }, [boot, stays, mode]);

  // Something needs the owner: come up even if they had hidden him.
  const needs = waiting.length > 0 || due.length > 0;
  const wasBusy = useRef(false);
  useEffect(() => {
    if (needs || (show && !wasBusy.current)) void api.companionShow(true, typing);
    wasBusy.current = !!show;
    // Typing only matters at the moment it comes up.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [needs, show?.id]);

  if (!boot || !config) return <div ref={box} className="companion"><div className="pill">{problem ?? "Starting"}</div></div>;

  const recent = tasks.find((t) => t.created_at >= born && t.origin === "owner" && t.completed_at && now - t.completed_at < LINGER_MS + 1000 && !isWritten(t));
  const step = active.find((t) => t.origin !== "owner" && t !== job) ?? active.find((t) => t !== job) ?? active[0];
  const line = voice.asking ? "Press Allow, so I can hear you."
    : voice.mic === "live" && (voice.captions.jarvis || voice.captions.owner) ? voice.captions.jarvis || voice.captions.owner
    : step ? (step.origin === "owner" && isWritten(step) ? step.request : doing(step))
    : recent ? recent.result ?? recent.error ?? "" : "";
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
  const pressed = voice.mic === "listening" || voice.mic === "live" || voice.mic === "connecting";
  const small = (label: string, path: string, press: () => void, on = false) => (
    <button type="button" className="pill-button" aria-label={label} title={label} aria-pressed={on} onClick={press}>
      <svg viewBox="0 0 24 24" fill={on ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>
    </button>
  );

  const added = tasks.filter((t) => t.tool === "todo.add" && t.status === "COMPLETED" && t.created_at >= born && t.completed_at && now - t.completed_at < LINGER_MS + 1000);
  const cards = (
    <>
      {(waiting.length > 0 || due.length > 0 || problem) && (
        <div className="sheet space-y-2 p-2">
          {waiting.map((t) => <Approval key={t.id} task={t} tools={boot.tools} attempt={attempt} />)}
          {due.map((t) => (
            <div key={t.id} role="alert" className="flex items-center justify-between gap-4 p-3" data-testid="due">
              <p className="min-w-0 break-words"><span className="text-muted">Reminder:</span> {t.text}</p>
              <div className="flex shrink-0 gap-2">
                <button className={button} onClick={() => setDue((l) => l.filter((x) => x.id !== t.id))}>Dismiss</button>
                <button className={button} disabled={paused} onClick={() => void send(`done ${t.id}`).then((ok) => { if (ok) setDue((l) => l.filter((x) => x.id !== t.id)); })}>Done</button>
              </div>
            </div>
          ))}
          {problem && <div role="alert" className="flex items-start justify-between gap-3 p-2 text-warn"><p className="selectable">{problem}</p><button className="shrink-0 underline" onClick={() => setProblem(null)}>Dismiss</button></div>}
        </div>
      )}
      {job && mode !== "cursor" && <JobCard task={job} send={send} cancel={() => attempt(() => api.cancel(job.id))} />}
      {added.length > 0 && <Reminders version={added[0]!.id} zone={config.owner_timezone} />}
    </>
  );
  const typed = (
    <form className="min-w-0 flex-1" onSubmit={(e) => { e.preventDefault(); const request = text; if (!request.trim() || voice.sending) return; setText(""); hidden.current = false; void send(request).then((ok) => { if (ok) { setTyping(false); if (!hidden.current) void api.companionShow(true); } else setText((typed) => typed || request); }); }}>
      <input ref={input} aria-label="Ask JARVIS" value={text} maxLength={2000} disabled={paused} onChange={(e) => { hush(); setText(e.target.value); }}
        placeholder={paused ? "Paused" : "Ask or tell me anything"} className="selectable w-full bg-transparent py-1 outline-none placeholder:text-muted" />
    </form>
  );
  const recorder = recording && (
    <span className="flex shrink-0 items-center gap-2 font-mono text-xs" data-testid="recording">
      <span className="rec-dot" data-paused={recording.paused} />{clock(recording.seconds)}
      {/* Next to the mouse clicks go through him, so there is nothing to press. */}
      {mode !== "cursor" && small(recording.paused ? "Resume recording" : "Pause recording", recording.paused ? "M8 5l11 7-11 7Z" : "M8 5v14M16 5v14", () => void send(recording.paused ? "resume recording" : "pause recording"))}
      {mode !== "cursor" && small("Stop recording", "M6 6h12v12H6Z", () => void send("stop recording"))}
    </span>
  );
  /** What is open to the outside right now: the microphone, the screen, and whether anything goes to Google. */
  const cloud = voice.mic === "live" || sight || active.some((t) => t.data?.["by"] === "google" || (voice.google && t.tool === "chat"));
  const signs = (voice.mic === "live" || voice.mic === "listening" || sight || cloud || voice.waiting) && (
    <span className="signs" data-testid="signs">
      {(voice.mic === "live" || voice.mic === "listening") && <span data-on={!voice.muted}>{voice.muted ? "Mic muted" : "Mic on"}</span>}
      {voice.waiting && !cloud && <span data-ear title="The microphone is open for his name. Nothing leaves this PC.">Say &ldquo;Hey JARVIS&rdquo;</span>}
      {sight && <span data-on>Google sees this window</span>}
      {cloud && !sight && <span data-on>{voice.mic === "live" ? "Voice goes to Google" : "Asking Google"}</span>}
    </span>
  );
  const muteButton = voice.mic === "live" && small(voice.muted ? "Unmute the microphone" : "Mute the microphone", voice.muted ? "M9 5a3 3 0 0 1 6 0v5M15 14a3 3 0 0 1-6-1v-3M5 11a7 7 0 0 0 11 5M12 18v3M4 4l16 16" : "M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0ZM5 11a7 7 0 0 0 14 0M12 18v3", () => voice.mute(!voice.muted), voice.muted);
  const works = active.some((t) => !t.tool?.startsWith("record."));
  const stopButton = (works || voice.speaking) && small("Stop this", "M7 7h10v10H7Z", () => { voice.silence(); if (works) void attempt(() => api.stopNow()); });
  const talkButton = (
    <button type="button" className="talk" aria-label={voice.google || voice.mic === "live" ? (pressed ? "End conversation" : "Start talking") : "Hold to talk"} aria-pressed={pressed} disabled={paused || (!boot.can_hear && !voice.google)}
      title={voice.google ? "Press once and talk, press again to end" : "Hold, speak, let go"}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); talk.current(true); }} onPointerUp={() => talk.current(false)} onPointerCancel={() => talk.current(false)}>
      {/* Next to the mute button, a second microphone would say nothing about what this one does. */}
      {voice.mic === "live" ? <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M7 7l10 10M17 7L7 17" /></svg> : <Icon name="Talk" />}
    </button>
  );
  const character = (size: number) => <Character look={config.companion_look} size={size} state={state} level={voice.speaking && !voice.level ? 0.35 : voice.level} />;
  const label = place ? `Working in ${place}` : look[state].label;

  if (mode === "notch") {
    return (
      <Notch
        state={state} config={config} tasks={tasks} step={step} line={line} answer={show} words={words}
        phaseArgs={{ paused, speaking: voice.speaking, asking: voice.asking, waiting: waiting.length, mic: voice.mic, recording: !!recording, hasProblem: !!problem }}
        level={voice.speaking && !voice.level ? 0.35 : voice.level} captions={voice.captions} stopped={active.length === 0} muted={voice.muted}
        problems={problem} dueCount={due.length} recording={recording} cards={cards} typed={typed} typing={typing}
        talkButton={talkButton} stopButton={stopButton} muteButton={muteButton}
        onType={() => { setTyping(true); void api.companionShow(true, true).then(() => input.current?.focus()); }}
        onHide={() => panel.current("hide")}
        onOpen={() => void api.openDashboard()}
        onDismiss={() => setProblem(null)}
        onStop={() => { voice.silence(); if (works) void attempt(() => api.stopNow()); }}
      />
    );
  }

  if (mode !== "full") {
    // A bubble beside him instead of a bar: what he says, hears or does, and nothing when there is nothing.
    const said = voice.speaking && voice.spoken ? voice.spoken.slice(-150).replace(/^\S*\s/, voice.spoken.length > 150 ? "\u2026" : "$&") : line;
    const talks = typing || !!said || !!place || (busy && state !== "READY");
    return (
      <div ref={box} className="companion mini" data-mode={mode} data-size={size} data-busy={busy} data-rec={!!recording} data-testid="companion" onMouseEnter={() => setOver(true)} onMouseLeave={() => setOver(false)}>
        {cards}
        <div className="mini-row" data-tauri-drag-region={mode === "small" || undefined}>
          <div className="mini-self" data-tauri-drag-region={mode === "small" || undefined}>
            {character(mode === "small" ? 92 : 40)}
          </div>
          {(talks || recording) && (
            <div className="bubble" role="status">
              {typing ? typed : <>
                <p className="bubble-state" data-testid="companion-label">{label}</p>
                {mode === "small" && signs}
                {said && <p className="line-clamp-4" data-testid="companion-line">{said}</p>}
              </>}
              {recorder}
            </div>
          )}
        </div>
        {mode === "small" && over && (
          <div className="mini-tools">
            {talkButton}
            {stopButton}
            {muteButton}
            {!typing && small("Type", "M3 6h18v12H3ZM7 10h.01M11 10h.01M15 10h.01M8 14h8", () => { setTyping(true); void api.companionShow(true, true).then(() => input.current?.focus()); })}
            {small("Command center", "M4 5h7v6H4ZM13 5h7v14h-7ZM4 13h7v6H4Z", () => void api.openDashboard())}
            {small("Hide", "M5 9l7 7 7-7", () => panel.current("hide"))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div ref={box} className="companion" data-size={size} data-place={config.companion_place === "top" ? "top" : "bottom"} data-busy={busy} data-rec={!!recording} data-live={voice.mic === "live"} data-testid="companion"
      onMouseEnter={() => setOver(true)} onMouseLeave={() => setOver(false)}>
      {show && (
        <section className="sheet" aria-label="Answer" data-testid="answer">
          <header>
            <p className="min-w-0 flex-1 truncate text-muted">{show.origin === "live" ? "Written while talking" : show.request}</p>
            {small("Copy", "M9 9h11v11H9ZM5 15H4V4h11v1", () => panel.current("copy"))}
            {small("Smaller", "M5 12h14", () => panel.current("smaller"))}
            {small("Bigger", "M5 12h14M12 5v14", () => panel.current("bigger"))}
            {small(kept ? "Stop keeping it" : "Keep it here", "M9 3h6l-1 7 3 3H7l3-3-1-7ZM12 13v8", () => setKept((k) => !k), kept)}
            {small("Close", "M6 6l12 12M18 6L6 18", () => panel.current("close"))}
          </header>
          <div className="sheet-body">
            <Markdown text={words} />
            <Sources list={show.data?.["sources"] as Source[] | undefined} />
            {show.completed_at !== null && <p className="mt-3 text-xs text-muted">{show.evidence}</p>}
          </div>
        </section>
      )}
      {cards}
      <div className="pill" data-tauri-drag-region>
        {character(42)}
        {typing ? <div className="min-w-0 flex-1">{typed}{(works || cloud) && <p className="truncate text-xs text-muted" data-testid="companion-line">{works && step ? doing(step) : label}</p>}</div> : (
          <div className="min-w-0 flex-1 leading-tight" data-tauri-drag-region>
            <p role="status" data-testid="companion-label" data-tauri-drag-region>{label}</p>
            {signs}
            {line && <p className="line-clamp-2 text-xs text-muted" data-testid="companion-line" data-tauri-drag-region>{line}</p>}
          </div>
        )}
        {recorder}
        {stopButton}
        {muteButton}
        {talkButton}
        {!typing && small("Type", "M3 6h18v12H3ZM7 10h.01M11 10h.01M15 10h.01M8 14h8", () => { setTyping(true); void api.companionShow(true, true).then(() => input.current?.focus()); })}
        {small("Command center", "M4 5h7v6H4ZM13 5h7v14h-7ZM4 13h7v6H4Z", () => void api.openDashboard())}
        {small("Hide", "M5 9l7 7 7-7", () => panel.current("hide"))}
      </div>
    </div>
  );
}

/** What is on the list now, shown for a moment after something was added to it. */
function Reminders({ version, zone }: { version: number; zone: string }) {
  const [list, setList] = useState<Todo[]>([]);
  useEffect(() => { api.todos().then((all) => setList(all.filter((t) => !t.done_at).slice(0, 7)), () => {}); }, [version]);
  if (!list.length) return null;
  const day = (ms: number) => new Date(ms).toLocaleDateString("en-GB", { timeZone: zone }), today = day(Date.now());
  const when = (ms: number) => new Date(ms).toLocaleString("en-GB", { timeZone: zone, hour: "2-digit", minute: "2-digit", ...(day(ms) === today ? {} : { weekday: "short", day: "numeric", month: "short" }) });
  const groups: [string, Todo[]][] = [["Today", list.filter((t) => t.due_at && day(t.due_at) === today)], ["Later", list.filter((t) => !t.due_at || day(t.due_at) !== today)]];
  return (
    <section className="job" aria-label="Your list" data-testid="reminders">
      {groups.filter(([, l]) => l.length).map(([name, l]) => (
        <div key={name}>
          <p className="text-accent">{name}</p>
          <ol>{l.map((t) => <li key={t.id} data-state="later"><svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="4" /></svg><span>{t.text}</span>{t.due_at && <time className="ml-auto shrink-0 text-muted">{when(t.due_at)}</time>}</li>)}</ol>
        </div>
      ))}
    </section>
  );
}
