#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${LOOM_SWIFT:?set LOOM_SWIFT to a checkout of Swift Loom}"
passes=${PASSES:-3}
names=${NAMES:-$(ls tests/benchmarks/*.scenario | xargs -n1 basename | sed 's/\.scenario$//')}

cargo build -q --release -p loom-bench --bin loom-runtime-bench
(cd bench/swift && LOOM_SWIFT="$LOOM_SWIFT" swift build -q -c release --build-system native -Xswiftc -enable-testing --product loom-runtime-bench 2>/dev/null)

results=$(mktemp)
run() {
    local label=$1; shift
    local out
    out=$( { /usr/bin/time -l "$@" 2>&1 1>&3; } 3>&1 )
    local line cpu rss
    line=$(printf '%s\n' "$out" | grep -E $'\t(swift-runtime|rust-runtime|rust-still)\t' | head -1)
    cpu=$(printf '%s\n' "$out" | awk '/ real /{print $3 + $5}')
    rss=$(printf '%s\n' "$out" | awk '/maximum resident set size/{print $1}')
    printf '%s\t%s\t%s\t%s\n' "$label" "$line" "$cpu" "$rss" >> "$results"
    printf '%s\n' "$out" | grep 'RESULTS DIFFER' >&2 || true
}
for _ in $(seq "$passes"); do
    for n in $names; do
        run swift bench/swift/.build/release/loom-runtime-bench --rounds 5 . "tests/benchmarks/$n.scenario"
        run engine target/release/loom-runtime-bench --rounds 5 . "tests/benchmarks/$n.scenario"
        run still target/release/loom-runtime-bench --rounds 5 --still . "tests/benchmarks/$n.scenario"
    done
done

python3 -I - "$results" <<'PY'
import statistics, sys
rows, order = {}, []
for line in open(sys.argv[1]):
    parts = line.rstrip("\n").split("\t")
    if len(parts) < 7:
        continue
    label, name, _, ns, _, cpu, rss = parts[:7]
    rows.setdefault((name, label), []).append((int(ns) / 1e6, float(cpu), int(rss) / 2**20))
    if name not in order:
        order.append(name)
med = lambda name, label, k: statistics.median(r[k] for r in rows[(name, label)]) if (name, label) in rows else float("nan")
print("| Benchmark | Swift Loom | Engine | Engine, still | Engine ÷ Swift | CPU, Swift | CPU, engine | Peak, Swift | Peak, engine |")
print("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
for n in order:
    s, e, t = med(n, "swift", 0), med(n, "engine", 0), med(n, "still", 0)
    print("| %s | %.2f ms | %.2f ms | %.2f ms | %.2f× | %.2f s | %.2f s | %.0f MB | %.0f MB |" % (
        n, s, e, t, e / s, med(n, "swift", 1), med(n, "engine", 1), med(n, "swift", 2), med(n, "engine", 2)))
PY
rm "$results"
