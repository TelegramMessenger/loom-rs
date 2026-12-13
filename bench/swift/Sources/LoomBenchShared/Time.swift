import Foundation
@testable import LoomCore

public func settle() {
    for _ in 0..<4 { RunLoop.main.run(until: Date().addingTimeInterval(0.001)) }
}

public func keepTime(_ host: ScenarioApp) {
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

public func number(_ v: CGFloat) -> String {
    if !v.isFinite { return v.isNaN ? "nan" : v > 0 ? "inf" : "-inf" }
    if v == v.rounded() { return String(Int(v)) }
    var s = String(format: "%.3f", Double(v))
    while s.hasSuffix("0") { s.removeLast() }
    if s.hasSuffix(".") { s.removeLast() }
    return s
}

public func numberTimers(_ text: String) -> String {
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
