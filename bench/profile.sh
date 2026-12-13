#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=${1:?usage: bench/profile.sh benchmark [seconds] [engine|swift]}
seconds=${2:-8}
engine=${3:-engine}
if [ "$engine" = swift ]; then
    command=(bench/swift/.build/release/loom-runtime-bench --rounds 100000 . "tests/benchmarks/$name.scenario")
else
    cargo build -q --release -p loom-bench --bin loom-runtime-bench
    command=(target/release/loom-runtime-bench --rounds 100000 . "tests/benchmarks/$name.scenario")
fi
trace=$(mktemp)
"${command[@]}" > /dev/null &
pid=$!
sleep 1
sample "$pid" "$seconds" -mayDie -file "$trace" > /dev/null 2>&1
kill "$pid" 2> /dev/null || true
python3 -I - "$trace" <<'PY'
import re, sys
text = open(sys.argv[1]).read()
clean = lambda n: re.sub(r"Cs[A-Za-z0-9]+_", "", n)
own = {}
for line in text[text.find("Sort by top of stack"):].splitlines()[1:]:
    m = re.match(r"\s+(\S+)\s+\(in [^)]*\)\s+(\d+)", line)
    if m:
        own[clean(m.group(1))] = own.get(clean(m.group(1)), 0) + int(m.group(2))
total = sum(own.values()) or 1
inclusive = {}
for line in text[text.find("Call graph:"):text.find("Total number in stack")].splitlines():
    m = re.match(r"[\s+!:|]*(\d+)\s+(\S+)", line)
    if m:
        inclusive[clean(m.group(2))] = max(inclusive.get(clean(m.group(2)), 0), int(m.group(1)))
top = max(inclusive.values() or [1])
print("Own time")
for k, v in sorted(own.items(), key=lambda kv: -kv[1])[:25]:
    print("%6.1f%%  %s" % (100 * v / total, k[:120]))
print("\nWith what it calls")
for k, v in sorted(inclusive.items(), key=lambda kv: -kv[1])[:40]:
    print("%6.1f%%  %s" % (100 * v / top, k[:120]))
PY
rm "$trace"
