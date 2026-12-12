import Foundation
import LoomCompiler
@testable import LoomCore

func esc(_ s: String) -> String {
    var o = "\""
    for u in s.unicodeScalars {
        if u.value >= 0x20, u.value < 0x7f, u != "\"", u != "\\" {
            o.unicodeScalars.append(u)
        } else {
            o += "\\u{" + String(u.value, radix: 16) + "}"
        }
    }
    return o + "\""
}

func val(_ v: Value) -> String {
    switch v {
    case .null: return "null"
    case let .bool(b): return b ? "true" : "false"
    case let .int(i): return "\(i)"
    case let .double(d): return "d" + String(d.bitPattern, radix: 16)
    case let .string(s): return esc(s)
    case let .list(items): return "[" + items.map(val).joined(separator: " ") + "]"
    case let .record(r): return "{" + r.map { "\(esc($0.key)): \(val($0.value))" }.joined(separator: " ") + "}"
    case let .spans(s): return "(spans \(esc(s.string)) \(val(s.asValueList())))"
    }
}

func fnv(_ s: String) -> String {
    var h: UInt64 = 0xcbf29ce484222325
    for b in s.utf8 {
        h ^= UInt64(b)
        h = h &* 0x100000001b3
    }
    return String(h, radix: 16)
}

protocol Engine {
    var name: String { get }
    mutating func eval(_ doc: Document, _ e: Int, _ slots: [Value], _ locals: [Value]) -> Value
    mutating func assign(_ doc: Document, _ slot: Int, _ e: Int, _ slots: inout [Value], _ locals: [Value])
}

extension Engine {
    mutating func assign(_ doc: Document, _ slot: Int, _ e: Int, _ slots: inout [Value], _ locals: [Value]) {
        slots[slot] = eval(doc, e, slots, locals)
    }
}

struct StackMachine: Engine {
    let name = "swift-vm"
    var stack = VMValues()

    mutating func eval(_ doc: Document, _ e: Int, _ slots: [Value], _ locals: [Value]) -> Value {
        var work = 0
        return VM.eval(doc.exprs[e], slots: slots, locals: ValueBuffer(locals), env: nil, program: doc.exprs, work: &work, stack: &stack)
    }
}

final class Best: Engine {
    let name = "swift-best"
    let program: [Expr]
    var trees: [FastTree?]
    var kernels: [Kernel?]
    var inPlace: [Int: Kernel] = [:]
    var stack = VMValues()

    init(_ doc: Document) {
        program = doc.exprs.map { $0.fusing() }
        trees = doc.exprs.map { if case .none = $0.fast { return FastTree.build($0.code) } else { return nil } }
        kernels = doc.exprs.indices.map { doc.exprs[$0].compiles ? Kernel.build($0, doc.exprs, speculate: true) : nil }
        for action in doc.actions {
            for op in action.ops {
                guard case let .set(s, e) = op else { continue }
                let code = doc.exprs[Int(e)].code
                guard code.count == 2, case .slot(s) = code[0], case .each(.map, _, _) = code[1] else { continue }
                if let k = Kernel.buildInPlace(Int(e), doc.exprs, slot: s) {
                    k.scratch = KLoopRun(limit: 0, start: 0)
                    inPlace[Int(e)] = k
                }
            }
        }
    }

    func eval(_ doc: Document, _ e: Int, _ slots: [Value], _ locals: [Value]) -> Value {
        let buffer = ValueBuffer(locals)
        var steps = 0
        if let t = trees[e] { return t.eval(slots, buffer, nil, &steps) }
        switch doc.exprs[e].fast {
        case let .operand(o): return o.value(slots, buffer, &steps)
        case let .binary(a, b, op): return VM.binary(op, a.value(slots, buffer, &steps), b.value(slots, buffer, &steps))
        case .none: break
        }
        if let k = kernels[e], let r = k.run(slots, buffer, nil, program, &steps) { return r }
        var work = 0
        return VM.eval(program[e], slots: slots, locals: buffer, env: nil, program: program, work: &work, stack: &stack)
    }

    func assign(_ doc: Document, _ slot: Int, _ e: Int, _ slots: inout [Value], _ locals: [Value]) {
        if let k = inPlace[e], let r = k.scratch, case .list = slots[slot] {
            r.reset()
            var taken = Value.null
            swap(&taken, &slots[slot])
            guard case var .list(items) = taken else { return }
            taken = .null
            var steps = 0
            let ok = k.runInPlace(&items, slots, ValueBuffer(locals), nil, doc.exprs, &steps, r)
            slots[slot] = .list(items)
            if ok { return }
        }
        slots[slot] = eval(doc, e, slots, locals)
    }
}

enum Kind {
    case rows
    case change(slot: Int, values: [Value])
    case handler(action: Int, runs: Int)
}

struct Benchmark {
    let name: String
    let doc: Document
    let setup: (Int, Int)?
    let kind: Kind
    let items: Int
    let row: [Int]
}

func value(_ any: Any) -> Value {
    switch any {
    case let n as NSNumber where CFGetTypeID(n) == CFBooleanGetTypeID(): return .bool(n.boolValue)
    case let n as Int: return .int(n)
    case let d as Double: return .double(d)
    case let s as String: return .string(s)
    default: return .null
    }
}

func collect(_ doc: Document, _ node: Int, _ row: inout [Int]) {
    for p in doc.nodes[node].props { if case let .expr(e) = p.value { row.append(Int(e)) } }
    for c in doc.nodes[node].children.array { collect(doc, Int(c), &row) }
}

func load(_ folder: URL) throws -> [Benchmark] {
    let list = try JSONSerialization.jsonObject(with: Data(contentsOf: folder.appendingPathComponent("benchmarks.json"))) as! [[String: Any]]
    return try list.map { entry in
        let name = entry["name"] as! String
        let source = try String(contentsOf: folder.appendingPathComponent(entry["page"] as! String), encoding: .utf8)
        let doc = try LoomCompiler.compile(source, prelude: nil, libraries: LoomLibraries.standard, trust: .app)
        func handler(_ h: String) -> Int { Int(doc.handlers.first { $0.name == h }!.action) }
        let setup = (entry["setup"] as? String).map { (handler($0), entry["parts"] as? Int ?? 1) }
        let kind: Kind
        switch entry["kind"] as! String {
        case "rows": kind = .rows
        case "change":
            let slot = doc.state.firstIndex { $0.name == entry["slot"] as! String }!
            kind = .change(slot: slot, values: (entry["values"] as! [Any]).map(value))
        default: kind = .handler(action: handler(entry["handler"] as! String), runs: entry["runs"] as! Int)
        }
        var items = 0
        var row: [Int] = []
        if let node = doc.nodes.firstIndex(where: { $0.kind == .forEach }) {
            for p in doc.nodes[node].props {
                guard case let .expr(e) = p.value else { continue }
                if p.key == .items { items = Int(e) } else { row.append(Int(e)) }
            }
            for c in doc.nodes[node].children.array { collect(doc, Int(c), &row) }
        }
        return Benchmark(name: name, doc: doc, setup: setup, kind: kind, items: items, row: row)
    }
}

func runAction<E: Engine>(_ engine: inout E, _ doc: Document, _ action: Int, _ slots: inout [Value], _ args: [Value]) {
    for op in doc.actions[action].ops {
        guard case let .set(s, e) = op else { fatalError("only `set` runs in a benchmark: \(op)") }
        engine.assign(doc, Int(s), Int(e), &slots, args)
    }
}

func start<E: Engine>(_ b: Benchmark, _ engine: inout E) -> ([Value], [Value]) {
    var slots = b.doc.state.map(\.initial)
    if let (setup, parts) = b.setup {
        for part in 0..<parts { runAction(&engine, b.doc, setup, &slots, [.int(part)]) }
    }
    if case .handler = b.kind { return (slots, []) }
    let items = engine.eval(b.doc, b.items, slots, [])
    if case let .list(l) = items { return (slots, l) }
    return (slots, [])
}

@inline(never)
func work<E: Engine>(_ b: Benchmark, _ engine: inout E, _ slots: inout [Value], _ items: [Value], _ seen: (Value) -> Void) {
    switch b.kind {
    case .rows:
        for (index, item) in items.enumerated() {
            let locals = [item, Value.int(index)]
            for e in b.row { seen(engine.eval(b.doc, e, slots, locals)) }
        }
    case let .change(slot, values):
        let changed = b.row.filter { b.doc.exprs[$0].deps.slots.contains(slot) }
        for v in values {
            slots[slot] = v
            for (index, item) in items.enumerated() {
                let locals = [item, Value.int(index)]
                for e in changed { seen(engine.eval(b.doc, e, slots, locals)) }
            }
        }
    case let .handler(action, runs):
        for n in 0..<runs { runAction(&engine, b.doc, action, &slots, [.int(n)]) }
        for s in slots { seen(s) }
    }
}

var sink = 0

func measure<E: Engine>(_ b: Benchmark, _ engine: inout E, rounds: Int) -> (UInt64, String) {
    var printed = ""
    var (slots, items) = start(b, &engine)
    work(b, &engine, &slots, items) { printed += val($0) + "\n" }
    var times: [UInt64] = []
    for _ in 0..<rounds {
        var (slots, items) = start(b, &engine)
        let t0 = DispatchTime.now().uptimeNanoseconds
        work(b, &engine, &slots, items) { if case .null = $0 { sink += 1 } }
        times.append(DispatchTime.now().uptimeNanoseconds - t0)
    }
    times.sort()
    return (times.isEmpty ? 0 : times[times.count / 2], fnv(printed))
}

var rounds = 10
var only: String?
var folder = URL(fileURLWithPath: "../../tests/benchmarks")
var arguments = Array(CommandLine.arguments.dropFirst())
while !arguments.isEmpty {
    let a = arguments.removeFirst()
    switch a {
    case "--rounds": rounds = Int(arguments.removeFirst())!
    case "--only": only = arguments.removeFirst()
    case "--folder": folder = URL(fileURLWithPath: arguments.removeFirst())
    default: FileHandle.standardError.write(Data("usage: loom-bench-swift [--rounds n] [--only name] [--folder path]\n".utf8)); exit(2)
    }
}

for b in try load(folder) where only == nil || only == b.name {
    var vm = StackMachine()
    let (vmTime, vmCheck) = measure(b, &vm, rounds: rounds)
    print("\(b.name)\t\(vm.name)\t\(vmTime)\t\(vmCheck)")
    var best = Best(b.doc)
    let (bestTime, bestCheck) = measure(b, &best, rounds: rounds)
    print("\(b.name)\t\(best.name)\t\(bestTime)\t\(bestCheck)")
}
