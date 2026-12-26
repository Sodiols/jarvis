# Start here

Goal: [PROJECT_GOAL.md](PROJECT_GOAL.md). Checklist, feature by feature: [VIDEO_FEATURE_MATRIX.md](VIDEO_FEATURE_MATRIX.md). V7 is built and runs, but it is not finished: most of it has been tried only with a pretend Google and a filmed pair of hands.

## Still to do

1. On a quiet desktop, with nobody at the mouse, about ten minutes: `node tests/v7.e2e.mjs` in full (part 4 has never run), the core tests `presses_and_types`, `the_mouse` and `own_window`, and `npm run test:app` three times. That one speaks aloud.
2. Fix what they find. What is unproven is in [KNOWN_ISSUES.md](KNOWN_ISSUES.md), and what was run in [TEST_RESULTS.md](TEST_RESULTS.md).
3. Look at what the hand window leaves in memory after it closes (about 85 MB).

## Only the owner can try

The real Google key and voice, a person in front of the camera, CapCut, Canva, Google Docs and YouTube Studio.

## The app test

`tests/v7.e2e.mjs` takes `JARVIS_EXE`, `JARVIS_CAMERA` (a .y4m film), `JARVIS_HIDDEN=1` (leaves out what needs a real screen) and `JARVIS_ONLY` (parts, such as `1,5`). Parts 8, 8h, 8p (memory and processor), 9 (stands still for a click) and 10 (first start) run only when named.
