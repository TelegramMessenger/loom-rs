import AppKit
import Metal
import QuartzCore
import LoomBenchShared
@testable import LoomCompiler
@testable import LoomCore
@testable import LoomUI
@_spi(LoomTools) import LoomUI

func show(_ value: Any?) -> String {
    guard let value else { return "nil" }
    if let n = value as? NSNumber { return number(CGFloat(n.doubleValue)) }
    if let v = value as? NSValue {
        let type = String(cString: v.objCType)
        if type.hasPrefix("{CGRect") { let r = v.rectValue; return "(\(number(r.minX)) \(number(r.minY)) \(number(r.width)) \(number(r.height)))" }
        if type.hasPrefix("{CGSize") { let s = v.sizeValue; return "(\(number(s.width)) \(number(s.height)))" }
        if type.hasPrefix("{CGPoint") { let p = v.pointValue; return "(\(number(p.x)) \(number(p.y)))" }
        if type.hasPrefix("{CATransform3D") {
            let t = v.caTransform3DValue
            let m = [t.m11, t.m12, t.m21, t.m22, t.m41, t.m42]
            return "[" + m.map { number($0) }.joined(separator: " ") + "]"
        }
        return "\(v)"
    }
    if CFGetTypeID(value as CFTypeRef) == CGColor.typeID {
        let c = (value as! CGColor).converted(to: CGColorSpace(name: CGColorSpace.sRGB)!, intent: .defaultIntent, options: nil)
        return "rgba(" + (c?.components ?? []).map { number(($0 * 1000).rounded() / 1000) }.joined(separator: " ") + ")"
    }
    if let list = value as? [Any] { return "[" + list.map { show($0) }.joined(separator: ", ") + "]" }
    return "\(value)"
}

func timing(_ f: CAMediaTimingFunction?) -> String {
    guard let f else { return "untimed" }
    var a: [Float] = [0, 0], b: [Float] = [0, 0]
    f.getControlPoint(at: 1, values: &a)
    f.getControlPoint(at: 2, values: &b)
    return "bezier(" + [a[0], a[1], b[0], b[1]].map { number(CGFloat(($0 * 1000).rounded() / 1000)) }.joined(separator: " ") + ")"
}

func describe(_ a: CAAnimation) -> String {
    var parts: [String] = []
    if let s = a as? CASpringAnimation {
        parts.append("spring \(s.keyPath ?? "?") \(show(s.fromValue)) -> \(show(s.toValue))")
        parts.append("mass \(number(s.mass)) stiffness \(number(s.stiffness)) damping \(number(s.damping)) velocity \(number(s.initialVelocity)) settling \(number((s.settlingDuration * 1000).rounded() / 1000))")
    } else if let b = a as? CABasicAnimation {
        var line = "basic \(b.keyPath ?? "?") \(show(b.fromValue)) -> \(show(b.toValue))"
        if b.byValue != nil { line += " by \(show(b.byValue))" }
        parts.append(line)
    } else if let k = a as? CAKeyframeAnimation {
        parts.append("keyframes \(k.keyPath ?? "?") \(show(k.values))")
        if let times = k.keyTimes { parts.append("at \(show(times))") }
        if let fs = k.timingFunctions { parts.append("curves " + fs.map(timing).joined(separator: ", ")) }
        if k.calculationMode != .linear { parts.append("mode \(k.calculationMode.rawValue)") }
    } else if let g = a as? CAAnimationGroup {
        parts.append("group [" + (g.animations ?? []).map(describe).joined(separator: "; ") + "]")
    } else if let t = a as? CATransition {
        parts.append("transition \(t.type.rawValue) \(t.subtype?.rawValue ?? "")")
    } else {
        parts.append("\(type(of: a))")
    }
    parts.append("duration \(number((a.duration * 1000).rounded() / 1000))")
    if a.speed != 1 { parts.append("speed \(number(CGFloat(a.speed)))") }
    if a.beginTime != 0 { parts.append("begin \(number((a.beginTime * 1000).rounded() / 1000))") }
    if !(a is CASpringAnimation) && !(a is CAAnimationGroup) { parts.append(timing(a.timingFunction)) }
    if a.repeatCount != 0 { parts.append("repeat \(number(CGFloat(a.repeatCount)))") }
    if a.autoreverses { parts.append("autoreverses") }
    if let p = a as? CAPropertyAnimation, p.isAdditive { parts.append("additive") }
    if a.fillMode != .removed { parts.append("fill \(a.fillMode.rawValue)") }
    return parts.joined(separator: " ")
}

func label(_ e: Element) -> String {
    var s = "\(e.node) \(e.kind)"
    if !e.style.id.isEmpty { s += " #\(e.style.id)" }
    if e.key != .null { s += " key \(val(e.key))" }
    return s
}

final class Motion {
    let view: LoomView
    let host: ScenarioApp
    var leaving: [ObjectIdentifier: String] = [:]
    var out: [String] = []

    init(view: LoomView, host: ScenarioApp) {
        self.view = view
        self.host = host
    }

    func labels() -> [ObjectIdentifier: String] {
        var names = leaving
        func visit(_ e: Element) {
            if let l = e.renderObject as? CALayer { names[ObjectIdentifier(l)] = label(e) }
            for c in e.children { visit(c) }
        }
        visit(view.runtime.root)
        return names
    }

    func record(_ heading: String) {
        var before: [ObjectIdentifier: String] = [:]
        func remember(_ e: Element) {
            if let l = e.renderObject as? CALayer { before[ObjectIdentifier(l)] = "leaving " + label(e) }
            for c in e.children { remember(c) }
        }
        remember(view.runtime.root)
        view.updateNow()
        let now = labels()
        for (k, v) in before where now[k] == nil { leaving[k] = v }
        out.append("-- " + heading)
        out.append(contentsOf: host.log)
        host.log.removeAll()
        if view.renderer.animation > 0 { out.append("animation \(number(view.renderer.animation))") }
        let names = labels()
        func visit(_ layer: CALayer, _ owner: String) {
            let name = names[ObjectIdentifier(layer)] ?? (owner + " /" + (layer.name ?? String(describing: type(of: layer))))
            let keys = (layer.animationKeys() ?? []).sorted()
            if !keys.isEmpty {
                let f = layer.frame
                out.append("\(name): \(number(f.minX)) \(number(f.minY)) \(number(f.width)) \(number(f.height)) opacity \(number(CGFloat(layer.opacity)))")
                for k in keys {
                    guard let a = layer.animation(forKey: k) else { continue }
                    let key = k.replacingOccurrences(of: #"\d+$"#, with: "N", options: .regularExpression)
                    out.append("  \(key): \(describe(a))")
                }
            }
            for s in layer.sublayers ?? [] { visit(s, names[ObjectIdentifier(layer)] ?? owner) }
        }
        visit(view.renderer.root, "root")
        view.renderer.root.removeAllAnimationsDeep()
    }
}

extension CALayer {
    func removeAllAnimationsDeep() {
        removeAllAnimations()
        for s in sublayers ?? [] { s.removeAllAnimationsDeep() }
    }
}

if CommandLine.arguments.count > 1, CommandLine.arguments[1] == "springs" {
    guard let device = MTLCreateSystemDefaultDevice() else { fatalError("no Metal") }
    let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: 4, height: 4, mipmapped: false)
    descriptor.usage = [.renderTarget, .shaderRead]
    descriptor.storageMode = .managed
    let texture = device.makeTexture(descriptor: descriptor)!
    let queue = device.makeCommandQueue()!
    for (m, k, c) in [(1.0, 157.914, 25.133), (3.0, 1000.0, 500.0), (1.0, 100.0, 60.0), (1.0, 300.0, 10.0), (1.0, 246.74, 47.124)] {
        let root = CALayer()
        root.frame = CGRect(x: 0, y: 0, width: 4, height: 4)
        root.backgroundColor = CGColor(gray: 0, alpha: 1)
        let layer = CALayer()
        layer.frame = root.bounds
        layer.backgroundColor = CGColor(gray: 1, alpha: 1)
        root.addSublayer(layer)
        let renderer = CARenderer(mtlTexture: texture, options: nil)
        renderer.layer = root
        renderer.bounds = root.bounds
        let start = CACurrentMediaTime() + 1
        let a = CASpringAnimation(keyPath: "opacity")
        a.mass = m
        a.stiffness = k
        a.damping = c
        a.fromValue = 0
        a.toValue = 1
        a.duration = 10
        a.beginTime = start
        a.fillMode = .both
        layer.add(a, forKey: "probe")
        CATransaction.flush()
        var line = "spring \(number(m)) \(number(k)) \(number(c)) settling \(number(a.settlingDuration)):"
        for step in 0...16 {
            let t = Double(step) * 0.05
            renderer.beginFrame(atTime: start + t, timeStamp: nil)
            renderer.addUpdate(renderer.bounds)
            renderer.render()
            renderer.endFrame()
            usleep(50_000)
            let buffer = queue.makeCommandBuffer()!
            let blit = buffer.makeBlitCommandEncoder()!
            blit.synchronize(resource: texture)
            blit.endEncoding()
            buffer.commit()
            buffer.waitUntilCompleted()
            var pixel = [UInt8](repeating: 0, count: 4)
            texture.getBytes(&pixel, bytesPerRow: 16, from: MTLRegionMake2D(1, 1, 1, 1), mipmapLevel: 0)
            line += " " + number(CGFloat((Double(pixel[2]) / 255 * 1000).rounded() / 1000))
        }
        print(line)
    }
    exit(0)
}

let root = URL(fileURLWithPath: CommandLine.arguments[1])
let output = URL(fileURLWithPath: CommandLine.arguments[2])
let declared = try manifests(root)
for path in CommandLine.arguments.dropFirst(3) {
    let script = try Script(path: path)
    let host = ScenarioApp(clock: Clock(start: 1_750_000_000), declared: declared, returns: script.returns)
    keepTime(host)
    let source = try String(contentsOf: root.appendingPathComponent(script.page), encoding: .utf8)
    let document: Document
    do {
        document = try LoomCompiler.compile(source, libraries: host.libraries, trust: .app)
    } catch {
        fatalError("\(script.page) doesn't compile: \(error)")
    }
    let size = script.size ?? CGSize(width: 400, height: 800)
    let view = LoomView(document: document, frame: NSRect(origin: .zero, size: size), trust: .app)
    if let structural = document.meta["structuralAnimation"]?.asDouble { view.structuralAnimation = structural }
    let motion = Motion(view: view, host: host)
    motion.record("load")
    for step in script.setup + script.measured {
        if step.verb == "size", let width = Double(step.name), let height = step.value.asDouble {
            view.setFrameSize(NSSize(width: width, height: height))
        } else if step.verb == "move" {
            guard let element = host.find(step.name, in: view.runtime), let to = step.value.asInt else { fatalError("nothing to move: \(step.line)") }
            if let problem = view.automationMove(element, to: to) { fatalError("cannot move: \(problem): \(step.line)") }
        } else {
            host.run(step, on: view.runtime, settle: {})
        }
        motion.record(step.line)
    }
    let name = URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    try (numberTimers(motion.out.joined(separator: "\n")) + "\n").write(to: output.appendingPathComponent(name + ".txt"), atomically: true, encoding: .utf8)
}
