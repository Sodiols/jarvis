import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Boot, type Config, type Recording, type Todo } from "./api.ts";
import { Approval, button } from "./Approval.tsx";
import { look } from "./Core.tsx";
import { Icon } from "./Hud.tsx";
import { Link, Markdown } from "./Markdown.tsx";
import { hush } from "./speech.ts";
import { coreState, isActive, isWritten, mergeTask, settledTodo, type Task } from "./state.ts";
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
  const [now, setNow] = useState(Date.now);
  const [born] = useState(Date.now);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  /** Told to hide since the last typed request, so finishing that request must not bring him back. */
  const hidden = useRef(false);

  const accepted = useCallback((task: Task) => setTasks((list) => mergeTask(list, task)), []);
  const voice = useVoice({ config, tasks, canHear: boot?.can_hear ?? false, hasKey, problem: setProblem, accepted });
  const { talk, say, send, quiet, attempt, retryGoogle } = voice;

  // The newest thing worth reading that was asked for since this window opened.
  const answer = tasks.find((t) => t.created_at >= born && t.id > closed && (t.origin === "owner" || (t.origin === "live" && t.tool !== "chat")) && isWritten(t) && (t.result || t.progress || (t.status === "FAILED" && t.error)));
  const show = answer && config?.answer_mode !== "speak" ? answer : undefined;
  const words = show ? show.result ?? show.progress ?? `${show.error} ${show.recovery ?? ""}` : "";

  const panel = useRef((_: string) => {});
  panel.current = (what) => {
    if (what === "hide") { hush(); setTyping(false); setKept(false); setClosed(tasks[0]?.id ?? 0); hidden.current = !recording; if (!recording) void api.companionShow(false); }
    if (what === "close") { hush(); setKept(false); setClosed(tasks[0]?.id ?? 0); }
    if (what === "keep") setKept(true);
    if (what === "bigger") setSize((s) => (s === "smaller" ? "normal" : "bigger"));
    if (what === "smaller") setSize((s) => (s === "bigger" ? "normal" : "smaller"));
    if (what === "copy") {
      // "Copy that code" means the code when there is some.
      const code = words.match(/```[^\n]*\n([\s\S]*?)```/)?.[1];
      void navigator.clipboard.writeText(code ?? words).catch(() => setProblem("Windows would not let me copy. Press Copy instead."));
    }
    if (what === "quiet") quiet();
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
    ];
    Promise.all(off).then(api.boot).then(
      (b) => { setBoot(b); setHasKey(b.has_google_key); setConfig(b.config); setRecording(b.recording); },
      (e) => setProblem(String(e)),
    );
    const keys = (e: KeyboardEvent) => { if (e.key === "Escape") { if (speechSynthesis.speaking) hush(); else panel.current("hide"); } };
    window.addEventListener("keydown", keys);
    return () => { off.forEach((p) => void p.then((stop) => stop())); window.removeEventListener("keydown", keys); };
  }, [quiet, retryGoogle, say, talk]);

  useEffect(() => { if (config) document.documentElement.dataset.motion = config.animation; }, [config]);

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
  const state = coreState(tasks, paused, voice.sending, now, voice.speaking, voice.mic, !!recording);
  const lastDone = Math.max(0, ...tasks.map((t) => t.completed_at ?? 0));
  const busy = active.length > 0 || voice.mic !== "off" || voice.speaking || voice.sending;

  // Unless he is to stay, he goes away by himself when there is nothing left to see and the owner isn't pointing at him.
  const rest = config?.companion_stays === false && !busy && !typing && !show && !waiting.length && !due.length && !recording && !over && !kept && !problem;
  useEffect(() => {
    setNow(Date.now());
    const settle = setTimeout(() => setNow(Date.now()), 4100);
    const leave = rest ? setTimeout(() => void api.companionShow(false), LINGER_MS) : undefined;
    return () => { clearTimeout(settle); clearTimeout(leave); };
  }, [rest, lastDone]);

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
  const step = active.find((t) => t.origin !== "owner") ?? active[0];
  const line = voice.mic === "live" && (voice.captions.jarvis || voice.captions.owner) ? voice.captions.jarvis || voice.captions.owner
    : step ? (step.origin === "owner" && isWritten(step) ? step.request : step.progress ?? step.request)
    : recent ? recent.result ?? recent.error ?? "" : "";
  const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
  const sources = ((show?.data?.["sources"] as { title: string; url: string }[] | undefined) ?? []).filter((s, i, all) => all.findIndex((o) => o.url === s.url) === i).slice(0, 8);
  const pressed = voice.mic === "listening" || voice.mic === "live" || voice.mic === "connecting";
  const small = (label: string, path: string, press: () => void, on = false) => (
    <button type="button" className="pill-button" aria-label={label} title={label} aria-pressed={on} onClick={press}>
      <svg viewBox="0 0 24 24" fill={on ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={path} /></svg>
    </button>
  );

  return (
    <div ref={box} className="companion" data-size={size} data-place={config.companion_place === "top" ? "top" : "bottom"} data-busy={busy} data-rec={!!recording} data-testid="companion"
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
            {sources.length > 0 && <div className="sources"><p className="text-muted">Sources</p>{sources.map((s, i) => <p key={s.url}>{i + 1}. <Link url={s.url}>{s.title}</Link></p>)}</div>}
            {show.completed_at !== null && <p className="mt-3 text-xs text-muted">{show.evidence}</p>}
          </div>
        </section>
      )}
      {(waiting.length > 0 || due.length > 0 || problem) && (
        <div className="sheet space-y-2 p-2">
          {waiting.map((t) => <Approval key={t.id} task={t} tools={boot.tools} attempt={attempt} />)}
          {due.map((t) => (
            <div key={t.id} role="alert" className="flex items-center justify-between gap-4 rounded border border-accent p-3" data-testid="due">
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
      <div className="pill" data-tauri-drag-region>
        <Mini color={look[state].color} state={state} level={voice.level} />
        {typing ? (
          <form className="min-w-0 flex-1" onSubmit={(e) => { e.preventDefault(); const request = text; if (!request.trim() || voice.sending) return; setText(""); hidden.current = false; void send(request).then((ok) => { if (ok) { setTyping(false); if (!hidden.current) void api.companionShow(true); } else setText((typed) => typed || request); }); }}>
            <input ref={input} aria-label="Ask JARVIS" value={text} maxLength={2000} disabled={paused} onChange={(e) => { hush(); setText(e.target.value); }}
              placeholder={paused ? "Paused" : "Ask or tell me anything"} className="selectable w-full bg-transparent py-1 outline-none placeholder:text-muted" />
          </form>
        ) : (
          <div className="min-w-0 flex-1 leading-tight" data-tauri-drag-region>
            <p role="status" data-testid="companion-label" data-tauri-drag-region>{look[state].label}{(voice.mic === "live") && <span className="text-xs text-warn"> Voice goes to Google</span>}</p>
            {line && <p className="line-clamp-2 text-xs text-muted" data-testid="companion-line" data-tauri-drag-region>{line}</p>}
          </div>
        )}
        {recording && (
          <span className="flex shrink-0 items-center gap-2 font-mono text-xs" data-testid="recording">
            <span className="rec-dot" data-paused={recording.paused} />{clock(recording.seconds)}
            {small(recording.paused ? "Resume recording" : "Pause recording", recording.paused ? "M8 5l11 7-11 7Z" : "M8 5v14M16 5v14", () => void send(recording.paused ? "resume recording" : "pause recording"))}
            {small("Stop recording", "M6 6h12v12H6Z", () => void send("stop recording"))}
          </span>
        )}
        {busy && small("Stop", "M7 7h10v10H7Z", () => { quiet(); active.filter((t) => !t.tool?.startsWith("record.")).forEach((t) => void api.cancel(t.id).catch(() => {})); })}
        <button type="button" className="talk" aria-label={voice.google || voice.mic === "live" ? (pressed ? "End conversation" : "Start talking") : "Hold to talk"} aria-pressed={pressed} disabled={paused || (!boot.can_hear && !voice.google)}
          title={voice.google ? "Press once and talk, press again to end (Ctrl+Alt+Space)" : "Hold, speak, let go (Ctrl+Alt+Space)"}
          onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); talk.current(true); }} onPointerUp={() => talk.current(false)} onPointerCancel={() => talk.current(false)}>
          <Icon name="Talk" />
        </button>
        {!typing && small("Type", "M3 6h18v12H3ZM7 10h.01M11 10h.01M15 10h.01M8 14h8", () => { setTyping(true); void api.companionShow(true, true).then(() => input.current?.focus()); })}
        {small("Command center", "M4 5h7v6H4ZM13 5h7v14h-7ZM4 13h7v6H4Z", () => void api.openDashboard())}
        {small("Hide", "M5 9l7 7 7-7", () => panel.current("hide"))}
      </div>
    </div>
  );
}

/** The core, small. It moves only while something is really happening. */
function Mini({ color, state, level }: { color: string; state: string; level: number }) {
  return (
    <svg className="core size-9 shrink-0" data-state={state} viewBox="0 0 100 100" aria-hidden="true">
      <g className="outer"><circle cx="50" cy="50" r="44" fill="none" stroke={color} strokeWidth="4" strokeLinecap="round" pathLength="100" strokeDasharray="22 5 38 5 25 5" /></g>
      <g className="inner"><circle cx="50" cy="50" r="31" fill="none" stroke={color} strokeWidth="4" opacity="0.55" pathLength="100" strokeDasharray="2 3" /></g>
      <circle cx="50" cy="50" r={9 + Math.min(1, level) * 18} fill={color} />
    </svg>
  );
}
