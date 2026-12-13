import Foundation
import LoomBenchShared
@testable import LoomCompiler
@testable import LoomCore

func settle() {
    for _ in 0..<4 { RunLoop.main.run(until: Date().addingTimeInterval(0.001)) }
}

func keepTime(_ host: ScenarioApp) {
    let clock = host.clock
    host.libraries.implementSource("time.now") { args, _, emit in
        emit(.double(clock.now))
        guard args.count < 2 || args[1].isTruthy else { return {} }
        return LoomStandardLibrary.clock(intervalMs: args.first?.asDouble ?? 1000, aligned: true) {
            emit(.double(clock.now))
            return true
        }
    }
    host.libraries.implementAsync("time.sleep") { args, call in
        let raw = args.first?.asDouble ?? 0
        let ms = raw.isFinite ? max(0, min(3_600_000, raw)) : 0
        if ms <= 0 {
            call.reply(.bool(true))
            return
        }
        let cancel = clock.add(after: ms / 1000, every: nil) {
            call.reply(.bool(true))
            return true
        }
        call.onCancel(cancel)
    }
    LoomStandardLibrary.clockFactory = { intervalMs, aligned, fire in
        let interval = max(LoomStandardLibrary.minimumTickMs, intervalMs.isFinite ? intervalMs : 1000) / 1000
        let first = aligned ? interval - clock.now.truncatingRemainder(dividingBy: interval) : interval
        return clock.add(after: first, every: interval, fire)
    }
}

final class FixedMeasurer: TextMeasurer {
    static func fontSize(_ e: Element) -> CGFloat { e.effectiveFont.size ?? 16 }

    static func lines(_ text: String, _ most: Int) -> [Int] {
        var out: [Int] = []
        for paragraph in text.split(separator: "\n", omittingEmptySubsequences: false) {
            var line = -1
            for word in paragraph.split(separator: " ", omittingEmptySubsequences: false) {
                var w = word.unicodeScalars.count
                if line >= 0, line + 1 + w <= most {
                    line += 1 + w
                    continue
                }
                if line >= 0 { out.append(line) }
                while w > most {
                    out.append(most)
                    w -= most
                }
                line = w
            }
            out.append(max(line, 0))
        }
        return out
    }

    func measureText(_ e: Element, maxWidth: CGFloat) -> CGSize {
        let size = FixedMeasurer.fontSize(e)
        let advance = size / 2
        let fit = maxWidth / max(advance, 0.001)
        let most = fit.isFinite && fit < 1e9 ? max(1, Int(fit.rounded(.down))) : Int.max
        var lines = FixedMeasurer.lines(e.style.text, most)
        if e.style.lineLimit > 0, lines.count > e.style.lineLimit { lines.removeLast(lines.count - e.style.lineLimit) }
        return CGSize(width: CGFloat(lines.max() ?? 0) * advance, height: CGFloat(lines.count) * size * 1.2)
    }

    func imageSize(_ e: Element) -> CGSize {
        let side = FixedMeasurer.fontSize(e) + 4
        return CGSize(width: side, height: side)
    }

    func firstBaseline(_ e: Element) -> CGFloat? {
        e.kind == .text ? FixedMeasurer.fontSize(e) : nil
    }
}

func number(_ v: CGFloat) -> String {
    if v == v.rounded() { return String(Int(v)) }
    var s = String(format: "%.3f", Double(v))
    while s.hasSuffix("0") { s.removeLast() }
    if s.hasSuffix(".") { s.removeLast() }
    return s
}

final class Report {
    let document: Document
    let runtime: LoomRuntime
    let host: ScenarioApp
    let environment = DefaultEnvironment()
    var lastState: [Value] = []
    var lastTree = ""
    var out: [String] = []
    var size: CGSize?
    var lazy = false
    let layout = LayoutEngine(measurer: FixedMeasurer())

    init(document: Document, runtime: LoomRuntime, host: ScenarioApp) {
        self.document = document
        self.runtime = runtime
        self.host = host
    }

    func props(_ e: Element) -> String {
        let node = document.nodes[Int(e.node)]
        let locals = Array(e.scope)
        var shown: [String] = []
        for p in node.props {
            let value: String
            switch p.value {
            case let .constant(v): value = val(v)
            case let .expr(x): value = val(VM.eval(document.exprs[Int(x)], slots: runtime.slots, locals: locals, env: environment, program: document.exprs))
            case let .binding(s): value = "$" + document.state[Int(s)].name
            case let .action(a): value = "action \(a)"
            }
            shown.append("\(p.key)=\(value)")
        }
        return shown.joined(separator: " ")
    }

    func absolute(_ e: Element) -> CGRect {
        var frame = e.frame
        var p = e.layoutParent
        while let a = p {
            frame.origin.x += a.frame.minX
            frame.origin.y += a.frame.minY
            p = a.layoutParent
        }
        return frame
    }

    func offscreen(_ row: Element) -> Bool {
        guard lazy, let list = row.parent, list.lazyRows != nil else { return false }
        var scroller = list.layoutParent
        while let s = scroller, s.kind != .scroll { scroller = s.layoutParent }
        guard let scroller else { return false }
        let top = absolute(scroller).minY + scroller.scrollOffset.y
        var lo = CGFloat.infinity, hi = -CGFloat.infinity
        func extent(_ e: Element) {
            if !e.kind.isTransparent, e.kind == document.nodes[Int(e.node)].kind {
                let f = absolute(e)
                lo = min(lo, f.minY)
                hi = max(hi, f.maxY)
            }
            for c in e.children { extent(c) }
        }
        extent(row)
        return hi <= top || lo >= top + scroller.frame.height
    }

    func realize() -> Bool {
        var changed = false
        for fe in runtime.lazyForEaches {
            guard let list = fe.layoutParent, fe.rowCount > 0, fe.rowOffsets.count == fe.rowCount else { continue }
            var offset = list.style.padding.top
            var node = list
            var scroller: Element?
            while true {
                offset += node.frame.minY
                guard let parent = node.layoutParent else { break }
                if parent.kind == .scroll { scroller = parent; break }
                node = parent
            }
            guard let scroller else { continue }
            let viewport = scroller.frame.height
            let top = scroller.scrollOffset.y - offset
            if fe.lazyRows?.contains(where: { $0 != nil }) != true {
                if fe.lazyRows?[0] == nil, runtime.realize(fe, row: 0) != nil { changed = true }
                continue
            }
            let offsets = fe.rowOffsets
            for i in offsets.indices where offsets[i] <= top + 2 * viewport && (i + 1 == offsets.count || offsets[i + 1] >= top - viewport) {
                if fe.lazyRows?[i] == nil, runtime.realize(fe, row: i) != nil { changed = true }
            }
        }
        return changed
    }

    func tree() -> String {
        var lines: [String] = []
        func visit(_ e: Element, _ depth: Int) {
            if offscreen(e) { return }
            let indent = String(repeating: "  ", count: depth)
            var line: String
            if e.kind != document.nodes[Int(e.node)].kind {
                line = indent + "row"
                if e.key != .null { line += " key \(val(e.key))" }
            } else {
                line = indent + "\(e.node) \(e.kind)"
                if e.key != .null { line += " key \(val(e.key))" }
                if size != nil {
                    if !e.kind.isTransparent && !e.storedStyle.hidden {
                        var origin = e.frame.origin
                        var p = e.layoutParent
                        while let a = p {
                            origin.x += a.frame.minX
                            origin.y += a.frame.minY
                            p = a.layoutParent
                        }
                        line += ": \(number(origin.x)) \(number(origin.y)) \(number(e.frame.width)) \(number(e.frame.height))"
                        if e.kind.isScroll {
                            let across = e.kind == .hscroll
                            line += " @ \(number(across ? e.scrollOffset.x : e.scrollOffset.y)) \(number(across ? e.contentSize.width : e.contentSize.height))"
                        }
                    }
                } else {
                    let shown = props(e)
                    if !shown.isEmpty { line += ": " + shown }
                }
            }
            lines.append(line)
            for c in e.children { visit(c, depth + 1) }
        }
        visit(runtime.root, 0)
        return lines.joined(separator: "\n")
    }

    func record(_ heading: String) {
        let result = runtime.flush()
        if let size {
            layout.layout(runtime.root, in: size)
            for _ in 0..<16 where lazy {
                guard realize() else { break }
                _ = runtime.flush()
                layout.layout(runtime.root, in: size)
            }
        }
        out.append("-- " + heading)
        out.append(contentsOf: host.log)
        host.log.removeAll()
        for (i, value) in runtime.slots.enumerated() where i >= lastState.count || lastState[i] != value {
            out.append("state \(document.state[i].name) = \(val(value))")
        }
        lastState = runtime.slots
        if result.animation > 0 { out.append("animation \(val(.double(result.animation)))") }
        let now = tree()
        if now != lastTree {
            out.append(now)
            lastTree = now
        }
    }
}

func numberTimers(_ text: String) -> String {
    let pattern = try! NSRegularExpression(pattern: "loom-timer:[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}")
    var numbers: [String: Int] = [:]
    var out = ""
    var last = text.startIndex
    for match in pattern.matches(in: text, range: NSRange(text.startIndex..., in: text)) {
        let range = Range(match.range, in: text)!
        let handle = String(text[range])
        let number = numbers[handle] ?? numbers.count + 1
        numbers[handle] = number
        out += text[last..<range.lowerBound] + "loom-timer:\(number)"
        last = range.upperBound
    }
    return out + text[last...]
}

let root = URL(fileURLWithPath: CommandLine.arguments[1])
let output = URL(fileURLWithPath: CommandLine.arguments[2])
let declared = try manifests(root)
for path in CommandLine.arguments.dropFirst(3) {
    let script = try Script(path: path)
    let host = ScenarioApp(clock: Clock(start: 1_750_000_000), declared: declared, returns: script.returns)
    keepTime(host)
    let source = try String(contentsOf: root.appendingPathComponent(script.page), encoding: .utf8)
    let prelude = try script.prelude.map { try String(contentsOf: root.appendingPathComponent($0), encoding: .utf8) }
    let document: Document
    do {
        document = try LoomCompiler.compile(source, prelude: prelude, libraries: host.libraries, trust: .app)
    } catch {
        fatalError("\(script.page) doesn't compile: \(error)")
    }
    let lazy = (script.setup + script.measured).contains { $0.verb == "long" || $0.verb == "rows" }
    let runtime = LoomRuntime(document: document, environment: DefaultEnvironment(), lazy: lazy, libraries: host.libraries, trust: .app)
    host.attach(runtime)
    let report = Report(document: document, runtime: runtime, host: host)
    report.size = script.size
    report.lazy = lazy
    report.record("load")
    for step in script.setup + script.measured {
        if step.verb == "size", let height = step.value.asDouble {
            report.size = CGSize(width: Double(step.name)!, height: height)
        } else if step.verb == "long" || step.verb == "rows", let count = step.value.asDouble {
            guard let slot = runtime.document.state.firstIndex(where: { $0.name == step.name }) else { fatalError("no state: \(step.line)") }
            let rows = (0..<Int(count)).map { n in Value.record(["id": .int(1_000_000 + n), "n": .int(n)]) }
            _ = runtime.set(slot: slot, .list(rows))
            settle()
        } else if step.verb == "scroll" {
            func scroller(_ e: Element) -> Element? {
                if e.kind == .scroll { return e }
                for c in e.children { if let s = scroller(c) { return s } }
                return nil
            }
            guard let s = scroller(runtime.root), let y = Double(step.name) else { fatalError("nothing to scroll: \(step.line)") }
            s.scrollOffset = CGPoint(x: 0, y: y)
            settle()
        } else {
            host.run(step, on: runtime, settle: settle)
        }
        report.record(step.line)
    }
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    try (numberTimers(report.out.joined(separator: "\n")) + "\n").write(to: output.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
}
