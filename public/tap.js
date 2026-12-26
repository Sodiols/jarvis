// Runs on the audio thread: turns microphone sound into 16-bit pieces of a tenth of a second.
class Tap extends AudioWorkletProcessor {
  constructor() { super(); this.piece = new Int16Array(1600); this.filled = 0; }
  process([[samples]]) {
    for (const s of samples ?? []) {
      this.piece[this.filled++] = Math.max(-1, Math.min(1, s)) * 32767;
      if (this.filled === this.piece.length) {
        this.port.postMessage(this.piece.buffer, [this.piece.buffer]);
        this.piece = new Int16Array(1600);
        this.filled = 0;
      }
    }
    return true;
  }
}
registerProcessor("tap", Tap);
