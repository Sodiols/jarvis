import { Barge } from "./barge.ts";
import { microphone } from "./mic.ts";
import { loudness, Player } from "./player.ts";
import * as reader from "./speech.ts";
import { joined, type Called } from "./wake.ts";
import { Channel } from "@tauri-apps/api/core";
import { api } from "./api.ts";

type Event =
  | { kind: "listening" }
  | { kind: "reconnecting" }
  | { kind: "interrupted" }
  | { kind: "said"; owner: string; jarvis: string }
  | { kind: "instead"; text: string }
  | { kind: "over" }
  | { kind: "ended"; message: string | null; retry: boolean };

export interface Handlers {
  /** Windows is asking whether the microphone may be used. */
  asking: (on: boolean) => void;
  listening: () => void;
  reconnecting: () => void;
  /** The words that can be heard by now. They arrive before their sound has been played. */
  spoken: (words: string) => void;
  speaking: (on: boolean) => void;
  said: (owner: string, jarvis: string) => void;
  /** What he was about to say wasn't true. This is said instead, word for word. */
  instead: (text: string) => void;
  ended: (message: string | null, retry: boolean) => void;
}

export interface Call {
  /** How loud whoever is speaking is, from 0 to 1. */
  level: () => number;
  /** Ends what he is saying, here and at once. The conversation goes on. */
  hush: () => void;
  /** While something is read aloud, Google must not take it for the owner. */
  deafen: (on: boolean) => void;
  /** Closes or opens the microphone without ending the conversation. */
  mute: (on: boolean) => void;
  stop: () => void;
}

/** Says one line in a voice. */
export async function playVoice(name: string): Promise<void> {
  const sound = new Uint8Array(await api.voiceSample(name));
  await new Promise<void>((done) => {
    const voice = new Player((on) => { if (!on) { voice.close(); done(); } });
    voice.play(sound.buffer);
  });
}

/** Opens the microphone and a live conversation with Google. Both end together. When he was called by his name, the
    microphone is open already, and what was said since then comes first. */
export async function goLive(on: Handlers, called?: Called): Promise<Call> {
  const stream = called?.stream ?? (await microphone(on.asking));
  const ears = new AudioContext({ sampleRate: 16000 });
  const voice = new Player(on.speaking);
  const meter = ears.createAnalyser();
  meter.fftSize = 512;
  const barge = new Barge();
  // `hushed`: what still comes of the answer that was cut off stays unheard, however long that takes.
  let over = false, muted = false, deaf = false, hushed = false;
  const later = new Set<ReturnType<typeof setTimeout>>();
  const forget = () => { later.forEach(clearTimeout); later.clear(); };
  const hush = () => { if (!voice.busy) return; forget(); voice.drop(); hushed = true; };
  const end = () => {
    if (over) return false;
    over = true;
    forget();
    stream.getTracks().forEach((t) => t.stop());
    void ears.close();
    voice.close();
    return true;
  };
  try {
    await ears.audioWorklet.addModule("/tap.js");
    const tap = new AudioWorkletNode(ears, "tap", { numberOfOutputs: 0 });
    const mic = ears.createMediaStreamSource(stream);
    mic.connect(meter);
    mic.connect(tap);
    // From here on this microphone node collects by itself, so nothing is lost or sent twice.
    const before = called ? joined(called.finish()) : undefined;
    const events = new Channel<ArrayBuffer | Event>();
    events.onmessage = (e) => {
      if (over) return;
      if (e instanceof ArrayBuffer) { if (!hushed) voice.play(e); }
      else if (e.kind === "listening") on.listening();
      else if (e.kind === "reconnecting") { forget(); voice.drop(); on.reconnecting(); }
      else if (e.kind === "interrupted") { forget(); voice.drop(); hushed = false; }
      else if (e.kind === "over") hushed = false;
      else if (e.kind === "instead") { forget(); voice.drop(); on.instead(e.text); }
      else if (e.kind === "said") {
        on.said(e.owner, e.jarvis);
        const timer = setTimeout(() => { later.delete(timer); on.spoken(e.jarvis); }, voice.ahead * 1000);
        later.add(timer);
      }
      else if (end()) on.ended(e.message, e.retry);
    };
    await api.liveStart(events, !!called);
    // One at a time, so the pieces arrive in the order they were spoken.
    let sent: Promise<unknown> = before?.length ? api.liveSound(before).catch(() => {}) : Promise.resolve();
    tap.port.onmessage = ({ data }) => {
      if (over || muted) return;
      // A line that is read out can be talked over too. What was said until then isn't sent: his own voice is in it.
      const his = reader.reading();
      if (deaf && his !== null) {
        const move = barge.hear(loudness(meter), true, his);
        if (move === "cut") reader.hush(); else if (move) reader.lower(move === "duck");
      }
      if (deaf) return;
      // The owner speaks over him: he stops here, without waiting for Google to notice. The microphone hears him too, but
      // softly, because his own echo is taken out.
      const move = barge.hear(loudness(meter), voice.busy, loudness(voice.meter));
      if (move === "cut") hush(); else if (move) voice.duck(move === "duck");
      sent = sent.then(() => api.liveSound(new Uint8Array(data))).catch(() => {});
    };
  } catch (e) {
    end();
    throw e;
  }
  return {
    level: () => (over ? 0 : voice.busy ? loudness(voice.meter) : muted ? 0 : loudness(meter)),
    hush,
    deafen(on) { deaf = on; },
    mute(on) { muted = on; stream.getAudioTracks().forEach((t) => { t.enabled = !on; }); },
    stop() { if (end()) { void api.liveStop().catch(() => {}); on.ended(null, true); } },
  };
}
