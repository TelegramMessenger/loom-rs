import AppKit
import LoomBenchShared
@testable import LoomCompiler
@testable import LoomCore
@_spi(LoomTools) @testable import LoomUI

final class Window: NSWindow {
    var unused: ((String) -> Void)?
    override var canBecomeKey: Bool { true }
    override func keyDown(with event: NSEvent) { unused?("key") }
    override func keyUp(with event: NSEvent) { unused?("key up") }
    override func cancelOperation(_ sender: Any?) { unused?("escape") }
}

let codes: [String: (UInt16, String)] = [
    "tab": (48, "\t"), "space": (49, " "), "return": (36, "\r"), "escape": (53, "\u{1b}"),
    "left": (123, "\u{f702}"), "right": (124, "\u{f703}"), "down": (125, "\u{f701}"), "up": (126, "\u{f700}"),
    "delete": (51, "\u{7f}"), "forwardDelete": (117, "\u{f728}"), "pageUp": (116, "\u{f72c}"), "pageDown": (121, "\u{f72d}"),
    "home": (115, "\u{f729}"), "end": (119, "\u{f72b}"),
]
let letters = Array("asdfhgzxcv_bqweryt123465_97_80_ou_ip_lj_k____nm")

func press(_ name: String, down: Bool, repeated: Bool, in window: NSWindow) -> NSEvent {
    let parts = name.split(separator: "+").map(String.init)
    var flags: NSEvent.ModifierFlags = []
    for part in parts.dropLast() {
        switch part {
        case "shift": flags.insert(.shift)
        case "cmd": flags.insert(.command)
        case "ctrl": flags.insert(.control)
        case "option": flags.insert(.option)
        default: fatalError("no modifier: \(name)")
        }
    }
    let key = parts.last!
    guard let (code, text) = codes[key] ?? (key.count == 1 ? letters.firstIndex(of: Character(key)).map { (UInt16($0), key) } : nil) else {
        fatalError("no key: \(name)")
    }
    return NSEvent.keyEvent(with: down ? .keyDown : .keyUp, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                            windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text,
                            isARepeat: repeated, keyCode: code)!
}

func quoted(_ value: Any?) -> String {
    switch value {
    case nil: return "nil"
    case let n as NSNumber: return number(CGFloat(n.doubleValue))
    case let s as String: return val(.string(s))
    case let s as NSAttributedString: return val(.string(s.string))
    default: return "\(value!)"
    }
}

final class Report {
    let view: LoomView
    let window: Window
    let host: ScenarioApp
    var out: [String] = []
    var lastState: [Value] = []
    var lastTree = ""
    var lastFocus = "nothing"
    var lastScrolls: [String: String] = [:]

    init(view: LoomView, window: Window, host: ScenarioApp) {
        self.view = view
        self.window = window
        self.host = host
    }

    func name(_ e: Element) -> String {
        if !e.style.id.isEmpty { return "#" + e.style.id }
        let label = view.label(for: e)
        return label.isEmpty ? "\(e.kind)" : "\(e.kind) \(val(.string(label)))"
    }

    func item(_ id: String) -> Element {
        view.updateNow()
        guard let e = view.element(id: id) else { fatalError("no item: \(id)") }
        return e
    }

    func focus() -> String {
        var text = view.focused.map(name) ?? "nothing"
        if !view.focusRing.isHidden, view.focused != nil { text += ", with a ring" }
        let responder = window.firstResponder
        if responder === view {
            text += "; the view has the keyboard"
        } else if let field = responder as? NSText, field.delegate != nil {
            text += "; a field has the keyboard"
        } else if responder !== window {
            text += "; \(responder.map { String(describing: type(of: $0)) } ?? "nothing") has the keyboard"
        }
        return text
    }

    func actions(_ x: NSAccessibilityElement) -> String {
        var names: [String] = []
        if x.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformPress)) { names.append("press") }
        if x.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformShowMenu)) { names.append("menu") }
        if x.isAccessibilitySelectorAllowed(#selector(NSAccessibilityElement.accessibilityPerformIncrement)) { names.append("step") }
        names += (x.accessibilityCustomActions() ?? []).map { val(.string($0.name)) }
        return names.joined(separator: ", ")
    }

    func tree() -> String {
        var lines: [String] = []
        func visit(_ child: Any, _ depth: Int) {
            let indent = String(repeating: "  ", count: depth)
            if let x = child as? NSAccessibilityElement {
                var line = indent + (x.accessibilityRole()?.rawValue ?? "none")
                if let label = x.accessibilityLabel(), !label.isEmpty { line += " " + val(.string(label)) }
                if x.accessibilityRole() != .scrollArea, let value = x.accessibilityValue() { line += " value \(quoted(value))" }
                if let help = x.accessibilityHelp(), !help.isEmpty { line += " help \(val(.string(help)))" }
                if !x.isAccessibilityEnabled(), x.accessibilityRole() != .scrollArea { line += " disabled" }
                if x.isAccessibilitySelected() { line += " selected" }
                let can = actions(x)
                if !can.isEmpty { line += " [\(can)]" }
                lines.append(line)
                for c in x.accessibilityChildren() ?? [] { visit(c, depth + 1) }
            } else if let native = child as? NSView {
                let control = (native as? NSControl)?.cell ?? native as Any
                let x = control as? NSAccessibilityProtocol
                var line = indent + "native \((x?.accessibilityRole() ?? nil)?.rawValue ?? "none")"
                if let label = x?.accessibilityLabel() ?? native.accessibilityLabel(), !label.isEmpty { line += " " + val(.string(label)) }
                if let field = native as? NSTextField { line += " value \(val(.string(field.stringValue)))" }
                if native.accessibilityRole() == .none, !(native is NSControl) { line += " (\(type(of: native)))" }
                lines.append(line)
            } else {
                lines.append(indent + "\(type(of: child))")
            }
        }
        for child in view.accessibilityChildren() ?? [] { visit(child, 0) }
        return lines.joined(separator: "\n")
    }

    func record(_ heading: String) {
        view.updateNow()
        settle()
        view.updateNow()
        out.append("-- " + heading)
        out.append(contentsOf: host.log)
        host.log.removeAll()
        let runtime = view.runtime
        for (i, value) in runtime.slots.enumerated() where i >= lastState.count || lastState[i] != value {
            out.append("state \(runtime.document.state[i].name) = \(val(value))")
        }
        lastState = runtime.slots
        let focused = focus()
        if focused != lastFocus { out.append("focus " + focused) }
        lastFocus = focused
        func scrolls(_ e: Element) {
            if e.kind.isScroll {
                let offset = e.kind == .hscroll ? e.scrollOffset.x : e.scrollOffset.y
                let key = name(e)
                if lastScrolls[key] ?? "0" != number(offset) { out.append("scroll \(key) \(number(offset))") }
                lastScrolls[key] = number(offset)
            }
            e.children.forEach(scrolls)
        }
        scrolls(runtime.root)
        let now = tree()
        if now != lastTree { out.append(now) }
        lastTree = now
    }

    func spoken(_ id: String) -> NSAccessibilityElement {
        let e = item(id)
        _ = view.accessibilityChildren()
        guard let x = view.accessibilityElements[ObjectIdentifier(e)] else { fatalError("nothing spoken for \(id)") }
        return x
    }

    func click(_ e: Element, at place: String) {
        let frame = view.rect(of: e)
        var point = CGPoint(x: frame.midX, y: frame.midY)
        if place == "left" { point.x = frame.minX + 3 }
        if place == "right" { point.x = frame.maxX - 3 }
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = NSEvent.mouseEvent(with: type, location: view.convert(point, to: nil), modifierFlags: [],
                                           timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
                                           eventNumber: 0, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0)!
            if type == .leftMouseDown { view.mouseDown(with: event) } else { view.mouseUp(with: event) }
        }
    }

    func play(_ step: Step) {
        let words = step.line.split(separator: " ").map(String.init)
        switch step.verb {
        case "key":
            let event = press(words[1], down: true, repeated: words.contains("held"), in: window)
            (window.firstResponder ?? view).keyDown(with: event)
        case "up":
            view.routeGameKey(press(words[1], down: false, repeated: false, in: window), down: false)
        case "click":
            click(item(words[1]), at: words.count > 2 ? words[2] : "middle")
        case "focus":
            view.focus(words.count > 1 ? item(words[1]) : nil)
        case "do":
            let x = spoken(words[2])
            let done: Bool
            switch words[1] {
            case "press": done = x.accessibilityPerformPress()
            case "menu": done = x.accessibilityPerformShowMenu()
            case "more": done = x.accessibilityPerformIncrement()
            case "less": done = x.accessibilityPerformDecrement()
            case "show":
                x.setAccessibilityFocused(true)
                done = true
            case "child":
                let children = x.accessibilityChildren() as? [NSAccessibilityElement] ?? []
                done = children.indices.contains(Int(words[3])!) && children[Int(words[3])!].accessibilityPerformPress()
            case "action":
                let actions = x.accessibilityCustomActions() ?? []
                done = actions[Int(words[3])!].handler?() ?? false
            default: fatalError("unknown step: \(step.line)")
            }
            if !done { host.log.append("not done") }
        default:
            host.run(step, on: view.runtime, settle: settle)
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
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
    let size = script.size ?? CGSize(width: 400, height: 600)
    var context = LoomUIContext(theme: .light, localize: { $0 })
    context.libraries = host.libraries
    let frame = NSRect(origin: .zero, size: size)
    let window = Window(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    let view = LoomView(document: document, context: context, frame: frame, trust: .app)
    window.contentView = view
    window.unused = { host.log.append("unused \($0)") }
    view.onEmit = { name, args in host.log.append("emit \(name) \(val(.list(args)))") }
    view.routesKeys = true
    view.routesShortcutKeys = script.shortcuts
    let report = Report(view: view, window: window, host: host)
    host.onAction = { name, args in
        if name == "ui.pass" { view.passEvent() }
        if name == "ui.focus", let id = args.first?.asString, let e = view.element(id: id) { view.focus(e) }
    }
    window.makeFirstResponder(view)
    report.record("load")
    for step in script.setup + script.measured {
        report.play(step)
        report.record(step.line)
    }
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    try (numberTimers(report.out.joined(separator: "\n")) + "\n").write(to: output.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
    window.close()
}
