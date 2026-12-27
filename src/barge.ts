/** What to do with his voice while somebody may be speaking over it. */
export type Move = "duck" | "restore" | "cut" | null;

/** In how many of the last tenths of a second somebody must be heard before he stops. A cough or a door is shorter, and
    between two words there is a short gap. */
const FOR = 3, OF = 5;
/** Tenths of a second of quiet after which he goes on as loud as before. */
const CALM = 3;

/**
 * Notices that the owner speaks over him, from the loudness of the microphone, ten times a second. How loud is loud
 * enough depends on the room, which is measured while he is silent, and on how loud he is himself: a little of his own
 * voice always comes back through the microphone.
 */
export class Barge {
  private room = 0.03;
  private last: boolean[] = [];
  private calm = 0;
  private ducked = false;
  /** How loud he was a moment ago. */
  private echo = 0;

  /** The loudness that counts as somebody speaking right now. */
  need(his: number) { return Math.min(0.4, Math.max(0.08, this.room * 2.6 + his * 0.18)); }

  hear(level: number, playing: boolean, his: number): Move {
    if (!playing) {
      // Speech is loud and comes and goes; the room is what is left between words.
      this.room += (level - this.room) * (level < this.room ? 0.3 : 0.015);
      const was = this.ducked;
      this.last = [];
      this.calm = this.echo = 0;
      this.ducked = false;
      return was ? "restore" : null;
    }
    // Lowered, he also comes back through the microphone more softly, a moment later.
    const now = this.ducked ? his * 0.15 : his;
    const loud = level > this.need(Math.max(now, this.echo));
    this.echo = now;
    this.last = [...this.last, loud].slice(-OF);
    if (loud) {
      this.calm = 0;
      if (this.last.filter(Boolean).length >= FOR) { this.last = []; this.ducked = false; return "cut"; }
      if (!this.ducked) { this.ducked = true; return "duck"; }
      return null;
    }
    if (++this.calm >= CALM) {
      this.last = [];
      this.calm = 0;
      if (this.ducked) { this.ducked = false; return "restore"; }
    }
    return null;
  }
}
