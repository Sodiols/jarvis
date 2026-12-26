# Start here

Written 2026-12-26 when the usage limit cut the work short. Goal: [PROJECT_GOAL.md](PROJECT_GOAL.md). Checklist: [VIDEO_FEATURE_MATRIX.md](VIDEO_FEATURE_MATRIX.md). Work only in this worktree, on branch `jarvis-v7`. Another session works on `master` in the main folder, and `master` is public on GitHub. Nothing of V7 has been pushed.

## First step

The window side has **never compiled**. Two tries of `cargo check --manifest-path src-tauri/Cargo.toml` died while building other people's crates (`icu_properties`, `quick-xml`, `windows`), before reaching our code. The reason was not found; the laptop had about 3.5 GB of memory free, so try `CARGO_BUILD_JOBS=1` or 2 with other programs closed. Then expect ordinary errors in `src-tauri/src/panels.rs` and `main.rs`.

## Works and is tested

- Drawings (`src/draw.ts`, `Drawing.tsx`): flow, mind, timeline, chart, plot, sketch, diagram, solid. 7 tests, and looked at in the gallery (`npm run dev`, then `/tests/gallery/`). Never tried with the real Google.
- Voice: reconnects, takes typed words and news. Pretend Google only.
- The pointer, selected text, finding by sight, all mouse actions. Tried in a real window (`the_mouse`) with a pretend Google.
- Long jobs (`job.rs`): plan, checkpoints, pause, stop, picked up after a restart, circles, budget. Pretend Google only. Working in another window while the owner is busy has no test yet.

## Written, not tried

- `src-tauri/src/panels.rs`, `core/src/mirror.rs`, `src/Panel.tsx`: floating panels, live web pages, live windows, pictures. Unknown: whether Windows draws the live view above the page inside the panel.
- `src/Character.tsx`, the new `Companion.tsx`, `JobCard.tsx`: five characters, small and cursor size, job card, list card. They pass the type check only.
- Selecting text and pasting. Four changeable shortcuts, with Ctrl+Alt+End as the emergency stop.
- `tests/app.e2e.mjs` still expects drawings above the companion. They now open in a panel, so step 9c needs changing.

## Not started

1. Settings pages for: look, size, glass, performance, shortcuts, job limits. The settings exist in `config.rs`; no page shows them.
2. Knowledge folders (`knowledge_folders` in the settings does nothing yet).
3. Memory: "do the same for the rest", references to earlier work.
4. Hand control and air guitar (`hands_*` settings do nothing yet). MediaPipe was the candidate.
5. First steps for a new owner, hearing a voice before choosing it.
6. Performance and memory measurements, the full app test, the final audit, TEST_RESULTS.md, KNOWN_ISSUES.md, and updating PROGRESS.md, ARCHITECTURE.md and SECURITY.md.

`Config::validate` should refuse the settings of 2 and 4 until they work.

## Last test results

Interface: 15 of 15. Core, before the panel tools were added: 34 library and 26 integration tests passed. After: 35 library tests passed; the integration tests were not run again.
