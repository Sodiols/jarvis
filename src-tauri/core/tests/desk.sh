#!/bin/bash
# Runs window tests on a desktop nobody sees: src-tauri/core/tests/desk.sh <test file> [part of a test's name]
cd "$(dirname "$0")/../../.." || exit 1
out=src-tauri/target/v8; mkdir -p $out; csc=/c/Windows/Microsoft.NET/Framework64/v4.0.30319/csc.exe
for f in Hidden Editor; do
  src=src-tauri/core/tests/fixture/$f.cs
  [ $out/$f.exe -nt $src ] || MSYS_NO_PATHCONV=1 $csc /nologo /target:$([ $f = Editor ] && echo winexe || echo exe) "/out:$(cygpath -w $out/$f.exe)" "$(cygpath -w $src)" || exit 1
done
exe=$(CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} cargo test --no-run --manifest-path src-tauri/Cargo.toml -p jarvis-core --test "$1" 2>&1 | tee $out/build.log | grep -oE '[a-zA-Z0-9_.\\/-]+\.exe' | tail -1)
[ -n "$exe" ] || { grep -E "^error" -A12 $out/build.log | head -80; exit 1; }
export JARVIS_EDITOR="$(cygpath -w $PWD/$out/Editor.exe)"
# Each test gets a process and a desktop of its own, four at a time, because "the window in front" can only be one.
wexe="$(cygpath -w $PWD/$exe)"; rm -f $out/desk-$1-*.log
one() { log=$out/desk-$1-$2.log; $out/Hidden.exe "$(cygpath -w $PWD/$log)" "$wexe" --ignored --nocapture --exact "$2"; code=$?
  if [ $code = 0 ]; then echo "PASS $2 $(grep -oE 'finished in .*' $log)"; grep -E "^ok |stopped in|^ms +[0-9]" $log; else echo "FAIL $2 ($code)"; grep -A3 "panicked at" $log | cut -c1-${WIDE:-1300}; fi; return $code; }
export -f one; export out wexe
"$exe" --ignored --list 2>/dev/null | grep ': test$' | sed 's/: test$//' | grep "${2:-.}" | xargs -P 4 -I{} bash -c "one $1 {}"
