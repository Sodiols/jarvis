/** The sounds of the strings in the air, made here and not recorded. Everything goes through one limiter, so five
 * strings at once are never louder than one. */
export const SOUNDS = ["Guitar", "Harp", "Synth", "Bass", "Metal"] as const;
export type Sound = (typeof SOUNDS)[number];

export class Strings {
  private c = new AudioContext();
  private out = this.c.createDynamicsCompressor();
  private gain = this.c.createGain();
  private made = new Map<string, AudioBuffer>();
  constructor() { this.gain.gain.value = 0.5; this.out.threshold.value = -14; this.out.ratio.value = 14; this.gain.connect(this.out).connect(this.c.destination); }

  /** A plucked string: a burst of noise going round in a loop that dulls it a little each time. */
  private pluck(hz: number, dull: number, seconds: number): AudioBuffer {
    const key = `${hz.toFixed(1)} ${dull}`, old = this.made.get(key);
    if (old) return old;
    const rate = this.c.sampleRate, n = Math.max(2, Math.round(rate / hz)), buffer = this.c.createBuffer(1, Math.round(rate * seconds), rate), d = buffer.getChannelData(0), loop = Float32Array.from({ length: n }, () => Math.random() * 2 - 1);
    for (let i = 0, at = 0; i < d.length; i++, at = (at + 1) % n) { const next = (at + 1) % n; d[i] = loop[at]!; loop[at] = (loop[at]! * (1 - dull) + loop[next]! * dull) * 0.9965; }
    if (this.made.size > 60) this.made.delete(this.made.keys().next().value!);
    this.made.set(key, buffer);
    return buffer;
  }

  play(sound: Sound, hz: number, hard: number) {
    if (this.c.state === "suspended") void this.c.resume();
    const c = this.c, now = c.currentTime, level = c.createGain(), loud = 0.35 + Math.min(1, hard) * 0.65;
    const one = (buffer: AudioBuffer, to: AudioNode, rate = 1) => { const s = c.createBufferSource(); s.buffer = buffer; s.playbackRate.value = rate; s.connect(to); s.start(now); };
    if (sound === "Synth") {
      const tone = c.createBiquadFilter(); tone.type = "lowpass"; tone.Q.value = 7;
      tone.frequency.setValueAtTime(hz * 9, now); tone.frequency.exponentialRampToValueAtTime(hz * 1.6, now + 0.7);
      for (const off of [-7, 0, 7]) { const o = c.createOscillator(); o.type = "sawtooth"; o.frequency.value = hz; o.detune.value = off; o.connect(tone); o.start(now); o.stop(now + 1.6); }
      level.gain.setValueAtTime(0, now); level.gain.linearRampToValueAtTime(loud * 0.22, now + 0.015); level.gain.exponentialRampToValueAtTime(0.001, now + 1.5);
      tone.connect(level);
    } else if (sound === "Metal") {
      const bend = c.createWaveShaper(), box = c.createBiquadFilter(), drive = c.createGain();
      bend.curve = Float32Array.from({ length: 1024 }, (_, i) => Math.tanh((i / 512 - 1) * 26)); bend.oversample = "2x";
      box.type = "lowpass"; box.frequency.value = 3600; drive.gain.value = 1.6;
      const low = hz > 200 ? hz / 2 : hz;
      // A root, a fifth and an octave: the chord that survives this much bending.
      one(this.pluck(low, 0.42, 3), drive); one(this.pluck(low, 0.42, 3), drive, 1.4983); one(this.pluck(low, 0.42, 3), drive, 2);
      drive.connect(bend).connect(box).connect(level);
      level.gain.setValueAtTime(loud * 0.32, now); level.gain.exponentialRampToValueAtTime(0.001, now + 2.6);
    } else {
      const [dull, seconds, rate] = sound === "Harp" ? [0.2, 3.5, 2] : sound === "Bass" ? [0.5, 2.5, 0.5] : [0.5, 3, 1];
      one(this.pluck(hz, dull!, seconds!), level, rate);
      level.gain.value = loud * (sound === "Bass" ? 1 : 0.7);
    }
    level.connect(this.gain);
  }

  /** The small sounds of grabbing and letting go. */
  click(high = false) {
    if (this.c.state === "suspended") void this.c.resume();
    const o = this.c.createOscillator(), g = this.c.createGain(), now = this.c.currentTime;
    o.type = "triangle"; o.frequency.setValueAtTime(high ? 1500 : 900, now); o.frequency.exponentialRampToValueAtTime(high ? 700 : 320, now + 0.045);
    g.gain.setValueAtTime(0.16, now); g.gain.exponentialRampToValueAtTime(0.001, now + 0.06);
    o.connect(g).connect(this.out); o.start(now); o.stop(now + 0.07);
  }
  close() { void this.c.close(); }
}

/** Tells a clap from talking and music: sudden, much louder than just before, sharp, and over at once. */
export class Clap {
  private calm = 0.01;
  private peak: { at: number; loud: number } | null = null;
  private quiet = 0;
  /** `loud` is the sound's strength and `sharp` the share of high tones in it, both from 0 to 1. */
  hears(loud: number, sharp: number, at: number): boolean {
    const before = this.calm;
    this.calm += (loud - this.calm) * (loud > this.calm ? 0.03 : 0.12);
    if (this.peak) {
      if (loud < this.peak.loud * 0.4) { const short = at - this.peak.at < 160; this.peak = null; if (short && at > this.quiet) { this.quiet = at + 900; return true; } }
      else if (at - this.peak.at > 200) this.peak = null;
      return false;
    }
    if (at > this.quiet && loud > 0.2 && loud > before * 5 && sharp > 0.25) this.peak = { at, loud };
    return false;
  }
}
