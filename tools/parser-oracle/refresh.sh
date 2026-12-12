#!/bin/sh
# Rebuilds Swift Loom's parser at the pinned commit and rewrites tests/compiler/parsed from its output.
# Usage: refresh.sh <loom checkout>
set -e
pin=6ee56622
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
build=$(mktemp -d)
sh "$here/build.sh" "$1" "$pin" "$build"
cd "$root/tests/compiler/pages"
case $(uname -s) in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; *) exe= ;; esac
"$build/parser-oracle$exe" "$root/tests/compiler/parsed" */*.loom
rm -rf "$build"
