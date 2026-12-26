# Start here

Goal: [PROJECT_GOAL.md](PROJECT_GOAL.md). Checklist, feature by feature: [VIDEO_FEATURE_MATRIX.md](VIDEO_FEATURE_MATRIX.md). V7 is built and runs, but it is not finished: most of it has been tried only with a pretend Google and a filmed pair of hands.

## Still to do

1. Measure memory and processor use in each state (`JARVIS_ONLY=8 node tests/v7.e2e.mjs`). The first try hung; the hand window brought JARVIS to about 1.2 GB.
2. On a quiet desktop, with nobody at the mouse: `node tests/v7.e2e.mjs` in full (part 4, the live window, has never run on a real screen), then the core tests `presses_and_types`, `the_mouse` and `own_window`.
3. The full `npm run test:app`, and Gemma's exam (`talks`), because `ai_rules.txt` changed.
4. No test yet: changing shortcuts in the running app, the first-time setup, the list card.
5. Compare with the three videos once more. Write TEST_RESULTS.md and KNOWN_ISSUES.md, and update PROGRESS.md.

## Only the owner can try

The real Google key and voice, a person in front of the camera, CapCut, Canva, Google Docs and YouTube Studio.

## The app test

`tests/v7.e2e.mjs` takes `JARVIS_EXE`, `JARVIS_CAMERA` (a .y4m film), `JARVIS_HIDDEN=1` (leaves out what needs a real screen) and `JARVIS_ONLY` (parts, such as `1,5`). Parts 8 and 9 run only when named. Part 9 checks that he stands still while something waits for a click.
