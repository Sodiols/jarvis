# Reverse engineering log

One entry per engineering problem. Repository details, licences and the full adopted and rejected lists are in [TECHNICAL_REFERENCES.md](TECHNICAL_REFERENCES.md).

## How do mature assistants keep actions under control?

- **Studied:** OpenSky `AGENTS.md`, `SECURITY.md`, `app/commands.js`, `app/input-guard.js`; Roamies `AGENTS.md`, `sidecar/safety.mjs`, `tauri.conf.json`. Source reading only.
- **Found:** both route actions through one small, heavily tested decision layer, and both treat model and page text as data. Roamies checks every path twice: as written, and where links really lead. OpenSky keeps approval out of the surface that asks for the action.
- **Built:** `Engine::submit` as the only entrance, a fixed tool list with no shell access, and one-use approvals stored in the database.
- **Evidence:** `core/tests/engine.rs` covers refusal, single use, observer mode, emergency stop, restart recovery and links leading outside approved folders.

## Tooling

REA (Reverse Engineer Anything) 7.2.0 is registered as an MCP server for this folder only, using its own Node.js in `D:\sayem\rea-runtime`. It analyses built applications. For ordinary source repositories, read the source.
