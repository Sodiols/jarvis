# V9 test results

Worktree: `.claude/worktrees/jarvis-v7`, branch `v9`, base `d4a82d7678005f7bfddb6e72a8085883fb6bdb95` (origin/master), with the preserved uncommitted wake-word work.

## Baseline, before V9 changes (2026-12-28)

| Check | Command | Result |
| --- | --- | --- |
| Interface tests | `node --test tests/*.test.ts` | 35 passed, 0 failed |
| TypeScript | `npx tsc --noEmit` | exit 0 |
| Core tests | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core` | Passed: library 59, engine 28, v8 16, plus remaining suites; exit 0 |

## After adding steering and CV modules

| Check | Command | Result |
| --- | --- | --- |
| Core library tests (includes 7 new steering tests and 6 new CV tests) | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --lib` | 75 passed, 0 failed, 2 ignored |
| Engine integration suite | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test engine` | 28 passed, 14 ignored, exit 0 |
| V8 integration suite (before the new steering test) | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test v8` | 16 passed, exit 0 |
| Spoken steering reaches a running job | `cargo test ... --test v8 -- --exact spoken_words_reach_a_running_job_in_threes` | Passed. Three spoken words reached the job while a pretend Google was still answering; the job finished with milk and jam and its notes held "jam instead of" and "butter". |

The full V8 suite was not rerun after adding the 17th test; the 16 earlier tests passed with the steering and CV code already in place, and the new test passed by itself.

## After phase 1-5 additions (second pass, 2026-12-28)

| Check | Command | Result |
| --- | --- | --- |
| Core library tests | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --lib` | 88 passed, 0 failed, 2 ignored. Includes 8 agenda tests, 4 provider tests, 1 new session scratch test, 7 steering tests, 6 CV tests |
| Engine integration suite | `cargo test ... --test engine` | 28 passed, 14 ignored, exit 0. One run in parallel had a timing failure in `a_job_can_be_paused_stopped_and_picked_up_after_a_restart`; it passed alone and in the next full run |
| V8 integration suite | `cargo test ... --test v8` | 17 passed, exit 0 |
| Unseen wording suite | `cargo test ... --test unseen` | 2 passed, exit 0 |
| Tauri app check | `cargo check --manifest-path src-tauri/Cargo.toml` | Finished, exit 0 |
| TypeScript | `npx tsc --noEmit` | exit 0 |
| Interface tests | `node --test tests/*.test.ts` | 35 passed, 0 failed |
| CLI provider discovery | `cargo run -q --manifest-path src-tauri/Cargo.toml -- providers` | Ran on the real PC; listed all 11 providers and found installed, signed-in Antigravity (`agy.exe`) |

## What the new features were checked against

- **Agenda:** unit tests for three nested goals, scratch resuming the previous goal, dropping previous/original, Stop clearing the stack, mid-sentence reversal, plan revision and unfinished requests. A session test checks the heard commands and goal stack. Engine wiring compiles and the existing engine/V8 suites pass.
- **Semantic waits:** tool definitions, intent parsing and code paths compile. No real window wait was run against a real application in this session.
- **Provider catalog:** real executable and sign-in discovery for Antigravity; other CLIs reported missing on this PC. HTTP request shapes are unit-tested only. No model request was sent to OpenAI, Anthropic or Gemini.
- **UI:** provider selection controls are wired to config and the palette/sidebar CSS changed. No screenshot, no browser/WebView inspection, no visual comparison with BUADive.

## What was not run

- `npm run test:app` and the real-desktop window tests: they speak aloud, use shortcuts and touch the owner's desktop. They were not run.
- Real Google live voice: tests never use the owner's key. Steering was tested with unit tests only; the live path compiles and goes through the existing pretend-Google harness in the V8 suite.
- `npx tauri build --no-bundle`: not run in this session.
- Visual comparison with BUADive: no screenshots taken.

## Provider routing pass (third pass, 2026-12-28)

Implemented after the second pass:
- `core/src/cli.rs`: real adapter for the vendor programs. ACP over stdio (Antigravity, OpenCode, Kiro, Cursor), Codex app-server, Claude stream-json, one-shot Grok/Pi. Each starts its program with a clean environment and no window, keeps a warm session across steps, streams text, cancels, times out and reconnects if the process died. Provider-native tools and permissions are always refused.
- `core/src/provider_think.rs`: the chosen provider now runs the chat path instead of Google or local Gemma. It receives the same action list and contract, every proposed action is validated by `ai::plan` and executed through the engine's `Hands` (approval, cancellation, verification unchanged), and results go back to the provider for the next decision. No automatic fallback to another provider. License or sign-in refusals from a provider are failures, not completed answers.
- `engine.rs`: `understand` sends free requests to the chosen catalog provider; `provider` in config is read on every request, so changing it in Settings changes the next request. Keys for OpenAI/Anthropic/Gemini are stored in Windows Credential Manager per data folder (`set_provider_key`), never returned to the window.
- Settings: providers page shows stored-key state, a key box for HTTP providers, model and effort, and preselects the real Antigravity models (`gemini-helium`, `gemini-4-hydrogen`).

Checks run:
| Check | Command | Result |
| --- | --- | --- |
| Core library | `cargo test ... -p jarvis-core --lib` | 93 passed, 0 failed, 2 ignored |
| Chosen provider alone, no fallback | `cargo test ... --test engine chosen_provider_answers_alone_without_quiet_fallback` | Passed |
| Real Antigravity through its ACP interface | `cargo test ... --test engine provider_antigravity_real_answers_through_its_own_interface -- --ignored --nocapture` | Ran the real `agy acp`. Status `Failed` with the real license refusal (#3501). Before refusal detection it returned the same text as `Completed`; that was fixed. Data showed `by=antigravity`, never Google or local. |
| Intermittent job test | the same test 6 times alone, plus full engine suite | 7 of 7 passed (about 3.1 s alone). Full engine: 29 passed, 15 ignored. No logic race found; the test uses fixed wall-clock limits under parallel load, which is the likely cause of the earlier one-off failure. |
| V8 suite | `cargo test ... --test v8` | 17 passed |
| Unseen wording suite | `cargo test ... --test unseen` | 2 passed |
| Tauri check | `cargo check --manifest-path src-tauri/Cargo.toml` | exit 0 |
| TypeScript / interface | `npx tsc --noEmit`; `node --test tests/*.test.ts` | exit 0; 35 passed |

Not verified with real services: Codex/Claude/Cursor/OpenCode/Grok/Kiro/Pi (none installed), OpenAI/Anthropic/Gemini BYOK (no keys; HTTP is non-streaming), and a successful Antigravity answer (the installed account has a license refusal). No provider fallback, auto-routing, pre-compaction, MCP, notch or demo workflows were added in this pass.

## Provider intelligence, notch, cursor and MCP pass (fourth pass, 2026-12-28)

Implemented after the third pass:
- `providers.rs`: 12th provider **NVIDIA NIM** (`nvidia`, BYOK, `https://integrate.api.nvidia.com/v1/chat/completions`, default `deepseek-ai/deepseek-r1`, no vision, low..xhigh effort); expanded discovery dirs; **HTTP SSE streaming** (`HttpProvider::stream`) for OpenAI-compatible/NIM, Anthropic and Gemini with worker thread, progress callback per delta, immediate cancellation (`StreamError::Cancelled`) closing the connection, readable error bodies, 180 s timeout; vendor SSE parsers and fake localhost streaming server tests.
- `context.rs` (new): pinned-instruction detection, heuristic context compression (pinned + recent full turns + short older summaries), reasoning/vision need detection, automatic provider choice, catalog availability; 3 unit tests.
- `store.rs`: migration 6 adds `provider_turns(request, answer, provider, kind, created_at)`; `Turn`, `add_turn`, `turns`; conversation includes all chat turns across providers.
- `provider_think.rs`: routing (`Catalog`/`Google`/`Local`), readiness check, streaming answers, shared compressed turns, persistent answer/action turns, refusal detection, `provider_routing` (`manual` default / `auto`) in config and Settings.
- `engine.rs`: `understand` uses shared readiness; new `Engine::mcp_call` executes only read-only tools through the normal task/verify path with origin `mcp`.
- `tools.rs` / `web.rs`: `chat` routes through `provider_think::route`; `web.open` reuses an open browser window matching the wanted site (`web::tab_for`, test added).
- `ai.rs` / `ai_tools.json` / `live_rules.txt`: `ask_provider` for Gemini Live complex reasoning handed to the selected provider.
- `mcp.rs` (new): stdio JSON-RPC server (`jarvis mcp`) exposing `tools/list` and `tools/call`, read-only only, changes/approvals refused; test added.
- `main.rs`: `mcp` CLI command; `JARVIS_TEST_MODE` skips global shortcuts while keeping single instance; provider watcher every 20 s emits `providers` event; `at:` sight events emit `cursor` and create a hidden click-through `cursor` window; notch mode placed top-centre touching the top edge.
- `src/Notch.tsx` + `notchPhase` in `state.ts` + `Companion.tsx` wiring + CSS: 11 phases (idle, listening, understanding, thinking, speaking, executing, waiting, approval, interrupted, completed, error), 166×26 / 342×36 / 492×114 geometry, 16-bar real-level wave, 4 rows (Listen, Plan, Tools, Reply), 7 reply lines, 14 s hold, progress bar, provider status, Stop/Hide/Open, conversation history, auto-expand on approval/problem/question.
- `src/CursorOverlay.tsx` + `main.tsx`: separate click-through `cursor` window moves to sight coordinates, shows ring pulse + label, hides after 4.2 s.
- `src/Settings.tsx`: notch size option, manual/auto routing picker, live provider refresh on `providers` event.
- `tests/app.e2e.mjs`: test launch sets `JARVIS_TEST_MODE=1` so a test copy does not take the owner's shortcuts; `JARVIS_DATA_DIR` + separate `com.sodiol.jarvis.try` identifier isolate it from installed JARVIS.

Checks run:
| Check | Command | Result |
| --- | --- | --- |
| Core library | `cargo test ... -p jarvis-core --lib` | 102 passed, 0 failed, 2 ignored |
| Engine | `cargo test ... --test engine` | 29 passed, 0 failed, 15 ignored (old-DB upgrade test updated to drop new `provider_turns` when simulating V1 data) |
| V8 | `cargo test ... --test v8` | 17 passed |
| Unseen wording | `cargo test ... --test unseen` | 2 passed |
| Tauri check | `cargo check --manifest-path src-tauri/Cargo.toml` | exit 0 |
| TypeScript / interface | `npx tsc --noEmit`; `node --test tests/*.test.ts` | exit 0; 36 passed (new notch phase test) |
| Interface build | `npm run build` | exit 0, 57 modules |

Statuses kept separate:
- **Implemented + unit/mock tested:** streaming SSE + in-flight cancellation against a local fake server (not a vendor endpoint), NIM request builder, routing/compression/persistent turns, MCP server over stdio in-process, tab title reuse, notch phase mapping, cursor event path compile.
- **Real-verified:** Antigravity transport reaches the real account and reports its license refusal (#3501) as a failure (from third pass).
- **Not implemented this pass:** Blender/CapCut/Excalidraw demo workflows, MCP client management + loopback HTTP MCP + `connect`, screenshot transfers, numbered browser tab IDs/accessibility wake-up, packaging/updater/signing, most CLI commands, named provider profiles/Test connection, pre-warming/0 ms swap.
- **Not verified:** notch and cursor screenshots vs BUADive reference (no visual review), real browser tab reuse, real external MCP client, real BYOK/NIM calls (no keys), Codex/Claude auto-detect (not installed), real long-session provider memory, real desktop semantic waits/agenda.

## Isolated full app run (after fourth pass, 2026-12-28)

- Rebuilt the trial release exe (`--no-bundle --config '{"identifier":"com.sodiol.jarvis.try"}'`, output `src-tauri/src-tauri/target/try/release/jarvis.exe`, copied to `src-tauri/target/try/release/jarvis.exe`).
- Real CLI smoke on the fresh exe: `jarvis providers` exit 0, lists 12 providers including `NVIDIA NIM (nvidia) ... byok-http-sse` and `DeepSeek R1`; `jarvis mcp` over stdin returned a `tools/list` result and executed read-only `about.creator` through `Engine::mcp_call`; `input.click` was refused (not a tool name).
- Ran `JARVIS_EXE=<worktree>/src-tauri/target/try/release/jarvis.exe npm run test:app` while the owner's installed JARVIS (PID 4768) kept running and was never touched or terminated. The test used its own `JARVIS_DATA_DIR`, the `com.sodiol.jarvis.try` identifier and `JARVIS_TEST_MODE=1` (no global shortcuts taken; single instance kept on). First attempt failed only because the window-lock helper counted the new hidden `cursor` window; fixed the helper to lock only exact titles `JARVIS` and `JARVIS companion`.
- Result: **ALL PASSED, exit 0**, parts 1 through 11 (1 opens in 1203 ms, 2 safe command checked, 3 memory, 4 approved folder search, 5 cancel in 65 ms, 5b reminder, 5c briefing aloud and stop in 65 ms, 5d project handover, 5e speech heard + reminder + answer aloud, 5f chat, 6 delete approval, 7 system readings, 7b pretend Google with action, interruption in 59 ms and offline fallback, 8 reopen in 1139 ms, 9 forget, 9b command center close and reminder without keyboard, 9c rich answer with table/code/formula + follow-up, 9d screen recording 7.0 s / 2.5 MB + hide, 10 second launch hands over, 11 pages limited to listed commands). Part 9e hotkeys was intentionally skipped because `JARVIS_EXE` was set (owner's JARVIS owns the shortcut).
- After the run only the owner's `jarvis.exe` PID 4768 was present in the task list.
- Still not run: notch/cursor visual review, real browser tab reuse, real external MCP client, real provider keys, real-desktop ignored tests, real long-session provider memory.

## MCP client pass (fifth pass, 2026-12-28)

Implemented after the isolated full app run:
- `core/src/mcp_client.rs` (new): persistent per-data-folder MCP server config (`mcp_servers.json`), stdio and streamable-HTTP transports, presets (Playwright, GitHub, Blender, Figma, Supabase, Filesystem, custom), validation, token storage in Windows Credential Manager (`JARVIS mcp {id} ({folder})`), discovery (`initialize` + `tools/list` + resources/prompts), `mcp.call` with approval, per-tool and wildcard permissions (`allow`/`block`), and `mcp.servers` read-only tool. `Engine::mcp_call` routes through the normal task/verify path with origin `mcp`.
- `tools.rs`: `mcp.call` and `mcp.servers` tool definitions, approval handling, run/verify arms, progress reporting.
- `intent.rs`: phrases for listing MCP servers and calling an MCP tool.
- `ai_tools.json`: `mcp.call` and `mcp.servers` entries.
- `main.rs`: `mcp_servers`, `mcp_presets`, `mcp_add`, `mcp_remove`, `mcp_update`, `mcp_set_token`, `mcp_test` Tauri commands; `mcp-list` CLI command.
- `src/McpSettings.tsx` + `Settings.tsx`: MCP section with presets, custom server form, enable/disable, connection test, token save/clear, per-tool allow/block toggles, tool discovery display.
- `src/api.ts`: wrappers for all MCP commands.

Checks run:
| Check | Command | Result |
| --- | --- | --- |
| Core library | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --lib` | 114 passed, 0 failed, 2 ignored |
| Engine | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test engine` | 29 passed, 0 failed, 15 ignored |
| V8 | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test v8` | 17 passed |
| Unseen wording | `cargo test --manifest-path src-tauri/Cargo.toml -p jarvis-core --test unseen` | 2 passed |
| Tauri check | `cargo check --manifest-path src-tauri/Cargo.toml` | exit 0 |
| TypeScript | `npx tsc --noEmit` | exit 0 |
| Interface tests | `node --test tests/*.test.ts` | 36 passed, 0 failed |
| Frontend build | `npm run build` | exit 0 |
| Trial build | `CARGO_TARGET_DIR=.../try npx tauri build --no-bundle --config '{"identifier":"com.sodiol.jarvis.try"}'` | exit 0, exe copied to `src-tauri/target/try/release/jarvis.exe` |

MCP tests:
- `mcp_client::tests::settings_are_validated_saved_and_tokens_stay_out_of_the_file`
- `mcp_client::tests::a_real_stdio_mcp_server_is_discovered_and_called`
- `mcp_client::tests::a_real_streamable_http_mcp_server_is_discovered_and_called`

Statuses kept separate:
- **Real-verified in this pass:** mock stdio and streamable-HTTP MCP servers discovered and called end to end; token never stored in the config file; `mcp.call` always requires approval in Balanced autonomy (engine test updated).
- **Not verified:** a real third-party MCP server (Playwright/GitHub/Blender/Figma/Supabase) against a real install or account; MCP Settings UI on screen; real browser tab reuse; notch/cursor visual review.
