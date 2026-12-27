# Start here

V8 is committed on `jarvis-v7`, not pushed and not installed. What it is for: results the owner can trust, and one session for voice, typing and jobs. State: [PROGRESS.md](PROGRESS.md). What was run: [TEST_RESULTS.md](TEST_RESULTS.md). What is open: [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Why it is built this way: [ARCHITECTURE.md](ARCHITECTURE.md), decisions 59 to 68.

## Checks

| What | How |
|---|---|
| Interface | `node --test tests/*.test.ts` and `npx tsc --noEmit` |
| Core | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core` |
| Real windows, on a desktop nobody sees | `src-tauri/core/tests/desk.sh editor` |
| The app, on a desktop nobody sees | `tests/v8.sh`, then `tests/v8.sh tests/loop.e2e.mjs` |
| Real mouse and screen, while nobody needs the computer | `cargo test ... --test screen -- --ignored --test-threads=1` with `JARVIS_EDITOR` set to `src-tauri/target/v8/Editor.exe` |
| V7's app test | `JARVIS_HIDDEN=1 JARVIS_ONLY=1,2,3,5,6 node tests/v7.e2e.mjs`. Never two parts at once: they share shortcuts |

The release build is `src-tauri/target/try/release/jarvis.exe`. It was built from exactly these files.

## Next

1. The owner's five minutes (end of TEST_RESULTS.md), with the real key and CapCut.
2. `npm run test:app`, with the installed JARVIS closed. It was not run for V8.
3. Whatever those two show. Likely first: how CapCut takes a number, and the loudness for cutting him off.
