#!/bin/bash
# Runs tests/v8.e2e.mjs on a desktop nobody sees. JARVIS_EXE names the build; the isolated one is the default.
cd "$(dirname "$0")/.." || exit 1
out=src-tauri/target/v8
[ -f $out/Hidden.exe ] && [ -f $out/Editor.exe ] || { echo "Run src-tauri/core/tests/desk.sh editor first: it makes the test windows."; exit 1; }
export JARVIS_EXE="$(cygpath -w "$(realpath "${JARVIS_EXE:-src-tauri/target/try/release/jarvis.exe}")")" JARVIS_EDITOR="$(cygpath -w $PWD/$out/Editor.exe)"
[ -n "$JARVIS_SHOTS" ] && mkdir -p "$JARVIS_SHOTS"
log=$(basename "${1:-tests/v8.e2e.mjs}" .e2e.mjs)-app.log
$out/Hidden.exe "$(cygpath -w $PWD/$out/$log)" "$(cygpath -w "$(which node)")" "$(cygpath -w $PWD/${1:-tests/v8.e2e.mjs})"; code=$?
tail -${LINES_MAX:-40} $out/$log; exit $code
