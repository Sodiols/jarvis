# Checklist for the owner

These need your own voice, your Google key, your ears or your programs, so no test on this PC could settle them. About 25 minutes. Tick what works, and write down what doesn't, with the time: `runs.log` and the history help to find it.

**Before you start.** Close the installed JARVIS (tray, Exit). Start the new one with a folder of its own, so that nothing of yours is touched. In PowerShell, from the project's folder:

```powershell
$env:JARVIS_DATA_DIR = "$env:TEMP\jarvis-v81-demo"; Start-Process "$PWD\src-tauri\target\try\release\jarvis.exe"
```

Add your Google key yourself in its Settings, AI. It is kept under this folder's name, apart from the installed one's. Use copies of projects, never the originals.

## 1. Your voice (needs the key, a microphone and ears)

- [ ] Settings, Voice, **Words I should know**: enter five names you say often. Talk to him with those names in it. Are they written right under the core?
- [ ] Say ten ordinary requests in your normal way of speaking. Count how many are written word for word. V8 listened for American English, V8.1 for Indian English first, because Google knows no Bangladeshi English. **If it got worse, say so: it is one line to undo** (`languageCodes` in `live.rs`).
- [ ] Without Google (switch it off in Settings, AI), hold the talk button and say the same ten requests. Then switch on Settings, Offline, **Listen more carefully** and say them again. Is it worth the three extra seconds?
- [ ] Pause for half a second in the middle of a sentence. Does he wait? He takes 0.6 seconds of quiet for the end now; Google's own value is about 0.8.
- [ ] Ask for something long ("tell me about the sea") and talk over him, once loudly and once quietly. Does he stop within half a second?
- [ ] Cough, clap and put a cup down while he talks. He may get quieter for a moment, but must go on.
- [ ] The same with your loudspeakers turned up, and with headphones.
- [ ] Type a request while not talking. The answer comes in his Google voice, about a second later than before. Is that better than Windows' voice right away? The switch is **One voice** in Settings, Voice.
- [ ] Is it the same voice as when he talks? Both are called the same at Google, but they come from two services.
- [ ] Ask "what are my tasks". This one is read by Windows' voice on purpose, because it is yours.

## 2. Google (needs the key)

- [ ] Say: "Look up today's news about Dhaka", and go on right away: "and how are you?" He should answer the second while he looks for the first.
- [ ] Settings, Screen, **Show Google your window while we talk** on. Talk, switch to another program, and ask "what am I looking at now?" The sign "Google sees this window" must be there the whole time.
- [ ] Mute the microphone for three minutes while talking. He ends the conversation himself and says why.
- [ ] After a day of use: does he often say that the free allowance is used up? Then read [MODELS.md](MODELS.md).

## 3. Your programs (on copies)

- [ ] **CapCut:** open a copy of a project, select a clip. "Where do I adjust the contrast?", "lower it by ten", "actually, only five down from the original, leave exposure alone". Is the number right in CapCut itself, and not only in what he says?
- [ ] **CapCut**, if a number doesn't take: how do you change it by hand? A click, a double click, or dragging?
- [ ] **Canva** in the browser: "make this design 1080 by 1350", then "actually, make it square".
- [ ] A long form or a sheet: start a job that fills ten fields, then **work on in another window**. Your window should never lose its place while you type. If it does, note the program.
- [ ] While that job runs: "change the job: only the first five".
- [ ] Switch to another program right after asking for something with several steps. All steps must land in the first one.

## 4. Stopping (do this one in any case)

- [ ] While he types or moves the mouse, move the mouse yourself. He lets go at once.
- [ ] Ctrl+Alt+End while he works and talks. Everything ends.

## 5. When it is good enough to install

- [ ] V7 and V8.1 can use the same data and take turns, tested with your V7's own program file. Even so, copy the folder `%APPDATA%\com.sodiol.jarvis` before the first start.
- [ ] Your go-ahead for installing, and for pushing.
