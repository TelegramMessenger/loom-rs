#!/bin/sh
# Builds Swift Loom's lexer and parser at a commit into a tool that prints parse trees, with each page cut short and missing a line.
# Usage: build.sh <loom checkout> <commit> <output folder>
set -e
loom=$1 commit=$2 out=$3
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out/src"
show() { git -C "$loom" show "$commit:Sources/$1"; }
show LoomCompiler/Syntax.swift | grep -v '^import LoomCore' > "$out/src/Syntax.swift"
show LoomCompiler/Parser.swift | grep -v '^import LoomCore' > "$out/src/Parser.swift"
show LoomCompiler/Types.swift | grep -v '^import LoomCore' | sed '/^struct TypeCompletion/,$d' > "$out/src/Types.swift"
show LoomCompiler/TimerActions.swift | grep -v '^import LoomCore' | sed '/^extension Codegen/,$d' > "$out/src/TimerActions.swift"
show LoomCompiler/Modules.swift | sed -n '/^struct ModuleImport {/,/^}/p' > "$out/src/Modules.swift"
show LoomCore/Expr.swift | sed '/^public enum Instr/,$d' > "$out/src/Expr.swift"
cp "$here/Stubs.swift" "$here/Dump.swift" "$here/main.swift" "$out/src/"
case $(uname -s) in MINGW* | MSYS* | CYGWIN*) exe=.exe ;; *) exe= ;; esac
swiftc -O -module-name ParserOracle "$out"/src/*.swift -o "$out/parser-oracle$exe"
