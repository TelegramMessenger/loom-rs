#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${LOOM_SWIFT:?set LOOM_SWIFT to a checkout of Swift Loom}"
(cd bench/swift && LOOM_SWIFT="$LOOM_SWIFT" swift build -q -c release --product loom-answers)
answers=bench/swift/.build/release/loom-answers
out=tests/interpreter/answers
rm -rf "$out"
libraries=()
for manifest in $(ls tests/compiler/libraries/*.json | sort); do libraries+=(--library "$manifest"); done
for folder in tests/compiler/pages/* tests/benchmarks tests/interpreter/pages; do
    mkdir -p "$out/$(basename "$folder")"
    prelude=()
    [ -f "$folder/prelude.loom" ] && prelude=(--prelude "$folder/prelude.loom")
    case "$folder" in tests/compiler/*) used=("${libraries[@]}") ;; *) used=() ;; esac
    "$answers" "$out/$(basename "$folder")" ${used[@]+"${used[@]}"} ${prelude[@]+"${prelude[@]}"} "$folder"/*.loom
done
