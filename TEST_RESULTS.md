# Test results

Run on 2026-12-27 on Windows 11, with the release build. "Pretend Google" is a stand-in on this PC: tests never use the owner's key.

| What | Result |
|---|---|
| Interface, `node --test tests/*.test.ts` | 26 of 26 |
| Core, `cargo test -p jarvis-core` | 39 library and 28 integration tests passed. 13 more run only by name |
| Windows and panels, `cargo test -p jarvis` | 2 of 2 |
| Offline AI's exam, `talks` | 28 of 30 right, no false claims. The run counted 27, because one question still expected the old action; the question was corrected and not run again |
| Known faults in npm packages, `npm audit` | None. The Rust packages were not checked |

## The running app, `tests/v7.e2e.mjs`

On a desktop nobody sees, with pretend Google and a film of real hands as the camera.

| Part | Result |
|---|---|
| 1 A drawing opens in its own panel | Passed |
| 2 "Add another step" changes the same panel, and boxes can be asked about | Passed |
| 3 Moves, grows, full screen, pinned, tiled, closed, brought back | Passed |
| 4 A live window, and clicks through it | **Never run**: needs the real screen |
| 5 A web page floats live and can't use JARVIS's commands | Passed |
| 6 Five characters, three sizes | Passed. Following the real mouse is left out here |
| 7 Hand window: camera light, answer in panes, camera off | Passed |
| 9 Stands still and can be clicked while something waits for a yes | Passed. Not with a real mouse |
| 10 First start, changing shortcuts, refused shortcuts, list card | Passed |

## On the real desktop

| Test | Result |
|---|---|
| `the_mouse` | Passed twice |
| `presses_and_types` | **Failed three times** in V7, each time at another place, while the owner was using the computer. Not run on a quiet desktop since |
| `own_window` | **Never run** |
| `npm run test:app` (the V6 app test) | **Not run with V7** |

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
