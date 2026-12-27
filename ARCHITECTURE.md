# Architecture

```text
companion       \
command center   --typed IPC-->  main.rs  -->  Engine::submit
tray, shortcuts /                            1. refuse if paused, too long, or it looks like a secret
Google (live.rs, google.rs) --> Reach ---->  2. intent.rs: fixed phrases -> one tool, or a list of steps; anything else -> chat
                                             3. tools.rs: risk + autonomy mode -> run now, or ask
                                             4. execute on a thread, with cancel token and time limit
                                             5. verify against the real result
                                             6. store.rs: SQLite record -> event to the window
```

| Part | Job |
|---|---|
| `core/src/engine.rs` | The only way anything runs. Approvals, cancelling, emergency stop, concurrency limit (6) |
| `core/src/session.rs` | The one session for voice, typing and jobs: what is being changed, its first value, what must stay, and the owner's corrections |
| `core/src/truth.rs` | Compares an AI's words with what happened. Used for writing, speech and the history |
| `core/src/adjust.rs` | Gives sliders, numbers and fields exact values, reads them back, and checks that nothing else moved |
| `core/src/human.rs` | Notices the owner's own hands while JARVIS uses the mouse or keyboard |
| `core/src/runs.rs` | When JARVIS started and why he ended |
| `src/player.ts`, `barge.ts`, `speech.ts` | Playing his voice, noticing that somebody talks over him, reading lines aloud in one voice |
| `core/src/tools.rs` | The complete list of abilities, each with risk, limits, verification and rollback |
| `core/src/intent.rs` | Phrase rules and the secret detector |
| `core/src/ai.rs` | Runs the offline AI and speech recognition, and turns its proposals into plans |
| `core/src/ai_tools.json`, `ai_rules.txt` | The actions the AI may propose, and its instructions |
| `core/src/when.rs` | Reads times such as "tomorrow at 9" |
| `core/src/live.rs`, `live_rules.txt`, `live_tools.json` | The live conversation with Google Gemini |
| `core/src/secrets.rs` | The Google key, in Windows Credential Manager |
| `core/src/weather.rs` | Weather from Open-Meteo |
| `src/Home.tsx` | The first page of the window: him, what was last said, the day and this PC |
| `src/Settings.tsx` | The 13 settings sections |
| `src/live.ts`, `public/tap.js` | Microphone and voice streaming for Google |
| `core/src/google.rs`, `google_rules.txt` | Typed requests through Google, step by step, and Google Search |
| `core/src/desktop.rs` | Installed apps, open windows, volume, and the few checked ways anything is opened |
| `core/src/screen.rs` | Reads a window: controls from Windows' accessibility tree, text by Windows' own recogniser |
| `core/src/input.rs` | Pressing, typing and keys in other programs, and what is off limits |
| `core/src/marks.rs` | Highlights: one small layered window that clicks pass through |
| `core/src/record.rs` | Screen recording to MP4 with Windows Media Foundation |
| `core/src/job.rs`, `job_rules.txt` | Long jobs: plan, checkpoints, pausing, budgets, going in circles |
| `core/src/sight.rs` | Finding things by looking, everything with the mouse, selecting text |
| `core/src/knowledge.rs` | Reads chosen folders into an index, and finds passages |
| `core/src/mirror.rs` | Live views of other windows, drawn by Windows' compositor |
| `core/src/drawing_rules.txt` | How both of Google's sides are told to draw |
| `src-tauri/src/panels.rs` | Floating panels and the hand window: opening, placing, moving. Following the mouse |
| `src/draw.ts`, `Drawing.tsx` | Drawings: reading the plain lines, layout, and showing them step by step |
| `src/Panel.tsx` | What is inside a floating panel |
| `src/Character.tsx` | The five characters, drawn in code |
| `src/gestures.ts`, `stage.ts`, `music.ts` | Hands to gestures, what gestures do to panes, strings in the air. No page or camera in them, so they are tested alone |
| `src/tracker.ts`, `Stage.tsx`, `HandsPage.tsx` | The camera, the hand window, and its settings |
| `core/src/web.rs` | Site names, search addresses, public pages as text, Wikipedia |
| `src/Companion.tsx`, `voice.ts` | The small window over the desktop. It owns the microphone and the voice |
| `src/Markdown.tsx`, `text.ts` | Written answers: headings, tables, code, formulas, diagrams |
| `core/src/projects.rs` | Read-only Git queries and handover documents |
| `core/src/store.rs` | SQLite with migrations and FTS5 search |
| `core/src/config.rs` | Typed, validated settings |
| `core/src/resources.rs` | Windows readings, including JARVIS's whole process tree |
| `src/state.ts` | What the core graphic shows, derived only from real tasks |

A task moves through `RUNNING -> VERIFYING -> COMPLETED`, or `AWAITING_APPROVAL` first. It can also end as `UNVERIFIED` (tried, but nobody saw whether it worked), `PARTIAL` (some of it is done), `FAILED`, `CANCELLED` or `BLOCKED` (not understood, or only the owner can say how to go on). Status changes are conditional updates in the database, so an approval works once. After a crash, unfinished tasks are marked failed and never re-run.

## Decisions

1. **Tauri 2, React, TypeScript, Tailwind, Rust, SQLite.** The spec's recommended stack. The core is a separate crate so its tests don't need a window.
2. **Fixed phrases first, then a local model.** Fixed phrases are instant and never wrong. Everything else goes to Gemma 4 E2B on this computer: no cost, no account, nothing sent online.
3. **SQLite compiled in** instead of the Windows copy, so FTS5 and the version are known.
4. **Threads, no async runtime** in the core. At most six tasks run at once.
5. **Settings are JSON**, not the spec's YAML: `serde_json` was already needed, and the Rust YAML library is unmaintained. Names and defaults match the spec.
6. **A damaged settings file is set aside** and JARVIS starts in observer mode, so damage can't widen permissions.
7. **Closing hides to the tray.** Exit is in the tray menu.
8. **Windows system fonts** instead of bundling Inter and JetBrains Mono. Nothing to download, and Bangla works.
9. **Autonomous mode behaves like balanced** for now, because there are no authorised workflows for it to run. The settings page says so.
10. **Forgetting a memory also clears its text from the activity history.**
11. **A reminder is a to-do with a due time.** One table and one list.
12. **Reminders are checked every 5 seconds** instead of using one long timer, which would be wrong after the laptop sleeps. Each is marked and read in one database statement, so it is announced once.
13. **Reminders still fire while JARVIS is paused.** They are the owner's own request and change nothing.
14. **Spoken replies use only voices installed in Windows.** Online voices are filtered out because they would send the text away. This is text to speech, not the realtime voice the spec asks for.
15. **`jiff` for dates and timezones**, because the owner's timezone is a setting and the Rust standard library has none.
16. **A due reminder brings the window up without taking keyboard focus.** Windows drops pop-ups without an error when notifications are switched off, as they are on this PC.
17. **Git is run as a program with fixed, read-only arguments**, not through a library. It reads every repository layout the owner's Git does, and nothing typed becomes an argument except an approved project's path.
18. **Handovers are saved in JARVIS's own folder**, never in the project. What JARVIS can't know, such as test results, is listed as unknown. Coding agents' private transcripts are not read.
19. **The AI must choose an action before it may speak.** Its answer is forced into one of a few JSON shapes with the choice first. With the model's own tool format it picked correctly in 14 of 26 requests and often claimed to have done things; with this, 23 of 26.
20. **False claims are caught in code.** Talk that says "I have added..." or "I'll remind you..." is dropped before it is shown or spoken. The model must then name the action, and the owner must approve it.
21. **The AI proposes, the engine decides.** A proposal becomes the same plan a typed phrase would give, with the same approvals. Times stay in the owner's words and are read by `when.rs`, because small models are bad at dates.
22. **llama.cpp and whisper.cpp run as separate programs**, so a crash can't take JARVIS down and their memory is fully returned. A Windows job object ends them with JARVIS. The processor version is used: the integrated graphics were no faster and took 15 seconds to load instead of 4.
23. **The model unloads after 5 minutes without use** and starts loading as soon as the talk key is pressed.
24. **Hold to talk, no wake word.** The microphone is on only while the button or keys are held, and the window always comes up first.
25. **Google Gemini Live (`gemini-4-live`) for the natural voice**, by the owner's decision on 2026-12-26. Sound goes both ways over one WebSocket opened by the Rust core, so the key never reaches the page. Offline speech stays as the fallback.
26. **Google proposes, the engine decides,** exactly like the offline AI. Functions are blocking, so it can't announce a result before it exists. Deleting waits for a click in the window.
27. **Memories and to-dos are not sent when a conversation starts.** Google gets them only through the `recall` and `list_tasks` functions. The owner's name, work and city are sent.
28. **One quiet window**, by the owner's decision of 2026-12-27, instead of the cinematic HUD of V6 that looked like a demo. One near-black ground, no outlines or glow, and the only colour is his own light, the present moment and what is measured. He is the same figure here and on the desktop. Every reading is real. `tests/gallery/app.html` shows it with made-up data.
29. **The window has no Windows title bar.** The page provides dragging, minimise, maximise and hide.
30. **Settings save themselves** when a field is left.

31. **Apps come from Windows' own list** (`shell:AppsFolder`, what the Start menu shows), not from a list in the code. Text only ever chooses an entry; it never becomes a path or a command. An app that is already open is brought forward.
32. **One engine for voice, typing and the companion.** Google's requests, live or typed, and the steps of a longer request all go through `Reach` into `Engine::begin`, so the approvals are the same everywhere. `tasks.origin` says who asked.
33. **Typed requests use Google when it is on**, by the owner's V6 specification: Gemini Helium, then 3.8 Flash, then 3.6 Flash, each with its own free allowance, then Gemma on this PC. Once something has been done, it never starts over with another model.
34. **Google Search runs in its own short live session**, because on a free key only the live model may search. An answer that came without a search is rejected. Without Google, Wikipedia is used.
35. **The transcript language is set to English.** It was left to automatic detection, which took the owner's accent for Hindi. If Google refuses the setting, the connection is retried without it.
36. **The companion owns the voice**, and the command center is closed for real instead of hidden, which frees its memory.
37. **The companion's window is exactly as large as its content** and can't take the keyboard unless the owner chooses to type, so nothing invisible is ever in the way.
38. **An unknown address is shown to the owner first** (not searches, well-known sites, bare site names or what Google Search itself found) once an AI has read both something private and something written by strangers. Otherwise a hostile page could have it put private facts into a web address.
39. **Saying "stop everything" ends all work but doesn't pause JARVIS.** The button still pauses, as before.
40. **`speak_replies` was replaced by `answer_mode`**, which starts as speaking and writing. The old setting is read and ignored.
41. **Controls are pressed by name through Windows' accessibility tree**, not by moving the mouse. A real click is the last resort, only when nothing covers the control, and the pointer goes back.
42. **Pressing and typing ask by themselves, after looking.** Only then is it known which button "that one" is, so the question names the exact label and program. `must_ask` in `tools.rs` decides; `approved` in a task's details is only ever written by `ask_first`.
43. **Off limits:** terminals (also VS Code's), the Run box, Windows search, system tools, password managers, password fields and address bars. Typing there would be running commands or handling secrets.
44. **It runs inside JARVIS, not in a separate helper process.** Windows' time limits already keep a frozen program from freezing JARVIS.
45. **Chrome describes a page only after being asked what is at a point inside it.** Asking for the whole window returns the frame alone, however often it is asked. See `walk` in `screen.rs`.

46. **Drawings are plain lines, not graphics.** The AI writes "A -> B: yes" and JARVIS draws it. Every line fits a fixed pattern or is skipped, so a hostile page can't put code or pictures into an answer, and every drawing looks like JARVIS. A drawing library would have been megabytes and would have needed raw HTML.
47. **Drawings light up with the speech** by comparing what can be heard by now with the names in the drawing. Google doesn't say which word belongs to which part.
48. **A changed drawing is written again in full.** Boxes with the same name keep their place, so only what is new appears.
49. **A long job's state is in its task's data**, written after every action. A restart, another model or a conversation that got too long all go on from there. Nothing resumes by itself: the owner says so.
50. **A job stays with one model for as long as it answers**, because another can't read its signed notes.
51. **Jobs keep out of the owner's way** by waiting for the mouse and keyboard to be still for 1.3 seconds, and give the owner's window back afterwards.
52. **Each floating panel is a real window**, not a part of one see-through window over the whole screen. Nothing invisible ever catches a click.
53. **Live windows use DWM thumbnails.** They cost next to nothing. Copying pictures 20 times a second would not.
54. **Searching documents uses SQLite's word index, and the AI adds synonyms** to the question. A separate model for meaning would take a few hundred megabytes of memory this laptop doesn't have. If answers miss too much, that is the next step.
55. **Hands are tracked by Google's MediaPipe**, which runs in the window without the internet. It is loaded only when the hand window opens. It is timed on the graphics chip and, when that is slow, on the processor, and the quicker one stays.
56. **Beside the mouse, clicks go through him**, except while something waits for an answer.
57. **He asks only before loss**, or before speaking for the owner without being told. Everything else that was asked for just happens. See SECURITY.md.
58. **Starting with Windows** is one value under the owner's "Run" key, which Task Manager shows. Started that way, only the companion appears.
59. **Only an observed outcome counts as done.** That Windows took a key or a click, or that pixels changed, proves nothing. Without a stated outcome to look for, a press ends as `UNVERIFIED`, and the words for the owner say so. An AI can name the outcome in `expect`.
60. **`Token::touch` is written down right before anything leaves JARVIS.** A failure after it is never "nothing happened", and is never tried again by itself.
61. **Nothing starts over after an effect.** An empty answer, a lost connection or an exhausted model ends the request with the engine's own account of what was done. Google's calls are remembered by number and content across reconnects, so the same call is the same action.
62. **Every value is absolute by the time it is sent.** "Ten less" is worked out once from what was read, so doing it again can't add up. The first value and the value before the last request are kept, because "from the original" and "no, five" mean different things.
63. **A correction raises the session's revision.** Work of an older revision is refused right before it would send something. What was already sent is waited for and read before anything is worked out from it.
64. **The owner's own words beat an AI's reading of them** for changes of values and choices of videos. A spoken correction is carried out from the transcript after 0.65 quiet seconds, and Google's later call for it returns the same result.
65. **His voice waits when it is about work.** Answers to a request to do something are held until they are complete and agree with the evidence. If they don't, Windows' voice says what is true. Ordinary talk goes straight through.
66. **One hand at a time.** `Turn` in `input.rs` is the only way to the mouse, keyboard and controls. It ends on a stop, a correction, another window in front, or the owner's own input, which is told apart by a mark on everything JARVIS sends (Raw Input, only while acting, never which key).
67. **Fields are filled the way typing fills them, and then left.** Windows' accessibility service can show a new value that the program never heard of. The test editor's own log showed it.
68. **The shared view is up to one picture a second**, only when the window changed, because that is what Google accepts. It isn't a video stream, and nothing calls it one.
69. **An AI's request keeps the window it was made in** (`Pin` in `engine.rs`). Before, every action went to whatever was in front at that moment, so switching windows sent the rest of the work into the wrong one. It is chosen when the request is made or its first word is heard, not when an AI has thought about it. It follows what it opened itself, new windows of the same program, and dialogs.
70. **Work goes on behind the owner's window without mouse or keyboard** where a program takes values, text and presses directly. Only a step that needs real keys or clicks waits, until the owner has been still for 7 seconds, and gives them their window back afterwards. Windows' accessibility service raises a program when it presses a button, so Windows' own buttons and lists are told directly (`tell_clicked`, `choose_quietly`), and `Keep` in `input.rs` gives the window back for all others. There is no second mouse pointer: Windows has one, and a hidden desktop can't show the owner's running programs.
71. **A dialog is named, not mistaken for a missing button.** What it says and its buttons go to the owner or the AI, nothing behind it is touched, and a change of a value can go on with "continue".
72. **A covered window is drawn by itself** (`PrintWindow`), so a picture of it never holds what lies on top of it.
73. **One picture a second is Google's limit; the delay before it was ours.** The window is watched here up to 16 times a second, and a change is sent at once or as soon as the next picture is allowed. Where the owner is, and that a dialog opened, goes as words, which have no such limit.
74. **Settings added after V7 live in `config.newer.json`.** V7 refuses a file with a setting it doesn't know and starts in observer mode. New settings go into the list `NEWER` in `config.rs`, then every version since V7 can take turns.
75. **One voice.** What has to be word for word, such as a correction or a typed answer, is read by Google's speech service in the voice he talks with. Results from the owner's lists, notes, files and screen are read by Windows' voice instead, because reading them would send them away. So does everything when Google can't.
76. **Looking something up doesn't stop the talk.** The five actions that only find something out run beside the conversation. Everything that changes something still makes him wait for the result, so that he can't announce it too early.
77. **Interruption in two steps.** The first tenth of a second of a voice lowers his, three out of five end it. A cough only makes him quieter for a moment.
78. **A checked answer comes out at `generationComplete`, not at `turnComplete`.** Google calls a turn complete only after the time it takes to play the answer, so waiting for that would have meant silence for as long as the sentence lasts.
79. **`runs.log` says when he started and why he ended**, because the installed JARVIS was once gone and nothing could tell why.
80. **The offline AI reads its rules once.** The state after reading them is kept in the AI folder (`state\rules-*.bin`, 28 MB, nothing of the owner in it) and loaded in a twentieth of a second. It is made again when the rules or the model change, in the background after a start. It answers by a grammar without blanks, because each piece it writes costs a tenth of a second.
81. **Who made him is written once, in `creator.txt`,** and given to every AI. "Who made you" and questions about Sodiol Sayem are answered from it without any AI. The models by Google and OpenAI are named as tools, because that is true and their licences ask for it.

Not built, because nothing uses them yet: resuming a list of fixed steps after a restart.
