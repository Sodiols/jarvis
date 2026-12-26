# Technical references

Read on 2026-12-25 by cloning and reading source. No code from either project was run or copied.

## OpenSky

- https://github.com/saadkamal/opensky at `c6f47dff2336852ead59430d3fef2b24bde3239e`, MIT licence
- Electron and plain JavaScript; `koffi` for native calls. Voice and screen control on macOS, Windows and Linux. Large main process (`app/main.js`, about 4,300 lines).

| Idea | Decision |
|---|---|
| Built-in commands run locally with no model call | **Adopted.** All current requests work this way |
| No timer, model reply or synthetic event can approve an action | **Adopted.** Only a click in the window calls `decide`, once per task |
| Approved app list with aliases; unknown names are refused | **Adopted**; since V6 the list is Windows' own Start menu list |
| Check the whole batch, then recheck cancel and focus before each input | **Later**, for keyboard and mouse control |
| Pause when the person moves the mouse during automation | **Later**, same phase |
| Electron | **Rejected.** Bundles a browser; WebView2 is already part of Windows 11 |

## Roamies

- https://github.com/KenKaiii/Roamies at `ce779ad68899a3ce0b17afbecf060a8f7885177e`, **AGPL-3.0**
- Tauri 2 shell, a bundled Node.js process running the agent, and separate Rust helpers for voice and for Windows UI Automation. Its speech model is about 670 MB (its README).
- The licence means ideas only. Copying code would place JARVIS under the AGPL.

| Idea | Decision |
|---|---|
| One tested rule layer (allow, ask, block) that every tool passes through | **Adopted** as `needs_approval` and the gateway, written independently |
| Resolve links before trusting a path | **Adopted** in a simpler form: file search never follows links or junctions |
| Never read known secret locations | **Later**, needed once a tool reads file contents |
| Windows UI Automation in a separate helper process | **Not yet needed.** Since V6 JARVIS reads names and places through it, in-process with time limits; pressing things would deserve the separate process |
| Node.js process for the agent | **Rejected.** One more runtime and more memory; Rust covers the current need |
| No content security policy (`csp: null`) | **Rejected.** JARVIS sets a strict one |

The owner named a video of Roamies as a model for V7 on 2026-12-26. V7 was built from what the video shows, without opening its code.

## MediaPipe Tasks Vision

- https://www.npmjs.com/package/@mediapipe/tasks-vision 1.5.0, Apache-2.0, by Google. The model is `hand_landmarker.task` (float16, version 1), SHA-256 `fbc2a30080c3c557093b5ddfc334698132eb341044ccee322ccf8bcf3607cde1`.

Not reviewed yet: provider adapters, voice pipelines, and the other projects in section 09 of the spec. They belong to later phases.
