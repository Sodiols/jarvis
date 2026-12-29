import { listen } from "@tauri-apps/api/event";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, type Config, type ProviderStatus, type Recording } from "./api.ts";
import { doing, isActive, notchPhase, PHASE_LABEL, type CoreState, type Task } from "./state.ts";

/** The 16 monochrome audio bars, driven by the real microphone or playback level. */
function Wave({ level, active }: { level: number; active: boolean }) {
  const bars = useMemo(() => Array.from({ length: 16 }, (_, i) => 0.35 + 0.65 * Math.abs(Math.sin((i + 1) * 1.7))), []);
  return (
    <span className="notch-wave" aria-hidden="true" data-active={active}>
      {bars.map((shape, i) => {
        const amp = active ? Math.min(1, Math.max(0.08, level * shape * 1.6)) : 0.06;
        return <i key={i} style={{ height: `${Math.max(2, 2 + amp * 14).toFixed(1)}px`, opacity: active ? 0.55 + amp * 0.45 : 0.35 }} />;
      })}
    </span>
  );
}

function providerLabel(config: Config, list: ProviderStatus[]): string {
  if (config.provider === "google") return "Google Gemini";
  if (config.provider === "local") return "Gemma (this PC)";
  const found = list.find((p) => p.id === config.provider);
  if (!found) return config.provider;
  const model = config.provider_model || found.models[0]?.id || "";
  const ready = found.command === "http" ? found.key_set : found.installed;
  return `${found.label}${model ? ` · ${model}` : ""}${ready ? "" : " · not ready"}`;
}

export interface NotchProps {
  state: CoreState;
  config: Config;
  tasks: Task[];
  step?: Task;
  line: string;
  answer?: Task;
  words: string;
  phaseArgs: { paused: boolean; speaking: boolean; asking: boolean; waiting: number; mic: string; recording: boolean; hasProblem: boolean };
  level: number;
  captions: { owner: string; jarvis: string };
  stopped: boolean;
  muted: boolean;
  problems: string | null;
  dueCount: number;
  recording: Recording | null;
  cards: ReactNode;
  typed: ReactNode;
  typing: boolean;
  talkButton: ReactNode;
  stopButton: ReactNode;
  muteButton: ReactNode;
  onType: () => void;
  onHide: () => void;
  onOpen: () => void;
  onDismiss: () => void;
  onStop: () => void;
}

export function Notch(p: NotchProps) {
  const [open, setOpen] = useState(false);
  const [providers, setProviders] = useState<ProviderStatus[]>([]);
  const [, tick] = useState(0);
  const box = useRef<HTMLDivElement>(null);

  const active = p.tasks.filter(isActive);
  const job = active.find((t) => t.tool === "job.run");
  const jobData = job?.data as { steps?: { text: string; seen?: string }[]; used?: number; most?: number; now?: string } | undefined;
  const doneSteps = (jobData?.used ?? 0);
  const totalSteps = Math.max(jobData?.most ?? 0, jobData?.steps?.length ?? 0);
  const hasAnswer = !!p.answer && (p.words.trim().length > 0 || !!p.phaseArgs.hasProblem);
  const phase = notchPhase({ ...p.phaseArgs, state: p.state, hasAnswer });
  const talking = phase === "listening" || phase === "speaking";
  const busy = !["idle", "completed", "error", "interrupted"].includes(phase);
  const label = PHASE_LABEL[phase];
  const provider = providerLabel(p.config, providers);
  const errorLine = p.problems ?? p.answer?.error ?? "";
  const reply = p.answer ? (p.words || errorLine) : errorLine || p.line;
  const history = p.tasks.slice(0, 8);

  useEffect(() => {
    void api.providers().then(setProviders, () => {});
    const off = listen("providers", () => { void api.providers().then(setProviders, () => {}); });
    return () => { void off.then((stop) => stop()); };
  }, []);

  // A question for the owner, or a problem, opens the notch so it can be answered at once.
  useEffect(() => {
    if (p.phaseArgs.waiting > 0 || p.phaseArgs.asking || p.phaseArgs.hasProblem) setOpen(true);
  }, [p.phaseArgs.waiting, p.phaseArgs.asking, p.phaseArgs.hasProblem]);

  // The expanded conversation shows fresh progress for as long as it is open.
  useEffect(() => {
    if (!open) return;
    const timer = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, [open]);

  // A manually opened notch is not collapsed by the reading timer.
  const manual = useRef(false);

  // Answer text stays open for 14 seconds after it finishes, like the reference's reply drawer.
  // Streaming progress can open it, but the reading timer starts only when the reply is finished.
  useEffect(() => {
    if (!hasAnswer) return;
    setOpen(true);
    const finished = !!p.answer?.completed_at;
    const blocked = p.typing || p.phaseArgs.waiting > 0 || p.phaseArgs.asking || manual.current;
    if (!finished || blocked) return;
    const timer = setTimeout(() => {
      if (p.typing || p.phaseArgs.waiting > 0 || p.phaseArgs.asking || manual.current) return;
      setOpen(false);
    }, 14000);
    return () => clearTimeout(timer);
  }, [hasAnswer, p.answer?.id, p.answer?.completed_at, p.typing, p.phaseArgs.waiting, p.phaseArgs.asking]);

  // The window follows the notch's own size.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let going = false, again = false;
    const fit = async () => {
      if (going) { again = true; return; }
      going = true;
      do { again = false; await api.companionSize(Math.ceil(el.offsetWidth), Math.ceil(el.offsetHeight)).catch(() => {}); } while (again);
      going = false;
    };
    const watch = new ResizeObserver(() => void fit());
    watch.observe(el);
    void fit();
    return () => watch.disconnect();
  }, []);

  useEffect(() => {
    const keys = (e: KeyboardEvent) => { if (e.key === "Escape") { setOpen(false); p.onHide(); } };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [p]);

  const listenRow = p.captions.owner || (p.typing ? "Typing…" : p.phaseArgs.mic === "live" ? (p.muted ? "Muted" : "Listening…") : p.phaseArgs.mic === "listening" ? "Listening…" : "Say something, or type.");
  const planRow = job && jobData?.now ? `Job progress: ${doneSteps}${totalSteps ? ` of ${totalSteps}` : ""} steps · ${jobData.now}` : p.step ? doing(p.step) : p.phaseArgs.paused ? "Paused" : phase === "thinking" ? "Choosing what to do next…" : "Ready";
  const toolRow = p.step ? `${p.step.tool ?? "step"}${p.step.progress ? ` · ${p.step.progress}` : ""}` : active.length > 0 ? active.map((t) => t.tool).filter(Boolean).join(", ") : "No action running";
  const replyRow = reply || (phase === "interrupted" ? "Stopped." : "No reply yet.");
  const lines = replyRow.split("\n").slice(0, 7);

  return (
    <div
      ref={box}
      className="notch"
      data-testid="companion"
      data-phase={phase}
      data-expanded={open}
      data-busy={busy}
      data-talking={talking}
      role="region"
      aria-label={`JARVIS notch: ${label}`}
    >
      <button type="button" className="notch-bar" aria-label={`${label}. ${p.line || reply}`} title="Click to expand or collapse the conversation" onClick={() => setOpen((v) => { if (v) manual.current = false; else manual.current = true; return !v; })}>
        <span className="notch-orb" data-talking={talking} aria-hidden="true"><span /></span>
        <Wave level={p.level} active={talking} />
        <span className="notch-now">
          <span className="notch-phase" data-testid="notch-phase">{label}</span>
          <span className="notch-sub" data-testid="notch-line">{p.typing ? "Type a request" : phase === "listening" || phase === "speaking" ? (p.captions.jarvis || p.captions.owner || p.line) : (p.line || reply)}</span>
        </span>
        <span className="notch-short" aria-hidden="true">{p.config.provider === "google" ? "GEMINI" : p.config.provider === "local" ? "LOCAL" : p.config.provider.toUpperCase()}</span>
        {busy && (
          <span
            className="notch-stop"
            role="button"
            tabIndex={0}
            aria-label="Stop this"
            title="Stop this"
            onClick={(e) => { e.stopPropagation(); p.onStop(); }}
            onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); p.onStop(); } }}
          ><i /></span>
        )}
      </button>

      {open && (
        <div className="notch-expanded">
          {p.typing && <div className="notch-input">{p.typed}</div>}
          {p.cards}
          <div className="notch-rows" data-testid="notch-rows">
            <div className="notch-row" data-row="listen" data-active={talking}>
              <span className="notch-tag">Listen</span>
              <span className="notch-row-text">{listenRow}</span>
            </div>
            <div className="notch-row" data-row="plan" data-active={phase === "thinking" || phase === "understanding" || phase === "executing"}>
              <span className="notch-tag">Plan</span>
              <span className="notch-row-text">{planRow}</span>
            </div>
            <div className="notch-row" data-row="tools" data-active={active.length > 0}>
              <span className="notch-tag">Tools</span>
              <span className="notch-row-text">{toolRow}</span>
            </div>
            <div className="notch-row" data-row="reply" data-active={hasAnswer || !!errorLine}>
              <span className="notch-tag">Reply</span>
              <span className="notch-row-text" data-testid="notch-reply">
                {lines.map((l, i) => <span key={i}>{l}{i < lines.length - 1 ? "\n" : ""}</span>)}
              </span>
            </div>
          </div>
          {job && totalSteps > 0 && (
            <div className="notch-progress" role="progressbar" aria-valuemin={0} aria-valuemax={totalSteps} aria-valuenow={doneSteps} aria-label="Task progress">
              <i style={{ width: `${Math.min(100, (doneSteps / totalSteps) * 100)}%` }} />
            </div>
          )}
          <div className="notch-status" data-testid="notch-provider">
            <span data-testid="notch-state">{PHASE_LABEL[phase]}</span>
            <span>{provider}</span>
            <span>{p.config.provider_routing === "auto" ? "Auto routing" : "Manual routing"}</span>
            {p.recording && <span>Recording {Math.floor(p.recording.seconds)}s</span>}
            {p.dueCount > 0 && <span>{p.dueCount} reminder{p.dueCount > 1 ? "s" : ""}</span>}
          </div>
          <div className="notch-controls">
            {p.talkButton}
            {p.muteButton}
            {p.stopButton}
            <button type="button" className="notch-btn" onClick={p.onType}>Type</button>
            <button type="button" className="notch-btn" onClick={p.onOpen}>Command center</button>
            <button type="button" className="notch-btn" onClick={() => { setOpen(false); p.onHide(); }}>Hide</button>
            {p.problems && <button type="button" className="notch-btn" onClick={p.onDismiss}>Dismiss</button>}
          </div>
          <div className="notch-history" aria-label="Conversation history">
            <p className="notch-tag">Conversation</p>
            {history.length === 0
              ? <p className="notch-history-empty">Nothing yet.</p>
              : <ol>
                  {history.map((t) => (
                    <li key={t.id} data-status={t.status}>
                      <span className="notch-history-dot" aria-hidden="true" />
                      <span className="notch-history-text">{t.request}</span>
                      <span className="notch-history-state">{t.status === "AWAITING_APPROVAL" ? "asks" : t.status === "RUNNING" || t.status === "VERIFYING" ? "working" : t.status.toLowerCase()}</span>
                    </li>
                  ))}
                </ol>}
          </div>
        </div>
      )}
    </div>
  );
}
