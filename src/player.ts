/** Plays 16-bit sound at 24 kHz in order, and can drop the rest at once when he is interrupted. */
export class Player {
  private context = new AudioContext({ sampleRate: 24000 });
  readonly meter = this.context.createAnalyser();
  private loudness = this.context.createGain();
  private playing = new Set<AudioBufferSourceNode>();
  private next = 0;
  private speaking: (on: boolean) => void;
  constructor(speaking: (on: boolean) => void) { this.speaking = speaking; this.meter.fftSize = 512; this.meter.connect(this.loudness); this.loudness.connect(this.context.destination); }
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
  /** Lowers his voice the moment somebody else starts, before it is clear whether they mean him. */
  duck(on: boolean) { this.loudness.gain.setTargetAtTime(on ? 0.12 : 1, this.context.currentTime, on ? 0.015 : 0.12); }
  drop() {
    const playing = [...this.playing];
    this.playing.clear();
    this.next = 0;
    this.duck(false);
    for (const s of playing) { s.onended = null; s.stop(); }
    // Last, because whoever hears this may close the player.
    if (playing.length) this.speaking(false);
  }
  /** Seconds of sound still to be played. */
  get ahead() { return this.playing.size ? Math.max(0, this.next - this.context.currentTime) : 0; }
  get busy() { return this.playing.size > 0; }
  close() { this.drop(); void this.context.close(); }
}

/** Two soft notes: he heard his name. */
export function chime() {
  const context = new AudioContext(), now = context.currentTime;
  [660, 990].forEach((pitch, i) => {
    const note = context.createOscillator(), soft = context.createGain(), at = now + i * 0.09;
    note.frequency.value = pitch;
    soft.gain.setValueAtTime(0, at);
    soft.gain.linearRampToValueAtTime(0.09, at + 0.015);
    soft.gain.exponentialRampToValueAtTime(0.0005, at + 0.22);
    note.connect(soft).connect(context.destination);
    note.start(at); note.stop(at + 0.24);
  });
  setTimeout(() => void context.close(), 700);
}

export function loudness(meter: AnalyserNode): number {
  const samples = new Float32Array(meter.fftSize);
  meter.getFloatTimeDomainData(samples);
  return Math.min(1, Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length) * 6);
}
