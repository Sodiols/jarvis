const RATE = 16000;

export interface Recording {
  /** How loud it is right now, from 0 to 1. */
  level: () => number;
  /** Switches the microphone off and returns the sound as a WAV file, or null if it was too short to hold speech. */
  stop: () => Promise<Uint8Array | null>;
}

/** Opens the microphone. `asking` is true while Windows shows its own question about it, which only the owner can answer. */
export async function microphone(asking: (on: boolean) => void): Promise<MediaStream> {
  const known = await navigator.permissions.query({ name: "microphone" }).catch(() => undefined);
  if (known?.state !== "granted") asking(true);
  try {
    // Echo cancelling keeps him from hearing, and interrupting, himself.
    return await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
  } finally { asking(false); }
}

/** Switches the microphone on. The sound stays in memory and is never saved. */
export async function record(asking: (on: boolean) => void): Promise<Recording> {
  const stream = await microphone(asking);
  const context = new AudioContext({ sampleRate: RATE });
  const meter = context.createAnalyser();
  meter.fftSize = 512;
  context.createMediaStreamSource(stream).connect(meter);
  const samples = new Float32Array(meter.fftSize);
  const recorder = new MediaRecorder(stream);
  const pieces: Blob[] = [];
  recorder.ondataavailable = (e) => pieces.push(e.data);
  recorder.start();
  return {
    level() {
      meter.getFloatTimeDomainData(samples);
      return Math.min(1, Math.sqrt(samples.reduce((sum, x) => sum + x * x, 0) / samples.length) * 6);
    },
    async stop() {
      const ended = new Promise((done) => { recorder.onstop = done; });
      if (recorder.state !== "inactive") recorder.stop();
      await ended;
      stream.getTracks().forEach((t) => t.stop());
      try {
        const sound = await context.decodeAudioData(await new Blob(pieces).arrayBuffer());
        return sound.duration < 0.3 ? null : wav(sound.getChannelData(0));
      } catch (e) {
        // Released too quickly for the recorder to have written anything.
        if (new Blob(pieces).size < 1000) return null;
        throw e;
      } finally {
        void context.close();
      }
    },
  };
}

/** Wraps 16-bit sound at 16 kHz as WAV. */
export const wavOf = (pcm: Uint8Array) => wav(Float32Array.from(new Int16Array(pcm.buffer, pcm.byteOffset, pcm.byteLength >> 1), (s) => s / 32768));

/** Wraps samples between -1 and 1 as 16-bit mono WAV. */
export function wav(samples: Float32Array): Uint8Array {
  const bytes = new Uint8Array(44 + samples.length * 2);
  const view = new DataView(bytes.buffer);
  const word = (at: number, text: string) => bytes.set(new TextEncoder().encode(text), at);
  word(0, "RIFF"); view.setUint32(4, bytes.length - 8, true); word(8, "WAVEfmt ");
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, RATE, true); view.setUint32(28, RATE * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
  word(36, "data"); view.setUint32(40, samples.length * 2, true);
  samples.forEach((s, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, s)) * 32767, true));
  return bytes;
}
