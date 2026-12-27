# Start here

V8 (c4e4cb5) and V8.1 are on master since 2026-12-27. State: [PROGRESS.md](PROGRESS.md). What was run: [TEST_RESULTS.md](TEST_RESULTS.md). What is open: [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Why it is built this way: [ARCHITECTURE.md](ARCHITECTURE.md), decisions 59 to 79.

## Checks

| What | How |
|---|---|
| Interface | `node --test tests/*.test.ts` and `npx tsc --noEmit` |
| Core | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core` |
| Real windows, on a desktop nobody sees | `src-tauri/core/tests/desk.sh editor` |
| The app, on a desktop nobody sees | `tests/v8.sh`, then with `tests/voice.e2e.mjs`, `tests/loop.e2e.mjs` and `tests/app.e2e.mjs` behind it. The last one speaks aloud and stops at the recording on a hidden desktop; run it as `npm run test:app` on the real one |
| Taking turns with an older version | `JARVIS_OLD=<its exe> tests/v8.sh tests/turns.e2e.mjs` |
| Real mouse and screen, while nobody needs the computer | `cargo test ... --test screen -- --ignored --test-threads=1` with `JARVIS_EDITOR` set to `src-tauri/target/v8/Editor.exe` |
| V7's app test | `JARVIS_HIDDEN=1 JARVIS_ONLY=1,2,3,5,6 node tests/v7.e2e.mjs`. Never two parts at once: they share shortcuts |

The release build is `src-tauri/target/try/release/jarvis.exe`. It was built from exactly these files.

**The real screen finds what a hidden desktop can't:** four faults on 2026-12-27. Run `--test screen` after every change to `input.rs`, `Pin` or `desktop::front`.

Run at most two of these at a time. When this laptop is overloaded, windows take over 15 seconds to open and tests fail for that alone.

## Next

1. The owner's [checklist](OWNER_CHECKLIST.md). Likely first: whether `en-IN` hears them better than `en-US` did, and how CapCut takes a number.
2. Why a spoken request takes 16 seconds without Google (KNOWN_ISSUES.md).
3. After the owner's yes to paying, and only then: a stronger model for the plans of long jobs, as described in [MODELS.md](MODELS.md).
