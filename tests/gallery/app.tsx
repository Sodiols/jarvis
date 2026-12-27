// The whole window with made-up data and nothing behind it: /tests/gallery/app.html?talked
// Words after the "?": talked, asks, late, google, new, companion. The rest is reached by pressing.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { createRoot } from "react-dom/client";
import type { Boot, Config, Snapshot, Todo, Tool } from "../../src/api.ts";
import type { Task } from "../../src/state.ts";
import "../../src/index.css";

const has = (word: string) => location.search.slice(1).split("&").includes(word);
const now = Date.now(), minute = 60_000;
const config = { owner_name: "Sam", occupation: "", city: "Dhaka", owner_timezone: "Asia/Dhaka", autonomy_mode: "balanced", animation: "full", memory_enabled: true, answer_mode: "write", screen_to_google: false, companion_place: "bottom", companion_stays: true, companion_look: "core", companion_size: has("small") ? "small" : "full", glass: true, performance: "auto", key_open: "ctrl+alt+j", key_talk: "ctrl+alt+f", key_ask: "ctrl+alt+h", key_stop: "ctrl+alt+end", knowledge_folders: ["D:\\Notes"], knowledge_to_google: false, hands_enabled: true, hands_speed: 100, hands_pinch: 100, hands_area: "0.16,0.14,0.84,0.76", job_steps: 80, job_minutes: 30, set_up: !has("new"), automatic_startup_enabled: true, recording_frames: 20, record_microphone: false, record_sound: false, ai_enabled: true, cloud_processing_enabled: has("google"), google_voice: "Charon", approved_folders: ["C:\\Users\\Sam\\Documents"], project_folders: [], automation_paused: false } as unknown as Config;
const task = (id: number, ago: number, request: string, tool: string, result: string | null, more: Partial<Task> = {}): Task => ({ id, request, tool, args: {}, risk: "read_only", status: "COMPLETED", progress: null, result, data: null, evidence: "Read back afterwards.", error: null, recovery: null, created_at: now - ago * minute, started_at: now - ago * minute, updated_at: now - ago * minute, completed_at: now - ago * minute, origin: "owner", ...more });
const tasks: Task[] = has("new") || !(has("talked") || has("asks")) ? [] : [
  task(6, 3, "why do fans get louder when I export a video?", "chat", "Exporting keeps every core busy, so the processor gets hot and the fans speed up to carry the heat away.\n\nTo keep it quieter:\n\n- Export with the graphics chip instead of the processor\n- Raise the back of the laptop a little, so it can draw in air"),
  task(5, 9, "remind me at 4 to send Nadia the draft", "todo.add", "I'll remind you to send Nadia the draft at 4:00 PM."),
  task(4, 26, "open the newest screenshot", "path.latest", "Opened Screenshot 2026-12-27 094112.png."),
  task(3, 40, "close Calculator", "app.window", null, { status: "FAILED", error: "Calculator isn't open.", recovery: "Open it first." }),
];
if (has("asks")) tasks.unshift(task(7, 0, "delete the draft reminder", "todo.delete", null, { status: "AWAITING_APPROVAL", completed_at: null, risk: "destructive", args: { id: 1 } }));
const at = (h: number, m = 0) => { const d = new Date(new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Dhaka" }).format(now) + "T00:00:00+06:00"); return d.getTime() + (h * 60 + m) * minute; };
const todo = (id: number, text: string, due_at: number | null): Todo => ({ id, text, due_at, notified_at: null, done_at: null });
const todos = has("new") ? [] : [todo(1, "Send Nadia the draft", Math.max(at(16), now + 50 * minute)), todo(2, "Water the plants", Math.max(at(19, 30), now + 90 * minute)), todo(3, "Renew the domain", null), ...(has("late") ? [todo(4, "Call the bank", now - 70 * minute)] : [])];
const GB = 1024 ** 3;
let load = 14;
const snapshot = (): Snapshot => { load = Math.max(4, Math.min(88, load + (Math.random() - 0.48) * 16)); return { cpu_percent: load, cores: [], memory_used: 9.2 * GB, memory_total: 15.3 * GB, drives: [{ name: "C:\\", free: 40 * GB, total: 232 * GB }, { name: "D:\\", free: 155 * GB, total: 244 * GB }], battery: { percent: 72, plugged_in: true }, jarvis_memory: 338 * 1024 ** 2, jarvis_processes: 8 }; };
const tool = (name: string, description: string, example: string, risk = "read_only"): Tool => ({ name, description, example, risk, side_effects: "Nothing", verification: "Reads it back", cancellation: "Any time", rollback: "Not needed", timeout_seconds: 10 }) as unknown as Tool;
const tools = [tool("system.status", "Read how busy this PC is", "system status"), tool("app.open", "Open an app from your Start menu", "open Chrome", "low_risk"), tool("todo.delete", "Permanently delete one task", "delete task 2", "destructive")];
const boot: Boot = { config, warning: null, tasks, tools, can_think: true, can_hear: true, has_google_key: has("google"), version: "0.1.0", folder: "C:\\Users\\Sam\\AppData\\Roaming\\JARVIS", recording: null };

mockWindows("main");
mockIPC((name) => {
  const answers: Record<string, unknown> = { boot, tasks, todos, memories: [{ id: 1, content: "I publish on Fridays", source: "owner", created_at: now - 90 * minute }], google_use: [{ day: "2026-12-27", conversations: 3, seconds: 412 }], knowledge: [{ path: "D:\\Notes", documents: 48, passages: 611, problems: [], missing: false }] };
  return name === "snapshot" ? snapshot() : name === "change_config" ? config : answers[name] ?? null;
}, { shouldMockEvents: true });
const [{ App }, { Companion }] = await Promise.all([import("../../src/App.tsx"), import("../../src/Companion.tsx")]);
if (has("companion")) { document.documentElement.dataset["companion"] = ""; document.body.style.background = "#5a6b78"; }
createRoot(document.getElementById("root")!).render(has("companion") ? <Companion /> : <App />);
if (has("companion") && tasks.length) { const { emit } = await import("@tauri-apps/api/event"); setTimeout(() => tasks.slice(0, has("asks") ? 1 : 1).forEach((t) => void emit("task", { ...t, created_at: Date.now() + 1000, completed_at: t.completed_at && Date.now() })), 700); }
