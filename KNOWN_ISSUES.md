# Known issues

## V9 (branch `v9`, work in progress)

- **Provider selection is not wired to chat yet.** The catalog, discovery, config fields and Settings list exist, and `jarvis providers` finds real CLIs on this PC. Chat still uses Google Gemini or local Gemma. HTTP request builders for OpenAI, Anthropic and Gemini were never sent to a real endpoint.
- **CLI/ACP provider adapters are not built.** Only catalog/discovery and the `providers`, `uia-dump`, `net-check` commands exist.
- **Semantic waits are not proven on a real window.** `wait_for`, `wait_gone` and `watch_id` compile and parse, but no real application was waited on in this session.
- **Agenda resume was tested with unit/integration tests only.** Auto-resume when an unrelated task finishes without `scratch that` is not implemented; only scratch/replacement paths resume.
- **Notch/companion visual parity is incomplete.** Palette and 224 px sidebar changed, but notch geometry/states, expanded rows and companion timeline are not built, and no screenshot comparison was done.
- **Not started:** agent cursor overlay, browser tab reuse, Blender/CapCut/Excalidraw/Google Docs demo workflows, MCP, installer, updater/signing, full CLI, long-session pre-compaction.
- **Full `npm run test:app`, real desktop tests and Tauri build bundle were not run.**

## V8 and V8.1: what is open

- **Real Google was never used**, only a pretend one on this PC. New in V8.1 and read only from Google's documentation: reading aloud with the speech service, looking things up beside the talk, Indian English for listening, the shorter pause at the end of a sentence. If Google refuses how a conversation is set up, he asks for less, twice. The rest shows in the [owner's checklist](OWNER_CHECKLIST.md).
- **No Bangladeshi accent was ever heard by a test.** `en-IN` first is a guess from Google's list of languages and could be worse than before.
- **CapCut was never opened.** Values painted by a program itself are read by Windows' text recognition and changed by double-clicking the number, typing and Enter. In CapCut that may need another gesture.
- **Behind the owner's window he can't do everything.** Values, text into a named field and presses work without mouse and keyboard, tried in Windows' own controls and in Edge. Keys, dragging, painted numbers, right clicks and programs without named controls need the front, so he waits for 7 quiet seconds. CapCut is probably one of those.
- **Typing with keys can lose a few letters to another window** that comes forward in that very moment, 6 at most by design. He stops and says so.
- **A program that insists on coming forward** when one of its buttons is pressed gets sent back within milliseconds. A letter typed in just that moment could land there. Not seen with Windows' own controls; not tried with the owner typing beside Edge or Chrome.
- **He has no mouse pointer of his own.** Windows has one. A second desktop would have its own, but can't show programs that are already open.
- **The first time somebody talks over him in a conversation, it can take a second.** The browser part removes his echo and swallows the first word while it is still learning. After that 0.2 to 0.4 seconds, measured with a computer voice in a pretend microphone.
- **Windows shows a new value, but did the program take it?** Fields and old sliders are changed the way a person would, and the test editor's own log agrees. Another program could still ignore it, and JARVIS would not know.
- Qt, WPF and similar programs get their text typed instead, because they may ignore a value given directly. Tried with none of them.
- His voice while talking and while reading come from two Google services with the same voice name. Whether they sound the same was not heard.
- **Without Google, a spoken request takes 4.5 to 6 seconds** from letting go of the button. About 1.2 are listening, the rest is the offline AI writing its answer at 11 pieces a second, which is this laptop's limit.
- Private results are read by Windows' voice on purpose, so there are still two voices.
- Claims are recognised in English wordings that are listed in `truth.rs`. An unusual one can slip through in writing; aloud too.
- "From the original" is known until JARVIS is closed, or 20 minutes pass without a change.

## Not tried for real

Tests never use the owner's Google key, so these work only against a pretend Google so far: live voice in V7, drawings, long jobs, finding buttons without names, and answers from documents.

- **Hand control** has been tried with a photo of real hands through a pretend camera. Nobody has pinched, thrown or played anything yet, and no real clap has been heard.
- **CapCut, Canva, Google Docs, YouTube Studio and web code editors** were never tried. The mouse was tested in a window that draws everything itself, like CapCut.
- **Ticking a box in another program** failed once in about ten runs, with an unknown cause.
- **"Allowed" said aloud** was tried only with a pretend Google.
- The first-time microphone question is tested up to JARVIS standing still and clickable. The click on "Allow" itself was not.

## Limits

- The hand window takes about 650 MB and 7% of the processor. About 85 MB stay in use after it closes, until JARVIS is restarted.
- The very first start of hand control on a computer can take over ten seconds, later ones about six.
- Each floating panel that was opened and closed leaves a little under 1 MB.
- Next to the mouse there are no buttons for a recording, because clicks go through him. Say or type "stop recording".
- **Without Google, questions about the present can get an old answer.** "Who is the prime minister of Japan right now?" was answered with somebody from the 1940s, because the offline way reads the first Wikipedia page that fits. The source is shown.
- In VS Code, JARVIS didn't find "Open Folder", though it pressed "File". Seen in V6, not looked into.

## Left out on purpose

- Skills that run commands. JARVIS never runs a shell command.
- Posting, sending, buying and deleting without a yes, also where a video shows it.
- Calendar, Gmail and other accounts. They need a sign-in that isn't built.

## V9 providers and UI (status as of 2026-12-28)

- **Antigravity is signed in, but the installed account reports "You do not have a valid license of this product (#3501)" over `agy acp`.** JARVIS authenticates and opens a session, and the refusal is reported as a failed request, not a success. This does not block other providers or commands.
- Codex, Claude Code, Cursor, OpenCode, Grok, Kiro and Pi are not installed on this PC. Their adapters compile and follow the vendor protocols studied from the reference, but none was run against a real signed-in program. Settings and the 20 s provider watcher now refresh installed/signed-in state live; a real newly installed CLI was not tested.
- OpenAI, Anthropic, Gemini BYOK and NVIDIA NIM were never called with a real key. HTTP now streams SSE and cancels in flight; that path is proven only against a local fake server, not a vendor endpoint.
- Automatic routing (`provider_routing: auto`), shared compressed context and persistent `provider_turns` memory are unit-tested. No real long session, pre-warming or 0 ms swap was run.
- MCP server over stdio (`jarvis mcp`) exposes read-only tools only; MCP client management, authenticated loopback HTTP and `connect` are not built. No external MCP client was connected yet.
- Notch mode and the click-through agent cursor build and type-check, but were not visually compared with BUADive reference screenshots. Real browser tab reuse was not run against a real browser.
- Blender, CapCut, Excalidraw demo workflows, packaging/updater/signing and most CLI commands remain open. The provider's own tools and permission requests are always refused; it only proposes JARVIS's listed actions.
