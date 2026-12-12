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

for path in arguments {
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    if let only, only != name { continue }
    let script = try Script(path: path)
    let source = try String(contentsOf: root.appendingPathComponent(script.page), encoding: .utf8)
    var times: [UInt64] = []
    var check = ""
    for round in 0...rounds {
        let app = ScenarioApp(clock: Clock(start: 1_750_000_000), declared: declared, returns: script.returns)
        let document = try LoomCompiler.compile(source, libraries: app.libraries, trust: .app)
        let runtime = LoomRuntime(document: document, environment: DefaultEnvironment(), lazy: false, libraries: app.libraries, trust: .app)
        app.attach(runtime)
        _ = runtime.flush()
        for step in script.setup {
            app.run(step, on: runtime, settle: {})
            _ = runtime.flush()
        }
        let start = DispatchTime.now().uptimeNanoseconds
        for _ in 0..<script.runs {
            for step in script.measured {
                app.run(step, on: runtime, settle: {})
                _ = runtime.flush()
            }
        }
        let elapsed = DispatchTime.now().uptimeNanoseconds - start
        if round == 0 {
            check = fnv(val(.list(runtime.slots)))
        } else {
            times.append(elapsed)
        }
    }
    times.sort()
    print("\(name)\tswift-runtime\t\(times[times.count / 2])\t\(check)")
    if let expected = script.check, expected != check { print("\(name): RESULTS DIFFER, \(check) instead of \(expected)") }
}
