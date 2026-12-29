# Progress and handover

Last updated 2026-12-28.

## V9 (in progress, branch `v9` in `.claude/worktrees/jarvis-v7`)

Base: `d4a82d7678005f7bfddb6e72a8085883fb6bdb95` (same as GitHub master) plus the preserved local "Hey JARVIS" wake-word work. Backup of the working tree is in the main project folder under `.backup/`.

- **BUADive parity inventory:** [docs/BUADIVE_PARITY.md](docs/BUADIVE_PARITY.md), pinned to BUADive `fca26c6`. Results: [docs/V9_TEST_RESULTS.md](docs/V9_TEST_RESULTS.md).
- **New: incremental speech steering.** `core/src/steer.rs` reads a growing sentence and sends it on about every three words, with early dispatch for clear two-word commands, held incomplete lead-ins, held trailing words, revised hypotheses, and Stop/Hold/Prepare decisions. `live.rs` feeds it from the owner's partial transcript; `LiveHost::steer` sends partial and final deltas to the running job as news, stops or holds at once, and warms the model on filler. Tested by 7 unit tests and one V8 integration test.
- **New: local 48-tile visual change detection.** `core/src/cv.rs` builds a 96 x 54 brightness and edge picture and compares 48 tiles, with change and settle thresholds and a short trace line. `sight::differs` now uses it next to the existing fine check. Tested by 6 unit tests; not measured on the real desktop.
- **New: nested task stack and interruption.** `core/src/agenda.rs` keeps a stack of goals. New substantial requests pause the active goal; "scratch that" / "scratch this" drops the active goal and resumes the previous one; "don't do the previous task" drops the paused one; "scratch the first task" drops the original; Stop clears the stack; mid-sentence reversals and corrections replace in place. Wired through `session.rs` (`Heard::Scratch`, `DropPrevious`, `DropOriginal`, `Replace`) and `engine.rs`. Tested by 8 agenda unit tests and 1 session test.
- **New: semantic waits.** `wait_for`, `wait_gone` and `watch_id` tools in `tools.rs`, with parsing for "wait until X appears", "wait for X to disappear", "watch for X". Uses Windows UI Automation control names and text, with cancellation. Unit/compile level only; no real window test yet.
- **New: provider catalog.** `core/src/providers.rs` lists Codex, Claude Code, Antigravity, Cursor, OpenCode, Grok, Kiro, Pi, OpenAI, Anthropic and Gemini with executable discovery, login status for the CLIs that report it, fallback models, effort levels and HTTP request builders. Config stores `provider`, `provider_model` and `provider_effort`; Settings has a provider section; `providers`, `uia-dump` and `net-check` CLI commands were added. Selection is not yet wired into chat routing and no real API request was sent.
- **New: palette/sidebar pass.** `index.css` uses the close neutral palette and a 224 px sidebar; companion entry animation added. No visual verification.
- **Still open:** wiring chosen providers into chat, CLI/ACP adapters, notch and companion visual redesign with screenshots, agent cursor, browser tab reuse, Blender/CapCut/Excalidraw/Google Docs demo workflows, MCP, installer, updates and most CLI commands. The parity file lists every row.

## V8.1 (on master)

Brief: reliability, live sight, one natural voice, work beside the owner, better understanding.

- **Works beside the owner:** an AI's request keeps its window, goes on behind the owner's, and only takes the front when it needs keys or clicks and they have paused.
- **Dialogs, freezes, failures** are named, with what appeared instead. A running job can be changed.
- **Sight** follows a change in 0.12 s. The limit of one picture a second is Google's, for all its live models.
- **Voice:** one voice for talking and reading, he stops within a quarter of a second, talks while he looks something up, and knows the owner's own words.
- **V7 and V8.1 can take turns** on the same data. `runs.log` tells why he ended.
- Only the owner can settle: [OWNER_CHECKLIST.md](OWNER_CHECKLIST.md). What a better AI would cost: [MODELS.md](MODELS.md). Results: [TEST_RESULTS.md](TEST_RESULTS.md). Open: [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Reasons: [ARCHITECTURE.md](ARCHITECTURE.md), 69 to 79.

## V8 (on master)

Brief: results the owner can trust, one session for voice, typing and jobs, sight while acting, speed, a natural desktop feel.

- **Checkpoint 2: Milestones 1 to 5 are built.** What was run and what wasn't is in [TEST_RESULTS.md](TEST_RESULTS.md); what is open is in [KNOWN_ISSUES.md](KNOWN_ISSUES.md).
- New in the core: `truth.rs`, `session.rs`, `adjust.rs`, `human.rs`, `Turn` in `input.rs`. New ways to end: `UNVERIFIED` and `PARTIAL`; no migration needed. The reasons are in [ARCHITECTURE.md](ARCHITECTURE.md), decisions 59 to 68.
- Found on the way and fixed: V7 could freeze completely when panels opened and closed quickly, or a shortcut was pressed at the wrong moment, because a lock was held while a window was asked something.

## V7

JARVIS after three demo videos: floating panels, drawings, long jobs, five characters in three sizes, knowledge folders, hand control and live windows. All 45 things seen in the videos are in [VIDEO_FEATURE_MATRIX.md](VIDEO_FEATURE_MATRIX.md): 10 verified, 31 built and tested with a stand-in, 4 partly, none missing. **It is not finished**: see [KNOWN_ISSUES.md](KNOWN_ISSUES.md) for what is unproven, [TEST_RESULTS.md](TEST_RESULTS.md) for what was run, and [NEXT_SESSION.md](NEXT_SESSION.md) for the next step.

Everything below is about V6.

## V6 in short

Root causes found on 2026-12-26, all fixed:

| Problem | Cause |
|---|---|
| "Open Chrome" failed | Apps came from a list of five in the code. Chrome was not on it, for typing, voice and both AIs |
| Hindi under the core | Google was given no language for the transcript, so it guessed from the accent. JARVIS's rules also allowed Bangla |
| Typing was less clever than talking | Typed requests only ever reached Gemma on this PC |
| "I can't do that" | There were no abilities for the web, the screen, windows, recording or several steps |
| Only inside its own window | There was only one window, and it also held the microphone |

## Acceptance tests (specification section 37)

"Real" means on the owner's desktop with real programs. "Pretend Google" means against a stand-in on this PC, because tests never use the owner's key.

| Test | Status | How |
|---|---|---|
| 01 Open Chrome | COMPLETED AND VERIFIED | Real, typed, and from spoken sound (synthetic voice) through Whisper in 0.9 s |
| 02 Open VS Code | COMPLETED AND VERIFIED | Real |
| 03 Offline: Calculator | COMPLETED AND VERIFIED | Real, with no AI and no key. The network was not unplugged; the path never uses it |
| 04 Same intelligence for voice and typing | IMPLEMENTED BUT UNVERIFIED with real Google | Same actions and rules; both tested with pretend Google |
| 05 English transcript | WORKS WITH THE OWNER | The owner talked through the real Google on 2026-12-26 and the history is in English |
| 06 Companion over other programs | COMPLETED AND VERIFIED | Real: comes up without taking the keyboard. All three shortcuts pressed in the app test |
| 07 Written explanation | COMPLETED AND VERIFIED | Real window, pretend Google's words |
| 08 Google search | COMPLETED AND VERIFIED | Real: confirmed from the browser's title. Say "and explain it" for research as well |
| 09 What is on my screen | COMPLETED AND VERIFIED | Real, read on this PC and explained by Gemma. With Google: only pretend |
| 10 Show me a button | COMPLETED AND VERIFIED | Real: outline measured on Calculator's Seven, on the second, scaled screen |
| 11, 12 Recording | COMPLETED AND VERIFIED | Real: pause left out of the file, file opened and its length read back |
| 13 Several steps | COMPLETED AND VERIFIED for open and search | Real. Explaining as a third step: pretend Google |
| 14 "Explain that more simply" | COMPLETED AND VERIFIED | Pretend Google |
| 15 Interruption | COMPLETED AND VERIFIED | About 60 ms, pretend Google and Windows voice |
| 16 Google unavailable | COMPLETED AND VERIFIED | Pretend Google out of quota, busy and gone |
| 17 App not installed | COMPLETED AND VERIFIED | |
| 18 Hide JARVIS | COMPLETED AND VERIFIED | Stays as a small sign while recording, on purpose |
| 19 Stop everything | COMPLETED AND VERIFIED | |
| 20 Asks first | COMPLETED AND VERIFIED | Deleting, closing a window, and Google looking at the screen |
| 21 Keeps things after a restart | COMPLETED AND VERIFIED | A list of steps is not resumed, only reported |
| 22 Performance | Measured below | Speaking and live guidance were not measured |

## Pressing and typing in other programs

COMPLETED AND VERIFIED on 2026-12-26 with a window made for the test and a real page in a separate Chrome (five runs in a row): pressing, ticking, choosing by number, typing with read-back, keys, refusing a password field and an address bar, waiting for a yes on "Delete everything" and "Buy now", and every rule for Google with a pretend Google.

IMPLEMENTED BUT UNVERIFIED: the real Google using it, the refusal to type in VS Code's own terminal, Word and other Office programs, and the mouse click used when a control can't be pressed any other way.

## Known problems

- In VS Code, JARVIS didn't find "Open Folder", though it pressed "File". Seen on 2026-12-26, not looked into.
- Google sometimes says it did something, such as clearing a memory, without asking for the action. The offline AI has a check for this, the live voice doesn't.

## Needs the owner

1. **Google Search refuses the lookup** (seen twice on 2026-12-26), so Wikipedia answers instead. JARVIS now keeps Google's reason under Details in History: look one thing up and read it there. The live search was built from Google's documentation.
2. The tray menu, pressed by a person.
3. Real speech into the real microphone offline.
4. Record with the microphone and with the computer's sound on. Sound recording was tested once, the microphone never.
5. Live guidance ("watch my screen and guide me to ..."): IMPLEMENTED BUT UNVERIFIED.

## Not started

- Wake word. The usual ready-made models may not be used freely; needs a licence check first.
- Suggestions by itself, quiet hours, resource profiles.
- Workflows. Long jobs can be paused and are picked up after a restart since V7.
- Notes, recurring reminders, calendar, editing memories, a more natural offline voice, choosing the microphone.
- Reading a terminal or an editor's files beyond what is visible on screen.
- Accounts (Gmail, Calendar, GitHub), overnight work, installer, signing.

## Limits to know

- A window that is covered or minimized can't be read or highlighted.
- Recordings stop by themselves when less than 1 GB is free. A crash during a recording loses that file.
- "Find the ..." means files unless it plainly means the web, such as "find the official React documentation".
- Google's results come with search suggestions that Google asks apps to show. Only the sources are shown so far. Settle this before anyone else uses JARVIS.

## Measurements

Release build, whole process tree including WebView2, 2026-12-26, with the owner's other programs open:

| State | Working set | Private | Processor |
|---|---|---|---|
| Command center open | 525 MB | 288 MB | 0.7% |
| **Closed, companion waiting** (the usual state) | **399 MB** | **179 MB** | **0.0%** |
| Recording 1920x1080, 20 a second | 518 MB | 299 MB | 4.9% |

The target for idle is below 300 MB. Working set counts memory shared between the 7 processes more than once, so real use lies between the two figures: the target is met by the private figure, not by the other. Listening, speaking and live guidance were not measured.

| Speed | Target | Measured |
|---|---|---|
| Accepting a command | 200 ms | 15 to 17 ms |
| Companion appears | 300 ms | 38 ms |
| Stops speaking when interrupted | 300 ms | about 60 ms |
| Window ready after a start | 3 s | 1.2 to 2.5 s |

With the AI awake, measured 2026-12-26 on battery:

| Metric | Measured |
|---|---|
| Speech to text, short sentence | 0.8 s alone, 1.3 to 2.1 s in the app |
| Answer or action, AI awake | usually 3 to 5 s |
| First spoken request after a rest | **16 to 17 s** from letting go of the button, up from 10 to 14 s: the longer action list takes longer to read |
| Memory, whole process tree | 3.4 GB; the model is unloaded after 5 minutes |
| Right action on the 30 exam requests | 28, no false claims. A first run got 24; the rules were then improved, so these are no longer unseen |


## Tests

- `npm test`: interface state and core tests. Nothing is mocked.
- After any change to the app or its test, run it three times. On 2026-12-26 faults showed up only in some runs. Once, the folder dialog did not appear within 10 seconds; the cause is unknown and it did not return in three runs.
- `npm run test:app`: drives the built app with a throwaway data folder for about three minutes. Its windows ignore your mouse and keyboard. It speaks briefly, records the screen for a few seconds and presses the shortcuts.
- Slow or visible tests run only by name, with `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test engine -- --ignored <name> --nocapture`: `talks` (AI exam, about 2 minutes), `hears` (speech), `opens` (opens the real Calculator), `works_the_real_desktop`, `presses_and_types` (uses the keyboard for half a minute), `highlight`, `spoken_command`. In the library tests: `records` and `looks`.

## Next step

See [NEXT_SESSION.md](NEXT_SESSION.md).
