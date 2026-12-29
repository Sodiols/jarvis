import { invoke, type Channel } from "@tauri-apps/api/core";
import type { Task } from "./state.ts";

declare global { const __BUILD_MS__: number; }
/** When the interface bundle was built. Vite writes this number at build time. */
export const frontendBuildMs = typeof __BUILD_MS__ === "number" ? __BUILD_MS__ : 0;

export type Look = "core" | "tide" | "pip" | "ember" | "prism";

export interface Config {
  owner_name: string;
  occupation: string;
  city: string;
  owner_timezone: string;
  autonomy_mode: "observer" | "balanced" | "autonomous";
  animation: "full" | "reduced" | "off";
  memory_enabled: boolean;
  answer_mode: "both" | "speak" | "write";
  screen_to_google: boolean;
  screen_live: boolean;
  own_voice: boolean;
  hey_jarvis: boolean;
  careful_hearing: boolean;
  my_words: string;
  pointer_speed: number;
  companion_place: string;
  companion_stays: boolean;
  companion_look: Look;
  companion_size: "full" | "small" | "cursor" | "notch";
  glass: boolean;
  performance: "auto" | "full" | "low";
  key_open: string;
  key_talk: string;
  key_ask: string;
  key_stop: string;
  knowledge_folders: string[];
  knowledge_to_google: boolean;
  hands_enabled: boolean;
  hands_speed: number;
  hands_pinch: number;
  hands_area: string;
  job_steps: number;
  job_minutes: number;
  set_up: boolean;
  automatic_startup_enabled: boolean;
  recording_frames: number;
  record_microphone: boolean;
  record_sound: boolean;
  ai_enabled: boolean;
  cloud_processing_enabled: boolean;
  google_voice: string;
  approved_folders: string[];
  project_folders: string[];
  automation_paused: boolean;
  provider: string;
  provider_model: string;
  provider_effort: string;
  provider_routing: "manual" | "auto";
  free_only: boolean;
  disabled_providers: string[];
  [other: string]: unknown;
}

export interface Tool {
  name: string;
  description: string;
  example: string;
  risk: "read_only" | "low_risk" | "destructive";
  side_effects: string;
  timeout_seconds: number;
  cancellation: string;
  verification: string;
  rollback: string;
}

export interface Memory {
  id: number;
  content: string;
  source: string;
  created_at: number;
}

export interface Todo {
  id: number;
  text: string;
  due_at: number | null;
  notified_at: number | null;
  done_at: number | null;
}

export interface Snapshot {
  cpu_percent: number | null;
  cores: number[];
  memory_used: number;
  memory_total: number;
  drives: { name: string; free: number; total: number }[];
  battery: { percent: number; plugged_in: boolean } | null;
  jarvis_memory: number;
  jarvis_processes: number;
}

export interface Boot {
  config: Config;
  warning: string | null;
  tasks: Task[];
  tools: Tool[];
  can_think: boolean;
  can_hear: boolean;
  can_wake: boolean;
  has_google_key: boolean;
  version: string;
  build_ms: number;
  folder: string;
  recording: Recording | null;
}

/** The recording that is running now. */
export interface Recording {
  path: string;
  paused: boolean;
  seconds: number;
  what: string;
}

export interface ProviderModel { id: string; name: string; description: string; supported_efforts: string[] }

export interface ProviderHealth {
  id: string;
  status: string;
  latency_ms: number | null;
  last_success_ms: number | null;
  last_error: string | null;
  rate_limited: boolean;
  cooldown_until_ms: number | null;
  remaining_quota: string | null;
}

export interface ProviderStatus {
  id: string; label: string; short_label: string; command: string; executable_path: string | null;
  installed: boolean; signed_in: boolean | null; login_command: string; protocol: string;
  supports_effort: boolean; effort_levels: string[]; supports_vision: boolean; free: boolean; key_set: boolean; models: ProviderModel[]; source: string;
}

export interface GoogleUse {
  day: string;
  conversations: number;
  seconds: number;
}

/** What a floating panel shows. */
export type Content =
  | { kind: "answer"; task: number; title: string }
  | { kind: "window"; handle: number; title: string }
  | { kind: "picture"; path: string; title: string };

/** A floating panel and its place on the desktop, in real pixels. */
export interface FloatingPanel { label: string; kind: string; title: string; x: number; y: number; w: number; h: number }

/** What he knows from one chosen folder. */
export interface KnownFolder { path: string; documents: number; passages: number; problems: [string, string][]; missing: boolean }

/** Where a long job stands. */
export interface Job { goal: string; steps: { text: string; seen: string }[]; notes: string[]; log: string[]; used: number; most: number; now: string; paused: boolean }

export const api = {
  openPanel: (task: number, title: string) => invoke<void>("open_panel", { task, title }),
  panelInfo: () => invoke<{ content: Content; pinned: boolean; glass: boolean }>("panel_info"),
  panelFit: (height: number) => invoke<void>("panel_fit", { height }),
  panelAct: (what: string) => invoke<boolean>("panel_act", { what }),
  panelFront: () => invoke<void>("panel_front"),
  panelMirror: (x: number, y: number, w: number, h: number, visible: boolean) => invoke<[number, number] | null>("panel_mirror", { x, y, w, h, visible }),
  panelTouch: (x: number, y: number, how: string, steps = 1) => invoke<void>("panel_touch", { x, y, how, steps }),
  panelPicture: () => invoke<ArrayBuffer>("panel_picture"),
  panels: () => invoke<FloatingPanel[]>("panels"),
  panelMove: (label: string, x: number, y: number, w: number, h: number) => invoke<void>("panel_move", { label, x, y, w, h }),
  panelClose: (label: string) => invoke<boolean>("panel_close", { label }),
  handsOpen: (mode: "air" | "desk") => invoke<void>("hands_open", { mode }),
  handsClose: () => invoke<void>("hands_close"),
  handMouse: (x: number, y: number, act: string) => invoke<[number, number]>("hand_mouse", { x, y, act }),
  companionHold: (on: boolean) => invoke<void>("companion_hold", { on }),
  boot: () => invoke<Boot>("boot"),
  providers: () => invoke<ProviderStatus[]>("providers"),
  /** Null when the words went into the conversation that is going on. */
  submit: (request: string) => invoke<Task | null>("submit", { request }),
  /** Stops what he is doing right now, and nothing else. */
  stopNow: () => invoke<boolean>("stop_now"),
  decide: (id: number, approved: boolean) => invoke<Task>("decide", { id, approved }),
  cancel: (id: number) => invoke<void>("cancel", { id }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  changeConfig: (change: Partial<Config>) => invoke<Config>("change_config", { change }),
  addProjectFolder: () => invoke<Config | null>("add_project_folder"),
  setGoogleKey: (key: string | null) => invoke<Config>("set_google_key", { key }),
  setProviderKey: (id: string, key: string | null) => invoke<Config>("set_provider_key", { id, key }),
  testProvider: (id: string) => invoke<{ id: string; ok: boolean; latency_ms: number; model: string; error: string | null }>("test_provider", { id }),
  providerHealth: () => invoke<ProviderHealth[]>("provider_health"),
  providerModels: (id: string) => invoke<ProviderModel[]>("provider_models", { id }),
  liveStart: (events: Channel<any>, called = false) => invoke<void>("live_start", { events, called }),
  listenForName: (on: boolean) => invoke<void>("listen_for_name", { on }),
  isCalled: (pcm: Uint8Array) => invoke<boolean>("is_called", pcm),
  hearCalled: (wav: Uint8Array) => invoke<string>("hear_called", wav),
  liveSound: (pcm: Uint8Array) => invoke<boolean>("live_sound", pcm),
  readAloud: (text: string, task?: number) => invoke<ArrayBuffer>("read_aloud", { task: task ?? null, text }),
  voiceSample: (voice: string) => invoke<ArrayBuffer>("voice_sample", { voice }),
  knowledge: () => invoke<KnownFolder[]>("knowledge"),
  readKnowledge: () => invoke<{ new: number; same: number; gone: number; failed: number; copies: number }>("read_knowledge"),
  addKnowledgeFolder: () => invoke<Config | null>("add_knowledge_folder"),
  openDocument: (path: string) => invoke<void>("open_document", { path }),
  liveText: (text: string) => invoke<boolean>("live_text", { text }),
  liveStop: () => invoke<void>("live_stop"),
  warm: () => invoke<void>("warm"),
  hear: (sound: Uint8Array) => invoke<string>("hear", sound),
  memories: (query: string) => invoke<Memory[]>("memories", { query }),
  tasks: () => invoke<Task[]>("tasks"),
  googleUse: () => invoke<GoogleUse[]>("google_use"),
  todos: () => invoke<Todo[]>("todos"),
  snapshot: () => invoke<Snapshot>("snapshot"),
  companionSize: (width: number, height: number) => invoke<void>("companion_size", { width, height }),
  companionShow: (on: boolean, typing = false) => invoke<void>("companion_show", { on, typing }),
  openDashboard: () => invoke<void>("open_dashboard"),
  openLink: (url: string) => invoke<void>("open_link", { url }),
  mcpServers: () => invoke<any[]>("mcp_servers"),
  mcpPresets: () => invoke<any[]>("mcp_presets"),
  mcpAdd: (server: any) => invoke<any[]>("mcp_add", { server }),
  mcpRemove: (id: string) => invoke<any[]>("mcp_remove", { id }),
  mcpUpdate: (id: string, change: any) => invoke<any[]>("mcp_update", { id, change }),
  mcpSetToken: (id: string, token: string | null) => invoke<boolean>("mcp_set_token", { id, token }),
  mcpTest: (id: string) => invoke<any>("mcp_test", { id }),
};
