#!/bin/sh
# Builds Swift Loom's compiler, unchanged, at a commit into a tool that prints each compiled page whole, cut short and missing a line.
# Usage: build.sh <loom checkout> <commit> <output folder>
set -e
loom=$1 pin=$2 out=$3
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out/loom" "$out/driver/Sources/compiler-oracle"
git -C "$loom" archive "$pin" | tar -x -C "$out/loom"
cp "$here/Dump.swift" "$here/Manifest.swift" "$here/main.swift" "$here/Package.swift" "$out/driver/"
mv "$out/driver/Dump.swift" "$out/driver/Manifest.swift" "$out/driver/main.swift" "$out/driver/Sources/compiler-oracle/"
cd "$out/driver"
swift build -c release
