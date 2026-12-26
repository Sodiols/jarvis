/** Counts up on every hush, so speech still waiting for a voice knows it is no longer wanted. */
let turn = 0;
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

/** Reads text aloud after anything already being read. Only voices installed in Windows are used: online ones would send the text away. */
export async function speak(text: string, onChange: (speaking: boolean) => void, onWord?: (soFar: string) => void): Promise<boolean> {
  const mine = turn;
  const local = (await installed()).filter((v) => v.localService);
  if (mine !== turn) return true;
  const voice = local.find((v) => v.lang === "en-GB") ?? local.find((v) => v.lang.startsWith("en"));
  if (!voice) return false;
  const words = new SpeechSynthesisUtterance(text);
  words.voice = voice;
  words.onstart = () => onChange(true);
  words.onboundary = (e) => onWord?.(text.slice(0, e.charIndex + (e.charLength || 0)));
  words.onend = words.onerror = () => { if (!speechSynthesis.pending) onChange(false); };
  speechSynthesis.speak(words);
  return true;
}

export const hush = () => { turn++; speechSynthesis.cancel(); };
