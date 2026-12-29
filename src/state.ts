export type Status =
  | "AWAITING_APPROVAL" | "RUNNING" | "VERIFYING" | "COMPLETED" | "UNVERIFIED" | "PARTIAL" | "FAILED" | "CANCELLED" | "BLOCKED";

export interface Task {
  id: number;
  request: string;
  tool: string | null;
  args: Record<string, unknown>;
  risk: string | null;
  status: Status;
  progress: string | null;
  result: string | null;
  data: Record<string, unknown> | null;
  evidence: string | null;
  error: string | null;
  recovery: string | null;
  created_at: number;
  started_at: number | null;
  updated_at: number;
  completed_at: number | null;
  /** "owner", or "live", "agent" and "step" for what was done as part of answering. */
  origin: string;
}

export type CoreState =
  | "DORMANT" | "READY" | "CONNECTING" | "LISTENING" | "UNDERSTANDING" | "THINKING" | "SEARCHING" | "READING_SCREEN"
  | "AWAITING_AUTHORIZATION" | "EXECUTING" | "RECORDING" | "VERIFYING" | "SPEAKING" | "COMPLETED" | "UNSURE" | "INTERRUPTED" | "ERROR";

export const isActive = (t: Task) => t.status === "RUNNING" || t.status === "VERIFYING";

/** Whether the microphone is on, or the recording is being turned into text. */
/** "connecting" and "live" are a conversation with Google, where the microphone stays on. */
export type Mic = "off" | "listening" | "hearing" | "connecting" | "live";

/** The part of an answer that is read aloud: the opening, without markup. The rest is for reading. */
export function aloud(task: Pick<Task, "tool" | "result" | "error" | "progress">): string {
  const whole = task.result ?? task.error ?? (task.tool === "chat" ? task.progress : null) ?? "";
  const written = task.tool === "chat" || task.tool === "about.creator" || task.tool === "screen.explain" || task.tool === "web.research" || task.tool === "knowledge.ask" || task.tool === "job.run";
  const opening = written ? whole.split(/\n\s*\n/)[0]! : whole.replace(/\n+/g, " ");
  return opening.replace(/```[\s\S]*?(```|$)/g, "").replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/https?:\/\/\S+/g, "").replace(/[*_`#|$]/g, "");
}

/** The requests whose result is something to read, and so gets the large panel. */
export const isWritten = (t: Task) => ["chat", "about.creator", "web.research", "screen.explain", "screen.guide", "answer.show", "project.handover", "knowledge.ask", "job.run", "history.recent"].includes(t.tool ?? "") || (t.tool === "steps" && (t.result?.length ?? 0) > 220);

/** The part of a growing answer that is ready to be read aloud: whole sentences only, unless it is finished. */
export function ready(text: string, from: number, finished: boolean): string {
  const rest = text.slice(from);
  return finished ? rest : (rest.match(/^[\s\S]*[.!?](?=\s)/)?.[0] ?? "");
}

/** How long the core keeps showing how the last task ended. */
export const AFTERGLOW_MS = 4000;

/** What the core shows. Derived only from real tasks, so it can't display work that isn't happening. */
export function coreState(tasks: Task[], paused: boolean, sending: boolean, now: number, speaking = false, mic: Mic = "off", recording = false): CoreState {
  if (paused) return "DORMANT";
  if (mic === "listening") return "LISTENING";
  if (mic === "hearing") return "UNDERSTANDING";
  if (mic === "connecting") return "CONNECTING";
  if (mic === "live") {
    if (speaking) return "SPEAKING";
    return tasks.some((t) => t.status === "AWAITING_APPROVAL") ? "AWAITING_AUTHORIZATION" : "LISTENING";
  }
  if (tasks.some((t) => t.status === "AWAITING_APPROVAL")) return "AWAITING_AUTHORIZATION";
  // He starts speaking while the rest of the answer is still being written.
  if (speaking && tasks.every((t) => t.status !== "RUNNING" || t.tool === "chat")) return "SPEAKING";
  const doing = (start: string) => tasks.some((t) => t.status === "RUNNING" && t.tool?.startsWith(start));
  if (doing("web.")) return "SEARCHING";
  if (doing("screen.")) return "READING_SCREEN";
  if (doing("chat") && !tasks.some((t) => t.status === "RUNNING" && t.origin !== "owner")) return "THINKING";
  if (tasks.some((t) => t.status === "RUNNING")) return "EXECUTING";
  if (tasks.some((t) => t.status === "VERIFYING")) return "VERIFYING";
  if (sending) return "UNDERSTANDING";
  const last = tasks.reduce<Task | undefined>(
    (a, t) => (t.completed_at && t.completed_at > (a?.completed_at ?? 0) ? t : a), undefined);
  if (!last?.completed_at || now - last.completed_at > AFTERGLOW_MS) return recording ? "RECORDING" : "READY";
  if (last.status === "COMPLETED") return "COMPLETED";
  // Never "Done" when nobody saw it done.
  if (last.status === "UNVERIFIED" || last.status === "PARTIAL") return "UNSURE";
  return last.status === "CANCELLED" ? "INTERRUPTED" : "ERROR";
}

/** The to-do a task has just finished or deleted, so its reminder can go from every window. */
export const settledTodo = (t: Task) => (t.status === "COMPLETED" && (t.tool === "todo.done" || t.tool === "todo.delete") ? t.args["id"] : undefined);

/** What he is doing right now and to what, short enough to read at a glance. */
export function doing(t: Task): string {
  const now = t.data?.["now"], items = t.data?.["items"] as { control: string; from: string; to: string }[] | undefined;
  if (t.tool === "input.set" && isActive(t) && items?.length) return items.map((i) => `${i.control}: ${i.from} \u2192 ${i.to}`).join(", ");
  return t.progress ?? (typeof now === "string" && now ? now : t.request);
}

/** The states the dynamic notch can show, mapped from JARVIS's real task and voice state. */
export type NotchPhase =
  | "idle" | "listening" | "understanding" | "thinking" | "speaking" | "executing"
  | "waiting" | "approval" | "interrupted" | "completed" | "error";

export const PHASE_LABEL: Record<NotchPhase, string> = {
  idle: "Idle", listening: "Listening", understanding: "Understanding", thinking: "Thinking", speaking: "Speaking",
  executing: "Executing", waiting: "Waiting", approval: "Approval required", interrupted: "Interrupted", completed: "Completed", error: "Error",
};

/** Derives the notch phase only from real state, so it never shows work that is not happening. */
export function notchPhase(args: {
  state: CoreState; paused: boolean; speaking: boolean; asking: boolean; waiting: number;
  mic: string; hasAnswer: boolean; recording: boolean; hasProblem: boolean;
}): NotchPhase {
  if (args.paused) return "idle";
  if (args.asking) return "waiting";
  if (args.waiting > 0) return "approval";
  switch (args.state) {
    case "LISTENING":
    case "CONNECTING":
      return args.speaking ? "speaking" : "listening";
    case "UNDERSTANDING":
      return "understanding";
    case "THINKING":
    case "SEARCHING":
    case "READING_SCREEN":
      return "thinking";
    case "SPEAKING":
      return "speaking";
    case "EXECUTING":
    case "VERIFYING":
      return "executing";
    case "AWAITING_AUTHORIZATION":
      return "approval";
    case "INTERRUPTED":
      return "interrupted";
    case "COMPLETED":
      return args.hasAnswer ? "completed" : "idle";
    case "ERROR":
    case "UNSURE":
      return "error";
    default:
      if (args.hasProblem) return "error";
      if (args.mic === "listening" || args.mic === "live" || args.mic === "connecting") return args.speaking ? "speaking" : "listening";
      if (args.recording) return "executing";
      return "idle";
  }
}

/** Merges an event into the list. Late events never overwrite newer state. */
export function mergeTask(tasks: Task[], task: Task): Task[] {
  const old = tasks.find((t) => t.id === task.id);
  if (!old) return [task, ...tasks].sort((a, b) => b.id - a.id);
  if (old.updated_at > task.updated_at || (old.completed_at && !task.completed_at)) return tasks;
  return tasks.map((t) => (t.id === task.id ? task : t));
}
