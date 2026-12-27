# Test results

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
