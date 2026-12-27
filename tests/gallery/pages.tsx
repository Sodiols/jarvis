// The settings pages without the app behind them: /tests/gallery/pages.html?Look
import { createRoot } from "react-dom/client";
import { HandsPage } from "../../src/HandsPage.tsx";
import { Settings, type Section } from "../../src/Settings.tsx";
import type { Boot, Config } from "../../src/api.ts";
import "../../src/index.css";
const config = { owner_name: "Sam", occupation: "", city: "", owner_timezone: "Asia/Dhaka", autonomy_mode: "balanced", animation: "full", memory_enabled: true, answer_mode: "both", screen_to_google: false, companion_place: "bottom", companion_stays: true, companion_look: "pip", companion_size: "small", glass: true, performance: "auto", key_open: "ctrl+alt+j", key_talk: "ctrl+alt+f", key_ask: "ctrl+alt+h", key_stop: "ctrl+alt+end", knowledge_folders: [], knowledge_to_google: false, hands_enabled: true, hands_speed: 100, hands_pinch: 100, hands_area: "", job_steps: 80, job_minutes: 30, set_up: false, automatic_startup_enabled: false, recording_frames: 20, record_microphone: false, record_sound: false, ai_enabled: true, cloud_processing_enabled: true, google_voice: "Puck", approved_folders: [], project_folders: [], automation_paused: false } as Config;
const save = async () => true;
createRoot(document.getElementById("root")!).render(<main style={{ maxWidth: "64rem", padding: "10px 34px 40px" }}><Settings section={(location.search.slice(1) || "Start") as Section} go={() => {}} boot={{ can_think: true, can_hear: true, version: "0", folder: "" } as Boot} config={config} tasks={[]} hasKey setKey={save} save={save} chooseProjects={() => {}} clearHistory={() => {}} ask={() => {}} pages={{ Permissions: null, Memory: null, Day: null, History: null, Knowledge: null, Hands: <HandsPage config={config} save={save} /> }} /></main>);
