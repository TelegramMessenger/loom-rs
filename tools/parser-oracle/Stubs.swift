import Foundation

enum Value: Equatable {
    case null
    case bool(Bool)
    case int(Int)
    case double(Double)
    case string(String)

    var text: String {
        switch self {
        case .null: return ""
        case let .bool(b): return b ? "true" : "false"
        case let .int(i): return String(i)
        case let .double(d):
            if d.rounded() == d, abs(d) < 1e15 { return String(Int(d)) }
            return String(d)
        case let .string(s): return s
        }
    }
}

public enum LoomTimerKind: UInt8 {
    case after, every, debounce, throttle
}

extension Builtin {
    static let standardNames = Dictionary(uniqueKeysWithValues: allCases
        .filter { $0.rawValue >= Builtin.unique.rawValue }
        .map { (String(describing: $0), $0) })
}
