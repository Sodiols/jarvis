# Start here

## V9 work in progress (branch `v9` in `.claude/worktrees/jarvis-v7`)

Base is `d4a82d7` (GitHub master) plus the preserved wake-word work. Nothing is committed, pushed, published or installed. The local V6 folder was not touched. Full checklist: [docs/BUADIVE_PARITY.md](docs/BUADIVE_PARITY.md). Results: [docs/V9_TEST_RESULTS.md](docs/V9_TEST_RESULTS.md).

Done and tested in the provider pass (2026-12-28, after the list below):
- Provider routing is connected to chat: `core/src/cli.rs` (real ACP, Codex app-server, Claude stream-json, Grok/Pi one-shot adapters with persistent sessions, streaming, cancel, timeout, reconnect) and `core/src/provider_think.rs` (provider proposes, `ai::plan` validates, `Hands` executes with approval/verification, results go back). Changing `provider` in Settings changes the next request. No automatic fallback. BYOK keys for OpenAI/Anthropic/Gemini are stored per data folder in Windows Credential Manager through `set_provider_key`; Settings shows key state and a key box.
- Real check: installed Antigravity answered through `agy acp` (initialize, authenticate, session/new, model list, session/prompt). Its account returned a license refusal (#3501); JARVIS now reports provider refusals as failures. `provider_antigravity_real_answers_through_its_own_interface` is the ignored test (`-- --ignored provider_antigravity`).
- Not done yet: real answers from Antigravity (license blocked), other CLI providers (not installed), HTTP streaming and real BYOK calls (no keys), automatic routing, shared context across provider switches, pre-compaction, MCP server/`connect`, notch states, companion timeline, agent cursor, browser tab reuse, demo workflows, installer/updater/signing, remaining CLI commands. Engine job pause test passed 7 of 7; no race found (fixed wall-clock limits under parallel load).

Done and tested in earlier passes:
- Incremental steering: `core/src/steer.rs`, wired in `live.rs` and `engine.rs`; 7 unit tests + V8 steering integration test.
- Local visual change detection: `core/src/cv.rs`, wired in `sight::differs`; 6 unit tests.
- Nested task stack: `core/src/agenda.rs`, wired in `session.rs` and `engine.rs`; 8 agenda tests + 1 session test. Scratch resumes previous, drop previous/original, Stop clears, mid-sentence reversal replaces.
- Semantic waits: `wait_for`, `wait_gone`, `watch_id` in `tools.rs` + `intent.rs` (no real desktop test yet).
- Provider catalog: `core/src/providers.rs` (11 providers, executable + sign-in discovery, fallback models, HTTP request builders for OpenAI/Anthropic/Gemini), config fields `provider`/`provider_model`/`provider_effort`, Settings provider section, CLI `providers`/`uia-dump`/`net-check`.
- Palette tokens and 224 px sidebar in `index.css`; no screenshots.

Next implementation step (in order):
1. Wire the selected provider into chat routing (`engine.rs`/`tools.rs` chat path), preserving Google Live and local Gemma. Start with `providers::HttpProvider::complete` behind a clear provider choice and keep approval/verification rules unchanged. Add CLI/ACP adapters only with real process handling and tests.
2. Real-desktop test of semantic waits and agenda resume on a visible window, then browser tab discovery/reuse and agent cursor overlay.
3. BUADive-style notch states (166×26 idle, 342×36 active, 492×114 expanded, 5/7 lines, 14 s hold), expanded rows, agent activity view; capture real screenshots and compare before claiming visual parity.
4. Demo workflows through general tools: Paint house, Blender, Excalidraw screenshots/labels, YouTube, Google Docs/PDF, approval before external send.
5. Blender integration, MCP server/`connect`, installer/updater/signing, remaining CLI commands, long-session pre-compaction.

Checks: `CARGO_BUILD_JOBS=4 cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --lib`, `--test engine`, `--test v8`, `--test unseen`, `cargo check --manifest-path src-tauri/Cargo.toml`, `npx tsc --noEmit`, `node --test tests/*.test.ts`.

## V8.1 and earlier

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

1. Done in this pass: trial release rebuilt and `JARVIS_EXE=... npm run test:app` ALL PASSED while owner JARVIS kept running (see docs/V9_TEST_RESULTS.md). Re-run it after further changes to the app.
2. Visually review notch mode (`companion_size: notch`) and the agent cursor against BUADive reference screenshots, and verify real browser tab reuse and a real external MCP client.
3. Real BYOK/NIM call when an owner key exists; Codex/Claude install detection when installed.
4. Remaining V9 scope: Blender/CapCut/Excalidraw demo workflows, loopback HTTP MCP server + `connect`, packaging/updater/signing, remaining CLI commands (`gui`, `run`, `test-stt`, `test-mic`, `test-suite`, `arena`, `snap`, `release-keygen`, `sign-release`), real-desktop semantic wait/agenda runs.
5. Open issues: [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Evidence and separate statuses: [docs/BUADIVE_PARITY.md](docs/BUADIVE_PARITY.md), [docs/V9_TEST_RESULTS.md](docs/V9_TEST_RESULTS.md).
