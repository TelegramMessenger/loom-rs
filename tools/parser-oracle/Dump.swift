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

func sortedKeys<V>(_ d: [String: V]) -> [String] {
    d.keys.sorted { Array($0.utf8).lexicographicallyPrecedes(Array($1.utf8)) }
}

func sortedSet(_ s: Set<String>) -> String {
    s.sorted { Array($0.utf8).lexicographicallyPrecedes(Array($1.utf8)) }.map(esc).joined(separator: " ")
}

func loc(_ l: Location) -> String { "\(l.line):\(l.column)@\(l.offset)" }

func val(_ v: Value) -> String {
    switch v {
    case .null: return "null"
    case let .bool(b): return b ? "true" : "false"
    case let .int(i): return "int \(i)"
    case let .double(d): return "double " + String(d.bitPattern, radix: 16)
    case let .string(s): return "str " + esc(s)
    }
}

func type(_ t: LoomType?) -> String { t.map { esc($0.description) } ?? "-" }

func opt(_ e: ExprAST?) -> String { e.map(expr) ?? "-" }

func list(_ es: [ExprAST]) -> String { "[" + es.map(expr).joined(separator: " ") + "]" }

func expr(_ e: ExprAST) -> String {
    switch e {
    case let .literal(v): return "(lit \(val(v)))"
    case let .ident(n, l): return "(id \(esc(n)) \(loc(l)))"
    case let .binding(n, l): return "(bind \(esc(n)) \(loc(l)))"
    case let .enumCase(n): return "(case \(esc(n)))"
    case let .interpolation(p): return "(interp \(list(p)))"
    case let .list(p): return "(list \(list(p)))"
    case let .record(f): return "(rec [" + f.map { "(\(esc($0.0)) \(expr($0.1)))" }.joined(separator: " ") + "])"
    case let .unary(op, x): return "(\(op) \(expr(x)))"
    case let .binary(op, a, b): return "(\(op) \(expr(a)) \(expr(b)))"
    case let .ternary(c, a, b): return "(? \(expr(c)) \(expr(a)) \(expr(b)))"
    case let .field(x, n, l): return "(field \(expr(x)) \(esc(n)) \(l.map(loc) ?? "-"))"
    case let .index(x, i): return "(index \(expr(x)) \(expr(i)))"
    case let .call(n, a, l): return "(call \(esc(n)) \(loc(l)) \(list(a)))"
    case let .lambda(ps, b, l): return "(lambda [\(ps.map(esc).joined(separator: " "))] \(expr(b)) \(loc(l)))"
    case let .awaitCall(n, a, t, l): return "(await \(esc(n)) \(loc(l)) \(opt(t)) \(list(a)))"
    }
}

func block(_ s: [StmtAST]) -> String { "[" + s.map(stmt).joined(separator: " ") + "]" }

func stmt(_ s: StmtAST) -> String {
    switch s {
    case let .assign(n, e, l): return "(assign \(esc(n)) \(expr(e)) \(loc(l)))"
    case let .compound(n, op, e, l): return "(compound \(esc(n)) \(op) \(expr(e)) \(loc(l)))"
    case let .toggle(n, l): return "(toggle \(esc(n)) \(loc(l)))"
    case let .append(n, e, l): return "(append \(esc(n)) \(expr(e)) \(loc(l)))"
    case let .remove(n, e, l): return "(remove \(esc(n)) \(expr(e)) \(loc(l)))"
    case let .setField(n, i, f, v, l): return "(setField \(esc(n)) \(expr(i)) \(esc(f)) \(expr(v)) \(loc(l)))"
    case let .setIndex(n, i, v, l): return "(setIndex \(esc(n)) \(expr(i)) \(expr(v)) \(loc(l)))"
    case let .emit(n, a): return "(emit \(esc(n)) \(list(a)))"
    case let .animate(d, b): return "(animate \(String(d.bitPattern, radix: 16)) \(block(b)))"
    case let .timer(kind, key, delay, binding, body, l):
        let target: String
        switch binding {
        case .discard: target = "discard"
        case let .local(n, mutable): target = "(local \(esc(n)) \(mutable))"
        case let .assign(n): target = "(assign \(esc(n)))"
        }
        return "(timer \(kind) \(opt(key)) \(expr(delay)) \(target) \(block(body)) \(loc(l)))"
    case let .cancelTimer(n, l): return "(cancel \(esc(n)) \(loc(l)))"
    case let .ifElse(c, t, o): return "(if \(expr(c)) \(block(t)) \(block(o)))"
    case let .host(n, a, l): return "(host \(esc(n)) \(loc(l)) \(list(a)))"
    case let .local(n, e, mutable, l, t): return "(local \(esc(n)) \(expr(e)) \(mutable) \(loc(l)) \(type(t)))"
    case let .awaitStmt(n, a, t, l): return "(await \(esc(n)) \(loc(l)) \(opt(t)) \(list(a)))"
    case let .forEach(item, index, items, body, l):
        return "(for \(esc(item)) \(index.map(esc) ?? "-") \(expr(items)) \(block(body)) \(loc(l)))"
    case let .tryCatch(body, error, catchBody, l):
        return "(try \(block(body)) \(error.map(esc) ?? "-") \(block(catchBody)) \(loc(l)))"
    case let .callAction(n, a, l): return "(callAction \(esc(n)) \(loc(l)) \(list(a)))"
    case let .returnStmt(e, l): return "(return \(opt(e)) \(loc(l)))"
    }
}

func arg(_ a: Arg) -> String {
    let value: String
    switch a.value {
    case let .expr(e): value = expr(e)
    case let .action(b): value = "(action \(block(b)))"
    }
    return "(arg \(a.label.map(esc) ?? "-") \(value))"
}

func views(_ v: [ViewAST]?) -> String {
    v.map { "[" + $0.map(view).joined(separator: " ") + "]" } ?? "-"
}

func modifiers(_ m: [Modifier]) -> String {
    "[" + m.map { "(mod \(esc($0.name)) \(loc($0.loc)) [\($0.args.map(arg).joined(separator: " "))] \(views($0.views)))" }
        .joined(separator: " ") + "]"
}

func view(_ v: ViewAST) -> String {
    switch v {
    case let .call(name, args, children, trailing, mods, l):
        return "(view \(esc(name)) \(loc(l)) [\(args.map(arg).joined(separator: " "))] \(views(children)) \(trailing.map(block) ?? "-") \(modifiers(mods)))"
    case let .conditional(c, t, o): return "(if \(expr(c)) \(views(t)) \(views(o)))"
    case let .forEach(item, index, items, key, body, mods, l):
        return "(for \(esc(item)) \(index.map(esc) ?? "-") \(expr(items)) \(opt(key)) \(views(body)) \(modifiers(mods)) \(loc(l)))"
    case let .local(n, e, l, t): return "(let \(esc(n)) \(expr(e)) \(loc(l)) \(type(t)))"
    case .content: return "(content)"
    case let .slot(n, a, body, l): return "(slot \(esc(n)) \(list(a)) \(views(body)) \(loc(l)))"
    }
}

func labelled(_ a: [(String?, ExprAST)]) -> String {
    "[" + a.map { "(\($0.0.map(esc) ?? "-") \(expr($0.1)))" }.joined(separator: " ") + "]"
}

func dump(_ f: FileAST) -> String {
    var out: [String] = []
    for k in f.spans.keys.sorted() { out.append("span \(k) \(f.spans[k]!)") }
    out.append("imports \(sortedSet(f.imports))")
    for m in f.moduleImports { out.append("import \(esc(m.path)) \(m.alias.map(esc) ?? "-") \(loc(m.loc))") }
    out.append("constants \(sortedSet(f.constantNames))")
    for k in sortedKeys(f.types) {
        let t = f.types[k]!
        let shape: String
        switch t.shape {
        case let .record(fields): shape = "(record [" + sortedKeys(fields).map { "(\(esc($0)) \(type(fields[$0])))" }.joined(separator: " ") + "])"
        case let .enumeration(cases): shape = "(enum \(sortedSet(cases)))"
        }
        let payloads = sortedKeys(t.payloads).map { "(\(esc($0)) \(type(t.payloads[$0])))" }.joined(separator: " ")
        out.append("type \(esc(k)) \(shape) \(loc(t.loc)) [\(payloads)] [\(t.orderedCases.map(esc).joined(separator: " "))]")
    }
    for k in sortedKeys(f.stateTypes) { out.append("stateType \(esc(k)) \(type(f.stateTypes[k]))") }
    for k in sortedKeys(f.functionTypes) {
        let t = f.functionTypes[k]!
        let params = sortedKeys(t.parameters).map { "(\(esc($0)) \(type(t.parameters[$0])))" }.joined(separator: " ")
        out.append("functionTypes \(esc(k)) [\(params)] \(type(t.result)) [\(sortedSet(t.generics))]")
    }
    for k in sortedKeys(f.funcBindings) {
        for b in f.funcBindings[k]! { out.append("binding \(esc(k)) \(esc(b.name)) \(type(b.type)) \(expr(b.value)) \(loc(b.loc))") }
    }
    for h in f.handlers {
        out.append("on \(esc(h.name)) [\(h.params.map(esc).joined(separator: " "))] \(h.exclusive) \(block(h.body)) \(loc(h.loc))")
    }
    for s in f.sources { out.append("source \(esc(s.slot)) \(esc(s.call)) \(list(s.args)) \(loc(s.loc))") }
    for m in f.meta { out.append("meta \(esc(m.key)) \(expr(m.value)) \(loc(m.loc))") }
    for s in f.shaders { out.append("shader \(esc(s.name)) \(esc(s.source)) \(loc(s.loc))") }
    out.append("title \(esc(f.title))")
    for s in f.state { out.append("state \(esc(s.0)) \(expr(s.1)) \(loc(s.2))") }
    for k in sortedKeys(f.components) {
        let c = f.components[k]!
        let params = c.params.map { "(\(esc($0.0)) \(opt($0.1)))" }.joined(separator: " ")
        let types = sortedKeys(c.paramTypes).map { "(\(esc($0)) \(type(c.paramTypes[$0])))" }.joined(separator: " ")
        out.append("component \(esc(k)) \(esc(c.name)) [\(params)] \(views(c.body)) [\(types)]")
    }
    for fn in f.functions { out.append("func \(esc(fn.name)) [\(fn.params.map(esc).joined(separator: " "))] \(expr(fn.body)) \(loc(fn.loc))") }
    for k in sortedKeys(f.actionFunctions) {
        let a = f.actionFunctions[k]!
        out.append("action \(esc(k)) \(esc(a.name)) [\(a.params.map(esc).joined(separator: " "))] \(a.isAsync) \(block(a.body)) \(loc(a.loc))")
    }
    for v in f.voxels { out.append("voxels \(esc(v.name)) \(labelled(v.args)) \(loc(v.loc))") }
    for g in f.gameAssets { out.append("asset \(esc(g.keyword)) \(esc(g.name)) \(labelled(g.args)) \(loc(g.loc))") }
    for r in f.roots { out.append("root \(view(r))") }
    return out.joined(separator: "\n")
}
