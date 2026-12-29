# BUADive parity checklist

Reference pinned at **AliSharjeell/BUADive commit `fca26c6c54c5edee82b6a425a6e28b1ae357288e`** (workspace version 3.0.0), cloned read-only on 2026-12-28. Sources read: `README.md`, `DEMO.md`, `MODELS.md`, `PATCH_NOTES_V2.md`, `PATCH_NOTES_V3.md`, `DIVE3.md`, `DIVE4.md`, `Cargo.toml`, and source listings under all seven crates (`buadive-core`, `buadive-uia`, `buadive-cursor`, `buadive-providers`, `buadive-voice`, `buadive-agent`, `buadive-app`). The demo video `T0ufoQ_AD7Q` was not played in this session; its requests come from the brief's timecoded table and `DEMO.md`.

## Licensing

- The BUADive workspace declares `license = "MIT"` in `Cargo.toml`; no top-level `LICENSE` file is present at the pinned commit.
- `assets/fonts/Inter-LICENSE.txt` is SIL Open Font License 1.1. JARVIS does not bundle BUADive assets, logos, fonts or binaries.
- New JARVIS code in this session was written independently from the documented behaviour and constants. No BUADive source file was copied into JARVIS.

## Baseline

- JARVIS V9 baseline branch: `v9`, at `d4a82d7678005f7bfddb6e72a8085883fb6bdb95` (same as `origin/master`), inside worktree `.claude/worktrees/jarvis-v7`, including the uncommitted "Hey JARVIS" wake-word work.
- Backup of that worktree with uncommitted changes: `.backup/jarvis-v8.1-wip-20261228-145625.tar.gz` plus `.patch` and `.status` files in the main project folder.
- The main project folder `D:/sayem/JARVIS` is outdated V6 (`e24a550`) and was not modified.

## Status words

- **existing** — JARVIS already had it before V9 work.
- **implemented** — built in V9 and tested by a unit or integration test in this repository.
- **simulated pass** — tested against a stand-in or synthetic input only.
- **real-desktop pass** — observed on the real Windows desktop.
- **blocked** — needs the owner, a real account, a vendor program or hardware that was not available.
- **intentionally different** — kept different on purpose, reason given.
- **gap** — not built yet.

## 1. Dynamic notch and shortcuts

| ID | Control / behaviour | Reference | Expected | JARVIS equivalent | Status | Evidence / next step |
| --- | --- | --- | --- | --- | --- | --- |
| NOTCH-01 | Top-centre always-on-top black notch | `crates/buadive-app/src/notch.rs` constants `IDLE_W/H 166×26`, `COMPACT 342×36`, `EXP 492×114` | Meets top edge, rounded bottom corners, DPI-scaled | **`src/Notch.tsx`**, `Companion.tsx` (`companion_size: "notch"`), `main.rs place_companion` top-centre | implemented, not visually verified | Notch is a mode of the companion window placed touching the top edge, centred. Builds and type-checks. No screenshot review; DPI scaling not measured. |
| NOTCH-02 | Idle / compact / expanded sizes | `notch.rs:29-44` | 166×26 idle, 342×36 active, 492×114 expanded + content | **`Notch.tsx`** uses 166×26 idle, 342×36 active, 492×114 expanded via `companionSize` | implemented, not visually verified | Same geometry constants as the reference; resizing goes through the existing companion window commands. Not measured on screen. |
| NOTCH-03 | 16 monochrome audio bars from real level | `notch.rs` `wave: [f32; 16]` | Level driven by microphone/playback events | **`Notch.tsx` `Wave`** 16 bars fed by the real voice level prop | implemented, not visually verified | Bars come from the same real level as the companion meter; no playback-level meter exists yet, only microphone/TTS state. |
| NOTCH-04 | Partial transcript, status badge, action, Stop | `notch.rs` `NotchRows` | Live partial words stay visible; Stop always reachable | **`Notch.tsx`** shows phase label, live captions, current task action and Stop/Open controls | implemented, not visually verified | Wired to real caption, task and stop props from `Companion.tsx`. Covered by V8.1 companion behaviour, not by a notch test. |
| NOTCH-05 | States: idle, connecting, listening, speaking, thinking, reading, acting, watching, verifying, approval, paused, offline, quota, error, partial, unverified, stopped, completed | `notch.rs` activity + `LiveStatus` | Distinct visual state per activity | **`state.ts notchPhase`** maps real state to 11 notch phases: idle, listening, understanding, thinking, speaking, executing, waiting, approval, interrupted, completed, error; **`Notch.tsx`** renders each with its own accent | implemented, unit-tested | New interface test "the dynamic notch shows every state from real state only" (15 assertions). No visual check of transitions. |
| NOTCH-06 | Compact reply drawer, 5 lines, 14 s hold | `notch.rs` `COMPACT_OUT_MAX_LINES=5`, `OUTPUT_HOLD_SECS=14` | Auto-reopen for new reply, Hide control | **`Notch.tsx`** holds the answer 14 s, auto-opens on approval/problem/question, has Hide control | implemented, not visually verified | Constants match the reference; auto-open uses real asking/approval/problem state. Not exercised on screen. |
| NOTCH-07 | Expanded four rows, 7 lines, per-row detail | `notch.rs` `MAX_EXPAND_LINES=7`, `ROW1_Y`, `compute_row_geometry` | Click row to open detail | **`Notch.tsx`** expanded panel with 4 rows (Listen, Plan, Tools, Reply), 7 reply lines, job progress bar, provider status, conversation history and clickable rows | implemented, not visually verified | Reply lines capped at 7 with an expand link. Provider status comes from the real `providers` command. Not compared with the reference visually. |
| NOTCH-08 | `Alt+Shift+Space` mic toggle | `README.md` Using BUA Dive | Editable, conflict-safe | JARVIS hotkeys (Ctrl+Alt+H/J etc.) | existing | Config hotkey bindings; owner bindings preserved. |
| NOTCH-09 | `Alt+Shift+L` pin under pointer | brief §8 | Editable binding, fallback | Not built | gap | — |
| NOTCH-10 | `Esc` stops active run, not unrelated UI | `README.md` | Clear keyboard focus distinction | Esc hides companion; `stop` command exists | gap | Esc-to-stop active run while listening is not wired. |
| NOTCH-11 | Stop clears running work, paused stack and mutes mic | `README.md` | No new input after Stop | Stop button / "stop everything" | existing | V8 Stop: nothing sent after cancellation, 30/30. |
| NOTCH-12 | Hide notch; shortcuts and tray still work | `README.md` | Setting, off by default | `companion_show` / hide | existing | — |
| NOTCH-13 | Dark approval card, exact target/action/consequence | `crates/buadive-app/src/confirm.rs` | Allow / cancel, spoken yes applies only to current prompt | `Approval.tsx` | existing | V8 tests. |
| NOTCH-14 | Global "Bypass all" autonomy toggle | `PATCH_NOTES_V3.md` | Skips routine confirmations | JARVIS modes + mandatory safety | intentionally different | JARVIS destructive tools always ask; safeguard kept. |

## 2. Companion window and timeline

| ID | Control / behaviour | Reference | Expected | JARVIS equivalent | Status | Evidence / next step |
| --- | --- | --- | --- | --- | --- | --- |
| UI-01 | 224 px sidebar with mark, name, model, effort, provider, Timeline, Settings, sessions, New, Clear | `companion.rs:1548`, colors at `companion.rs:77-88` | Exact proportions and palette | `App.tsx` shell now `14rem` (224 px); no notch layout yet | partial | Sidebar width matched in CSS. Notch, expanded rows and companion timeline are still gap. Not visually verified. |
| UI-02 | Palette `#000000`, `#0C0C0E`, `#09090B`, `#141417`, `#1E1E22`, `#050507`, `#1B1B1F`, `#2C2C32`, `#FAFAFA`, `#A4A4AC` | `companion.rs:77-88` | Shared tokens | `index.css` tokens updated to `#050507` ground, `#0C0C0E` surface, `#141417` raised, `#1B1B1F` line, `#2C2C32` edge, `#FAFAFA` ink, `#A4A4AC` muted | partial | Palette tokens updated; no screenshot comparison. |
| UI-03 | Title bar, mic, Stop, composer, partial transcript | `companion.rs` | Compact input and live captions | `Companion.tsx` + `App.tsx` | existing | — |
| UI-04 | Timeline of decisions, actions, observations, timings, local timestamps | `crates/buadive-core/src/trace.rs` | Copy step, export Markdown / JSON | History task list; no structured trace export yet | gap | Sanitized trace export not built. |
| UI-05 | First-run onboarding, provider connection, voice install, text-only entry | `companion.rs` / `install.rs` | Works without voice or AI | Settings + boot | gap | JARVIS onboarding exists for key/mic but not provider/voice install flow. |
| UI-06 | Keyboard navigation, focus rings, reduced motion, tooltips | brief §8 | Accessible | Some focus rings; reduced motion not audited | gap | — |

## 3. Voice, steering and task memory

| ID | Behaviour | Reference | Expected | JARVIS equivalent | Status | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| VOICE-01 | Local streaming STT with real partial results | `buadive-voice/src/capture.rs` | Low latency partials, device select, idle unload | Google Live partials; Whisper offline; wake word uses whisper.cpp | existing / simulated pass | V8.1 `wake.test.ts` 3 tests + core tests; real microphone not tried in this session. |
| VOICE-02 | Silero VAD, Cohere Transcribe 2 Nano / Moonshine / GigaAM installation, hashes, progress | `README.md`, `buadive-voice/src/vad.rs` | Verified downloads, cancel, unload | Whisper.cpp local; model files managed by owner | blocked | Model installation pipeline not built. |
| VOICE-03 | Incremental steering roughly every 3 words | `buadive-voice/src/steerer.rs` `IncrementalWordSteerer` | Evolving sentence goes into active run | **`core/src/steer.rs` → `live.rs` → `LiveHost::steer` → job news** | implemented, simulated pass | 7 unit tests in `steer.rs`; V8 integration test `spoken_words_reach_a_running_job_in_threes` passed with pretend Google. No real Google or real desktop steering test yet. |
| VOICE-04 | Incomplete lead-ins wait ("Can you open") | `steerer.rs` `has_actionable_starter` | No premature action | Same in `steer.rs` | implemented, simulated pass | Unit test `incomplete_lead_ins_wait_for_their_target`. |
| VOICE-04b | Clear two-word local command starts early | `steerer.rs` `is_complete_two_word_local` | "Open Calculator", "scroll down", "pause it" start before stride | Same in `steer.rs` | implemented, simulated pass | Unit test `a_clear_two_word_command_goes_early`. |
| VOICE-05 | Trailing unfinished word is held; revised hypothesis re-sent; punctuation alone ignored | `steerer.rs` | No unstable fragments typed or sent | Same in `steer.rs` | implemented, simulated pass | Unit tests. |
| VOICE-06 | Stop / Wait / Actually / Prepare decisions | `steerer.rs:classify_speech_signal` | Immediate Stop, Hold pending, prepare in background | Same in `steer.rs` + `LiveHost::steer` | implemented, simulated pass | Unit tests. Stop acts without waiting for the 650 ms course timer. |
| VOICE-07 | "Scratch that" drops active task and resumes previous; "Don't do the previous task" drops paused; nested LIFO stack | `buadive-agent/src/agenda.rs` | Three nested tasks, resume after layout change, value-preserving | **`core/src/agenda.rs`** stack with interrupt/replace/discard/drop previous/drop original/stop; wired through `session.rs` and `engine.rs` to cancel resumes | implemented, simulated pass | 8 agenda unit tests, 1 session test; engine answered scratch commands in unit tests only. No real voice/desktop test of resuming a paused program. |
| VOICE-08 | Mute does not cancel; Stop cancels; "Stop" mutes listening | `README.md`, brief §5 | Separate mute and cancel | `voice.ts mute()` / Stop | existing | — |
| VOICE-09 | Overtalk interruption ≤ 300 ms | `PATCH_NOTES_V3.md` | Echo-aware barge-in | `barge.ts`, player | existing | V8.1 measured 0.19–0.42 s. |
| VOICE-10 | Language coverage (14 languages Cohere, Russian GigaAM) | `README.md` | Real coverage | English only by owner decision | intentionally different | Owner requires English replies. |
| VOICE-11 | Wake word / always listening | not in BUADive default | — | "Hey JARVIS" using local whisper.cpp, off by default | existing (newer local work) | Preserved from V8.1 WIP; tests in `wake.test.ts`. |
| VOICE-12 | Correction of a value from original ("contrast 30 → −10 → 5 off original = 25") | brief §5 | 25 regardless of order/timing | `session.rs` / `adjust.rs` | existing | V8 random corrections 30/30; untouched. |

## 4. Desktop perception and execution

| ID | Behaviour | Reference | Expected | JARVIS equivalent | Status | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| UIA-01 | Compact UIA view with stable snapshot IDs, role, label, value, bounds, state, patterns, window identity | `buadive-uia/src/types.rs` | DOM-like eN IDs | `screen.rs` tree items with names/rects | existing (partial) | JARVIS exposes named controls; numbered current-snapshot IDs not confirmed. |
| UIA-02 | Debounced focus/foreground watcher, incremental diffs | `buadive-uia/src/watcher.rs` | 0.12 s reaction | `screen::View` watch in engine | existing | V8.1 measured median 0.12 s to Google picture. |
| UIA-03 | Target re-verification before click; stale/moved/protected detection | `types.rs verify_live_target` | No stale click or morph to destructive | `input.rs` re-reads target and asks | existing | V8 tests. |
| UIA-04 | Patterns: invoke, value, toggle, select, expand, scroll, direct local handling | `buadive-uia/src/engine/windows.rs` | Avoid pointer where possible | `input.rs` presses by name/pattern | existing | — |
| UIA-05 | Browser accessibility wake-up, tab discovery/switch across Chrome/Edge/Brave/Firefox/Dia | `buadive-uia/src/chromium.rs` | Reuse existing tab, no duplicate | **`web.rs tab_for`** finds an open browser window whose title matches the wanted site during `web.open` and reuses it; `web.rs` test | implemented, unit-tested; real-browser run not done | Title matching only (no accessibility wake-up / numbered tab IDs). Test stand-in sets `cx.desk.pages` and skips reuse. |
| UIA-06 | 96×54 luminance + edge, 48 tiles, motion onset/settling | `buadive-cursor/src/cv_watch.rs` | No model call; noise-tolerant | **`core/src/cv.rs`**, used in `sight::differs` | implemented, simulated pass | 6 unit tests; integrated into change detection next to `screen::changed`. Real-desktop measurement not run. |
| UIA-07 | 240p overview / 360p verify / crops / numbered badges up to 48 / OCR fallback | `buadive-cursor/src/som.rs`, `screenshot` | Small verification frames, marks separate from pixels | `screen.rs` pictures/OCR, `marks.rs` outlines | existing (partial) | Numbered Set-of-Mark badges not built. |
| UIA-08 | Tool inventory: `open_url`, `switch_tab`, `open_app`, `list_apps`, `open_path`, `list_files`, `read_file`, `window_control`, `click`, `type_text`, `toggle`, `select`, `expand`, `hotkey`, `scroll`, `drag`, `hold_key`, `relative_move`, `drag_drop`, `clipboard_copy_files`, `draw_strokes`, `clipboard_read`, `clipboard_write`, `snippet`, `annotate_screen`, `wait` semantic triggers, `screenshot`, `memory_save/search/read`, `done` | `crates/buadive-agent/src/prompt.rs` | Each registered command | `core/src/tools.rs` + `intent.rs` + `ai_tools.json` | existing (partial) | New: `wait_for`, `wait_gone`, `watch_id` tools with intent parsing (`wait until X appears`, `wait for X to disappear`, `watch for X`). Gaps: numbered tabs, OLE file drag-drop, `hold_key`, `relative_move`, memory file tools as listed. New wait tools are unit-level only and not in `ai_tools.json`. |
| UIA-09 | Click-through agent cursor following real actions, glide speed, labels | `buadive-cursor/src/overlay.rs`, `annotate.rs` | Separate render path, never second system pointer | **`src/CursorOverlay.tsx`** in hidden click-through `cursor` window; `main.rs` emits `cursor` events from `sight.rs` `at:` events; ring pulse + label | implemented, not visually verified | Separate transparent window with click-through; it does not move the system pointer. Glide speed/animation timing was not compared with the reference. |
| UIA-10 | Strict pointer-independent mode | `config.rs pointer_independent_mode` | Never moves Windows pointer | Behind-window direct actions in `input.rs` | existing (partial) | Keys/drag still need foreground. |
| UIA-11 | Human takeover yields immediately; no held keys after stop | `human.rs`, `Rust input` | Release keys, stop typing | `input.rs` owner_active / Turn | existing | V8 real-screen tests. |
| UIA-12 | Clipboard restored only if owner didn't change it | brief §6 | No clobbering | `input.rs` clipboard safeguard | existing | V7/V8 tests. |
| UIA-13 | Editable shapes via Excalidraw, batching, verify and repair, blank canvas rejected | `drawing_rules.txt`, harness | Recognizable composed image | `draw.ts`, `tools.rs` drawing | existing (partial) | Demo-level drawing + verification not re-run in this session. |
| UIA-14 | Blender modeling and view rotation | demo 1:04–1:46 | Colored 3D house, front three-quarter, sun removal | No Blender integration | gap | Needs reviewed named-operation Blender integration. |

## 5. Intelligence, providers, sessions

| ID | Behaviour | Reference | Expected | JARVIS equivalent | Status |
| --- | --- | --- | --- | --- | --- |
| AI-01 | Provider catalog: Codex, Claude Code, Antigravity, Cursor, OpenCode, Grok, Kiro, Pi, OpenAI-compatible, Anthropic, Gemini | `buadive-providers/src/discovery.rs` | Installed/missing states, named profiles, model/effort, Test connection | **`core/src/providers.rs`** 12-provider catalog (adds **NVIDIA NIM**, BYOK, base `integrate.api.nvidia.com`, models deepseek-r1 / llama-3.3-70b / qwen-coder / nemotron), expanded install dirs (`Programs\agy|claude|codex`, npm, `.codex\bin`, `.claude\local`), 20 s watcher emitting `providers` so newly installed Codex/Claude appear in Settings live | implemented, partial | Catalog tests 5 incl. NIM URL/header/default model. Watcher compiles; auto-detect of a real new install was not run because Codex/Claude are not installed. Named profiles and Test connection are still not built. |
| AI-02 | Transports: ACP, Codex app-server, Claude stream-json, HTTP/2 streaming | `acp.rs`, `codex_app.rs`, `claude_stream.rs` | Real adapters, not menu entries | **`core/src/cli.rs`** (ACP for Antigravity/OpenCode/Kiro/Cursor, Codex app-server, Claude stream-json, one-shot Grok/Pi); **`providers::HttpProvider::stream`** now streams SSE for OpenAI-compatible, NVIDIA NIM, Anthropic and Gemini with a worker thread, incremental progress callback and immediate cancellation (`StreamError::Cancelled`) that closes the connection | implemented; mock-server tested; real endpoints untested | Fake localhost SSE server tests: `a_streamed_answer_arrives_piece_by_piece` passes; `stopping_mid_stream_cancels_the_http_call_at_once` passes in under 2 s on a 7 s stream; `every_vendor_stream_format_gives_its_text` passes. No real key was used; Antigravity still returns license refusal #3501. Codex/Claude/Cursor/OpenCode/Grok/Kiro/Pi not installed. |
| AI-03 | Credentials in Windows Credential Manager / vendor CLI login; no token scraping | `README.md` | Safe sign-in | `secrets.rs` for Google key and per-provider BYOK keys (`JARVIS {id} key ({folder})`) | existing | Keys are never returned to the window. |
| AI-04 | Readiness check before first local action; slow provider notice after ~6 s | `providers/readiness.rs` | Honest latency/quota errors | `live.rs` slow notice, `google.rs` usage | existing (partial) |
| AI-05 | Streaming validated actions, one malformed retry, three-turn no-progress guard, bounded backoff | `stream_parser.rs`, `plan_guard.rs` | No partial JSON execution, no duplicate effects | `google.rs`, `job.rs` | existing (partial) | V8 tests cover malformed/empty/lost after side effect. |
| AI-06 | Long-session pre-warming and watermarked pre-compaction at turn 7 of 10 | `README.md` | No lost facts, 0 ms swap | **`core/src/context.rs`** heuristic compression (pinned instructions + recent full turns + short older summaries, pinned first), **`store.rs` `provider_turns`** persistent answer/action turns across restarts, **`provider_routing` `manual`/`auto`** in config + Settings, provider switching shares turns; Gemini Live calls `ask_provider` for complex reasoning | implemented, unit-tested; not verified with a real provider | `context.rs` tests cover instruction pinning, compression, reasoning/vision needs and auto choice. No pre-warming (no 0 ms swap), no measured real long session, auto routing never exercised against live providers. |
| AI-07 | Local deterministic command router | `buadive-agent/src/local.rs` | Instant open/search without model | `intent.rs` fixed phrases + offline | existing |
| AI-08 | MCP server (stdio and authenticated loopback HTTP), `connect` setup | `crates/buadive-app/src/mcp.rs` | Off by default, inherits permissions | **`core/src/mcp.rs`** stdio JSON-RPC server (`jarvis mcp`) with `tools/list` and `tools/call`; only `Risk::ReadOnly` tools through `Engine::mcp_call`, changes/approvals refused; test `the_mcp_server_lists_tools_and_refuses_changes`. **MCP client** (`core/src/mcp_client.rs`) now supports stdio and streamable HTTP, presets, per-tool permissions, token storage, discovery and `mcp.call` with approval, plus Tauri commands and Settings UI. | implemented, unit/mock-tested; HTTP MCP server transport, `connect` setup and real third-party clients still gap/not verified | MCP client real stdio and streamable-HTTP fake-server tests pass; config file never stores tokens. |
| AI-09 | Offline operation | BUADive needs provider | Owner requires offline fallback | Local Gemma + fixed phrases | intentionally different / existing |

## 6. CLI, packaging, updates

| ID | Command / behaviour | Reference | JARVIS status |
| --- | --- | --- | --- |
| CLI-01 | `buadive gui [--background]` | `main.rs` | gap (GUI only) |
| CLI-02 | `buadive run` with mid-task steer | `main.rs` | gap |
| CLI-03 | `uia-dump`, `providers`, `test-stt`, `test-mic`, `net-check`, `test-suite`, `arena` | `main.rs` | partial: `providers`, `uia-dump`, `net-check`, `mcp`, `help` in `main.rs`; `gui`/`run`/`test-stt`/`test-mic`/`test-suite`/`arena`/`connect`/`snap` remain gap |
| CLI-04 | `mcp`, `connect` | `main.rs` | partial: `jarvis mcp` stdio server; `connect` not built |
| CLI-05 | `snap` headless UI snapshot | `main.rs` | gap |
| CLI-06 | `release-keygen`, `sign-release` | `main.rs` | gap |
| DIST-01 | Per-user Windows package, welcome screen, voice install, Start menu | `install.rs`, `package.rs` | JARVIS has build and tray; installer not built |
| DIST-02 | Manual/periodic update check with signature; portable vs installed | `updates.rs` | gap; no trusted channel, must show unconfigured |
| DIST-03 | Single instance shows existing window | `instance.rs` | existing (`single-instance` plugin) |
| DIST-04 | Close to tray, launch at startup opt-in | `README.md` | existing |
| DIST-05 | Excluded apps and protected fields; local observation; cloud redaction | `config.rs`, `input.rs` | existing off-limits list |

## 7. Timecoded demo (brief §7)

| Time | Request | Status | Note |
| --- | --- | --- | --- |
| 0:51 | Paint house with red roof, windows, sun, grass, edits while drawing | gap | JARVIS has drawing tools but this full demo was not run in this session. |
| 1:04 | Same house in Blender | gap | No Blender integration. |
| 1:28 | Front three-quarter Blender view | gap | — |
| 1:46 | Remove sun with approval | gap | — |
| 1:51 | Capture Blender viewport into Excalidraw | gap | No browser tab reuse. |
| 2:11 | Paint drawing side by side in Excalidraw | gap | — |
| 2:29 | Labels under pictures | gap | — |
| 2:42 | Quiet YouTube background playback | existing (partial) | `video.find` exists; quiet background playback behavior not re-verified. |
| 3:02 | Excalidraw comparison into Google Doc | gap | Needs signed-in Google Docs. |
| 3:36 | Five paragraphs below image | gap | — |
| 3:52 | Dismiss picture-in-picture | gap | — |
| 4:15 | Export PDF, attach to WhatsApp self-chat, stop before send | gap | Needs real accounts; send approval rule already exists. |

## 8. Session-close summary

- **Implemented and unit-tested in V9:** incremental speech steering (`core/src/steer.rs`), local 48-tile visual change detection (`core/src/cv.rs`), nested task stack and scratch/previous/original commands (`core/src/agenda.rs`), semantic waits (`wait_for`, `wait_gone`, `watch_id`), 12-provider catalog with NVIDIA NIM and real CLI adapters (`core/src/cli.rs`: ACP, Codex app-server, Claude stream-json), SSE streaming with in-flight cancellation (`providers.rs`), provider routing and shared compressed persistent context (`provider_think.rs`, `context.rs`, `provider_turns` table), Gemini Live `ask_provider` split, MCP stdio server (`mcp.rs`), browser tab reuse by title (`web.rs tab_for`), notch mode with 11 phases (`src/Notch.tsx`, `notchPhase` in `state.ts`), click-through agent cursor (`src/CursorOverlay.tsx`), provider watcher and top-centre placement (`main.rs`), isolated test launch (`JARVIS_TEST_MODE` skips shortcuts, `tests/app.e2e.mjs` sets it).
- **Verified (latest run):** interface 36/36, TypeScript clean, `npm run build` clean, core library 102 pass (2 ignored), engine 29 pass (15 ignored), V8 17 pass, unseen 2 pass, Tauri `cargo check` exit 0. Details in [V9_TEST_RESULTS.md](V9_TEST_RESULTS.md).
- **Separate statuses:** see the Status columns above. Real-verified: Antigravity transport only (ends in license refusal #3501). Mock/in-process tested: HTTP SSE streaming and cancel, MCP server, notch phase mapping, tab-title matching, routing/compression, watcher compile. Not built: Blender/CapCut demo workflows, MCP client management and HTTP transport, authenticated loopback MCP, packaging/updater/signing, most CLI commands, named provider profiles and Test connection, pre-warming/0 ms swap.
- **Not verified:** notch/cursor screenshots vs BUADive reference, real browser tab reuse, a real third-party MCP server, real BYOK/NIM calls, Codex/Claude auto-detect with a real install, real-desktop semantic waits/agenda, and long-session real-provider memory.
- Nothing was committed, pushed, published or installed; the old V6 folder was not modified.
