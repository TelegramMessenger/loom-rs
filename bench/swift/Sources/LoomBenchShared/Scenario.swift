import Foundation
import LoomCore

public final class Clock {
    struct Entry {
        var due: Double
        let order: Int
        let interval: Double?
        let fire: () -> Bool
    }

    public private(set) var now: Double
    private var order = 0
    private var entries: [Int: Entry] = [:]

    public init(start: Double) { now = start }

    public func add(after: Double, every: Double?, _ fire: @escaping () -> Bool) -> () -> Void {
        order += 1
        let id = order
        entries[id] = Entry(due: now + after, order: id, interval: every, fire: fire)
        return { [weak self] in self?.entries[id] = nil }
    }

    public func advance(by seconds: Double, settle: () -> Void) {
        let target = now + seconds
        while let (id, entry) = entries.filter({ $0.value.due <= target }).min(by: { ($0.value.due, $0.value.order) < ($1.value.due, $1.value.order) }) {
            now = entry.due
            if let interval = entry.interval { entries[id]?.due += interval } else { entries[id] = nil }
            if !entry.fire() { entries[id] = nil }
            settle()
        }
        now = target
    }
}

public struct Step {
    public let line: String
    public let verb: String
    public let name: String
    public let value: Value
}

public struct Script {
    public var page = ""
    public var prelude: String?
    public var returns: [String: Value] = [:]
    public var setup: [Step] = []
    public var measured: [Step] = []
    public var runs = 1
    public var check: String?
    public var size: CGSize?
    public var shortcuts = false

    public init(path: String) throws {
        let text = try String(contentsOfFile: path, encoding: .utf8)
        var measuring = false
        for raw in text.split(separator: "\n", omittingEmptySubsequences: true) {
            let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if line.isEmpty || line.hasPrefix("#") { continue }
            let parts = words(line, 3)
            switch parts[0] {
            case "page": page = parts[1]
            case "prelude": prelude = parts[1]
            case "returns": returns[parts[1]] = json(parts[2])
            case "runs": runs = Int(parts[1])!
            case "check": check = parts[1]
            case "measure": measuring = true
            case "shortcuts": shortcuts = true
            case "color": break
            case "size" where size == nil && setup.isEmpty:
                size = CGSize(width: Double(parts[1])!, height: Double(parts[2])!)
            default:
                let step: Step
                if ["key", "up", "click", "focus", "do"].contains(parts[0]) {
                    step = Step(line: line, verb: parts[0], name: parts.count > 1 ? parts[1] : "", value: .null)
                } else if parts[0] == "time" || parts[0] == "wait" {
                    step = Step(line: line, verb: parts[0], name: "", value: json(parts[1]))
                } else {
                    step = Step(line: line, verb: parts[0], name: parts[1], value: parts.count > 2 ? json(parts[2]) : .null)
                }
                if measuring { measured.append(step) } else { setup.append(step) }
            }
        }
    }
}

public func json(_ text: String) -> Value {
    guard let value = LoomJSON.decodeUTF8(Data(text.utf8), maxBytes: 1 << 24, maxNodes: 1 << 20, maxDepth: 48) else {
        fatalError("not JSON: \(text)")
    }
    return value
}

func words(_ line: String, _ count: Int) -> [String] {
    var parts: [String] = []
    var rest = Substring(line)
    while parts.count < count - 1, let space = rest.firstIndex(of: " ") {
        parts.append(String(rest[..<space]))
        rest = rest[rest.index(after: space)...].drop { $0 == " " }
    }
    if !rest.isEmpty { parts.append(String(rest)) }
    return parts
}

public func manifests(_ root: URL) throws -> [LoomLibrary] {
    var libraries: [LoomLibrary] = []
    for folder in ["tests/compiler/libraries", "tests/runtime/libraries"] {
        let url = root.appendingPathComponent(folder)
        let names = ((try? FileManager.default.contentsOfDirectory(atPath: url.path)) ?? []).filter { $0.hasSuffix(".json") }.sorted()
        for name in names { libraries.append(try Manifest.load(url.appendingPathComponent(name).path)) }
    }
    return libraries
}

public final class ScenarioApp: LoomRuntimeDelegate, LoomFrameDriver {
    public let clock: Clock
    public var log: [String] = []
    public let libraries: LoomLibraries
    public var onAction: ((String, [Value]) -> Void)?
    private var calls = 0
    private var subscriptions = 0
    private var pending: [String: [(id: Int, call: LoomCall)]] = [:]
    private var sources: [String: (Value) -> Void] = [:]

    public init(clock: Clock, declared: [LoomLibrary], returns: [String: Value]) {
        self.clock = clock
        libraries = LoomLibraries.standard.merged(with: LoomLibraries())
        for library in declared { libraries.declare(library) }
        for library in declared {
            for function in library.functions {
                let name = function.name
                switch function.kind {
                case .pure:
                    libraries.implement(name) { _ in returns[name] ?? .null }
                case .action:
                    libraries.implementAction(name) { [weak self] args, _ in
                        self?.log.append("call \(name) \(val(.list(args)))")
                        self?.onAction?(name, args)
                    }
                case .async:
                    libraries.implementAsync(name) { [weak self] args, call in
                        guard let self else { return }
                        calls += 1
                        let id = calls
                        log.append("await \(name) #\(id) \(val(.list(args)))")
                        call.onCancel { [weak self] in self?.log.append("cancel \(name) #\(id)") }
                        pending[name, default: []].append((id, call))
                    }
                case .source:
                    libraries.implementSource(name) { [weak self] args, _, emit in
                        guard let self else { return {} }
                        subscriptions += 1
                        let id = subscriptions
                        log.append("subscribe \(name) #\(id) \(val(.list(args)))")
                        sources[name] = emit
                        return { [weak self] in self?.log.append("unsubscribe \(name) #\(id)") }
                    }
                }
            }
        }
    }

    public func attach(_ runtime: LoomRuntime) {
        runtime.delegate = self
        runtime.actionTimerClock = { [clock] kind, interval, handler in
            clock.add(after: interval, every: kind == .every ? interval : nil) {
                handler()
                return true
            }
        }
        runtime.activateSources()
    }

    public func loomRuntime(_ runtime: LoomRuntime, emitted name: String, args: [Value]) {
        log.append("emit \(name) \(val(.list(args)))")
    }

    public func loomRuntimeNeedsFlush(_ runtime: LoomRuntime) {}
    public func loomRuntimeWillScheduleActions(_ runtime: LoomRuntime) {}

    public func loomFrames(maxFps: Double, _ tick: @escaping (Double) -> Void) -> () -> Void {
        let interval = 1 / (maxFps > 0 && maxFps < 60 ? maxFps : 60)
        return clock.add(after: interval, every: interval) {
            tick(interval)
            return true
        }
    }

    private func take(_ wanted: String) -> LoomCall? {
        let parts = wanted.split(separator: "#", maxSplits: 1).map(String.init)
        guard var waiting = pending[parts[0]], !waiting.isEmpty else { return nil }
        guard let index = parts.count > 1 ? waiting.firstIndex(where: { $0.id == Int(parts[1]) }) : 0 else { return nil }
        let call = waiting.remove(at: index).call
        pending[parts[0]] = waiting
        return call
    }

    private func element(_ id: String, in runtime: LoomRuntime) -> Element? {
        var found: Element?
        func visit(_ e: Element) {
            if found == nil, e.style.id == id { found = e }
            for c in e.children { visit(c) }
        }
        visit(runtime.root)
        return found
    }

    public func find(_ id: String, in runtime: LoomRuntime) -> Element? {
        element(id, in: runtime)
    }

    public func movable(_ id: String, in runtime: LoomRuntime) -> (Element, Int)? {
        var x = element(id, in: runtime)
        while let row = x {
            if row.kind == .group, let forEach = row.parent, forEach.kind == .forEach, forEach.style.onMove != nil {
                let index = forEach.isLazy ? row.locals.last?.asInt : forEach.children.firstIndex { $0 === row }
                return index.map { (forEach, $0) }
            }
            x = row.parent
        }
        return nil
    }

    public func run(_ step: Step, on runtime: LoomRuntime, settle: () -> Void) {
        switch step.verb {
        case "send":
            if case let .list(args) = step.value { _ = runtime.handle(step.name, args) } else { _ = runtime.handle(step.name) }
        case "tap":
            guard let e = element(step.name, in: runtime), let action = e.style.onTap else { fatalError("nothing to tap: \(step.line)") }
            runtime.perform(action: action, on: e)
        case "move":
            guard let (forEach, from) = movable(step.name, in: runtime), let to = step.value.asInt else { fatalError("nothing to move: \(step.line)") }
            if from != to {
                guard runtime.moveRow(forEach, from: from, to: to) else { fatalError("the loop refused the move: \(step.line)") }
                runtime.performMove(forEach, from: from, to: to)
            }
        case "set":
            guard let slot = runtime.document.state.firstIndex(where: { $0.name == step.name }) else { fatalError("no state: \(step.line)") }
            _ = runtime.set(slot: slot, step.value)
        case "time", "wait":
            guard let seconds = step.value.asDouble else { fatalError("no time: \(step.line)") }
            clock.advance(by: seconds, settle: settle)
            if step.verb == "wait" { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        case "deliver":
            guard let emit = sources[step.name] else { fatalError("no source: \(step.line)") }
            emit(step.value)
        case "answer", "fail":
            guard let call = take(step.name) else { fatalError("no call: \(step.line)") }
            if step.verb == "answer" { call.reply(step.value) } else { call.fail(step.value) }
        default:
            fatalError("unknown step: \(step.line)")
        }
        settle()
    }
}
