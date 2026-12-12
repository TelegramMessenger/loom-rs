#!/bin/sh
# Rebuilds Swift Loom's compiler at the pinned commit and rewrites tests/compiler/compiled from its output.
# Usage: refresh.sh <loom checkout>
set -e
pin=6ee56622
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build=$(mktemp -d)
sh "$here/build.sh" "$1" "$pin" "$build"
cd "$root/tests/compiler"
case $(uname -s) in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; *) exe= ;; esac
mkdir -p compiled
libraries=
for manifest in libraries/*.json; do libraries="$libraries --library $manifest"; done
for folder in pages/*; do
    prelude=
    if [ -f "$folder/prelude.loom" ]; then prelude="--prelude $folder/prelude.loom"; fi
    SWIFT_DETERMINISTIC_HASHING=1 "$build/driver/.build/release/compiler-oracle$exe" compiled $libraries $prelude "$folder"/*.loom
done
rm -rf "$build"
