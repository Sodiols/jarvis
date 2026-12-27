# Test results

## 2026-12-28: faster without Google, and who made him

| What | Before | After | How |
|---|---|---|---|
| Spoken request without Google, from letting go of the button | about 16 s | 5.9 s | The app, computer voice |
| The same in the core, four runs after the rules were kept | 15.4 s | 4.5 to 5.1 s | Computer voice |
| Offline AI's exam, known requests | 27 of 30 | 28 of 30 | |
| Offline AI's exam, new requests | 16 of 20 | 14, 15, 16 and 16 of 20 | Differs from run to run. No false claims |
| "Who made you?" and 5 questions in unusual words, offline | "I was created by my developers" | 5 of 5 right, also "I do not know how old" he is | The AI on this PC |

The time went into reading the same rules again at every start of the offline AI, about six seconds. That Google's own models say the same about his maker was not tried: they are given the same words.

## V8.1, 2026-12-27 in the evening

**Window**: a real window made for testing, on a desktop nobody sees. **App**: the release build on such a desktop. **Pretend**: a stand-in for Google on this PC. **Real screen**: the owner's desktop while nobody used it. Nothing here used the real Google, the owner's voice, or CapCut.

### What was asked for

| Asked for | Result | How |
|---|---|---|
| The whole old app test, `npm run test:app` | All passed, for the first time since V7, with this PC's own speech recognition and AI | Real screen |
| A dialog in the way | Named with its words and buttons, nothing touched behind it, and "continue" goes on afterwards. The same when a press opens one | Window, pretend |
| Talked over | Silent after 0.19 to 0.42 s in 12 of 16 tries. The other four, always the first in a conversation, took about 1 s | App, a computer voice in a pretend microphone |
| Switching windows in the middle, or right after asking | All actions landed in the first window; the other one was not touched and stayed in front | Window, real screen, pretend |
| Recovery | A frozen program is waited for and then named. After a failure he hears what appeared instead. A refused screenshot is replaced by the window drawing itself | Window |
| A job changed while it runs | The next step already knew, and what was thought up before did not happen. In V8 no words could reach a running job | Pretend |
| V7 and V8.1 on the same data | Took turns three times with V7's own program: rights, settings and to-dos kept, no observer mode | App |
| Why the installed JARVIS was gone | It was closed in the ordinary way on 2026-12-27 at 16:03:40, four minutes after its settings were changed. Its browser part noted a clean exit, Windows noted no crash, and no test was running then | Logs |
| From a change in the window to the picture at Google | Median 0.12 s, slowest 0.16 s, 12 changes. Never more than one a second. V8 only looked once a second | Window, pretend |
| Processor for that, full-size window | 4% of one core more when nothing moves, 16% more when something always does | App |
| Talking while he looks something up | The next answer is heard at once; the result comes when nobody speaks | Pretend |
| One voice | Typed answers and corrections go to Google's voice word for word, private results and a used up allowance to Windows' voice | App, pretend |
| Work in a covered web page | Text, a button and a box in Edge, completely covered, and its picture could be read | Window |
| New wordings | 60 new sentences, then 60 more. The first batch found two wrong actions, the second three; all fixed, and 73 of the sentences are now a test | Core |

### Found on the way

- **He would have been silent for as long as his own sentence.** V8 held a checked answer back until Google calls the turn complete, and with the real Google that comes only after the time it takes to play it. The old app test noticed.
- The four faults the real screen showed, below.
- "Lower it by ten", "no, five" set the value to 5 instead of five down.
- Google was told "found one match", and never which file.

### Suites

| What | Result |
|---|---|
| Interface | 32 of 32, no type errors |
| Core | 59 library, 28 engine, 15 trust, 2 for new wordings |
| `desk.sh editor` | 29 of 29. Three failed once while the PC was overloaded. Two of those led to real fixes, one was a test window that took over 15 seconds to open |
| Random corrections | 30 of 30 right, 0 doubled, 0 false successes, 0 sent after a stop |
| `tests/v8.sh`, also with `voice`, `turns` and `loop` | Passed |
| `tests/v7.e2e.mjs`, parts 1, 2, 3, 5, 6, 7, 9, 10 | Passed |
| Offline AI's exam | 27 of 30 known requests and 16 of 20 new ones, no false claims. V8 had 28 of 30: it differs from run to run |
| Offline listening with the owner's words | "Dhanmondi" and "Supabase" are heard right; before they came out as "Indenmini" and "Superbase". One computer voice, no Bangladeshi accent. 2 s, or 5 s with the larger model |

### On the real screen

Run in quiet minutes, only in windows made for it. **All six pass on the final code**: the highlight on both monitors, a painted number (30, 20, 25), the shared view, telling the owner's hands from his, and these two:

| What | Result |
|---|---|
| A simulated owner types for 8 seconds in one window while he changes a value, fills a title, presses a button, ticks a box and chooses in a list in another | Not a letter lost, their window never lost the front. The one step that needs a key came 7.1 s after their last key, and gave them their window back |
| Another window comes forward while he types with keys | 12 of 12: no letter in the wrong window. In 4 of them he warned of up to 6 that might have gone there; none had |

It took several rounds to get there, and each found something no hidden desktop had shown:

- **Asked, then switched windows at once: he worked in the new one.** The window was chosen when Google had answered, and later still a moment too late. It is chosen now in the instant the request is accepted, and in a conversation at its first words.
- **About 20 letters landed in the other window**, in one of three switches. A change of the same day had made him go on during the moment in which Windows names no front window. He waits now until it is clear, and sends 6 letters at a time instead of 20.
- **Pressing a button behind the owner's window pulled the program to the front.** Windows' accessibility service does that. Windows' own buttons and lists are now told directly, and for the others a guard gives the window back within milliseconds.
- **"Clip 2 is selected" was shown, but the program had never heard of it**, a false success. Old lists don't tell their program, so he does.

**`npm run test:app`, the complete old app test: all passed**, with recording the screen. Its check of the keys Ctrl+Alt+J and H was left out by the test itself.

### How far from Skydive

What Skydive does comes from public pages, not from trying it.

| | Skydive on Windows | JARVIS V8.1 |
|---|---|---|
| Works while you use another window | No, it takes over the screen | Yes, for values, text, buttons and boxes. No, for keys, dragging and painted programs |
| Own pointer | Yes | No, he uses yours, and only while you don't |
| Correcting in the middle, by voice or typing | Yes | Yes |
| Moving the mouse takes over | Yes | Yes |
| Says what he couldn't confirm | Not documented | Yes |
| Seeing | Not documented | One picture a second at most, 0.12 s after a change |
| Understanding pictures and planning | OpenAI's newest models | Google's free `gemini-helium`, never measured here |
| Proven in real programs | In use by many people | **Not at all.** This is the largest gap |

## V8, 2026-12-27

Every line says how it was tried. **Window** is a real window made for testing, with its own log of what really took effect, on a desktop nobody sees. **App** is the release build on such a desktop. **Pretend** means a stand-in for Google or YouTube on this PC. Nothing here was tried with the real Google, the owner's voice, or CapCut.

### The brief's acceptance scenarios

| Scenario | Result | How |
|---|---|---|
| "Open Calculator", "Type salt and pepper" | Verified for the words and for needing no AI. Opening the real Calculator was not run again for V8 | Core |
| "Show me where contrast is" | Verified: nothing changes, it is found again after it moved, cleared by asking. A press Google asks for on such a question is refused | Window, pretend |
| Spoken change, typed correction, and the reverse | Verified: 30, 20, 25, and exposure 12, 20, 14. Each value landed once, although Google asked twice | Window, app, pretend |
| Shortest useful CapCut tutorial under ten minutes | Verified up to the browser: the search has no instructions in it, and the choice fits. Whether it plays could not be confirmed, and he says so | Pretend YouTube |
| "Actually, only Bangla tutorials" | Verified: topic and length stay, the first choice never opens, the language comes from the captions or is called uncertain | Pretend YouTube |
| 1080 by 1350, then square at 1080 | Verified: same draft, no duplicate | Window |
| Three titles into three fields | Verified: exact, also in Bangla script; the second run wrote only the missing one | Window, pretend |
| A control ignores a click, moves, or is covered | Verified for ignoring and moving: no false success, no second press without looking. Covered by a dialog: not tried in V8 | Window, pretend |
| Empty answer or lost connection after an action | Verified: one effect in five kinds of failure, over a reconnect, and after a restart in the middle of a press | Pretend |
| Interrupt, take the mouse, switch apps, stop | Verified for the stop (nothing sent afterwards, 30 of 30), the mouse and another window. Cutting off his speech by talking was not tried with a person | Window, real screen |
| Microphone or cloud not available, sharing taken back | Verified for the shared view and the muted microphone. A refused microphone was not tried in V8 | App, pretend |
| Two displays with different scaling | The highlight is right on both displays. Moving a window during an action was not tried | Real screen |

### Suites

| What | Result |
|---|---|
| Interface, `node --test tests/*.test.ts`, `tsc` | 28 of 28, no type errors |
| Core | 56 library, 28 engine and 10 trust tests passed |
| `desk.sh editor` | 20 of 20 |
| Offline AI's exam, `talks` | 28 of 30, no false claims, as before |
| `tests/v8.sh`, the companion | Passed six times in a row |
| `tests/v7.e2e.mjs`, parts 1, 2, 3, 5, 6, 7, 9, 10 | Passed. Part 4 needs the real screen |
| `tests/loop.e2e.mjs`, 60 answers opened and closed | Passed four times. **V7 froze for good in round 22**, and V8 did in round 11 before the fix |
| `npm run test:app` | Not run for V8 |

Before the changes, these failed on V7's code: a task added twice after an empty answer, "I've added flour" stored as done with nothing added, and a job without a plan stored as finished.

### Random corrections

30 rounds with random values, delays up to 0.4 s and corrections at random moments: 30 right, 0 doubled, 0 false successes, 0 sent after a stop. The first run found two faults, both fixed: a correction before the change had begun pointed at an older window, or counted from an older value.

### How long things take

This laptop, test build of the core, one test at a time, 10 rounds. Too few for a p95, so the slowest is given.

| | Median | Slowest |
|---|---|---|
| Something changes on the companion after sending (release build, 26 requests) | 8 ms | 366 ms, once; otherwise 14 ms |
| Request accepted | 8 ms | 20 ms |
| First change sent | 0.50 s | 0.51 s |
| Change read back | 1.05 s | 1.06 s |
| Correction read back | 1.08 s | 1.41 s |
| Stop: nothing more is sent | under 10 ms | under 10 ms |
| Stop, from the click to the history | 0.18 s | 0.49 s |

V7 had no exact changes to compare with. Memory and processor are the same within noise: waiting as the bar 157 MB private and 0.18% in V7, 163 MB and 0.18% in V8.

### On the real screen

Run while nobody used the computer, only in windows made for it.

| What | Result |
|---|---|
| A number painted by the program itself, 30 to 20 to 25, read from the picture | Passed, each value landed once |
| The owner's mouse is told from JARVIS's own | Passed |
| Typing stops when the mouse is moved, with exactly the letters he says and none afterwards | Passed |
| Another window comes forward in the middle of typing | Passed 5 of 5: nothing arrived in the wrong window, no key stayed down |
| Highlights on both monitors | Passed, on the control to the pixel. Whether the two have different scaling was not checked |
| Shared view: new, unchanged, and a picture with a password in it | Passed: 56 ms, 15 ms, and not shown |
| V7's `presses_and_types` in a window and a web page, `the_mouse`, `own_window` | Passed, with a bare press now reported as not confirmed |

Found here and fixed: typed letters piled up in a slow program, went on arriving after a stop, and one came out double. He now types at the pace the program shows. The cross that closes a highlight was drawn but not pressed by a test.

### Five minutes for the owner

Close the installed JARVIS first (tray, Exit). Start the new one with a folder of its own, so nothing of yours is touched:

```powershell
$env:JARVIS_DATA_DIR = "$env:TEMP\jarvis-v8-demo"; Start-Process "$PWD\src-tauri\target\try\release\jarvis.exe"
```

```powershell
Start-Process "$PWD\src-tauri\target\v8\Editor.exe" -ArgumentList "kind=slider","delay=600"
```

1. Click the test editor. Press Ctrl+Alt+H and type: `Where do I adjust the contrast on this clip?` An outline appears; its cross closes it.
2. `Lower it by ten`, and right after it: `Actually, only five down from the original. Leave exposure alone.` It ends at 25, with exposure at 12.
3. Click "Clip 2" in the editor, then type `no, only two down`. He says that the clip changed, and changes nothing.
4. `Make this design 1080 by 1350`, then `Actually, make it square at 1080`.
5. `set the contrast to 60 and the exposure to 70`, and press Stop at once.
6. `click Apply`. He says that he pressed it but can't confirm the result.

With your key added in that window's Settings, the same can be said aloud. Then try 1 and 2 in CapCut, on a copy of a project.

---

# V7

Run on 2026-12-27 on Windows 11, with the release build. "Pretend Google" is a stand-in on this PC: tests never use the owner's key.

| What | Result |
|---|---|
| Interface, `node --test tests/*.test.ts` | 26 of 26 |
| Core, `cargo test -p jarvis-core` | 39 library and 28 integration tests passed. 13 more run only by name |
| Windows and panels, `cargo test -p jarvis` | 2 of 2 |
| Offline AI's exam, `talks` | 28 of 30 right, no false claims. The run counted 27, because one question still expected the old action; the question was corrected and not run again |
| Known faults in npm packages, `npm audit` | None. The Rust packages were not checked |

## The running app, `tests/v7.e2e.mjs`

With pretend Google and a film of real hands as the camera. Parts 1 to 7 on the real screen, 8 to 10 on a desktop nobody sees.

| Part | Result |
|---|---|
| 1 A drawing opens in its own panel | Passed |
| 2 "Add another step" changes the same panel, and boxes can be asked about | Passed |
| 3 Moves, grows, full screen, pinned, tiled, closed, brought back | Passed |
| 4 A window floats live: it changes with the real one, and clicks reach the real one | Passed |
| 5 A web page floats live and can't use JARVIS's commands | Passed |
| 6 Five characters, three sizes | Passed, with the real mouse followed |
| 7 Hand window: camera light, answer in panes, camera off | Passed |
| 9 Stands still and can be clicked while something waits for a yes | Passed. Not with a real mouse |
| 10 First start, changing shortcuts, refused shortcuts, list card | Passed |

## On the real desktop

| Test | Result |
|---|---|
| `the_mouse`: things without names | Passed |
| `presses_and_types_in_a_real_window` | Passed three times in a row. Earlier failures came from the test: its old text box doesn't know Ctrl+A, and it could run together with the next one. Ticking a box failed once and not again; the cause is unknown |
| `presses_and_types_in_a_web_page` | Passed |
| `own_window`: a long job beside the owner | Passed |
| `npm run test:app`, the older full app test | Passed once with the last build, all parts but 9e. The project's rule asks for three times. 9e, pressing the shortcuts, is left out when a named build is tested |

What these runs found and what was fixed: the list card never went away by itself, and a clipboard that another program held for a moment was taken for empty, which could lose what the owner had copied.

## After the new look and the new permission rule, 2026-12-27 in the afternoon

| What | Result |
|---|---|
| Core, 39 library and 28 integration tests | Passed, with "allowed" typed and spoken, and nothing answered by JARVIS himself |
| `tests/v7.e2e.mjs`, parts 1 to 3, 5 to 7, 9 and 10, on a desktop nobody sees | Passed |
| Started the way Windows starts it | Only the companion opens |
| On the real screen: `presses_and_types` in a window and in a web page, `the_mouse`, `own_window` | Passed, asking only before Delete and Buy |
| Part 4 of `tests/v7.e2e.mjs`, the live window | Passed |
| `npm run test:app`, all parts, with the shortcuts really pressed | Passed once. The project's rule asks for three times |

## Memory and processor

The whole process tree. The working set counts shared memory more than once.

| State | Private | Working set | Processor |
|---|---|---|---|
| Command center open | 333 MB | 538 MB | 1.5% |
| Waiting on the desktop | 164 to 188 MB | 386 to 406 MB | 0.1% or less |
| One drawing open | 240 MB | 503 MB | 0.7% |
| Hand window (ready after 5.8 s) | 650 MB | 936 MB | 6.7% |
| Half a minute after closing it | 252 MB | 502 MB | 0.03% |

Fifteen panels opened and closed one after another left 15 MB behind.
