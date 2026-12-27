# Security, permissions and privacy

Accounts, production systems and published releases need the owner's own go-ahead. The one key JARVIS uses is a Google Gemini key made for it alone and without billing, so that a stolen key costs nothing. Notes about this particular computer are in `SECURITY.local.md`, which stays on it.

## What JARVIS may do

| Risk | Tools | Observer | Balanced | Autonomous |
|---|---|---|---|---|
| Read only | system status, file search, memory search, task list, briefing, project list and status, looking things up, reading a public page, reading the screen, chosen documents, highlights, looking back, stop | Runs | Runs | Runs |
| Low risk | open an app, website, folder, project or the newest file, press, type or use the mouse in another program, a long job, a floating panel, playing a video, starting hand control, change a window or the volume, start or pause a recording, save memory, add, finish or reopen a task, write a handover | Asks | Runs | Runs |
| Destructive | forget memory, delete task, clear history | Asks | Asks | Asks |

- **In other programs he does what the owner asks**, by the owner's decision of 2026-12-27: scrolling, clicking, typing, keys and closing windows need no yes, also when Google chose the button. He asks before anything labelled like Delete, Overwrite, Pay or Buy, and before dragging in File Explorer, because that moves files. Labels like Send, Post, Allow, Install or Sign in are asked about unless the owner's own request says so ("click send"). "OK" and "Yes" are judged by the question on the screen. The label decides, so a button with a harmless name that does harm would get through.
- **What that gives up:** a hostile page could talk Google into pressing harmless-looking buttons or typing something. It still can't delete, pay, send or post that way without a question. "Ask before every change", under Behaviour, brings back a question for each step.
- **Saying or typing "allow" or "no"** answers the question that is showing. Only the owner's own words count, said after the action was asked for, and only when they are nothing but an answer. An AI can't answer for the owner. A voice near the microphone during a conversation could.
- **Things without a name** are found by showing Google the window, after the same yes as any other look. When it can't be told what something does, the place is outlined and the owner is asked. The yes counts for that place only, and not if it looks different by then. Double-clicking in File Explorer is refused, because it can start programs. Dragging there asks.
- **Pasting** asks and shows the text when it was Google's idea. Text that looks like a secret is never pasted.
- **Long jobs** use the same actions with the same questions. They wait while the owner uses the mouse or keyboard, stop when they go in circles, and end after a set number of actions or minutes. Ctrl+Alt+End, which can be changed, stops everything at once: jobs, mouse, recording, talking and the camera.
- **Never:** terminals, the Run box, Windows search, system tools, password managers, password fields and address bars. Programs running as administrator refuse JARVIS by themselves.
- There is no tool for shell commands or programs from a path. Apps can only be opened from the Start menu's own list, and files only when they are of a kind that just shows something.
- **The screen** is read only when asked, on this PC, and no picture is kept. Before Google gets a picture or the text of a window, the owner has to press Allow. That counts for 30 minutes, or until "stop everything". "Always allow", or the switch under Screen, ends the questions. Text that looks like a secret is left out, and then no picture is sent either. Text inside pictures can still slip through.
- **Showing Google the window while talking** is a switch of its own, off at first. It lasts only as long as the conversation, always shows a sign, and leaves out JARVIS himself, everything that is off limits, windows that keep themselves from being pictured, and pictures that seem to show a password or key. Switching it off takes effect before the next picture.
- **Working behind your window.** While you use another window he may go on in the one you asked about: values, text into named fields, and buttons, with the same questions as always. He never uses the mouse or keyboard while you do.
- **Reading aloud in his Google voice** (Settings, Voice, One voice) sends the sentence to Google. Anything from your lists, notes, files, projects, history or screen, and anything that looks like a password, is read by Windows' voice on this PC instead.
- **Your own words** (Settings, Voice, Words I should know) go to Google when you talk through Google.
- **Finding files** tells Google the file's name and its folder's name when Google asked for the search, and never the whole path.
- **While your window is shown to Google**, the name of the program in front and its title go along.
- **Changing values** follows the same rules as typing: never in address bars, terminals or password fields. "Show me where" and other questions can't change anything, whatever an AI asks for.
- **While JARVIS uses the mouse or keyboard** he notices that the owner's own are used, so that he can let go. Only that something was used is counted, never which key, and only during those moments.
- **Documents:** only folders the owner chose, never changed, and links out of them are not followed. Their text is indexed in the same database as everything else. Lines that look like secrets are left out. Before passages go to Google the owner has to press Allow, which counts for 30 minutes, unless "Let Google use them without asking" is on.
- **Camera:** off until hand control is switched on in Settings, then on only while the hand window is open, which shows a green light. Hands are found on this PC by a program that comes with JARVIS. No picture is kept or sent. In the full-screen hand window the microphone also listens for a clap; that sound goes nowhere.
- **Hands as the mouse** are the owner's own hands, so they are not asked about. Only the hand window can do this, and only while hand control is on. The button is let go of when the hand or the window is gone.
- **Floating web pages** run in JARVIS's own browser without the owner's sign-ins. They get none of JARVIS's commands and can only go to web addresses.
- **Live windows** are drawn by Windows itself and nothing is copied. A click there is passed to the real window, except to those that are off limits.
- **Recordings** need a request, always show a sign with a stop button, stay in Videos, JARVIS, and are never uploaded. Sound is off until switched on in Settings.
- **Public pages** are read only over https, never from this computer or the home network, and without any sign-in.
- **The AI can only propose actions from this list.** It is held to the same approvals, and can misunderstand: a wrong low-risk action, such as a wrong memory or task, can happen without asking. Its replies say what was saved so mistakes are visible. Observer mode asks before every change.
- **Microphone, offline:** on only while the talk button or Ctrl+Alt+F is held. The recording is passed through memory to speech recognition on this computer and is never saved. The recognised text is kept in the history.
- **Microphone, Google voice:** on from the first press until the second, until 3 quiet minutes pass, or until Stop. The main screen shows "Your voice is going to Google" the whole time.
- **What Google receives:** the owner's voice, typed requests that aren't simple commands, recent exchanges Google itself took part in, the owner's name, work, city and the time; and memories, to-dos or results only when it asks for them through a listed function. On a free key Google may use this to improve its products. It can't read the settings, the history or files.
- **The Google key** is in Windows Credential Manager, encrypted for this Windows account. The page can set or delete it but not read it. It is only ever sent to Google's address; tests can redirect it only to this computer.
- **Looking things up** sends the question to Google, or to Wikipedia when Google is off.
- **Weather** sends the city to Open-Meteo, only when asked.
- **AI programs** listen only on this computer, on a random port with a new random key each start, and end with JARVIS.
- File search reads names only, stays inside approved folders and does not follow links.
- Project tools run Git with fixed read-only arguments, only in folders the owner adds. Hooks, the file monitor and signature programs are switched off, because a repository's settings can start programs. A repository's content filters (such as Git LFS) can still run, as with any `git status`, so add only trusted projects.
- File names and commit messages that look like secrets are left out before anything is saved or shown.
- The window can call only the commands listed in `main.rs` and has no Tauri file, shell or network permissions. A content security policy blocks remote content.
- No administrator rights are needed.

## What is stored

Requests, results, tasks and memories, in `%APPDATA%\com.sodiol.jarvis`, unencrypted. Any program running as you can read them. There is no telemetry. What is sent to Google and Open-Meteo is described above.

Requests that look like they contain a password, key or token are refused before anything is saved. The detector uses keywords and known key formats, so it can miss an unlabelled password.

## Known gaps

- Forgetting a memory erases it and the record of saving it. If the AI repeated it in another reply, that reply stays until you clear the history.
- A person or picture in front of the camera can make gestures too. Hand control is for when the owner sits there.
- What Google says about a picture can be wrong, also about what a button does. Names that sound like buying or deleting always ask.
- JARVIS trusts the files in `D:\sayem\jarvis-ai`. They were checked against published checksums when downloaded, not at every start.
- The app is unsigned.
- On 2026-12-25 all 461 Rust crates and all npm packages were checked against public advisories: no known vulnerabilities. `zbus_names`, `zvariant` and `zvariant_derive` are marked unmaintained; they belong to Tauri's Linux support and are not in the Windows build.
