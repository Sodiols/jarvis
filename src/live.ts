import { Channel } from "@tauri-apps/api/core";
import { api } from "./api.ts";

type Event =
  | { kind: "listening" }
  | { kind: "reconnecting" }
  | { kind: "interrupted" }
  | { kind: "said"; owner: string; jarvis: string }
  | { kind: "ended"; message: string | null; retry: boolean };

export interface Handlers {
  listening: () => void;
  reconnecting: () => void;
  /** The words that can be heard by now. They arrive before their sound has been played. */
  spoken: (words: string) => void;
  speaking: (on: boolean) => void;
  said: (owner: string, jarvis: string) => void;
  ended: (message: string | null, retry: boolean) => void;
}

export interface Call {
  /** How loud whoever is speaking is, from 0 to 1. */
  level: () => number;
  stop: () => void;
}

/** Plays his voice in order, and can drop the rest at once when he is interrupted. */
class Voice {
  private context = new AudioContext({ sampleRate: 24000 });
  readonly meter = this.context.createAnalyser();
  private playing = new Set<AudioBufferSourceNode>();
  private next = 0;
  private speaking: (on: boolean) => void;
  constructor(speaking: (on: boolean) => void) { this.speaking = speaking; this.meter.fftSize = 512; this.meter.connect(this.context.destination); }
  play(pcm: ArrayBuffer) {
    const samples = Float32Array.from(new Int16Array(pcm, 0, pcm.byteLength >> 1), (s) => s / 32768);
    if (!samples.length) return;
    const sound = this.context.createBuffer(1, samples.length, 24000);
    sound.copyToChannel(samples, 0);
    const source = this.context.createBufferSource();
    source.buffer = sound;
    source.connect(this.meter);
    this.next = Math.max(this.next, this.context.currentTime + 0.05);
    source.start(this.next);
    this.next += sound.duration;
    if (!this.playing.size) this.speaking(true);
    this.playing.add(source);
    source.onended = () => { this.playing.delete(source); if (!this.playing.size) this.speaking(false); };
  }
  drop() {
    for (const s of this.playing) { s.onended = null; s.stop(); }
    if (this.playing.size) this.speaking(false);
    this.playing.clear();
    this.next = 0;
  }
  /** Seconds of sound still to be played. */
  get ahead() { return this.playing.size ? Math.max(0, this.next - this.context.currentTime) : 0; }
  get busy() { return this.playing.size > 0; }
  close() { this.drop(); void this.context.close(); }
}

/** Says one line in a voice. */
export async function playVoice(name: string): Promise<void> {
  const sound = new Uint8Array(await api.voiceSample(name));
  await new Promise<void>((done) => {
    const voice = new Voice((on) => { if (!on) { voice.close(); done(); } });
    voice.play(sound.buffer);
  });
}

function loudness(meter: AnalyserNode): number {
  const samples = new Float32Array(meter.fftSize);
  meter.getFloatTimeDomainData(samples);
  return Math.min(1, Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length) * 6);
}

/** Opens the microphone and a live conversation with Google. Both end together. */
export async function goLive(on: Handlers): Promise<Call> {
  // Echo cancelling keeps him from hearing, and interrupting, himself.
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  const ears = new AudioContext({ sampleRate: 16000 });
  const voice = new Voice(on.speaking);
  const meter = ears.createAnalyser();
  meter.fftSize = 512;
  let over = false;
  const later = new Set<ReturnType<typeof setTimeout>>();
  const forget = () => { later.forEach(clearTimeout); later.clear(); };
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
    const events = new Channel<ArrayBuffer | Event>();
    events.onmessage = (e) => {
      if (over) return;
      if (e instanceof ArrayBuffer) voice.play(e);
      else if (e.kind === "listening") on.listening();
      else if (e.kind === "reconnecting") { forget(); voice.drop(); on.reconnecting(); }
      else if (e.kind === "interrupted") { forget(); voice.drop(); }
      else if (e.kind === "said") {
        on.said(e.owner, e.jarvis);
        const timer = setTimeout(() => { later.delete(timer); on.spoken(e.jarvis); }, voice.ahead * 1000);
        later.add(timer);
      }
      else if (end()) on.ended(e.message, e.retry);
    };
    await api.liveStart(events);
    // One at a time, so the pieces arrive in the order they were spoken.
    let sent: Promise<unknown> = Promise.resolve();
    tap.port.onmessage = ({ data }) => { if (!over) sent = sent.then(() => api.liveSound(new Uint8Array(data))).catch(() => {}); };
  } catch (e) {
    end();
    throw e;
  }
  return {
    level: () => (over ? 0 : loudness(voice.busy ? voice.meter : meter)),
    stop() { if (end()) { void api.liveStop().catch(() => {}); on.ended(null, true); } },
  };
}
