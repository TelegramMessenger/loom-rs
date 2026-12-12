import LoomCompiler
import LoomCore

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

func ints<T: BinaryInteger>(_ a: [T]) -> String { "[" + a.map { "\($0)" }.joined(separator: " ") + "]" }

func instr(_ i: Instr) -> String {
    switch i {
    case let .push(v): return "push \(val(v))"
    case let .slot(s): return "slot \(s)"
    case let .local(s): return "local \(s)"
    case let .field(f): return "field \(esc(f.name))"
    case .index: return "index"
    case let .unary(op): return "\(op)"
    case let .binary(op): return "\(op)"
    case let .jump(n): return "jump \(n)"
    case let .jumpIfFalse(n): return "jumpIfFalse \(n)"
    case let .call(b, n): return "call \(b) \(n)"
    case let .concat(n): return "concat \(n)"
    case let .makeList(n): return "makeList \(n)"
    case let .makeRecord(r): return "makeRecord [\(r.keys.map(esc).joined(separator: " "))]"
    case let .host(f, n): return "host \(f) \(n)"
    case let .apply(f, n): return "apply \(f) \(n)"
    case let .each(op, f, n): return "each \(op) \(f) \(n)"
    case let .frame(n): return "frame \(n)"
    case let .store(n): return "store \(n)"
    case let .localField(l, f): return "localField \(l) \(esc(f.name))"
    case let .localIndex(a, b): return "localIndex \(a) \(b)"
    }
}

func target(_ t: LoomTimerTarget) -> String {
    switch t {
    case .discard: return "discard"
    case .bind: return "bind"
    case let .local(n): return "local \(n)"
    case let .state(n): return "state \(n)"
    }
}

func ops(_ list: [ActionOp]) -> String { "[" + list.map(op).joined(separator: " ") + "]" }

func op(_ o: ActionOp) -> String {
    switch o {
    case let .set(s, e): return "(set \(s) \(e))"
    case let .append(s, e): return "(append \(s) \(e))"
    case let .remove(s, i): return "(remove \(s) \(i))"
    case let .toggle(s): return "(toggle \(s))"
    case let .emit(n, a): return "(emit \(esc(n)) \(ints(a)))"
    case let .setField(s, i, f, e): return "(setField \(s) \(i) \(esc(f)) \(e))"
    case let .animate(d, inner): return "(animate \(d) \(ops(inner)))"
    case let .timer(kind, key, delay, t, inner):
        return "(timer \(kind) \(key.map { "\($0)" } ?? "-") \(delay) (\(target(t))) \(ops(inner)))"
    case let .cancelTimer(e): return "(cancelTimer \(e))"
    case let .ifElse(c, t, o): return "(if \(c) \(ops(t)) \(ops(o)))"
    case let .host(f, a): return "(host \(f) \(ints(a)))"
    case let .bind(e): return "(bind \(e))"
    case let .setLocal(i, e): return "(setLocal \(i) \(e))"
    case let .setIndex(s, i, e): return "(setIndex \(s) \(i) \(e))"
    case let .awaitHost(f, a, timeout, result, resume, catchLocal, onError):
        return "(awaitHost \(f) \(ints(a)) \(timeout) \(result) \(resume) \(catchLocal) \(onError))"
    case let .awaitGroup(race, branches, timeout, result, resume, catchLocal, onError):
        let b = branches.map { "(\($0.function) \(ints($0.args)))" }.joined(separator: " ")
        return "(awaitGroup \(race) [\(b)] \(timeout) \(result) \(resume) \(catchLocal) \(onError))"
    case let .jump(a): return "(jump \(a))"
    }
}

func prop(_ p: Prop) -> String {
    switch p.value {
    case let .constant(v): return "\(p.key)=\(val(v))"
    case let .expr(n): return "\(p.key)=expr \(n)"
    case let .binding(n): return "\(p.key)=binding \(n)"
    case let .action(n): return "\(p.key)=action \(n)"
    }
}

func dump(_ d: Document, warnings: [CompileError]) -> String {
    var out: [String] = []
    out.append("title \(esc(d.title))")
    out.append("root \(d.root)")
    for (i, s) in d.state.enumerated() { out.append("state[\(i)] \(esc(s.name)) \(val(s.initial))") }
    for (i, e) in d.exprs.enumerated() {
        let fields = e.fieldDeps.map { "(\($0.slot) \(esc($0.name)))" }.joined(separator: " ")
        out.append("expr[\(i)] deps=\(ints(e.deps.slots)) fields=[\(fields)] " + e.code.map(instr).joined(separator: "; "))
    }
    for (i, a) in d.actions.enumerated() { out.append("action[\(i)] \(a.exclusive ? "exclusive " : "")\(ops(a.ops))") }
    for (i, n) in d.nodes.enumerated() {
        out.append("node[\(i)] \(n.kind) locals=\(n.locals) children=\(ints(n.children.array)) " + n.props.map(prop).joined(separator: " "))
    }
    for (i, f) in d.functions.enumerated() { out.append("function[\(i)] \(esc(f))") }
    for h in d.handlers { out.append("handler \(esc(h.name)) \(h.parameters) \(h.action)") }
    for s in d.sources { out.append("source \(s.slot) \(s.function) \(ints(s.args))") }
    out.append("meta \(val(.record(d.meta)))")
    for v in d.vectors { out.append("vector \(String(v.digest, radix: 16))") }
    for w in warnings { out.append("warning \(w.line):\(w.column) \(w.message)") }
    return out.joined(separator: "\n")
}
