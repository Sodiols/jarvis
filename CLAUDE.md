# JARVIS

[PROJECT_SPEC.md](PROJECT_SPEC.md) is the source of truth. Start with [PROGRESS.md](PROGRESS.md) for the current state and next step.

- All behaviour lives in `src-tauri/core` (no Tauri dependency, tested headless). `src-tauri/src/main.rs` only connects it to the window and tray. `src/` is the interface: `App.tsx` is the command center, `Companion.tsx` the small window over the desktop, which owns the voice.
- The AI (`core/src/ai.rs`) only proposes actions. To let it use a new ability, add it to `ai_tools.json` and `ai::plan`. After changing its rules or actions, rerun its exam: `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test engine -- --ignored talks --nocapture`.
- Google works the same way, spoken (`core/src/live.rs`) and typed (`core/src/google.rs`), through `engine::Reach`. Google-only actions are in `live_tools.json`. Test it with a pretend server, never with the owner's key.
- `verify` returns `seen` only for the outcome itself. Everything else is `unsure`, with words that say so. Never turn "could not verify" into "done", and never retry after `Token::touch`.
- Everything sent to another program goes through `Turn` in `input.rs`. Values are changed with `input.set` (`adjust.rs`).
- An AI's action gets its window from `Pin` in `engine.rs`. A new tool that works in a window goes into `WORKS_IN_A_WINDOW`; one that shows the owner's own things into `private`.
- A new setting goes into `NEWER` in `config.rs`, or V7 starts in observer mode. `tests/turns.e2e.mjs` checks it with the real V7.
- What the owner's words mean for the work at hand is read in `session.rs`, by grammar and not by example phrases. Voice and typing both use it.
- Everything JARVIS says or writes is in English.
- Sodiol Sayem made JARVIS. What he may say about him is in `core/src/creator.txt`, only from the public portfolio. The app must never say that a company made him.
- A new ability is one entry in `TOOLS` plus an `execute` and a `verify` arm in `core/src/tools.rs`, a phrase in `intent.rs`, and a test. Nothing may run outside `Engine::submit`; speech recognition (`Engine::hear`) only returns text.
- Pressing and typing in other programs (`core/src/input.rs`) must keep its off-limits list and go through `must_ask`.
- Never add a tool that takes a shell command or an arbitrary program path. Destructive tools always ask, in every mode. What the owner asks for in other programs doesn't (`must_ask`, `input::Harm`): don't add questions there.
- Never edit a shipped entry in `MIGRATIONS`; add one.
- Settings for things that don't exist yet are rejected by `Config::validate`. Remove a line there only when the feature works.
- The repository is public. Notes about the owner's computer belong in `SECURITY.local.md`, which is not committed. Accounts and releases need the owner's go-ahead. The owner's Google key: never ask for it, print it, or read it from Credential Manager.
- Do not commit, push or publish without the owner's say-so.

Checks: `npm test`, then `npx tauri build --no-bundle` and `npm run test:app`. Keep `CARGO_BUILD_JOBS=4`; this laptop runs short of memory. A running JARVIS locks its own exe and the shortcuts, so close it first (tray, Exit), or build a copy: `CARGO_TARGET_DIR="$PWD/src-tauri/target/try" npx tauri build --no-bundle --config '{"identifier":"com.sodiol.jarvis.try"}'` and set `JARVIS_EXE` for the app test.

Run the app test only while the owner's JARVIS is closed: it speaks aloud, and a listening JARVIS answers it.

Window tests that never touch the owner's screen: `src-tauri/core/tests/desk.sh editor` runs each on a hidden desktop of its own. Tests never open pages in the owner's browser: `Rig` catches them.

Tests that open real windows run only by name: those in `tests/screen.rs`, `works_the_real_desktop`, `presses_and_types`, `the_mouse`, `own_window`, `records`, `looks`.

`node tests/v7.e2e.mjs` drives panels, characters, sizes and the hand window. It sets `JARVIS_BESIDE`, so it runs beside the owner's JARVIS. `npm run test:app` can't. Named parts only: `JARVIS_ONLY=8`, `8h`, `8p` (memory and processor), `9` (stands still for a click), `10` (first start). What is not proven is in [KNOWN_ISSUES.md](KNOWN_ISSUES.md).
