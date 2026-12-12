#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${LOOM_SWIFT:?set LOOM_SWIFT to a checkout of Swift Loom}"
passes=${PASSES:-5}

cargo build -q --release -p loom-bench
(cd bench/swift && LOOM_SWIFT="$LOOM_SWIFT" swift build -q -c release -Xswiftc -enable-testing)

results=$(mktemp)
for _ in $(seq "$passes"); do
    (cd bench/swift && ./.build/release/loom-bench-swift --rounds 5 --folder ../../tests/benchmarks) >> "$results"
    ./target/release/loom-bench --rounds 5 >> "$results"
    python3 -I tests/benchmarks/benchmarks.py --rounds 5 >> "$results"
done

python3 -I - "$results" <<'PY'
import statistics, sys
times, checks, order = {}, {}, []
for line in open(sys.argv[1]):
    name, engine, ns, check = line.rstrip("\n").split("\t")
    times.setdefault((name, engine), []).append(int(ns))
    checks.setdefault(name, set()).add(check)
    if name not in order:
        order.append(name)
ms = lambda name, engine: statistics.median(times[(name, engine)]) / 1e6 if (name, engine) in times else None
print("| Benchmark | Swift, stack machine | Swift, fastest | Rust, `vm.rs` | Rust, machine | CPython | Machine ÷ Swift's faster |")
print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
for name in order:
    vm, best, rust, machine, py = ms(name, "swift-vm"), ms(name, "swift-best"), ms(name, "rust-vm"), ms(name, "rust-machine"), ms(name, "python")
    bar = min(vm, best)
    cell = lambda v: "" if v is None else "%.1f ms" % v
    print("| %s | %s | %s | %s | %s | %s | %.2f× |" % (name, cell(vm), cell(best), cell(rust), cell(machine), cell(py), machine / bar))
    if len(checks[name]) != 1:
        print("RESULTS DIFFER for %s: %s" % (name, checks[name]), file=sys.stderr)
PY
rm "$results"
