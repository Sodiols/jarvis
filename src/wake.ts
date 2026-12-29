import { microphone } from "./mic.ts";

/** How many samples a piece from the microphone has: a tenth of a second. */
const PIECE = 1600;
/** Tenths of a second. His name needs less than a second; what follows can be the request itself. */
const LOOK_AT = 15, SHORTEST = 4, BEFORE = 3, SILENCE = 3;

/** How loud a piece is, from 0 to 1, on the same scale as everywhere else. */
export const loudnessOf = (piece: Int16Array) => Math.min(1, Math.sqrt(piece.reduce((sum, s) => sum + (s / 32768) ** 2, 0) / piece.length) * 6);

/**
 * Finds the first words after a silence, ten times a second. Only those are ever looked at, because that is where somebody
 * calls him; the middle of a conversation or a film costs nothing. Everything else is forgotten at once.
 */
export class Opening {
  private room = 0.02;
  private quiet = SILENCE;
  private before: Int16Array[] = [];
  private pieces: Int16Array[] = [];
  private state: "waiting" | "speaking" | "asked" | "over" = "waiting";

  /** Returns the sound to look at once it is long enough to hold his name. */
  hear(piece: Int16Array): Int16Array[] | null {
    const level = loudnessOf(piece), loud = level > Math.max(0.045, this.room * 2.6);
    // A fan or music is steady, so it becomes the room after a while. Speech falls quiet between words, which undoes that.
    this.room += (level - this.room) * (level < this.room ? 0.3 : 0.01);
    const calm = this.quiet >= SILENCE;
    this.quiet = loud ? 0 : this.quiet + 1;
    if (this.state === "waiting") {
      if (loud && calm) { this.state = "speaking"; this.pieces = [...this.before, piece]; } else this.before = [...this.before, piece].slice(-BEFORE);
      return null;
    }
    // Kept until it is known whether he was called, because the request may already follow.
    if (this.state === "asked") { if (this.pieces.length < 100) this.pieces.push(piece); return null; }
    if (this.state === "over") { if (this.quiet >= SILENCE) this.forget(); return null; }
    this.pieces.push(piece);
    if (this.pieces.length < LOOK_AT + BEFORE && this.quiet < SILENCE) return null;
    if (this.pieces.length - BEFORE - this.quiet < SHORTEST) { this.forget(); return null; }
    this.state = "asked";
    return this.pieces.slice(0, LOOK_AT + BEFORE);
  }

  /** It wasn't his name. The rest of what is being said doesn't matter either. */
  no() { this.pieces = []; this.state = this.quiet >= SILENCE ? "waiting" : "over"; if (this.state === "waiting") this.before = []; }
  /** Everything since the first word, when it was. */
  take(): Int16Array[] { const all = this.pieces; this.forget(); return all; }
  private forget() { this.pieces = []; this.before = []; this.state = "waiting"; }
}

export function joined(pieces: Int16Array[]): Uint8Array {
  const all = new Int16Array(pieces.reduce((n, p) => n + p.length, 0));
  let at = 0;
  for (const p of pieces) { all.set(p, at); at += p.length; }
  return new Uint8Array(all.buffer);
}

/** The open microphone after he was called, with what was said since. Whoever takes it closes it. */
export interface Called {
  stream: MediaStream;
  /** What was said up to now. After this nothing more is collected here. */
  finish: () => Int16Array[];
  /** Gets every further piece while it is still collected here. */
  each: (hear: (piece: Int16Array) => void) => void;
  close: () => void;
}

interface Waiting {
  asking: (on: boolean) => void;
  /** Whether these first words call him. */
  isCalled: (sound: Uint8Array) => Promise<boolean>;
  /** True while he speaks himself: he says his own name too. */
  deaf: () => boolean;
  called: (c: Called) => void;
  /** The microphone went away, such as a headset that was unplugged. */
  lost: () => void;
}

/** Waits for somebody to call him. Returns how to stop. */
export async function waitForName(on: Waiting): Promise<() => void> {
  const stream = await microphone(on.asking);
  const ears = new AudioContext({ sampleRate: 16000 });
  let over = false, given = false, last = Date.now();
  const watch = setInterval(() => { if (!over && !given && Date.now() - last > 6000) { stop(); on.lost(); } }, 2000);
  const shut = () => { clearInterval(watch); void ears.close().catch(() => {}); };
  const stop = () => { if (over) return; over = true; if (!given) { shut(); stream.getTracks().forEach((t) => t.stop()); } };
  try {
    await ears.audioWorklet.addModule("/tap.js");
    if (over) return stop;
    const tap = new AudioWorkletNode(ears, "tap", { numberOfOutputs: 0 });
    ears.createMediaStreamSource(stream).connect(tap);
    stream.getAudioTracks()[0]?.addEventListener("ended", () => { if (!over && !given) { stop(); on.lost(); } });
    const opening = new Opening();
    let further: ((piece: Int16Array) => void) | undefined;
    tap.port.onmessage = ({ data }: { data: ArrayBuffer }) => {
      last = Date.now();
      const piece = new Int16Array(data);
      if (given) return further?.(piece);
      if (over || piece.length !== PIECE) return;
      const look = opening.hear(piece);
      if (!look) return;
      if (on.deaf()) return opening.no();
      void on.isCalled(joined(look)).catch(() => false).then((yes) => {
        if (over || given) return;
        if (!yes || on.deaf()) return opening.no();
        given = true;
        const said = opening.take(), more: Int16Array[] = [];
        further = (p) => more.push(p);
        on.called({
          stream,
          each: (hear) => { said.concat(more).forEach(hear); said.length = more.length = 0; further = hear; },
          finish: () => { further = undefined; shut(); return said.concat(more); },
          close: () => { further = undefined; shut(); stream.getTracks().forEach((t) => t.stop()); },
        });
      });
    };
  } catch (e) { stop(); throw e; }
  return stop;
}

/** Listens to the rest of a request after his name: until a second of silence, or six when nothing more comes. */
export function restOfRequest(c: Called, level: (l: number) => void): Promise<Uint8Array> {
  return new Promise((done) => {
    const all: Int16Array[] = [];
    let quiet = 0, spoke = 0, room = 0.02;
    c.each((piece) => {
      all.push(piece);
      const l = loudnessOf(piece), loud = l > Math.max(0.045, room * 2.6);
      if (!loud) room += (l - room) * 0.05;
      level(l);
      quiet = loud ? 0 : quiet + 1;
      if (loud) spoke++;
      // His name alone takes under a second, so then there is time to think.
      if (quiet >= (spoke > 11 ? 10 : 55) || all.length > 300) { c.close(); done(joined(all)); }
    });
  });
}
