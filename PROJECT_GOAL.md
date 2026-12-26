# The goal: V7

Set by the owner on 2026-12-26. JARVIS should have every feature, interaction, animation and useful behaviour of three videos:

1. **A**: [a JARVIS that actually works](https://youtu.be/bl9646MVDA4), Ken Kai. A companion that works in any program.
2. **B**: [I Built JARVIS with Gemini Live](https://www.youtube.com/watch?v=VOmHhN6hBoQ), Eric Tech. The same design with a live voice and long jobs.
3. **C**: [I Built a Jarvis Interface with Claude Code](https://www.youtube.com/watch?v=UTI9oii4J8w), Ilya Savkin. Hand control through a webcam.

What each shows, and where JARVIS stands, is in [VIDEO_FEATURE_MATRIX.md](VIDEO_FEATURE_MATRIX.md). [PROJECT_SPEC.md](PROJECT_SPEC.md) still holds for everything not said here.

## What was asked for

| # | Part | Must have |
|---|---|---|
| 3 | Voice | Real-time talk, interruption, follow-ups, reconnecting by itself, talking while a job runs, speech that goes with the drawing |
| 4 | Seeing | Active program, screen contents, the pointer ("what is this?"), selected text, unnamed buttons and icons by sight, changes, several monitors and any scaling. Unsure what a control does: ask first |
| 5 | Control | Move, click, double and right click, drag, scroll, type, keys, select, copy, paste, windows, browser, forms, unnamed controls, a look afterwards |
| 6 | Drawings | Flowcharts, mind maps, timelines, architecture, graphs, bar, line and pie charts, tables, sketches, animated step by step, interactive. Changed by talking: "add another step", "simpler", "remove that" |
| 7 | Long jobs | No limit of 8 steps. Plan, background, progress, pause, resume, cancel, retries, checkpoints, checks, recovery after a restart, no endless loops, budgets |
| 8 | Panels | Several at once, movable, resizable, collapsible, pinned, glass, smart placing, full screen |
| 9 | Characters | Several original looks; full, small and cursor size; follows the pointer; moves for idle, listening, thinking, speaking, working, error, asking |
| 10 | Knowledge | Chosen folders, read only. TXT, MD, PDF, DOCX, CSV, JSON and more. Incremental, no duplicates, sources, removable |
| 11 | Hands | Tracking, pinch, grab, move, resize, pull apart, throw away, scroll, navigate, air guitar, calibration, sensitivity. Camera off until switched on, always a visible sign, instant off |
| 12 | Live views | Real web pages and real windows in floating panels. Not still pictures |
| 13 | Memory | "Continue what you were doing", "open that again", "do the same for the rest" |
| 14 | Look | Sophisticated and original. No clutter, no decoration without meaning |
| 15 | Speed | This laptop: Ryzen 5 7535U, 15.3 GB with about 3.5 GB free, integrated graphics. Low-resource mode, nothing heavy while idle |
| 16 | Safety | Everything in SECURITY.md stays. Asks before sending, publishing, buying, paying, deleting, sharing, account changes. No shell commands. An emergency stop |
| 17 | Tests | Real tests. A thing that needs hardware is not "verified" until tried on it |

## How to work

- Go through every stage without asking whether to start the next one. Stop only for a real blocker or something that needs the owner's yes.
- Local commits at stable points, on branch `jarvis-v7`. No push, release or deployment without a yes.
- Say plainly what is not verified. "Done" only when everything is.
