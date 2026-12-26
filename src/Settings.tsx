import { useEffect, useState, type ReactNode } from "react";
import { api, type Boot, type Config, type GoogleUse, type Snapshot } from "./api.ts";
import type { Task } from "./state.ts";

export const SECTIONS = ["Start", "You", "AI", "Offline", "Voice", "Screen", "Connections", "Permissions", "Memory", "Day", "Behaviour", "History", "Usage", "About"] as const;
export type Section = (typeof SECTIONS)[number];

const link = "text-accent hover:underline disabled:opacity-40 disabled:no-underline";

export interface SettingsProps {
  section: Section;
  go: (s: Section) => void;
  boot: Boot;
  config: Config;
  tasks: Task[];
  hasKey: boolean;
  setKey: (key: string | null) => Promise<boolean>;
  save: (change: Partial<Config>) => Promise<boolean>;
  chooseProjects: () => void;
  clearHistory: () => void;
  pages: Record<"Permissions" | "Memory" | "Day" | "History", ReactNode>;
}

function Row({ title, about, children }: { title: string; about?: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-8 border-b border-line py-4">
      <div className="max-w-md"><p>{title}</p>{about && <p className="mt-0.5 text-sm text-muted">{about}</p>}</div>
      <div className="max-w-md shrink-0 text-right">{children}</div>
    </div>
  );
}

/** A one-line answer that saves itself when you leave it or press Enter. */
function Line({ label, value, save, wide, placeholder = "Type here" }: { label: string; value: string; save: (v: string) => Promise<boolean>; wide?: boolean; placeholder?: string }) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const done = () => { if (text.trim() !== value) void save(text.trim()).then((ok) => { if (!ok) setText(value); }); };
  return (
    <input
      aria-label={label} value={text} placeholder={placeholder} spellCheck={false}
      className={`selectable border-b border-muted bg-transparent pb-1 text-right placeholder:text-muted focus:border-accent ${wide ? "w-96" : "w-56"}`}
      onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
    />
  );
}

function Folders({ label, value, save }: { label: string; value: string[]; save: (v: string[]) => Promise<boolean> }) {
  const joined = value.join("\n");
  const [text, setText] = useState(joined);
  useEffect(() => setText(joined), [joined]);
  return (
    <textarea
      aria-label={label} rows={3} value={text} placeholder="One folder per line" spellCheck={false}
      className="selectable w-96 border border-line bg-surface p-2 font-mono text-xs"
      onChange={(e) => setText(e.target.value)}
      onBlur={() => { if (text !== joined) void save(text.split("\n").map((f) => f.trim()).filter(Boolean)).then((ok) => { if (!ok) setText(joined); }); }}
    />
  );
}

function Switch({ label, on, set, disabled }: { label: string; on: boolean; set: (on: boolean) => void; disabled?: boolean }) {
  return (
    <button role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => set(!on)} className={`switch ${on ? "switch-on" : ""}`}><span /></button>
  );
}

function Pick({ label, value, options, set }: { label: string; value: string; options: [string, string][]; set: (v: string) => void }) {
  return (
    <select aria-label={label} value={value} onChange={(e) => set(e.target.value)} className="border-b border-muted bg-ground pb-1 text-right">
      {options.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
    </select>
  );
}

function KeyBox({ hasKey, setKey }: { hasKey: boolean; setKey: SettingsProps["setKey"] }) {
  const [key, setText] = useState("");
  if (hasKey) return <><p className="text-ok">Stored in Windows, encrypted</p><button className={link} onClick={() => void setKey(null)}>Delete key</button></>;
  return (
    <form className="flex items-end gap-4" onSubmit={(e) => { e.preventDefault(); void setKey(key).then((ok) => { if (ok) setText(""); }); }}>
      <input type="password" autoComplete="off" spellCheck={false} aria-label="Google key" placeholder="Paste here" value={key} onChange={(e) => setText(e.target.value)} className="w-64 border-b border-muted bg-transparent pb-1 text-right placeholder:text-muted focus:border-accent" />
      <button className={link} disabled={!key.trim()}>Save key</button>
    </form>
  );
}

const keyText = "While this is on, what you say and type to me goes to Google, and so does anything you ask me to look up. Simple commands such as \"open Chrome\" stay on this PC when typed. With a free key, Google may use it to improve its products.";
const shortcuts: [string, string][] = [["Ctrl+Alt+Space", "Talk to me, from any program"], ["Ctrl+Alt+H", "Show me over your work, ready to type, or hide me"], ["Ctrl+Alt+J", "Open the command center"], ["Ctrl+K", "Jump to typing, in this window"], ["Esc", "Stop me reading aloud"]];

export function Settings(p: SettingsProps) {
  const { section, go, boot, config, tasks, hasKey, setKey, save } = p;
  const google = hasKey && config.cloud_processing_enabled;
  const thinks = google ? "I talk and think with Google Gemini, and with Gemma on this PC when Google is unavailable." : boot.can_think && config.ai_enabled ? "I think with Gemma, on this PC." : "I only understand fixed phrases right now.";
  const you = (
    <>
      <Row title="Call you" about="How I address you."><Line label="Call you" value={config.owner_name} save={(v) => save({ owner_name: v })} /></Row>
      <Row title="What you do" about="One sentence, such as “a developer who makes videos”. It goes to the AI you use, to give better answers."><Line wide label="What you do" value={config.occupation} save={(v) => save({ occupation: v })} /></Row>
      <Row title="Your city" about="For the weather. Sent to Open-Meteo, a free weather service, only when you ask."><Line label="Your city" value={config.city} save={(v) => save({ city: v })} /></Row>
    </>
  );
  const googleSwitch = <Row title="Use Google" about={keyText}>{hasKey ? <Switch label="Use Google" on={config.cloud_processing_enabled} set={(on) => void save({ cloud_processing_enabled: on })} /> : <span className="text-muted">Add a key first</span>}</Row>;

  switch (section) {
    case "Start":
      return (
        <>
          <p className="pb-6">Welcome. Three short steps and I'm ready.</p>
          <Heading n={1}>Something to think with</Heading>
          <Row title={google || boot.can_think ? "Ready" : "Not ready"} about={thinks}><button className={link} onClick={() => go("AI")}>Change</button></Row>
          {!hasKey && <Row title="A natural voice" about="Free with a Google Gemini key. Make one in Google AI Studio without adding billing, then paste it here."><KeyBox hasKey={hasKey} setKey={setKey} /></Row>}
          <Heading n={2}>About you</Heading>
          {you}
          <Heading n={3}>How to call me</Heading>
          {shortcuts.slice(0, 2).map(([k, what]) => <Row key={k} title={k}><span className="text-sm">{what}</span></Row>)}
        </>
      );
    case "You":
      return <><Heading>You</Heading>{you}<Row title="Timezone" about="For reminders and the clock."><Line label="Timezone" value={config.owner_timezone} save={(v) => save({ owner_timezone: v })} /></Row></>;
    case "AI":
      return (
        <>
          <Heading>AI</Heading>
          <Row title="Right now" about={thinks} />
          <Row title="Google key" about="Kept in Windows Credential Manager. I can use it but never show it."><KeyBox hasKey={hasKey} setKey={setKey} /></Row>
          {googleSwitch}
          <Row title="Gemma on this PC" about="Understands free speech and typing without the internet. It can be wrong."><Switch label="Gemma on this PC" on={config.ai_enabled} disabled={!boot.can_think} set={(on) => void save({ ai_enabled: on })} /></Row>
        </>
      );
    case "Offline":
      return (
        <>
          <Heading>Offline</Heading>
          <p className="pb-2 text-muted">These run on this PC. They have no limits and send nothing anywhere.</p>
          <Row title="Thinking" about="Gemma 4 E2B. Uses about 2.7 GB of memory while awake, and lets go after 5 quiet minutes."><Installed yes={boot.can_think} /></Row>
          <Row title="Hearing" about="Whisper. Recordings are never saved."><Installed yes={boot.can_hear} /></Row>
          <Row title="Speaking" about="A voice that comes with Windows."><span className="text-ok">Ready</span></Row>
        </>
      );
    case "Voice":
      return (
        <>
          <Heading>Voice</Heading>
          {googleSwitch}
          <Row title="My Google voice" about="Changes from the next conversation."><Pick label="My Google voice" value={config.google_voice} set={(v) => void save({ google_voice: v })} options={[["Charon", "Charon, informative"], ["Orus", "Orus, firm"], ["Algieba", "Algieba, smooth"], ["Iapetus", "Iapetus, clear"]]} /></Row>
          <Row title="How I answer" about="Aloud I keep it short. The written version has the details."><Pick label="How I answer" value={config.answer_mode} set={(v) => void save({ answer_mode: v as Config["answer_mode"] })} options={[["both", "Speak and write"], ["speak", "Speak only"], ["write", "Write only"]]} /></Row>
          <Heading>Keys</Heading>
          {shortcuts.map(([k, what]) => <Row key={k} title={k}><span className="text-sm">{what}</span></Row>)}
        </>
      );
    case "Screen":
      return (
        <>
          <Heading>Over your desktop</Heading>
          <Row title="Where I appear" about="Drag me anywhere to choose your own spot."><Pick label="Where I appear" value={config.companion_place} set={(v) => void save({ companion_place: v })} options={[["bottom", "Bottom, in the middle"], ["bottom_right", "Bottom right"], ["top", "Top, in the middle"], ...(config.companion_place.includes(",") ? [[config.companion_place, "Where you dragged me"] as [string, string]] : [])]} /></Row>
          <Row title="Stay on your desktop" about="Off means I only appear when you call me or I have something to show. Ctrl+Alt+H hides me and brings me back."><Switch label="Stay on your desktop" on={config.companion_stays} set={(on) => void save({ companion_stays: on })} /></Row>
          <Heading>Seeing your screen</Heading>
          <p className="pb-2 text-muted">I look only when you ask, and keep no pictures. Reading happens on this PC.</p>
          <Row title="Let Google see it without asking" about="Google explains screens better than Gemma. While this is off, I ask you each time before anything on your screen goes to Google."><Switch label="Let Google see it without asking" on={config.screen_to_google} set={(on) => void save({ screen_to_google: on })} /></Row>
          <Heading>Recording</Heading>
          <p className="pb-2 text-muted">Saved in your Videos folder, under JARVIS. Never uploaded.</p>
          <Row title="Smoothness" about="More pictures per second look smoother and use more of the processor."><Pick label="Smoothness" value={String(config.recording_frames)} set={(v) => void save({ recording_frames: Number(v) })} options={[["10", "10, lightest"], ["20", "20, balanced"], ["30", "30, smoothest"]]} /></Row>
          <Row title="Record your microphone"><Switch label="Record your microphone" on={config.record_microphone} set={(on) => void save({ record_microphone: on })} /></Row>
          <Row title="Record the computer's sound"><Switch label="Record the computer's sound" on={config.record_sound} set={(on) => void save({ record_sound: on })} /></Row>
        </>
      );
    case "Connections":
      return (
        <>
          <Heading>Connections</Heading>
          <Row title="Google Gemini" about="My natural voice."><button className={link} onClick={() => go("AI")}>{hasKey ? "Connected" : "Add a key"}</button></Row>
          <Row title="Weather" about="Open-Meteo. Needs your city, no account."><button className={link} onClick={() => go("You")}>{config.city ? config.city : "Add your city"}</button></Row>
          <Row title="Git projects" about="Folders I may read Git status from. Add only projects you trust."><Folders label="Git projects" value={config.project_folders} save={(v) => save({ project_folders: v })} /><button className={`${link} mt-2`} onClick={p.chooseProjects}>Choose project folder</button></Row>
          <Row title="Files" about="Folders I may search by file name."><Folders label="Files" value={config.approved_folders} save={(v) => save({ approved_folders: v })} /></Row>
          <Heading>Accounts</Heading>
          <p className="pb-2 text-muted">I can't connect to these yet. They need a safe sign-in, which comes after this PC is cleared.</p>
          {["Google Calendar", "Gmail", "Google Drive", "GitHub", "YouTube"].map((a) => <Row key={a} title={a}><span className="text-muted">Not available yet</span></Row>)}
        </>
      );
    case "Behaviour":
      return (
        <>
          <Heading>Behaviour</Heading>
          <Row title="How much I may do alone" about="I always ask before deleting.">
            <Pick label="How much I may do alone" value={config.autonomy_mode} set={(v) => void save({ autonomy_mode: v as Config["autonomy_mode"] })} options={[["observer", "Ask before every change"], ["balanced", "Ask before deleting"]]} />
          </Row>
          <Row title="Save new memories" about="When you tell me something to keep."><Switch label="Save new memories" on={config.memory_enabled} set={(on) => void save({ memory_enabled: on })} /></Row>
          <Row title="Motion" about="How much the main screen moves."><Pick label="Motion" value={config.animation} set={(v) => void save({ animation: v as Config["animation"] })} options={[["full", "Full"], ["reduced", "Reduced"], ["off", "Off"]]} /></Row>
          <Row title="When you close this window" about="I stay in the system tray and over your desktop, so reminders and my keys still work. Choose Exit in the tray to quit." />
        </>
      );
    case "Permissions": case "Memory": case "Day":
      return <><Heading>{section}</Heading>{p.pages[section]}</>;
    case "History":
      return <><div className="flex items-baseline justify-between"><Heading>History</Heading>{tasks.length > 0 && <button className={link} onClick={p.clearHistory}>Clear history</button>}</div>{p.pages.History}</>;
    case "Usage":
      return <Usage tasks={tasks} />;
    case "About":
      return (
        <>
          <Heading>About</Heading>
          <Row title="JARVIS"><span>Version {boot.version}</span></Row>
          <Row title="Your data" about="History, tasks, memories and settings, stored only on this PC."><p className="selectable font-mono text-xs break-all">{boot.folder}</p></Row>
          <Row title="Made with" about="Gemma 4 by Google (Apache 2.0), Whisper by OpenAI (MIT), llama.cpp and whisper.cpp (MIT), KaTeX (MIT), Tauri (MIT or Apache 2.0). Weather data by Open-Meteo.com (CC BY 4.0)." />
        </>
      );
  }
}

const Heading = ({ n, children }: { n?: number; children: ReactNode }) => <h2 className="pt-2 pb-2 text-xl not-first:pt-8">{n && `${n}. `}{children}</h2>;
const Installed = ({ yes }: { yes: boolean }) => (yes ? <span className="text-ok">Ready</span> : <span className="text-warn">Files not found</span>);

function Usage({ tasks }: { tasks: Task[] }) {
  const [use, setUse] = useState<GoogleUse[]>([]);
  const [pc, setPc] = useState<Snapshot>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout>;
    api.googleUse().then(setUse, (e) => setError(String(e)));
    const read = async () => {
      if (!document.hidden) try { const s = await api.snapshot(); if (live) setPc(s); } catch (e) { if (live) setError(String(e)); }
      if (live) timer = setTimeout(read, 3000);
    };
    void read();
    return () => { live = false; clearTimeout(timer); };
  }, []);
  const minutes = (s: number) => (s < 60 ? `${s} seconds` : `${Math.round(s / 60)} minutes`);
  const gb = (b: number) => `${(b / 1024 ** 3).toFixed(1)} GB`;
  return (
    <>
      <Heading>Google</Heading>
      {error && <p role="alert" className="text-bad">{error}</p>}
      {use.length ? use.map((u) => <Row key={u.day} title={u.day}><span>{u.conversations} {u.conversations === 1 ? "conversation" : "conversations"}, {minutes(u.seconds)}</span></Row>) : <Row title="No conversations through Google yet" />}
      <Row title="Your free limit" about="Google sets it for your key and shows it in Google AI Studio, under Rate limits. I can't read it from here." />
      <Heading>This PC</Heading>
      <div data-testid="system">
        {pc && <>
          <Row title="JARVIS itself" about={`${pc.jarvis_processes} processes`}><span>{Math.round(pc.jarvis_memory / 1024 ** 2)} MB</span></Row>
          <Row title="Memory"><span>{gb(pc.memory_used)} of {gb(pc.memory_total)}</span></Row>
          {pc.drives.map((d) => <Row key={d.name} title={`Drive ${d.name.replace("\\", "")}`}><span>{gb(d.free)} free of {gb(d.total)}</span></Row>)}
        </>}
      </div>
      <Row title="Requests in your history"><span>{tasks.length >= 200 ? "200 or more" : tasks.length}</span></Row>
    </>
  );
}
