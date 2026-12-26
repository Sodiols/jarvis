import { invoke, type Channel } from "@tauri-apps/api/core";
import type { Task } from "./state.ts";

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
  companion_place: string;
  companion_stays: boolean;
  recording_frames: number;
  record_microphone: boolean;
  record_sound: boolean;
  ai_enabled: boolean;
  cloud_processing_enabled: boolean;
  google_voice: string;
  approved_folders: string[];
  project_folders: string[];
  automation_paused: boolean;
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
  has_google_key: boolean;
  version: string;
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

export interface GoogleUse {
  day: string;
  conversations: number;
  seconds: number;
}

export const api = {
  boot: () => invoke<Boot>("boot"),
  submit: (request: string) => invoke<Task>("submit", { request }),
  decide: (id: number, approved: boolean) => invoke<Task>("decide", { id, approved }),
  cancel: (id: number) => invoke<void>("cancel", { id }),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  changeConfig: (change: Partial<Config>) => invoke<Config>("change_config", { change }),
  addProjectFolder: () => invoke<Config | null>("add_project_folder"),
  setGoogleKey: (key: string | null) => invoke<Config>("set_google_key", { key }),
  liveStart: (events: Channel<any>) => invoke<void>("live_start", { events }),
  liveSound: (pcm: Uint8Array) => invoke<boolean>("live_sound", pcm),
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
};
