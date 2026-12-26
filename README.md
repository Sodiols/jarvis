# JARVIS

A personal assistant for Windows 11. You can talk to it or type. By default everything runs on this computer: a small AI model understands free speech and nothing is sent online. With your own Google key it can also hold a natural live conversation through Google.

JARVIS lives over your desktop as a small **companion**. It shows what it is doing and writes longer answers above itself. It appears when JARVIS starts and stays until you hide it; under Screen in the settings it can also appear only when needed. Drag it where you like.

| Keys | What happens |
|---|---|
| `Ctrl+Alt+Space` | Talk, from any program |
| `Ctrl+Alt+H` | Show the companion ready for typing, or hide it |
| `Ctrl+Alt+J` | Open the command center: readings, history, memory and settings |
| `Esc` | Stop reading aloud, or hide the companion |

**To talk offline:** hold the **Hold to talk** button, or hold `Ctrl+Alt+Space` from anywhere, speak, and let go. Talking again interrupts it. The first time, allow the microphone.

**To use Google:** add a key under Dashboard > Start, or AI. What you type is then answered by Google too, and it can search the internet and do several things in a row. To talk, press talk once and just speak; you can interrupt it. Press again to end. It also ends after 3 quiet minutes. When the free allowance runs out it goes back to the offline voice.

These phrases work instantly, without the AI:

| Say | What happens |
|---|---|
| `system status` | Reads processor, memory, disk and battery |
| `open Chrome`, `I need Word`, `minimize Chrome` | Opens any app in your Start menu, or brings it forward |
| `open YouTube`, `open downloads`, `open my jarvis project` | Opens a website, a folder, or a project in VS Code |
| `search Google for tauri docs`, `search for react tutorials on YouTube` | Opens the search in your browser |
| `look up the latest Next.js release` | Searches the internet and tells you what it found, with sources |
| `open Chrome and search for tauri docs` | Does both, and stops if the first one fails |
| `what is on my screen?`, `what does this error mean?` | Reads the window you are using and explains it |
| `where is the settings button?`, `remove the highlights` | Outlines it on your screen |
| `watch my screen and guide me to change my wallpaper`, `stop watching` | Tells you the next step as you go |
| `start recording my screen`, `record this window`, `pause recording`, `stop recording`, `show me the recording` | Saves a video in Videos, JARVIS |
| `open my latest screenshot`, `find my most recent PDF in Downloads and open it` | Opens the newest file of that kind |
| `click the settings button`, `tick remember me`, `click number 2` | Presses it in the program you are using, outlining it first |
| `type hello into the search box and press enter` | Types it, and reads the field back to check |
| `press enter`, `scroll down`, `go back`, `refresh`, `close this tab`, `undo`, `save it` | Presses that key or shortcut |
| `set the volume to 40`, `mute` | Changes the volume |
| `keep that on screen`, `make it bigger`, `copy that code`, `close the explanation`, `hide JARVIS` | Controls the companion |
| `stop everything` | Ends talking, recording, guiding and all running work |
| `find files named invoice` | Searches names in your approved folders |
| `remind me at 6 pm to upload` | Brings up the companion at that time, plus a Windows notification if you have those switched on. Also: `in 20 minutes`, `tomorrow at 9`, `on Friday evening` |
| `add task edit the intro`, `my tasks`, `done 2`, `delete task 2` | Keeps your to-do list |
| `what's the weather` | Today's weather for the city you set under You |
| `brief me` | Sums up what is late, what is due today and any computer problems |
| `my projects`, `status of shop` | Shows branch, uncommitted changes and recent commits, for folders you add in Settings |
| `handover for shop: finish the checkout` | Writes a document so Claude Code or Codex can continue, with a button to copy it |
| `remember that I upload every 3 days` | Saves a memory |
| `what do you remember about uploads` | Searches your memories |
| `forget 3` | Deletes a memory, after you say yes |
| `clear history` | Deletes finished activity, after you say yes |

Answers are spoken and written; Settings, Voice can switch to only one of them. The **Stop everything** button cancels all work and refuses new requests until you resume, even after a restart. Closing the command center keeps JARVIS in the system tray; choose **Exit** there to quit. Reminders only fire while JARVIS is running; any it missed are shown the next time it starts.

Your data is in `%APPDATA%\com.sodiol.jarvis` (`jarvis.db`, `config.json` and `handovers`). Set `JARVIS_DATA_DIR` to use another folder.

## The AI files

JARVIS looks in `D:\sayem\jarvis-ai` (about 3.6 GB). Without them it still works with the fixed phrases, and with Google.

| File | Source | Licence |
|---|---|---|
| `models\gemma-4-E2B_q4_0-it.gguf` | [google/gemma-4-E2B-it-qat-q4_0-gguf](https://huggingface.co/google/gemma-4-E2B-it-qat-q4_0-gguf) | Apache 2.0 |
| `models\ggml-base-q5_1.bin` (used), `ggml-small-q5_1.bin` (slower, more accurate) | [ggerganov/whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp) | MIT |
| `llama\` | [llama.cpp](https://github.com/ggml-org/llama.cpp) build b13368, Windows CPU | MIT |
| `whisper\` | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) build b5907, Windows x64 | MIT |

## Build it

Needs Node.js, Rust (MSVC) and Visual Studio Build Tools with the Windows 11 SDK.

```powershell
npm install --ignore-scripts
npx tauri dev
```

`npx tauri build --no-bundle` creates `src-tauri\target\release\jarvis.exe`, which needs none of those tools to run. See [ARCHITECTURE.md](ARCHITECTURE.md), [SECURITY.md](SECURITY.md) and [PROGRESS.md](PROGRESS.md).
