import { emit, listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Config } from "./api.ts";
import { goLive, type Call } from "./live.ts";
import { record, wavOf, type Recording } from "./mic.ts";
import { chime } from "./player.ts";
import { hush, speak } from "./speech.ts";
import { restOfRequest, waitForName, type Called } from "./wake.ts";
import { aloud, isActive, ready, type Mic, type Task } from "./state.ts";

const MIC_HELP = "I can't use the microphone. Allow it when asked, and check Windows Settings, Privacy, Microphone.";

/** What the voice is doing. The companion owns it and tells the command center, so there is only ever one voice. */
export interface VoiceState {
  mic: Mic;
  level: number;
  speaking: boolean;
  captions: { owner: string; jarvis: string };
  /** What he has said aloud so far, as heard. Parts of a drawing light up with it. */
  spoken: string;
  /** Google's voice can't be used until its allowance or key is sorted out. */
  googleDown: boolean;
  sending: boolean;
  /** Windows is asking whether the microphone may be used, and waits for a click. */
  asking: boolean;
  /** The conversation goes on, but the microphone is closed. */
  muted: boolean;
  /** The microphone is open, on this PC only, for somebody to call his name. */
  waiting: boolean;
}
export const SILENT: VoiceState = { mic: "off", level: 0, speaking: false, captions: { owner: "", jarvis: "" }, spoken: "", googleDown: false, sending: false, asking: false, muted: false, waiting: false };

interface Needs {
  config?: Config;
  tasks: Task[];
  canHear: boolean;
  canWake: boolean;
  hasKey: boolean;
  problem: (text: string | null) => void;
  /** A request made here was accepted. */
  accepted: (task: Task) => void;
}

/** Talking and listening. Used once, by the companion. */
export function useVoice({ config, tasks, canHear, canWake, hasKey, problem, accepted }: Needs) {
  const [state, setState] = useState(SILENT);
  const set = useCallback((change: Partial<VoiceState>) => setState((s) => ({ ...s, ...change })), []);
  const { mic, googleDown } = state;
  const mode = config?.answer_mode ?? "both";
  const paused = config?.automation_paused ?? false;
  const google = hasKey && !googleDown && (config?.cloud_processing_enabled ?? false);

  useEffect(() => { void emit("voice", state); }, [state]);
  // A command center that has just opened asks for the current state.
  const latest = useRef(state);
  latest.current = state;
  useEffect(() => {
    const off = listen("voice-ask", () => void emit("voice", latest.current));
    return () => void off.then((stop) => stop());
  }, []);

  const call = useRef<Call | null>(null);
  /** Short lines he says again and again, so that they come at once. */
  const known = useRef(new Map<string, Promise<ArrayBuffer>>());
  const own = google && (config?.own_voice ?? false), voice = config?.google_voice;
  const say = useCallback((words: string, task?: number) => {
    if (!words.trim()) return;
    const key = `${voice} ${words}`;
    let sound = own ? known.current.get(key) : undefined;
    if (own && !sound) {
      sound = api.readAloud(words, task);
      sound.catch(() => known.current.delete(key));
      if (words.length < 60) { if (known.current.size > 40) known.current.clear(); known.current.set(key, sound); }
    }
    void speak(words, (speaking) => { call.current?.deafen(speaking); set(speaking ? { speaking } : { speaking, spoken: "" }); }, (spoken) => set({ spoken }), sound?.then((s) => s.slice(0))).then((spoken) => { if (!spoken) problem("Windows has no English voice installed, so answers can't be read aloud."); });
  }, [problem, set, own, voice]);

  // Reads out what the owner asked for since this window opened. Google speaks for itself, and steps are only part of an answer.
  const [born] = useState(Date.now);
  const read = useRef(new Map<number, number>());
  useEffect(() => {
    if (mode === "write") return;
    for (const t of tasks) {
      const at = read.current.get(t.id) ?? 0;
      if (at < 0 || t.origin !== "owner" || t.created_at < born || t.tool === "stop" || t.tool === "panel") continue;
      const over = t.completed_at !== null || t.status === "AWAITING_APPROVAL";
      if (t.status === "AWAITING_APPROVAL") {
        if (at === 0) say("Shall I? Say allow, or press it.");
        read.current.set(t.id, 0.5);
        continue;
      }
      const text = aloud(t);
      const words = t.status === "CANCELLED" ? "" : ready(text, Math.floor(at), over);
      if (words) say(words, t.id);
      read.current.set(t.id, over ? -1 : Math.floor(at) + words.length);
    }
  }, [tasks, mode, say, born]);

  const attempt = useCallback(async (work: () => Promise<unknown>) => {
    problem(null);
    try { await work(); return true; } catch (e) { problem(String(e)); return false; }
  }, [problem]);

  const send = useCallback(async (request: string) => {
    set({ sending: true });
    const ok = await attempt(async () => { hush(); call.current?.hush(); const task = await api.submit(request); if (task) accepted(task); });
    set({ sending: false });
    return ok;
  }, [attempt, accepted, set]);

  /** Words that belong to the conversation: into it while talking, and as a typed request otherwise. */
  const tell = useCallback(async (words: string) => {
    if (call.current && (await api.liveText(words).catch(() => false))) return true;
    return send(words);
  }, [send]);

  // Talking through Google: one press starts it, another ends it, and the microphone stays on in between.
  useEffect(() => {
    if (mic !== "live") return;
    const timer = setInterval(() => set({ level: call.current?.level() ?? 0 }), 90);
    return () => clearInterval(timer);
  }, [mic, set]);
  const converse = (called?: Called) => {
    if (call.current) return call.current.stop();
    if (mic !== "off" || paused) return called?.close();
    hush();
    set({ mic: "connecting", captions: SILENT.captions });
    void attempt(async () => {
      try {
        call.current = await goLive({
          asking: (asking) => set({ asking }),
          listening: () => set({ mic: "live" }),
          reconnecting: () => set({ mic: "connecting" }),
          speaking: (speaking) => set({ speaking }),
          spoken: (spoken) => set({ spoken }),
          said: (owner, jarvis) => set({ captions: { owner, jarvis } }),
          instead: (text) => { if (mode !== "write") say(text); },
          ended: (message, retry) => {
            call.current = null;
            set({ mic: "off", level: 0, speaking: false, muted: false, ...(retry ? {} : { googleDown: true }) });
            // Called by his name he ends by himself when nothing more is said, which needs no explanation.
            if (message && !(called && retry && message.startsWith("It was quiet"))) problem(message);
          },
        }, called);
      } catch (e) {
        set({ mic: "off" });
        throw e instanceof DOMException ? MIC_HELP : e;
      }
    });
  };

  // Hold to talk. `held` is the truth about the key, because the microphone takes a moment to start.
  const held = useRef(false);
  const talk = useRef((_: boolean) => {});
  talk.current = (down) => {
    if (google || call.current) { if (down) converse(); return; }
    if (down === held.current) return;
    held.current = down;
    if (!down || !canHear || paused || mic !== "off") return;
    // Speaking to him interrupts his words, not his work: what follows may only correct it. The rest of an answer that is
    // still being written isn't read out any more.
    hush();
    tasks.filter((t) => t.tool === "chat" && isActive(t)).forEach((t) => read.current.set(t.id, -1));
    void attempt(async () => {
      let recording: Recording;
      try { recording = await record((asking) => set({ asking })); } catch { throw MIC_HELP; }
      void api.warm();
      set({ mic: "listening" });
      const limit = Date.now() + 110_000;
      while (held.current && Date.now() < limit) {
        set({ level: recording.level() });
        await new Promise((next) => setTimeout(next, 60));
      }
      set({ mic: "hearing" });
      const sound = await recording.stop();
      const words = sound && (await api.hear(sound));
      if (!words) throw "I didn't hear anything. Hold the button while you speak.";
      await send(words);
    }).finally(() => set({ mic: "off", level: 0 }));
  };

  // "Hey JARVIS". The microphone stays open while he has nothing else to do with it, and hears for this PC only.
  const wanted = !!config?.hey_jarvis && canWake && !paused && mic === "off";
  const awake = useRef((_: Called) => {});
  awake.current = (called) => {
    void api.companionShow(true);
    chime();
    if (google) return converse(called);
    if (!canHear) return called.close();
    void attempt(async () => {
      void api.warm();
      set({ mic: "listening" });
      const sound = await restOfRequest(called, (level) => set({ level }));
      set({ mic: "hearing" });
      const words = await api.hearCalled(wavOf(sound));
      if (words) await send(words);
    }).finally(() => set({ mic: "off", level: 0 }));
  };
  const [lost, setLost] = useState(0);
  useEffect(() => {
    if (!wanted) return;
    let over = false, stop: (() => void) | undefined, again: ReturnType<typeof setTimeout> | undefined;
    const retry = () => { set({ waiting: false }); if (!over) again = setTimeout(() => setLost((n) => n + 1), 5000); };
    void api.listenForName(true)
      .then(() => waitForName({ asking: (asking) => set({ asking }), isCalled: api.isCalled, deaf: () => latest.current.speaking, called: (c) => (over ? c.close() : awake.current(c)), lost: retry }))
      .then((s) => { if (over) return s(); stop = s; set({ waiting: true }); })
      .catch((e) => { if (over) return; if (e instanceof DOMException) { if (!lost) problem(MIC_HELP); retry(); } else problem(String(e)); });
    return () => { over = true; clearTimeout(again); stop?.(); set({ waiting: false }); };
  }, [wanted, lost, problem, set]);
  // Its memory is given back only when it is switched off, not for the moments in which he uses the microphone himself.
  const switchedOn = !!config?.hey_jarvis && !paused;
  useEffect(() => { if (config && !switchedOn) void api.listenForName(false).catch(() => {}); }, [config, switchedOn]);

  /** Ends all sound at once: what is being said, heard and recorded from the microphone. */
  const quiet = useCallback(() => { hush(); talk.current(false); call.current?.stop(); set({ speaking: false }); }, [set]);

  /** Ends his words, and leaves the conversation and the work alone. */
  const silence = useCallback(() => { hush(); call.current?.hush(); set({ speaking: false }); }, [set]);
  const mute = useCallback((on: boolean) => { call.current?.mute(on); set({ muted: on && !!call.current }); }, [set]);

  return { ...state, google, silence, mute, talk, say, send, tell, quiet, attempt, retryGoogle: useCallback(() => set({ googleDown: false }), [set]) };
}
