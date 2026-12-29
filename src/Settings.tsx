import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { playVoice } from "./live.ts";
import { api, frontendBuildMs, type Boot, type Config, type GoogleUse, type ProviderHealth, type ProviderModel, type ProviderStatus, type Snapshot } from "./api.ts";
import { Character, CHARACTERS } from "./Character.tsx";
import { Mcp } from "./McpSettings.tsx";
import type { CoreState, Task } from "./state.ts";

/** What belongs to the owner, and how JARVIS behaves. */
export const YOURS = ["History", "Day", "Memory", "Knowledge"] as const;
export const SETTINGS = ["Start", "You", "Look", "Voice", "AI", "Providers", "Offline", "Keys", "Screen", "Hands", "Connections", "MCP", "Permissions", "Behaviour", "Usage", "About"] as const;
export type Section = (typeof YOURS)[number] | (typeof SETTINGS)[number];

const link = "link";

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
  ask: (request: string) => void;
  pages: Record<"Permissions" | "Memory" | "Day" | "History" | "Knowledge" | "Hands", ReactNode>;
}

function Row({ title, about, children }: { title: string; about?: ReactNode; children?: ReactNode }) {
  return (
    <div className="row">
      <div><p>{title}</p>{about && <p className="mt-0.5 text-[13px] text-muted">{about}</p>}</div>
      {children && <div>{children}</div>}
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
      className={`line-field ${wide ? "w-96" : "w-56"}`}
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
      className="line-field w-96 font-mono text-xs"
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
    <select aria-label={label} value={value} onChange={(e) => set(e.target.value)} className="line-field">
      {options.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
    </select>
  );
}

/** "ctrl+alt+h" as people write it. */
export const keysText = (keys: string) => keys.split("+").map((k) => k[0]!.toUpperCase() + k.slice(1)).join("+");

/** Takes the next keys pressed. The core decides whether they can be used. */
function Keys({ label, value, save }: { label: string; value: string; save: (v: string) => Promise<boolean> }) {
  const [asking, setAsking] = useState(false);
  return (
    <button className={`btn ${asking ? "btn-main" : ""}`} aria-label={`${label}: ${keysText(value)}. Press to change.`}
      onClick={() => setAsking(true)} onBlur={() => setAsking(false)}
      onKeyDown={(e) => {
        if (!asking || e.key === "Tab") return;
        e.preventDefault(); e.stopPropagation();
        if (e.key === "Escape") return setAsking(false);
        if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return;
        const last = e.code.replace(/^(Key|Digit|Arrow)/, "").toLowerCase();
        setAsking(false);
        void save([e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", last].filter(Boolean).join("+"));
      }}>
      {asking ? "Press the new keys" : keysText(value)}
    </button>
  );
}

export const TRY = ["Visually explain how a black hole works", "What is this?", "Float this window", "Remind me in 20 minutes to stretch", "Open YouTube", "What is on my screen?"];

const SIZES: [Config["companion_size"], string, string][] = [["full", "Bar", "A bar with everything on it. Answers open above it."], ["small", "Small", "Only the character, with a speech bubble. Tools show when you point at him."], ["cursor", "At the mouse", "Follows your mouse and never gets in the way of a click."], ["notch", "Notch", "A dynamic notch at the top of the screen. Expands into the conversation, plan, tools and reply."]];

/** Choosing who he is. The one under the mouse shows how he moves. */
function Looks({ value, set }: { value: Config["companion_look"]; set: (v: Config["companion_look"]) => void }) {
  const [over, setOver] = useState<string>();
  const [act, setAct] = useState<CoreState>("LISTENING");
  useEffect(() => {
    if (!over) return;
    const all: CoreState[] = ["LISTENING", "THINKING", "SPEAKING", "EXECUTING", "AWAITING_AUTHORIZATION"];
    const timer = setInterval(() => setAct((a) => all[(all.indexOf(a) + 1) % all.length]!), 1500);
    return () => clearInterval(timer);
  }, [over]);
  return (
    <div role="radiogroup" aria-label="Character" className="looks">
      {CHARACTERS.map((c) => (
        <button key={c.id} role="radio" aria-checked={c.id === value} onClick={() => set(c.id)} onMouseEnter={() => setOver(c.id)} onMouseLeave={() => setOver(undefined)} onFocus={() => setOver(c.id)} onBlur={() => setOver(undefined)}>
          <Character look={c.id} size={104} state={over === c.id ? act : "READY"} level={over === c.id && act !== "THINKING" ? 0.45 : 0} />
          <strong>{c.name}</strong>
          <span>{c.about}</span>
        </button>
      ))}
    </div>
  );
}

/** Says one line in a voice, so it can be chosen by ear. */
function Hear({ voice }: { voice: string }) {
  const [state, setState] = useState<"" | "busy" | string>("");
  return <><button className={link} disabled={state === "busy"} onClick={() => { setState("busy"); playVoice(voice).then(() => setState(""), (e) => setState(String(e))); }}>{state === "busy" ? "One moment" : "Hear it"}</button>{state && state !== "busy" && <p className="text-sm text-warn">{state}</p>}</>;
}

function KeyBox({ hasKey, setKey }: { hasKey: boolean; setKey: SettingsProps["setKey"] }) {
  const [key, setText] = useState("");
  if (hasKey) return <><p className="text-ok">Stored in Windows, encrypted</p><button className={link} onClick={() => void setKey(null)}>Delete key</button></>;
  return (
    <form className="flex items-center gap-2" onSubmit={(e) => { e.preventDefault(); void setKey(key).then((ok) => { if (ok) setText(""); }); }}>
      <input type="password" autoComplete="off" spellCheck={false} aria-label="Google key" placeholder="Paste here" value={key} onChange={(e) => setText(e.target.value)} className="line-field w-64" />
      <button className="btn btn-main" disabled={!key.trim()}>Save key</button>
    </form>
  );
}

const keyText = "While this is on, what you say and type to me goes to Google, and so does anything you ask me to look up. Simple commands such as \"open Chrome\" stay on this PC when typed. With a free key, Google may use it to improve its products.";
const VOICES: [string, string][] = [["Charon", "Charon, informative"], ["Orus", "Orus, firm"], ["Algieba", "Algieba, smooth"], ["Iapetus", "Iapetus, clear"], ["Puck", "Puck, upbeat"], ["Fenrir", "Fenrir, lively"], ["Kore", "Kore, firm"], ["Aoede", "Aoede, breezy"]];

interface TestState { testing: boolean; ok?: boolean; model?: string; latency_ms?: number; error?: string | null; at_ms?: number }

function Providers({ config, save }: { config: Config; save: (change: Partial<Config>) => Promise<boolean> }) {
  const [list, setList] = useState<ProviderStatus[]>([]);
  const [health, setHealth] = useState<Record<string, ProviderHealth>>({});
  const [problem, setProblem] = useState("");
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [models, setModels] = useState<Record<string, ProviderModel[]>>({});
  const [modelsError, setModelsError] = useState<Record<string, string>>({});
  const asked = useRef<Record<string, string>>({});
  const [testStates, setTestStates] = useState<Record<string, TestState>>({});
  const [batch, setBatch] = useState<{ running: boolean; done: number; total: number; summary: string }>({ running: false, done: 0, total: 0, summary: "" });
  const [now, setNow] = useState(Date.now());
  const enabled = (id: string) => !config.disabled_providers.includes(id);
  const applyHealth = (list: ProviderHealth[]) => setHealth(Object.fromEntries(list.map((h) => [h.id, h])));
  const refresh = () => { api.providers().then(setList, (e) => setProblem(String(e))); api.providerHealth().then(applyHealth, (e) => setProblem(String(e))); };

  useEffect(() => {
    void refresh();
    const off = listen("providers", () => void refresh());
    return () => { void off.then((stop) => stop()); };
  }, []);
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(timer); }, []);
  // Reads each provider's model list once after a key is stored. It never runs during render.
  useEffect(() => {
    for (const p of list) {
      if (p.command !== "http" || !p.key_set || !enabled(p.id)) continue;
      const stamp = `${p.id}:${p.key_set}`;
      if (models[p.id] || asked.current[p.id] === stamp) continue;
      asked.current[p.id] = stamp;
      void api.providerModels(p.id).then(
        (m) => { setModels((mm) => ({ ...mm, [p.id]: m })); setModelsError((e) => { const next = { ...e }; delete next[p.id]; return next; }); },
        (e) => { setModelsError((err) => ({ ...err, [p.id]: String(e) })); setModels((mm) => ({ ...mm, [p.id]: p.models })); },
      );
    }
  }, [list, config.disabled_providers, models]);

  const testOne = async (id: string): Promise<boolean> => {
    const label = list.find((p) => p.id === id)?.label ?? id;
    setTestStates((t) => ({ ...t, [id]: { testing: true } }));
    setProblem("");
    try {
      const r = await api.testProvider(id);
      setTestStates((t) => ({ ...t, [id]: { testing: false, ok: r.ok, model: r.model, latency_ms: r.latency_ms, error: r.error, at_ms: Date.now() } }));
      if (!r.ok) setProblem(`${label}: ${r.error || "The test failed."}`);
      return r.ok;
    } catch (e) {
      const why = String(e);
      setTestStates((t) => ({ ...t, [id]: { testing: false, ok: false, error: why, at_ms: Date.now() } }));
      setProblem(`${label}: ${why}`);
      return false;
    } finally {
      void api.providerHealth().then(applyHealth, () => {});
    }
  };
  const testAll = async () => {
    const targets = list.filter((p) => p.command === "http" && p.key_set && enabled(p.id));
    if (!targets.length) { setProblem("No enabled provider has a saved key to test."); return; }
    setProblem("");
    setBatch({ running: true, done: 0, total: targets.length, summary: "" });
    let done = 0;
    let ok = 0;
    await Promise.all(targets.map(async (p) => {
      const passed = await testOne(p.id);
      done += 1;
      if (passed) ok += 1;
      setBatch({ running: true, done, total: targets.length, summary: "" });
    }));
    setBatch({ running: false, done, total: targets.length, summary: `Tested ${done} providers: ${ok} connected, ${done - ok} failed.` });
  };
  const saveKey = (id: string, key: string | null) => api.setProviderKey(id, key).then(() => {
    setDraft((d) => ({ ...d, [id]: "" }));
    setModels((m) => { const next = { ...m }; delete next[id]; return next; });
    setModelsError((m) => { const next = { ...m }; delete next[id]; return next; });
    setTestStates((t) => { const next = { ...t }; delete next[id]; return next; });
    delete asked.current[id];
    void refresh();
  }, (e) => setProblem(String(e)));
  const toggleEnabled = (id: string, on: boolean) => {
    const next = on ? config.disabled_providers.filter((x) => x !== id) : [...config.disabled_providers, id];
    void save({ disabled_providers: next });
  };
  const cardList = list.filter((p) => p.command === "http");
  return (
    <>
      <Row title="Provider routing" about="Manual uses the provider chosen below. Automatic picks by the request.">
        <Pick label="Provider routing" value={config.provider_routing} set={(v) => void save({ provider_routing: v as Config["provider_routing"] })} options={[["manual", "Manual"], ["auto", "Automatic"]]} />
      </Row>
      <Row title="Free only" about="When on, only free providers and free models are used.">
        <Switch label="Free only" on={config.free_only} set={(on) => void save({ free_only: on })} />
      </Row>
      <Row title="Test all providers" about="Sends one harmless request to each enabled provider that has a saved key.">
        <div className="flex items-center gap-3">
          <button className="btn btn-main" disabled={batch.running} onClick={() => void testAll()}>{batch.running ? `Testing ${batch.done}/${batch.total}...` : "Test All Providers"}</button>
          <span role="status" aria-live="polite" className="text-xs text-muted">{batch.running ? `Testing connection... ${batch.done} of ${batch.total} done` : batch.summary}</span>
        </div>
      </Row>
      {problem && <p role="alert" className="text-bad">{problem}</p>}
      <div className="grid gap-4 mt-4">
        {cardList.map((p) => {
          const h: Partial<ProviderHealth> = health[p.id] || {};
          const ts = testStates[p.id];
          const testing = ts?.testing === true;
          const ms = testing ? null : (h.latency_ms ?? (ts?.ok ? ts.latency_ms : null));
          const lastOkMs = h.last_success_ms ?? (ts?.ok ? ts.at_ms : null);
          const lastOk = lastOkMs ? new Date(lastOkMs).toLocaleString() : "never";
          const cooldown = h.cooldown_until_ms && h.cooldown_until_ms > now ? `${Math.ceil((h.cooldown_until_ms - now) / 1000)}s` : "none";
          const disabled = !enabled(p.id);
          const msList = (models[p.id] ?? p.models);
          const currentModel = config.provider === p.id ? (config.provider_model || msList[0]?.id || "") : (msList[0]?.id || "");
          const options = !currentModel || msList.some((m) => m.id === currentModel) ? msList : [{ id: currentModel, name: currentModel, description: "", supported_efforts: [] }, ...msList];
          const status = disabled ? "Disabled" : testing ? "testing" : (h.status && h.status !== "unknown" ? h.status : (p.key_set ? "ready" : "no key"));
          const statusClass = disabled ? "text-muted" : testing ? "text-accent" : (status === "ok" ? "text-ok" : ["error", "cooldown", "rate_limited"].includes(status) ? "text-bad" : "text-muted");
          return (
            <div key={p.id} className="rounded-xl border border-border p-4 space-y-2" data-testid={`provider-card-${p.id}`}>
              <div className="flex items-center justify-between">
                <strong>{p.label}</strong>
                <span className={statusClass} data-testid={`provider-status-${p.id}`}>{status}</span>
              </div>
              <p className="text-xs text-muted">{p.command === "http" ? (p.key_set ? "Key stored in Windows, encrypted" : "Needs your own API key") : (p.installed ? "Installed" : "Not installed")} · {p.protocol}</p>
              {p.command === "http" && (
                <div className="flex items-center gap-2 flex-wrap">
                  {p.key_set ? (
                    <>
                      <span className="text-xs text-muted">Key: ••••••••</span>
                      <button className={link} onClick={() => void saveKey(p.id, null)}>Delete key</button>
                    </>
                  ) : (
                    <form className="flex items-center gap-2" onSubmit={(e) => { e.preventDefault(); void saveKey(p.id, draft[p.id] ?? ""); }}>
                      <input type="password" autoComplete="off" spellCheck={false} aria-label={`${p.label} key`} placeholder="Paste API key" value={draft[p.id] ?? ""} onChange={(e) => setDraft((d) => ({ ...d, [p.id]: e.target.value }))} className="line-field w-48" />
                      <button className="btn btn-main" disabled={!(draft[p.id] ?? "").trim()}>Save key</button>
                    </form>
                  )}
                </div>
              )}
              <div className="flex items-center gap-2 flex-wrap">
                <span className="text-xs">Enabled</span>
                <Switch label={`Enable ${p.label}`} on={enabled(p.id)} set={(on) => toggleEnabled(p.id, on)} disabled={p.command === "http" ? !p.key_set : !p.installed} />
                <button className={link} disabled={p.command === "http" ? (!p.key_set || (config.free_only && !p.free) || !enabled(p.id)) : (!p.installed || !enabled(p.id))} onClick={() => void save({ provider: p.id, provider_model: (msList[0]?.id ?? "") })}>{config.provider === p.id ? "Selected" : "Use"}</button>
                <button className={link} disabled={testing || (p.command === "http" ? (!p.key_set || !enabled(p.id)) : (!p.installed || !enabled(p.id)))} onClick={() => void testOne(p.id)}>{testing ? "Testing..." : "Test"}</button>
              </div>
              <div role="status" aria-live="polite" data-testid={`provider-test-${p.id}`} className="text-xs">
                {testing ? <span className="text-accent">Testing connection...</span>
                  : ts && ts.ok ? <span className="text-ok" data-testid={`provider-result-${p.id}`}>Connected · Model: {ts.model || "default"} · {ts.latency_ms} ms · Last success: {new Date(lastOkMs ?? ts.at_ms ?? Date.now()).toLocaleString()}</span>
                  : ts && !ts.ok ? <span className="text-bad" data-testid={`provider-result-${p.id}`}>Test failed: {ts.error || "The provider did not answer."}</span>
                  : <span className="text-muted">Not tested in this session.</span>}
              </div>
              {msList.length > 0 && (
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="text-xs">Model</span>
                  <select aria-label={`${p.label} model`} value={currentModel} onChange={(e) => void save({ provider: p.id, provider_model: e.target.value })} className="line-field">
                    {options.map((m) => <option key={m.id} value={m.id}>{m.name || m.id}</option>)}
                  </select>
                </div>
              )}
              {modelsError[p.id] && <p className="text-xs text-warn">Model list could not be read: {modelsError[p.id]} Showing the built-in list.</p>}
              {config.provider === p.id && p.supports_effort && p.effort_levels.length > 0 && (
                <div className="flex items-center gap-2">
                  <span className="text-xs">Reasoning effort</span>
                  <select aria-label={`${p.label} reasoning effort`} value={config.provider_effort} onChange={(e) => void save({ provider_effort: e.target.value })} className="line-field">
                    {p.effort_levels.map((e) => <option key={e} value={e}>{e[0]!.toUpperCase() + e.slice(1)}</option>)}
                  </select>
                </div>
              )}
              <div className="grid grid-cols-2 gap-2 text-xs text-muted" data-testid={`provider-health-${p.id}`}>
                <div>Latency: {testing ? "testing..." : ms != null ? `${ms} ms` : "not measured"}</div>
                <div>Last success: {lastOk}</div>
                <div>Rate limit: {h.rate_limited ? "limited" : "none"}</div>
                <div>Cooldown: {cooldown}</div>
                {h.remaining_quota && <div>Quota: {h.remaining_quota}</div>}
                {h.last_error && <div className="col-span-2 text-bad">{h.last_error}</div>}
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}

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

  const looks = <Looks value={config.companion_look} set={(v) => void save({ companion_look: v, google_voice: CHARACTERS.find((c) => c.id === v)!.voice })} />;
  const voiceRow = <Row title="My Google voice" about="Each character starts with one of his own. Changes from the next conversation."><Pick label="My Google voice" value={config.google_voice} set={(v) => void save({ google_voice: v })} options={VOICES.some(([v]) => v === config.google_voice) ? VOICES : [[config.google_voice, config.google_voice], ...VOICES]} />{hasKey && <div className="mt-1"><Hear voice={config.google_voice} /></div>}</Row>;
  const ownVoice = <Row title="One voice" about="I read typed answers in my Google voice too, about a second later than Windows' voice would. Your lists, notes, files and screen are always read by Windows' voice, on this PC."><Switch label="One voice" on={config.own_voice} set={(on) => void save({ own_voice: on })} /></Row>;
  const myWords = <Row title="Words I should know" about="Names and words you say often, with commas between them. They help me hear you right, here and at Google."><Line wide label="Words I should know" value={config.my_words} save={(v) => save({ my_words: v })} placeholder="Rahim, Dhanmondi, a project name" /></Row>;
  const seeing = <Row title="Let Google see your screen without asking" about="Google explains screens better than Gemma, and finds buttons without names. While this is off, I ask you each time before anything on your screen goes to Google."><Switch label="Let Google see it without asking" on={config.screen_to_google} set={(on) => void save({ screen_to_google: on })} /></Row>;
  const watching = <Row title="Show Google your window while we talk" about="Google then sees the window you are using as it changes, up to one picture a second, and only during a conversation. Never password managers, windows that hide themselves, or pictures that seem to show a password. I say so for as long as it lasts."><Switch label="Show Google your window while we talk" on={config.screen_live} set={(on) => void save({ screen_live: on })} /></Row>;
  const pointer = <Row title="Pointer speed" about="How fast the mouse travels when I move it."><Pick label="Pointer speed" value={String(config.pointer_speed)} set={(v) => void save({ pointer_speed: Number(v) })} options={[["50", "Calm"], ["100", "Normal"], ["200", "Quick"], ...(["50", "100", "200"].includes(String(config.pointer_speed)) ? [] : [[String(config.pointer_speed), `${config.pointer_speed}%`] as [string, string]])]} /></Row>;
  const keys = ([["key_talk", "Talk to me", "From any program."], ["key_ask", "Type to me", "Shows me over your work, ready to type, or hides me."], ["key_open", "Open the command center", ""], ["key_stop", "Stop everything", "At once: talking, jobs, the mouse and recording."]] as const).map(([k, title, about]) => <Row key={k} title={title} about={about}><Keys label={title} value={config[k]} save={(v) => save({ [k]: v })} /></Row>);

  const startRow = <Row title="Start with Windows" about="I take my place on your desktop when you sign in. This window stays closed."><Switch label="Start with Windows" on={config.automatic_startup_enabled} set={(on) => void save({ automatic_startup_enabled: on })} /></Row>;

  switch (section) {
    case "Look":
      return (
        <>
          <Heading>Who I am</Heading>
          {looks}
          <Heading>How large I am</Heading>
          <div role="radiogroup" aria-label="Size" className="looks">
            {SIZES.map(([v, name, about]) => <button key={v} role="radio" aria-checked={config.companion_size === v} onClick={() => void save({ companion_size: v })}><strong>{name}</strong><span>{about}</span></button>)}
          </div>
          <Heading>How I move</Heading>
          <Row title="Motion" about="Off also shows drawings all at once."><Pick label="Motion" value={config.animation} set={(v) => void save({ animation: v as Config["animation"] })} options={[["full", "Full"], ["reduced", "Reduced"], ["off", "Off"]]} /></Row>
          <Row title="Glass" about="What lies behind a floating panel shines through, blurred. For panels opened from now on."><Switch label="Glass" on={config.glass} set={(on) => void save({ glass: on })} /></Row>
          <Row title="Performance" about="Automatic goes easy when the battery is below 30%. Low draws fewer pictures a second, without glass."><Pick label="Performance" value={config.performance} set={(v) => void save({ performance: v as Config["performance"] })} options={[["auto", "Automatic"], ["full", "Always full"], ["low", "Low"]]} /></Row>
        </>
      );
    case "Keys":
      return (
        <>
          <Heading>Keys that work everywhere</Heading>
          {keys}
          <Heading>In my own windows</Heading>
          <Row title="Ctrl+K"><span className="text-sm">Jump to typing</span></Row>
          <Row title="Esc"><span className="text-sm">Stop me reading aloud, or close a panel</span></Row>
        </>
      );
    case "Start":
      return (
        <>
          <Heading>Welcome</Heading>
          <p className="text-muted">A few short steps and I'm ready. You can change all of it later.</p>
          <Heading>Who I am</Heading>
          {looks}
          <Heading>Something to think with</Heading>
          <Row title={google || (boot.can_think && config.ai_enabled) ? "Ready" : "Not ready"} about={thinks}><button className={link} onClick={() => go("AI")}>Change</button></Row>
          {!hasKey && <Row title="A natural voice" about="Free with a Google Gemini key. Make one in Google AI Studio without adding billing, then paste it here."><KeyBox hasKey={hasKey} setKey={setKey} /></Row>}
          {hasKey && voiceRow}
          <Heading>What I may see</Heading>
          {seeing}
          <Row title="Your microphone" about="On only while you talk to me, and you always see that I'm listening. Windows asks the first time." />
          <Row title="Your camera" about="Never on by itself. Only for hand control, which you switch on yourself."><button className={link} onClick={() => go("Hands")}>Hands</button></Row>
          <Heading>About you</Heading>
          {you}
          <Heading>How to call me</Heading>
          {keys.slice(0, 2)}
          {startRow}
          <Heading>What I can do</Heading>
          <p className="pb-2 text-muted">Say one of these, or press it.</p>
          <div className="flex flex-wrap gap-2">{TRY.map((t) => <button key={t} className="btn" onClick={() => p.ask(t)}>{t}</button>)}</div>
          {!config.set_up && <button className="btn btn-main mt-8" onClick={() => void save({ set_up: true })}>I'm ready</button>}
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
          <Heading>Providers</Heading>
          <p className="pb-2 text-muted">Vendor programs already on this PC, and HTTP providers with your own key. JARVIS never reads their sign-in files.</p>
          <Row title="Manage providers" about="Open the AI providers dashboard."><button className={link} onClick={() => go("Providers")}>Open</button></Row>
        </>
      );
    case "Providers":
      return (
        <>
          <Heading>AI providers</Heading>
          <p className="pb-2 text-muted">Gemini, Groq, OpenRouter and local Gemma. Keys stay in Windows Credential Manager. Test each provider before use.</p>
          <Providers config={config} save={save} />
        </>
      );
    case "Offline":
      return (
        <>
          <Heading>Offline</Heading>
          <p className="pb-2 text-muted">These run on this PC. They have no limits and send nothing anywhere.</p>
          <Row title="Thinking" about="Gemma 4 E2B. Uses about 2.7 GB of memory while awake, and lets go after 5 quiet minutes."><Installed yes={boot.can_think} /></Row>
          <Row title="Hearing" about="Whisper. Recordings are never saved."><Installed yes={boot.can_hear} /></Row>
          <Row title="Listen more carefully" about="Uses the larger model: about three seconds slower, and better with accents and names. Only for listening without Google."><Switch label="Listen more carefully" on={config.careful_hearing} set={(on) => void save({ careful_hearing: on })} /></Row>
          <Row title="Speaking" about="A voice that comes with Windows."><span className="text-ok">Ready</span></Row>
        </>
      );
    case "Voice":
      return (
        <>
          <Heading>Voice</Heading>
          {googleSwitch}
          {voiceRow}
          <Row title="Hey JARVIS" about={`Say “Hey JARVIS” and your request, from anywhere in the room. For that the microphone stays open. What it hears is checked on this PC and forgotten at once; only after my name do I listen${google ? ", and then your voice goes to Google as usual" : ""}. Off while this PC is locked. Anybody who says it can wake me, also on television.`}>{boot.can_wake ? <Switch label="Hey JARVIS" on={config.hey_jarvis} set={(on) => void save({ hey_jarvis: on })} /> : <Installed yes={false} />}</Row>
          {ownVoice}
          {myWords}
          <Row title="How I answer" about="Aloud I keep it short. The written version has the details."><Pick label="How I answer" value={config.answer_mode} set={(v) => void save({ answer_mode: v as Config["answer_mode"] })} options={[["both", "Speak and write"], ["speak", "Speak only"], ["write", "Write only"]]} /></Row>
        </>
      );
    case "Screen":
      return (
        <>
          <Heading>Over your desktop</Heading>
          <Row title="Where I appear" about="Drag me anywhere to choose your own spot."><Pick label="Where I appear" value={config.companion_place} set={(v) => void save({ companion_place: v })} options={[["bottom", "Bottom, in the middle"], ["bottom_right", "Bottom right"], ["top", "Top, in the middle"], ...(config.companion_place.includes(",") ? [[config.companion_place, "Where you dragged me"] as [string, string]] : [])]} /></Row>
          <Row title="Stay on your desktop" about={`Off means I only appear when you call me or I have something to show. ${keysText(config.key_ask)} hides me and brings me back.`}><Switch label="Stay on your desktop" on={config.companion_stays} set={(on) => void save({ companion_stays: on })} /></Row>
          <Heading>Seeing your screen</Heading>
          <p className="pb-2 text-muted">I look only when you ask, and keep no pictures. Reading happens on this PC.</p>
          {seeing}
          {watching}
          {pointer}
          <Heading>Recording</Heading>
          <p className="pb-2 text-muted">Saved in your Videos folder, under JARVIS. Never uploaded.</p>
          <Row title="Smoothness" about="More pictures per second look smoother and use more of the processor."><Pick label="Smoothness" value={String(config.recording_frames)} set={(v) => void save({ recording_frames: Number(v) })} options={[["10", "10, lightest"], ["20", "20, balanced"], ["30", "30, smoothest"]]} /></Row>
          <Row title="Record your microphone"><Switch label="Record your microphone" on={config.record_microphone} set={(on) => void save({ record_microphone: on })} /></Row>
          <Row title="Record the computer's sound"><Switch label="Record the computer's sound" on={config.record_sound} set={(on) => void save({ record_sound: on })} /></Row>
        </>
      );
    case "MCP":
      return <Mcp />;
    case "Connections":
      return (
        <>
          <Heading>Connections</Heading>
          <Row title="Google Gemini" about="My natural voice."><button className={link} onClick={() => go("AI")}>{hasKey ? "Connected" : "Add a key"}</button></Row>
          <Row title="Weather" about="Open-Meteo. Needs your city, no account."><button className={link} onClick={() => go("You")}>{config.city ? config.city : "Add your city"}</button></Row>
          <Row title="Git projects" about="Folders I may read Git status from. Add only projects you trust."><Folders label="Git projects" value={config.project_folders} save={(v) => save({ project_folders: v })} /><button className={`${link} mt-2`} onClick={p.chooseProjects}>Choose project folder</button></Row>
          <Row title="Files" about="Folders I may search by file name."><Folders label="Files" value={config.approved_folders} save={(v) => save({ approved_folders: v })} /></Row>
        </>
      );
    case "Behaviour":
      return (
        <>
          <Heading>Behaviour</Heading>
          <Row title="How much I may do alone" about="What you ask for, I do. I always ask before deleting, paying, or sending something you didn't tell me to send.">
            <Pick label="How much I may do alone" value={config.autonomy_mode} set={(v) => void save({ autonomy_mode: v as Config["autonomy_mode"] })} options={[["observer", "Ask before every change"], ["balanced", "Ask when it matters"]]} />
          </Row>
          <Row title="Save new memories" about="When you tell me something to keep."><Switch label="Save new memories" on={config.memory_enabled} set={(on) => void save({ memory_enabled: on })} /></Row>
          <Row title="Actions in one long job" about="When they are used up, the job stops where it is, and you can let it go on."><Pick label="Actions in one long job" value={String(config.job_steps)} set={(v) => void save({ job_steps: Number(v) })} options={[...new Set([40, 80, 150, 300, 500, config.job_steps])].sort((a, b) => a - b).map((n) => [String(n), String(n)])} /></Row>
          <Row title="Longest time for a job"><Pick label="Longest time for a job" value={String(config.job_minutes)} set={(v) => void save({ job_minutes: Number(v) })} options={[...new Set([10, 30, 60, 120, 240, config.job_minutes])].sort((a, b) => a - b).map((n) => [String(n), `${n} minutes`])} /></Row>
          {startRow}
          <Row title="When you close this window" about="I stay in the system tray and over your desktop, so reminders and my keys still work. Choose Exit in the tray to quit." />
        </>
      );
    case "Permissions": case "Memory": case "Day": case "Knowledge": case "Hands":
      return <><Heading>{section}</Heading>{p.pages[section]}</>;
    case "History":
      return <><div className="flex items-center justify-between"><Heading>History</Heading>{tasks.length > 0 && <button className={link} onClick={p.clearHistory}>Clear history</button>}</div>{p.pages.History}</>;
    case "Usage":
      return <Usage tasks={tasks} />;
    case "About":
      return (
        <>
          <Heading>About</Heading>
          <Row title="JARVIS"><span>Version {boot.version}</span></Row>
          <Row title="Application build" about="When this JARVIS executable was built."><span data-testid="build-app">{boot.build_ms ? new Date(boot.build_ms).toLocaleString() : "unknown"}</span></Row>
          <Row title="Interface build" about="When this interface bundle was built. It should be close to the application build time."><span data-testid="build-ui">{frontendBuildMs ? new Date(frontendBuildMs).toLocaleString() : "unknown"}</span></Row>
          <Row title="Created by" about="Full-stack developer from Sylhet, Bangladesh."><button type="button" className={link} onClick={() => void api.openLink("https://sodiol-sayem.vercel.app").catch(() => {})}>Sodiol Sayem</button></Row>
          <Row title="Your data" about="History, tasks, memories and settings, stored only on this PC."><p className="selectable font-mono text-xs break-all">{boot.folder}</p></Row>
          <Row title="Built with" about="Gemma 4 by Google (Apache 2.0), Whisper by OpenAI (MIT), llama.cpp and whisper.cpp (MIT), KaTeX (MIT), Tauri (MIT or Apache 2.0). Weather data by Open-Meteo.com (CC BY 4.0)." />
        </>
      );
  }
}

const Heading = ({ children }: { children: ReactNode }) => <h2>{children}</h2>;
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
