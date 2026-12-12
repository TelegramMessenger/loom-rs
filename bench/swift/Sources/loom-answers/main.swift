import Foundation
import LoomBenchShared
import LoomCompiler
import LoomCore

let locale: Set<String> = ["formatNumber", "formatCurrency", "formatDate", "relativeDate", "formatFileSize", "formatDuration", "dateFormat", "dateDayRange"]

let inputs: [[Value]] = [
    [.int(2), .int(3)],
    [.double(0.5), .double(-1.25)],
    [.int(Int.max), .int(2)],
    [.null, .bool(true)],
    [.string("4"), .int(0)],
    [.double(.nan), .int(1)],
    [.list([.int(1)]), .record(["k": .int(1)])],
    [.int(-3), .double(7.5)],
    [.double(1.0 / 60), .int(400)],
    [.record(["x": .double(1.5), "y": .int(2), "id": .int(7), "name": .string("Ann Lee"), "text": .string("Hi there")]), .int(4)],
    [.list([.string("a"), .string("b"), .string("c")]), .string("b")],
]

func reachesLocale(_ i: Int, _ exprs: [Expr], _ seen: inout Set<Int>) -> Bool {
    guard exprs.indices.contains(i), seen.insert(i).inserted else { return false }
    for instr in exprs[i].code {
        switch instr {
        case let .call(b, _): if locale.contains("\(b)") { return true }
        case let .apply(f, _): if reachesLocale(Int(f), exprs, &seen) { return true }
        case let .each(_, f, _): if reachesLocale(Int(f), exprs, &seen) { return true }
        default: break
        }
    }
    return false
}

func shown(_ v: Value) -> String {
    let text = val(v)
    return text.count <= 160 ? text : "#\(fnv(text))/\(text.utf8.count)"
}

var arguments = Array(CommandLine.arguments.dropFirst())
let folder = arguments.removeFirst()
var libraries = LoomLibraries.standard.merged(with: LoomLibraries())
var prelude: String?
while arguments.first == "--library" {
    libraries.declare(try Manifest.load(arguments[1]))
    arguments.removeFirst(2)
}
if arguments.first == "--prelude" {
    prelude = try String(contentsOfFile: arguments[1], encoding: .utf8)
    arguments.removeFirst(2)
}
for path in arguments {
    let source = try String(contentsOfFile: path, encoding: .utf8)
    guard let doc = try? LoomCompiler.compile(source, prelude: prelude, libraries: libraries, trust: .app) else { continue }
    let initial = doc.state.map(\.initial)
    var out: [String] = []
    for (i, expr) in doc.exprs.enumerated() {
        var seen = Set<Int>()
        if reachesLocale(i, doc.exprs, &seen) {
            out.append("\(i): locale")
            continue
        }
        for (j, input) in inputs.enumerated() {
            let locals = (0..<8).map { input[$0 % input.count] }
            let replaced = initial.indices.map { input[$0 % input.count] }
            for (k, slots) in [initial, replaced].enumerated() {
                var work = 0
                let value = VM.eval(expr, slots: slots, locals: locals, env: nil, program: doc.exprs, work: &work)
                out.append("\(i) \(j * 2 + k): \(shown(value)) \(work)")
            }
        }
    }
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    try (out.joined(separator: "\n") + "\n").write(toFile: folder + "/" + name + ".txt", atomically: true, encoding: .utf8)
}
