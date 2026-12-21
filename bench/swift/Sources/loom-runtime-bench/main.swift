import Foundation
import LoomBenchShared
import LoomCompiler
import LoomCore

var arguments = Array(CommandLine.arguments.dropFirst())
var rounds = 5
var only: String?
while let flag = arguments.first, flag.hasPrefix("--") {
    switch flag {
    case "--rounds": rounds = Int(arguments[1])!
    case "--only": only = arguments[1]
    default: fatalError("usage: loom-runtime-bench [--rounds n] [--only name] root scenario...")
    }
    arguments.removeFirst(2)
}
let root = URL(fileURLWithPath: arguments.removeFirst())
let declared = try manifests(root)

func row(_ n: Int) -> Value { .record(["id": .int(1_000_000 + n), "n": .int(n)]) }

func scroller(_ e: Element) -> Element? {
    if e.kind == .scroll { return e }
    for c in e.children { if let s = scroller(c) { return s } }
    return nil
}

func play(_ step: Step, app: ScenarioApp, runtime: LoomRuntime, layout: Layout, long: inout Int?) {
    switch step.verb {
    case "size":
        layout.size = CGSize(width: Double(step.name)!, height: step.value.asDouble!)
    case "long":
        guard let slot = runtime.document.state.firstIndex(where: { $0.name == step.name }), let count = step.value.asInt else { fatalError("no state: \(step.line)") }
        _ = runtime.set(slot: slot, .list((0..<count).map(row)))
        long = slot
    case "insert":
        guard let slot = long, let count = step.value.asInt else { fatalError("no long list: \(step.line)") }
        for _ in 0..<count {
            guard case let .list(rows) = runtime.slots[slot] else { fatalError("not a list: \(step.line)") }
            _ = runtime.set(slot: slot, .list([row(1_000_000 - rows.count)] + rows))
        }
    case "moved":
        guard let slot = long, let from = Int(step.name), let to = step.value.asInt, case var .list(rows) = runtime.slots[slot] else { fatalError("no long list: \(step.line)") }
        rows.insert(rows.remove(at: from), at: to)
        _ = runtime.set(slot: slot, .list(rows))
    case "scroll", "scrollby":
        guard let s = scroller(runtime.root), let by = Double(step.name) else { fatalError("nothing to scroll: \(step.line)") }
        s.scrollOffset = CGPoint(x: 0, y: step.verb == "scroll" ? by : s.scrollOffset.y + by)
    default:
        app.run(step, on: runtime, settle: {})
    }
    layout.run(runtime)
}

for path in arguments {
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    if let only, only != name { continue }
    let script = try Script(path: path)
    let source = try String(contentsOf: root.appendingPathComponent(script.page), encoding: .utf8)
    let lazy = (script.setup + script.measured).contains { $0.verb == "long" }
    var times: [UInt64] = []
    var check = ""
    for round in 0...rounds {
        let app = ScenarioApp(clock: Clock(start: 1_750_000_000), declared: declared, returns: script.returns)
        let document = try LoomCompiler.compile(source, libraries: app.libraries, trust: .app)
        let runtime = LoomRuntime(document: document, environment: DefaultEnvironment(), lazy: lazy, libraries: app.libraries, trust: .app)
        app.attach(runtime)
        let layout = Layout(size: script.size, lazy: lazy)
        var long: Int?
        layout.run(runtime)
        for step in script.setup {
            play(step, app: app, runtime: runtime, layout: layout, long: &long)
        }
        let start = DispatchTime.now().uptimeNanoseconds
        for _ in 0..<script.runs {
            for step in script.measured {
                play(step, app: app, runtime: runtime, layout: layout, long: &long)
            }
        }
        let elapsed = DispatchTime.now().uptimeNanoseconds - start
        if round == 0 {
            var slots = runtime.slots
            if let long { slots[long] = .null }
            if let animated = runtime.document.state.firstIndex(where: { $0.name == "animated" }) { slots[animated] = .null }
            check = fnv(val(.list(slots)))
        } else {
            times.append(elapsed)
        }
    }
    times.sort()
    print("\(name)\tswift-runtime\t\(times[times.count / 2])\t\(check)")
    if let expected = script.check, expected != check { print("\(name): RESULTS DIFFER, \(check) instead of \(expected)") }
}
