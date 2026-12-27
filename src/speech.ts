import { loudness, Player } from "./player.ts";

/** Counts up on every hush, so speech still waiting for a voice knows it is no longer wanted. */
let turn = 0;
/** Lines are read one after another, whichever voice reads them. */
let line: Promise<unknown> = Promise.resolve();
let player: Player | undefined;
/** Right after a start Windows takes a moment to list its voices, and until then there seem to be none. */
let voices: Promise<SpeechSynthesisVoice[]> | undefined;

function installed(): Promise<SpeechSynthesisVoice[]> {
  const now = speechSynthesis.getVoices();
  if (now.length) return Promise.resolve(now);
  return (voices ??= new Promise((done) => {
    const finish = () => { clearTimeout(limit); speechSynthesis.removeEventListener("voiceschanged", finish); voices = undefined; done(speechSynthesis.getVoices()); };
    const limit = setTimeout(finish, 5000);
    speechSynthesis.addEventListener("voiceschanged", finish);
  }));
}

/** Reads text aloud after anything already being read. `sound` is the text in his own voice, when it can be had; without it
    a voice installed in Windows reads it. False when there is none. */
export function speak(text: string, onChange: (speaking: boolean) => void, onWord?: (soFar: string) => void, sound?: Promise<ArrayBuffer>): Promise<boolean> {
  const mine = turn;
  const own = sound?.catch(() => null);
  const said = line.then(async () => {
    const pcm = await own;
    if (mine !== turn) return true;
    if (!pcm?.byteLength) return windows(text, mine, onChange, onWord);
    await new Promise<void>((done) => {
      const seconds = pcm.byteLength / 48000, from = Date.now();
      // Google doesn't say when each word comes, so its place is worked out from the time.
      const timer = setInterval(() => { const part = Math.min(1, (Date.now() - from) / 1000 / seconds); onWord?.(text.slice(0, text.lastIndexOf(" ", Math.ceil(part * text.length)) + 1 || undefined)); }, 90);
      const voice = player = new Player((on) => { onChange(on); if (!on) { clearInterval(timer); if (player === voice) player = undefined; voice.close(); done(); } });
      voice.play(pcm);
    });
    return true;
  });
  line = said.catch(() => {});
  return said;
}

/** Only voices installed in Windows are used: online ones would send the text away. */
async function windows(text: string, mine: number, onChange: (speaking: boolean) => void, onWord?: (soFar: string) => void): Promise<boolean> {
  const local = (await installed()).filter((v) => v.localService);
  if (mine !== turn) return true;
  const voice = local.find((v) => v.lang === "en-GB") ?? local.find((v) => v.lang.startsWith("en"));
  if (!voice) return false;
  const words = new SpeechSynthesisUtterance(text);
  words.voice = voice;
  await new Promise<void>((done) => {
    words.onstart = () => onChange(true);
    words.onboundary = (e) => onWord?.(text.slice(0, e.charIndex + (e.charLength || 0)));
    words.onend = words.onerror = () => { onChange(false); done(); };
    speechSynthesis.speak(words);
  });
  return true;
}

/** How loud he is reading right now in his own voice, and null when he isn't. */
export const reading = () => (player?.busy ? loudness(player.meter) : null);
/** Lowers that voice for a moment. */
export const lower = (on: boolean) => player?.duck(on);

export const hush = () => { turn++; speechSynthesis.cancel(); player?.drop(); };
